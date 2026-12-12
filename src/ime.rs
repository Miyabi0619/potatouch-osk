//! IME open/close decisions (pure). The Win32 call lives in `sender.rs`.

/// Whether the IME should be open for a layout `language` ("ja_JP", "en_US").
/// `None` means the layout does not care.
pub fn open_for_language(language: &str) -> Option<bool> {
    if language.starts_with("ja") {
        Some(true)
    } else if language.starts_with("en") {
        Some(false)
    } else {
        None
    }
}

/// What to ask the IME for when the keyboard moves from a layout of language
/// `from` to one of language `to`. Staying within one language leaves the
/// IME alone, so a manual toggle by the user is not undone by a tab switch.
pub fn change_for_switch(from: &str, to: &str) -> Option<bool> {
    let wanted = open_for_language(to)?;
    (open_for_language(from) != Some(wanted)).then_some(wanted)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_decides_open_state() {
        assert_eq!(open_for_language("ja_JP"), Some(true));
        assert_eq!(open_for_language("en_US"), Some(false));
        assert_eq!(open_for_language("fr_FR"), None);
        assert_eq!(open_for_language(""), None);
    }

    #[test]
    fn switching_language_changes_ime() {
        assert_eq!(change_for_switch("ja_JP", "en_US"), Some(false));
        assert_eq!(change_for_switch("en_US", "ja_JP"), Some(true));
    }

    #[test]
    fn staying_in_one_language_keeps_ime() {
        assert_eq!(change_for_switch("en_US", "en_US"), None);
        assert_eq!(change_for_switch("ja_JP", "ja_JP"), None);
    }

    #[test]
    fn unknown_target_language_keeps_ime() {
        assert_eq!(change_for_switch("ja_JP", "fr_FR"), None);
    }
}
