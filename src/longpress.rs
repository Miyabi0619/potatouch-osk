//! Long-press decisions (pure, no Win32). The window owns the timer and
//! asks this module what a due timer or a release means.
//!
//! Time is a wrapping millisecond tick (`GetTickCount`).

use crate::action::{plan_action, Output};
use crate::flick::FlickDir;
use crate::layout::{Action, CustomKey, Key, RectF, Variation};

/// Default hold time before a long press fires (configurable).
pub const LONGPRESS_START_MS: u32 = 400;
/// Interval between repeats while a repeating key stays held.
pub const LONGPRESS_REPEAT_MS: u32 = 60;
/// Pointer travel in millimetres per cursor step while dragging on space.
pub const SPACE_DRAG_STEP_MM: f32 = 4.0;

/// `VK_LEFT` (arrow left).
const VK_LEFT: u16 = 0x25;
/// `VK_RIGHT` (arrow right).
const VK_RIGHT: u16 = 0x27;

/// What holding a key does.
#[derive(Debug)]
pub enum Kind<'a> {
    /// Nothing: no timer is ever needed for this key.
    None,
    /// `longpress_actions`: `start` runs once, `repeat` runs at start time and
    /// then every [`LONGPRESS_REPEAT_MS`].
    Actions {
        start: &'a [Action],
        repeat: &'a [Action],
    },
    /// `longpress_variation`: a popup row of alternatives.
    Variations(Vec<&'a CustomKey>),
    /// `toggle_cursor_bar`: horizontal drag moves the text cursor.
    CursorBar,
}

/// Classifies what holding `key` does.
pub fn classify(key: &Key) -> Kind<'_> {
    let Key::Custom(custom) = key else {
        return Kind::None;
    };
    let actions = &custom.longpress_actions;
    if actions.start.contains(&Action::ToggleCursorBar) {
        return Kind::CursorBar;
    }

    let variations: Vec<&CustomKey> = custom
        .variations
        .iter()
        .filter_map(|variation| match variation {
            Variation::LongPress { key } => Some(key),
            Variation::Flick { .. } => None,
        })
        .collect();
    if !variations.is_empty() {
        return Kind::Variations(variations);
    }

    if actions.start.is_empty() && actions.repeat.is_empty() {
        Kind::None
    } else {
        Kind::Actions {
            start: &actions.start,
            repeat: &actions.repeat,
        }
    }
}

/// Long-press progress of one held key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hold {
    /// The long press fired: the release must not run `press_actions`.
    pub fired: bool,
    /// When the next timer step is due. `None` means no timer is needed.
    pub due: Option<u32>,
    /// Selected `longpress_variation` (after it fired).
    pub selected: usize,
    /// Cursor steps already sent in the current space drag.
    pub cursor_steps: i32,
}

impl Hold {
    /// Starts tracking a key pressed at `now` whose long press fires after
    /// `start_ms`. Keys without a long press get no deadline, so they never
    /// arm a timer.
    pub fn new(kind: &Kind, now: u32, start_ms: u32) -> Self {
        let due = match kind {
            Kind::None => None,
            _ => Some(now.wrapping_add(start_ms)),
        };
        Self {
            fired: false,
            due,
            selected: 0,
            cursor_steps: 0,
        }
    }
}

/// What a due timer asks the window to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fire {
    Nothing,
    /// Run the key's `start` and/or `repeat` actions (see [`plan_run`]).
    Run {
        start: bool,
        repeat: bool,
    },
    /// Show the variation popup.
    ShowVariations,
    /// Begin the space-drag cursor mode.
    StartCursorBar,
}

/// Wrapping "`now` has reached `deadline`" test.
pub fn is_due(now: u32, deadline: u32) -> bool {
    (now.wrapping_sub(deadline) as i32) >= 0
}

/// Advances `hold` when its timer is due. `dir` is the current flick
/// direction: a key that was already flicked when the start timer fires is
/// not long-pressed.
pub fn on_due(hold: &mut Hold, kind: &Kind, dir: FlickDir, now: u32) -> Fire {
    let Some(due) = hold.due else {
        return Fire::Nothing;
    };
    if !is_due(now, due) {
        return Fire::Nothing;
    }

    if hold.fired {
        return match kind {
            Kind::Actions { repeat, .. } if !repeat.is_empty() => {
                hold.due = Some(now.wrapping_add(LONGPRESS_REPEAT_MS));
                Fire::Run {
                    start: false,
                    repeat: true,
                }
            }
            _ => {
                hold.due = None;
                Fire::Nothing
            }
        };
    }

    if dir != FlickDir::Center {
        hold.due = None;
        return Fire::Nothing;
    }

    match kind {
        Kind::None => {
            hold.due = None;
            Fire::Nothing
        }
        Kind::Actions { start, repeat } => {
            hold.fired = true;
            hold.due = (!repeat.is_empty()).then(|| now.wrapping_add(LONGPRESS_REPEAT_MS));
            Fire::Run {
                start: !start.is_empty(),
                repeat: !repeat.is_empty(),
            }
        }
        Kind::Variations(_) => {
            hold.fired = true;
            hold.due = None;
            hold.selected = 0;
            Fire::ShowVariations
        }
        Kind::CursorBar => {
            hold.fired = true;
            hold.due = None;
            hold.cursor_steps = 0;
            Fire::StartCursorBar
        }
    }
}

/// What releasing a held key means.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Release {
    /// A normal tap or flick: run the key's `press_actions`.
    Press,
    /// The long press already acted; emit nothing.
    Nothing,
    /// Emit the selected `longpress_variation`.
    Variation(usize),
}

/// Decides what a release does.
pub fn on_release(hold: &Hold, kind: &Kind) -> Release {
    if !hold.fired {
        return Release::Press;
    }
    match kind {
        Kind::Variations(variations) if hold.selected < variations.len() => {
            Release::Variation(hold.selected)
        }
        _ => Release::Nothing,
    }
}

/// Delay in milliseconds until the earliest of `deadlines`, or `None` when
/// there is nothing to wait for (the timer must then not exist).
pub fn next_delay(deadlines: impl Iterator<Item = u32>, now: u32) -> Option<u32> {
    deadlines
        .map(|deadline| (deadline.wrapping_sub(now) as i32).max(0) as u32)
        .min()
}

/// Outputs of the key's `start` and/or `repeat` actions.
pub fn plan_run(kind: &Kind, language: &str, start: bool, repeat: bool) -> Vec<Output> {
    let Kind::Actions {
        start: start_actions,
        repeat: repeat_actions,
    } = kind
    else {
        return Vec::new();
    };

    let mut outputs = Vec::new();
    if start {
        for action in *start_actions {
            outputs.extend(plan_action(action, language));
        }
    }
    if repeat {
        for action in *repeat_actions {
            outputs.extend(plan_action(action, language));
        }
    }
    outputs
}

/// Outputs of a selected `longpress_variation` key.
pub fn variation_outputs(key: &CustomKey, language: &str) -> Vec<Output> {
    key.press_actions
        .iter()
        .flat_map(|action| plan_action(action, language))
        .collect()
}

/// Boxes of the variation popup, in client pixels.
#[derive(Debug, Clone, PartialEq)]
pub struct Popup {
    /// Box `i` belongs to variation `i`; box 0 is the one over the key.
    pub boxes: Vec<RectF>,
    /// Signed distance between neighbouring boxes: positive when the row
    /// grows to the right of the key, negative when it grows to the left.
    pub pitch: f32,
}

/// Lays out `count` boxes in a row above the key cell `cell`, inside a
/// client area of `client_w` x `client_h`. The row grows to the right when it
/// fits, else to the left, else it is shifted to fit (boxes shrink if even
/// that is too wide).
pub fn popup_layout(cell: RectF, count: usize, client_w: f32, client_h: f32) -> Popup {
    if count == 0 {
        return Popup {
            boxes: Vec::new(),
            pitch: cell.w,
        };
    }

    let n = count as f32;
    let width = if n * cell.w > client_w {
        client_w / n
    } else {
        cell.w
    };
    let y = (cell.y - cell.h).min(client_h - cell.h).max(0.0);

    let (first_x, pitch) = if cell.x + n * width <= client_w {
        (cell.x, width)
    } else if cell.x + width - n * width >= 0.0 {
        (cell.x, -width)
    } else {
        ((client_w - n * width).max(0.0), width)
    };

    let boxes = (0..count)
        .map(|index| RectF {
            x: if pitch >= 0.0 {
                first_x + index as f32 * width
            } else {
                first_x - index as f32 * width
            },
            y,
            w: width,
            h: cell.h,
        })
        .collect();
    Popup { boxes, pitch }
}

/// Variation under the pointer. `offset` is the pointer's horizontal
/// distance from the left edge of the pressed key; `pitch` is
/// [`Popup::pitch`]. A pointer still on the key selects the first variation.
pub fn variation_index(offset: f32, pitch: f32, count: usize) -> usize {
    if count == 0 || pitch == 0.0 {
        return 0;
    }
    let width = pitch.abs();
    let raw = if pitch > 0.0 {
        (offset / width).floor()
    } else {
        (-offset / width).ceil()
    };
    (raw.max(0.0) as usize).min(count - 1)
}

/// Cursor steps still to send when the pointer has moved `dx` pixels since
/// the space drag began and `done` steps were already sent. Positive means
/// right.
pub fn cursor_steps_delta(dx: f32, step_px: f32, done: i32) -> i32 {
    if step_px <= 0.0 {
        return 0;
    }
    (dx / step_px).trunc() as i32 - done
}

/// Arrow-key output for `delta` cursor steps (positive = right).
pub fn plan_cursor_steps(delta: i32) -> Vec<Output> {
    match delta.signum() {
        -1 => vec![Output::Vk {
            vk: VK_LEFT,
            count: delta.unsigned_abs(),
        }],
        1 => vec![Output::Vk {
            vk: VK_RIGHT,
            count: delta.unsigned_abs(),
        }],
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{builtin, Layout};

    fn layout(id: &str) -> Layout {
        builtin()
            .into_iter()
            .find(|layout| layout.identifier == id)
            .expect("builtin layout exists")
    }

    /// Key whose main text label is `label` (or whose label text matches).
    fn key_with_label(layout: &Layout, label: &str) -> Key {
        use crate::layout::Label;
        layout
            .interface
            .keys
            .iter()
            .find_map(|entry| {
                let Key::Custom(custom) = &entry.key else {
                    return None;
                };
                let matches = match &custom.design.label {
                    Label::Text { text } => text == label,
                    Label::MainAndDirections { main, .. } => main == label,
                    Label::SystemImage { system_image } => system_image == label,
                    Label::None => false,
                };
                matches.then(|| entry.key.clone())
            })
            .expect("key with label exists")
    }

    #[test]
    fn classify_layout_keys() {
        let lower = layout("gboard_en_lower");
        assert!(matches!(
            classify(&key_with_label(&lower, "shift")),
            Kind::Actions { start, repeat } if start.len() == 1 && repeat.is_empty()
        ));
        assert!(matches!(
            classify(&key_with_label(&lower, "delete.left")),
            Kind::Actions { start, repeat } if start.is_empty() && repeat.len() == 1
        ));
        assert!(matches!(
            classify(&key_with_label(&lower, "English")),
            Kind::CursorBar
        ));
        assert!(matches!(classify(&key_with_label(&lower, "q")), Kind::None));

        let upper = layout("gboard_en_upper");
        assert!(matches!(
            classify(&key_with_label(&upper, "Q")),
            Kind::Variations(list) if list.len() == 1
        ));
        assert!(matches!(
            classify(&key_with_label(&upper, ",")),
            Kind::Variations(list) if list.len() == 4
        ));
        assert!(matches!(
            classify(&key_with_label(&upper, ".")),
            Kind::Variations(list) if list.len() == 5
        ));
    }

    #[test]
    fn flick_keys_have_no_long_press() {
        let ja = layout("gboard_ja_flick");
        for entry in &ja.interface.keys {
            let kind = classify(&entry.key);
            if let Key::Custom(custom) = &entry.key {
                let has_flick = custom
                    .variations
                    .iter()
                    .any(|variation| matches!(variation, Variation::Flick { .. }));
                if has_flick {
                    assert!(matches!(kind, Kind::None));
                }
            }
        }
    }

    #[test]
    fn keys_without_long_press_get_no_deadline() {
        let hold = Hold::new(&Kind::None, 1000, LONGPRESS_START_MS);
        assert_eq!(hold.due, None);
        assert_eq!(
            Hold::new(&Kind::CursorBar, 1000, LONGPRESS_START_MS).due,
            Some(1000 + LONGPRESS_START_MS)
        );
    }

    #[test]
    fn start_time_is_configurable() {
        let hold = Hold::new(&Kind::CursorBar, 1000, 650);
        assert_eq!(hold.due, Some(1650));
    }

    const REPEAT: [Action; 1] = [Action::Delete { count: 1 }];

    fn repeat_kind() -> Kind<'static> {
        Kind::Actions {
            start: &[],
            repeat: &REPEAT,
        }
    }

    #[test]
    fn start_timer_not_due_does_nothing() {
        let kind = repeat_kind();
        let mut hold = Hold::new(&kind, 0, LONGPRESS_START_MS);
        let fire = on_due(&mut hold, &kind, FlickDir::Center, LONGPRESS_START_MS - 1);
        assert_eq!(fire, Fire::Nothing);
        assert!(!hold.fired);
        assert_eq!(hold.due, Some(LONGPRESS_START_MS));
    }

    #[test]
    fn repeat_key_runs_at_start_then_every_interval() {
        let kind = repeat_kind();
        let mut hold = Hold::new(&kind, 0, LONGPRESS_START_MS);

        let first = on_due(&mut hold, &kind, FlickDir::Center, LONGPRESS_START_MS);
        assert_eq!(
            first,
            Fire::Run {
                start: false,
                repeat: true
            }
        );
        assert!(hold.fired);
        assert_eq!(hold.due, Some(LONGPRESS_START_MS + LONGPRESS_REPEAT_MS));

        let now = LONGPRESS_START_MS + LONGPRESS_REPEAT_MS;
        let second = on_due(&mut hold, &kind, FlickDir::Center, now);
        assert_eq!(
            second,
            Fire::Run {
                start: false,
                repeat: true
            }
        );
        assert_eq!(hold.due, Some(now + LONGPRESS_REPEAT_MS));
    }

    #[test]
    fn start_only_key_fires_once_and_stops_the_timer() {
        let start = [Action::Input {
            text: "x".to_string(),
        }];
        let kind = Kind::Actions {
            start: &start,
            repeat: &[],
        };
        let mut hold = Hold::new(&kind, 0, LONGPRESS_START_MS);
        let fire = on_due(&mut hold, &kind, FlickDir::Center, LONGPRESS_START_MS);
        assert_eq!(
            fire,
            Fire::Run {
                start: true,
                repeat: false
            }
        );
        assert!(hold.fired);
        assert_eq!(hold.due, None);
    }

    #[test]
    fn flicked_key_ignores_the_long_press() {
        let kind = repeat_kind();
        let mut hold = Hold::new(&kind, 0, LONGPRESS_START_MS);
        let fire = on_due(&mut hold, &kind, FlickDir::Right, LONGPRESS_START_MS);
        assert_eq!(fire, Fire::Nothing);
        assert!(!hold.fired);
        assert_eq!(hold.due, None);
        assert_eq!(on_release(&hold, &kind), Release::Press);
    }

    #[test]
    fn release_after_fire_does_not_press() {
        let kind = repeat_kind();
        let mut hold = Hold::new(&kind, 0, LONGPRESS_START_MS);
        assert_eq!(on_release(&hold, &kind), Release::Press);
        on_due(&mut hold, &kind, FlickDir::Center, LONGPRESS_START_MS);
        assert_eq!(on_release(&hold, &kind), Release::Nothing);
    }

    #[test]
    fn variation_release_selects_the_chosen_one() {
        let upper = layout("gboard_en_upper");
        let key = key_with_label(&upper, ",");
        let kind = classify(&key);
        let mut hold = Hold::new(&kind, 0, LONGPRESS_START_MS);
        assert_eq!(on_release(&hold, &kind), Release::Press);

        let fire = on_due(&mut hold, &kind, FlickDir::Center, LONGPRESS_START_MS);
        assert_eq!(fire, Fire::ShowVariations);
        assert_eq!(hold.due, None);
        assert_eq!(on_release(&hold, &kind), Release::Variation(0));

        hold.selected = 2;
        assert_eq!(on_release(&hold, &kind), Release::Variation(2));
        hold.selected = 99;
        assert_eq!(on_release(&hold, &kind), Release::Nothing);
    }

    #[test]
    fn cursor_bar_fires_once_and_release_emits_nothing() {
        let kind = Kind::CursorBar;
        let mut hold = Hold::new(&kind, 0, LONGPRESS_START_MS);
        hold.cursor_steps = 5;
        let fire = on_due(&mut hold, &kind, FlickDir::Center, LONGPRESS_START_MS);
        assert_eq!(fire, Fire::StartCursorBar);
        assert_eq!(hold.cursor_steps, 0);
        assert_eq!(hold.due, None);
        assert_eq!(on_release(&hold, &kind), Release::Nothing);
    }

    #[test]
    fn due_comparison_wraps() {
        assert!(is_due(10, 10));
        assert!(!is_due(9, 10));
        assert!(is_due(5, u32::MAX - 5));
        assert!(!is_due(u32::MAX - 5, 5));
    }

    #[test]
    fn next_delay_picks_the_earliest_deadline() {
        assert_eq!(next_delay([].into_iter(), 0), None);
        assert_eq!(next_delay([500, 200, 300].into_iter(), 100), Some(100));
        // Already overdue deadlines clamp to zero.
        assert_eq!(next_delay([50].into_iter(), 100), Some(0));
        // Wrapping tick.
        assert_eq!(next_delay([20].into_iter(), u32::MAX - 9), Some(30));
    }

    #[test]
    fn shift_key_long_press_moves_to_caps() {
        let lower = layout("gboard_en_lower");
        let kind_key = key_with_label(&lower, "shift");
        let kind = classify(&kind_key);
        assert_eq!(
            plan_run(&kind, "en_US", true, false),
            vec![Output::SwitchTab("gboard_en_caps".to_string())]
        );
        assert!(plan_run(&kind, "en_US", false, true).is_empty());
    }

    #[test]
    fn delete_and_arrow_repeat_outputs() {
        let lower = layout("gboard_en_lower");
        let delete_key = key_with_label(&lower, "delete.left");
        let delete = classify(&delete_key);
        assert_eq!(
            plan_run(&delete, "en_US", false, true),
            vec![Output::Vk { vk: 0x08, count: 1 }]
        );
        let left_key = key_with_label(&lower, "arrowtriangle.left.fill");
        let left = classify(&left_key);
        assert_eq!(
            plan_run(&left, "en_US", false, true),
            vec![Output::Vk { vk: 0x25, count: 1 }]
        );
        assert!(plan_run(&Kind::None, "en_US", true, true).is_empty());
    }

    #[test]
    fn variation_outputs_include_tab_switch() {
        let upper = layout("gboard_en_upper");
        let key = key_with_label(&upper, "Q");
        let Kind::Variations(list) = classify(&key) else {
            panic!("Q has a long-press variation");
        };
        assert_eq!(
            variation_outputs(list[0], "en_US"),
            vec![
                Output::Unicode("1".to_string()),
                Output::SwitchTab("gboard_en_lower".to_string())
            ]
        );
    }

    const CELL: RectF = RectF {
        x: 100.0,
        y: 100.0,
        w: 40.0,
        h: 60.0,
    };

    #[test]
    fn popup_grows_right_when_it_fits() {
        let popup = popup_layout(CELL, 4, 360.0, 288.0);
        assert_eq!(popup.pitch, 40.0);
        assert_eq!(popup.boxes.len(), 4);
        assert_eq!(popup.boxes[0].x, 100.0);
        assert_eq!(popup.boxes[3].x, 220.0);
        assert_eq!(popup.boxes[0].y, 40.0);
    }

    #[test]
    fn popup_grows_left_near_the_right_edge() {
        let cell = RectF { x: 300.0, ..CELL };
        let popup = popup_layout(cell, 5, 360.0, 288.0);
        assert_eq!(popup.pitch, -40.0);
        assert_eq!(popup.boxes[0].x, 300.0);
        assert_eq!(popup.boxes[4].x, 140.0);
    }

    #[test]
    fn popup_is_shifted_when_neither_side_fits() {
        let cell = RectF { x: 100.0, ..CELL };
        let popup = popup_layout(cell, 5, 220.0, 288.0);
        assert_eq!(popup.pitch, 40.0);
        assert_eq!(popup.boxes[0].x, 20.0);
        assert_eq!(popup.boxes[4].x + popup.boxes[4].w, 220.0);
    }

    #[test]
    fn popup_stays_inside_the_client_area() {
        let top_row = RectF { y: 28.0, ..CELL };
        for client_w in [120.0, 220.0, 360.0] {
            for x in [0.0, 100.0, 300.0, 330.0] {
                if x + CELL.w > client_w {
                    // Not a cell that can exist in this client area.
                    continue;
                }
                let cell = RectF { x, ..top_row };
                let popup = popup_layout(cell, 5, client_w, 288.0);
                for rect in &popup.boxes {
                    assert!(rect.x >= -1e-3 && rect.x + rect.w <= client_w + 1e-3);
                    assert!(rect.y >= 0.0 && rect.y + rect.h <= 288.0);
                }
            }
        }
    }

    #[test]
    fn variation_index_follows_the_pointer() {
        // Row grows right: moving right selects later boxes.
        assert_eq!(variation_index(0.0, 40.0, 4), 0);
        assert_eq!(variation_index(39.0, 40.0, 4), 0);
        assert_eq!(variation_index(41.0, 40.0, 4), 1);
        assert_eq!(variation_index(125.0, 40.0, 4), 3);
        assert_eq!(variation_index(999.0, 40.0, 4), 3);
        assert_eq!(variation_index(-50.0, 40.0, 4), 0);
        // Row grows left: moving left selects later boxes.
        assert_eq!(variation_index(10.0, -40.0, 4), 0);
        assert_eq!(variation_index(-1.0, -40.0, 4), 1);
        assert_eq!(variation_index(-41.0, -40.0, 4), 2);
        assert_eq!(variation_index(-999.0, -40.0, 4), 3);
        // Degenerate input.
        assert_eq!(variation_index(10.0, 0.0, 4), 0);
        assert_eq!(variation_index(10.0, 40.0, 0), 0);
    }

    #[test]
    fn cursor_steps_count_each_step_once() {
        let step = 40.0;
        assert_eq!(cursor_steps_delta(39.0, step, 0), 0);
        assert_eq!(cursor_steps_delta(41.0, step, 0), 1);
        assert_eq!(cursor_steps_delta(85.0, step, 1), 1);
        assert_eq!(cursor_steps_delta(85.0, step, 2), 0);
        assert_eq!(cursor_steps_delta(-85.0, step, 0), -2);
        // Coming back toward the start undoes steps.
        assert_eq!(cursor_steps_delta(0.0, step, 2), -2);
        assert_eq!(cursor_steps_delta(10.0, 0.0, 0), 0);
    }

    #[test]
    fn cursor_steps_become_arrow_keys() {
        assert_eq!(
            plan_cursor_steps(2),
            vec![Output::Vk { vk: 0x27, count: 2 }]
        );
        assert_eq!(
            plan_cursor_steps(-3),
            vec![Output::Vk { vk: 0x25, count: 3 }]
        );
        assert!(plan_cursor_steps(0).is_empty());
    }
}
