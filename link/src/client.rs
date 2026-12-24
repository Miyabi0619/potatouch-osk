//! The keyboard's side of the protocol: hands typed text to the text service
//! (`potatouch_tip.dll`) when it is the input method of the foreground window.
//! When this returns `false`, nothing was typed and the caller types the text
//! another way (`SendInput`).

use std::ffi::c_void;

use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, GetClassNameW, GetForegroundWindow, GetWindowThreadProcessId,
    SendMessageTimeoutW, HWND_MESSAGE, SMTO_ABORTIFHUNG, WM_COPYDATA,
};

use crate::{is_valid_payload_size, COMMIT_ACCEPTED, COPYDATA_COMMIT_TEXT, SINK_WINDOW_CLASS};

/// How long to wait for the app to take the text.
const COMMIT_TIMEOUT_MS: u32 = 200;

/// Hands `text` to the text service on the foreground window's thread,
/// sending from `sender` (a window of class
/// [`KEYBOARD_WINDOW_CLASS`](crate::KEYBOARD_WINDOW_CLASS)). `log` gets one
/// line per step, never the text itself. Returns whether the text went in.
pub fn commit(text: &str, sender: HWND, log: &dyn Fn(&str)) -> bool {
    let units: Vec<u16> = text.encode_utf16().collect();
    if !is_valid_payload_size(units.len() * 2) {
        return false;
    }
    let Some(sink) = foreground_sink(log) else {
        return false;
    };
    log(&format!(
        "commit: sending {} units to sink {:?}",
        units.len(),
        sink.0
    ));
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
            WPARAM(sender.0 as usize),
            LPARAM(&data as *const COPYDATASTRUCT as isize),
            SMTO_ABORTIFHUNG,
            COMMIT_TIMEOUT_MS,
            Some(&mut answer),
        )
    };
    let accepted = sent.0 != 0 && answer as isize == COMMIT_ACCEPTED;
    log(&format!(
        "commit: sent={} answer={answer} accepted={accepted}",
        sent.0
    ));
    accepted
}

/// The window class of `hwnd`, for the log.
fn class_of(hwnd: HWND) -> String {
    let mut name = [0u16; 128];
    let length = unsafe { GetClassNameW(hwnd, &mut name) } as usize;
    String::from_utf16_lossy(&name[..length])
}

/// The text service's sink window on the thread of the foreground window.
/// The text service keeps one only while it is the active input method of
/// that thread, so finding one means potatouch is the input method there.
fn foreground_sink(log: &dyn Fn(&str)) -> Option<HWND> {
    unsafe {
        let foreground = GetForegroundWindow();
        if foreground.is_invalid() {
            log("commit: no foreground window");
            return None;
        }
        let mut process = 0u32;
        let thread = GetWindowThreadProcessId(foreground, Some(&mut process));
        log(&format!(
            "commit: foreground class={} pid={process} thread={thread}",
            class_of(foreground)
        ));
        if thread == 0 {
            return None;
        }
        let class = HSTRING::from(SINK_WINDOW_CLASS);
        let mut after: Option<HWND> = None;
        loop {
            let Ok(sink) = FindWindowExW(
                Some(HWND_MESSAGE),
                after,
                PCWSTR(class.as_ptr()),
                PCWSTR::null(),
            ) else {
                log("commit: no sink on that thread");
                return None;
            };
            let mut sink_process = 0u32;
            let sink_thread = GetWindowThreadProcessId(sink, Some(&mut sink_process));
            log(&format!(
                "commit: sink pid={sink_process} thread={sink_thread}"
            ));
            if sink_thread == thread {
                return Some(sink);
            }
            after = Some(sink);
        }
    }
}
