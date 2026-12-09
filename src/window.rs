use std::cell::RefCell;
use std::ffi::c_void;
use std::sync::atomic::{AtomicIsize, Ordering};

use windows::core::{w, Error, Result, BOOL, PCWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, InvalidateRect, ScreenToClient, PAINTSTRUCT,
};
use windows::Win32::UI::Controls::{
    SetWindowFeedbackSetting, FEEDBACK_GESTURE_PRESSANDTAP, FEEDBACK_PEN_BARRELVISUALIZATION,
    FEEDBACK_TOUCH_CONTACTVISUALIZATION, FEEDBACK_TOUCH_DOUBLETAP, FEEDBACK_TOUCH_PRESSANDHOLD,
    FEEDBACK_TOUCH_RIGHTTAP, FEEDBACK_TOUCH_TAP, FEEDBACK_TYPE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GetClientRect, IsWindowVisible, RegisterClassW, SetWindowPos,
    ShowWindow, SystemParametersInfoW, HWND_TOPMOST, MA_NOACTIVATE, PA_NOACTIVATE, SPI_GETWORKAREA,
    SPI_SETWORKAREA, SWP_NOACTIVATE, SW_HIDE, SW_SHOWNOACTIVATE,
    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_ERASEBKGND,
    WM_MOUSEACTIVATE, WM_PAINT, WM_POINTERACTIVATE, WM_POINTERCAPTURECHANGED, WM_POINTERDOWN,
    WM_POINTERUP, WM_SETTINGCHANGE, WM_SIZE, WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP,
};

use crate::action::{self, Output};
use crate::layout::{self, Key, Layout};
use crate::render::Renderer;
use crate::sender;

static KEYBOARD_HWND: AtomicIsize = AtomicIsize::new(0);

const CLASS_NAME: PCWSTR = w!("PotatouchKeyboard");

/// Layout shown when the keyboard is first opened.
const DEFAULT_LAYOUT: &str = "gboard_ja_flick";

/// Touch and pen feedback that the keyboard window turns off.
const DISABLED_FEEDBACK: [FEEDBACK_TYPE; 7] = [
    FEEDBACK_TOUCH_CONTACTVISUALIZATION,
    FEEDBACK_PEN_BARRELVISUALIZATION,
    FEEDBACK_TOUCH_TAP,
    FEEDBACK_TOUCH_DOUBLETAP,
    FEEDBACK_TOUCH_PRESSANDHOLD,
    FEEDBACK_TOUCH_RIGHTTAP,
    FEEDBACK_GESTURE_PRESSANDTAP,
];

/// Everything the window procedure needs, owned by the UI thread.
struct App {
    layouts: Vec<Layout>,
    current: usize,
    renderer: Renderer,
    /// Pointer id and the key index it is pressing.
    pointers: Vec<(u32, usize)>,
}

impl App {
    fn new() -> Self {
        let layouts = layout::builtin();
        let current = layouts
            .iter()
            .position(|layout| layout.identifier == DEFAULT_LAYOUT)
            .unwrap_or(0);
        Self {
            layouts,
            current,
            renderer: Renderer::new(),
            pointers: Vec::new(),
        }
    }
}

thread_local! {
    static APP: RefCell<App> = RefCell::new(App::new());
}

/// Registers the keyboard window class and creates the (initially hidden) window.
pub(crate) unsafe fn create(instance: HINSTANCE) -> Result<HWND> {
    let mut class: WNDCLASSW = core::mem::zeroed();
    class.lpfnWndProc = Some(wnd_proc);
    class.hInstance = instance;
    class.lpszClassName = CLASS_NAME;

    if RegisterClassW(&class) == 0 {
        return Err(Error::from_thread());
    }

    let (x, y, width, height) = work_area_bounds()?;
    let hwnd = CreateWindowExW(
        WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
        CLASS_NAME,
        w!("potatouch"),
        WS_POPUP,
        x,
        y,
        width,
        height,
        None,
        None,
        Some(instance),
        None,
    )?;

    KEYBOARD_HWND.store(hwnd.0 as isize, Ordering::Relaxed);
    disable_feedback(hwnd);
    Ok(hwnd)
}

/// Toggles the keyboard window between visible and hidden without taking focus.
pub(crate) fn toggle() {
    let hwnd = HWND(KEYBOARD_HWND.load(Ordering::Relaxed) as *mut c_void);
    if hwnd.is_invalid() {
        return;
    }

    unsafe {
        if IsWindowVisible(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_HIDE);
        } else {
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }
    }
}

/// Turns off the touch and pen visual feedback for every feedback type.
unsafe fn disable_feedback(hwnd: HWND) {
    let disabled = BOOL(0);
    let configuration = &disabled as *const BOOL as *const c_void;
    let size = core::mem::size_of::<BOOL>() as u32;
    for feedback in DISABLED_FEEDBACK {
        let _ = SetWindowFeedbackSetting(hwnd, feedback, 0, size, Some(configuration));
    }
}

/// Returns the primary monitor work area and a bottom strip covering 40% of its height.
fn work_area_bounds() -> Result<(i32, i32, i32, i32)> {
    let mut work = RECT::default();
    unsafe {
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some(&mut work as *mut RECT as *mut c_void),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )?;
    }

    let width = work.right - work.left;
    let height = (work.bottom - work.top) * 2 / 5;
    Ok((work.left, work.bottom - height, width, height))
}

/// Moves the window back onto the work area's bottom strip.
unsafe fn reposition(hwnd: HWND) {
    if let Ok((x, y, width, height)) = work_area_bounds() {
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            x,
            y,
            width,
            height,
            SWP_NOACTIVATE,
        );
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_POINTERACTIVATE => LRESULT(PA_NOACTIVATE as isize),
        WM_POINTERDOWN => {
            pointer_down(hwnd, wparam, lparam);
            LRESULT(0)
        }
        WM_POINTERUP => {
            pointer_up(hwnd, pointer_id(wparam));
            LRESULT(0)
        }
        WM_POINTERCAPTURECHANGED => {
            // Like the other pointer messages, the id is in `wparam`.
            let _ = remove_pointer(pointer_id(wparam));
            invalidate(hwnd);
            LRESULT(0)
        }
        WM_PAINT => {
            paint(hwnd);
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_SIZE => {
            resize(loword(lparam), hiword(lparam));
            LRESULT(0)
        }
        WM_DISPLAYCHANGE | WM_DPICHANGED => {
            reposition(hwnd);
            LRESULT(0)
        }
        WM_SETTINGCHANGE if wparam.0 as u32 == SPI_SETWORKAREA.0 => {
            reposition(hwnd);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, message, wparam, lparam),
    }
}

/// Low 16 bits of a pointer message's `wparam`.
fn pointer_id(wparam: WPARAM) -> u32 {
    (wparam.0 & 0xFFFF) as u32
}

/// Low 16 bits of a message's `lparam`.
fn loword(lparam: LPARAM) -> u32 {
    (lparam.0 & 0xFFFF) as u32
}

/// High 16 bits of a message's `lparam`.
fn hiword(lparam: LPARAM) -> u32 {
    ((lparam.0 >> 16) & 0xFFFF) as u32
}

/// Sign-extends the low word of `lparam` to a coordinate.
fn signed_word(value: isize) -> i32 {
    (value & 0xFFFF) as u16 as i16 as i32
}

/// Adds a pointer press after hit-testing the current layout.
unsafe fn pointer_down(hwnd: HWND, wparam: WPARAM, lparam: LPARAM) {
    let mut point = POINT {
        x: signed_word(lparam.0),
        y: signed_word(lparam.0 >> 16),
    };
    if !ScreenToClient(hwnd, &mut point).as_bool() {
        return;
    }

    let mut client = RECT::default();
    if GetClientRect(hwnd, &mut client).is_err() {
        return;
    }
    let width = (client.right - client.left) as f32;
    let height = (client.bottom - client.top) as f32;

    let id = pointer_id(wparam);
    let hit = APP.with(|app| {
        let app = app.borrow();
        let layout = &app.layouts[app.current];
        layout::hit_test(layout, point.x as f32, point.y as f32, width, height)
    });
    let Some(key_index) = hit else {
        return;
    };

    APP.with(|app| {
        let mut app = app.borrow_mut();
        app.pointers.push((id, key_index));
    });
    invalidate(hwnd);
}

/// Removes a pointer press. Returns the key index it held, if any.
fn remove_pointer(id: u32) -> Option<usize> {
    APP.with(|app| {
        let mut app = app.borrow_mut();
        let position = app
            .pointers
            .iter()
            .position(|(pointer, _)| *pointer == id)?;
        Some(app.pointers.remove(position).1)
    })
}

/// Releases a pointer: plans the pressed key's actions and applies them.
unsafe fn pointer_up(hwnd: HWND, id: u32) {
    let Some(key_index) = remove_pointer(id) else {
        return;
    };

    let outputs = APP.with(|app| {
        let app = app.borrow();
        let layout = &app.layouts[app.current];
        match layout.interface.keys.get(key_index).map(|entry| &entry.key) {
            Some(Key::Custom(custom)) => custom
                .press_actions
                .iter()
                .flat_map(|action| action::plan_action(action, &layout.language))
                .collect(),
            Some(Key::System(system)) => action::plan_system(system, &layout.language),
            None => Vec::new(),
        }
    });

    for output in outputs {
        match output {
            Output::SwitchTab(identifier) => switch_tab(&identifier),
            other => sender::emit(&other),
        }
    }
    invalidate(hwnd);
}

/// Switches to the layout with `identifier` when it exists.
fn switch_tab(identifier: &str) {
    let target = APP.with(|app| {
        let app = app.borrow();
        app.layouts
            .iter()
            .position(|layout| layout.identifier == identifier)
    });
    if let Some(index) = target {
        APP.with(|app| app.borrow_mut().current = index);
    }
}

/// Asks for a repaint without polling.
fn invalidate(hwnd: HWND) {
    let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
}

/// Records the new client size in the renderer.
fn resize(width: u32, height: u32) {
    APP.with(|app| app.borrow_mut().renderer.resize(width, height));
}

/// Paints the pressed keys of the current layout.
unsafe fn paint(hwnd: HWND) {
    let mut paint_struct = PAINTSTRUCT::default();
    let _hdc = BeginPaint(hwnd, &mut paint_struct);

    APP.with(|app| {
        let mut app = app.borrow_mut();
        let app = &mut *app;
        let pressed: Vec<usize> = app.pointers.iter().map(|(_, index)| *index).collect();
        let layout = &app.layouts[app.current];
        app.renderer.draw(hwnd, layout, &pressed);
    });

    let _ = EndPaint(hwnd, &paint_struct);
}
