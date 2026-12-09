#![windows_subsystem = "windows"]

mod tray;
mod window;

use windows::core::{w, Error, Result};
use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS, HINSTANCE};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetMessageW, TranslateMessage, MSG,
};

fn main() -> Result<()> {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)?;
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
            let _ = TranslateMessage(&message);
            let _ = DispatchMessageW(&message);
        }
    }

    Ok(())
}
