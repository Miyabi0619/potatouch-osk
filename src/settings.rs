//! Settings window. A plain top-level window with standard child controls,
//! built on demand from the tray menu and destroyed when closed. It lives on
//! the UI thread and is driven by the main message loop (which routes keys
//! through `IsDialogMessageW`, so Tab / Enter / Esc work). Idle cost: none,
//! the window does not exist unless the user opened it.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};

use windows::core::{w, Error, Result, PCWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateFontIndirectW, DeleteObject, GetStockObject, COLOR_BTNFACE, DEFAULT_GUI_FONT, HBRUSH,
    HFONT, HGDIOBJ,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::BST_CHECKED;
use windows::Win32::UI::HiDpi::{
    AdjustWindowRectExForDpi, GetDpiForWindow, SystemParametersInfoForDpi,
};
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetDlgItem, GetWindowTextW, IsIconic,
    LoadCursorW, RegisterClassW, SendMessageW, SetForegroundWindow, SetWindowPos, SetWindowTextW,
    ShowWindow, SystemParametersInfoW, BM_GETCHECK, BM_SETCHECK, BS_AUTOCHECKBOX, BS_DEFPUSHBUTTON,
    BS_PUSHBUTTON, CW_USEDEFAULT, ES_AUTOHSCROLL, ES_NUMBER, HMENU, HWND_TOPMOST, IDC_ARROW,
    NONCLIENTMETRICSW, SPI_GETNONCLIENTMETRICS, SPI_GETWORKAREA, SWP_NOMOVE, SWP_NOSIZE,
    SWP_NOZORDER, SW_RESTORE, SW_SHOW, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, WINDOW_EX_STYLE,
    WINDOW_STYLE, WM_CLOSE, WM_COMMAND, WM_DESTROY, WM_SETFONT, WNDCLASSW, WS_CAPTION, WS_CHILD,
    WS_EX_CLIENTEDGE, WS_EX_TOPMOST, WS_OVERLAPPED, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE,
};

use crate::config::{
    clamp_mm, Config, FLICK_THRESHOLD_RANGE, LONGPRESS_RANGE, MULTITAP_TIMEOUT_RANGE, SCALE_RANGE,
};
use crate::startup;
use crate::window;

const CLASS_NAME: PCWSTR = w!("PotatouchSettings");

static SETTINGS_HWND: AtomicIsize = AtomicIsize::new(0);
/// The font created for the controls (0 when the stock font is used).
static OWNED_FONT: AtomicIsize = AtomicIsize::new(0);
static CLASS_REGISTERED: AtomicBool = AtomicBool::new(false);

// Control ids. OK and Cancel use the standard ids so Enter / Esc map onto them.
const ID_OK: i32 = 1;
const ID_CANCEL: i32 = 2;
const ID_APPLY: i32 = 100;
const ID_MULTITAP: i32 = 101;
const ID_TIMEOUT: i32 = 102;
const ID_FLICK: i32 = 103;
const ID_LONGPRESS: i32 = 104;
const ID_GUIDE: i32 = 105;
const ID_SCALE: i32 = 106;
const ID_STARTUP: i32 = 107;
const ID_CANDIDATES: i32 = 108;

/// `DM_GETDEFID` (`WM_USER`): asks the window for its default button.
const DM_GETDEFID: u32 = 0x0400;
/// `DC_HASDEFID`: the high word of the `DM_GETDEFID` answer when there is one.
const DC_HASDEFID: isize = 0x534B;
/// The DPI Windows reports for 100% scaling.
const BASE_DPI: u32 = 96;
/// `SS_CENTERIMAGE`: centres a static control's text vertically.
const SS_CENTERIMAGE: i32 = 0x200;

// Layout in DIPs.
const CLIENT_WIDTH: i32 = 400;
const MARGIN: i32 = 16;
const ROW_HEIGHT: i32 = 24;
const ROW_GAP: i32 = 10;
const LABEL_WIDTH: i32 = 236;
const EDIT_X: i32 = 260;
const EDIT_WIDTH: i32 = 64;
const HINT_X: i32 = 332;
const HINT_WIDTH: i32 = 60;
const BUTTON_WIDTH: i32 = 88;
const BUTTON_HEIGHT: i32 = 28;
const BUTTON_GAP: i32 = 8;
/// Longest text read back from an edit box (in UTF-16 units).
const EDIT_TEXT_CAPACITY: usize = 32;

/// Handle of the settings window, or an invalid handle when it is closed.
pub(crate) fn hwnd() -> HWND {
    HWND(SETTINGS_HWND.load(Ordering::Relaxed) as *mut c_void)
}

/// Opens the settings window, or brings the open one to the front.
pub(crate) fn open() {
    let existing = hwnd();
    unsafe {
        if !existing.is_invalid() {
            if IsIconic(existing).as_bool() {
                let _ = ShowWindow(existing, SW_RESTORE);
            }
            let _ = SetWindowPos(
                existing,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE,
            );
            let _ = SetForegroundWindow(existing);
            return;
        }
        // A failure leaves the keyboard running; there is nothing to report to.
        let _ = build();
    }
}

unsafe fn build() -> Result<()> {
    let instance: HINSTANCE = GetModuleHandleW(None)?.into();
    register_class(instance)?;

    let window = CreateWindowExW(
        WS_EX_TOPMOST,
        CLASS_NAME,
        w!("potatouch 設定"),
        WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU,
        CW_USEDEFAULT,
        CW_USEDEFAULT,
        0,
        0,
        None,
        None,
        Some(instance),
        None,
    )?;
    SETTINGS_HWND.store(window.0 as isize, Ordering::Relaxed);

    if let Err(error) = populate(window, instance) {
        // WM_DESTROY clears the handle and frees the font.
        let _ = DestroyWindow(window);
        return Err(error);
    }

    let _ = ShowWindow(window, SW_SHOW);
    let _ = SetForegroundWindow(window);
    let _ = SetFocus(Some(item(window, ID_MULTITAP)));
    Ok(())
}

unsafe fn register_class(instance: HINSTANCE) -> Result<()> {
    if CLASS_REGISTERED.load(Ordering::Relaxed) {
        return Ok(());
    }
    let mut class: WNDCLASSW = core::mem::zeroed();
    class.lpfnWndProc = Some(wnd_proc);
    class.hInstance = instance;
    class.lpszClassName = CLASS_NAME;
    class.hCursor = LoadCursorW(None, IDC_ARROW)?;
    class.hbrBackground = HBRUSH((COLOR_BTNFACE.0 + 1) as usize as *mut c_void);
    if RegisterClassW(&class) == 0 {
        return Err(Error::from_thread());
    }
    CLASS_REGISTERED.store(true, Ordering::Relaxed);
    Ok(())
}

/// Child-control factory for one settings window.
struct Builder {
    parent: HWND,
    instance: HINSTANCE,
    font: HFONT,
    dpi: u32,
}

impl Builder {
    /// DIPs to pixels.
    fn px(&self, dip: i32) -> i32 {
        ((dip as i64 * self.dpi as i64 + (BASE_DPI / 2) as i64) / BASE_DPI as i64) as i32
    }

    /// Creates one child control at a DIP rectangle and gives it the font.
    unsafe fn control(
        &self,
        class: PCWSTR,
        text: &str,
        style: WINDOW_STYLE,
        ex_style: WINDOW_EX_STYLE,
        rect: (i32, i32, i32, i32),
        id: i32,
    ) -> Result<HWND> {
        let wide: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
        let (x, y, width, height) = rect;
        let control = CreateWindowExW(
            ex_style,
            class,
            PCWSTR(wide.as_ptr()),
            WS_CHILD | WS_VISIBLE | style,
            self.px(x),
            self.px(y),
            self.px(width),
            self.px(height),
            Some(self.parent),
            Some(HMENU(id as usize as *mut c_void)),
            Some(self.instance),
            None,
        )?;
        SendMessageW(
            control,
            WM_SETFONT,
            Some(WPARAM(self.font.0 as usize)),
            Some(LPARAM(1)),
        );
        Ok(control)
    }

    unsafe fn label(&self, text: &str, rect: (i32, i32, i32, i32)) -> Result<HWND> {
        self.control(
            w!("STATIC"),
            text,
            style_bits(SS_CENTERIMAGE),
            WINDOW_EX_STYLE(0),
            rect,
            -1,
        )
    }

    unsafe fn checkbox(&self, text: &str, y: i32, id: i32, on: bool) -> Result<()> {
        let control = self.control(
            w!("BUTTON"),
            text,
            WS_TABSTOP | style_bits(BS_AUTOCHECKBOX),
            WINDOW_EX_STYLE(0),
            (MARGIN, y, CLIENT_WIDTH - 2 * MARGIN, ROW_HEIGHT),
            id,
        )?;
        set_checked(control, on);
        Ok(())
    }

    /// A label, an edit box with `value`, and a hint with the allowed range.
    unsafe fn field(
        &self,
        label: &str,
        hint: &str,
        value: &str,
        numeric: bool,
        y: i32,
        id: i32,
    ) -> Result<()> {
        self.label(label, (MARGIN, y, LABEL_WIDTH, ROW_HEIGHT))?;
        let mut style = WS_TABSTOP | style_bits(ES_AUTOHSCROLL);
        if numeric {
            style |= style_bits(ES_NUMBER);
        }
        self.control(
            w!("EDIT"),
            value,
            style,
            WS_EX_CLIENTEDGE,
            (EDIT_X, y, EDIT_WIDTH, ROW_HEIGHT),
            id,
        )?;
        self.label(hint, (HINT_X, y, HINT_WIDTH, ROW_HEIGHT))?;
        Ok(())
    }

    unsafe fn button(&self, text: &str, x: i32, y: i32, id: i32, default: bool) -> Result<()> {
        let kind = if default {
            BS_DEFPUSHBUTTON
        } else {
            BS_PUSHBUTTON
        };
        self.control(
            w!("BUTTON"),
            text,
            WS_TABSTOP | style_bits(kind),
            WINDOW_EX_STYLE(0),
            (x, y, BUTTON_WIDTH, BUTTON_HEIGHT),
            id,
        )?;
        Ok(())
    }
}

/// A control-style constant (`i32` in the bindings) as a window style.
fn style_bits(bits: i32) -> WINDOW_STYLE {
    WINDOW_STYLE(bits as u32)
}

/// Fills the window with controls (in tab order) and sizes it to fit.
unsafe fn populate(hwnd: HWND, instance: HINSTANCE) -> Result<()> {
    let dpi = match GetDpiForWindow(hwnd) {
        0 => BASE_DPI,
        dpi => dpi,
    };
    let font = control_font(dpi);
    let builder = Builder {
        parent: hwnd,
        instance,
        font,
        dpi,
    };
    let config = window::config();

    let mut y = MARGIN;
    let next_row = |y: &mut i32| {
        let row = *y;
        *y += ROW_HEIGHT + ROW_GAP;
        row
    };

    builder.checkbox(
        "ガラケー打ち",
        next_row(&mut y),
        ID_MULTITAP,
        config.multitap,
    )?;
    builder.field(
        "ガラケー打ちの待ち時間 (ms)",
        &range_hint(MULTITAP_TIMEOUT_RANGE),
        &config.multitap_timeout_ms.to_string(),
        true,
        next_row(&mut y),
        ID_TIMEOUT,
    )?;
    builder.field(
        "フリック判定距離 (mm)",
        &format!(
            "{:.1}-{:.1}",
            FLICK_THRESHOLD_RANGE.0, FLICK_THRESHOLD_RANGE.1
        ),
        &format_mm(config.flick_threshold_mm),
        false,
        next_row(&mut y),
        ID_FLICK,
    )?;
    builder.field(
        "長押しの時間 (ms)",
        &range_hint(LONGPRESS_RANGE),
        &config.longpress_ms.to_string(),
        true,
        next_row(&mut y),
        ID_LONGPRESS,
    )?;
    builder.checkbox(
        "フリックガイドを表示",
        next_row(&mut y),
        ID_GUIDE,
        config.show_flick_guide,
    )?;
    builder.checkbox(
        "日本語フリックの変換候補をキーボードに表示",
        next_row(&mut y),
        ID_CANDIDATES,
        config.candidate_bar,
    )?;
    builder.field(
        "ウィンドウの大きさ (%)",
        &range_hint(SCALE_RANGE),
        &config.window_scale_percent.to_string(),
        true,
        next_row(&mut y),
        ID_SCALE,
    )?;
    // The registry is the truth for this one.
    builder.checkbox(
        "Windows 起動時に自動起動",
        next_row(&mut y),
        ID_STARTUP,
        startup::is_enabled(),
    )?;

    let buttons_y = y + ROW_GAP / 2;
    let right = CLIENT_WIDTH - MARGIN;
    let apply_x = right - BUTTON_WIDTH;
    let cancel_x = apply_x - BUTTON_GAP - BUTTON_WIDTH;
    let ok_x = cancel_x - BUTTON_GAP - BUTTON_WIDTH;
    builder.button("OK", ok_x, buttons_y, ID_OK, true)?;
    builder.button("キャンセル", cancel_x, buttons_y, ID_CANCEL, false)?;
    builder.button("適用", apply_x, buttons_y, ID_APPLY, false)?;

    let client_height = buttons_y + BUTTON_HEIGHT + MARGIN;
    fit_window(hwnd, &builder, client_height)
}

/// Sizes the window so its client area is `client_height` DIPs tall and
/// centres it in the work area.
unsafe fn fit_window(hwnd: HWND, builder: &Builder, client_height: i32) -> Result<()> {
    let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU;
    let mut frame = RECT {
        left: 0,
        top: 0,
        right: builder.px(CLIENT_WIDTH),
        bottom: builder.px(client_height),
    };
    AdjustWindowRectExForDpi(&mut frame, style, false, WINDOW_EX_STYLE(0), builder.dpi)?;
    let width = frame.right - frame.left;
    let height = frame.bottom - frame.top;

    let mut work = RECT::default();
    SystemParametersInfoW(
        SPI_GETWORKAREA,
        0,
        Some(&mut work as *mut RECT as *mut c_void),
        SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
    )?;
    let x = (work.left + (work.right - work.left - width) / 2).max(work.left);
    let y = (work.top + (work.bottom - work.top - height) / 2).max(work.top);
    SetWindowPos(hwnd, None, x, y, width, height, SWP_NOZORDER)
}

/// The system message font at `dpi`, or the stock GUI font as a fallback.
unsafe fn control_font(dpi: u32) -> HFONT {
    let mut metrics = NONCLIENTMETRICSW {
        cbSize: core::mem::size_of::<NONCLIENTMETRICSW>() as u32,
        ..Default::default()
    };
    let queried = SystemParametersInfoForDpi(
        SPI_GETNONCLIENTMETRICS.0,
        metrics.cbSize,
        Some(&mut metrics as *mut NONCLIENTMETRICSW as *mut c_void),
        0,
        dpi,
    )
    .is_ok();
    if queried {
        let font = CreateFontIndirectW(&metrics.lfMessageFont);
        if !font.is_invalid() {
            OWNED_FONT.store(font.0 as isize, Ordering::Relaxed);
            return font;
        }
    }
    HFONT(GetStockObject(DEFAULT_GUI_FONT).0)
}

/// `"300-2000"` style hint for an integer range.
fn range_hint(range: (u32, u32)) -> String {
    format!("{}-{}", range.0, range.1)
}

/// A distance with exactly one decimal.
fn format_mm(mm: f64) -> String {
    format!("{mm:.1}")
}

unsafe fn item(hwnd: HWND, id: i32) -> HWND {
    GetDlgItem(Some(hwnd), id).unwrap_or_default()
}

unsafe fn set_checked(control: HWND, on: bool) {
    let state = if on { BST_CHECKED.0 as usize } else { 0 };
    SendMessageW(control, BM_SETCHECK, Some(WPARAM(state)), Some(LPARAM(0)));
}

unsafe fn is_checked(hwnd: HWND, id: i32) -> bool {
    SendMessageW(
        item(hwnd, id),
        BM_GETCHECK,
        Some(WPARAM(0)),
        Some(LPARAM(0)),
    )
    .0 == BST_CHECKED.0 as isize
}

unsafe fn text_of(hwnd: HWND, id: i32) -> String {
    let mut buffer = [0u16; EDIT_TEXT_CAPACITY];
    let len = GetWindowTextW(item(hwnd, id), &mut buffer).max(0) as usize;
    String::from_utf16_lossy(&buffer[..len.min(buffer.len())])
}

unsafe fn set_text(hwnd: HWND, id: i32, text: &str) {
    let wide: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
    let _ = SetWindowTextW(item(hwnd, id), PCWSTR(wide.as_ptr()));
}

/// Maps full-width digits, full-width point and comma to ASCII so IME input
/// parses, and trims spaces.
fn normalize(text: &str) -> String {
    text.trim()
        .chars()
        .map(|c| match c {
            '０'..='９' => char::from(b'0' + (c as u32 - '０' as u32) as u8),
            '．' | '，' | ',' => '.',
            other => other,
        })
        .collect()
}

/// An integer setting: unparsable text keeps `fallback`; the result is clamped.
fn parse_int(text: &str, range: (u32, u32), fallback: u32) -> u32 {
    normalize(text)
        .parse::<u32>()
        .unwrap_or(fallback)
        .clamp(range.0, range.1)
}

/// The flick distance: unparsable text keeps `fallback`; the result is
/// rounded to one decimal and clamped.
fn parse_mm(text: &str, fallback: f64) -> f64 {
    clamp_mm(normalize(text).parse::<f64>().unwrap_or(fallback))
}

/// Reads the controls into a [`Config`] (clamped), shows the clamped values,
/// updates the registry and applies and saves the result.
unsafe fn apply(hwnd: HWND) {
    let current = window::config();
    let mut config = Config {
        multitap: is_checked(hwnd, ID_MULTITAP),
        multitap_timeout_ms: parse_int(
            &text_of(hwnd, ID_TIMEOUT),
            MULTITAP_TIMEOUT_RANGE,
            current.multitap_timeout_ms,
        ),
        flick_threshold_mm: parse_mm(&text_of(hwnd, ID_FLICK), current.flick_threshold_mm),
        longpress_ms: parse_int(
            &text_of(hwnd, ID_LONGPRESS),
            LONGPRESS_RANGE,
            current.longpress_ms,
        ),
        show_flick_guide: is_checked(hwnd, ID_GUIDE),
        candidate_bar: is_checked(hwnd, ID_CANDIDATES),
        window_scale_percent: parse_int(
            &text_of(hwnd, ID_SCALE),
            SCALE_RANGE,
            current.window_scale_percent,
        ),
        ..current
    };
    config.validate();

    set_text(hwnd, ID_TIMEOUT, &config.multitap_timeout_ms.to_string());
    set_text(hwnd, ID_FLICK, &format_mm(config.flick_threshold_mm));
    set_text(hwnd, ID_LONGPRESS, &config.longpress_ms.to_string());
    set_text(hwnd, ID_SCALE, &config.window_scale_percent.to_string());

    // A failed registry write shows up as the checkbox snapping back.
    let _ = startup::set(is_checked(hwnd, ID_STARTUP));
    config.startup = startup::is_enabled();
    set_checked(item(hwnd, ID_STARTUP), config.startup);

    window::apply_config(config);
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        DM_GETDEFID => LRESULT((DC_HASDEFID << 16) | ID_OK as isize),
        WM_COMMAND => {
            match (wparam.0 & 0xFFFF) as i32 {
                ID_OK => {
                    apply(hwnd);
                    let _ = DestroyWindow(hwnd);
                }
                ID_APPLY => apply(hwnd),
                ID_CANCEL => {
                    let _ = DestroyWindow(hwnd);
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            SETTINGS_HWND.store(0, Ordering::Relaxed);
            let font = OWNED_FONT.swap(0, Ordering::Relaxed);
            if font != 0 {
                let _ = DeleteObject(HGDIOBJ(font as *mut c_void));
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, message, wparam, lparam),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn integers_are_clamped_and_bad_text_keeps_the_fallback() {
        assert_eq!(parse_int("1000", MULTITAP_TIMEOUT_RANGE, 800), 1000);
        assert_eq!(parse_int("5", MULTITAP_TIMEOUT_RANGE, 800), 300);
        assert_eq!(parse_int("99999", MULTITAP_TIMEOUT_RANGE, 800), 2000);
        assert_eq!(parse_int("", MULTITAP_TIMEOUT_RANGE, 800), 800);
        assert_eq!(parse_int("abc", LONGPRESS_RANGE, 400), 400);
        assert_eq!(parse_int("-3", LONGPRESS_RANGE, 400), 400);
        assert_eq!(parse_int(" 500 ", LONGPRESS_RANGE, 400), 500);
    }

    #[test]
    fn full_width_input_is_understood() {
        assert_eq!(parse_int("１２０", SCALE_RANGE, 100), 120);
        assert_eq!(parse_mm("４．５", 3.0), 4.5);
        assert_eq!(parse_mm("4,5", 3.0), 4.5);
    }

    #[test]
    fn distance_is_rounded_and_clamped() {
        assert_eq!(parse_mm("3.14", 3.0), 3.1);
        assert_eq!(parse_mm("0.2", 3.0), 1.0);
        assert_eq!(parse_mm("55", 3.0), 10.0);
        assert_eq!(parse_mm("x", 2.5), 2.5);
        assert_eq!(parse_mm("NaN", 2.5), 3.0);
    }

    #[test]
    fn mm_is_shown_with_one_decimal() {
        assert_eq!(format_mm(3.0), "3.0");
        assert_eq!(format_mm(4.5), "4.5");
    }

    #[test]
    fn range_hint_text() {
        assert_eq!(range_hint((300, 2000)), "300-2000");
    }
}
