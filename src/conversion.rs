//! Own kana-kanji conversion of the Japanese flick keyboard (pure logic).
//!
//! The reading is kept here instead of in the target app. Windows supplies
//! the candidates (`converter.rs`) and the keyboard shows them in a strip on
//! its top bar, so the MS-IME candidate window never opens.

use crate::action::Output;
use crate::romaji::kana_to_romaji;

/// `VK_BACK` (Backspace).
const VK_BACK: u16 = 0x08;
/// `VK_RETURN`.
const VK_RETURN: u16 = 0x0D;
/// `VK_SPACE`.
const VK_SPACE: u16 = 0x20;
/// `VK_CONVERT` (変換), sent by the ↶ key outside multi-tap.
const VK_CONVERT: u16 = 0x1C;

/// Most candidates kept for one reading.
pub const MAX_CANDIDATES: usize = 40;

/// Inverts [`kana_to_romaji`] for romaji built from it. Returns `None` when
/// some part of `romaji` is not the romaji of a kana.
pub fn romaji_to_kana(romaji: &str) -> Option<String> {
    let table = reverse_table();
    let mut kana = String::new();
    let mut rest = romaji;
    while !rest.is_empty() {
        // Longest match first; the table romaji are prefix-free in practice,
        // but "n" must not shadow "nn" or "na".
        let (consumed, c) = table
            .iter()
            .filter(|(r, _)| rest.starts_with(r))
            .max_by_key(|(r, _)| r.len())
            .map(|(r, c)| (r.len(), *c))?;
        kana.push(c);
        rest = &rest[consumed..];
    }
    Some(kana)
}

/// Every `(romaji, kana)` pair of [`kana_to_romaji`].
fn reverse_table() -> Vec<(&'static str, char)> {
    ('\u{3041}'..='\u{3096}')
        .chain(std::iter::once('ー'))
        .filter_map(|c| kana_to_romaji(c).map(|r| (r, c)))
        .collect()
}

/// Whether `text` belongs in a reading: kana, the long vowel mark and
/// Japanese punctuation. Digits join a reading only while one is open
/// (`continuing`), so "3じ" can become "3時" but a lone digit goes straight
/// to the app.
pub fn is_composable(text: &str, continuing: bool) -> bool {
    !text.is_empty()
        && text.chars().all(|c| {
            matches!(c,
                '\u{3041}'..='\u{3096}'
                | '\u{30A1}'..='\u{30FA}'
                | 'ー' | '・' | '、' | '。' | '「' | '」' | '〜'
                | '！' | '？' | '～')
                || (continuing && (c.is_ascii_digit() || ('０'..='９').contains(&c)))
        })
}

/// Katakana of the hiragana in `text`; other characters are kept.
pub fn to_katakana(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '\u{3041}'..='\u{3096}' => char::from_u32(c as u32 + 0x60).unwrap_or(c),
            _ => c,
        })
        .collect()
}

/// Candidate list for `reading`: conversions first, then predictions, then
/// the katakana form. The reading itself and duplicates are dropped because
/// the strip always shows the reading in its first cell.
pub fn merge_candidates(
    reading: &str,
    conversions: &[String],
    predictions: &[String],
) -> Vec<String> {
    let katakana = to_katakana(reading);
    let mut merged: Vec<String> = Vec::new();
    for candidate in conversions
        .iter()
        .chain(predictions)
        .map(String::as_str)
        .chain(std::iter::once(katakana.as_str()))
    {
        if candidate.is_empty() || candidate == reading || merged.iter().any(|m| m == candidate) {
            continue;
        }
        merged.push(candidate.to_string());
        if merged.len() == MAX_CANDIDATES {
            break;
        }
    }
    merged
}

/// What routing some outputs through the session did.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Routed {
    /// Outputs to send to the target app, in order.
    pub outputs: Vec<Output>,
    /// The reading changed, so new candidates are needed.
    pub reading_changed: bool,
    /// Anything the strip shows changed.
    pub changed: bool,
}

/// The reading being typed and its candidates.
#[derive(Debug, Default)]
pub struct Session {
    reading: String,
    /// Candidates of `candidates_for`; shown only while it is the reading.
    candidates: Vec<String>,
    candidates_for: String,
    /// Selected strip cell: 0 is the reading, `n` is `candidates[n - 1]`.
    selected: Option<usize>,
}

impl Session {
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether a reading is open.
    pub fn is_composing(&self) -> bool {
        !self.reading.is_empty()
    }

    pub fn reading(&self) -> &str {
        &self.reading
    }

    /// The strip cells: the reading, then its candidates once they arrived.
    pub fn cells(&self) -> Vec<&str> {
        let mut cells = Vec::new();
        if self.reading.is_empty() {
            return cells;
        }
        cells.push(self.reading.as_str());
        if self.candidates_for == self.reading {
            cells.extend(self.candidates.iter().map(String::as_str));
        }
        cells
    }

    /// The selected strip cell, if any.
    pub fn selected(&self) -> Option<usize> {
        self.selected
    }

    /// Stores candidates fetched for `reading`. Returns whether the strip
    /// changes (candidates for an older reading are dropped).
    pub fn set_candidates(&mut self, reading: &str, candidates: Vec<String>) -> bool {
        if reading != self.reading {
            return false;
        }
        self.candidates = candidates;
        self.candidates_for = reading.to_string();
        self.selected = None;
        true
    }

    /// Ends the reading without sending anything.
    pub fn clear(&mut self) {
        self.reading.clear();
        self.candidates.clear();
        self.candidates_for.clear();
        self.selected = None;
    }

    /// Commits the selected cell, or the reading when none is selected.
    pub fn commit(&mut self) -> Option<Output> {
        let cell = self.selected.unwrap_or(0);
        self.commit_cell(cell)
    }

    /// Commits strip cell `index` (0 is the reading). `None` when there is
    /// no such cell.
    pub fn commit_cell(&mut self, index: usize) -> Option<Output> {
        let text = self.cells().get(index)?.to_string();
        self.clear();
        Some(Output::Unicode(text))
    }

    /// Moves the selection `count` cells to the right, wrapping. The first
    /// step from no selection lands on the first candidate, as Space does in
    /// an IME. Returns whether the selection moved.
    fn select_next(&mut self, count: u32) -> bool {
        let cells = self.cells().len();
        if cells < 2 {
            return false;
        }
        let mut selected = self.selected;
        for _ in 0..count {
            selected = Some(match selected {
                None => 1,
                Some(index) => (index + 1) % cells,
            });
        }
        let moved = selected != self.selected;
        self.selected = selected;
        moved
    }

    /// Routes outputs of the Japanese flick keyboard. Kana go into the
    /// reading; Space and 変換 pick candidates, Enter commits and Backspace
    /// edits the reading. Anything else commits the reading first and then
    /// goes to the app unchanged.
    pub fn route(&mut self, outputs: Vec<Output>) -> Routed {
        let mut routed = Routed::default();
        for output in outputs {
            match output {
                Output::Romaji(romaji) => match romaji_to_kana(&romaji) {
                    Some(kana) => self.append(&kana, &mut routed),
                    None => {
                        self.commit_into(&mut routed);
                        routed.outputs.push(Output::Romaji(romaji));
                    }
                },
                Output::Unicode(text) if is_composable(&text, self.is_composing()) => {
                    self.append(&text, &mut routed);
                }
                Output::Vk { vk: VK_BACK, count } if self.is_composing() => {
                    let mut left = count;
                    while left > 0 && self.reading.pop().is_some() {
                        left -= 1;
                    }
                    self.reading_edited(&mut routed);
                    if left > 0 {
                        routed.outputs.push(Output::Vk {
                            vk: VK_BACK,
                            count: left,
                        });
                    }
                }
                Output::Vk {
                    vk: VK_SPACE | VK_CONVERT,
                    count,
                } if self.is_composing() => {
                    routed.changed |= self.select_next(count);
                }
                // With the IME closed there is nothing to reconvert.
                Output::Vk { vk: VK_CONVERT, .. } => {}
                Output::Vk { vk: VK_RETURN, .. } if self.is_composing() => {
                    self.commit_into(&mut routed);
                }
                // Tab switches are the window's business; it commits when the
                // new layout leaves Japanese.
                Output::SwitchTab(id) => routed.outputs.push(Output::SwitchTab(id)),
                other => {
                    self.commit_into(&mut routed);
                    routed.outputs.push(other);
                }
            }
        }
        routed
    }

    /// Routes outputs that must reach the app as they are (emoji panel
    /// picks): the reading is committed first.
    pub fn route_direct(&mut self, outputs: Vec<Output>) -> Routed {
        let mut routed = Routed::default();
        self.commit_into(&mut routed);
        routed.outputs.extend(outputs);
        routed
    }

    fn append(&mut self, text: &str, routed: &mut Routed) {
        self.reading.push_str(text);
        self.reading_edited(routed);
    }

    fn reading_edited(&mut self, routed: &mut Routed) {
        self.selected = None;
        if self.reading.is_empty() {
            self.clear();
        }
        routed.reading_changed = true;
        routed.changed = true;
    }

    fn commit_into(&mut self, routed: &mut Routed) {
        if let Some(output) = self.commit() {
            routed.outputs.push(output);
            routed.changed = true;
        }
    }
}

/// Horizontal layout of the strip cells, in pixels.
#[derive(Debug, Clone, PartialEq)]
pub struct StripLayout {
    /// Left edge of each cell, without scrolling.
    pub lefts: Vec<f32>,
    /// Width of each cell.
    pub widths: Vec<f32>,
    /// Width of the visible strip.
    pub view: f32,
}

impl StripLayout {
    /// Lays `cells` out for text `font` pixels tall in a strip `view` pixels
    /// wide. Widths are estimated from the characters (full width for
    /// Japanese, about half for ASCII) so hit testing needs no DirectWrite.
    pub fn new(cells: &[&str], font: f32, view: f32) -> Self {
        let pad = font * 0.8;
        let min = font * 2.5;
        let mut lefts = Vec::with_capacity(cells.len());
        let mut widths = Vec::with_capacity(cells.len());
        let mut x = 0.0;
        for cell in cells {
            let text: f32 = cell
                .chars()
                .map(|c| if c.is_ascii() { 0.6 } else { 1.0 })
                .sum::<f32>()
                * font;
            let width = (text + pad * 2.0).max(min);
            lefts.push(x);
            widths.push(width);
            x += width;
        }
        Self {
            lefts,
            widths,
            view,
        }
    }

    /// Total width of all cells.
    pub fn content(&self) -> f32 {
        self.widths.iter().sum()
    }

    /// Largest useful scroll offset.
    pub fn max_scroll(&self) -> f32 {
        (self.content() - self.view).max(0.0)
    }

    /// The cell under `x` (strip pixels) at scroll offset `scroll`.
    pub fn hit(&self, x: f32, scroll: f32) -> Option<usize> {
        let x = x + scroll;
        if x < 0.0 {
            return None;
        }
        self.lefts
            .iter()
            .zip(&self.widths)
            .position(|(left, width)| x >= *left && x < left + width)
    }

    /// The scroll offset that keeps `scroll` but brings cell `index` fully
    /// into view.
    pub fn reveal(&self, index: usize, scroll: f32) -> f32 {
        let (Some(left), Some(width)) = (self.lefts.get(index), self.widths.get(index)) else {
            return scroll;
        };
        let scroll = if *left < scroll {
            *left
        } else if left + width > scroll + self.view {
            left + width - self.view
        } else {
            scroll
        };
        scroll.clamp(0.0, self.max_scroll())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn romaji(text: &str) -> Output {
        Output::Romaji(text.to_string())
    }

    fn vk(vk: u16, count: u32) -> Output {
        Output::Vk { vk, count }
    }

    fn unicode(text: &str) -> Output {
        Output::Unicode(text.to_string())
    }

    fn typed(session: &mut Session, kana: &str) {
        for c in kana.chars() {
            let r = kana_to_romaji(c).expect("kana");
            session.route(vec![romaji(r)]);
        }
    }

    #[test]
    fn romaji_round_trips() {
        assert_eq!(romaji_to_kana("ka").as_deref(), Some("か"));
        assert_eq!(romaji_to_kana("nnna").as_deref(), Some("んな"));
        assert_eq!(romaji_to_kana("xtuxya").as_deref(), Some("っゃ"));
        assert_eq!(romaji_to_kana("-").as_deref(), Some("ー"));
        assert_eq!(romaji_to_kana("kyo"), None);
        let all = "あいうえおかきくけこがぎぐげごさしすせそざじずぜぞたちつてとだぢづでどなにぬねのはひふへほばびぶべぼぱぴぷぺぽまみむめもやゆよらりるれろわゐゑをんゔぁぃぅぇぉっゃゅょゎー";
        for c in all.chars() {
            let r = kana_to_romaji(c).expect("kana");
            assert_eq!(romaji_to_kana(r), Some(c.to_string()), "{c}");
        }
    }

    #[test]
    fn composable_text() {
        assert!(is_composable("か", false));
        assert!(is_composable("、", false));
        assert!(is_composable("？", false));
        assert!(is_composable("カ", false));
        assert!(!is_composable("3", false));
        assert!(is_composable("3", true));
        assert!(!is_composable("a", true));
        assert!(!is_composable("😀", true));
        assert!(!is_composable("", true));
    }

    #[test]
    fn katakana_of_hiragana() {
        assert_eq!(to_katakana("かんじー"), "カンジー");
        assert_eq!(to_katakana("ゔぁ"), "ヴァ");
    }

    #[test]
    fn merge_keeps_order_and_drops_duplicates() {
        let conv = vec!["感じ".into(), "かんじ".into(), "漢字".into()];
        let pred = vec!["漢字".into(), "感じる".into()];
        assert_eq!(
            merge_candidates("かんじ", &conv, &pred),
            vec!["感じ", "漢字", "感じる", "カンジ"]
        );
    }

    #[test]
    fn kana_go_into_the_reading() {
        let mut session = Session::new();
        let routed = session.route(vec![romaji("ka")]);
        assert!(routed.outputs.is_empty());
        assert!(routed.reading_changed);
        typed(&mut session, "んじ");
        assert_eq!(session.reading(), "かんじ");
        assert_eq!(session.cells(), vec!["かんじ"]);
    }

    #[test]
    fn multitap_replacement_edits_the_reading() {
        let mut session = Session::new();
        typed(&mut session, "か");
        let routed = session.route(vec![vk(VK_BACK, 1), romaji("ki")]);
        assert!(routed.outputs.is_empty());
        assert_eq!(session.reading(), "き");
    }

    #[test]
    fn backspace_past_the_reading_reaches_the_app() {
        let mut session = Session::new();
        typed(&mut session, "あ");
        let routed = session.route(vec![vk(VK_BACK, 3)]);
        assert_eq!(routed.outputs, vec![vk(VK_BACK, 2)]);
        assert!(!session.is_composing());
        let routed = session.route(vec![vk(VK_BACK, 1)]);
        assert_eq!(routed.outputs, vec![vk(VK_BACK, 1)]);
    }

    #[test]
    fn candidates_for_an_old_reading_are_dropped() {
        let mut session = Session::new();
        typed(&mut session, "かん");
        assert!(!session.set_candidates("か", vec!["蚊".into()]));
        assert!(session.set_candidates("かん", vec!["缶".into(), "感".into()]));
        assert_eq!(session.cells(), vec!["かん", "缶", "感"]);
        typed(&mut session, "じ");
        assert_eq!(session.cells(), vec!["かんじ"]);
    }

    #[test]
    fn space_selects_and_enter_commits() {
        let mut session = Session::new();
        typed(&mut session, "かんじ");
        session.set_candidates("かんじ", vec!["感じ".into(), "漢字".into()]);
        session.route(vec![vk(VK_SPACE, 1)]);
        assert_eq!(session.selected(), Some(1));
        session.route(vec![vk(VK_CONVERT, 1)]);
        assert_eq!(session.selected(), Some(2));
        session.route(vec![vk(VK_SPACE, 1)]);
        assert_eq!(session.selected(), Some(0));
        session.route(vec![vk(VK_SPACE, 2)]);
        assert_eq!(session.selected(), Some(2));
        let routed = session.route(vec![vk(VK_RETURN, 1)]);
        assert_eq!(routed.outputs, vec![unicode("漢字")]);
        assert!(!session.is_composing());
    }

    #[test]
    fn enter_without_selection_commits_the_reading() {
        let mut session = Session::new();
        typed(&mut session, "かな");
        session.set_candidates("かな", vec!["仮名".into()]);
        let routed = session.route(vec![vk(VK_RETURN, 1)]);
        assert_eq!(routed.outputs, vec![unicode("かな")]);
    }

    #[test]
    fn keys_pass_through_without_a_reading() {
        let mut session = Session::new();
        let keys = vec![vk(VK_SPACE, 1), vk(VK_RETURN, 1), vk(0x25, 1), unicode("a")];
        assert_eq!(session.route(keys.clone()).outputs, keys);
        assert!(session.route(vec![vk(VK_CONVERT, 1)]).outputs.is_empty());
    }

    #[test]
    fn other_keys_commit_first() {
        let mut session = Session::new();
        typed(&mut session, "あ");
        let routed = session.route(vec![vk(0x25, 1)]);
        assert_eq!(routed.outputs, vec![unicode("あ"), vk(0x25, 1)]);
        typed(&mut session, "い");
        let routed = session.route(vec![unicode("a")]);
        assert_eq!(routed.outputs, vec![unicode("い"), unicode("a")]);
    }

    #[test]
    fn punctuation_and_digits_join_an_open_reading() {
        let mut session = Session::new();
        let routed = session.route(vec![unicode("3")]);
        assert_eq!(routed.outputs, vec![unicode("3")]);
        typed(&mut session, "じ");
        session.route(vec![unicode("3"), unicode("？")]);
        assert_eq!(session.reading(), "じ3？");
    }

    #[test]
    fn tab_switch_keeps_the_reading() {
        let mut session = Session::new();
        typed(&mut session, "あ");
        let routed = session.route(vec![Output::SwitchTab("x".into())]);
        assert_eq!(routed.outputs, vec![Output::SwitchTab("x".into())]);
        assert!(session.is_composing());
    }

    #[test]
    fn direct_outputs_commit_first() {
        let mut session = Session::new();
        typed(&mut session, "あ");
        let routed = session.route_direct(vec![unicode("？")]);
        assert_eq!(routed.outputs, vec![unicode("あ"), unicode("？")]);
    }

    #[test]
    fn commit_cell_picks_a_candidate() {
        let mut session = Session::new();
        typed(&mut session, "はし");
        session.set_candidates("はし", vec!["橋".into(), "箸".into()]);
        assert_eq!(session.commit_cell(2), Some(unicode("箸")));
        assert_eq!(session.commit_cell(0), None);
    }

    #[test]
    fn strip_layout_hits_and_reveals() {
        let strip = StripLayout::new(&["かんじ", "感じ", "a"], 10.0, 60.0);
        // 3 chars: 30 + 16 = 46; 2 chars: 36 (min 25); "a": 6 + 16 = 22 -> min 25.
        assert_eq!(strip.widths, vec![46.0, 36.0, 25.0]);
        assert_eq!(strip.hit(10.0, 0.0), Some(0));
        assert_eq!(strip.hit(50.0, 0.0), Some(1));
        assert_eq!(strip.hit(10.0, 40.0), Some(1));
        assert_eq!(strip.hit(500.0, 0.0), None);
        assert_eq!(strip.max_scroll(), 47.0);
        assert_eq!(strip.reveal(2, 0.0), 47.0);
        assert_eq!(strip.reveal(0, 47.0), 0.0);
        assert_eq!(strip.reveal(1, 30.0), 30.0);
    }
}
