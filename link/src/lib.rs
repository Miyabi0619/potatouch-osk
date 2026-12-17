//! What the keyboard (`potatouch.exe`) and the text service
//! (`potatouch_tip.dll`) agree on. Both sides find each other through window
//! classes, so the names here are the whole protocol.
//!
//! The text service lives inside every app that has it active. While it is
//! active on a thread it owns one message-only window of class
//! [`SINK_WINDOW_CLASS`] on that thread. To type text, the keyboard finds the
//! sink window on the thread of the foreground window and sends it
//! `WM_COPYDATA` with [`COPYDATA_COMMIT_TEXT`] and the UTF-16 text. The sink
//! answers 1 when the text was handed to the app, and the keyboard falls back
//! to `SendInput` otherwise (no sink, another input method, a hung app).

#![cfg_attr(not(test), no_std)]

/// Window class of the keyboard window in `potatouch.exe`.
pub const KEYBOARD_WINDOW_CLASS: &str = "PotatouchKeyboard";

/// Window class of the text service's message-only window.
pub const SINK_WINDOW_CLASS: &str = "PotatouchTipSink";

/// `COPYDATASTRUCT::dwData` of a "commit this text" request. The payload is
/// UTF-16 without a terminating zero.
pub const COPYDATA_COMMIT_TEXT: usize = 0x5054_0001;

/// Longest text, in UTF-16 units, one request may carry.
pub const MAX_COMMIT_UNITS: usize = 4096;

/// Answer of the sink window when the text was handed to the app.
pub const COMMIT_ACCEPTED: isize = 1;

/// Whether a payload of `bytes` bytes is a valid commit request.
pub const fn is_valid_payload_size(bytes: usize) -> bool {
    bytes > 0 && bytes.is_multiple_of(2) && bytes / 2 <= MAX_COMMIT_UNITS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn payload_size_must_be_whole_units_within_the_limit() {
        assert!(!is_valid_payload_size(0));
        assert!(!is_valid_payload_size(3));
        assert!(is_valid_payload_size(2));
        assert!(is_valid_payload_size(MAX_COMMIT_UNITS * 2));
        assert!(!is_valid_payload_size(MAX_COMMIT_UNITS * 2 + 2));
    }
}
