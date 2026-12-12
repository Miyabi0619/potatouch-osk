use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};

use windows::core::{w, Error, Result, PCWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIN_SELECT,
    NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
    GetCursorPos, LoadIconW, PostMessageW, PostQuitMessage, RegisterClassW, RegisterWindowMessageW,
    SetForegroundWindow, TrackPopupMenu, IDI_APPLICATION, MF_CHECKED, MF_SEPARATOR, MF_STRING,
    MF_UNCHECKED, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, WM_APP, WM_DESTROY, WM_LBUTTONUP,
    WM_NULL, WM_RBUTTONUP, WNDCLASSW, WS_EX_TOOLWINDOW, WS_POPUP,
};

use crate::settings;
use crate::window;

const TRAY_ICON_ID: u32 = 1;
const TRAY_CALLBACK_MESSAGE: u32 = WM_APP + 1;
const CMD_TOGGLE: i32 = 1;
const CMD_QUIT: i32 = 2;
const CMD_MULTITAP: i32 = 3;
const CMD_SETTINGS: i32 = 4;
const CMD_FULL_KEYBOARD: i32 = 5;

static TRAY_HWND: AtomicIsize = AtomicIsize::new(0);
static TASKBAR_CREATED_MESSAGE: AtomicU32 = AtomicU32::new(0);
static ICON_ADDED: AtomicBool = AtomicBool::new(false);

/// Creates the hidden tray owner window and adds the notification-area icon.
pub(crate) unsafe fn create(instance: HINSTANCE) -> Result<HWND> {
    let class_name = w!("PotatouchTray");

    let mut class: WNDCLASSW = core::mem::zeroed();
    class.lpfnWndProc = Some(wnd_proc);
    class.hInstance = instance;
    class.lpszClassName = class_name;

    if RegisterClassW(&class) == 0 {
        return Err(Error::from_thread());
    }

    let hwnd = CreateWindowExW(
        WS_EX_TOOLWINDOW,
        class_name,
        w!("potatouch"),
        WS_POPUP,
        0,
        0,
        0,
        0,
        None,
        None,
        Some(instance),
        None,
    )?;
    TRAY_HWND.store(hwnd.0 as isize, Ordering::Relaxed);

    let taskbar_created = RegisterWindowMessageW(w!("TaskbarCreated"));
    if taskbar_created == 0 {
        return Err(Error::from_thread());
    }
    TASKBAR_CREATED_MESSAGE.store(taskbar_created, Ordering::Relaxed);

    add_icon()?;
    Ok(hwnd)
}

fn tray_hwnd() -> HWND {
    HWND(TRAY_HWND.load(Ordering::Relaxed) as *mut c_void)
}

unsafe fn add_icon() -> Result<()> {
    let icon = LoadIconW(None, IDI_APPLICATION)?;

    let mut data = NOTIFYICONDATAW {
        cbSize: core::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: tray_hwnd(),
        uID: TRAY_ICON_ID,
        uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
        uCallbackMessage: TRAY_CALLBACK_MESSAGE,
        hIcon: icon,
        ..Default::default()
    };
    let tip: Vec<u16> = "potatouch".encode_utf16().collect();
    data.szTip[..tip.len()].copy_from_slice(&tip);

    if !Shell_NotifyIconW(NIM_ADD, &data).as_bool() {
        return Err(Error::from_thread());
    }
    ICON_ADDED.store(true, Ordering::Relaxed);
    Ok(())
}

unsafe fn remove_icon() {
    if !ICON_ADDED.swap(false, Ordering::Relaxed) {
        return;
    }

    let data = NOTIFYICONDATAW {
        cbSize: core::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: tray_hwnd(),
        uID: TRAY_ICON_ID,
        ..Default::default()
    };
    let _ = Shell_NotifyIconW(NIM_DELETE, &data);
}

unsafe fn show_menu(hwnd: HWND) {
    let Ok(menu) = CreatePopupMenu() else {
        return;
    };

    let multitap_flags = if window::multitap() {
        MF_STRING | MF_CHECKED
    } else {
        MF_STRING | MF_UNCHECKED
    };
    let full = window::mode() == window::Mode::Full;
    let full_flags = if full {
        MF_STRING | MF_CHECKED
    } else {
        MF_STRING | MF_UNCHECKED
    };
    let mut built = AppendMenuW(menu, MF_STRING, CMD_TOGGLE as usize, w!("表示/非表示")).is_ok()
        && AppendMenuW(
            menu,
            multitap_flags,
            CMD_MULTITAP as usize,
            w!("ガラケー打ち"),
        )
        .is_ok()
        && AppendMenuW(
            menu,
            full_flags,
            CMD_FULL_KEYBOARD as usize,
            w!("フルキーボード"),
        )
        .is_ok()
        && AppendMenuW(menu, MF_STRING, CMD_SETTINGS as usize, w!("設定...")).is_ok()
        && AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null()).is_ok()
        && AppendMenuW(menu, MF_STRING, CMD_QUIT as usize, w!("終了")).is_ok();

    let mut point = POINT::default();
    if built && GetCursorPos(&mut point).is_err() {
        built = false;
    }

    if built {
        // Required so the popup menu closes when clicking elsewhere.
        let _ = SetForegroundWindow(hwnd);
        let command = TrackPopupMenu(
            menu,
            TPM_RIGHTBUTTON | TPM_RETURNCMD | TPM_NONOTIFY,
            point.x,
            point.y,
            None,
            hwnd,
            None,
        );
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));

        match command.0 {
            CMD_TOGGLE => window::toggle(),
            CMD_MULTITAP => window::set_multitap(!window::multitap()),
            CMD_FULL_KEYBOARD => {
                window::set_mode(if full {
                    window::Mode::Flick
                } else {
                    window::Mode::Full
                });
                window::show();
            }
            CMD_SETTINGS => settings::open(),
            CMD_QUIT => {
                window::flush_config();
                let _ = DestroyWindow(hwnd);
            }
            _ => {}
        }
    }

    let _ = DestroyMenu(menu);
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let taskbar_created = TASKBAR_CREATED_MESSAGE.load(Ordering::Relaxed);
    if taskbar_created != 0 && message == taskbar_created {
        let _ = add_icon();
        return LRESULT(0);
    }

    match message {
        TRAY_CALLBACK_MESSAGE => {
            match lparam.0 as u32 {
                WM_LBUTTONUP | NIN_SELECT => window::toggle(),
                WM_RBUTTONUP => show_menu(hwnd),
                _ => {}
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            remove_icon();
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, message, wparam, lparam),
    }
}
