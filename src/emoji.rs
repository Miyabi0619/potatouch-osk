//! Emoji, kaomoji and symbol panel (pure logic, no Win32).
//!
//! The panel replaces the key area of the flick keyboard when the emoji key
//! is pressed. It has three pages (絵文字 / 顔文字 / 記号). Each page has a
//! category strip on top, a vertically scrolling grid in the middle and the
//! bottom bar `あいう` / 絵文字 / 顔文字 / 記号 / BackSpace. Category 0 of
//! every page is the page's recently used items, which are kept in
//! `%APPDATA%\potatouch\recent.txt`.

use std::fs;
use std::io;
use std::ops::Range;
use std::path::PathBuf;

use crate::emoji_data::EMOJI_GROUPS;
use crate::layout::RectF;

/// Recently used items kept per page.
pub const RECENT_LIMIT: usize = 40;
/// Directory under `%APPDATA%` that holds the settings.
const APP_DIR: &str = "potatouch";
/// Recents file name.
const RECENT_FILE: &str = "recent.txt";

/// Category strip height as a fraction of the panel height.
const STRIP_RATIO: f32 = 0.16;
/// Bottom bar height as a fraction of the panel height.
const BAR_RATIO: f32 = 0.18;
/// Grid rows visible at once.
const VISIBLE_ROWS: f32 = 4.0;
/// A kaomoji cell is this many times wider than an emoji cell.
const KAOMOJI_WIDTH: f32 = 3.0;
/// Relative widths of the bottom bar buttons.
const BAR_WEIGHTS: [f32; 5] = [1.5, 1.0, 1.0, 1.0, 1.5];

/// One page of the panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Emoji,
    Kaomoji,
    Symbol,
}

impl Page {
    /// Every page in bottom-bar order.
    pub const ALL: [Page; 3] = [Page::Emoji, Page::Kaomoji, Page::Symbol];

    fn index(self) -> usize {
        match self {
            Page::Emoji => 0,
            Page::Kaomoji => 1,
            Page::Symbol => 2,
        }
    }

    /// Tag of the page in the recents file.
    fn tag(self) -> &'static str {
        match self {
            Page::Emoji => "e",
            Page::Kaomoji => "k",
            Page::Symbol => "s",
        }
    }

    fn from_tag(tag: &str) -> Option<Self> {
        Page::ALL.into_iter().find(|page| page.tag() == tag)
    }

    /// Labels of the category strip; index 0 is the recents.
    pub fn categories(self) -> &'static [&'static str] {
        match self {
            Page::Emoji => &EMOJI_CATEGORIES,
            Page::Kaomoji => &KAOMOJI_CATEGORIES,
            Page::Symbol => &SYMBOL_CATEGORIES,
        }
    }

    /// Whether the page shows colour emoji (category labels included).
    pub fn is_emoji(self) -> bool {
        self == Page::Emoji
    }

    /// Fixed items of a category other than the recents.
    fn fixed(self, category: usize) -> &'static [&'static str] {
        let lists: &[&[&str]] = match self {
            Page::Emoji => &EMOJI_GROUPS,
            Page::Kaomoji => &KAOMOJI,
            Page::Symbol => &SYMBOLS,
        };
        category
            .checked_sub(1)
            .and_then(|index| lists.get(index).copied())
            .unwrap_or(&[])
    }
}

/// A button of the bottom bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarButton {
    /// `あいう`: back to the keyboard.
    Back,
    /// Switch to a page.
    Page(Page),
    /// Delete one character.
    BackSpace,
}

impl BarButton {
    /// Buttons in bar order.
    pub const ALL: [BarButton; 5] = [
        BarButton::Back,
        BarButton::Page(Page::Emoji),
        BarButton::Page(Page::Kaomoji),
        BarButton::Page(Page::Symbol),
        BarButton::BackSpace,
    ];

    /// Text label; BackSpace is drawn as an icon instead.
    pub fn label(self) -> &'static str {
        match self {
            BarButton::Back => "あいう",
            BarButton::Page(Page::Emoji) => "\u{1F642}",
            BarButton::Page(Page::Kaomoji) => ":-)",
            BarButton::Page(Page::Symbol) => "\u{2606}",
            BarButton::BackSpace => "",
        }
    }
}

/// What a point of the panel lands on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    Category(usize),
    Cell(usize),
    Bar(BarButton),
}

/// Panel geometry for one size, in panel coordinates (origin at the top-left
/// of the key area).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Geometry {
    pub strip: RectF,
    pub grid: RectF,
    pub bar: RectF,
    pub columns: usize,
    pub cell_w: f32,
    pub cell_h: f32,
}

impl Geometry {
    /// Lays out a `width` x `height` panel for `page`.
    pub fn new(page: Page, width: f32, height: f32) -> Self {
        let width = width.max(0.0);
        let height = height.max(0.0);
        let strip_h = height * STRIP_RATIO;
        let bar_h = height * BAR_RATIO;
        let grid_h = (height - strip_h - bar_h).max(0.0);
        let cell_h = grid_h / VISIBLE_ROWS;
        let target_w = match page {
            Page::Kaomoji => cell_h * KAOMOJI_WIDTH,
            Page::Emoji | Page::Symbol => cell_h,
        };
        let columns = if target_w > 0.0 {
            ((width / target_w).floor() as usize).max(1)
        } else {
            1
        };
        Self {
            strip: RectF {
                x: 0.0,
                y: 0.0,
                w: width,
                h: strip_h,
            },
            grid: RectF {
                x: 0.0,
                y: strip_h,
                w: width,
                h: grid_h,
            },
            bar: RectF {
                x: 0.0,
                y: height - bar_h,
                w: width,
                h: bar_h,
            },
            columns,
            cell_w: width / columns as f32,
            cell_h,
        }
    }

    /// Rectangle of category `index` of `count` in the strip.
    pub fn category_rect(&self, index: usize, count: usize) -> RectF {
        let w = self.strip.w / count.max(1) as f32;
        RectF {
            x: self.strip.x + w * index as f32,
            y: self.strip.y,
            w,
            h: self.strip.h,
        }
    }

    /// Rectangle of a bottom bar button.
    pub fn bar_rect(&self, button: BarButton) -> RectF {
        let total: f32 = BAR_WEIGHTS.iter().sum();
        let unit = self.bar.w / total;
        let mut x = self.bar.x;
        for (candidate, weight) in BarButton::ALL.iter().zip(BAR_WEIGHTS) {
            let w = unit * weight;
            if *candidate == button {
                return RectF {
                    x,
                    y: self.bar.y,
                    w,
                    h: self.bar.h,
                };
            }
            x += w;
        }
        RectF {
            x,
            y: self.bar.y,
            w: 0.0,
            h: self.bar.h,
        }
    }

    /// Rectangle of grid cell `index` at scroll offset `scroll`. It may lie
    /// partly outside the grid; the renderer clips it.
    pub fn cell_rect(&self, index: usize, scroll: f32) -> RectF {
        let row = index / self.columns;
        let col = index % self.columns;
        RectF {
            x: self.grid.x + self.cell_w * col as f32,
            y: self.grid.y + self.cell_h * row as f32 - scroll,
            w: self.cell_w,
            h: self.cell_h,
        }
    }

    /// Largest scroll offset for `count` items.
    pub fn max_scroll(&self, count: usize) -> f32 {
        let rows = count.div_ceil(self.columns);
        (rows as f32 * self.cell_h - self.grid.h).max(0.0)
    }

    /// Items of `count` with at least part of their row inside the grid.
    pub fn visible(&self, count: usize, scroll: f32) -> Range<usize> {
        if self.cell_h <= 0.0 || count == 0 {
            return 0..0;
        }
        let first_row = (scroll / self.cell_h).floor().max(0.0) as usize;
        let last_row = ((scroll + self.grid.h) / self.cell_h).ceil().max(0.0) as usize;
        let start = (first_row * self.columns).min(count);
        let end = (last_row * self.columns).min(count);
        start..end
    }

    /// What `(x, y)` lands on, given `count` items, `categories` category
    /// tabs and the scroll offset.
    pub fn hit(&self, x: f32, y: f32, count: usize, categories: usize, scroll: f32) -> Option<Hit> {
        if x < 0.0 || x >= self.grid.w || y < 0.0 {
            return None;
        }
        if y < self.strip.y + self.strip.h {
            let w = self.strip.w / categories.max(1) as f32;
            let index = (x / w) as usize;
            return (index < categories).then_some(Hit::Category(index));
        }
        if y < self.grid.y + self.grid.h {
            if self.cell_h <= 0.0 {
                return None;
            }
            let row = ((y - self.grid.y + scroll) / self.cell_h) as usize;
            let col = ((x / self.cell_w) as usize).min(self.columns - 1);
            let index = row * self.columns + col;
            return (index < count).then_some(Hit::Cell(index));
        }
        if y < self.bar.y + self.bar.h {
            return BarButton::ALL
                .into_iter()
                .find(|button| {
                    let rect = self.bar_rect(*button);
                    x >= rect.x && x < rect.x + rect.w
                })
                .map(Hit::Bar);
        }
        None
    }
}

/// Recently used items, newest first, per page.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Recents {
    lists: [Vec<String>; 3],
}

impl Recents {
    /// Reads the recents file. A missing or unreadable file gives none.
    pub fn load() -> Self {
        recent_path()
            .and_then(|path| fs::read_to_string(path).ok())
            .map(|text| Self::parse(&text))
            .unwrap_or_default()
    }

    /// Writes the recents file through a temp file.
    pub fn save(&self) -> io::Result<()> {
        let path = recent_path().ok_or_else(|| io::Error::other("APPDATA is not set"))?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let temp = path.with_extension("txt.tmp");
        fs::write(&temp, self.serialize())?;
        fs::rename(&temp, &path).inspect_err(|_| {
            let _ = fs::remove_file(&temp);
        })
    }

    /// Parses `tag<TAB>item` lines. Unknown tags and empty items are skipped.
    pub fn parse(text: &str) -> Self {
        let mut recents = Self::default();
        for line in text.lines() {
            let Some((tag, item)) = line.split_once('\t') else {
                continue;
            };
            let Some(page) = Page::from_tag(tag) else {
                continue;
            };
            let list = &mut recents.lists[page.index()];
            if !item.is_empty() && list.len() < RECENT_LIMIT && !list.iter().any(|x| x == item) {
                list.push(item.to_string());
            }
        }
        recents
    }

    /// One `tag<TAB>item` line per item, newest first.
    pub fn serialize(&self) -> String {
        let mut text = String::new();
        for page in Page::ALL {
            for item in &self.lists[page.index()] {
                text.push_str(page.tag());
                text.push('\t');
                text.push_str(item);
                text.push('\n');
            }
        }
        text
    }

    /// Moves `item` to the front of `page`'s list.
    pub fn add(&mut self, page: Page, item: &str) {
        let list = &mut self.lists[page.index()];
        list.retain(|x| x != item);
        list.insert(0, item.to_string());
        list.truncate(RECENT_LIMIT);
    }

    pub fn get(&self, page: Page) -> &[String] {
        &self.lists[page.index()]
    }
}

/// `%APPDATA%\potatouch\recent.txt`.
fn recent_path() -> Option<PathBuf> {
    let appdata = std::env::var_os("APPDATA")?;
    Some(PathBuf::from(appdata).join(APP_DIR).join(RECENT_FILE))
}

/// State of the panel while the app runs.
#[derive(Debug, Clone)]
pub struct Panel {
    pub page: Page,
    /// Selected category per page.
    category: [usize; 3],
    /// Grid scroll offset in pixels.
    pub scroll: f32,
    pub recents: Recents,
    /// `recents` changed since it was last saved.
    pub recents_dirty: bool,
}

impl Panel {
    /// A panel on the emoji page with the given recents.
    pub fn new(recents: Recents) -> Self {
        let mut panel = Self {
            page: Page::Emoji,
            category: [0; 3],
            scroll: 0.0,
            recents,
            recents_dirty: false,
        };
        for page in Page::ALL {
            panel.category[page.index()] = panel.default_category(page);
        }
        panel
    }

    /// Recents when there are any, otherwise the first fixed category.
    fn default_category(&self, page: Page) -> usize {
        if self.recents.get(page).is_empty() {
            1
        } else {
            0
        }
    }

    pub fn category(&self) -> usize {
        self.category[self.page.index()]
    }

    /// Shows `page` from its top.
    pub fn select_page(&mut self, page: Page) {
        self.page = page;
        self.scroll = 0.0;
    }

    /// Shows `category` of the current page from its top.
    pub fn select_category(&mut self, category: usize) {
        if category < self.page.categories().len() {
            self.category[self.page.index()] = category;
            self.scroll = 0.0;
        }
    }

    /// Number of items in the current category.
    pub fn count(&self) -> usize {
        match self.category() {
            0 => self.recents.get(self.page).len(),
            category => self.page.fixed(category).len(),
        }
    }

    /// Item `index` of the current category.
    pub fn item(&self, index: usize) -> Option<&str> {
        match self.category() {
            0 => self.recents.get(self.page).get(index).map(String::as_str),
            category => self.page.fixed(category).get(index).copied(),
        }
    }

    /// Records a pick of item `index` and returns its text. The recents list
    /// shown on screen does not move until another category is opened, so
    /// the grid under the finger stays put.
    pub fn pick(&mut self, index: usize) -> Option<String> {
        let text = self.item(index)?.to_string();
        if self.category() != 0 {
            self.recents.add(self.page, &text);
            self.recents_dirty = true;
        }
        Some(text)
    }

    /// Sets the scroll offset, kept inside the grid's range.
    pub fn set_scroll(&mut self, scroll: f32, geometry: &Geometry) {
        self.scroll = scroll.clamp(0.0, geometry.max_scroll(self.count()));
    }
}

/// Emoji category labels: recents, then the groups of [`EMOJI_GROUPS`].
const EMOJI_CATEGORIES: [&str; 10] = [
    "\u{1F558}",
    "\u{1F600}",
    "\u{1F44B}",
    "\u{1F436}",
    "\u{1F34E}",
    "\u{1F697}",
    "\u{26BD}",
    "\u{1F4A1}",
    "\u{1F523}",
    "\u{1F3C1}",
];

const KAOMOJI_CATEGORIES: [&str; 7] = ["最近", "笑", "泣", "怒", "驚", "挨拶", "その他"];

#[rustfmt::skip]
const KAOMOJI: [&[&str]; 6] = [
    // 笑
    &[
        "(^^)", "(^_^)", "(*^^*)", "(^o^)", "(≧▽≦)", "(*´∀`*)", "(´∀`)", "(^_^)v",
        "(*^_^*)", "ヽ(^o^)丿", "(^ω^)", "(・∀・)", "(*´ω`*)", "(o^^o)", "♪(´ε` )",
        "(〃▽〃)", "( ´∀｀)b", "\\(^o^)/", "(๑•̀ㅂ•́)و✧", "(ﾉ´∀｀)ﾉ",
    ],
    // 泣
    &[
        "(T_T)", "(;_;)", "(´；ω；｀)", "(ToT)", "(つд⊂)", "(´・ω・`)", "(._.)",
        "(;´Д`)", "(>_<)", "(ノД`)", "(´Д⊂ヽ", "(；へ；)",
    ],
    // 怒
    &[
        "(`ε´)", "(#ﾟДﾟ)", "(｀Д´)", "(-_-メ)", "ヽ(`Д´)ﾉ", "(#^ω^)", "(｀へ´)",
        "(-_-#)", "(▼皿▼#)", "(`・ω・´)",
    ],
    // 驚
    &[
        "(゜o゜)", "(°□°)", "Σ(ﾟДﾟ)", "(O_O)", "(⊙_⊙)", "Σ(・□・;)", "(・o・)",
        "(ﾟДﾟ;)", "∑(O_O;)", "(;゜0゜)",
    ],
    // 挨拶
    &[
        "(_ _)", "m(_ _)m", "(^_^)/", "ヾ(・ω・)ノ", "(・ω・)ノ", "(^^ゞ", "(｀・ω・´)ゞ",
        "(^_^)/~~", "<(_ _)>", "(*_ _)人",
    ],
    // その他
    &[
        "(-_-)", "(・_・;)", "(^_^;)", "(￣▽￣)", "(￣ー￣)", "(=_=)", "(-.-)zzZ", "(・ω・)",
        "( ˘ω˘ )", "(´-ω-`)", "┐(´ー`)┌", "(¬_¬)", "_(:3」∠)_", "(=^・^=)", "U・ᴥ・U",
    ],
];

const SYMBOL_CATEGORIES: [&str; 8] = ["最近", "1?#", "()", "→", "+-×÷", "①", "◇", "[全]"];

#[rustfmt::skip]
const SYMBOLS: [&[&str]; 7] = [
    // 1?#
    &[
        "!", "?", "#", "$", "%", "&", "*", "@", "^", "_", "~", "|",
        "\\", "/", ":", ";", ",", ".", "'", "\"", "`", "-", "+", "=",
        "、", "。", "・", "…", "‥", "ー", "〜", "々", "〆", "※", "〒", "￥",
    ],
    // ()
    &[
        "(", ")", "[", "]", "{", "}", "<", ">", "「", "」", "『", "』",
        "【", "】", "〔", "〕", "《", "》", "〈", "〉", "（", "）", "［", "］",
        "｛", "｝", "＜", "＞", "≪", "≫", "“", "”", "‘", "’",
    ],
    // →
    &[
        "→", "←", "↑", "↓", "↔", "↕", "⇒", "⇔", "⇐", "↗", "↘", "↙",
        "↖", "⇑", "⇓", "↩", "↪", "⤴", "⤵", "▲", "▼", "△", "▽", "▶",
        "◀", "▷", "◁",
    ],
    // +-×÷
    &[
        "+", "−", "×", "÷", "=", "≠", "±", "<", ">", "≦", "≧", "≒",
        "≡", "∞", "√", "∴", "∵", "∫", "∑", "∂", "∇", "∈", "∋", "⊂",
        "⊃", "∪", "∩", "∧", "∨", "¬", "∀", "∃", "%", "‰", "°", "′",
        "″", "℃", "π", "α", "β", "γ", "θ", "λ", "μ", "σ", "Ω",
    ],
    // ①
    &[
        "①", "②", "③", "④", "⑤", "⑥", "⑦", "⑧", "⑨", "⑩", "⑪", "⑫",
        "⑬", "⑭", "⑮", "⑯", "⑰", "⑱", "⑲", "⑳", "Ⅰ", "Ⅱ", "Ⅲ", "Ⅳ",
        "Ⅴ", "Ⅵ", "Ⅶ", "Ⅷ", "Ⅸ", "Ⅹ", "ⅰ", "ⅱ", "ⅲ", "ⅳ", "ⅴ", "ⅵ",
        "ⅶ", "ⅷ", "ⅸ", "ⅹ", "❶", "❷", "❸", "❹", "❺", "❻", "❼", "❽",
        "❾", "❿", "㈱", "㈲", "№", "℡", "㎜", "㎝", "㎞", "㎡", "㎏",
    ],
    // ◇
    &[
        "◇", "◆", "□", "■", "○", "●", "◎", "〇", "◯", "☆", "★", "♡",
        "♥", "♢", "♦", "♧", "♣", "♤", "♠", "♪", "♫", "♬", "♭", "♯",
        "◐", "◑", "▣", "▤", "▥", "▦", "▧", "▨", "▩", "※", "〓", "§",
        "¶", "†", "‡", "♂", "♀", "☀", "☁", "☂", "☃", "✓", "✔", "✕",
        "✖", "✗", "✘",
    ],
    // [全]
    &[
        "０", "１", "２", "３", "４", "５", "６", "７", "８", "９", "Ａ", "Ｂ",
        "Ｃ", "Ｄ", "Ｅ", "Ｆ", "Ｇ", "Ｈ", "Ｉ", "Ｊ", "Ｋ", "Ｌ", "Ｍ", "Ｎ",
        "Ｏ", "Ｐ", "Ｑ", "Ｒ", "Ｓ", "Ｔ", "Ｕ", "Ｖ", "Ｗ", "Ｘ", "Ｙ", "Ｚ",
        "ａ", "ｂ", "ｃ", "ｄ", "ｅ", "ｆ", "ｇ", "ｈ", "ｉ", "ｊ", "ｋ", "ｌ",
        "ｍ", "ｎ", "ｏ", "ｐ", "ｑ", "ｒ", "ｓ", "ｔ", "ｕ", "ｖ", "ｗ", "ｘ",
        "ｙ", "ｚ", "！", "＂", "＃", "＄", "％", "＆", "＇", "＊", "＋", "，",
        "－", "．", "／", "：", "；", "＝", "？", "＠", "＼", "＾", "＿", "｀",
        "｜", "～",
    ],
];

#[cfg(test)]
mod tests {
    use super::*;

    fn geometry(page: Page) -> Geometry {
        // 360 x 260 px: strip 41.6, bar 46.8, grid 171.6, cells 42.9.
        Geometry::new(page, 360.0, 260.0)
    }

    #[test]
    fn every_page_has_a_list_per_fixed_category() {
        for page in Page::ALL {
            let categories = page.categories().len();
            for category in 1..categories {
                assert!(
                    !page.fixed(category).is_empty(),
                    "{page:?} category {category} is empty"
                );
            }
            assert!(page.fixed(categories).is_empty());
        }
    }

    #[test]
    fn emoji_items_are_short_enough_to_draw() {
        // The renderer draws labels from a 64-unit UTF-16 buffer.
        for page in Page::ALL {
            for category in 1..page.categories().len() {
                for item in page.fixed(category) {
                    assert!(item.encode_utf16().count() <= 64, "{item}");
                }
            }
        }
    }

    #[test]
    fn grid_columns_follow_the_cell_size() {
        let emoji = geometry(Page::Emoji);
        assert_eq!(emoji.columns, 8);
        assert!((emoji.cell_w - 45.0).abs() < 0.01);
        let kaomoji = geometry(Page::Kaomoji);
        assert_eq!(kaomoji.columns, 2);
        assert!((emoji.strip.h + emoji.grid.h + emoji.bar.h - 260.0).abs() < 0.01);
    }

    #[test]
    fn hit_finds_categories_cells_and_bar_buttons() {
        let g = geometry(Page::Emoji);
        assert_eq!(g.hit(10.0, 10.0, 100, 10, 0.0), Some(Hit::Category(0)));
        assert_eq!(g.hit(359.0, 10.0, 100, 10, 0.0), Some(Hit::Category(9)));
        let cell = g.cell_rect(9, 0.0);
        assert_eq!(
            g.hit(cell.x + 1.0, cell.y + 1.0, 100, 10, 0.0),
            Some(Hit::Cell(9))
        );
        // Scrolled one row down, the same point is the next row.
        assert_eq!(
            g.hit(cell.x + 1.0, cell.y + 1.0, 100, 10, g.cell_h),
            Some(Hit::Cell(17))
        );
        // Past the last item there is nothing.
        assert_eq!(g.hit(cell.x + 1.0, cell.y + 1.0, 9, 10, 0.0), None);
        assert_eq!(
            g.hit(1.0, 259.0, 100, 10, 0.0),
            Some(Hit::Bar(BarButton::Back))
        );
        assert_eq!(
            g.hit(359.0, 259.0, 100, 10, 0.0),
            Some(Hit::Bar(BarButton::BackSpace))
        );
        let symbol = g.bar_rect(BarButton::Page(Page::Symbol));
        assert_eq!(
            g.hit(symbol.x + 1.0, 259.0, 100, 10, 0.0),
            Some(Hit::Bar(BarButton::Page(Page::Symbol)))
        );
        assert_eq!(g.hit(-1.0, 100.0, 100, 10, 0.0), None);
    }

    #[test]
    fn visible_range_covers_partial_rows_only() {
        let g = geometry(Page::Emoji);
        assert_eq!(g.visible(100, 0.0), 0..32);
        // Half a row scrolled: five rows are partly visible.
        assert_eq!(g.visible(100, g.cell_h * 0.5), 0..40);
        assert_eq!(g.visible(100, g.cell_h * 2.0), 16..48);
        assert_eq!(g.visible(10, 0.0), 0..10);
        assert_eq!(g.visible(0, 0.0), 0..0);
    }

    #[test]
    fn scroll_is_clamped_to_the_content() {
        let g = geometry(Page::Emoji);
        let mut panel = Panel::new(Recents::default());
        assert_eq!(panel.category(), 1);
        let count = panel.count();
        let rows = count.div_ceil(g.columns) as f32;
        panel.set_scroll(1.0e9, &g);
        assert!((panel.scroll - (rows * g.cell_h - g.grid.h)).abs() < 0.01);
        panel.set_scroll(-5.0, &g);
        assert_eq!(panel.scroll, 0.0);
        panel.set_scroll(30.0, &g);
        panel.select_category(2);
        assert_eq!(panel.scroll, 0.0);
    }

    #[test]
    fn picks_go_to_the_front_of_the_recents() {
        let mut panel = Panel::new(Recents::default());
        panel.select_page(Page::Symbol);
        panel.select_category(6);
        assert_eq!(panel.pick(0).as_deref(), Some("◇"));
        assert_eq!(panel.pick(1).as_deref(), Some("◆"));
        assert_eq!(panel.pick(0).as_deref(), Some("◇"));
        assert!(panel.recents_dirty);
        assert_eq!(panel.recents.get(Page::Symbol), ["◇", "◆"]);
        assert!(panel.recents.get(Page::Emoji).is_empty());

        // Picking from the recents keeps their order on screen.
        panel.select_category(0);
        panel.recents_dirty = false;
        assert_eq!(panel.pick(1).as_deref(), Some("◆"));
        assert_eq!(panel.recents.get(Page::Symbol), ["◇", "◆"]);
        assert!(!panel.recents_dirty);
        assert_eq!(panel.pick(5), None);
    }

    #[test]
    fn recents_open_first_when_present() {
        let mut recents = Recents::default();
        recents.add(Page::Kaomoji, "(^^)");
        let mut panel = Panel::new(recents);
        assert_eq!(panel.category(), 1);
        panel.select_page(Page::Kaomoji);
        assert_eq!(panel.category(), 0);
        assert_eq!(panel.item(0), Some("(^^)"));
    }

    #[test]
    fn recents_are_capped() {
        let mut recents = Recents::default();
        for n in 0..RECENT_LIMIT + 5 {
            recents.add(Page::Emoji, &n.to_string());
        }
        let list = recents.get(Page::Emoji);
        assert_eq!(list.len(), RECENT_LIMIT);
        assert_eq!(list[0], (RECENT_LIMIT + 4).to_string());
    }

    #[test]
    fn recents_round_trip_and_skip_bad_lines() {
        let mut recents = Recents::default();
        recents.add(Page::Emoji, "\u{1F600}");
        recents.add(Page::Emoji, "\u{1F44D}");
        recents.add(Page::Kaomoji, "\\(^o^)/");
        recents.add(Page::Symbol, "☆");
        let text = recents.serialize();
        assert_eq!(Recents::parse(&text), recents);

        let parsed = Recents::parse("x\tbad\nno tab\ne\t\ns\t☆\ns\t☆\n");
        assert_eq!(parsed.get(Page::Symbol), ["☆"]);
        assert!(parsed.get(Page::Emoji).is_empty());
    }
}
