//! Direct2D / DirectWrite renderer.
//!
//! Everything here is lazy: [`Renderer::new`] only builds an empty struct.
//! The factories, the window render target, its brushes and the text formats
//! are created on the first [`Renderer::draw`] and then reused. Painting never
//! schedules timers or polls; `WM_PAINT` simply calls [`Renderer::draw`].

use windows::core::{w, Result, PCWSTR};
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Foundation::{D2DERR_RECREATE_TARGET, HWND, RECT};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_IGNORE, D2D1_COLOR_F, D2D1_PIXEL_FORMAT, D2D_RECT_F, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Factory, ID2D1HwndRenderTarget, ID2D1SolidColorBrush,
    D2D1_ANTIALIAS_MODE_ALIASED, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_DRAW_TEXT_OPTIONS,
    D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT, D2D1_DRAW_TEXT_OPTIONS_NONE,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_FEATURE_LEVEL_DEFAULT,
    D2D1_HWND_RENDER_TARGET_PROPERTIES, D2D1_PRESENT_OPTIONS_NONE, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_TYPE_DEFAULT, D2D1_RENDER_TARGET_USAGE_NONE, D2D1_ROUNDED_RECT,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteFontCollection, IDWriteTextFormat,
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT_NORMAL, DWRITE_MEASURING_MODE_NATURAL, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_TRAILING,
    DWRITE_TEXT_METRICS, DWRITE_WORD_WRAPPING_NO_WRAP,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_UNKNOWN;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::WindowsAndMessaging::GetClientRect;

use crate::conversion::StripLayout;
use crate::emoji::{self, BarButton, Hit, Panel};
use crate::flick::FlickDir;
use crate::fullkb::{self, Latch, Modifier, Sticky};
use crate::layout::{
    inset, key_rect, shift_into, union, CustomKey, Direction, Key, KeyColor, KeyEntry, Label,
    Layout, RectF, SystemKey, Variation,
};
use crate::longpress::popup_layout;

/// Fraction of a key cell used as the gap between neighbouring keys.
const GAP_RATIO: f32 = 0.03;
/// Corner radius as a fraction of the shorter key side.
const RADIUS_RATIO: f32 = 0.12;
/// Main label size as a fraction of the key height.
const MAIN_SCALE: f32 = 0.4;
/// Direction label size as a fraction of the key height.
const DIRECTION_SCALE: f32 = 0.22;
/// Text formats are rebuilt when the key height moves by more than this.
const SIZE_EPSILON: f32 = 0.5;
/// A label may use at most this fraction of its key width before it shrinks.
const LABEL_FIT_RATIO: f32 = 0.85;
/// Generous layout width used only to measure a label's natural width.
const MEASURE_WIDTH: f32 = 4096.0;

/// Font for key labels.
const TEXT_FONT: PCWSTR = w!("Yu Gothic UI");
/// Font carrying the Segoe Fluent Icons glyphs.
const ICON_FONT: PCWSTR = w!("Segoe Fluent Icons");
/// Colour emoji font of the emoji panel.
const EMOJI_FONT: PCWSTR = w!("Segoe UI Emoji");
/// Segoe Fluent Icons "backspace" glyph.
const BACKSPACE_GLYPH: &str = "\u{E750}";
/// Shown in an empty recents category.
const NO_RECENTS: &str = "最近使ったものはまだありません";

/// Emoji size as a fraction of a panel cell's height.
const PANEL_EMOJI_SCALE: f32 = 0.62;
/// Symbol and kaomoji size as a fraction of a panel cell's height.
const PANEL_TEXT_SCALE: f32 = 0.42;
/// Kaomoji size as a fraction of a panel cell's height.
const PANEL_KAOMOJI_SCALE: f32 = 0.34;
/// Category label size as a fraction of the strip height.
const PANEL_STRIP_SCALE: f32 = 0.5;
/// Bottom bar label size as a fraction of the bar height.
const PANEL_BAR_SCALE: f32 = 0.38;

/// Window background (#202124).
const BACKGROUND: D2D1_COLOR_F = rgb(0x20, 0x21, 0x24);
/// Regular key (#3C4043).
const KEY_NORMAL: D2D1_COLOR_F = rgb(0x3C, 0x40, 0x43);
/// Special key (#2A2B2E).
const KEY_SPECIAL: D2D1_COLOR_F = rgb(0x2A, 0x2B, 0x2E);
/// Selected key (#8AB4F8).
const KEY_SELECTED: D2D1_COLOR_F = rgb(0x8A, 0xB4, 0xF8);
/// Pressed key (#5F6368).
const KEY_PRESSED: D2D1_COLOR_F = rgb(0x5F, 0x63, 0x68);
/// Label colour.
const LABEL: D2D1_COLOR_F = rgb(0xFF, 0xFF, 0xFF);
/// Label colour on a highlighted (#8AB4F8) key (#202124).
const LABEL_DARK: D2D1_COLOR_F = rgb(0x20, 0x21, 0x24);
/// Drag bar background (#2A2B2E).
const BAR: D2D1_COLOR_F = rgb(0x2A, 0x2B, 0x2E);
/// Grip pill on the drag bar (#9AA0A6).
const GRIP: D2D1_COLOR_F = rgb(0x9A, 0xA0, 0xA6);
/// Modifier latched until tapped again (#1A73E8). A one-shot latch uses
/// [`KEY_SELECTED`].
const KEY_LOCKED: D2D1_COLOR_F = rgb(0x1A, 0x73, 0xE8);

/// Label of the space key while it moves the cursor.
const CURSOR_BAR_LABEL: &str = "\u{2190}   \u{2192}";
/// Segoe Fluent Icons "keyboard" glyph of the full-keyboard button.
const KEYBOARD_GLYPH: &str = "\u{E765}";
/// Height of the candidate strip text as a fraction of the bar height.
pub(crate) const STRIP_TEXT_SCALE: f32 = 0.5;
/// Icon size on the drag bar as a fraction of the bar height.
const BAR_ICON_SCALE: f32 = 0.6;

/// Grip width as a fraction of the bar height (36 DIP on a 28 DIP bar).
const GRIP_WIDTH_RATIO: f32 = 36.0 / 28.0;
/// Grip height as a fraction of the bar height (4 DIP on a 28 DIP bar).
const GRIP_HEIGHT_RATIO: f32 = 4.0 / 28.0;

/// Builds an opaque colour from 8-bit channels.
const fn rgb(r: u8, g: u8, b: u8) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: r as f32 / 255.0,
        g: g as f32 / 255.0,
        b: b as f32 / 255.0,
        a: 1.0,
    }
}

/// Geometry of one frame in pixels: the drag bar sits on top of the key area.
#[derive(Clone, Copy)]
struct Frame {
    width: f32,
    bar_height: f32,
    keys_height: f32,
}

/// One solid brush per key colour plus the label brushes.
struct Brushes {
    normal: ID2D1SolidColorBrush,
    special: ID2D1SolidColorBrush,
    selected: ID2D1SolidColorBrush,
    pressed: ID2D1SolidColorBrush,
    label: ID2D1SolidColorBrush,
    dark: ID2D1SolidColorBrush,
    bar: ID2D1SolidColorBrush,
    grip: ID2D1SolidColorBrush,
    locked: ID2D1SolidColorBrush,
}

/// Cached text formats, tied to the key height they were built for.
struct TextFormats {
    main: IDWriteTextFormat,
    direction: IDWriteTextFormat,
    icon: IDWriteTextFormat,
    /// Icon format for the drag bar buttons.
    bar_icon: IDWriteTextFormat,
    /// Candidate strip text on the drag bar.
    strip: IDWriteTextFormat,
    key_height: f32,
    bar_height: f32,
}

/// Text formats of the emoji panel, tied to the panel height.
struct PanelFormats {
    emoji: IDWriteTextFormat,
    text: IDWriteTextFormat,
    kaomoji: IDWriteTextFormat,
    strip_emoji: IDWriteTextFormat,
    strip_text: IDWriteTextFormat,
    bar_text: IDWriteTextFormat,
    bar_emoji: IDWriteTextFormat,
    bar_icon: IDWriteTextFormat,
    height: f32,
}

/// The emoji panel to draw.
#[derive(Clone, Copy)]
pub(crate) struct PanelView<'a> {
    pub panel: &'a Panel,
    /// What the finger is on (not while scrolling).
    pub pressed: Option<Hit>,
}

/// The long-press variation popup to draw.
#[derive(Clone, Copy)]
pub(crate) struct PopupView {
    /// Index of the held key.
    pub key: usize,
    /// Index of the highlighted variation.
    pub selected: usize,
}

/// The candidate strip that replaces the drag bar while a reading is open.
#[derive(Clone, Copy)]
pub(crate) struct StripView<'a> {
    /// The reading, then its candidates.
    pub cells: &'a [&'a str],
    /// The cell picked with Space, if any.
    pub selected: Option<usize>,
    /// Horizontal scroll in pixels.
    pub scroll: f32,
}

/// Direct2D renderer for the keyboard window.
#[derive(Default)]
pub(crate) struct Renderer {
    factory: Option<ID2D1Factory>,
    dwrite: Option<IDWriteFactory>,
    target: Option<ID2D1HwndRenderTarget>,
    brushes: Option<Brushes>,
    text: Option<TextFormats>,
    panel_text: Option<PanelFormats>,
    size: (u32, u32),
}

impl Renderer {
    /// Creates an empty renderer. No COM object is created here.
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Records a new client size (from `WM_SIZE`). The render target is
    /// resized in place when it already exists.
    pub(crate) fn resize(&mut self, w: u32, h: u32) {
        self.size = (w, h);

        let size = D2D_SIZE_U {
            width: w,
            height: h,
        };
        let failed = match self.target.as_ref() {
            Some(target) => unsafe { target.Resize(&size) }.is_err(),
            None => false,
        };
        if failed {
            self.drop_target();
        }
    }

    /// Paints `layout` into `hwnd`. `pressed` holds the indexes of keys that
    /// are currently held down. `guide` is the key whose flick guide is
    /// shown, with the current flick direction. `bar_height` is the height
    /// in pixels of the drag bar above the key area. `popup` is the
    /// long-press variation row, if one is open. `cursor_bar` is the key
    /// held as a cursor bar (long-pressed space), which shows arrows.
    /// `strip` replaces the drag bar with conversion candidates.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn draw(
        &mut self,
        hwnd: HWND,
        layout: &Layout,
        pressed: &[usize],
        guide: Option<(usize, FlickDir)>,
        popup: Option<PopupView>,
        cursor_bar: Option<usize>,
        strip: Option<StripView>,
        bar_height: f32,
    ) {
        let mut client = RECT::default();
        if unsafe { GetClientRect(hwnd, &mut client) }.is_err() {
            return;
        }

        let width = client.right - client.left;
        let height = client.bottom - client.top;
        if width <= 0 || height <= 0 {
            return;
        }

        let bar_height = bar_height.clamp(0.0, height as f32);
        let keys_height = height as f32 - bar_height;
        let (width, height) = (width as u32, height as u32);
        if !self.ensure(
            hwnd,
            width,
            height,
            key_height(layout, keys_height),
            bar_height,
        ) {
            return;
        }

        let frame = Frame {
            width: width as f32,
            bar_height,
            keys_height,
        };
        if self.paint(layout, pressed, guide, popup, cursor_bar, strip, frame) {
            self.drop_target();
        }
    }

    /// Paints the JIS full keyboard into `hwnd`. It fills the whole client
    /// area (no drag bar). `pressed` holds the `(row, col)` of held keys and
    /// `sticky` decides the modifier colours and the shifted labels.
    pub(crate) fn draw_full(&mut self, hwnd: HWND, pressed: &[(usize, usize)], sticky: &Sticky) {
        let mut client = RECT::default();
        if unsafe { GetClientRect(hwnd, &mut client) }.is_err() {
            return;
        }

        let width = client.right - client.left;
        let height = client.bottom - client.top;
        if width <= 0 || height <= 0 {
            return;
        }

        let row_height = height as f32 / fullkb::rows().len() as f32;
        let (width, height) = (width as u32, height as u32);
        if !self.ensure(hwnd, width, height, row_height, 0.0) {
            return;
        }

        if self.paint_full(pressed, sticky, width as f32, height as f32) {
            self.drop_target();
        }
    }

    /// Paints the emoji panel below the drag bar of `hwnd`.
    pub(crate) fn draw_panel(&mut self, hwnd: HWND, view: PanelView, bar_height: f32) {
        let mut client = RECT::default();
        if unsafe { GetClientRect(hwnd, &mut client) }.is_err() {
            return;
        }

        let width = client.right - client.left;
        let height = client.bottom - client.top;
        if width <= 0 || height <= 0 {
            return;
        }

        let bar_height = bar_height.clamp(0.0, height as f32);
        let keys_height = height as f32 - bar_height;
        // Keep the keyboard's label formats so going back does not rebuild them.
        let key_height = self
            .text
            .as_ref()
            .map_or(keys_height / 4.0, |text| text.key_height);
        let (width, height) = (width as u32, height as u32);
        if !self.ensure(hwnd, width, height, key_height, bar_height) {
            return;
        }
        if !self.ensure_panel_formats(keys_height) {
            return;
        }

        let frame = Frame {
            width: width as f32,
            bar_height,
            keys_height,
        };
        if self.paint_panel(view, frame) {
            self.drop_target();
        }
    }

    /// Builds the panel text formats for a panel `height` pixels tall.
    fn ensure_panel_formats(&mut self, height: f32) -> bool {
        if let Some(formats) = self.panel_text.as_ref() {
            if (formats.height - height).abs() < SIZE_EPSILON {
                return true;
            }
        }
        let Some(dwrite) = self.dwrite.as_ref() else {
            return false;
        };
        match create_panel_formats(dwrite, height) {
            Ok(formats) => {
                self.panel_text = Some(formats);
                true
            }
            Err(_) => false,
        }
    }

    /// Draws one frame of the emoji panel. Returns `true` when the render
    /// target must be recreated.
    fn paint_panel(&self, view: PanelView, frame: Frame) -> bool {
        let (Some(target), Some(brushes), Some(text), Some(panel_text), Some(dwrite)) = (
            self.target.as_ref(),
            self.brushes.as_ref(),
            self.text.as_ref(),
            self.panel_text.as_ref(),
            self.dwrite.as_ref(),
        ) else {
            return false;
        };
        let panel = view.panel;
        let page = panel.page;
        let geometry = emoji::Geometry::new(page, frame.width, frame.keys_height);
        // Panel coordinates start below the drag bar.
        let place = |rect: RectF| RectF {
            y: rect.y + frame.bar_height,
            ..rect
        };

        unsafe {
            target.BeginDraw();
            target.Clear(Some(&BACKGROUND));
        }
        draw_bar(target, brushes, text, dwrite, frame);

        // Category strip.
        unsafe {
            target.FillRectangle(&to_rect(place(geometry.strip)), &brushes.special);
        }
        let categories = page.categories();
        for (index, label) in categories.iter().enumerate() {
            let rect = inset(
                place(geometry.category_rect(index, categories.len())),
                GAP_RATIO,
            );
            let selected = index == panel.category();
            let (fill, brush) = if view.pressed == Some(Hit::Category(index)) {
                (Some(&brushes.pressed), &brushes.label)
            } else if selected {
                (Some(&brushes.selected), &brushes.dark)
            } else {
                (None, &brushes.label)
            };
            if let Some(fill) = fill {
                fill_rounded(target, fill, rect);
            }
            let format = if page.is_emoji() {
                &panel_text.strip_emoji
            } else {
                &panel_text.strip_text
            };
            draw_text_with(
                dwrite,
                target,
                brush,
                format,
                label,
                rect,
                D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                !page.is_emoji(),
            );
        }

        // Grid: only the rows in view are drawn, clipped to the grid.
        let grid = place(geometry.grid);
        unsafe {
            target.PushAxisAlignedClip(&to_rect(grid), D2D1_ANTIALIAS_MODE_ALIASED);
        }
        let count = panel.count();
        let (format, fit) = match page {
            emoji::Page::Emoji => (&panel_text.emoji, false),
            emoji::Page::Kaomoji => (&panel_text.kaomoji, true),
            emoji::Page::Symbol => (&panel_text.text, true),
        };
        for index in geometry.visible(count, panel.scroll) {
            let Some(item) = panel.item(index) else {
                continue;
            };
            let rect = inset(place(geometry.cell_rect(index, panel.scroll)), GAP_RATIO);
            if view.pressed == Some(Hit::Cell(index)) {
                fill_rounded(target, &brushes.pressed, rect);
            } else if page == emoji::Page::Kaomoji {
                fill_rounded(target, &brushes.normal, rect);
            }
            draw_text_with(
                dwrite,
                target,
                &brushes.label,
                format,
                item,
                rect,
                D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                fit,
            );
        }
        if count == 0 {
            draw_text(
                dwrite,
                target,
                &brushes.grip,
                &panel_text.strip_text,
                NO_RECENTS,
                grid,
            );
        }
        unsafe {
            target.PopAxisAlignedClip();
        }

        // Bottom bar.
        for button in BarButton::ALL {
            let rect = inset(place(geometry.bar_rect(button)), GAP_RATIO);
            let (fill, brush) = if view.pressed == Some(Hit::Bar(button)) {
                (&brushes.pressed, &brushes.label)
            } else if button == BarButton::Page(page) {
                (&brushes.selected, &brushes.dark)
            } else {
                (&brushes.special, &brushes.label)
            };
            fill_rounded(target, fill, rect);
            let (format, label) = match button {
                BarButton::BackSpace => (&panel_text.bar_icon, BACKSPACE_GLYPH),
                BarButton::Page(emoji::Page::Emoji) => (&panel_text.bar_emoji, button.label()),
                _ => (&panel_text.bar_text, button.label()),
            };
            draw_text_with(
                dwrite,
                target,
                brush,
                format,
                label,
                rect,
                D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                false,
            );
        }

        match unsafe { target.EndDraw(None, None) } {
            Ok(()) => false,
            Err(error) => error.code() == D2DERR_RECREATE_TARGET,
        }
    }

    /// Draws one frame of the full keyboard. Returns `true` when the render
    /// target must be recreated.
    fn paint_full(
        &self,
        pressed: &[(usize, usize)],
        sticky: &Sticky,
        width: f32,
        height: f32,
    ) -> bool {
        let (Some(target), Some(brushes), Some(text), Some(dwrite)) = (
            self.target.as_ref(),
            self.brushes.as_ref(),
            self.text.as_ref(),
            self.dwrite.as_ref(),
        ) else {
            return false;
        };

        unsafe {
            target.BeginDraw();
            target.Clear(Some(&BACKGROUND));
        }

        let shift = sticky.shift_active();
        for (row, keys) in fullkb::rows().iter().enumerate() {
            for (col, key) in keys.iter().enumerate() {
                let Some(cell) = fullkb::cell(row, col, width, height) else {
                    continue;
                };
                let rect = inset(cell, GAP_RATIO);
                if rect.w <= 0.0 || rect.h <= 0.0 {
                    continue;
                }

                let latch = match key.kind {
                    fullkb::FullKind::Modifier(m) => sticky.state(m),
                    _ => Latch::Off,
                };
                let (fill, label) = if pressed.contains(&(row, col)) {
                    (&brushes.pressed, &brushes.label)
                } else {
                    match latch {
                        Latch::Once => (&brushes.selected, &brushes.dark),
                        Latch::Locked => (&brushes.locked, &brushes.label),
                        Latch::Off if key.is_special() => (&brushes.special, &brushes.label),
                        Latch::Off => (&brushes.normal, &brushes.label),
                    }
                };
                fill_rounded(target, fill, rect);
                draw_text(
                    dwrite,
                    target,
                    label,
                    &text.main,
                    key.display_label(shift && !is_shift_key(key)),
                    rect,
                );
            }
        }

        match unsafe { target.EndDraw(None, None) } {
            Ok(()) => false,
            Err(error) => error.code() == D2DERR_RECREATE_TARGET,
        }
    }

    /// Creates the factories, render target, brushes and text formats as
    /// needed. Returns `false` when the renderer cannot paint this frame.
    fn ensure(
        &mut self,
        hwnd: HWND,
        width: u32,
        height: u32,
        key_height: f32,
        bar_height: f32,
    ) -> bool {
        if self.factory.is_none() {
            // A single-threaded Direct2D factory needs COM on this thread.
            let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
            match unsafe {
                D2D1CreateFactory::<ID2D1Factory>(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)
            } {
                Ok(factory) => self.factory = Some(factory),
                Err(_) => return false,
            }
        }

        if self.dwrite.is_none() {
            match unsafe { DWriteCreateFactory::<IDWriteFactory>(DWRITE_FACTORY_TYPE_SHARED) } {
                Ok(factory) => self.dwrite = Some(factory),
                Err(_) => return false,
            }
        }

        let Some(factory) = self.factory.as_ref() else {
            return false;
        };

        if self.target.is_some() && self.size != (width, height) {
            let size = D2D_SIZE_U { width, height };
            let failed = match self.target.as_ref() {
                Some(target) => unsafe { target.Resize(&size) }.is_err(),
                None => false,
            };
            if failed {
                self.target = None;
                self.brushes = None;
            }
        }

        if self.target.is_none() {
            let target = match create_target(factory, hwnd, width, height) {
                Ok(target) => target,
                Err(_) => return false,
            };
            let brushes = match create_brushes(&target) {
                Ok(brushes) => brushes,
                Err(_) => return false,
            };
            self.target = Some(target);
            self.brushes = Some(brushes);
        }
        self.size = (width, height);

        let Some(dwrite) = self.dwrite.as_ref() else {
            return false;
        };
        ensure_text_formats(dwrite, &mut self.text, key_height, bar_height)
    }

    /// Draws one frame. Returns `true` when the render target must be
    /// recreated.
    #[allow(clippy::too_many_arguments)]
    fn paint(
        &self,
        layout: &Layout,
        pressed: &[usize],
        guide: Option<(usize, FlickDir)>,
        popup: Option<PopupView>,
        cursor_bar: Option<usize>,
        strip: Option<StripView>,
        frame: Frame,
    ) -> bool {
        let (Some(target), Some(brushes), Some(text), Some(dwrite)) = (
            self.target.as_ref(),
            self.brushes.as_ref(),
            self.text.as_ref(),
            self.dwrite.as_ref(),
        ) else {
            return false;
        };

        unsafe {
            target.BeginDraw();
            target.Clear(Some(&BACKGROUND));
        }

        match strip {
            Some(strip) => draw_strip(target, brushes, text, dwrite, strip, frame),
            None => draw_bar(target, brushes, text, dwrite, frame),
        }

        for (index, entry) in layout.interface.keys.iter().enumerate() {
            let Some(rect) = key_cell(layout, index, frame) else {
                continue;
            };

            let brush = key_brush(brushes, entry, pressed.contains(&index));
            fill_rounded(target, brush, rect);
            if cursor_bar == Some(index) {
                draw_text(
                    dwrite,
                    target,
                    &brushes.label,
                    &text.main,
                    CURSOR_BAR_LABEL,
                    rect,
                );
                continue;
            }
            draw_label(
                target,
                &brushes.label,
                text,
                dwrite,
                &layout.language,
                entry,
                rect,
            );
        }

        if let Some(guide) = guide {
            draw_guide(target, brushes, text, dwrite, layout, guide, frame);
        }

        if let Some(popup) = popup {
            draw_popup(target, brushes, text, dwrite, layout, popup, frame);
        }

        match unsafe { target.EndDraw(None, None) } {
            Ok(()) => false,
            Err(error) => error.code() == D2DERR_RECREATE_TARGET,
        }
    }

    /// Drops the target and its brushes so the next paint recreates them.
    fn drop_target(&mut self) {
        self.target = None;
        self.brushes = None;
    }
}

/// Drawn (inset) rectangle of key `index` in client coordinates, or `None`
/// when it has no area.
fn key_cell(layout: &Layout, index: usize, frame: Frame) -> Option<RectF> {
    let cell = key_rect(layout, index, frame.width, frame.keys_height);
    let mut rect = inset(cell, GAP_RATIO);
    rect.y += frame.bar_height;
    (rect.w > 0.0 && rect.h > 0.0).then_some(rect)
}

/// Fills a rounded rectangle with the key corner radius.
fn fill_rounded(target: &ID2D1HwndRenderTarget, brush: &ID2D1SolidColorBrush, rect: RectF) {
    let radius = rect.w.min(rect.h) * RADIUS_RATIO;
    let rounded = D2D1_ROUNDED_RECT {
        rect: to_rect(rect),
        radiusX: radius,
        radiusY: radius,
    };
    unsafe {
        target.FillRoundedRectangle(&rounded, brush);
    }
}

/// Whether `key` is one of the Shift keys (their label never changes).
fn is_shift_key(key: &fullkb::FullKey) -> bool {
    key.kind == fullkb::FullKind::Modifier(Modifier::Shift)
}

/// Square at the left end of the drag bar that holds the full-keyboard
/// button, for a bar `bar_height` pixels tall.
pub(crate) fn keyboard_button_rect(bar_height: f32) -> RectF {
    RectF {
        x: 0.0,
        y: 0.0,
        w: bar_height * KEYBOARD_BUTTON_WIDTH_RATIO,
        h: bar_height,
    }
}

/// Width of the full-keyboard button as a multiple of the bar height.
const KEYBOARD_BUTTON_WIDTH_RATIO: f32 = 1.5;

/// Draws the drag bar with its centred grip and the full-keyboard button at
/// its left end.
fn draw_bar(
    target: &ID2D1HwndRenderTarget,
    brushes: &Brushes,
    text: &TextFormats,
    dwrite: &IDWriteFactory,
    frame: Frame,
) {
    if frame.bar_height <= 0.0 {
        return;
    }

    let bar = RectF {
        x: 0.0,
        y: 0.0,
        w: frame.width,
        h: frame.bar_height,
    };
    unsafe {
        target.FillRectangle(&to_rect(bar), &brushes.bar);
    }

    let grip_w = frame.bar_height * GRIP_WIDTH_RATIO;
    let grip_h = frame.bar_height * GRIP_HEIGHT_RATIO;
    let grip = D2D1_ROUNDED_RECT {
        rect: to_rect(RectF {
            x: (frame.width - grip_w) * 0.5,
            y: (frame.bar_height - grip_h) * 0.5,
            w: grip_w,
            h: grip_h,
        }),
        radiusX: grip_h * 0.5,
        radiusY: grip_h * 0.5,
    };
    unsafe {
        target.FillRoundedRectangle(&grip, &brushes.grip);
    }

    draw_text(
        dwrite,
        target,
        &brushes.grip,
        &text.bar_icon,
        KEYBOARD_GLYPH,
        keyboard_button_rect(frame.bar_height),
    );
}

/// Draws the candidate strip in place of the drag bar: the reading
/// (underlined) and then its candidates, scrolled sideways. The cell picked
/// with Space is highlighted.
fn draw_strip(
    target: &ID2D1HwndRenderTarget,
    brushes: &Brushes,
    text: &TextFormats,
    dwrite: &IDWriteFactory,
    strip: StripView,
    frame: Frame,
) {
    if frame.bar_height <= 0.0 {
        return;
    }
    let bar = RectF {
        x: 0.0,
        y: 0.0,
        w: frame.width,
        h: frame.bar_height,
    };
    unsafe {
        target.FillRectangle(&to_rect(bar), &brushes.bar);
        target.PushAxisAlignedClip(&to_rect(bar), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
    }

    let font = frame.bar_height * STRIP_TEXT_SCALE;
    let layout = StripLayout::new(strip.cells, font, frame.width);
    let line = (frame.bar_height * 0.04).max(1.0);
    for (index, cell) in strip.cells.iter().enumerate() {
        let x = layout.lefts[index] - strip.scroll;
        let w = layout.widths[index];
        if x + w <= 0.0 || x >= frame.width {
            continue;
        }
        let rect = RectF {
            x,
            y: 0.0,
            w,
            h: frame.bar_height,
        };
        let brush = if strip.selected == Some(index) {
            fill_rounded(target, &brushes.selected, inset(rect, GAP_RATIO));
            &brushes.dark
        } else {
            &brushes.label
        };
        draw_text(dwrite, target, brush, &text.strip, cell, rect);
        if index == 0 {
            // The reading is not sent yet; underline it like an IME does.
            let underline = RectF {
                x: x + font * 0.6,
                y: frame.bar_height * 0.8,
                w: (w - font * 1.2).max(0.0),
                h: line,
            };
            unsafe {
                target.FillRectangle(&to_rect(underline), brush);
            }
        }
        if index + 1 < strip.cells.len() {
            let separator = RectF {
                x: x + w - line * 0.5,
                y: frame.bar_height * 0.25,
                w: line,
                h: frame.bar_height * 0.5,
            };
            unsafe {
                target.FillRectangle(&to_rect(separator), &brushes.grip);
            }
        }
    }

    unsafe {
        target.PopAxisAlignedClip();
    }
}

/// Draws the flick guide for the pressed key `index`: the key itself is
/// highlighted and one box per flick variation sits next to it. The whole
/// cross is shifted as one piece so every box stays inside the client area.
fn draw_guide(
    target: &ID2D1HwndRenderTarget,
    brushes: &Brushes,
    text: &TextFormats,
    dwrite: &IDWriteFactory,
    layout: &Layout,
    guide: (usize, FlickDir),
    frame: Frame,
) {
    let (index, dir) = guide;
    let (Some(entry), Some(rect)) = (
        layout.interface.keys.get(index),
        key_cell(layout, index, frame),
    ) else {
        return;
    };
    let Key::Custom(custom) = &entry.key else {
        return;
    };

    // Collect the boxes first: the shift depends on the extent of all of them.
    let mut boxes = Vec::new();
    let mut bounds = rect;
    for variation in &custom.variations {
        let Variation::Flick {
            direction: Some(direction),
            key,
        } = variation
        else {
            continue;
        };
        let Some((flick, offset_x, offset_y)) = guide_offset(*direction) else {
            continue;
        };

        let boxed = RectF {
            x: rect.x + offset_x * rect.w,
            y: rect.y + offset_y * rect.h,
            ..rect
        };
        bounds = union(bounds, boxed);
        boxes.push((flick, boxed, variation_text(key)));
    }

    let (shift_x, shift_y) = shift_into(bounds, frame.width, frame.bar_height + frame.keys_height);
    let moved = |rect: RectF| RectF {
        x: rect.x + shift_x,
        y: rect.y + shift_y,
        ..rect
    };

    let key_rect = moved(rect);
    fill_rounded(target, &brushes.selected, key_rect);
    draw_label(
        target,
        &brushes.dark,
        text,
        dwrite,
        &layout.language,
        entry,
        key_rect,
    );

    for (flick, boxed, label) in boxes {
        let boxed = moved(boxed);
        let (fill, label_brush) = if flick == dir {
            (&brushes.selected, &brushes.dark)
        } else {
            (&brushes.pressed, &brushes.label)
        };
        fill_rounded(target, fill, boxed);
        draw_text(dwrite, target, label_brush, &text.main, label, boxed);
    }
}

/// Draws the long-press variation row above the held key, with the selected
/// variation highlighted. The row is kept inside the client area.
fn draw_popup(
    target: &ID2D1HwndRenderTarget,
    brushes: &Brushes,
    text: &TextFormats,
    dwrite: &IDWriteFactory,
    layout: &Layout,
    popup: PopupView,
    frame: Frame,
) {
    let Some(entry) = layout.interface.keys.get(popup.key) else {
        return;
    };
    let Key::Custom(custom) = &entry.key else {
        return;
    };

    let labels: Vec<&str> = custom
        .variations
        .iter()
        .filter_map(|variation| match variation {
            Variation::LongPress { key } => Some(variation_text(key)),
            Variation::Flick { .. } => None,
        })
        .collect();

    let mut cell = key_rect(layout, popup.key, frame.width, frame.keys_height);
    cell.y += frame.bar_height;
    let row = popup_layout(
        cell,
        labels.len(),
        frame.width,
        frame.bar_height + frame.keys_height,
    );

    for (index, (boxed, label)) in row.boxes.iter().zip(labels).enumerate() {
        let boxed = inset(*boxed, GAP_RATIO);
        let (fill, label_brush) = if index == popup.selected {
            (&brushes.selected, &brushes.dark)
        } else {
            (&brushes.pressed, &brushes.label)
        };
        fill_rounded(target, fill, boxed);
        draw_text(dwrite, target, label_brush, &text.main, label, boxed);
    }
}

/// Flick direction and the box offset (in key sizes) for a variation.
fn guide_offset(direction: Direction) -> Option<(FlickDir, f32, f32)> {
    match direction {
        Direction::Left => Some((FlickDir::Left, -1.0, 0.0)),
        Direction::Top => Some((FlickDir::Top, 0.0, -1.0)),
        Direction::Right => Some((FlickDir::Right, 1.0, 0.0)),
        Direction::Bottom => Some((FlickDir::Bottom, 0.0, 1.0)),
        Direction::Unknown => None,
    }
}

/// Text shown in a flick guide box.
fn variation_text(key: &CustomKey) -> &str {
    match &key.design.label {
        Label::Text { text } => text,
        Label::MainAndDirections { main, .. } => main,
        Label::SystemImage { .. } | Label::None => "",
    }
}

/// Height of a one-unit key in pixels.
fn key_height(layout: &Layout, height: f32) -> f32 {
    let columns = layout.interface.key_layout.column_count;
    if columns == 0 {
        0.0
    } else {
        height / columns as f32
    }
}

/// Creates the window render target at 96 DPI so 1 DIP equals 1 pixel.
fn create_target(
    factory: &ID2D1Factory,
    hwnd: HWND,
    width: u32,
    height: u32,
) -> Result<ID2D1HwndRenderTarget> {
    let target_properties = D2D1_RENDER_TARGET_PROPERTIES {
        r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_UNKNOWN,
            alphaMode: D2D1_ALPHA_MODE_IGNORE,
        },
        dpiX: 96.0,
        dpiY: 96.0,
        usage: D2D1_RENDER_TARGET_USAGE_NONE,
        minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
    };
    let window_properties = D2D1_HWND_RENDER_TARGET_PROPERTIES {
        hwnd,
        pixelSize: D2D_SIZE_U { width, height },
        presentOptions: D2D1_PRESENT_OPTIONS_NONE,
    };

    unsafe { factory.CreateHwndRenderTarget(&target_properties, &window_properties) }
}

/// Creates one brush per key colour from the given target.
fn create_brushes(target: &ID2D1HwndRenderTarget) -> Result<Brushes> {
    unsafe {
        Ok(Brushes {
            normal: target.CreateSolidColorBrush(&KEY_NORMAL, None)?,
            special: target.CreateSolidColorBrush(&KEY_SPECIAL, None)?,
            selected: target.CreateSolidColorBrush(&KEY_SELECTED, None)?,
            pressed: target.CreateSolidColorBrush(&KEY_PRESSED, None)?,
            label: target.CreateSolidColorBrush(&LABEL, None)?,
            dark: target.CreateSolidColorBrush(&LABEL_DARK, None)?,
            bar: target.CreateSolidColorBrush(&BAR, None)?,
            grip: target.CreateSolidColorBrush(&GRIP, None)?,
            locked: target.CreateSolidColorBrush(&KEY_LOCKED, None)?,
        })
    }
}

/// Rebuilds the text formats when the key or bar height changed.
fn ensure_text_formats(
    factory: &IDWriteFactory,
    slot: &mut Option<TextFormats>,
    key_height: f32,
    bar_height: f32,
) -> bool {
    if let Some(formats) = slot.as_ref() {
        if (formats.key_height - key_height).abs() < SIZE_EPSILON
            && (formats.bar_height - bar_height).abs() < SIZE_EPSILON
        {
            return true;
        }
    }

    match create_text_formats(factory, key_height, bar_height) {
        Ok(formats) => {
            *slot = Some(formats);
            true
        }
        Err(_) => false,
    }
}

/// Builds the label, direction and icon formats for a key height and the
/// bar icon format for a bar height.
fn create_text_formats(
    factory: &IDWriteFactory,
    key_height: f32,
    bar_height: f32,
) -> Result<TextFormats> {
    let main_size = (key_height * MAIN_SCALE).max(1.0);
    let direction_size = (key_height * DIRECTION_SCALE).max(1.0);
    let bar_icon_size = (bar_height * BAR_ICON_SCALE).max(1.0);
    let strip_size = (bar_height * STRIP_TEXT_SCALE).max(1.0);

    Ok(TextFormats {
        main: create_text_format(factory, TEXT_FONT, main_size, DWRITE_TEXT_ALIGNMENT_CENTER)?,
        direction: create_text_format(
            factory,
            TEXT_FONT,
            direction_size,
            DWRITE_TEXT_ALIGNMENT_TRAILING,
        )?,
        icon: create_text_format(factory, ICON_FONT, main_size, DWRITE_TEXT_ALIGNMENT_CENTER)?,
        bar_icon: create_text_format(
            factory,
            ICON_FONT,
            bar_icon_size,
            DWRITE_TEXT_ALIGNMENT_CENTER,
        )?,
        strip: create_text_format(factory, TEXT_FONT, strip_size, DWRITE_TEXT_ALIGNMENT_CENTER)?,
        key_height,
        bar_height,
    })
}

/// Builds the emoji panel formats for a panel `height` pixels tall.
fn create_panel_formats(factory: &IDWriteFactory, height: f32) -> Result<PanelFormats> {
    let geometry = emoji::Geometry::new(emoji::Page::Emoji, 1.0, height);
    let cell = geometry.cell_h;
    let strip = geometry.strip.h;
    let bar = geometry.bar.h;
    let format = |family: PCWSTR, size: f32| {
        create_text_format(factory, family, size.max(1.0), DWRITE_TEXT_ALIGNMENT_CENTER)
    };
    Ok(PanelFormats {
        emoji: format(EMOJI_FONT, cell * PANEL_EMOJI_SCALE)?,
        text: format(TEXT_FONT, cell * PANEL_TEXT_SCALE)?,
        kaomoji: format(TEXT_FONT, cell * PANEL_KAOMOJI_SCALE)?,
        strip_emoji: format(EMOJI_FONT, strip * PANEL_STRIP_SCALE)?,
        strip_text: format(TEXT_FONT, strip * PANEL_STRIP_SCALE * 0.8)?,
        bar_text: format(TEXT_FONT, bar * PANEL_BAR_SCALE)?,
        bar_emoji: format(EMOJI_FONT, bar * PANEL_BAR_SCALE * 1.2)?,
        bar_icon: format(ICON_FONT, bar * PANEL_BAR_SCALE * 1.1)?,
        height,
    })
}

/// Creates a centred, non-wrapping text format.
fn create_text_format(
    factory: &IDWriteFactory,
    family: PCWSTR,
    size: f32,
    alignment: DWRITE_TEXT_ALIGNMENT,
) -> Result<IDWriteTextFormat> {
    let format = unsafe {
        factory.CreateTextFormat(
            family,
            None::<&IDWriteFontCollection>,
            DWRITE_FONT_WEIGHT_NORMAL,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            size,
            // DirectWrite rejects a null locale; it must be a valid name.
            w!("ja-jp"),
        )
    }?;

    unsafe {
        format.SetTextAlignment(alignment)?;
        format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
        format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
    }
    Ok(format)
}

/// Picks the fill brush for one key.
fn key_brush<'a>(
    brushes: &'a Brushes,
    entry: &KeyEntry,
    pressed: bool,
) -> &'a ID2D1SolidColorBrush {
    if pressed {
        return &brushes.pressed;
    }

    match &entry.key {
        Key::System(_) => &brushes.special,
        Key::Custom(custom) => match custom.design.color {
            KeyColor::Special => &brushes.special,
            KeyColor::Selected => &brushes.selected,
            KeyColor::Normal | KeyColor::Unknown => &brushes.normal,
        },
    }
}

/// Draws the label of one key inside `rect`.
fn draw_label(
    target: &ID2D1HwndRenderTarget,
    label_brush: &ID2D1SolidColorBrush,
    text: &TextFormats,
    dwrite: &IDWriteFactory,
    language: &str,
    entry: &KeyEntry,
    rect: RectF,
) {
    match &entry.key {
        Key::System(system) => {
            draw_text(
                dwrite,
                target,
                label_brush,
                &text.main,
                system_label(system, language),
                rect,
            );
        }
        Key::Custom(custom) => match &custom.design.label {
            Label::Text { text: label } => {
                draw_text(dwrite, target, label_brush, &text.main, label, rect);
            }
            Label::SystemImage { system_image } => {
                draw_system_image(dwrite, target, label_brush, text, system_image, rect);
            }
            Label::MainAndDirections { main, directions } => {
                draw_text(dwrite, target, label_brush, &text.main, main, rect);
                if let Some(top) = directions.top.as_deref() {
                    let small = RectF {
                        x: rect.x + rect.w * 0.5,
                        y: rect.y + rect.h * 0.02,
                        w: rect.w * 0.45,
                        h: rect.h * 0.4,
                    };
                    draw_text(dwrite, target, label_brush, &text.direction, top, small);
                }
            }
            Label::None => {}
        },
    }
}

/// Draws a Segoe Fluent Icons glyph (or a text-font fallback) for a
/// `system_image` label.
fn draw_system_image(
    dwrite: &IDWriteFactory,
    target: &ID2D1HwndRenderTarget,
    label_brush: &ID2D1SolidColorBrush,
    text: &TextFormats,
    system_image: &str,
    rect: RectF,
) {
    let (font, glyph) = match system_image {
        "delete.left" => (&text.icon, "\u{E750}"),
        "arrowtriangle.left.fill" => (&text.icon, "\u{E76B}"),
        "arrowtriangle.right.fill" => (&text.icon, "\u{E76C}"),
        "shift" | "shift.fill" => (&text.icon, "\u{E752}"),
        "face.smiling" => (&text.icon, "\u{E76E}"),
        "capslock.fill" => (&text.main, "\u{21EA}"),
        "character.cursor.ibeam" => (&text.main, "\u{21B6}"),
        _ => return,
    };
    draw_text(dwrite, target, label_brush, font, glyph, rect);
}

/// Label of a system key.
fn system_label(key: &SystemKey, language: &str) -> &'static str {
    match key {
        SystemKey::Enter => {
            if language.starts_with("ja") {
                "改行"
            } else {
                "⏎"
            }
        }
        SystemKey::NextCandidate => "空白",
        SystemKey::FlickKogaki => "小゛゜",
        SystemKey::FlickKutoten => "、。?!",
        SystemKey::Unknown => "",
    }
}

/// Draws a single line of text centred in `rect`, shrinking it when its
/// natural width would overflow 85% of the rectangle.
fn draw_text(
    dwrite: &IDWriteFactory,
    target: &ID2D1HwndRenderTarget,
    brush: &ID2D1SolidColorBrush,
    format: &IDWriteTextFormat,
    string: &str,
    rect: RectF,
) {
    draw_text_with(
        dwrite,
        target,
        brush,
        format,
        string,
        rect,
        D2D1_DRAW_TEXT_OPTIONS_NONE,
        true,
    );
}

/// [`draw_text`] with Direct2D text `options` (colour fonts). Without `fit`
/// the text is not measured or shrunk, which saves a text layout per call.
#[allow(clippy::too_many_arguments)]
fn draw_text_with(
    dwrite: &IDWriteFactory,
    target: &ID2D1HwndRenderTarget,
    brush: &ID2D1SolidColorBrush,
    format: &IDWriteTextFormat,
    string: &str,
    rect: RectF,
    options: D2D1_DRAW_TEXT_OPTIONS,
    fit: bool,
) {
    // Key labels are short; a stack buffer avoids an allocation per key.
    let mut buffer = [0u16; 64];
    let mut len = 0;
    for unit in string.encode_utf16() {
        if len == buffer.len() {
            break;
        }
        buffer[len] = unit;
        len += 1;
    }
    if len == 0 {
        return;
    }
    let text = &buffer[..len];
    let layout_rect = to_rect(rect);
    let scale = if fit {
        fit_scale(dwrite, format, text, rect)
    } else {
        1.0
    };

    if scale >= 1.0 {
        unsafe {
            target.DrawText(
                text,
                format,
                &layout_rect,
                brush,
                options,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
        return;
    }

    // Scale around the rectangle centre, then put the old transform back.
    let mut previous = Matrix3x2::identity();
    unsafe {
        target.GetTransform(&mut previous);
    }
    let center_x = rect.x + rect.w * 0.5;
    let center_y = rect.y + rect.h * 0.5;
    let transform = Matrix3x2 {
        m11: scale,
        m12: 0.0,
        m21: 0.0,
        m22: scale,
        m31: center_x * (1.0 - scale),
        m32: center_y * (1.0 - scale),
    };
    unsafe {
        target.SetTransform(&transform);
        target.DrawText(
            text,
            format,
            &layout_rect,
            brush,
            options,
            DWRITE_MEASURING_MODE_NATURAL,
        );
        target.SetTransform(&previous);
    }
}

/// Scale needed to keep `text` inside `rect`, or 1.0 when it already fits
/// (or cannot be measured).
fn fit_scale(
    dwrite: &IDWriteFactory,
    format: &IDWriteTextFormat,
    text: &[u16],
    rect: RectF,
) -> f32 {
    let limit = rect.w * LABEL_FIT_RATIO;
    if limit <= 0.0 || rect.h <= 0.0 {
        return 1.0;
    }

    let layout =
        match unsafe { dwrite.CreateTextLayout(text, format, MEASURE_WIDTH, MEASURE_WIDTH) } {
            Ok(layout) => layout,
            Err(_) => return 1.0,
        };
    let mut metrics = DWRITE_TEXT_METRICS::default();
    if unsafe { layout.GetMetrics(&mut metrics) }.is_err() {
        return 1.0;
    }

    let width = metrics.widthIncludingTrailingWhitespace;
    if width <= limit || width <= 0.0 {
        1.0
    } else {
        limit / width
    }
}

/// Converts a layout rectangle to a Direct2D rectangle.
fn to_rect(rect: RectF) -> D2D_RECT_F {
    D2D_RECT_F {
        left: rect.x,
        top: rect.y,
        right: rect.x + rect.w,
        bottom: rect.y + rect.h,
    }
}
