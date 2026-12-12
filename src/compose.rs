//! Input engine for one key release: flick variations, multi-tap
//! (ガラケー打ち), 小゛゜, 句読点 and the ↶ key. Pure logic, no Win32.
//! Public signatures are fixed (worker Y codes against them).

use crate::action::{plan_action, plan_system, Output};
use crate::flick::FlickDir;
use crate::layout::{Action, CustomKey, Direction, Key, Layout, SystemKey, Variation};
use crate::romaji::kana_to_romaji;

/// Default multi-tap timeout in milliseconds.
pub const DEFAULT_MULTITAP_TIMEOUT_MS: u32 = 800;

/// `VK_BACK` (Backspace).
const VK_BACK: u16 = 0x08;
/// `VK_CONVERT` (変換). MS-IME converts the composition with it, or
/// reconverts (再変換) the committed text at the caret when there is none.
const VK_CONVERT: u16 = 0x1C;

/// Flick directions in the order used by the multi-tap cycle.
const CYCLE_DIRECTIONS: [Direction; 4] = [
    Direction::Left,
    Direction::Top,
    Direction::Right,
    Direction::Bottom,
];

/// In-progress multi-tap run.
#[derive(Debug)]
struct PendingMultitap {
    layout_id: String,
    key_index: usize,
    step: usize,
    last_ms: u32,
    cycle: Vec<char>,
}

/// Stateful input engine owned by the window.
#[derive(Debug)]
pub struct Composer {
    multitap: bool,
    timeout_ms: u32,
    pending: Option<PendingMultitap>,
    last_kana: Option<char>,
}

impl Composer {
    pub fn new(multitap: bool, timeout_ms: u32) -> Self {
        Self {
            multitap,
            timeout_ms,
            pending: None,
            last_kana: None,
        }
    }

    pub fn multitap(&self) -> bool {
        self.multitap
    }

    pub fn set_multitap(&mut self, on: bool) {
        self.multitap = on;
        self.reset();
    }

    /// Sets how long a tap keeps the multi-tap cycle alive.
    pub fn set_timeout_ms(&mut self, timeout_ms: u32) {
        self.timeout_ms = timeout_ms;
    }

    /// Forgets pending multi-tap / last-kana state (tab switch, hide, ...).
    pub fn reset(&mut self) {
        self.pending = None;
        self.last_kana = None;
    }

    /// Handles the release of key `key_index` of `layout` with flick
    /// direction `dir` at time `now_ms` (GetTickCount, wrapping u32).
    /// Returns the outputs to emit, in order.
    pub fn press(
        &mut self,
        layout: &Layout,
        key_index: usize,
        dir: FlickDir,
        now_ms: u32,
    ) -> Vec<Output> {
        let outputs = self.press_inner(layout, key_index, dir, now_ms);
        if outputs
            .iter()
            .any(|output| matches!(output, Output::SwitchTab(_)))
        {
            self.reset();
        }
        outputs
    }

    fn press_inner(
        &mut self,
        layout: &Layout,
        key_index: usize,
        dir: FlickDir,
        now_ms: u32,
    ) -> Vec<Output> {
        let language = layout.language.as_str();
        let Some(entry) = layout.interface.keys.get(key_index) else {
            return Vec::new();
        };
        match &entry.key {
            Key::System(key) => self.press_system(key, language, dir),
            Key::Custom(custom) => {
                self.press_custom(layout, custom, key_index, dir, language, now_ms)
            }
        }
    }

    fn press_system(&mut self, key: &SystemKey, language: &str, dir: FlickDir) -> Vec<Output> {
        match key {
            SystemKey::FlickKogaki => {
                self.pending = None;
                match self.last_kana.and_then(kogaki_next) {
                    Some(kana) => {
                        self.last_kana = Some(kana);
                        vec![
                            Output::Vk {
                                vk: VK_BACK,
                                count: 1,
                            },
                            Output::Romaji(romaji_of(kana)),
                        ]
                    }
                    None => Vec::new(),
                }
            }
            SystemKey::FlickKutoten => {
                self.reset();
                let text = match dir {
                    FlickDir::Center | FlickDir::Bottom => ",",
                    FlickDir::Left => ".",
                    FlickDir::Top => "?",
                    FlickDir::Right => "!",
                };
                vec![Output::Romaji(text.to_string())]
            }
            other => {
                self.reset();
                plan_system(other, language)
            }
        }
    }

    fn press_custom(
        &mut self,
        layout: &Layout,
        custom: &CustomKey,
        key_index: usize,
        dir: FlickDir,
        language: &str,
        now_ms: u32,
    ) -> Vec<Output> {
        // (a) A flick with a matching variation wins over multi-tap.
        if let Some(direction) = layout_direction(dir) {
            if let Some(key) = flick_key(custom, direction) {
                return self.emit_plain(key, language);
            }
        }

        // (e) The ↶ key walks an in-progress multi-tap run back one step.
        // With no run in progress it sends 変換 for reconversion (再変換).
        if has_toggle_cursor_bar(custom) {
            let timeout_ms = self.timeout_ms;
            if let Some(pending) = self
                .pending
                .as_mut()
                .filter(|pending| now_ms.wrapping_sub(pending.last_ms) <= timeout_ms)
            {
                if pending.step > 0 {
                    pending.step -= 1;
                    pending.last_ms = now_ms;
                    let kana = pending.cycle[pending.step];
                    self.last_kana = Some(kana);
                    return vec![
                        Output::Vk {
                            vk: VK_BACK,
                            count: 1,
                        },
                        Output::Romaji(romaji_of(kana)),
                    ];
                }
                // At step 0 there is nothing to step back to.
                return Vec::new();
            }
            self.reset();
            return vec![Output::Vk {
                vk: VK_CONVERT,
                count: 1,
            }];
        }

        // (b) Centre press: multi-tap for cycling kana keys, plain otherwise.
        let is_ja = language.starts_with("ja");
        if is_ja && self.multitap {
            if let Some(center) = single_kana_input(custom) {
                return self.multitap_step(layout, custom, key_index, center, now_ms);
            }
        }
        self.emit_plain(custom, language)
    }

    /// Emits the key's `press_actions` as a plain press and updates
    /// `last_kana` from a single-kana input.
    fn emit_plain(&mut self, custom: &CustomKey, language: &str) -> Vec<Output> {
        let outputs: Vec<Output> = custom
            .press_actions
            .iter()
            .flat_map(|action| plan_action(action, language))
            .collect();
        self.pending = None;
        self.last_kana = match outputs.as_slice() {
            [Output::Romaji(_)] => single_kana_input(custom),
            _ => None,
        };
        outputs
    }

    /// Advances (or restarts) the multi-tap cycle of a cycling kana key.
    fn multitap_step(
        &mut self,
        layout: &Layout,
        custom: &CustomKey,
        key_index: usize,
        center: char,
        now_ms: u32,
    ) -> Vec<Output> {
        let continuing = matches!(
            &self.pending,
            Some(pending)
                if pending.layout_id == layout.identifier
                    && pending.key_index == key_index
                    && now_ms.wrapping_sub(pending.last_ms) <= self.timeout_ms
        );

        let cycle = match &self.pending {
            Some(pending) if continuing => pending.cycle.clone(),
            _ => multitap_cycle(custom, center),
        };
        let step = if continuing {
            (self.pending.as_ref().map_or(0, |pending| pending.step) + 1) % cycle.len()
        } else {
            0
        };
        let kana = cycle[step];
        let outputs = if continuing {
            vec![
                Output::Vk {
                    vk: VK_BACK,
                    count: 1,
                },
                Output::Romaji(romaji_of(kana)),
            ]
        } else {
            vec![Output::Romaji(romaji_of(kana))]
        };

        self.pending = Some(PendingMultitap {
            layout_id: layout.identifier.clone(),
            key_index,
            step,
            last_ms: now_ms,
            cycle,
        });
        self.last_kana = Some(kana);
        outputs
    }
}

/// 濁点 / 半濁点 / 小書き toggle used by the 小゛゜ key. Cycles through the
/// voicing states of one kana and returns `None` for kana without one.
pub fn kogaki_next(c: char) -> Option<char> {
    let next = match c {
        // か行 ↔ が行
        'か' => 'が',
        'が' => 'か',
        'き' => 'ぎ',
        'ぎ' => 'き',
        'く' => 'ぐ',
        'ぐ' => 'く',
        'け' => 'げ',
        'げ' => 'け',
        'こ' => 'ご',
        'ご' => 'こ',
        // さ行 ↔ ざ行
        'さ' => 'ざ',
        'ざ' => 'さ',
        'し' => 'じ',
        'じ' => 'し',
        'す' => 'ず',
        'ず' => 'す',
        'せ' => 'ぜ',
        'ぜ' => 'せ',
        'そ' => 'ぞ',
        'ぞ' => 'そ',
        // た行 ↔ だ行
        'た' => 'だ',
        'だ' => 'た',
        'ち' => 'ぢ',
        'ぢ' => 'ち',
        'て' => 'で',
        'で' => 'て',
        'と' => 'ど',
        'ど' => 'と',
        // は行: は → ば → ぱ → は
        'は' => 'ば',
        'ば' => 'ぱ',
        'ぱ' => 'は',
        'ひ' => 'び',
        'び' => 'ぴ',
        'ぴ' => 'ひ',
        'ふ' => 'ぶ',
        'ぶ' => 'ぷ',
        'ぷ' => 'ふ',
        'へ' => 'べ',
        'べ' => 'ぺ',
        'ぺ' => 'へ',
        'ほ' => 'ぼ',
        'ぼ' => 'ぽ',
        'ぽ' => 'ほ',
        // つ → っ → づ → つ
        'つ' => 'っ',
        'っ' => 'づ',
        'づ' => 'つ',
        // う → ぅ → ゔ → う
        'う' => 'ぅ',
        'ぅ' => 'ゔ',
        'ゔ' => 'う',
        // 小書き toggles
        'あ' => 'ぁ',
        'ぁ' => 'あ',
        'い' => 'ぃ',
        'ぃ' => 'い',
        'え' => 'ぇ',
        'ぇ' => 'え',
        'お' => 'ぉ',
        'ぉ' => 'お',
        'や' => 'ゃ',
        'ゃ' => 'や',
        'ゆ' => 'ゅ',
        'ゅ' => 'ゆ',
        'よ' => 'ょ',
        'ょ' => 'よ',
        'わ' => 'ゎ',
        'ゎ' => 'わ',
        _ => return None,
    };
    Some(next)
}

/// Splits an input action text into exactly one character.
fn single_char(text: &str) -> Option<char> {
    let mut chars = text.chars();
    let c = chars.next()?;
    chars.next().is_none().then_some(c)
}

/// The key's single input text when it consists of exactly one character.
fn single_input_char(key: &CustomKey) -> Option<char> {
    match key.press_actions.as_slice() {
        [Action::Input { text }] => single_char(text),
        _ => None,
    }
}

/// The key's single input text when it is a kana the romaji table knows.
fn single_kana_input(key: &CustomKey) -> Option<char> {
    single_input_char(key).filter(|c| kana_to_romaji(*c).is_some())
}

/// Romaji for a kana already known to be in the table.
fn romaji_of(kana: char) -> String {
    kana_to_romaji(kana).unwrap_or_default().to_string()
}

/// Maps a flick result onto a layout direction; `Center` has none.
fn layout_direction(dir: FlickDir) -> Option<Direction> {
    match dir {
        FlickDir::Center => None,
        FlickDir::Left => Some(Direction::Left),
        FlickDir::Top => Some(Direction::Top),
        FlickDir::Right => Some(Direction::Right),
        FlickDir::Bottom => Some(Direction::Bottom),
    }
}

/// The flick variation body for `direction`, if the key has one.
fn flick_key(custom: &CustomKey, direction: Direction) -> Option<&CustomKey> {
    custom
        .variations
        .iter()
        .find_map(|variation| match variation {
            Variation::Flick {
                direction: Some(dir),
                key,
            } if *dir == direction => Some(key),
            _ => None,
        })
}

/// Builds the multi-tap cycle of a cycling kana key: the centre kana, the
/// flick kana in left/top/right/bottom order, then the small forms.
fn multitap_cycle(custom: &CustomKey, center: char) -> Vec<char> {
    let mut cycle = vec![center];
    for direction in CYCLE_DIRECTIONS {
        let kana = flick_key(custom, direction)
            .and_then(single_input_char)
            .filter(|c| kana_to_romaji(*c).is_some());
        if let Some(kana) = kana {
            cycle.push(kana);
        }
    }
    match center {
        'あ' => cycle.extend(['ぁ', 'ぃ', 'ぅ', 'ぇ', 'ぉ']),
        'や' => cycle.extend(['ゃ', 'ゅ', 'ょ']),
        _ => {}
    }
    cycle
}

/// Whether the key is the ↶ (cursor bar) key.
fn has_toggle_cursor_bar(custom: &CustomKey) -> bool {
    custom
        .press_actions
        .iter()
        .any(|action| matches!(action, Action::ToggleCursorBar))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::builtin;

    fn ja_layout() -> Layout {
        builtin()
            .into_iter()
            .find(|layout| layout.identifier == "gboard_ja_flick")
            .expect("gboard_ja_flick is built in")
    }

    /// First custom key whose press actions are exactly one input of `text`.
    fn key_index(layout: &Layout, text: &str) -> usize {
        layout
            .interface
            .keys
            .iter()
            .position(|entry| {
                let Key::Custom(custom) = &entry.key else {
                    return false;
                };
                matches!(custom.press_actions.as_slice(), [Action::Input { text: t }] if t == text)
            })
            .unwrap_or_else(|| panic!("no key inputs {text}"))
    }

    fn system_index(layout: &Layout, want: SystemKey) -> usize {
        layout
            .interface
            .keys
            .iter()
            .position(|entry| matches!(&entry.key, Key::System(key) if *key == want))
            .unwrap_or_else(|| panic!("no system key {want:?}"))
    }

    fn toggle_cursor_bar_index(layout: &Layout) -> usize {
        layout
            .interface
            .keys
            .iter()
            .position(|entry| match &entry.key {
                Key::Custom(custom) => has_toggle_cursor_bar(custom),
                Key::System(_) => false,
            })
            .expect("the ↶ key exists")
    }

    fn romaji(text: &str) -> Vec<Output> {
        vec![Output::Romaji(text.to_string())]
    }

    fn back_romaji(text: &str) -> Vec<Output> {
        vec![
            Output::Vk { vk: 0x08, count: 1 },
            Output::Romaji(text.to_string()),
        ]
    }

    #[test]
    fn ka_tap_cycles_through_kana() {
        let layout = ja_layout();
        let ka = key_index(&layout, "か");
        let mut composer = Composer::new(true, 800);
        assert_eq!(
            composer.press(&layout, ka, FlickDir::Center, 1000),
            romaji("ka")
        );
        let mut now = 1000;
        for expected in ["ki", "ku", "ke", "ko", "ka"] {
            now += 100;
            assert_eq!(
                composer.press(&layout, ka, FlickDir::Center, now),
                back_romaji(expected),
                "tap at {now}ms"
            );
        }
    }

    #[test]
    fn timeout_can_be_changed() {
        let layout = ja_layout();
        let ka = key_index(&layout, "か");
        let mut composer = Composer::new(true, 800);
        composer.set_timeout_ms(2000);
        assert_eq!(
            composer.press(&layout, ka, FlickDir::Center, 1000),
            romaji("ka")
        );
        assert_eq!(
            composer.press(&layout, ka, FlickDir::Center, 2900),
            back_romaji("ki")
        );
        composer.set_timeout_ms(300);
        assert_eq!(
            composer.press(&layout, ka, FlickDir::Center, 3300),
            romaji("ka")
        );
    }

    #[test]
    fn ka_tap_after_timeout_restarts() {
        let layout = ja_layout();
        let ka = key_index(&layout, "か");
        let mut composer = Composer::new(true, 800);
        assert_eq!(
            composer.press(&layout, ka, FlickDir::Center, 1000),
            romaji("ka")
        );
        assert_eq!(
            composer.press(&layout, ka, FlickDir::Center, 1000 + 1000),
            romaji("ka")
        );
    }

    #[test]
    fn multitap_disabled_always_emits_first_kana() {
        let layout = ja_layout();
        let ka = key_index(&layout, "か");
        let mut composer = Composer::new(false, 800);
        assert_eq!(
            composer.press(&layout, ka, FlickDir::Center, 1000),
            romaji("ka")
        );
        assert_eq!(
            composer.press(&layout, ka, FlickDir::Center, 1100),
            romaji("ka")
        );
        assert_eq!(
            composer.press(&layout, ka, FlickDir::Center, 1200),
            romaji("ka")
        );
    }

    #[test]
    fn ka_flick_top_emits_ku() {
        let layout = ja_layout();
        let ka = key_index(&layout, "か");
        let mut composer = Composer::new(true, 800);
        assert_eq!(
            composer.press(&layout, ka, FlickDir::Top, 1000),
            romaji("ku")
        );
    }

    #[test]
    fn a_cycle_includes_small_vowels() {
        let layout = ja_layout();
        let a = key_index(&layout, "あ");
        let mut composer = Composer::new(true, 800);
        assert_eq!(
            composer.press(&layout, a, FlickDir::Center, 1000),
            romaji("a")
        );
        let mut now = 1000;
        for expected in ["i", "u", "e", "o", "xa"] {
            now += 100;
            assert_eq!(
                composer.press(&layout, a, FlickDir::Center, now),
                back_romaji(expected),
                "tap at {now}ms"
            );
        }
    }

    #[test]
    fn ya_cycle_matches_six_kana() {
        let layout = ja_layout();
        let ya = key_index(&layout, "や");
        let mut composer = Composer::new(true, 800);
        assert_eq!(
            composer.press(&layout, ya, FlickDir::Center, 1000),
            romaji("ya")
        );
        let mut now = 1000;
        for expected in ["yu", "yo", "xya", "xyu", "xyo", "ya"] {
            now += 100;
            assert_eq!(
                composer.press(&layout, ya, FlickDir::Center, now),
                back_romaji(expected),
                "tap at {now}ms"
            );
        }
    }

    #[test]
    fn kogaki_toggles_ka_and_ga() {
        let layout = ja_layout();
        let ka = key_index(&layout, "か");
        let kogaki = system_index(&layout, SystemKey::FlickKogaki);
        let mut composer = Composer::new(true, 800);
        assert_eq!(
            composer.press(&layout, ka, FlickDir::Center, 1000),
            romaji("ka")
        );
        assert_eq!(
            composer.press(&layout, kogaki, FlickDir::Center, 1100),
            back_romaji("ga")
        );
        assert_eq!(
            composer.press(&layout, kogaki, FlickDir::Center, 1200),
            back_romaji("ka")
        );
    }

    #[test]
    fn kogaki_cycles_ha_row_three_states() {
        let layout = ja_layout();
        let ha = key_index(&layout, "は");
        let kogaki = system_index(&layout, SystemKey::FlickKogaki);
        let mut composer = Composer::new(true, 800);
        assert_eq!(
            composer.press(&layout, ha, FlickDir::Center, 1000),
            romaji("ha")
        );
        assert_eq!(
            composer.press(&layout, kogaki, FlickDir::Center, 1100),
            back_romaji("ba")
        );
        assert_eq!(
            composer.press(&layout, kogaki, FlickDir::Center, 1200),
            back_romaji("pa")
        );
        assert_eq!(
            composer.press(&layout, kogaki, FlickDir::Center, 1300),
            back_romaji("ha")
        );
    }

    #[test]
    fn kogaki_cycles_tsu_states() {
        let layout = ja_layout();
        let ta = key_index(&layout, "た");
        let kogaki = system_index(&layout, SystemKey::FlickKogaki);
        let mut composer = Composer::new(true, 800);
        assert_eq!(
            composer.press(&layout, ta, FlickDir::Top, 1000),
            romaji("tu")
        );
        assert_eq!(
            composer.press(&layout, kogaki, FlickDir::Center, 1100),
            back_romaji("xtu")
        );
        assert_eq!(
            composer.press(&layout, kogaki, FlickDir::Center, 1200),
            back_romaji("du")
        );
    }

    #[test]
    fn kogaki_without_last_kana_is_silent() {
        let layout = ja_layout();
        let kogaki = system_index(&layout, SystemKey::FlickKogaki);
        let mut composer = Composer::new(true, 800);
        assert_eq!(
            composer.press(&layout, kogaki, FlickDir::Center, 1000),
            Vec::new()
        );
    }

    #[test]
    fn toggle_cursor_bar_steps_back_one_kana() {
        let layout = ja_layout();
        let ka = key_index(&layout, "か");
        let toggle = toggle_cursor_bar_index(&layout);
        let mut composer = Composer::new(true, 800);
        assert_eq!(
            composer.press(&layout, ka, FlickDir::Center, 1000),
            romaji("ka")
        );
        assert_eq!(
            composer.press(&layout, ka, FlickDir::Center, 1100),
            back_romaji("ki")
        );
        assert_eq!(
            composer.press(&layout, toggle, FlickDir::Center, 1200),
            back_romaji("ka")
        );
        // At step 0 there is nothing to step back to.
        assert_eq!(
            composer.press(&layout, toggle, FlickDir::Center, 1300),
            Vec::new()
        );
    }

    fn convert() -> Vec<Output> {
        vec![Output::Vk {
            vk: VK_CONVERT,
            count: 1,
        }]
    }

    #[test]
    fn toggle_cursor_bar_without_pending_reconverts() {
        let layout = ja_layout();
        let toggle = toggle_cursor_bar_index(&layout);
        let mut composer = Composer::new(true, 800);
        assert_eq!(
            composer.press(&layout, toggle, FlickDir::Center, 1000),
            convert()
        );
    }

    #[test]
    fn toggle_cursor_bar_after_timeout_reconverts() {
        let layout = ja_layout();
        let ka = key_index(&layout, "か");
        let toggle = toggle_cursor_bar_index(&layout);
        let mut composer = Composer::new(true, 800);
        composer.press(&layout, ka, FlickDir::Center, 1000);
        composer.press(&layout, ka, FlickDir::Center, 1100);
        // 1100 + 800 is the last moment the run is alive.
        assert_eq!(
            composer.press(&layout, toggle, FlickDir::Center, 1901),
            convert()
        );
        // The run is gone: the next か starts a new run instead of cycling.
        assert_eq!(
            composer.press(&layout, ka, FlickDir::Center, 2000),
            romaji("ka")
        );
    }

    #[test]
    fn toggle_cursor_bar_reconverts_after_multitap_off_input() {
        let layout = ja_layout();
        let ka = key_index(&layout, "か");
        let toggle = toggle_cursor_bar_index(&layout);
        let mut composer = Composer::new(false, 800);
        composer.press(&layout, ka, FlickDir::Center, 1000);
        assert_eq!(
            composer.press(&layout, toggle, FlickDir::Center, 1100),
            convert()
        );
    }

    #[test]
    fn kutoten_centre_and_top() {
        let layout = ja_layout();
        let kutoten = system_index(&layout, SystemKey::FlickKutoten);
        let mut composer = Composer::new(true, 800);
        assert_eq!(
            composer.press(&layout, kutoten, FlickDir::Center, 1000),
            romaji(",")
        );
        assert_eq!(
            composer.press(&layout, kutoten, FlickDir::Top, 1100),
            romaji("?")
        );
    }

    #[test]
    fn kutoten_other_directions() {
        let layout = ja_layout();
        let kutoten = system_index(&layout, SystemKey::FlickKutoten);
        let mut composer = Composer::new(true, 800);
        assert_eq!(
            composer.press(&layout, kutoten, FlickDir::Left, 1000),
            romaji(".")
        );
        assert_eq!(
            composer.press(&layout, kutoten, FlickDir::Right, 1100),
            romaji("!")
        );
        assert_eq!(
            composer.press(&layout, kutoten, FlickDir::Bottom, 1200),
            romaji(",")
        );
    }

    #[test]
    fn different_key_resets_the_cycle() {
        let layout = ja_layout();
        let ka = key_index(&layout, "か");
        let sa = key_index(&layout, "さ");
        let mut composer = Composer::new(true, 800);
        assert_eq!(
            composer.press(&layout, ka, FlickDir::Center, 1000),
            romaji("ka")
        );
        assert_eq!(
            composer.press(&layout, sa, FlickDir::Center, 1100),
            romaji("sa")
        );
    }

    #[test]
    fn out_of_range_key_is_silent() {
        let layout = ja_layout();
        let mut composer = Composer::new(true, 800);
        assert_eq!(
            composer.press(&layout, layout.interface.keys.len(), FlickDir::Center, 1000),
            Vec::new()
        );
    }

    #[test]
    fn switch_tab_action_resets_state() {
        let layout = ja_layout();
        let ka = key_index(&layout, "か");
        let en = layout
            .interface
            .keys
            .iter()
            .position(|entry| match &entry.key {
                Key::Custom(custom) => custom.press_actions.iter().any(|action| {
                    matches!(
                        action,
                        Action::MoveTab { identifier, .. } if identifier == "gboard_en_lower"
                    )
                }),
                Key::System(_) => false,
            })
            .expect("the あa key exists");
        let mut composer = Composer::new(true, 800);
        assert_eq!(
            composer.press(&layout, ka, FlickDir::Center, 1000),
            romaji("ka")
        );
        assert_eq!(
            composer.press(&layout, en, FlickDir::Center, 1100),
            vec![Output::SwitchTab("gboard_en_lower".to_string())]
        );
        assert!(composer.last_kana.is_none());
        assert!(composer.pending.is_none());
    }

    #[test]
    fn kogaki_next_covers_voicing_chains() {
        assert_eq!(kogaki_next('か'), Some('が'));
        assert_eq!(kogaki_next('が'), Some('か'));
        assert_eq!(kogaki_next('そ'), Some('ぞ'));
        assert_eq!(kogaki_next('だ'), Some('た'));
        assert_eq!(kogaki_next('は'), Some('ば'));
        assert_eq!(kogaki_next('ば'), Some('ぱ'));
        assert_eq!(kogaki_next('ぱ'), Some('は'));
        assert_eq!(kogaki_next('つ'), Some('っ'));
        assert_eq!(kogaki_next('っ'), Some('づ'));
        assert_eq!(kogaki_next('づ'), Some('つ'));
        assert_eq!(kogaki_next('う'), Some('ぅ'));
        assert_eq!(kogaki_next('ぅ'), Some('ゔ'));
        assert_eq!(kogaki_next('ゔ'), Some('う'));
        assert_eq!(kogaki_next('あ'), Some('ぁ'));
        assert_eq!(kogaki_next('ぁ'), Some('あ'));
        assert_eq!(kogaki_next('や'), Some('ゃ'));
        assert_eq!(kogaki_next('ゎ'), Some('わ'));
        assert_eq!(kogaki_next('ん'), None);
        assert_eq!(kogaki_next('ま'), None);
        assert_eq!(kogaki_next('ー'), None);
    }

    #[test]
    fn every_kogaki_output_has_romaji() {
        let kana = "かがきぎくぐけげこごさざしじすずせぜそぞただちぢてでとどはばぱひびぴふぶぷへべぺほぼぽつっづうぅゔあぁいぃえぇおぉやゃゆゅよょわゎ";
        for c in kana.chars() {
            let next = kogaki_next(c).unwrap_or_else(|| panic!("no voicing for {c:?}"));
            assert!(
                kana_to_romaji(next).is_some(),
                "{next:?} (from {c:?}) has no romaji"
            );
        }
    }
}
