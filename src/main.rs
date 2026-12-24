#![windows_subsystem = "windows"]
// `Key::Custom(CustomKey)` is far larger than `Key::System(SystemKey)`; the
// layout enum is fixed, so the size imbalance is accepted.
#![allow(clippy::large_enum_variant)]

mod action;
mod compose;
mod config;
mod conversion;
mod converter;
mod emoji;
mod emoji_data;
mod flick;
mod fullkb;
mod ime;
mod layout;
mod longpress;
mod render;
mod romaji;
mod sender;
mod settings;
mod startup;
mod tip_link;
mod trace;
mod tray;
mod window;

use windows::core::{w, Error, Result};
use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS, HINSTANCE};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::Input::Pointer::EnableMouseInPointer;
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetMessageW, IsDialogMessageW, TranslateMessage, MSG,
};

fn main() -> Result<()> {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)?;
        // Route mouse input through WM_POINTER* so touch, pen and mouse share
        // one code path. Failure only means the mouse stays on WM_MOUSE*.
        let _ = EnableMouseInPointer(true);
    }

    // Single instance. The handle is kept alive until the process exits.
    let _mutex = unsafe {
        let handle = CreateMutexW(None, false, w!("Local\\potatouch-osk"))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return Ok(());
        }
        handle
    };

    let instance: HINSTANCE = unsafe { GetModuleHandleW(None)? }.into();

    unsafe {
        window::create(instance)?;
        tray::create(instance)?;
    }

    unsafe {
        let mut message = MSG::default();
        loop {
            let result = GetMessageW(&mut message, None, 0, 0);
            if result.0 == -1 {
                return Err(Error::from_thread());
            }
            if !result.as_bool() {
                break;
            }
            // Tab / Enter / Esc inside the settings window (when it is open).
            let dialog = settings::hwnd();
            if !dialog.is_invalid() && IsDialogMessageW(dialog, &message).as_bool() {
                continue;
            }
            let _ = TranslateMessage(&message);
            let _ = DispatchMessageW(&message);
        }
    }

    Ok(())
}
