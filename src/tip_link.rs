//! Hands typed text to the potatouch text service (`potatouch_tip.dll`) when
//! it is the input method of the foreground window. The protocol lives in
//! `potatouch-link` (its `client` module), where CI tests it end to end.
//! Without it, the caller types the text with `SendInput`.

/// Hands `text` to the text service on the foreground window's thread.
/// Returns whether it took the text; on `false` nothing was typed.
pub fn commit(text: &str) -> bool {
    potatouch_link::client::commit(text, crate::window::keyboard_hwnd(), &crate::trace::line)
}
