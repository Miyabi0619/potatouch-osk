//! Pure decision logic: what a key action should emit. No Win32 calls here.
//! Owner: worker A. Interface is fixed; do not change signatures.

use crate::layout::{Action, SystemKey};
use crate::romaji::kana_to_romaji;

/// `VK_BACK` (Backspace).
const VK_BACK: u16 = 0x08;
/// `VK_RETURN`.
const VK_RETURN: u16 = 0x0D;
/// `VK_SPACE`.
const VK_SPACE: u16 = 0x20;
/// `VK_LEFT` (arrow left).
const VK_LEFT: u16 = 0x25;
/// `VK_RIGHT` (arrow right).
const VK_RIGHT: u16 = 0x27;

/// System tab identifier of the emoji tab.
const EMOJI_TAB: &str = "emoji_tab";

/// One unit of output produced by pressing a key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Output {
    /// ASCII romaji sent as virtual-key presses (IME converts it).
    Romaji(String),
    /// Text sent with KEYEVENTF_UNICODE.
    Unicode(String),
    /// A virtual key pressed `count` times.
    Vk { vk: u16, count: u32 },
    /// Switch the keyboard to the layout with this identifier.
    SwitchTab(String),
    /// Open the emoji panel. The keyboard window shows its own panel;
    /// `sender` alone would open the Windows emoji picker (Win + `.`).
    EmojiPicker,
}

/// Converts a custard action into outputs. `language` is the layout's
/// `language` field (e.g. "ja_JP", "en_US").
pub fn plan_action(action: &Action, language: &str) -> Vec<Output> {
    match action {
        Action::Input { text } => plan_input(text, language),
        Action::Delete { count } => {
            if *count > 0 {
                vec![Output::Vk {
                    vk: VK_BACK,
                    count: *count as u32,
                }]
            } else {
                Vec::new()
            }
        }
        Action::MoveCursor { count } => match count.signum() {
            -1 => vec![Output::Vk {
                vk: VK_LEFT,
                count: count.unsigned_abs(),
            }],
            1 => vec![Output::Vk {
                vk: VK_RIGHT,
                count: count.unsigned_abs(),
            }],
            _ => Vec::new(),
        },
        Action::MoveTab {
            tab_type,
            identifier,
        } => match crate::layout::resolve_tab(tab_type, identifier) {
            Some(id) => vec![Output::SwitchTab(id.to_string())],
            // The emoji tab is the native emoji panel, not a custard layout.
            None if tab_type == "system" && identifier == EMOJI_TAB => {
                vec![Output::EmojiPicker]
            }
            None => Vec::new(),
        },
        // Handled by the long-press engine; a plain press does nothing.
        Action::ToggleCursorBar | Action::Unknown => Vec::new(),
    }
}

/// Plans the outputs for an `input` action. Japanese layouts send the
/// concatenated romaji of every kana; anything else is sent verbatim.
fn plan_input(text: &str, language: &str) -> Vec<Output> {
    if text.is_empty() {
        return Vec::new();
    }
    if language.starts_with("ja") {
        let mut romaji = String::new();
        let mut all_kana = true;
        for c in text.chars() {
            match kana_to_romaji(c) {
                Some(r) => romaji.push_str(r),
                None => {
                    all_kana = false;
                    break;
                }
            }
        }
        if all_kana {
            return vec![Output::Romaji(romaji)];
        }
    }
    vec![Output::Unicode(text.to_string())]
}

/// Converts a system key press into outputs.
pub fn plan_system(key: &SystemKey, _language: &str) -> Vec<Output> {
    match key {
        SystemKey::Enter => vec![Output::Vk {
            vk: VK_RETURN,
            count: 1,
        }],
        SystemKey::NextCandidate => vec![Output::Vk {
            vk: VK_SPACE,
            count: 1,
        }],
        // 小゛゜ and 、。？！ depend on the pending kana, so the composer
        // (`compose.rs`) handles them before this is reached.
        SystemKey::FlickKogaki | SystemKey::FlickKutoten | SystemKey::Unknown => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ja_kana_becomes_romaji() {
        let action = Action::Input {
            text: "か".to_string(),
        };
        assert_eq!(
            plan_action(&action, "ja_JP"),
            vec![Output::Romaji("ka".to_string())]
        );
    }

    #[test]
    fn ja_non_kana_becomes_unicode() {
        let action = Action::Input {
            text: "「".to_string(),
        };
        assert_eq!(
            plan_action(&action, "ja_JP"),
            vec![Output::Unicode("「".to_string())]
        );
    }

    #[test]
    fn en_text_becomes_unicode() {
        let action = Action::Input {
            text: "q".to_string(),
        };
        assert_eq!(
            plan_action(&action, "en_US"),
            vec![Output::Unicode("q".to_string())]
        );
    }

    #[test]
    fn delete_one_sends_backspace() {
        let action = Action::Delete { count: 1 };
        assert_eq!(
            plan_action(&action, "ja_JP"),
            vec![Output::Vk { vk: 0x08, count: 1 }]
        );
    }

    #[test]
    fn move_cursor_left() {
        let action = Action::MoveCursor { count: -1 };
        assert_eq!(
            plan_action(&action, "en_US"),
            vec![Output::Vk { vk: 0x25, count: 1 }]
        );
    }

    #[test]
    fn move_tab_system() {
        let action = Action::MoveTab {
            tab_type: "system".to_string(),
            identifier: "flick_numbersymbols".to_string(),
        };
        assert_eq!(
            plan_action(&action, "ja_JP"),
            vec![Output::SwitchTab("gboard_ja_symbols1".to_string())]
        );
    }

    #[test]
    fn move_tab_custom() {
        let action = Action::MoveTab {
            tab_type: "custom".to_string(),
            identifier: "gboard_en_lower".to_string(),
        };
        assert_eq!(
            plan_action(&action, "en_US"),
            vec![Output::SwitchTab("gboard_en_lower".to_string())]
        );
    }

    #[test]
    fn move_tab_emoji_opens_picker() {
        let action = Action::MoveTab {
            tab_type: "system".to_string(),
            identifier: "emoji_tab".to_string(),
        };
        assert_eq!(plan_action(&action, "ja_JP"), vec![Output::EmojiPicker]);
    }

    #[test]
    fn move_tab_unknown_system_tab_is_empty() {
        let action = Action::MoveTab {
            tab_type: "system".to_string(),
            identifier: "mystery_tab".to_string(),
        };
        assert!(plan_action(&action, "ja_JP").is_empty());
    }

    #[test]
    fn system_enter() {
        assert_eq!(
            plan_system(&SystemKey::Enter, "ja_JP"),
            vec![Output::Vk { vk: 0x0D, count: 1 }]
        );
    }

    #[test]
    fn system_next_candidate() {
        assert_eq!(
            plan_system(&SystemKey::NextCandidate, "ja_JP"),
            vec![Output::Vk { vk: 0x20, count: 1 }]
        );
    }
}
