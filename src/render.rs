//! Direct2D / DirectWrite renderer.
//!
//! Everything here is lazy: [`Renderer::new`] only builds an empty struct.
//! The factories, the window render target, its brushes and the text formats
//! are created on the first [`Renderer::draw`] and then reused. Painting never
//! schedules timers or polls; `WM_PAINT` simply calls [`Renderer::draw`].

use windows::core::{w, Result, PCWSTR};
use windows::Win32::Foundation::{D2DERR_RECREATE_TARGET, HWND, RECT};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_IGNORE, D2D1_COLOR_F, D2D1_PIXEL_FORMAT, D2D_RECT_F, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Factory, ID2D1HwndRenderTarget, ID2D1SolidColorBrush,
    D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_FEATURE_LEVEL_DEFAULT,
    D2D1_HWND_RENDER_TARGET_PROPERTIES, D2D1_PRESENT_OPTIONS_NONE, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_TYPE_DEFAULT, D2D1_RENDER_TARGET_USAGE_NONE, D2D1_ROUNDED_RECT,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteFontCollection, IDWriteTextFormat,
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT_NORMAL, DWRITE_MEASURING_MODE_NATURAL, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_TRAILING,
    DWRITE_WORD_WRAPPING_NO_WRAP,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_UNKNOWN;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::WindowsAndMessaging::GetClientRect;

use crate::layout::{inset, key_rect, Key, KeyColor, KeyEntry, Label, Layout, RectF, SystemKey};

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

/// Font for key labels.
const TEXT_FONT: PCWSTR = w!("Yu Gothic UI");
/// Font carrying the Segoe Fluent Icons glyphs.
const ICON_FONT: PCWSTR = w!("Segoe Fluent Icons");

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

/// Builds an opaque colour from 8-bit channels.
const fn rgb(r: u8, g: u8, b: u8) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: r as f32 / 255.0,
        g: g as f32 / 255.0,
        b: b as f32 / 255.0,
        a: 1.0,
    }
}

/// One solid brush per key colour plus the label brush.
struct Brushes {
    normal: ID2D1SolidColorBrush,
    special: ID2D1SolidColorBrush,
    selected: ID2D1SolidColorBrush,
    pressed: ID2D1SolidColorBrush,
    label: ID2D1SolidColorBrush,
}

/// Cached text formats, tied to the key height they were built for.
struct TextFormats {
    main: IDWriteTextFormat,
    direction: IDWriteTextFormat,
    icon: IDWriteTextFormat,
    key_height: f32,
}

/// Direct2D renderer for the keyboard window.
#[derive(Default)]
pub(crate) struct Renderer {
    factory: Option<ID2D1Factory>,
    dwrite: Option<IDWriteFactory>,
    target: Option<ID2D1HwndRenderTarget>,
    brushes: Option<Brushes>,
    text: Option<TextFormats>,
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
    /// are currently held down.
    pub(crate) fn draw(&mut self, hwnd: HWND, layout: &Layout, pressed: &[usize]) {
        let mut client = RECT::default();
        if unsafe { GetClientRect(hwnd, &mut client) }.is_err() {
            return;
        }

        let width = client.right - client.left;
        let height = client.bottom - client.top;
        if width <= 0 || height <= 0 {
            return;
        }

        let (width, height) = (width as u32, height as u32);
        if !self.ensure(hwnd, width, height, key_height(layout, height as f32)) {
            return;
        }

        if self.paint(layout, pressed, width as f32, height as f32) {
            self.drop_target();
        }
    }

    /// Creates the factories, render target, brushes and text formats as
    /// needed. Returns `false` when the renderer cannot paint this frame.
    fn ensure(&mut self, hwnd: HWND, width: u32, height: u32, key_height: f32) -> bool {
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
        ensure_text_formats(dwrite, &mut self.text, key_height)
    }

    /// Draws one frame. Returns `true` when the render target must be
    /// recreated.
    fn paint(&self, layout: &Layout, pressed: &[usize], width: f32, height: f32) -> bool {
        let (Some(target), Some(brushes), Some(text)) = (
            self.target.as_ref(),
            self.brushes.as_ref(),
            self.text.as_ref(),
        ) else {
            return false;
        };

        unsafe {
            target.BeginDraw();
            target.Clear(Some(&BACKGROUND));
        }

        for (index, entry) in layout.interface.keys.iter().enumerate() {
            let rect = inset(key_rect(layout, index, width, height), GAP_RATIO);
            if rect.w <= 0.0 || rect.h <= 0.0 {
                continue;
            }

            let brush = key_brush(brushes, entry, pressed.contains(&index));
            let radius = rect.w.min(rect.h) * RADIUS_RATIO;
            let rounded = D2D1_ROUNDED_RECT {
                rect: to_rect(rect),
                radiusX: radius,
                radiusY: radius,
            };
            unsafe {
                target.FillRoundedRectangle(&rounded, brush);
            }
            draw_label(target, brushes, text, &layout.language, entry, rect);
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
        })
    }
}

/// Rebuilds the text formats when the key height changed.
fn ensure_text_formats(
    factory: &IDWriteFactory,
    slot: &mut Option<TextFormats>,
    key_height: f32,
) -> bool {
    if let Some(formats) = slot.as_ref() {
        if (formats.key_height - key_height).abs() < SIZE_EPSILON {
            return true;
        }
    }

    match create_text_formats(factory, key_height) {
        Ok(formats) => {
            *slot = Some(formats);
            true
        }
        Err(_) => false,
    }
}

/// Builds the label, direction and icon formats for a key height.
fn create_text_formats(factory: &IDWriteFactory, key_height: f32) -> Result<TextFormats> {
    let main_size = (key_height * MAIN_SCALE).max(1.0);
    let direction_size = (key_height * DIRECTION_SCALE).max(1.0);

    Ok(TextFormats {
        main: create_text_format(factory, TEXT_FONT, main_size, DWRITE_TEXT_ALIGNMENT_CENTER)?,
        direction: create_text_format(
            factory,
            TEXT_FONT,
            direction_size,
            DWRITE_TEXT_ALIGNMENT_TRAILING,
        )?,
        icon: create_text_format(factory, ICON_FONT, main_size, DWRITE_TEXT_ALIGNMENT_CENTER)?,
        key_height,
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
    brushes: &Brushes,
    text: &TextFormats,
    language: &str,
    entry: &KeyEntry,
    rect: RectF,
) {
    match &entry.key {
        Key::System(system) => {
            draw_text(
                target,
                &brushes.label,
                &text.main,
                system_label(system, language),
                rect,
            );
        }
        Key::Custom(custom) => match &custom.design.label {
            Label::Text { text: label } => {
                draw_text(target, &brushes.label, &text.main, label, rect);
            }
            Label::SystemImage { system_image } => {
                draw_system_image(target, brushes, text, system_image, rect);
            }
            Label::MainAndDirections { main, directions } => {
                draw_text(target, &brushes.label, &text.main, main, rect);
                if let Some(top) = directions.top.as_deref() {
                    let small = RectF {
                        x: rect.x + rect.w * 0.5,
                        y: rect.y + rect.h * 0.02,
                        w: rect.w * 0.45,
                        h: rect.h * 0.4,
                    };
                    draw_text(target, &brushes.label, &text.direction, top, small);
                }
            }
            Label::None => {}
        },
    }
}

/// Draws a Segoe Fluent Icons glyph (or a text-font fallback) for a
/// `system_image` label.
fn draw_system_image(
    target: &ID2D1HwndRenderTarget,
    brushes: &Brushes,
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
    draw_text(target, &brushes.label, font, glyph, rect);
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

/// Draws a single line of text centred in `rect`.
fn draw_text(
    target: &ID2D1HwndRenderTarget,
    brush: &ID2D1SolidColorBrush,
    format: &IDWriteTextFormat,
    string: &str,
    rect: RectF,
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

    let layout = to_rect(rect);
    unsafe {
        target.DrawText(
            &buffer[..len],
            format,
            &layout,
            brush,
            D2D1_DRAW_TEXT_OPTIONS_NONE,
            DWRITE_MEASURING_MODE_NATURAL,
        );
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
