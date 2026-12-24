//! The message-only window through which the keyboard hands text to the
//! text service on this thread (see `potatouch-link`).

use std::cell::RefCell;

use potatouch_link::{
    is_valid_payload_size, COMMIT_ACCEPTED, COPYDATA_COMMIT_TEXT, KEYBOARD_WINDOW_CLASS,
    SINK_WINDOW_CLASS,
};
use windows::core::{ComObject, Result, HSTRING, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClassNameW, RegisterClassW,
    UnregisterClassW, HWND_MESSAGE, WINDOW_EX_STYLE, WINDOW_STYLE, WM_COPYDATA, WNDCLASSW,
};

use crate::service::TextService;
use crate::trace;

/// The sink of this thread and the service it feeds.
struct Sink {
    hwnd: HWND,
    service: ComObject<TextService>,
}

thread_local! {
    static SINK: RefCell<Option<Sink>> = const { RefCell::new(None) };
}

fn class_name() -> HSTRING {
    HSTRING::from(SINK_WINDOW_CLASS)
}

/// Creates this thread's sink for `service`, replacing an older one.
pub fn open(service: ComObject<TextService>) -> Result<()> {
    close();
    let class = class_name();
    let instance = crate::module();
    unsafe {
        let window_class = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            lpszClassName: PCWSTR(class.as_ptr()),
            ..Default::default()
        };
        // Fails harmlessly when another thread of this app registered it.
        RegisterClassW(&window_class);
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            &class,
            &class,
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            Some(instance),
            None,
        )?;
        SINK.with(|sink| *sink.borrow_mut() = Some(Sink { hwnd, service }));
    }
    Ok(())
}

/// Destroys this thread's sink, if any.
pub fn close() {
    let Some(old) = SINK.with(|sink| sink.borrow_mut().take()) else {
        return;
    };
    unsafe {
        let _ = DestroyWindow(old.hwnd);
        // Fails while other threads of this app still have a sink, which is
        // what we want: the class must stay as long as any window uses it,
        // and must not outlive the DLL.
        let _ = UnregisterClassW(&class_name(), Some(crate::module()));
    }
}

/// Whether `hwnd` is the potatouch keyboard window.
fn is_keyboard(hwnd: HWND) -> bool {
    let mut name = [0u16; 64];
    let length = unsafe { GetClassNameW(hwnd, &mut name) } as usize;
    length > 0 && String::from_utf16_lossy(&name[..length]) == KEYBOARD_WINDOW_CLASS
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message != WM_COPYDATA || lparam.0 == 0 {
        return unsafe { DefWindowProcW(hwnd, message, wparam, lparam) };
    }
    let sender = HWND(wparam.0 as *mut _);
    if !is_keyboard(sender) {
        trace::line("sink: refused a sender that is not the keyboard");
        return LRESULT(0);
    }
    let data = unsafe { &*(lparam.0 as *const COPYDATASTRUCT) };
    let bytes = data.cbData as usize;
    if data.dwData != COPYDATA_COMMIT_TEXT || !is_valid_payload_size(bytes) || data.lpData.is_null()
    {
        return LRESULT(0);
    }
    let text = unsafe { std::slice::from_raw_parts(data.lpData as *const u16, bytes / 2) }.to_vec();
    let service = SINK.with(|sink| {
        sink.borrow()
            .as_ref()
            .filter(|sink| sink.hwnd == hwnd)
            .map(|sink| sink.service.clone())
    });
    match service {
        Some(service) if service.commit(text).is_ok() => LRESULT(COMMIT_ACCEPTED),
        Some(_) => LRESULT(0),
        None => {
            trace::line("sink: no service on this window");
            LRESULT(0)
        }
    }
}
