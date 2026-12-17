//! Hands typed text to the potatouch text service (`potatouch_tip.dll`) when
//! it is the input method of the foreground window. See `potatouch-link` for
//! the protocol. Without it, the caller types the text with `SendInput`.

use std::ffi::c_void;

use potatouch_link::{
    is_valid_payload_size, COMMIT_ACCEPTED, COPYDATA_COMMIT_TEXT, SINK_WINDOW_CLASS,
};
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, GetForegroundWindow, GetWindowThreadProcessId, SendMessageTimeoutW,
    HWND_MESSAGE, SMTO_ABORTIFHUNG, WM_COPYDATA,
};

use crate::window::keyboard_hwnd;

/// How long to wait for the app to take the text.
const COMMIT_TIMEOUT_MS: u32 = 200;

/// Hands `text` to the text service on the foreground window's thread.
/// Returns whether it took the text; on `false` nothing was typed.
pub fn commit(text: &str) -> bool {
    let units: Vec<u16> = text.encode_utf16().collect();
    if !is_valid_payload_size(units.len() * 2) {
        return false;
    }
    let Some(sink) = foreground_sink() else {
        return false;
    };
    let data = COPYDATASTRUCT {
        dwData: COPYDATA_COMMIT_TEXT,
        cbData: (units.len() * 2) as u32,
        lpData: units.as_ptr() as *mut c_void,
    };
    let mut answer = 0usize;
    let sent = unsafe {
        SendMessageTimeoutW(
            sink,
            WM_COPYDATA,
            WPARAM(keyboard_hwnd().0 as usize),
            LPARAM(&data as *const COPYDATASTRUCT as isize),
            SMTO_ABORTIFHUNG,
            COMMIT_TIMEOUT_MS,
            Some(&mut answer),
        )
    };
    sent.0 != 0 && answer as isize == COMMIT_ACCEPTED
}

/// The text service's sink window on the thread of the foreground window.
/// The text service keeps one only while it is the active input method of
/// that thread, so finding one means potatouch is the input method there.
fn foreground_sink() -> Option<HWND> {
    unsafe {
        let foreground = GetForegroundWindow();
        if foreground.is_invalid() {
            return None;
        }
        let thread = GetWindowThreadProcessId(foreground, None);
        if thread == 0 {
            return None;
        }
        let class = HSTRING::from(SINK_WINDOW_CLASS);
        let mut after: Option<HWND> = None;
        loop {
            let sink = FindWindowExW(
                Some(HWND_MESSAGE),
                after,
                PCWSTR(class.as_ptr()),
                PCWSTR::null(),
            )
            .ok()?;
            if GetWindowThreadProcessId(sink, None) == thread {
                return Some(sink);
            }
            after = Some(sink);
        }
    }
}
