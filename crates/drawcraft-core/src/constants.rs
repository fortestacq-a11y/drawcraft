use std::f64::consts::PI;

pub const MIN_ZOOM: f64 = 0.1;
pub const MAX_ZOOM: f64 = 30.0;
pub const ZOOM_STEP: f64 = 0.1;

pub const DEFAULT_ADAPTIVE_RADIUS: f64 = 32.0;
pub const DEFAULT_PROPORTIONAL_RADIUS: f64 = 0.25;

pub const DEFAULT_TRANSFORM_HANDLE_SPACING: f64 = 2.0;
pub const TRANSFORM_HANDLE_SIZE_MOUSE: f64 = 8.0;
pub const ROTATION_RESIZE_HANDLE_GAP: f64 = 16.0;

pub const SIDE_RESIZING_THRESHOLD: f64 = 2.0 * DEFAULT_TRANSFORM_HANDLE_SPACING;
pub const EPSILON: f64 = 0.00001;
pub const DEFAULT_COLLISION_THRESHOLD: f64 = 2.0 * SIDE_RESIZING_THRESHOLD - EPSILON;

pub const SHIFT_LOCKING_ANGLE: f64 = PI / 12.0; // 15 deg
pub const DRAGGING_THRESHOLD: f64 = 10.0;
pub const LINE_CONFIRM_THRESHOLD: f64 = 8.0;

pub const DEFAULT_GRID_SIZE: i64 = 20;
pub const DEFAULT_GRID_STEP: i64 = 5;

pub const COLOR_WHITE: &str = "#ffffff";
pub const COLOR_CHARCOAL_BLACK: &str = "#1e1e1e";
pub const SELECTION_COLOR_LIGHT: &str = "#6965db";
pub const SELECTION_COLOR_DARK: &str = "#b4b0ff";

pub const ROUGHNESS_ARCHITECT: i64 = 0;
pub const ROUGHNESS_ARTIST: i64 = 1;
pub const ROUGHNESS_CARTOONIST: i64 = 2;

pub const DEFAULT_FONT_SIZE: f64 = 20.0;
pub const DEFAULT_FONT_FAMILY: i64 = 5; // Excalifont
pub const DEFAULT_TEXT_ALIGN: &str = "left";
pub const DEFAULT_VERTICAL_ALIGN: &str = "top";
