//! Color palette constants ported from `packages/common/src/colors.ts`.

pub const COLOR_PALETTE_TRANSPARENT: &str = "transparent";
pub const COLOR_PALETTE_BLACK: &str = "#1e1e1e";
pub const COLOR_PALETTE_WHITE: &str = "#ffffff";

pub const COLOR_GRAY: [&str; 5] = ["#f8f9fa", "#e9ecef", "#ced4da", "#868e96", "#343a40"];
pub const COLOR_RED: [&str; 5] = ["#fff5f5", "#ffc9c9", "#ff8787", "#fa5252", "#e03131"];
pub const COLOR_PINK: [&str; 5] = ["#fff0f6", "#fcc2d7", "#f783ac", "#e64980", "#c2255c"];
pub const COLOR_GRAPE: [&str; 5] = ["#f8f0fc", "#eebefa", "#da77f2", "#be4bdb", "#9c36b5"];
pub const COLOR_VIOLET: [&str; 5] = ["#f3f0ff", "#d0bfff", "#9775fa", "#7950f2", "#6741d9"];
pub const COLOR_BLUE: [&str; 5] = ["#e7f5ff", "#a5d8ff", "#4dabf7", "#228be6", "#1971c2"];
pub const COLOR_CYAN: [&str; 5] = ["#e3fafc", "#99e9f2", "#3bc9db", "#15aabf", "#0c8599"];
pub const COLOR_TEAL: [&str; 5] = ["#e6fcf5", "#96f2d7", "#38d9a9", "#12b886", "#099268"];
pub const COLOR_GREEN: [&str; 5] = ["#ebfbee", "#b2f2bb", "#69db7c", "#40c057", "#2f9e44"];
pub const COLOR_YELLOW: [&str; 5] = ["#fff9db", "#ffec99", "#ffd43b", "#fab005", "#f08c00"];
pub const COLOR_ORANGE: [&str; 5] = ["#fff4e6", "#ffd8a8", "#ffa94d", "#fd7e14", "#e8590c"];
pub const COLOR_BRONZE: [&str; 5] = ["#f8f1ee", "#eaddd7", "#d2bab0", "#a18072", "#846358"];

/// Quick picks for element stroke color (`DEFAULT_ELEMENT_STROKE_PICKS`).
pub const DEFAULT_ELEMENT_STROKE_PICKS: [&str; 5] = [
    COLOR_PALETTE_BLACK,
    "#e03131",
    "#2f9e44",
    "#1971c2",
    "#f08c00",
];

/// Quick picks for element background color (`DEFAULT_ELEMENT_BACKGROUND_PICKS`).
pub const DEFAULT_ELEMENT_BACKGROUND_PICKS: [&str; 5] = [
    COLOR_PALETTE_TRANSPARENT,
    "#ffc9c9",
    "#b2f2bb",
    "#a5d8ff",
    "#ffec99",
];

/// Quick picks for canvas view background (`DEFAULT_CANVAS_BACKGROUND_PICKS`).
pub const DEFAULT_CANVAS_BACKGROUND_PICKS: [&str; 5] = [
    COLOR_PALETTE_WHITE,
    "#f8f9fa",
    "#f5faff",
    "#fffce8",
    "#fdf8f6",
];

/// Full named palette rows for popover / expanded color picker (hex + label).
pub const FULL_COLOR_FAMILIES: [(&str, [&str; 5]); 12] = [
    ("Gray", COLOR_GRAY),
    ("Red", COLOR_RED),
    ("Pink", COLOR_PINK),
    ("Grape", COLOR_GRAPE),
    ("Violet", COLOR_VIOLET),
    ("Blue", COLOR_BLUE),
    ("Cyan", COLOR_CYAN),
    ("Teal", COLOR_TEAL),
    ("Green", COLOR_GREEN),
    ("Yellow", COLOR_YELLOW),
    ("Orange", COLOR_ORANGE),
    ("Bronze", COLOR_BRONZE),
];
