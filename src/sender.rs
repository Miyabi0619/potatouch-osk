//! Thin SendInput layer. Owner: worker A. Interface is fixed.

use crate::action::Output;
use crate::fullkb::KeyChord;
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::UI::Input::Ime::ImmGetDefaultIMEWnd;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS,
    KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, VIRTUAL_KEY,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, SendMessageTimeoutW, SMTO_ABORTIFHUNG,
};

/// `WM_IME_CONTROL`.
const WM_IME_CONTROL: u32 = 0x0283;
/// `IMC_SETOPENSTATUS` (wParam of `WM_IME_CONTROL`).
const IMC_SETOPENSTATUS: usize = 0x0006;
/// How long to wait for the target application to answer the IME request.
const IME_TIMEOUT_MS: u32 = 100;

/// `VK_LEFT` (arrow left).
const VK_LEFT: u16 = 0x25;
/// `VK_RIGHT` (arrow right).
const VK_RIGHT: u16 = 0x27;
/// `VK_OEM_MINUS` ('-' on a JIS/ANSI keyboard).
const VK_OEM_MINUS: u16 = 0xBD;
/// `VK_OEM_COMMA` (',' on a JIS/ANSI keyboard).
const VK_OEM_COMMA: u16 = 0xBC;
/// `VK_OEM_PERIOD` ('.' on a JIS/ANSI keyboard).
const VK_OEM_PERIOD: u16 = 0xBE;
/// `VK_OEM_2` ('/' unshifted, '?' shifted on a JIS/ANSI keyboard).
const VK_OEM_2: u16 = 0xBF;
/// `VK_LWIN` (left Windows key).
const VK_LWIN: u16 = 0x5B;
/// `VK_SHIFT` (left shift).
const VK_SHIFT: u16 = 0x10;
/// `VK_1` ('1' unshifted, '!' shifted).
const VK_1: u16 = 0x31;

/// No modifier flags.
const NO_FLAGS: KEYBD_EVENT_FLAGS = KEYBD_EVENT_FLAGS(0);

/// Builds a keyboard `INPUT` for a virtual key with the given flags.
fn key_input(vk: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(vk),
                wScan: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

/// Builds a `KEYEVENTF_UNICODE` keyboard `INPUT` for one UTF-16 unit.
fn unicode_input(unit: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(0),
                wScan: unit,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

/// Emits one output via SendInput. `Output::SwitchTab` is ignored here
/// (the window handles it). Each call issues at most one SendInput call.
/// Text is handed to the potatouch text service instead when it is the
/// input method of the foreground window (see [`crate::tip_link`]).
pub fn emit(output: &Output) {
    // Text goes straight into the app when potatouch is its input method.
    if let Output::Unicode(text) = output {
        if crate::tip_link::commit(text) {
            return;
        }
    }
    crate::trace::line(&format!("emit: SendInput {}", output_kind(output)));
    let inputs = build_inputs(output);
    if inputs.is_empty() {
        return;
    }
    // A short return means input was blocked (UIPI); nothing to recover here.
    let _ = unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) };
}

/// Emits one chord of the full keyboard via a single SendInput call: the
/// modifier keys, then the key itself. A chord is one logical key stroke, so
/// it must not be split over several calls. A short return means input was
/// blocked (UIPI); nothing to recover here.
pub fn send_chord(chord: &KeyChord) {
    let inputs = build_chord_inputs(chord);
    if inputs.is_empty() {
        return;
    }
    let _ = unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) };
}

/// Opens or closes the IME of the foreground window. The keyboard window
/// never takes focus, so the foreground window is the typing target.
/// Failures (no foreground window, hung target) are ignored.
pub fn set_ime_open(open: bool) {
    unsafe {
        let foreground = GetForegroundWindow();
        if foreground.is_invalid() {
            return;
        }
        let ime = ImmGetDefaultIMEWnd(foreground);
        if ime.is_invalid() {
            return;
        }
        let _ = SendMessageTimeoutW(
            ime,
            WM_IME_CONTROL,
            WPARAM(IMC_SETOPENSTATUS),
            LPARAM(open as isize),
            SMTO_ABORTIFHUNG,
            IME_TIMEOUT_MS,
            None,
        );
    }
}

/// Pure translation from an [`Output`] to the `INPUT` events that produce it.
/// Kept separate from [`emit`] so it can be unit-tested without Win32.
pub fn build_inputs(output: &Output) -> Vec<INPUT> {
    let mut inputs = Vec::new();
    match output {
        Output::Romaji(s) => {
            for c in s.chars() {
                let vk = match c {
                    'a'..='z' => Some(0x41 + (c as u16 - 'a' as u16)),
                    '-' => Some(VK_OEM_MINUS),
                    ',' => Some(VK_OEM_COMMA),
                    '.' => Some(VK_OEM_PERIOD),
                    '/' => Some(VK_OEM_2),
                    _ => None,
                };
                if let Some(vk) = vk {
                    inputs.push(key_input(vk, NO_FLAGS));
                    inputs.push(key_input(vk, KEYEVENTF_KEYUP));
                    continue;
                }
                // Shifted symbols: hold Shift around the base key.
                let shifted_vk = match c {
                    '?' => Some(VK_OEM_2),
                    '!' => Some(VK_1),
                    _ => None,
                };
                if let Some(vk) = shifted_vk {
                    inputs.push(key_input(VK_SHIFT, NO_FLAGS));
                    inputs.push(key_input(vk, NO_FLAGS));
                    inputs.push(key_input(vk, KEYEVENTF_KEYUP));
                    inputs.push(key_input(VK_SHIFT, KEYEVENTF_KEYUP));
                }
            }
        }
        Output::Unicode(s) => {
            for unit in s.encode_utf16() {
                inputs.push(unicode_input(unit, KEYEVENTF_UNICODE));
                inputs.push(unicode_input(unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP));
            }
        }
        Output::Vk { vk, count } => {
            let extended = matches!(*vk, VK_LEFT | VK_RIGHT);
            let (down_flags, up_flags) = if extended {
                (
                    KEYEVENTF_EXTENDEDKEY,
                    KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP,
                )
            } else {
                (NO_FLAGS, KEYEVENTF_KEYUP)
            };
            for _ in 0..*count {
                inputs.push(key_input(*vk, down_flags));
                inputs.push(key_input(*vk, up_flags));
            }
        }
        Output::EmojiPicker => {
            inputs.push(key_input(VK_LWIN, NO_FLAGS));
            inputs.push(key_input(VK_OEM_PERIOD, NO_FLAGS));
            inputs.push(key_input(VK_OEM_PERIOD, KEYEVENTF_KEYUP));
            inputs.push(key_input(VK_LWIN, KEYEVENTF_KEYUP));
        }
        Output::SwitchTab(_) => {}
    }
    inputs
}

/// Pure translation from a [`KeyChord`] to the `INPUT` events that produce it:
/// modifiers down in the chord's order, the key down and up, then the
/// modifiers up in reverse order. Kept separate from [`send_chord`] so it can
/// be unit-tested without Win32.
pub fn build_chord_inputs(chord: &KeyChord) -> Vec<INPUT> {
    let (down_flags, up_flags) = if chord.extended {
        (
            KEYEVENTF_EXTENDEDKEY,
            KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP,
        )
    } else {
        (NO_FLAGS, KEYEVENTF_KEYUP)
    };

    let mut inputs = Vec::with_capacity(chord.modifiers.len() * 2 + 2);
    for vk in &chord.modifiers {
        inputs.push(key_input(*vk, NO_FLAGS));
    }
    inputs.push(key_input(chord.vk, down_flags));
    inputs.push(key_input(chord.vk, up_flags));
    for vk in chord.modifiers.iter().rev() {
        inputs.push(key_input(*vk, KEYEVENTF_KEYUP));
    }
    inputs
}

/// What kind of output this is, for the log (never the text itself).
fn output_kind(output: &Output) -> String {
    match output {
        Output::Romaji(text) => format!("romaji len={}", text.chars().count()),
        Output::Unicode(text) => format!("unicode len={}", text.chars().count()),
        Output::Vk { vk, count } => format!("vk={vk:#x} count={count}"),
        Output::SwitchTab(_) => "switch-tab".to_owned(),
        Output::EmojiPicker => "emoji-picker".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key_of(input: &INPUT) -> KEYBDINPUT {
        // Safety: every input built here is a keyboard event.
        unsafe { input.Anonymous.ki }
    }

    #[test]
    fn romaji_maps_letters_to_virtual_keys() {
        let inputs = build_inputs(&Output::Romaji("ka".to_string()));
        assert_eq!(inputs.len(), 4);
        let vks: Vec<u16> = inputs.iter().map(|i| key_of(i).wVk.0).collect();
        assert_eq!(vks, vec![0x4B, 0x4B, 0x41, 0x41]);
        assert!(!key_of(&inputs[0]).dwFlags.contains(KEYEVENTF_KEYUP));
        assert!(key_of(&inputs[1]).dwFlags.contains(KEYEVENTF_KEYUP));
        assert!(!key_of(&inputs[2]).dwFlags.contains(KEYEVENTF_KEYUP));
        assert!(key_of(&inputs[3]).dwFlags.contains(KEYEVENTF_KEYUP));
    }

    #[test]
    fn romaji_maps_question_mark_to_shifted_slash() {
        let inputs = build_inputs(&Output::Romaji("?".to_string()));
        assert_eq!(inputs.len(), 4);
        let expected = [
            (VK_SHIFT, false),
            (VK_OEM_2, false),
            (VK_OEM_2, true),
            (VK_SHIFT, true),
        ];
        for (input, (vk, is_up)) in inputs.iter().zip(expected) {
            let ki = key_of(input);
            assert_eq!(ki.wVk.0, vk);
            assert_eq!(ki.dwFlags.contains(KEYEVENTF_KEYUP), is_up);
        }
    }

    #[test]
    fn romaji_maps_comma_to_oem_comma() {
        let inputs = build_inputs(&Output::Romaji(",".to_string()));
        assert_eq!(inputs.len(), 2);
        assert_eq!(key_of(&inputs[0]).wVk.0, VK_OEM_COMMA);
        assert!(!key_of(&inputs[0]).dwFlags.contains(KEYEVENTF_KEYUP));
        assert_eq!(key_of(&inputs[1]).wVk.0, VK_OEM_COMMA);
        assert!(key_of(&inputs[1]).dwFlags.contains(KEYEVENTF_KEYUP));
    }

    #[test]
    fn romaji_maps_exclamation_to_shifted_one() {
        let inputs = build_inputs(&Output::Romaji("!".to_string()));
        assert_eq!(inputs.len(), 4);
        let vks: Vec<u16> = inputs.iter().map(|i| key_of(i).wVk.0).collect();
        assert_eq!(vks, vec![VK_SHIFT, VK_1, VK_1, VK_SHIFT]);
        let flags: Vec<bool> = inputs
            .iter()
            .map(|i| key_of(i).dwFlags.contains(KEYEVENTF_KEYUP))
            .collect();
        assert_eq!(flags, vec![false, false, true, true]);
    }

    #[test]
    fn emoji_picker_sends_win_period() {
        let inputs = build_inputs(&Output::EmojiPicker);
        let events: Vec<(u16, bool)> = inputs
            .iter()
            .map(|i| (key_of(i).wVk.0, key_of(i).dwFlags.contains(KEYEVENTF_KEYUP)))
            .collect();
        assert_eq!(
            events,
            vec![
                (VK_LWIN, false),
                (VK_OEM_PERIOD, false),
                (VK_OEM_PERIOD, true),
                (VK_LWIN, true),
            ]
        );
    }

    #[test]
    fn unicode_uses_scan_code() {
        let inputs = build_inputs(&Output::Unicode("あ".to_string()));
        assert_eq!(inputs.len(), 2);
        for input in &inputs {
            let ki = key_of(input);
            assert!(ki.dwFlags.contains(KEYEVENTF_UNICODE));
            assert_eq!(ki.wScan, 0x3042);
        }
    }

    #[test]
    fn shift_chord_holds_shift_around_the_key() {
        let chord = KeyChord {
            modifiers: vec![crate::fullkb::VK_SHIFT],
            vk: 0x41,
            extended: false,
        };
        let inputs = build_chord_inputs(&chord);
        let events: Vec<(u16, bool)> = inputs
            .iter()
            .map(|i| {
                let ki = key_of(i);
                (ki.wVk.0, ki.dwFlags.contains(KEYEVENTF_KEYUP))
            })
            .collect();
        assert_eq!(
            events,
            vec![
                (crate::fullkb::VK_SHIFT, false),
                (0x41, false),
                (0x41, true),
                (crate::fullkb::VK_SHIFT, true),
            ]
        );
    }

    #[test]
    fn chord_with_two_modifiers_releases_them_in_reverse() {
        let chord = KeyChord {
            modifiers: vec![crate::fullkb::VK_SHIFT, crate::fullkb::VK_CONTROL],
            vk: 0x41,
            extended: true,
        };
        let inputs = build_chord_inputs(&chord);
        let events: Vec<(u16, KEYBD_EVENT_FLAGS)> = inputs
            .iter()
            .map(|i| (key_of(i).wVk.0, key_of(i).dwFlags))
            .collect();
        assert_eq!(
            events,
            vec![
                (crate::fullkb::VK_SHIFT, NO_FLAGS),
                (crate::fullkb::VK_CONTROL, NO_FLAGS),
                (0x41, KEYEVENTF_EXTENDEDKEY),
                (0x41, KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP),
                (crate::fullkb::VK_CONTROL, KEYEVENTF_KEYUP),
                (crate::fullkb::VK_SHIFT, KEYEVENTF_KEYUP),
            ]
        );
    }
}
