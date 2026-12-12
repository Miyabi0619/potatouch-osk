//! Japanese JIS 106/109 full keyboard data, its geometry and its
//! sticky-modifier state machine. PURE module: no Win32 calls, virtual-key
//! codes are plain `u16` constants.

use crate::layout::{contains, RectF};

/// `VK_BACK` (Backspace).
pub const VK_BACK: u16 = 0x08;
/// `VK_TAB`.
pub const VK_TAB: u16 = 0x09;
/// `VK_RETURN` (Enter).
pub const VK_RETURN: u16 = 0x0D;
/// `VK_SHIFT`.
pub const VK_SHIFT: u16 = 0x10;
/// `VK_CONTROL`.
pub const VK_CONTROL: u16 = 0x11;
/// `VK_MENU` (Alt).
pub const VK_MENU: u16 = 0x12;
/// `VK_ESCAPE` (Esc).
pub const VK_ESCAPE: u16 = 0x1B;
/// `VK_SPACE`.
pub const VK_SPACE: u16 = 0x20;
/// `VK_LEFT` (arrow left).
pub const VK_LEFT: u16 = 0x25;
/// `VK_UP` (arrow up).
pub const VK_UP: u16 = 0x26;
/// `VK_RIGHT` (arrow right).
pub const VK_RIGHT: u16 = 0x27;
/// `VK_DOWN` (arrow down).
pub const VK_DOWN: u16 = 0x28;
/// `VK_DELETE` (Del), an extended key.
pub const VK_DELETE: u16 = 0x2E;
/// `VK_LWIN` (left Windows key).
pub const VK_LWIN: u16 = 0x5B;
/// `VK_F1`, the first of the twelve consecutive function keys.
pub const VK_F1: u16 = 0x70;

/// One of the four sticky modifiers of the full keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Modifier {
    /// Shift.
    Shift,
    /// Control.
    Ctrl,
    /// Alt (`VK_MENU`).
    Alt,
    /// Left Windows key.
    Win,
}

/// What a full-keyboard key does when pressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FullKind {
    /// A virtual-key press; `extended` marks keys that need the extended flag.
    Key { vk: u16, extended: bool },
    /// Toggles the sticky latch of a modifier.
    Modifier(Modifier),
    /// Switches the keyboard to the flick layout.
    SwitchToFlick,
}

/// One key of the full keyboard.
#[derive(Debug, Clone, Copy)]
pub struct FullKey {
    /// Text drawn on the key cap.
    pub label: &'static str,
    /// Text drawn when Shift is active, if it differs from `label`.
    pub shift_label: Option<&'static str>,
    /// Behaviour of the key.
    pub kind: FullKind,
    /// Width in quarter-key units (4 = one normal key).
    pub width: u8,
}

impl FullKey {
    /// Text to draw on the key cap: the shift label while Shift is active.
    pub fn display_label(&self, shift: bool) -> &'static str {
        match self.shift_label {
            Some(label) if shift => label,
            _ => self.label,
        }
    }

    /// Whether holding the key repeats it (BackSpace and the arrows).
    pub fn repeats(&self) -> bool {
        matches!(
            self.kind,
            FullKind::Key { vk, .. } if matches!(vk, VK_BACK | VK_LEFT | VK_UP | VK_RIGHT | VK_DOWN)
        )
    }

    /// Whether the key is drawn in the darker "special" colour: everything
    /// except the character keys and Space.
    pub fn is_special(&self) -> bool {
        match self.kind {
            FullKind::Modifier(_) | FullKind::SwitchToFlick => true,
            FullKind::Key { vk, .. } => !matches!(
                vk,
                VK_SPACE | 0x30..=0x39 | 0x41..=0x5A | 0xBA..=0xC0 | 0xDB..=0xDE | 0xE2
            ),
        }
    }
}

/// Builds a plain, non-extended key without a shift label.
const fn key(label: &'static str, vk: u16, width: u8) -> FullKey {
    FullKey {
        label,
        shift_label: None,
        kind: FullKind::Key {
            vk,
            extended: false,
        },
        width,
    }
}

/// Builds a plain, non-extended key with a shift label.
const fn key_shift(label: &'static str, shift_label: &'static str, vk: u16, width: u8) -> FullKey {
    FullKey {
        label,
        shift_label: Some(shift_label),
        kind: FullKind::Key {
            vk,
            extended: false,
        },
        width,
    }
}

/// Builds an extended key without a shift label.
const fn key_ext(label: &'static str, vk: u16, width: u8) -> FullKey {
    FullKey {
        label,
        shift_label: None,
        kind: FullKind::Key { vk, extended: true },
        width,
    }
}

/// Builds a sticky-modifier key.
const fn mod_key(label: &'static str, m: Modifier, width: u8) -> FullKey {
    FullKey {
        label,
        shift_label: None,
        kind: FullKind::Modifier(m),
        width,
    }
}

/// Row 0: Esc, F1..F12, Del.
static ROW0: [FullKey; 14] = [
    key("Esc", VK_ESCAPE, 8),
    key("F1", VK_F1, 4),
    key("F2", VK_F1 + 1, 4),
    key("F3", VK_F1 + 2, 4),
    key("F4", VK_F1 + 3, 4),
    key("F5", VK_F1 + 4, 4),
    key("F6", VK_F1 + 5, 4),
    key("F7", VK_F1 + 6, 4),
    key("F8", VK_F1 + 7, 4),
    key("F9", VK_F1 + 8, 4),
    key("F10", VK_F1 + 9, 4),
    key("F11", VK_F1 + 10, 4),
    key("F12", VK_F1 + 11, 4),
    key_ext("Del", VK_DELETE, 4),
];

/// Row 1: Zenkaku/Hankaku, number row, BS.
static ROW1: [FullKey; 15] = [
    key("半/全", 0x19, 4),
    key_shift("1", "!", 0x31, 4),
    key_shift("2", "\"", 0x32, 4),
    key_shift("3", "#", 0x33, 4),
    key_shift("4", "$", 0x34, 4),
    key_shift("5", "%", 0x35, 4),
    key_shift("6", "&", 0x36, 4),
    key_shift("7", "'", 0x37, 4),
    key_shift("8", "(", 0x38, 4),
    key_shift("9", ")", 0x39, 4),
    key("0", 0x30, 4),
    key_shift("-", "=", 0xBD, 4),
    key_shift("^", "~", 0xDE, 4),
    key_shift("¥", "|", 0xDC, 4),
    key("BS", VK_BACK, 4),
];

/// Row 2: Tab, Q..P, `@`, `[`, Enter.
static ROW2: [FullKey; 14] = [
    key("Tab", VK_TAB, 6),
    key("Q", 0x51, 4),
    key("W", 0x57, 4),
    key("E", 0x45, 4),
    key("R", 0x52, 4),
    key("T", 0x54, 4),
    key("Y", 0x59, 4),
    key("U", 0x55, 4),
    key("I", 0x49, 4),
    key("O", 0x4F, 4),
    key("P", 0x50, 4),
    key_shift("@", "`", 0xC0, 4),
    key_shift("[", "{", 0xDB, 4),
    key("Enter", VK_RETURN, 6),
];

/// Row 3: Eisu, A..L, `;`, `:`, `]`, Enter.
static ROW3: [FullKey; 14] = [
    key("英数", 0x14, 7),
    key("A", 0x41, 4),
    key("S", 0x53, 4),
    key("D", 0x44, 4),
    key("F", 0x46, 4),
    key("G", 0x47, 4),
    key("H", 0x48, 4),
    key("J", 0x4A, 4),
    key("K", 0x4B, 4),
    key("L", 0x4C, 4),
    key_shift(";", "+", 0xBB, 4),
    key_shift(":", "*", 0xBA, 4),
    key_shift("]", "}", 0xDD, 4),
    key("Enter", VK_RETURN, 5),
];

/// Row 4: Shift, Z..M, `,`, `.`, `/`, `\`, Shift.
static ROW4: [FullKey; 13] = [
    mod_key("Shift", Modifier::Shift, 8),
    key("Z", 0x5A, 4),
    key("X", 0x58, 4),
    key("C", 0x43, 4),
    key("V", 0x56, 4),
    key("B", 0x42, 4),
    key("N", 0x4E, 4),
    key("M", 0x4D, 4),
    key_shift(",", "<", 0xBC, 4),
    key_shift(".", ">", 0xBE, 4),
    key_shift("/", "?", 0xBF, 4),
    key_shift("\\", "_", 0xE2, 4),
    mod_key("Shift", Modifier::Shift, 8),
];

/// Row 5: modifiers, Japanese keys, Space, arrows, flick switch.
static ROW5: [FullKey; 12] = [
    mod_key("Ctrl", Modifier::Ctrl, 5),
    mod_key("Win", Modifier::Win, 4),
    mod_key("Alt", Modifier::Alt, 4),
    key("無変換", 0x1D, 5),
    key("Space", VK_SPACE, 13),
    key("変換", 0x1C, 5),
    key("かな", 0xF2, 4),
    key_ext("←", VK_LEFT, 4),
    key_ext("↑", VK_UP, 4),
    key_ext("↓", VK_DOWN, 4),
    key_ext("→", VK_RIGHT, 4),
    FullKey {
        label: "フリック",
        shift_label: None,
        kind: FullKind::SwitchToFlick,
        width: 4,
    },
];

/// All keys of the full keyboard, row by row.
static ROWS: [&[FullKey]; 6] = [&ROW0, &ROW1, &ROW2, &ROW3, &ROW4, &ROW5];

/// The keyboard rows. Every row is exactly 60 quarter-key units wide.
pub fn rows() -> &'static [&'static [FullKey]] {
    &ROWS
}

/// Width of every row in quarter-key units.
pub const ROW_UNITS: u32 = 60;

/// The key at `row`, `col`.
pub fn key_at(row: usize, col: usize) -> Option<&'static FullKey> {
    rows().get(row)?.get(col)
}

/// Full cell of the key at `row`, `col` in a key area of `width` x `height`
/// pixels (no drawing gap). Rows share the height evenly; inside a row the
/// keys share the width by their quarter-unit widths.
pub fn cell(row: usize, col: usize, width: f32, height: f32) -> Option<RectF> {
    let keys = rows().get(row)?;
    let key = keys.get(col)?;
    let unit = width / ROW_UNITS as f32;
    let row_height = height / rows().len() as f32;
    let before: u32 = keys[..col].iter().map(|k| u32::from(k.width)).sum();
    Some(RectF {
        x: before as f32 * unit,
        y: row as f32 * row_height,
        w: f32::from(key.width) * unit,
        h: row_height,
    })
}

/// The `(row, col)` of the key whose cell contains `(x, y)`.
pub fn hit_test(x: f32, y: f32, width: f32, height: f32) -> Option<(usize, usize)> {
    rows().iter().enumerate().find_map(|(row, keys)| {
        (0..keys.len()).find_map(|col| {
            let rect = cell(row, col, width, height)?;
            contains(rect, x, y).then_some((row, col))
        })
    })
}

/// Sticky latch of one modifier.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Latch {
    /// Not latched.
    #[default]
    Off,
    /// Applies to the next key press only.
    Once,
    /// Applies until tapped again.
    Locked,
}

/// Sticky state of the four modifiers.
#[derive(Debug, Default, Clone)]
pub struct Sticky {
    /// Shift latch.
    shift: Latch,
    /// Ctrl latch.
    ctrl: Latch,
    /// Alt latch.
    alt: Latch,
    /// Win latch.
    win: Latch,
}

/// A virtual-key press together with the modifiers that apply to it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyChord {
    /// Active modifier VK codes, in the order Shift, Ctrl, Alt, Win.
    pub modifiers: Vec<u16>,
    /// The pressed key.
    pub vk: u16,
    /// Whether the key needs the extended flag.
    pub extended: bool,
}

/// Every modifier, in the order chords list them.
const MODIFIERS: [Modifier; 4] = [
    Modifier::Shift,
    Modifier::Ctrl,
    Modifier::Alt,
    Modifier::Win,
];

impl Sticky {
    /// Cycles the latch of `m`: `Off` -> `Once` -> `Locked` -> `Off`.
    pub fn tap_modifier(&mut self, m: Modifier) {
        let latch = self.latch_mut(m);
        *latch = match *latch {
            Latch::Off => Latch::Once,
            Latch::Once => Latch::Locked,
            Latch::Locked => Latch::Off,
        };
    }

    /// Current latch of `m`.
    pub fn state(&self, m: Modifier) -> Latch {
        *self.latch(m)
    }

    /// Builds the chord for pressing `vk` while the sticky modifiers apply,
    /// then clears every `Once` latch. `Locked` latches stay latched.
    pub fn press_key(&mut self, vk: u16, extended: bool) -> KeyChord {
        let mut modifiers = Vec::new();
        for (m, vk_code) in [
            (Modifier::Shift, VK_SHIFT),
            (Modifier::Ctrl, VK_CONTROL),
            (Modifier::Alt, VK_MENU),
            (Modifier::Win, VK_LWIN),
        ] {
            if self.state(m) != Latch::Off {
                modifiers.push(vk_code);
            }
        }
        for m in MODIFIERS {
            if *self.latch(m) == Latch::Once {
                *self.latch_mut(m) = Latch::Off;
            }
        }
        KeyChord {
            modifiers,
            vk,
            extended,
        }
    }

    /// Clears every latch.
    pub fn reset(&mut self) {
        for m in MODIFIERS {
            *self.latch_mut(m) = Latch::Off;
        }
    }

    /// Whether Shift is latched (`Once` or `Locked`).
    pub fn shift_active(&self) -> bool {
        self.state(Modifier::Shift) != Latch::Off
    }

    /// Immutable latch of `m`.
    fn latch(&self, m: Modifier) -> &Latch {
        match m {
            Modifier::Shift => &self.shift,
            Modifier::Ctrl => &self.ctrl,
            Modifier::Alt => &self.alt,
            Modifier::Win => &self.win,
        }
    }

    /// Mutable latch of `m`.
    fn latch_mut(&mut self, m: Modifier) -> &mut Latch {
        match m {
            Modifier::Shift => &mut self.shift,
            Modifier::Ctrl => &mut self.ctrl,
            Modifier::Alt => &mut self.alt,
            Modifier::Win => &mut self.win,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every row must fill exactly one keyboard width of 60 quarter units.
    #[test]
    fn every_row_is_sixty_units_wide() {
        for (index, row) in rows().iter().enumerate() {
            let total: u32 = row.iter().map(|k| u32::from(k.width)).sum();
            assert_eq!(total, 60, "row {index} is {total} units wide");
        }
    }

    #[test]
    fn six_rows() {
        assert_eq!(rows().len(), 6);
    }

    #[test]
    fn two_shift_modifier_keys() {
        let count = rows()
            .iter()
            .flat_map(|row| row.iter())
            .filter(|k| k.kind == FullKind::Modifier(Modifier::Shift))
            .count();
        assert_eq!(count, 2);
    }

    #[test]
    fn function_keys_f1_to_f12() {
        let row = rows()[0];
        for (index, vk) in (0x70u16..=0x7B).enumerate() {
            let key = &row[index + 1];
            assert_eq!(key.label, format!("F{}", index + 1));
            assert_eq!(
                key.kind,
                FullKind::Key {
                    vk,
                    extended: false
                }
            );
            assert_eq!(key.shift_label, None);
        }
    }

    #[test]
    fn shift_once_applies_to_one_press() {
        let mut sticky = Sticky::default();
        assert!(!sticky.shift_active());
        sticky.tap_modifier(Modifier::Shift);
        assert_eq!(sticky.state(Modifier::Shift), Latch::Once);
        assert!(sticky.shift_active());

        let chord = sticky.press_key(0x41, false);
        assert_eq!(
            chord,
            KeyChord {
                modifiers: vec![VK_SHIFT],
                vk: 0x41,
                extended: false,
            }
        );
        assert_eq!(sticky.state(Modifier::Shift), Latch::Off);
        assert!(sticky.press_key(0x41, false).modifiers.is_empty());
    }

    #[test]
    fn shift_locked_persists() {
        let mut sticky = Sticky::default();
        sticky.tap_modifier(Modifier::Shift);
        sticky.tap_modifier(Modifier::Shift);
        assert_eq!(sticky.state(Modifier::Shift), Latch::Locked);

        for _ in 0..2 {
            assert_eq!(sticky.press_key(0x41, false).modifiers, vec![VK_SHIFT]);
            assert_eq!(sticky.state(Modifier::Shift), Latch::Locked);
        }

        sticky.tap_modifier(Modifier::Shift);
        assert_eq!(sticky.state(Modifier::Shift), Latch::Off);
        assert!(!sticky.shift_active());
        assert!(sticky.press_key(0x41, false).modifiers.is_empty());
    }

    #[test]
    fn ctrl_then_shift_orders_modifiers() {
        let mut sticky = Sticky::default();
        sticky.tap_modifier(Modifier::Ctrl);
        sticky.tap_modifier(Modifier::Shift);

        let chord = sticky.press_key(0x41, false);
        assert_eq!(chord.modifiers, vec![VK_SHIFT, VK_CONTROL]);
        assert_eq!(chord.vk, 0x41);
        assert_eq!(sticky.state(Modifier::Ctrl), Latch::Off);
        assert_eq!(sticky.state(Modifier::Shift), Latch::Off);
    }

    #[test]
    fn reset_clears_every_latch() {
        let mut sticky = Sticky::default();
        sticky.tap_modifier(Modifier::Shift);
        sticky.tap_modifier(Modifier::Shift);
        sticky.tap_modifier(Modifier::Ctrl);
        sticky.tap_modifier(Modifier::Alt);
        sticky.tap_modifier(Modifier::Win);

        sticky.reset();
        for m in MODIFIERS {
            assert_eq!(sticky.state(m), Latch::Off);
        }
        assert!(sticky.press_key(0x41, false).modifiers.is_empty());
    }

    #[test]
    fn cells_tile_the_key_area() {
        let (width, height) = (1200.0, 600.0);
        for (row, keys) in rows().iter().enumerate() {
            let mut x = 0.0;
            for col in 0..keys.len() {
                let rect = cell(row, col, width, height).unwrap();
                assert!((rect.x - x).abs() < 1e-3, "row {row} col {col}");
                assert!((rect.y - row as f32 * 100.0).abs() < 1e-3);
                assert!((rect.h - 100.0).abs() < 1e-3);
                x = rect.x + rect.w;
            }
            assert!((x - width).abs() < 1e-2, "row {row} ends at {x}");
        }
        assert!(cell(6, 0, width, height).is_none());
        assert!(cell(0, 14, width, height).is_none());
    }

    #[test]
    fn hit_test_finds_keys() {
        let (width, height) = (1200.0, 600.0);
        // Unit = 20 px, rows are 100 px tall. Esc spans 8 units = 160 px.
        assert_eq!(hit_test(10.0, 10.0, width, height), Some((0, 0)));
        assert_eq!(hit_test(170.0, 10.0, width, height), Some((0, 1)));
        // Row 4 starts with an 8-unit Shift, then Z.
        let z = hit_test(170.0, 450.0, width, height).unwrap();
        assert_eq!(key_at(z.0, z.1).unwrap().label, "Z");
        assert_eq!(hit_test(1199.0, 599.0, width, height), Some((5, 11)));
        assert_eq!(hit_test(-1.0, 10.0, width, height), None);
        assert_eq!(hit_test(10.0, 600.0, width, height), None);
    }

    #[test]
    fn only_backspace_and_arrows_repeat() {
        let repeating: Vec<&str> = rows()
            .iter()
            .flat_map(|row| row.iter())
            .filter(|k| k.repeats())
            .map(|k| k.label)
            .collect();
        assert_eq!(repeating, vec!["BS", "←", "↑", "↓", "→"]);
    }

    #[test]
    fn character_keys_are_not_special() {
        for label in ["A", "1", "-", "@", ";", "\\", "Space"] {
            let key = rows()
                .iter()
                .flat_map(|row| row.iter())
                .find(|k| k.label == label)
                .unwrap();
            assert!(!key.is_special(), "{label}");
        }
        for label in [
            "Esc",
            "F1",
            "BS",
            "Tab",
            "Enter",
            "Shift",
            "Ctrl",
            "変換",
            "←",
            "フリック",
        ] {
            let key = rows()
                .iter()
                .flat_map(|row| row.iter())
                .find(|k| k.label == label)
                .unwrap();
            assert!(key.is_special(), "{label}");
        }
    }

    #[test]
    fn shift_label_shown_only_while_shifted() {
        let one = key_at(1, 1).unwrap();
        assert_eq!(one.display_label(false), "1");
        assert_eq!(one.display_label(true), "!");
        let q = key_at(2, 1).unwrap();
        assert_eq!(q.display_label(true), "Q");
    }

    #[test]
    fn arrows_are_extended() {
        let row = rows()[5];
        for (label, vk) in [
            ("←", VK_LEFT),
            ("↑", VK_UP),
            ("↓", VK_DOWN),
            ("→", VK_RIGHT),
        ] {
            let key = row
                .iter()
                .find(|k| k.label == label)
                .unwrap_or_else(|| panic!("missing arrow {label}"));
            assert_eq!(key.kind, FullKind::Key { vk, extended: true }, "{label}");
        }
    }
}
