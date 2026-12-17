use std::cell::RefCell;
use std::ffi::c_void;
use std::sync::atomic::{AtomicIsize, Ordering};

use windows::core::{w, Error, Result, BOOL, PCWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, GetMonitorInfoW, InvalidateRect, MonitorFromRect, MonitorFromWindow,
    ScreenToClient, MONITORINFO, MONITOR_DEFAULTTONEAREST, PAINTSTRUCT,
};
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::UI::Controls::{
    SetWindowFeedbackSetting, FEEDBACK_GESTURE_PRESSANDTAP, FEEDBACK_PEN_BARRELVISUALIZATION,
    FEEDBACK_TOUCH_CONTACTVISUALIZATION, FEEDBACK_TOUCH_DOUBLETAP, FEEDBACK_TOUCH_PRESSANDHOLD,
    FEEDBACK_TOUCH_RIGHTTAP, FEEDBACK_TOUCH_TAP, FEEDBACK_TYPE,
};
use windows::Win32::UI::HiDpi::{GetDpiForSystem, GetDpiForWindow};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetCapture, ReleaseCapture, SetCapture};
use windows::Win32::UI::Input::Pointer::GetPointerType;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GetClientRect, GetMessageTime, GetSystemMetrics,
    GetWindowRect, IsWindowVisible, KillTimer, RegisterClassW, SetTimer, SetWindowPos, ShowWindow,
    SystemParametersInfoW, MA_NOACTIVATE, PA_NOACTIVATE, POINTER_INPUT_TYPE, PT_MOUSE,
    SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SPI_GETWORKAREA,
    SPI_SETWORKAREA, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SW_HIDE,
    SW_SHOWNOACTIVATE, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, WM_DISPLAYCHANGE, WM_DPICHANGED,
    WM_ERASEBKGND, WM_MOUSEACTIVATE, WM_PAINT, WM_POINTERACTIVATE, WM_POINTERCAPTURECHANGED,
    WM_POINTERDOWN, WM_POINTERUP, WM_POINTERUPDATE, WM_SETTINGCHANGE, WM_SIZE, WM_TIMER, WNDCLASSW,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use crate::action::Output;
use crate::compose::Composer;
use crate::config::{Config, MODE_FLICK, MODE_FULL};
use crate::conversion::{Session, StripLayout};
use crate::converter::{Converter, WM_CANDIDATES};
use crate::emoji::{self, BarButton, Hit, Panel, Recents};
use crate::flick::{self, FlickDir};
use crate::fullkb::{self, FullKind, KeyChord, Sticky};
use crate::ime;
use crate::layout::{self, Key, Layout, Variation};
use crate::longpress::{self, Fire, Hold, Kind, Release};
use crate::render::{
    keyboard_button_rect, PanelView, PopupView, Renderer, StripView, STRIP_TEXT_SCALE,
};
use crate::sender;
use crate::startup;

static KEYBOARD_HWND: AtomicIsize = AtomicIsize::new(0);

const CLASS_NAME: PCWSTR = w!("PotatouchKeyboard");

/// Layout shown when the keyboard is first opened.
const DEFAULT_LAYOUT: &str = "gboard_ja_flick";

/// Window width at 100% scale in device-independent pixels (1 DIP = 1 px at
/// 96 DPI).
const WINDOW_WIDTH_DIP: i32 = 360;
/// Height of the drag bar at the top of the window, in DIPs. While a
/// Japanese reading is open the bar shows the conversion candidates, so it
/// is tall enough to tap.
const BAR_HEIGHT_DIP: i32 = 36;
/// Height of the key area below the drag bar, in DIPs.
const KEYS_HEIGHT_DIP: i32 = 260;
/// Gap between the window and the work area edge at startup, in DIPs.
const SCREEN_MARGIN_DIP: i32 = 16;
/// Height of the docked full keyboard as a percentage of the work area height.
const FULL_HEIGHT_PERCENT: i64 = 40;
/// The DPI Windows reports for 100% scaling.
const BASE_DPI: u32 = 96;
/// A window scale of 100 percent.
const FULL_SCALE_PERCENT: i64 = 100;
/// Id of the one timer that drives long presses. It exists only while a held
/// key still has something scheduled.
const LONGPRESS_TIMER_ID: usize = 1;
/// `VK_BACK`, sent by the emoji panel's BackSpace button.
const VK_BACK: u16 = 0x08;
/// Tabs that only exist while shift is active; they are remembered as the
/// plain lower-case tab so the next launch does not start in upper case.
const TRANSIENT_TABS: [&str; 2] = ["gboard_en_upper", "gboard_en_caps"];
/// The tab that stands in for [`TRANSIENT_TABS`].
const TRANSIENT_TAB_BASE: &str = "gboard_en_lower";

/// Touch and pen feedback that the keyboard window turns off.
const DISABLED_FEEDBACK: [FEEDBACK_TYPE; 7] = [
    FEEDBACK_TOUCH_CONTACTVISUALIZATION,
    FEEDBACK_PEN_BARRELVISUALIZATION,
    FEEDBACK_TOUCH_TAP,
    FEEDBACK_TOUCH_DOUBLETAP,
    FEEDBACK_TOUCH_PRESSANDHOLD,
    FEEDBACK_TOUCH_RIGHTTAP,
    FEEDBACK_GESTURE_PRESSANDTAP,
];

/// Which keyboard family the window shows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Mode {
    /// The flick keyboard (the layout tabs).
    Flick,
    /// The JIS full keyboard.
    Full,
}

impl Mode {
    /// The `config.mode` value stored for `self`.
    fn as_config(self) -> &'static str {
        match self {
            Mode::Flick => MODE_FLICK,
            Mode::Full => MODE_FULL,
        }
    }

    /// Mode for a stored `config.mode` value. Unknown values give `Flick`.
    fn from_config(mode: &str) -> Self {
        if mode == MODE_FULL {
            Mode::Full
        } else {
            Mode::Flick
        }
    }
}

/// A pointer that is holding down a key.
struct KeyPointer {
    id: u32,
    key: usize,
    /// Screen position where the pointer went down.
    down: POINT,
    /// Flick direction at the last pointer update.
    dir: FlickDir,
    /// Screen position at the last pointer update.
    last: POINT,
    /// Long-press progress.
    hold: Hold,
    /// Screen position when the long press fired; drags are measured from it.
    anchor: POINT,
    /// Pointer offset from the left edge of the key when the popup opened.
    popup_rel_x: f32,
    /// Signed box distance of the variation popup.
    popup_pitch: f32,
}

/// A pointer that is holding down a key of the full keyboard.
struct FullPointer {
    id: u32,
    /// `(row, col)` of the held key.
    key: (usize, usize),
    /// When the next repeat step is due; `None` for keys that do not repeat.
    due: Option<u32>,
    /// The chord sent when the repeat started. Repeats resend it so a one-shot
    /// modifier keeps applying while the key is held. `Some` also means the
    /// release must not send the key again.
    chord: Option<KeyChord>,
}

/// A drag of the window by its top bar.
#[derive(Clone, Copy)]
struct Drag {
    id: u32,
    /// Screen position of the pointer when the drag started.
    pointer: POINT,
    /// Window origin when the drag started.
    origin: POINT,
}

/// A pointer held on the candidate strip.
#[derive(Clone, Copy)]
struct StripPointer {
    id: u32,
    /// Screen x where it went down.
    down_x: i32,
    /// Strip scroll offset when it went down.
    start_scroll: f32,
    /// It moved far enough to scroll instead of tapping.
    scrolling: bool,
}

/// A pointer held on the emoji panel.
#[derive(Clone, Copy)]
struct PanelPointer {
    id: u32,
    /// Screen position where it went down.
    down: POINT,
    /// What it went down on.
    target: Option<Hit>,
    /// Scroll offset when it went down.
    start_scroll: f32,
    /// It moved far enough on the grid to scroll instead of tapping.
    scrolling: bool,
}

/// Everything the window procedure needs, owned by the UI thread.
struct App {
    layouts: Vec<Layout>,
    current: usize,
    renderer: Renderer,
    composer: Composer,
    pointers: Vec<KeyPointer>,
    /// Held keys of the full keyboard.
    full_pointers: Vec<FullPointer>,
    drag: Option<Drag>,
    /// Whether the long-press timer currently exists.
    timer_armed: bool,
    /// Which keyboard family is shown.
    mode: Mode,
    /// Sticky modifier latches of the full keyboard.
    sticky: Sticky,
    /// User settings and the state restored on the next launch.
    config: Config,
    /// `config` changed since it was last written to disk.
    config_dirty: bool,
    /// Emoji panel state, created (with its recents) the first time it opens.
    panel: Option<Panel>,
    /// The emoji panel replaces the flick keys.
    panel_open: bool,
    /// The pointer held on the emoji panel.
    panel_pointer: Option<PanelPointer>,
    /// The Japanese reading being typed and its candidates.
    session: Session,
    /// Fetches candidates from Windows; started when first needed.
    converter: Option<Converter>,
    /// Horizontal scroll of the candidate strip, in pixels.
    strip_scroll: f32,
    /// The pointer held on the candidate strip.
    strip_pointer: Option<StripPointer>,
}

impl App {
    fn new() -> Self {
        let mut config = Config::load();
        // The registry is the truth for "start with Windows".
        config.startup = startup::is_enabled();
        let mode = Mode::from_config(&config.mode);

        let layouts = layout::builtin();
        let find = |identifier: &str| {
            layouts
                .iter()
                .position(|layout| layout.identifier == identifier)
        };
        let current = config
            .last_tab
            .as_deref()
            .and_then(find)
            .or_else(|| find(DEFAULT_LAYOUT))
            .unwrap_or(0);
        Self {
            composer: Composer::new(config.multitap, config.multitap_timeout_ms),
            layouts,
            current,
            renderer: Renderer::new(),
            pointers: Vec::new(),
            full_pointers: Vec::new(),
            drag: None,
            timer_armed: false,
            mode,
            sticky: Sticky::default(),
            config,
            config_dirty: false,
            panel: None,
            panel_open: false,
            panel_pointer: None,
            session: Session::new(),
            converter: None,
            strip_scroll: 0.0,
            strip_pointer: None,
        }
    }

    /// Whether the keyboard converts Japanese itself: the setting is on, the
    /// flick keyboard is shown and its layout is Japanese.
    fn own_conversion(&self) -> bool {
        self.mode == Mode::Flick
            && self.config.candidate_bar
            && self.layouts[self.current].language.starts_with("ja")
    }
}

thread_local! {
    static APP: RefCell<App> = RefCell::new(App::new());
}

/// Registers the keyboard window class and creates the (initially hidden) window.
pub(crate) unsafe fn create(instance: HINSTANCE) -> Result<HWND> {
    let mut class: WNDCLASSW = core::mem::zeroed();
    class.lpfnWndProc = Some(wnd_proc);
    class.hInstance = instance;
    class.lpszClassName = CLASS_NAME;

    if RegisterClassW(&class) == 0 {
        return Err(Error::from_thread());
    }

    // Load the settings before the first window message can need them.
    let config = APP.with(|app| app.borrow().config.clone());

    // No window yet, so the system DPI stands in for the window DPI.
    let (x, y, width, height) = initial_bounds(nonzero_dpi(GetDpiForSystem()), &config)?;
    let hwnd = CreateWindowExW(
        WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
        CLASS_NAME,
        w!("potatouch"),
        WS_POPUP,
        x,
        y,
        width,
        height,
        None,
        None,
        Some(instance),
        None,
    )?;

    KEYBOARD_HWND.store(hwnd.0 as isize, Ordering::Relaxed);
    disable_feedback(hwnd);
    // The window may have opened on a monitor whose DPI differs from the
    // system DPI used above.
    apply_size(hwnd);
    if config.candidate_bar {
        // The first conversion loads the dictionary; do it before typing.
        ensure_converter(hwnd);
    }
    Ok(hwnd)
}

/// Toggles the keyboard window between visible and hidden without taking focus.
pub(crate) fn toggle() {
    let hwnd = keyboard_hwnd();
    if hwnd.is_invalid() {
        return;
    }

    unsafe {
        if IsWindowVisible(hwnd).as_bool() {
            // Like an IME losing focus, hiding sends the open reading as is.
            commit_reading(true);
            let _ = ShowWindow(hwnd, SW_HIDE);
            // Hiding abandons any half-finished multi-tap, held keys and
            // modifier latches.
            APP.with(|app| {
                let mut app = app.borrow_mut();
                app.composer.reset();
                app.pointers.clear();
                app.full_pointers.clear();
                app.sticky.reset();
                app.drag = None;
                // The keyboard comes back with its keys, not the emoji panel.
                app.panel_open = false;
                app.panel_pointer = None;
            });
            rearm_timer(hwnd);
            flush_config();
        } else {
            // The work area may have changed while hidden.
            if mode() == Mode::Full {
                dock(hwnd);
            }
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            sync_ime_with_layout();
        }
    }
}

/// Shows the keyboard window if it is hidden.
pub(crate) fn show() {
    let hwnd = keyboard_hwnd();
    if !hwnd.is_invalid() && !unsafe { IsWindowVisible(hwnd) }.as_bool() {
        toggle();
    }
}

/// Brings the IME in line with the flick layout that is shown. The full
/// keyboard leaves the IME alone, like a hardware keyboard, except that it
/// reopens the IME the candidate strip had closed for Japanese.
fn sync_ime_with_layout() {
    let open = APP.with(|app| {
        let app = app.borrow();
        let language = &app.layouts[app.current].language;
        if app.mode != Mode::Flick {
            return (app.config.candidate_bar && language.starts_with("ja")).then_some(true);
        }
        ime::open_for_language(language, app.config.candidate_bar)
    });
    if let Some(open) = open {
        sender::set_ime_open(open);
    }
}

/// Whether multi-tap (ガラケー打ち) is on.
pub(crate) fn multitap() -> bool {
    APP.with(|app| app.borrow().composer.multitap())
}

/// Turns multi-tap (ガラケー打ち) on or off and saves the choice.
pub(crate) fn set_multitap(on: bool) {
    APP.with(|app| {
        let mut app = app.borrow_mut();
        app.composer.set_multitap(on);
        app.config.multitap = on;
        app.config_dirty = true;
    });
    flush_config();
}

/// A copy of the current settings.
pub(crate) fn config() -> Config {
    APP.with(|app| app.borrow().config.clone())
}

/// Which keyboard family is shown.
pub(crate) fn mode() -> Mode {
    APP.with(|app| app.borrow().mode)
}

/// Switches between the flick and full keyboards and saves the choice. The
/// full keyboard docks to the bottom of the work area; the flick keyboard goes
/// back to its remembered floating position. Held keys, the multi-tap state
/// and the sticky modifiers are cleared so nothing leaks into the other
/// keyboard.
pub(crate) fn set_mode(mode: Mode) {
    let changed = APP.with(|app| {
        let mut app = app.borrow_mut();
        if app.mode == mode {
            return false;
        }
        app.mode = mode;
        app.sticky.reset();
        app.composer.reset();
        app.pointers.clear();
        app.full_pointers.clear();
        app.drag = None;
        app.panel_open = false;
        app.panel_pointer = None;
        true
    });
    if !changed {
        return;
    }

    // The borrow is released: saving writes the file, and moving or
    // invalidating the window re-enters the window procedure.
    commit_reading(false);
    remember_mode(mode);
    let hwnd = keyboard_hwnd();
    if hwnd.is_invalid() {
        return;
    }
    unsafe {
        let _ = ReleaseCapture();
        match mode {
            Mode::Full => dock(hwnd),
            Mode::Flick => restore_floating(hwnd),
        }
    }
    rearm_timer(hwnd);
    invalidate(hwnd);
    if unsafe { IsWindowVisible(hwnd) }.as_bool() {
        sync_ime_with_layout();
    }
}

/// Stores the last used keyboard mode in the settings and writes it out.
fn remember_mode(mode: Mode) {
    APP.with(|app| {
        let mut app = app.borrow_mut();
        let text = mode.as_config();
        if app.config.mode != text {
            app.config.mode = text.to_string();
            app.config_dirty = true;
        }
    });
    flush_config();
}

/// Applies settings from the settings dialog and saves them. The remembered
/// window position and tab are kept: the dialog does not edit them.
pub(crate) fn apply_config(mut new: Config) {
    new.validate();
    APP.with(|app| {
        let mut app = app.borrow_mut();
        new.window_x = app.config.window_x;
        new.window_y = app.config.window_y;
        new.last_tab = app.config.last_tab.clone();
        new.mode = app.config.mode.clone();

        if app.composer.multitap() != new.multitap {
            app.composer.set_multitap(new.multitap);
        }
        app.composer.set_timeout_ms(new.multitap_timeout_ms);
        app.config = new;
        app.config_dirty = true;
    });

    // The borrow is released: resizing re-enters the window procedure.
    commit_reading(false);
    let hwnd = keyboard_hwnd();
    if !hwnd.is_invalid() {
        unsafe { apply_size(hwnd) };
        if config().candidate_bar {
            ensure_converter(hwnd);
        }
        if unsafe { IsWindowVisible(hwnd) }.as_bool() {
            sync_ime_with_layout();
        }
        invalidate(hwnd);
    }
    flush_config();
}

/// Starts the candidate worker for `hwnd` unless it runs already.
fn ensure_converter(hwnd: HWND) {
    APP.with(|app| {
        let mut app = app.borrow_mut();
        if app.converter.is_none() {
            app.converter = Some(Converter::start(hwnd));
        }
    });
}

/// Sends the open reading as typed. Without `force` it only does so when the
/// keyboard no longer converts by itself (mode, layout or setting changed).
fn commit_reading(force: bool) {
    let output = APP.with(|app| {
        let mut app = app.borrow_mut();
        let app = &mut *app;
        if !force && app.own_conversion() {
            return None;
        }
        app.strip_pointer = None;
        app.strip_scroll = 0.0;
        app.session.commit()
    });
    if let Some(output) = output {
        sender::emit(&output);
        let hwnd = keyboard_hwnd();
        if !hwnd.is_invalid() {
            invalidate(hwnd);
        }
    }
}

/// Takes the candidates the worker announced and shows them.
fn take_candidates(hwnd: HWND) {
    let changed = APP.with(|app| {
        let mut app = app.borrow_mut();
        let app = &mut *app;
        let Some((reading, candidates)) = app.converter.as_ref().and_then(Converter::take) else {
            return false;
        };
        let changed = app.session.set_candidates(&reading, candidates);
        if changed {
            app.strip_scroll = 0.0;
        }
        changed
    });
    if changed {
        invalidate(hwnd);
    }
}

/// Client width and bar height of `hwnd` in pixels.
unsafe fn strip_frame(hwnd: HWND) -> Option<(f32, f32)> {
    let mut client = RECT::default();
    GetClientRect(hwnd, &mut client).ok()?;
    Some(((client.right - client.left) as f32, bar_px(hwnd) as f32))
}

/// Layout of the strip cells for a bar `bar` pixels tall and `width` wide.
fn strip_layout(app: &App, width: f32, bar: f32) -> StripLayout {
    StripLayout::new(&app.session.cells(), bar * STRIP_TEXT_SCALE, width)
}

/// Writes the settings file when something changed since the last write.
/// Best effort: a failed write is retried at the next flush.
pub(crate) fn flush_config() {
    let snapshot = APP.with(|app| {
        let mut app = app.borrow_mut();
        let dirty = core::mem::take(&mut app.config_dirty);
        dirty.then(|| app.config.clone())
    });
    if let Some(config) = snapshot {
        if config.save().is_err() {
            APP.with(|app| app.borrow_mut().config_dirty = true);
        }
    }
    flush_recents();
}

/// Writes the emoji panel's recents when they changed. Best effort, like
/// [`flush_config`].
fn flush_recents() {
    let snapshot = APP.with(|app| {
        let mut app = app.borrow_mut();
        let panel = app.panel.as_mut()?;
        core::mem::take(&mut panel.recents_dirty).then(|| panel.recents.clone())
    });
    if let Some(recents) = snapshot {
        if recents.save().is_err() {
            APP.with(|app| {
                if let Some(panel) = app.borrow_mut().panel.as_mut() {
                    panel.recents_dirty = true;
                }
            });
        }
    }
}

/// Handle of the keyboard window (invalid before [`create`]).
pub(crate) fn keyboard_hwnd() -> HWND {
    HWND(KEYBOARD_HWND.load(Ordering::Relaxed) as *mut c_void)
}

/// Turns off the touch and pen visual feedback for every feedback type.
unsafe fn disable_feedback(hwnd: HWND) {
    let disabled = BOOL(0);
    let configuration = &disabled as *const BOOL as *const c_void;
    let size = core::mem::size_of::<BOOL>() as u32;
    for feedback in DISABLED_FEEDBACK {
        let _ = SetWindowFeedbackSetting(hwnd, feedback, 0, size, Some(configuration));
    }
}

/// Replaces a DPI of 0 (query failure) with the 100% scaling DPI.
fn nonzero_dpi(dpi: u32) -> u32 {
    if dpi == 0 {
        BASE_DPI
    } else {
        dpi
    }
}

/// DPI of the monitor `hwnd` is on.
unsafe fn dpi_of(hwnd: HWND) -> u32 {
    nonzero_dpi(GetDpiForWindow(hwnd))
}

/// Converts DIPs to pixels, rounding to nearest.
fn scale(dip: i32, dpi: u32) -> i32 {
    ((dip as i64 * dpi as i64 + (BASE_DPI / 2) as i64) / BASE_DPI as i64) as i32
}

/// Converts DIPs at 100% scale to pixels for a window scale in percent.
fn scale_percent(dip: i32, percent: u32, dpi: u32) -> i32 {
    let numerator = dip as i64 * percent as i64 * dpi as i64;
    let denominator = FULL_SCALE_PERCENT * BASE_DPI as i64;
    ((numerator + denominator / 2) / denominator) as i32
}

/// Window size in pixels for a DPI and a scale in percent.
fn window_size_px(dpi: u32, percent: u32) -> (i32, i32) {
    (
        scale_percent(WINDOW_WIDTH_DIP, percent, dpi),
        scale_percent(BAR_HEIGHT_DIP + KEYS_HEIGHT_DIP, percent, dpi),
    )
}

/// Height of the drag bar in pixels.
fn bar_height_px(dpi: u32, percent: u32) -> i32 {
    scale_percent(BAR_HEIGHT_DIP, percent, dpi)
}

/// The configured window scale in percent.
fn scale_percent_setting() -> u32 {
    APP.with(|app| app.borrow().config.window_scale_percent)
}

/// Height of `hwnd`'s drag bar in pixels at the configured scale.
unsafe fn bar_px(hwnd: HWND) -> i32 {
    bar_height_px(dpi_of(hwnd), scale_percent_setting())
}

/// Flick distance threshold in pixels at `dpi`.
fn flick_threshold_px(dpi: u32) -> f32 {
    let mm = APP.with(|app| app.borrow().config.flick_threshold_mm);
    flick::mm_to_px(mm as f32, dpi)
}

/// Keeps `[pos, pos + size)` inside `[lo, hi)`; `lo` wins when it does not fit.
fn clamp_origin(pos: i32, size: i32, lo: i32, hi: i32) -> i32 {
    pos.min(hi - size).max(lo)
}

/// Position and size for the first show: the remembered position clamped
/// into the nearest monitor's work area, else the bottom-right corner of the
/// primary work area with a margin.
fn initial_bounds(dpi: u32, config: &Config) -> Result<(i32, i32, i32, i32)> {
    let mut work = RECT::default();
    unsafe {
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some(&mut work as *mut RECT as *mut c_void),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )?;
    }

    if Mode::from_config(&config.mode) == Mode::Full {
        return Ok(docked_bounds(work));
    }

    let (width, height) = window_size_px(dpi, config.window_scale_percent);
    if let (Some(x), Some(y)) = (config.window_x, config.window_y) {
        if let Some((x, y)) = unsafe { clamp_into_nearest_work_area(x, y, width, height) } {
            return Ok((x, y, width, height));
        }
    }

    let margin = scale(SCREEN_MARGIN_DIP, dpi);
    let x = clamp_origin(work.right - margin - width, width, work.left, work.right);
    let y = clamp_origin(work.bottom - margin - height, height, work.top, work.bottom);
    Ok((x, y, width, height))
}

/// Bounds of the docked full keyboard in `work`: full width, at the bottom,
/// [`FULL_HEIGHT_PERCENT`] of the work area height.
fn docked_bounds(work: RECT) -> (i32, i32, i32, i32) {
    let width = work.right - work.left;
    let work_height = (work.bottom - work.top) as i64;
    let height = ((work_height * FULL_HEIGHT_PERCENT + 50) / 100) as i32;
    (work.left, work.bottom - height, width, height)
}

/// Work area of the monitor `hwnd` is on.
unsafe fn work_area_of(hwnd: HWND) -> Option<RECT> {
    let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
    let mut info = MONITORINFO {
        cbSize: core::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    GetMonitorInfoW(monitor, &mut info)
        .as_bool()
        .then_some(info.rcWork)
}

/// Moves and resizes the window to the docked full-keyboard bounds on the
/// monitor it is on.
unsafe fn dock(hwnd: HWND) {
    let Some(work) = work_area_of(hwnd) else {
        return;
    };
    set_bounds(hwnd, docked_bounds(work));
}

/// Moves and resizes the window to the floating flick size at the remembered
/// position, or the bottom-right corner of its monitor's work area.
unsafe fn restore_floating(hwnd: HWND) {
    let Some(work) = work_area_of(hwnd) else {
        return;
    };
    let dpi = dpi_of(hwnd);
    let (width, height) = window_size_px(dpi, scale_percent_setting());
    let remembered = APP.with(|app| {
        let app = app.borrow();
        (app.config.window_x, app.config.window_y)
    });
    let position = match remembered {
        (Some(x), Some(y)) => clamp_into_nearest_work_area(x, y, width, height),
        _ => None,
    };
    let (x, y) = position.unwrap_or_else(|| {
        let margin = scale(SCREEN_MARGIN_DIP, dpi);
        (
            clamp_origin(work.right - margin - width, width, work.left, work.right),
            clamp_origin(work.bottom - margin - height, height, work.top, work.bottom),
        )
    });
    set_bounds(hwnd, (x, y, width, height));
}

/// Moves and resizes the window when its bounds differ from `bounds`.
unsafe fn set_bounds(hwnd: HWND, bounds: (i32, i32, i32, i32)) {
    let (x, y, width, height) = bounds;
    let mut window = RECT::default();
    if GetWindowRect(hwnd, &mut window).is_ok()
        && (
            window.left,
            window.top,
            window.right - window.left,
            window.bottom - window.top,
        ) == bounds
    {
        return;
    }
    // The borrow is not held: SetWindowPos sends WM_SIZE.
    let _ = SetWindowPos(
        hwnd,
        None,
        x,
        y,
        width,
        height,
        SWP_NOACTIVATE | SWP_NOZORDER,
    );
}

/// Clamps a `width` x `height` window at `(x, y)` into the work area of the
/// monitor nearest to it. `None` when the monitor cannot be queried.
unsafe fn clamp_into_nearest_work_area(
    x: i32,
    y: i32,
    width: i32,
    height: i32,
) -> Option<(i32, i32)> {
    let rect = RECT {
        left: x,
        top: y,
        right: x.saturating_add(width),
        bottom: y.saturating_add(height),
    };
    let monitor = MonitorFromRect(&rect, MONITOR_DEFAULTTONEAREST);
    let mut info = MONITORINFO {
        cbSize: core::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if !GetMonitorInfoW(monitor, &mut info).as_bool() {
        return None;
    }
    let work = info.rcWork;
    Some((
        clamp_origin(x, width, work.left, work.right),
        clamp_origin(y, height, work.top, work.bottom),
    ))
}

/// Resizes the window to the configured scale at its current DPI, keeping
/// its top-left corner and then moving it back inside the work area.
unsafe fn apply_size(hwnd: HWND) {
    if mode() == Mode::Full {
        dock(hwnd);
        invalidate(hwnd);
        return;
    }
    let (width, height) = window_size_px(dpi_of(hwnd), scale_percent_setting());
    let mut window = RECT::default();
    if GetWindowRect(hwnd, &mut window).is_err() {
        return;
    }
    if (window.right - window.left, window.bottom - window.top) == (width, height) {
        return;
    }

    // The borrow is not held: SetWindowPos sends WM_SIZE.
    let _ = SetWindowPos(
        hwnd,
        None,
        0,
        0,
        width,
        height,
        SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOZORDER,
    );
    clamp_to_work_area(hwnd);
    invalidate(hwnd);
}

/// Remembers the window position so the next launch can restore it.
unsafe fn remember_position(hwnd: HWND) {
    let mut window = RECT::default();
    if GetWindowRect(hwnd, &mut window).is_err() {
        return;
    }
    APP.with(|app| {
        let mut app = app.borrow_mut();
        let position = (Some(window.left), Some(window.top));
        if (app.config.window_x, app.config.window_y) != position {
            (app.config.window_x, app.config.window_y) = position;
            app.config_dirty = true;
        }
    });
    flush_config();
}

/// The tab identifier to remember for `identifier`.
fn persistent_tab(identifier: &str) -> &str {
    if TRANSIENT_TABS.contains(&identifier) {
        TRANSIENT_TAB_BASE
    } else {
        identifier
    }
}

/// Moves the window back inside the work area of the monitor it is on,
/// keeping its size.
unsafe fn clamp_to_work_area(hwnd: HWND) {
    if mode() == Mode::Full {
        dock(hwnd);
        return;
    }
    let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
    let mut info = MONITORINFO {
        cbSize: core::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let mut window = RECT::default();
    if !GetMonitorInfoW(monitor, &mut info).as_bool() || GetWindowRect(hwnd, &mut window).is_err() {
        return;
    }

    let work = info.rcWork;
    let x = clamp_origin(
        window.left,
        window.right - window.left,
        work.left,
        work.right,
    );
    let y = clamp_origin(
        window.top,
        window.bottom - window.top,
        work.top,
        work.bottom,
    );
    if (x, y) != (window.left, window.top) {
        let _ = SetWindowPos(
            hwnd,
            None,
            x,
            y,
            0,
            0,
            SWP_NOACTIVATE | SWP_NOSIZE | SWP_NOZORDER,
        );
    }
}

/// Moves the window to `(x, y)`, clamped to the virtual screen.
unsafe fn move_window(hwnd: HWND, x: i32, y: i32) {
    let mut window = RECT::default();
    if GetWindowRect(hwnd, &mut window).is_err() {
        return;
    }

    let left = GetSystemMetrics(SM_XVIRTUALSCREEN);
    let top = GetSystemMetrics(SM_YVIRTUALSCREEN);
    let right = left + GetSystemMetrics(SM_CXVIRTUALSCREEN);
    let bottom = top + GetSystemMetrics(SM_CYVIRTUALSCREEN);
    let x = clamp_origin(x, window.right - window.left, left, right);
    let y = clamp_origin(y, window.bottom - window.top, top, bottom);
    if (x, y) != (window.left, window.top) {
        let _ = SetWindowPos(
            hwnd,
            None,
            x,
            y,
            0,
            0,
            SWP_NOACTIVATE | SWP_NOSIZE | SWP_NOZORDER,
        );
    }
}

/// Moves and resizes the window to the rectangle Windows suggests for a new DPI.
unsafe fn apply_suggested_rect(hwnd: HWND, lparam: LPARAM) {
    let suggested = lparam.0 as *const RECT;
    if suggested.is_null() {
        return;
    }
    let rect = *suggested;
    let _ = SetWindowPos(
        hwnd,
        None,
        rect.left,
        rect.top,
        rect.right - rect.left,
        rect.bottom - rect.top,
        SWP_NOACTIVATE | SWP_NOZORDER,
    );
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_POINTERACTIVATE => LRESULT(PA_NOACTIVATE as isize),
        WM_POINTERDOWN => {
            pointer_down(hwnd, wparam, lparam);
            LRESULT(0)
        }
        WM_POINTERUPDATE => {
            pointer_update(hwnd, wparam, lparam);
            LRESULT(0)
        }
        WM_POINTERUP => {
            pointer_up(hwnd, wparam, lparam);
            LRESULT(0)
        }
        WM_POINTERCAPTURECHANGED => {
            // Like the other pointer messages, the id is in `wparam`.
            let id = pointer_id(wparam);
            let _ = remove_pointer(id);
            let _ = remove_full_pointer(id);
            let _ = remove_panel_pointer(id);
            let _ = remove_strip_pointer(id);
            if end_drag(id) {
                remember_position(hwnd);
            }
            rearm_timer(hwnd);
            invalidate(hwnd);
            LRESULT(0)
        }
        WM_CANDIDATES => {
            take_candidates(hwnd);
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == LONGPRESS_TIMER_ID => {
            on_timer(hwnd);
            LRESULT(0)
        }
        WM_PAINT => {
            paint(hwnd);
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_SIZE => {
            resize(loword(lparam), hiword(lparam));
            LRESULT(0)
        }
        WM_DPICHANGED => {
            if mode() == Mode::Full {
                dock(hwnd);
            } else {
                apply_suggested_rect(hwnd, lparam);
            }
            LRESULT(0)
        }
        WM_DISPLAYCHANGE => {
            clamp_to_work_area(hwnd);
            LRESULT(0)
        }
        WM_SETTINGCHANGE if wparam.0 as u32 == SPI_SETWORKAREA.0 => {
            clamp_to_work_area(hwnd);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, message, wparam, lparam),
    }
}

/// Low 16 bits of a pointer message's `wparam`.
fn pointer_id(wparam: WPARAM) -> u32 {
    (wparam.0 & 0xFFFF) as u32
}

/// Low 16 bits of a message's `lparam`.
fn loword(lparam: LPARAM) -> u32 {
    (lparam.0 & 0xFFFF) as u32
}

/// High 16 bits of a message's `lparam`.
fn hiword(lparam: LPARAM) -> u32 {
    ((lparam.0 >> 16) & 0xFFFF) as u32
}

/// Sign-extends the low word of `lparam` to a coordinate.
fn signed_word(value: isize) -> i32 {
    (value & 0xFFFF) as u16 as i16 as i32
}

/// Screen position carried by a pointer message's `lparam`.
fn screen_point(lparam: LPARAM) -> POINT {
    POINT {
        x: signed_word(lparam.0),
        y: signed_word(lparam.0 >> 16),
    }
}

/// Mouse pointers get explicit capture so a flick or drag that leaves the
/// window still ends with a pointer-up. Touch and pen are captured implicitly.
unsafe fn capture_if_mouse(hwnd: HWND, id: u32) {
    let mut kind = POINTER_INPUT_TYPE(0);
    if GetPointerType(id, &mut kind).is_ok() && kind == PT_MOUSE {
        let _ = SetCapture(hwnd);
    }
}

/// Releases mouse capture once no pointer is held any more.
unsafe fn release_capture_if_idle(hwnd: HWND) {
    let idle = APP.with(|app| {
        let app = app.borrow();
        app.pointers.is_empty()
            && app.full_pointers.is_empty()
            && app.drag.is_none()
            && app.panel_pointer.is_none()
            && app.strip_pointer.is_none()
    });
    if idle && GetCapture() == hwnd {
        let _ = ReleaseCapture();
    }
}

/// Starts a window drag (pointer on the top bar) or a key press.
unsafe fn pointer_down(hwnd: HWND, wparam: WPARAM, lparam: LPARAM) {
    let screen = screen_point(lparam);
    let mut point = screen;
    if !ScreenToClient(hwnd, &mut point).as_bool() {
        return;
    }

    let mut client = RECT::default();
    if GetClientRect(hwnd, &mut client).is_err() {
        return;
    }
    let width = (client.right - client.left) as f32;
    let bar = bar_px(hwnd);
    let keys_height = (client.bottom - client.top - bar) as f32;

    let id = pointer_id(wparam);
    if mode() == Mode::Full {
        full_pointer_down(hwnd, id, point, &client);
        return;
    }
    if point.y < bar {
        // While a reading is open the bar is the candidate strip.
        let strip = APP.with(|app| {
            let mut app = app.borrow_mut();
            if !app.session.is_composing() || app.strip_pointer.is_some() {
                return app.session.is_composing();
            }
            let start_scroll = app.strip_scroll;
            app.strip_pointer = Some(StripPointer {
                id,
                down_x: screen.x,
                start_scroll,
                scrolling: false,
            });
            true
        });
        if strip {
            capture_if_mouse(hwnd, id);
            return;
        }
        let button = keyboard_button_rect(bar as f32);
        if (point.x as f32) < button.x + button.w {
            set_mode(Mode::Full);
        } else {
            start_drag(hwnd, id, screen);
        }
        return;
    }
    if APP.with(|app| app.borrow().panel_open) {
        panel_pointer_down(hwnd, id, screen, point, bar, width, keys_height);
        return;
    }

    let hit = APP.with(|app| {
        let app = app.borrow();
        let layout = &app.layouts[app.current];
        layout::hit_test(
            layout,
            point.x as f32,
            (point.y - bar) as f32,
            width,
            keys_height,
        )
    });
    let Some(key) = hit else {
        return;
    };

    let now = GetTickCount();
    APP.with(|app| {
        let mut app = app.borrow_mut();
        let app = &mut *app;
        let layout = &app.layouts[app.current];
        let start_ms = app.config.longpress_ms;
        // Keys without a long press get no deadline, hence no timer.
        let hold = match layout.interface.keys.get(key) {
            Some(entry) => Hold::new(&longpress::classify(&entry.key), now, start_ms),
            None => Hold::new(&Kind::None, now, start_ms),
        };
        app.pointers.push(KeyPointer {
            id,
            key,
            down: screen,
            dir: FlickDir::Center,
            last: screen,
            hold,
            anchor: screen,
            popup_rel_x: 0.0,
            popup_pitch: 0.0,
        });
    });
    capture_if_mouse(hwnd, id);
    rearm_timer(hwnd);
    invalidate(hwnd);
}

/// Starts holding the full-keyboard key under `point` (client pixels).
/// Modifiers, ordinary keys and the flick switch act on release; BackSpace
/// and the arrows also repeat while held.
unsafe fn full_pointer_down(hwnd: HWND, id: u32, point: POINT, client: &RECT) {
    let width = (client.right - client.left) as f32;
    let height = (client.bottom - client.top) as f32;
    let Some(key) = fullkb::hit_test(point.x as f32, point.y as f32, width, height) else {
        return;
    };
    let repeats = fullkb::key_at(key.0, key.1).is_some_and(|k| k.repeats());

    let now = GetTickCount();
    APP.with(|app| {
        let mut app = app.borrow_mut();
        let due = repeats.then(|| now.wrapping_add(app.config.longpress_ms));
        app.full_pointers.push(FullPointer {
            id,
            key,
            due,
            chord: None,
        });
    });
    capture_if_mouse(hwnd, id);
    rearm_timer(hwnd);
    invalidate(hwnd);
}

/// Removes a held full-keyboard key. Returns it, if the pointer held one.
fn remove_full_pointer(id: u32) -> Option<FullPointer> {
    APP.with(|app| {
        let mut app = app.borrow_mut();
        let position = app
            .full_pointers
            .iter()
            .position(|pointer| pointer.id == id)?;
        Some(app.full_pointers.remove(position))
    })
}

/// Releases a held full-keyboard key: sends it (with the latched modifiers),
/// toggles a modifier latch or switches back to the flick keyboard.
unsafe fn full_pointer_up(hwnd: HWND, pointer: FullPointer) {
    let Some(key) = fullkb::key_at(pointer.key.0, pointer.key.1) else {
        return;
    };
    // A repeating key that already fired was sent while held.
    if pointer.chord.is_none() {
        match key.kind {
            FullKind::Key { vk, extended } => {
                let chord = APP.with(|app| app.borrow_mut().sticky.press_key(vk, extended));
                // The borrow is released: emitting input must not run under it.
                sender::send_chord(&chord);
            }
            FullKind::Modifier(m) => APP.with(|app| app.borrow_mut().sticky.tap_modifier(m)),
            FullKind::SwitchToFlick => {
                set_mode(Mode::Flick);
                return;
            }
        }
    }
    rearm_timer(hwnd);
    release_capture_if_idle(hwnd);
    invalidate(hwnd);
}

/// Begins dragging the window with pointer `id` at `screen`.
unsafe fn start_drag(hwnd: HWND, id: u32, screen: POINT) {
    let mut window = RECT::default();
    if GetWindowRect(hwnd, &mut window).is_err() {
        return;
    }

    let started = APP.with(|app| {
        let mut app = app.borrow_mut();
        if app.drag.is_some() {
            return false;
        }
        app.drag = Some(Drag {
            id,
            pointer: screen,
            origin: POINT {
                x: window.left,
                y: window.top,
            },
        });
        true
    });
    if started {
        capture_if_mouse(hwnd, id);
    }
}

/// Ends the drag held by pointer `id`, if any.
fn end_drag(id: u32) -> bool {
    APP.with(|app| {
        let mut app = app.borrow_mut();
        if app.drag.is_some_and(|drag| drag.id == id) {
            app.drag = None;
            true
        } else {
            false
        }
    })
}

/// Moves the window while dragging, or updates the flick direction of a held key.
unsafe fn pointer_update(hwnd: HWND, wparam: WPARAM, lparam: LPARAM) {
    let id = pointer_id(wparam);
    let screen = screen_point(lparam);

    let dragged = APP.with(|app| {
        app.borrow().drag.filter(|drag| drag.id == id).map(|drag| {
            (
                drag.origin.x + screen.x - drag.pointer.x,
                drag.origin.y + screen.y - drag.pointer.y,
            )
        })
    });
    if let Some((x, y)) = dragged {
        // The borrow is released: SetWindowPos may re-enter the window procedure.
        move_window(hwnd, x, y);
        return;
    }
    if panel_pointer_update(hwnd, id, screen) {
        return;
    }
    if strip_pointer_update(hwnd, id, screen) {
        return;
    }

    let dpi = dpi_of(hwnd);
    let threshold = flick_threshold_px(dpi);
    let step_px = flick::mm_to_px(longpress::SPACE_DRAG_STEP_MM, dpi);
    let (changed, outputs) = APP.with(|app| {
        let mut app = app.borrow_mut();
        let app = &mut *app;
        let layout = &app.layouts[app.current];
        let Some(pointer) = app.pointers.iter_mut().find(|pointer| pointer.id == id) else {
            return (false, Vec::new());
        };

        pointer.last = screen;
        let dir = flick_dir(pointer.down, screen, threshold);
        let mut changed = dir != pointer.dir;
        pointer.dir = dir;

        let mut outputs = Vec::new();
        if pointer.hold.fired {
            let dx = (screen.x - pointer.anchor.x) as f32;
            let entry = layout.interface.keys.get(pointer.key);
            match entry.map(|entry| longpress::classify(&entry.key)) {
                Some(Kind::Variations(variations)) => {
                    let selected = longpress::variation_index(
                        pointer.popup_rel_x + dx,
                        pointer.popup_pitch,
                        variations.len(),
                    );
                    if selected != pointer.hold.selected {
                        pointer.hold.selected = selected;
                        changed = true;
                    }
                }
                Some(Kind::CursorBar) => {
                    let delta =
                        longpress::cursor_steps_delta(dx, step_px, pointer.hold.cursor_steps);
                    pointer.hold.cursor_steps += delta;
                    outputs = longpress::plan_cursor_steps(delta);
                }
                _ => {}
            }
        }
        (changed, outputs)
    });

    // The borrow is released: emitting input must not run under it.
    dispatch(outputs);
    if changed {
        invalidate(hwnd);
    }
}

/// Scrolls the candidate strip under pointer `id`. Returns whether the
/// pointer is a strip pointer.
unsafe fn strip_pointer_update(hwnd: HWND, id: u32, screen: POINT) -> bool {
    let frame = strip_frame(hwnd);
    let threshold = flick_threshold_px(dpi_of(hwnd));
    let (held, changed) = APP.with(|app| {
        let mut app = app.borrow_mut();
        let app = &mut *app;
        let Some(mut pointer) = app.strip_pointer.filter(|pointer| pointer.id == id) else {
            return (false, false);
        };
        let dx = (screen.x - pointer.down_x) as f32;
        if !pointer.scrolling && dx.abs() >= threshold {
            pointer.scrolling = true;
        }
        app.strip_pointer = Some(pointer);
        if !pointer.scrolling {
            return (true, false);
        }
        let Some((width, bar)) = frame else {
            return (true, false);
        };
        let max = strip_layout(app, width, bar).max_scroll();
        let scroll = (pointer.start_scroll - dx).clamp(0.0, max);
        let changed = (scroll - app.strip_scroll).abs() >= 0.5;
        app.strip_scroll = scroll;
        (true, changed)
    });
    if changed {
        invalidate(hwnd);
    }
    held
}

/// Removes the strip pointer `id`, if it is one.
fn remove_strip_pointer(id: u32) -> Option<StripPointer> {
    APP.with(|app| {
        let mut app = app.borrow_mut();
        let pointer = app.strip_pointer.filter(|pointer| pointer.id == id)?;
        app.strip_pointer = None;
        Some(pointer)
    })
}

/// Ends a press on the candidate strip: a tap commits the cell under it.
unsafe fn strip_pointer_up(hwnd: HWND, pointer: StripPointer, screen: POINT) {
    let mut point = screen;
    let frame = strip_frame(hwnd);
    let output = if pointer.scrolling || !ScreenToClient(hwnd, &mut point).as_bool() {
        None
    } else {
        APP.with(|app| {
            let mut app = app.borrow_mut();
            let app = &mut *app;
            let (width, bar) = frame?;
            if point.y < 0 || point.y as f32 >= bar {
                return None;
            }
            let index = strip_layout(app, width, bar).hit(point.x as f32, app.strip_scroll)?;
            let output = app.session.commit_cell(index)?;
            app.strip_scroll = 0.0;
            Some(output)
        })
    };
    // The borrow is released: emitting input must not run under it.
    if let Some(output) = output {
        sender::emit(&output);
    }
    release_capture_if_idle(hwnd);
    invalidate(hwnd);
}

/// Opens the emoji panel in place of the flick keys. Its state (page,
/// categories, recents) is created the first time and kept afterwards.
fn open_panel() {
    commit_reading(true);
    APP.with(|app| {
        let mut app = app.borrow_mut();
        if app.panel.is_none() {
            app.panel = Some(Panel::new(Recents::load()));
        }
        app.panel_open = true;
        app.composer.reset();
        app.pointers.clear();
    });
    let hwnd = keyboard_hwnd();
    if !hwnd.is_invalid() {
        rearm_timer(hwnd);
        invalidate(hwnd);
    }
}

/// Geometry of the emoji panel on the key area of `hwnd`.
unsafe fn panel_geometry(hwnd: HWND, page: emoji::Page) -> Option<emoji::Geometry> {
    let mut client = RECT::default();
    GetClientRect(hwnd, &mut client).ok()?;
    let width = (client.right - client.left) as f32;
    let keys_height = (client.bottom - client.top - bar_px(hwnd)) as f32;
    Some(emoji::Geometry::new(page, width, keys_height))
}

/// Starts a press on the emoji panel. `point` is in client pixels.
unsafe fn panel_pointer_down(
    hwnd: HWND,
    id: u32,
    screen: POINT,
    point: POINT,
    bar: i32,
    width: f32,
    keys_height: f32,
) {
    let started = APP.with(|app| {
        let mut app = app.borrow_mut();
        let app = &mut *app;
        // One finger at a time: a second one would fight over the scroll.
        if app.panel_pointer.is_some() {
            return false;
        }
        let Some(panel) = app.panel.as_ref() else {
            return false;
        };
        let geometry = emoji::Geometry::new(panel.page, width, keys_height);
        let target = geometry.hit(
            point.x as f32,
            (point.y - bar) as f32,
            panel.count(),
            panel.page.categories().len(),
            panel.scroll,
        );
        app.panel_pointer = Some(PanelPointer {
            id,
            down: screen,
            target,
            start_scroll: panel.scroll,
            scrolling: false,
        });
        true
    });
    if started {
        capture_if_mouse(hwnd, id);
        invalidate(hwnd);
    }
}

/// Scrolls the grid while a pointer that went down on it moves. Returns
/// `true` when `id` is the emoji panel's pointer.
unsafe fn panel_pointer_update(hwnd: HWND, id: u32, screen: POINT) -> bool {
    let Some((pointer, page)) = APP.with(|app| {
        let app = app.borrow();
        let pointer = app.panel_pointer.filter(|pointer| pointer.id == id)?;
        Some((pointer, app.panel.as_ref()?.page))
    }) else {
        return false;
    };
    if !matches!(pointer.target, Some(Hit::Cell(_))) {
        return true;
    }
    let Some(geometry) = panel_geometry(hwnd, page) else {
        return true;
    };

    let dy = (screen.y - pointer.down.y) as f32;
    let threshold = flick_threshold_px(dpi_of(hwnd));
    let moved = APP.with(|app| {
        let mut app = app.borrow_mut();
        let app = &mut *app;
        let (Some(held), Some(panel)) = (app.panel_pointer.as_mut(), app.panel.as_mut()) else {
            return false;
        };
        if !held.scrolling && dy.abs() < threshold {
            return false;
        }
        held.scrolling = true;
        panel.set_scroll(held.start_scroll - dy, &geometry);
        true
    });
    if moved {
        invalidate(hwnd);
    }
    true
}

/// Removes the emoji panel's pointer when it is `id`.
fn remove_panel_pointer(id: u32) -> Option<PanelPointer> {
    APP.with(|app| {
        let mut app = app.borrow_mut();
        let pointer = app.panel_pointer.filter(|pointer| pointer.id == id)?;
        app.panel_pointer = None;
        Some(pointer)
    })
}

/// Ends a press on the emoji panel. A tap acts when it is released on what
/// it went down on; a scroll does nothing more.
unsafe fn panel_pointer_up(hwnd: HWND, pointer: PanelPointer, screen: POINT) {
    let target = if pointer.scrolling {
        None
    } else {
        pointer.target
    };
    let page = APP.with(|app| app.borrow().panel.as_ref().map(|panel| panel.page));
    let mut client_point = screen;
    let released_on = match (target, page) {
        (Some(_), Some(page)) if ScreenToClient(hwnd, &mut client_point).as_bool() => {
            panel_geometry(hwnd, page).and_then(|geometry| {
                APP.with(|app| {
                    let app = app.borrow();
                    let panel = app.panel.as_ref()?;
                    geometry.hit(
                        client_point.x as f32,
                        (client_point.y - bar_px(hwnd)) as f32,
                        panel.count(),
                        panel.page.categories().len(),
                        panel.scroll,
                    )
                })
            })
        }
        _ => None,
    };

    let outputs = match target.filter(|target| Some(*target) == released_on) {
        Some(hit) => panel_action(hit),
        None => Vec::new(),
    };

    // The borrow is released: emitting input must not run under it.
    dispatch_direct(outputs);
    release_capture_if_idle(hwnd);
    invalidate(hwnd);
}

/// Carries out a tap on the emoji panel and returns the input to send.
fn panel_action(hit: Hit) -> Vec<Output> {
    APP.with(|app| {
        let mut app = app.borrow_mut();
        let app = &mut *app;
        let Some(panel) = app.panel.as_mut() else {
            return Vec::new();
        };
        match hit {
            Hit::Cell(index) => panel
                .pick(index)
                .map(|text| vec![Output::Unicode(text)])
                .unwrap_or_default(),
            Hit::Category(category) => {
                panel.select_category(category);
                Vec::new()
            }
            Hit::Bar(BarButton::Back) => {
                app.panel_open = false;
                Vec::new()
            }
            Hit::Bar(BarButton::Page(page)) => {
                panel.select_page(page);
                Vec::new()
            }
            Hit::Bar(BarButton::BackSpace) => vec![Output::Vk {
                vk: VK_BACK,
                count: 1,
            }],
        }
    })
}

/// Flick direction of a movement from `down` to `now`.
fn flick_dir(down: POINT, now: POINT, threshold: f32) -> FlickDir {
    flick::direction((now.x - down.x) as f32, (now.y - down.y) as f32, threshold)
}

/// Removes a key press. Returns it, if the pointer held one.
fn remove_pointer(id: u32) -> Option<KeyPointer> {
    APP.with(|app| {
        let mut app = app.borrow_mut();
        let position = app.pointers.iter().position(|pointer| pointer.id == id)?;
        Some(app.pointers.remove(position))
    })
}

/// Releases a pointer: ends a drag, or turns the held key into outputs.
unsafe fn pointer_up(hwnd: HWND, wparam: WPARAM, lparam: LPARAM) {
    let id = pointer_id(wparam);
    if end_drag(id) {
        release_capture_if_idle(hwnd);
        remember_position(hwnd);
        return;
    }

    if let Some(pointer) = remove_full_pointer(id) {
        full_pointer_up(hwnd, pointer);
        return;
    }
    if let Some(pointer) = remove_panel_pointer(id) {
        panel_pointer_up(hwnd, pointer, screen_point(lparam));
        return;
    }
    if let Some(pointer) = remove_strip_pointer(id) {
        strip_pointer_up(hwnd, pointer, screen_point(lparam));
        return;
    }

    let Some(pointer) = remove_pointer(id) else {
        return;
    };

    let dir = flick_dir(
        pointer.down,
        screen_point(lparam),
        flick_threshold_px(dpi_of(hwnd)),
    );
    let now_ms = GetMessageTime() as u32;
    let outputs = APP.with(|app| {
        let mut app = app.borrow_mut();
        let app = &mut *app;
        let layout = &app.layouts[app.current];
        let Some(entry) = layout.interface.keys.get(pointer.key) else {
            return Vec::new();
        };

        let kind = longpress::classify(&entry.key);
        match longpress::on_release(&pointer.hold, &kind) {
            Release::Press => app.composer.press(layout, pointer.key, dir, now_ms),
            Release::Nothing => Vec::new(),
            Release::Variation(index) => {
                app.composer.reset();
                match kind {
                    Kind::Variations(variations) => variations
                        .get(index)
                        .map(|key| longpress::variation_outputs(key, &layout.language))
                        .unwrap_or_default(),
                    _ => Vec::new(),
                }
            }
        }
    });

    // The borrow is released: emitting input must not run under it.
    dispatch(outputs);
    rearm_timer(hwnd);
    release_capture_if_idle(hwnd);
    invalidate(hwnd);
}

/// Emits outputs in order. While the keyboard converts Japanese itself, kana
/// first go into the reading (see [`Session::route`]). Tab switches change
/// the layout (and may move the IME state); everything else goes to
/// `SendInput`. Must not be called while the APP borrow is held.
fn dispatch(outputs: Vec<Output>) {
    dispatch_routed(outputs, false);
}

/// [`dispatch`] for outputs that must reach the app as they are (emoji
/// panel picks); an open reading is sent first.
fn dispatch_direct(outputs: Vec<Output>) {
    dispatch_routed(outputs, true);
}

fn dispatch_routed(outputs: Vec<Output>, direct: bool) {
    if outputs.is_empty() {
        return;
    }
    let routed = APP.with(|app| {
        let mut app = app.borrow_mut();
        if direct || !app.own_conversion() {
            app.session.route_direct(outputs)
        } else {
            app.session.route(outputs)
        }
    });

    for output in routed.outputs {
        match output {
            Output::SwitchTab(identifier) => {
                if let Some(open) = switch_tab(&identifier) {
                    sender::set_ime_open(open);
                }
            }
            Output::EmojiPicker => open_panel(),
            other => sender::emit(&other),
        }
    }
    // A tab switch may have left Japanese.
    commit_reading(false);

    if !routed.changed {
        return;
    }
    let hwnd = keyboard_hwnd();
    if hwnd.is_invalid() {
        return;
    }
    if routed.reading_changed {
        ensure_converter(hwnd);
    }
    let frame = unsafe { strip_frame(hwnd) };
    APP.with(|app| {
        let mut app = app.borrow_mut();
        let app = &mut *app;
        if routed.reading_changed {
            app.strip_scroll = 0.0;
            if app.session.is_composing() {
                if let Some(converter) = app.converter.as_ref() {
                    converter.request(app.session.reading());
                }
            }
        }
        // Keep the candidate picked with Space in view.
        if let (Some(selected), Some((width, bar))) = (app.session.selected(), frame) {
            app.strip_scroll = strip_layout(app, width, bar).reveal(selected, app.strip_scroll);
        }
    });
    invalidate(hwnd);
}

/// Switches to the layout with `identifier` when it exists. Returns the IME
/// open state to request when the switch changes the language.
fn switch_tab(identifier: &str) -> Option<bool> {
    APP.with(|app| {
        let mut app = app.borrow_mut();
        let index = app
            .layouts
            .iter()
            .position(|layout| layout.identifier == identifier)?;
        let change = ime::change_for_switch(
            &app.layouts[app.current].language,
            &app.layouts[index].language,
            app.config.candidate_bar,
        );
        app.current = index;
        app.composer.reset();
        // Held keys refer to the old layout.
        app.pointers.clear();
        // Written to disk at hide, drag end, settings OK and exit.
        let tab = persistent_tab(identifier);
        if app.config.last_tab.as_deref() != Some(tab) {
            app.config.last_tab = Some(tab.to_string());
            app.config_dirty = true;
        }
        change
    })
}

/// Runs the due part of every held key's long press.
unsafe fn on_timer(hwnd: HWND) {
    let now = GetTickCount();
    let chords = full_due_chords(now);
    if !chords.is_empty() {
        // The borrow is released: emitting input must not run under it.
        for chord in &chords {
            sender::send_chord(chord);
        }
        // A one-shot modifier may have been used up.
        invalidate(hwnd);
    }
    let mut client = RECT::default();
    let mut origin = POINT::default();
    if GetClientRect(hwnd, &mut client).is_err() || !ScreenToClient(hwnd, &mut origin).as_bool() {
        // Without geometry nothing can fire; stop the timer instead of spinning.
        APP.with(|app| app.borrow_mut().pointers.clear());
        rearm_timer(hwnd);
        return;
    }
    let width = (client.right - client.left) as f32;
    let height = (client.bottom - client.top) as f32;
    let bar = bar_px(hwnd) as f32;

    let (outputs, changed) = APP.with(|app| {
        let mut app = app.borrow_mut();
        let app = &mut *app;
        let layout = &app.layouts[app.current];
        let mut outputs = Vec::new();
        let mut changed = false;

        for pointer in app.pointers.iter_mut() {
            let Some(entry) = layout.interface.keys.get(pointer.key) else {
                pointer.hold.due = None;
                continue;
            };
            let kind = longpress::classify(&entry.key);
            // Only flick keys cancel a long press by moving: on other keys
            // (shift, space, delete, ...) a slightly moving finger or mouse
            // must still long-press.
            let dir = if has_flick(&entry.key) {
                pointer.dir
            } else {
                FlickDir::Center
            };
            match longpress::on_due(&mut pointer.hold, &kind, dir, now) {
                Fire::Nothing => {}
                Fire::Run { start, repeat } => {
                    app.composer.reset();
                    outputs.extend(longpress::plan_run(&kind, &layout.language, start, repeat));
                }
                Fire::ShowVariations => {
                    app.composer.reset();
                    if let Kind::Variations(variations) = &kind {
                        let mut cell = layout::key_rect(layout, pointer.key, width, height - bar);
                        cell.y += bar;
                        let popup = longpress::popup_layout(cell, variations.len(), width, height);
                        pointer.anchor = pointer.last;
                        pointer.popup_rel_x = (pointer.last.x + origin.x) as f32 - cell.x;
                        pointer.popup_pitch = popup.pitch;
                    }
                    changed = true;
                }
                Fire::StartCursorBar => {
                    app.composer.reset();
                    pointer.anchor = pointer.last;
                    changed = true;
                }
            }
        }
        (outputs, changed)
    });

    // The borrow is released: emitting input must not run under it.
    dispatch(outputs);
    rearm_timer(hwnd);
    if changed {
        invalidate(hwnd);
    }
}

/// Advances every held full-keyboard key whose repeat is due and returns the
/// chords to send. The first step latches the chord (using up one-shot
/// modifiers); later steps resend it.
fn full_due_chords(now: u32) -> Vec<KeyChord> {
    APP.with(|app| {
        let mut app = app.borrow_mut();
        let app = &mut *app;
        let mut chords = Vec::new();
        for pointer in app.full_pointers.iter_mut() {
            let Some(due) = pointer.due else {
                continue;
            };
            if !longpress::is_due(now, due) {
                continue;
            }
            if pointer.chord.is_none() {
                let Some(FullKind::Key { vk, extended }) =
                    fullkb::key_at(pointer.key.0, pointer.key.1).map(|key| key.kind)
                else {
                    pointer.due = None;
                    continue;
                };
                pointer.chord = Some(app.sticky.press_key(vk, extended));
            }
            if let Some(chord) = &pointer.chord {
                chords.push(chord.clone());
            }
            pointer.due = Some(now.wrapping_add(longpress::LONGPRESS_REPEAT_MS));
        }
        chords
    })
}

/// Whether the key has at least one flick variation.
fn has_flick(key: &layout::Key) -> bool {
    matches!(key, layout::Key::Custom(custom)
        if custom.variations.iter().any(|variation| matches!(variation, layout::Variation::Flick { .. })))
}

/// Makes the long-press timer match what is scheduled: one timer set to the
/// earliest deadline of any held key, or no timer at all. This is the only
/// place that creates or kills it, and every change to the held keys ends
/// here, so an idle keyboard has no timer.
fn rearm_timer(hwnd: HWND) {
    let now = unsafe { GetTickCount() };
    let (delay, armed) = APP.with(|app| {
        let app = app.borrow();
        let delay = longpress::next_delay(
            app.pointers
                .iter()
                .filter_map(|pointer| pointer.hold.due)
                .chain(app.full_pointers.iter().filter_map(|pointer| pointer.due)),
            now,
        );
        (delay, app.timer_armed)
    });

    match delay {
        Some(ms) => {
            // SetTimer on an existing id replaces its interval.
            let created = unsafe { SetTimer(Some(hwnd), LONGPRESS_TIMER_ID, ms, None) } != 0;
            APP.with(|app| app.borrow_mut().timer_armed = created);
        }
        None if armed => {
            let _ = unsafe { KillTimer(Some(hwnd), LONGPRESS_TIMER_ID) };
            APP.with(|app| app.borrow_mut().timer_armed = false);
        }
        None => {}
    }
}

/// Asks for a repaint without polling.
fn invalidate(hwnd: HWND) {
    let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
}

/// Records the new client size in the renderer.
fn resize(width: u32, height: u32) {
    APP.with(|app| app.borrow_mut().renderer.resize(width, height));
}

/// The first held key that has flick variations, with its flick direction.
fn active_guide(app: &App) -> Option<(usize, FlickDir)> {
    let layout = &app.layouts[app.current];
    app.pointers.iter().find_map(|pointer| {
        let entry = layout.interface.keys.get(pointer.key)?;
        let Key::Custom(custom) = &entry.key else {
            return None;
        };
        custom
            .variations
            .iter()
            .any(|variation| matches!(variation, Variation::Flick { .. }))
            .then_some((pointer.key, pointer.dir))
    })
}

/// The held key whose long-press variation popup is open.
fn active_popup(app: &App) -> Option<PopupView> {
    let layout = &app.layouts[app.current];
    app.pointers.iter().find_map(|pointer| {
        if !pointer.hold.fired {
            return None;
        }
        let entry = layout.interface.keys.get(pointer.key)?;
        matches!(longpress::classify(&entry.key), Kind::Variations(_)).then_some(PopupView {
            key: pointer.key,
            selected: pointer.hold.selected,
        })
    })
}

/// The key currently held as a cursor bar (its long press fired).
fn active_cursor_bar(app: &App) -> Option<usize> {
    let layout = &app.layouts[app.current];
    app.pointers.iter().find_map(|pointer| {
        let entry = layout.interface.keys.get(pointer.key)?;
        (pointer.hold.fired && matches!(longpress::classify(&entry.key), Kind::CursorBar))
            .then_some(pointer.key)
    })
}

/// Paints the current layout with its pressed keys, flick guide and popup.
unsafe fn paint(hwnd: HWND) {
    let mut paint_struct = PAINTSTRUCT::default();
    let _hdc = BeginPaint(hwnd, &mut paint_struct);

    if mode() == Mode::Full {
        APP.with(|app| {
            let mut app = app.borrow_mut();
            let app = &mut *app;
            let pressed: Vec<(usize, usize)> = app
                .full_pointers
                .iter()
                .map(|pointer| pointer.key)
                .collect();
            app.renderer.draw_full(hwnd, &pressed, &app.sticky);
        });
        let _ = EndPaint(hwnd, &paint_struct);
        return;
    }

    let bar_height = bar_px(hwnd) as f32;
    let painted_panel = APP.with(|app| {
        let mut app = app.borrow_mut();
        let app = &mut *app;
        if !app.panel_open {
            return false;
        }
        let Some(panel) = app.panel.as_ref() else {
            return false;
        };
        let pressed = app
            .panel_pointer
            .filter(|pointer| !pointer.scrolling)
            .and_then(|pointer| pointer.target);
        app.renderer
            .draw_panel(hwnd, PanelView { panel, pressed }, bar_height);
        true
    });
    if painted_panel {
        let _ = EndPaint(hwnd, &paint_struct);
        return;
    }

    APP.with(|app| {
        let mut app = app.borrow_mut();
        let app = &mut *app;
        let pressed: Vec<usize> = app.pointers.iter().map(|pointer| pointer.key).collect();
        // With the guide off the pressed key is still highlighted above; only
        // the flick boxes are skipped. Long-press popups are unaffected.
        let guide = if app.config.show_flick_guide {
            active_guide(app)
        } else {
            None
        };
        let popup = active_popup(app);
        let cursor_bar = active_cursor_bar(app);
        let cells = app.session.cells();
        let strip = (!cells.is_empty()).then(|| StripView {
            cells: &cells,
            selected: app.session.selected(),
            scroll: app.strip_scroll,
        });
        let layout = &app.layouts[app.current];
        app.renderer.draw(
            hwnd, layout, &pressed, guide, popup, cursor_bar, strip, bar_height,
        );
    });

    let _ = EndPaint(hwnd, &paint_struct);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scale_percent_is_identity_at_full_scale_and_96_dpi() {
        assert_eq!(scale_percent(360, 100, 96), 360);
        assert_eq!(window_size_px(96, 100), (360, 296));
    }

    #[test]
    fn scale_percent_combines_dpi_and_percent() {
        // 150% DPI and 200% window scale triple the size again.
        assert_eq!(window_size_px(144, 200), (1080, 888));
        assert_eq!(window_size_px(96, 70), (252, 207));
        assert_eq!(bar_height_px(96, 100), 36);
        assert_eq!(bar_height_px(192, 150), 108);
    }

    #[test]
    fn docked_bounds_fill_the_bottom_forty_percent() {
        let work = RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1040,
        };
        assert_eq!(docked_bounds(work), (0, 624, 1920, 416));

        // A second monitor to the left, below a top taskbar.
        let work = RECT {
            left: -1280,
            top: 40,
            right: 0,
            bottom: 1024,
        };
        let (x, y, width, height) = docked_bounds(work);
        assert_eq!((x, width), (-1280, 1280));
        assert_eq!(y + height, 1024);
        assert_eq!(height, 394);
    }

    #[test]
    fn transient_tabs_are_remembered_as_lower_case() {
        assert_eq!(persistent_tab("gboard_en_upper"), "gboard_en_lower");
        assert_eq!(persistent_tab("gboard_en_caps"), "gboard_en_lower");
        assert_eq!(persistent_tab("gboard_ja_flick"), "gboard_ja_flick");
    }
}
