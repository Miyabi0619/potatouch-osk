use std::ffi::c_void;
use std::sync::atomic::{AtomicIsize, Ordering};

use windows::core::{w, Error, Result, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateSolidBrush, DeleteObject, DrawTextW, EndPaint, FillRect, SetBkMode,
    SetTextColor, DT_CENTER, DT_SINGLELINE, DT_VCENTER, PAINTSTRUCT, TRANSPARENT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GetClientRect, IsWindowVisible, RegisterClassW, ShowWindow,
    SystemParametersInfoW, MA_NOACTIVATE, SPI_GETWORKAREA, SW_HIDE, SW_SHOWNOACTIVATE,
    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, WM_MOUSEACTIVATE, WM_PAINT, WNDCLASSW, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

static KEYBOARD_HWND: AtomicIsize = AtomicIsize::new(0);

const CLASS_NAME: PCWSTR = w!("PotatouchKeyboard");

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

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_PAINT => {
            paint(hwnd);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, message, wparam, lparam),
    }
}

unsafe fn paint(hwnd: HWND) {
    let mut paint_struct = PAINTSTRUCT::default();
    let hdc = BeginPaint(hwnd, &mut paint_struct);

    let mut rect = RECT::default();
    if GetClientRect(hwnd, &mut rect).is_ok() {
        let background = CreateSolidBrush(COLORREF(0x0020_2020));
        if !background.is_invalid() {
            FillRect(hdc, &rect, background);
            let _ = DeleteObject(background.into());
        }

        SetBkMode(hdc, TRANSPARENT);
        SetTextColor(hdc, COLORREF(0x00E0_E0E0));
        let mut text: Vec<u16> = "potatouch".encode_utf16().collect();
        DrawTextW(
            hdc,
            &mut text,
            &mut rect,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
    }

    let _ = EndPaint(hwnd, &paint_struct);
}
