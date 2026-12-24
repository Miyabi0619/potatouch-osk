//! The text service object TSF creates on each thread where potatouch is the
//! active input method.

use std::mem::ManuallyDrop;
use std::sync::Mutex;

use windows::core::{implement, IUnknownImpl, Interface, Ref, Result};
use windows::Win32::Foundation::E_UNEXPECTED;
use windows::Win32::UI::TextServices::{
    ITfContext, ITfEditSession, ITfEditSession_Impl, ITfInsertAtSelection, ITfTextInputProcessorEx,
    ITfTextInputProcessorEx_Impl, ITfTextInputProcessor_Impl, ITfThreadMgr,
    INSERT_TEXT_AT_SELECTION_FLAGS, TF_AE_NONE, TF_ANCHOR_END, TF_ES_READWRITE, TF_ES_SYNC,
    TF_SELECTION, TF_SELECTIONSTYLE,
};

use crate::{sink, trace, ObjectCount};

/// A COM pointer that is only ever used on the thread that made it.
///
/// TSF calls a text service on the app's UI thread only (it is registered as
/// apartment threaded), but `#[implement]` requires `Send + Sync` state.
pub(crate) struct Apartment<T>(pub T);

// SAFETY: every `Apartment` value stays on the STA thread TSF called us on.
unsafe impl<T> Send for Apartment<T> {}
// SAFETY: as above; there is no cross-thread access.
unsafe impl<T> Sync for Apartment<T> {}

/// What the service keeps between `ActivateEx` and `Deactivate`.
struct Active {
    thread_mgr: ITfThreadMgr,
    client_id: u32,
}

#[implement(ITfTextInputProcessorEx)]
pub struct TextService {
    active: Mutex<Option<Apartment<Active>>>,
    _count: ObjectCount,
}

impl TextService {
    pub fn new() -> Self {
        Self {
            active: Mutex::new(None),
            _count: ObjectCount::new(),
        }
    }

    /// Inserts `text` at the selection of the focused text field on this
    /// thread. Returns an error unless the text is in the field when this
    /// returns, so the keyboard can type it another way instead.
    pub fn commit(&self, text: Vec<u16>) -> Result<()> {
        let length = text.len();
        let result = self.insert(text);
        trace::line(&format!("commit: {length} units -> {result:?}"));
        result
    }

    fn insert(&self, text: Vec<u16>) -> Result<()> {
        let (thread_mgr, client_id) = {
            let active = self.active.lock().map_err(|_| E_UNEXPECTED)?;
            let active = active.as_ref().ok_or(E_UNEXPECTED)?;
            (active.0.thread_mgr.clone(), active.0.client_id)
        };
        // The lock is released before TSF may call back into us.
        let document = unsafe { thread_mgr.GetFocus() }
            .inspect_err(|error| trace::line(&format!("commit: no focused document: {error:?}")))?;
        let context = unsafe { document.GetTop() }
            .inspect_err(|error| trace::line(&format!("commit: no context: {error:?}")))?;
        let session: ITfEditSession = InsertText {
            context: Apartment(context.clone()),
            text,
        }
        .into();
        // A synchronous session tells us whether the text went in. An app
        // that cannot grant one right now answers TF_E_SYNCHRONOUS, and the
        // keyboard then types the text with SendInput.
        let status = unsafe {
            context.RequestEditSession(client_id, &session, TF_ES_SYNC | TF_ES_READWRITE)?
        };
        status.ok()
    }
}

impl ITfTextInputProcessor_Impl for TextService_Impl {
    fn Activate(&self, thread_mgr: Ref<ITfThreadMgr>, client_id: u32) -> Result<()> {
        self.ActivateEx(thread_mgr, client_id, 0)
    }

    fn Deactivate(&self) -> Result<()> {
        trace::line("deactivate");
        sink::close();
        if let Ok(mut active) = self.active.lock() {
            *active = None;
        }
        Ok(())
    }
}

impl ITfTextInputProcessorEx_Impl for TextService_Impl {
    fn ActivateEx(&self, thread_mgr: Ref<ITfThreadMgr>, client_id: u32, _flags: u32) -> Result<()> {
        let thread_mgr = thread_mgr.ok()?.clone();
        trace::line(&format!("activate: client={client_id}"));
        {
            let mut active = self.active.lock().map_err(|_| E_UNEXPECTED)?;
            *active = Some(Apartment(Active {
                thread_mgr,
                client_id,
            }));
        }
        // Without the sink the keyboard simply keeps typing with SendInput,
        // so a failure here must not fail the activation.
        if let Err(error) = sink::open(self.to_object()) {
            trace::line(&format!("activate: sink failed: {error:?}"));
        }
        Ok(())
    }
}

/// Edit session that inserts text at the selection and puts the caret after
/// it.
#[implement(ITfEditSession)]
struct InsertText {
    context: Apartment<ITfContext>,
    text: Vec<u16>,
}

impl ITfEditSession_Impl for InsertText_Impl {
    fn DoEditSession(&self, cookie: u32) -> Result<()> {
        let context = &self.context.0;
        let insert: ITfInsertAtSelection = context.cast()?;
        let range = unsafe {
            insert.InsertTextAtSelection(cookie, INSERT_TEXT_AT_SELECTION_FLAGS(0), &self.text)
        }
        .inspect_err(|error| trace::line(&format!("edit: insert failed: {error:?}")))?;
        unsafe { range.Collapse(cookie, TF_ANCHOR_END)? };
        let mut selection = TF_SELECTION {
            range: ManuallyDrop::new(Some(range)),
            style: TF_SELECTIONSTYLE {
                ase: TF_AE_NONE,
                fInterimChar: false.into(),
            },
        };
        let result = unsafe { context.SetSelection(cookie, std::slice::from_ref(&selection)) };
        unsafe { ManuallyDrop::drop(&mut selection.range) };
        result
    }
}
