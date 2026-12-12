//! azooKey custard JSON model plus pure geometry helpers.
//!
//! Note that custard's `row_count` is the number of *horizontal* units
//! (the x axis) and `column_count` is the number of *vertical* units
//! (the y axis). The names are inverted compared to the usual meaning.

// Some deserialized fields mirror the custard JSON schema without being read.
#![allow(dead_code)]

use serde::Deserialize;

/// A parsed layout definition.
#[derive(Debug, Clone, Deserialize)]
pub struct Layout {
    /// Built-in layouts carry an identifier in the file; otherwise it is
    /// filled in from the file name by [`builtin`].
    #[serde(default)]
    pub identifier: String,
    #[serde(default)]
    pub language: String,
    #[serde(default)]
    pub metadata: Metadata,
    pub interface: Interface,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Metadata {
    #[serde(default)]
    pub display_name: Option<String>,
    #[serde(default)]
    pub custard_version: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Interface {
    pub key_layout: KeyLayout,
    #[serde(default)]
    pub keys: Vec<KeyEntry>,
}

/// Grid description. `row_count` spans x, `column_count` spans y.
#[derive(Debug, Clone, Deserialize)]
pub struct KeyLayout {
    #[serde(rename = "type", default)]
    pub kind: String,
    pub row_count: u32,
    pub column_count: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum KeyType {
    #[default]
    Custom,
    System,
    #[serde(other)]
    Unknown,
}

/// One key cell in the grid.
#[derive(Debug, Clone, Deserialize)]
pub struct KeyEntry {
    #[serde(default)]
    pub specifier_type: String,
    #[serde(default)]
    pub key_type: KeyType,
    pub key: Key,
    #[serde(default)]
    pub specifier: Specifier,
}

/// Cell position in grid units. Fractional values are allowed.
#[derive(Debug, Clone, Copy, PartialEq, Default, Deserialize)]
pub struct Specifier {
    #[serde(default)]
    pub x: f32,
    #[serde(default)]
    pub y: f32,
    #[serde(default)]
    pub width: f32,
    #[serde(default)]
    pub height: f32,
}

/// Either a `custom` key or a `system` key. The variants are discriminated
/// by the presence of a `type` tag, which only system keys have.
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum Key {
    System(SystemKey),
    Custom(CustomKey),
}

/// System keys. Unknown kinds deserialize to [`SystemKey::Unknown`] so that a
/// single unrecognized key never fails the whole file.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SystemKey {
    Enter,
    NextCandidate,
    FlickKogaki,
    FlickKutoten,
    #[serde(other)]
    Unknown,
}

/// A `custom` key body.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct CustomKey {
    #[serde(default)]
    pub design: Design,
    #[serde(default)]
    pub press_actions: Vec<Action>,
    #[serde(default)]
    pub longpress_actions: LongPressActions,
    #[serde(default)]
    pub variations: Vec<Variation>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Design {
    #[serde(default)]
    pub label: Label,
    #[serde(default)]
    pub color: KeyColor,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum KeyColor {
    #[default]
    Normal,
    Special,
    Selected,
    #[serde(other)]
    Unknown,
}

/// Key label. Variants are distinguished by their shape, not by `type`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(untagged)]
pub enum Label {
    Text {
        text: String,
    },
    SystemImage {
        system_image: String,
    },
    MainAndDirections {
        main: String,
        #[serde(default)]
        directions: Directions,
    },
    #[default]
    None,
}

/// Small labels shown around the main one.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Directions {
    #[serde(default)]
    pub top: Option<String>,
    #[serde(default)]
    pub left: Option<String>,
    #[serde(default)]
    pub right: Option<String>,
    #[serde(default)]
    pub bottom: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    Left,
    Top,
    Right,
    Bottom,
    #[serde(other)]
    Unknown,
}

/// One entry of a key's `variations` array.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type")]
pub enum Variation {
    #[serde(rename = "flick_variation")]
    Flick {
        #[serde(default)]
        direction: Option<Direction>,
        key: CustomKey,
    },
    #[serde(rename = "longpress_variation")]
    LongPress { key: CustomKey },
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct LongPressActions {
    #[serde(default)]
    pub start: Vec<Action>,
    #[serde(default)]
    pub repeat: Vec<Action>,
    /// Usually `"normal"`; kept as a string to tolerate other spellings.
    #[serde(default)]
    pub duration: String,
}

/// Press / long-press actions. Unknown action types are preserved as
/// [`Action::Unknown`] instead of failing the parse.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Action {
    Input {
        text: String,
    },
    Delete {
        #[serde(default)]
        count: i32,
    },
    MoveCursor {
        #[serde(default)]
        count: i32,
    },
    MoveTab {
        #[serde(default)]
        tab_type: String,
        #[serde(default)]
        identifier: String,
    },
    ToggleCursorBar,
    #[serde(other)]
    Unknown,
}

/// The ten layouts compiled into the binary, in UI order.
const BUILTIN_JSON: [(&str, &str); 10] = [
    (
        "gboard_en_caps",
        include_str!("../layouts/gboard_en_caps.json"),
    ),
    (
        "gboard_en_lower",
        include_str!("../layouts/gboard_en_lower.json"),
    ),
    (
        "gboard_en_numpad",
        include_str!("../layouts/gboard_en_numpad.json"),
    ),
    (
        "gboard_en_symbols1",
        include_str!("../layouts/gboard_en_symbols1.json"),
    ),
    (
        "gboard_en_symbols2",
        include_str!("../layouts/gboard_en_symbols2.json"),
    ),
    (
        "gboard_en_upper",
        include_str!("../layouts/gboard_en_upper.json"),
    ),
    (
        "gboard_ja_flick",
        include_str!("../layouts/gboard_ja_flick.json"),
    ),
    (
        "gboard_ja_numpad",
        include_str!("../layouts/gboard_ja_numpad.json"),
    ),
    (
        "gboard_ja_symbols1",
        include_str!("../layouts/gboard_ja_symbols1.json"),
    ),
    (
        "gboard_ja_symbols2",
        include_str!("../layouts/gboard_ja_symbols2.json"),
    ),
];

/// Parses every embedded layout, filling in the identifier from the file
/// name when the JSON omits it.
pub fn builtin() -> Vec<Layout> {
    BUILTIN_JSON
        .iter()
        .map(|(name, json)| {
            let mut layout: Layout = serde_json::from_str(json).expect("builtin layout");
            if layout.identifier.is_empty() {
                layout.identifier = (*name).to_string();
            }
            layout
        })
        .collect()
}

/// Maps a `move_tab` target to a file identifier.
///
/// `tab_type == "custom"` points at the given identifier directly. System
/// tabs are rewritten to the bundled Gboard-style layouts; tabs without a
/// bundled equivalent (`emoji_tab`, ...) return `None`.
pub fn resolve_tab<'a>(tab_type: &'a str, identifier: &'a str) -> Option<&'a str> {
    match tab_type {
        "custom" => Some(identifier),
        "system" => match identifier {
            "flick_numbersymbols" => Some("gboard_ja_symbols1"),
            "qwerty_numbers" => Some("gboard_en_symbols1"),
            "user_japanese" => Some("gboard_ja_flick"),
            "user_english" => Some("gboard_en_lower"),
            _ => None,
        },
        _ => None,
    }
}

/// Axis-aligned rectangle in device-independent pixels.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RectF {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// Size of one grid unit: `row_count` spans the width, `column_count` the
/// height.
pub fn unit_size(layout: &Layout, client_w: f32, client_h: f32) -> (f32, f32) {
    let key_layout = &layout.interface.key_layout;
    let unit_w = if key_layout.row_count == 0 {
        0.0
    } else {
        client_w / key_layout.row_count as f32
    };
    let unit_h = if key_layout.column_count == 0 {
        0.0
    } else {
        client_h / key_layout.column_count as f32
    };
    (unit_w, unit_h)
}

/// Full-cell rectangle of the key at `index`. Out-of-range indices yield a
/// zero rect.
pub fn key_rect(layout: &Layout, index: usize, client_w: f32, client_h: f32) -> RectF {
    match layout.interface.keys.get(index) {
        Some(entry) => specifier_rect(&entry.specifier, layout, client_w, client_h),
        None => RectF::default(),
    }
}

fn specifier_rect(specifier: &Specifier, layout: &Layout, client_w: f32, client_h: f32) -> RectF {
    let (unit_w, unit_h) = unit_size(layout, client_w, client_h);
    RectF {
        x: specifier.x * unit_w,
        y: specifier.y * unit_h,
        w: specifier.width * unit_w,
        h: specifier.height * unit_h,
    }
}

/// Shrinks a rect for drawing. `gap_ratio` is the fraction of the rect's
/// dimension used for the gap, split evenly between both sides.
pub fn inset(rect: RectF, gap_ratio: f32) -> RectF {
    let gx = rect.w * gap_ratio * 0.5;
    let gy = rect.h * gap_ratio * 0.5;
    RectF {
        x: rect.x + gx,
        y: rect.y + gy,
        w: (rect.w - 2.0 * gx).max(0.0),
        h: (rect.h - 2.0 * gy).max(0.0),
    }
}

/// Smallest `(dx, dy)` that moves `bounds` fully inside a client area of
/// `client_w` x `client_h`. When `bounds` is larger than the area on an axis,
/// its left/top edge is aligned with the area instead.
pub fn shift_into(bounds: RectF, client_w: f32, client_h: f32) -> (f32, f32) {
    fn axis(pos: f32, size: f32, limit: f32) -> f32 {
        let mut shift = 0.0;
        if pos + size > limit {
            shift = limit - (pos + size);
        }
        if pos + shift < 0.0 {
            shift = -pos;
        }
        shift
    }
    (
        axis(bounds.x, bounds.w, client_w),
        axis(bounds.y, bounds.h, client_h),
    )
}

/// Smallest rectangle containing both `a` and `b`.
pub fn union(a: RectF, b: RectF) -> RectF {
    let left = a.x.min(b.x);
    let top = a.y.min(b.y);
    let right = (a.x + a.w).max(b.x + b.w);
    let bottom = (a.y + a.h).max(b.y + b.h);
    RectF {
        x: left,
        y: top,
        w: right - left,
        h: bottom - top,
    }
}

/// Whether `(x, y)` lies inside `rect` (left/top inclusive, right/bottom
/// exclusive).
pub fn contains(rect: RectF, x: f32, y: f32) -> bool {
    x >= rect.x && x < rect.x + rect.w && y >= rect.y && y < rect.y + rect.h
}

/// Hit-tests the full cell of every key (no drawing gap) and returns the
/// first matching key index.
pub fn hit_test(layout: &Layout, x: f32, y: f32, client_w: f32, client_h: f32) -> Option<usize> {
    layout
        .interface
        .keys
        .iter()
        .enumerate()
        .find_map(|(index, entry)| {
            let rect = specifier_rect(&entry.specifier, layout, client_w, client_h);
            contains(rect, x, y).then_some(index)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    const IDS: [&str; 10] = [
        "gboard_en_caps",
        "gboard_en_lower",
        "gboard_en_numpad",
        "gboard_en_symbols1",
        "gboard_en_symbols2",
        "gboard_en_upper",
        "gboard_ja_flick",
        "gboard_ja_numpad",
        "gboard_ja_symbols1",
        "gboard_ja_symbols2",
    ];

    fn layout_by_id(identifier: &str) -> Layout {
        builtin()
            .into_iter()
            .find(|layout| layout.identifier == identifier)
            .expect("builtin layout exists")
    }

    #[test]
    fn all_builtin_layouts_parse() {
        let layouts = builtin();
        assert_eq!(layouts.len(), IDS.len());
        for (layout, expected) in layouts.iter().zip(IDS) {
            assert_eq!(layout.identifier, expected);
            assert!(!layout.language.is_empty());
            assert!(!layout.interface.keys.is_empty());
            assert_eq!(layout.interface.key_layout.kind, "grid_fit");
        }
    }

    #[test]
    fn builtin_identifiers_match_layout_files() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("layouts");
        let mut files = Vec::new();
        for entry in std::fs::read_dir(&dir).expect("layouts directory") {
            let path = entry.expect("layouts dir entry").path();
            if path.extension().and_then(|ext| ext.to_str()) == Some("json") {
                files.push(
                    path.file_stem()
                        .and_then(|stem| stem.to_str())
                        .expect("utf-8 file stem")
                        .to_string(),
                );
            }
        }
        files.sort();

        let mut identifiers: Vec<String> = builtin()
            .into_iter()
            .map(|layout| layout.identifier)
            .collect();
        identifiers.sort();

        assert_eq!(identifiers, files);
    }

    #[test]
    fn every_key_fits_inside_the_grid() {
        for layout in builtin() {
            let key_layout = &layout.interface.key_layout;
            for (index, entry) in layout.interface.keys.iter().enumerate() {
                let spec = &entry.specifier;
                assert!(
                    spec.width > 0.0 && spec.height > 0.0,
                    "{} key {index} has an empty cell",
                    layout.identifier
                );
                assert!(
                    spec.x >= 0.0 && spec.y >= 0.0,
                    "{} key {index} starts outside the grid",
                    layout.identifier
                );
                assert!(
                    spec.x + spec.width <= key_layout.row_count as f32,
                    "{} key {index} overflows horizontally",
                    layout.identifier
                );
                assert!(
                    spec.y + spec.height <= key_layout.column_count as f32,
                    "{} key {index} overflows vertically",
                    layout.identifier
                );
            }
        }
    }

    #[test]
    fn numpads_cover_the_whole_grid_without_overlap() {
        for identifier in ["gboard_ja_numpad", "gboard_en_numpad"] {
            let layout = layout_by_id(identifier);
            let key_layout = &layout.interface.key_layout;
            let (client_w, client_h) = (340.0, 160.0);
            for cell_y in 0..key_layout.column_count {
                for cell_x in 0..key_layout.row_count {
                    let x = (cell_x as f32 + 0.5) * client_w / key_layout.row_count as f32;
                    let y = (cell_y as f32 + 0.5) * client_h / key_layout.column_count as f32;
                    let mut hits = 0usize;
                    for (index, entry) in layout.interface.keys.iter().enumerate() {
                        let rect = specifier_rect(&entry.specifier, &layout, client_w, client_h);
                        if contains(rect, x, y) {
                            hits += 1;
                            assert!(
                                hit_test(&layout, x, y, client_w, client_h) == Some(index),
                                "{identifier} cell ({cell_x}, {cell_y}) hit-test mismatch"
                            );
                        }
                    }
                    assert_eq!(
                        hits, 1,
                        "{identifier} cell ({cell_x}, {cell_y}) is not covered exactly once"
                    );
                }
            }
        }
    }

    #[test]
    fn resolve_tab_cases() {
        assert_eq!(
            resolve_tab("custom", "gboard_ja_flick"),
            Some("gboard_ja_flick")
        );
        assert_eq!(
            resolve_tab("system", "flick_numbersymbols"),
            Some("gboard_ja_symbols1")
        );
        assert_eq!(
            resolve_tab("system", "qwerty_numbers"),
            Some("gboard_en_symbols1")
        );
        assert_eq!(
            resolve_tab("system", "user_japanese"),
            Some("gboard_ja_flick")
        );
        assert_eq!(
            resolve_tab("system", "user_english"),
            Some("gboard_en_lower")
        );
        assert_eq!(resolve_tab("system", "emoji_tab"), None);
        assert_eq!(resolve_tab("system", "unknown_tab"), None);
        assert_eq!(resolve_tab("bogus", "gboard_ja_flick"), None);
    }

    #[test]
    fn ja_flick_has_ka_key_with_four_flicks() {
        let layout = layout_by_id("gboard_ja_flick");
        let ka = layout
            .interface
            .keys
            .iter()
            .find_map(|entry| {
                let Key::Custom(custom) = &entry.key else {
                    return None;
                };
                let types_ka = custom.press_actions.len() == 1
                    && matches!(&custom.press_actions[0], Action::Input { text } if text == "か");
                types_ka.then_some(custom)
            })
            .expect("gboard_ja_flick contains a key that inputs か");

        let mut directions = Vec::new();
        for variation in &ka.variations {
            let Variation::Flick { direction, key } = variation else {
                panic!("the か key only has flick variations");
            };
            let direction = direction.expect("flick variation has a direction");
            assert!(
                matches!(key.press_actions.first(), Some(Action::Input { .. })),
                "flick variation has a single input action"
            );
            directions.push(direction);
        }
        directions.sort_by_key(|direction| format!("{direction:?}"));
        assert_eq!(
            directions,
            vec![
                Direction::Bottom,
                Direction::Left,
                Direction::Right,
                Direction::Top,
            ]
        );
    }

    #[test]
    fn unknown_action_types_deserialize_to_unknown() {
        let action: Action =
            serde_json::from_str(r#"{"type":"teleport"}"#).expect("unknown action parses");
        assert_eq!(action, Action::Unknown);

        let key: CustomKey = serde_json::from_str(
            r#"{"press_actions":[{"type":"teleport","amount":3}],"design":{"label":{"text":"x"}}}"#,
        )
        .expect("custom key with unknown action parses");
        assert_eq!(key.press_actions, vec![Action::Unknown]);
    }

    #[test]
    fn unknown_system_keys_deserialize_to_unknown() {
        let key: SystemKey =
            serde_json::from_str(r#"{"type":"warp_drive"}"#).expect("unknown system key parses");
        assert_eq!(key, SystemKey::Unknown);

        let entry: KeyEntry = serde_json::from_str(
            r#"{"specifier_type":"grid_fit","key_type":"system","key":{"type":"warp_drive"},
                "specifier":{"x":0,"y":0,"width":1,"height":1}}"#,
        )
        .expect("key entry with unknown system key parses");
        assert!(matches!(entry.key, Key::System(SystemKey::Unknown)));
    }

    #[test]
    fn custom_tab_targets_exist() {
        let ids: Vec<String> = builtin()
            .into_iter()
            .map(|layout| layout.identifier)
            .collect();
        for layout in builtin() {
            for entry in &layout.interface.keys {
                let Key::Custom(custom) = &entry.key else {
                    continue;
                };
                let actions = custom
                    .press_actions
                    .iter()
                    .chain(custom.longpress_actions.start.iter())
                    .chain(custom.longpress_actions.repeat.iter());
                for action in actions {
                    let Action::MoveTab {
                        tab_type,
                        identifier,
                    } = action
                    else {
                        continue;
                    };
                    if let Some(target) = resolve_tab(tab_type, identifier) {
                        assert!(
                            ids.iter().any(|id| id == target),
                            "{} points at missing tab {target}",
                            layout.identifier
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn hit_test_at_key_centers() {
        let (client_w, client_h) = (1000.0, 400.0);
        for layout in builtin() {
            for index in 0..layout.interface.keys.len() {
                let rect = key_rect(&layout, index, client_w, client_h);
                let x = rect.x + rect.w * 0.5;
                let y = rect.y + rect.h * 0.5;
                let hit = hit_test(&layout, x, y, client_w, client_h)
                    .expect("center of a key should hit a key");
                let hit_rect = key_rect(&layout, hit, client_w, client_h);
                assert!(
                    contains(hit_rect, x, y),
                    "{} key {index} hit key {hit} outside its cell",
                    layout.identifier
                );
                assert_eq!(
                    hit, index,
                    "{} key {index} center hit key {hit} instead",
                    layout.identifier
                );
            }
        }
    }

    #[test]
    fn key_rect_uses_inverted_grid_axes() {
        let layout = layout_by_id("gboard_ja_flick");
        // row_count = 10 (x), column_count = 4 (y).
        let rect = key_rect(&layout, 0, 1000.0, 400.0);
        let spec = layout.interface.keys[0].specifier;
        assert_eq!(rect.w, spec.width * 100.0);
        assert_eq!(rect.h, spec.height * 100.0);
        assert_eq!(rect.x, spec.x * 100.0);
        assert_eq!(rect.y, spec.y * 100.0);
    }

    #[test]
    fn inset_shrinks_both_sides() {
        let rect = RectF {
            x: 10.0,
            y: 20.0,
            w: 100.0,
            h: 200.0,
        };
        let inner = inset(rect, 0.03);
        assert_eq!(inner.x, 11.5);
        assert_eq!(inner.y, 23.0);
        assert_eq!(inner.w, 97.0);
        assert_eq!(inner.h, 194.0);
    }

    #[test]
    fn shift_into_moves_overflowing_bounds_back() {
        let rect = |x, y, w, h| RectF { x, y, w, h };
        assert_eq!(
            shift_into(rect(10.0, 10.0, 50.0, 50.0), 100.0, 100.0),
            (0.0, 0.0)
        );
        assert_eq!(
            shift_into(rect(-20.0, 10.0, 50.0, 50.0), 100.0, 100.0),
            (20.0, 0.0)
        );
        assert_eq!(
            shift_into(rect(70.0, 10.0, 50.0, 50.0), 100.0, 100.0),
            (-20.0, 0.0)
        );
        assert_eq!(
            shift_into(rect(10.0, 80.0, 50.0, 50.0), 100.0, 100.0),
            (0.0, -30.0)
        );
        assert_eq!(
            shift_into(rect(10.0, -5.0, 50.0, 50.0), 100.0, 100.0),
            (0.0, 5.0)
        );
        // Larger than the area: align to the left/top edge.
        assert_eq!(
            shift_into(rect(30.0, 10.0, 150.0, 50.0), 100.0, 100.0),
            (-30.0, 0.0)
        );
    }

    #[test]
    fn union_covers_both_rects() {
        let a = RectF {
            x: 10.0,
            y: 10.0,
            w: 10.0,
            h: 10.0,
        };
        let b = RectF {
            x: 0.0,
            y: 15.0,
            w: 5.0,
            h: 30.0,
        };
        assert_eq!(
            union(a, b),
            RectF {
                x: 0.0,
                y: 10.0,
                w: 20.0,
                h: 35.0
            }
        );
    }

    #[test]
    fn hit_test_outside_returns_none() {
        let layout = layout_by_id("gboard_ja_flick");
        assert_eq!(hit_test(&layout, -1.0, -1.0, 1000.0, 400.0), None);
        assert_eq!(hit_test(&layout, 1000.0, 400.0, 1000.0, 400.0), None);
    }
}
