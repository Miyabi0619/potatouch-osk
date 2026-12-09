# -*- coding: utf-8 -*-
"""Generate azooKey custard keyboard-layout JSON files for the symbol pages.

Writes six minified JSON files into the repository root (the parent
directory of this script's directory):

    gboard_ja_symbols1.json  gboard_ja_symbols2.json
    gboard_en_symbols1.json  gboard_en_symbols2.json
    gboard_ja_numpad.json    gboard_en_numpad.json

The symbol pages use grid_fit with 20 horizontal units and 4 rows.
Every row is validated: the widths must add up to 20 and the keys must
be contiguous from x=0 to x=20 (so they never overlap).

The numpad pages use grid_fit with 34 horizontal units and 16 vertical
units, and keys may span several units in both directions.  The whole
34x16 grid is validated: every cell must be covered exactly once (no
gaps, no overlaps, nothing out of bounds).

Stdlib only.  Run with:  python tools/gen_symbols.py
"""

import json
import os

ROW_COUNT = 20    # horizontal unit count
COLUMN_COUNT = 4  # number of rows

NUMPAD_ROW_COUNT = 34     # horizontal unit count
NUMPAD_COLUMN_COUNT = 16  # vertical unit count

REPO_ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))

EQ_LT = "=\\<"          # equals, backslash, less-than
PAGE2_TAB_LABEL = "?123"


# ---------------------------------------------------------------------------
# key builders
# ---------------------------------------------------------------------------

def _specifier(x, y, w, h=1):
    return {"x": x, "y": y, "width": w, "height": h}


def input_key(x, y, w, text, color="normal", label=None, height=1):
    """Custom key that inputs `text` (optionally with a different label)."""
    if label is None:
        label = text
    return {
        "specifier_type": "grid_fit",
        "key_type": "custom",
        "specifier": _specifier(x, y, w, height),
        "key": {
            "design": {"label": {"text": label}, "color": color},
            "press_actions": [{"type": "input", "text": text}],
            "longpress_actions": {"duration": "normal", "start": [], "repeat": []},
            "variations": [],
        },
    }


def tab_key(x, y, w, label, color, tab_id, height=1):
    """Custom key that switches to another custom tab."""
    return {
        "specifier_type": "grid_fit",
        "key_type": "custom",
        "specifier": _specifier(x, y, w, height),
        "key": {
            "design": {"label": {"text": label}, "color": color},
            "press_actions": [
                {"type": "move_tab", "tab_type": "custom", "identifier": tab_id}
            ],
            "longpress_actions": {"duration": "normal", "start": [], "repeat": []},
            "variations": [],
        },
    }


def backspace_key(x, y, w, height=1):
    return {
        "specifier_type": "grid_fit",
        "key_type": "custom",
        "specifier": _specifier(x, y, w, height),
        "key": {
            "design": {"label": {"system_image": "delete.left"}, "color": "special"},
            "press_actions": [{"type": "delete", "count": 1}],
            "longpress_actions": {
                "duration": "normal",
                "start": [],
                "repeat": [{"type": "delete", "count": 1}],
            },
            "variations": [],
        },
    }


def enter_key(x, y, w, height=1):
    return {
        "specifier_type": "grid_fit",
        "key_type": "system",
        "key": {"type": "enter"},
        "specifier": _specifier(x, y, w, height),
    }


# ---------------------------------------------------------------------------
# rows
# ---------------------------------------------------------------------------

def ten_symbol_row(y, symbols, color="normal"):
    assert len(symbols) == 10, (y, symbols)
    return [input_key(x, y, 2, s, color) for x, s in zip(range(0, 20, 2), symbols)]


def bottom_row(y, back_label, back_id, space_label, numpad_id,
               left_symbol=",", right_symbol="."):
    """Common bottom row of both pages.

    BACK | left symbol | 1234 | SPACE | right symbol | enter
    widths: 3 + 2 + 2 + 8 + 2 + 3 == 20
    """
    return [
        tab_key(0, y, 3, back_label, "special", back_id),
        input_key(3, y, 2, left_symbol, "special"),
        tab_key(5, y, 2, "1234", "normal", numpad_id),
        input_key(7, y, 8, " ", "normal", label=space_label),
        input_key(15, y, 2, right_symbol, "special"),
        enter_key(17, y, 3),
    ]


def page1_rows(page1_id, page2_id, back_label, back_id, space_label, numpad_id):
    row0 = ten_symbol_row(0, list("1234567890"))
    row1 = ten_symbol_row(1, ["@", "#", "¥", "%", "&", "-", "+", "(", ")", "/"])

    # row2: "<br>" style switch key + 7 symbol keys + backspace
    row2 = [tab_key(0, 2, 3, EQ_LT, "special", page2_id)]
    symbols = ["*", '"', "'", ":", ";", "!", "?"]
    row2 += [input_key(x, 2, 2, s) for x, s in zip(range(3, 17, 2), symbols)]
    row2.append(backspace_key(17, 2, 3))

    row3 = bottom_row(3, back_label, back_id, space_label, numpad_id, ",", ".")
    return [row0, row1, row2, row3]


def page2_rows(page1_id, page2_id, back_label, back_id, space_label, numpad_id):
    row0 = ten_symbol_row(0, ["~", "`", "|", "•", "√", "π", "÷", "×", "§", "Δ"])
    row1 = ten_symbol_row(1, ["£", "€", "$", "¢", "^", "°", "=", "{", "}", "\\"])

    # row2: back to page 1 + 7 symbol keys + backspace
    row2 = [tab_key(0, 2, 3, PAGE2_TAB_LABEL, "special", page1_id)]
    symbols = ["_", "©", "®", "™", "✓", "[", "]"]
    row2 += [input_key(x, 2, 2, s) for x, s in zip(range(3, 17, 2), symbols)]
    row2.append(backspace_key(17, 2, 3))

    row3 = bottom_row(3, back_label, back_id, space_label, numpad_id, "<", ">")
    return [row0, row1, row2, row3]


# ---------------------------------------------------------------------------
# numpad
# ---------------------------------------------------------------------------

def numpad_keys(back_label, back_id, symbols1_id):
    """Keys of the numeric pad, spanning the 34x16 grid.

    left column   x=0..5,   y=0..12   (3 units tall each)
    number block  x=5..29,  y=0..12   (8x4 per number)
    right column  x=29..34, y=0..12   (% / space / backspace, 4 tall)
    bottom row    y=12..16            (BACK , !?# 0 = . enter)
    """
    keys = [
        input_key(0, 0, 5, "+", "special", height=3),
        input_key(0, 3, 5, "-", "special", height=3),
        input_key(0, 6, 5, "*", "special", height=3),
        input_key(0, 9, 5, "/", "special", height=3),
    ]

    for i, symbol in enumerate("123456789"):
        keys.append(input_key(5 + (i % 3) * 8, (i // 3) * 4, 8, symbol, height=4))

    keys += [
        input_key(29, 0, 5, "%", "special", height=4),
        input_key(29, 4, 5, " ", "special", label="␣", height=4),
        backspace_key(29, 8, 5, height=4),
    ]

    keys += [
        tab_key(0, 12, 5, back_label, "special", back_id, height=4),
        input_key(5, 12, 3, ",", "special", height=4),
        tab_key(8, 12, 5, "!?#", "normal", symbols1_id, height=4),
        input_key(13, 12, 8, "0", height=4),
        input_key(21, 12, 5, "=", height=4),
        input_key(26, 12, 3, ".", "special", height=4),
        enter_key(29, 12, 5, height=4),
    ]
    return keys


# ---------------------------------------------------------------------------
# validation / output
# ---------------------------------------------------------------------------

def validate_rows(rows, name):
    assert len(rows) == COLUMN_COUNT, (name, len(rows))
    for y, row in enumerate(rows):
        total = 0
        cursor = 0
        for key in row:
            x = key["specifier"]["x"]
            w = key["specifier"]["width"]
            assert w > 0, (name, y, x, w)
            assert x == cursor, "row not contiguous / overlapping: %s y=%d x=%d expected %d" % (
                name, y, x, cursor)
            cursor = x + w
            total += w
        assert total == ROW_COUNT, "%s y=%d width sum %d != %d" % (name, y, total, ROW_COUNT)
        assert cursor == ROW_COUNT, "%s y=%d ends at %d" % (name, y, cursor)


def validate_numpad_keys(keys, name):
    """Every cell of the numpad grid must be covered exactly once."""
    coverage = [[0] * NUMPAD_ROW_COUNT for _ in range(NUMPAD_COLUMN_COUNT)]
    for key in keys:
        spec = key["specifier"]
        x, y, w, h = spec["x"], spec["y"], spec["width"], spec["height"]
        assert w > 0 and h > 0, (name, x, y, w, h)
        assert x >= 0 and x + w <= NUMPAD_ROW_COUNT, "%s x out of bounds: x=%d w=%d" % (
            name, x, w)
        assert y >= 0 and y + h <= NUMPAD_COLUMN_COUNT, "%s y out of bounds: y=%d h=%d" % (
            name, y, h)
        for yy in range(y, y + h):
            for xx in range(x, x + w):
                coverage[yy][xx] += 1

    for yy in range(NUMPAD_COLUMN_COUNT):
        for xx in range(NUMPAD_ROW_COUNT):
            count = coverage[yy][xx]
            assert count == 1, "%s cell (x=%d, y=%d) covered %d times" % (
                name, xx, yy, count)


def build_layout(identifier, language, display_name, rows):
    validate_rows(rows, identifier)
    keys = [key for row in rows for key in row]
    return {
        "identifier": identifier,
        "language": language,
        "input_style": "direct",
        "metadata": {"custard_version": "1.0", "display_name": display_name},
        "interface": {
            "key_layout": {
                "type": "grid_fit",
                "row_count": ROW_COUNT,
                "column_count": COLUMN_COUNT,
            },
            "keys": keys,
        },
    }


def build_numpad_layout(identifier, language, display_name, keys):
    validate_numpad_keys(keys, identifier)
    return {
        "identifier": identifier,
        "language": language,
        "input_style": "direct",
        "metadata": {"custard_version": "1.0", "display_name": display_name},
        "interface": {
            "key_layout": {
                "type": "grid_fit",
                "row_count": NUMPAD_ROW_COUNT,
                "column_count": NUMPAD_COLUMN_COUNT,
            },
            "keys": keys,
        },
    }


def write_layout(filename, layout):
    path = os.path.join(REPO_ROOT, "layouts", filename)
    data = json.dumps(layout, ensure_ascii=False, separators=(",", ":"))
    with open(path, "w", encoding="utf-8", newline="") as f:
        f.write(data)
    print("wrote %s" % filename)


VARIANTS = [
    {
        "symbols1": "gboard_ja_symbols1",
        "symbols2": "gboard_ja_symbols2",
        "numpad": "gboard_ja_numpad",
        "language": "ja_JP",
        "name1": "Gboard風 記号1 (あいう)",
        "name2": "Gboard風 記号2 (あいう)",
        "numpad_name": "Gboard風 テンキー (あいう)",
        "back_label": "あいう",
        "back_id": "gboard_ja_flick",
        "space_label": "日本語",
    },
    {
        "symbols1": "gboard_en_symbols1",
        "symbols2": "gboard_en_symbols2",
        "numpad": "gboard_en_numpad",
        "language": "en_US",
        "name1": "Gboard風 記号1 (ABC)",
        "name2": "Gboard風 記号2 (ABC)",
        "numpad_name": "Gboard風 テンキー (ABC)",
        "back_label": "ABC",
        "back_id": "gboard_en_lower",
        "space_label": "English",
    },
]


def main():
    written = []
    for v in VARIANTS:
        id1 = v["symbols1"]
        id2 = v["symbols2"]
        numpad_id = v["numpad"]
        rows1 = page1_rows(id1, id2, v["back_label"], v["back_id"],
                           v["space_label"], numpad_id)
        rows2 = page2_rows(id1, id2, v["back_label"], v["back_id"],
                           v["space_label"], numpad_id)

        file1 = id1 + ".json"
        file2 = id2 + ".json"
        file3 = numpad_id + ".json"
        write_layout(file1, build_layout(id1, v["language"], v["name1"], rows1))
        write_layout(file2, build_layout(id2, v["language"], v["name2"], rows2))
        write_layout(file3, build_numpad_layout(
            numpad_id, v["language"], v["numpad_name"],
            numpad_keys(v["back_label"], v["back_id"], id1)))
        written += [file1, file2, file3]

    print("done: %d files" % len(written))


if __name__ == "__main__":
    main()
