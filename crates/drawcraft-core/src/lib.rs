//! Pure-Rust DrawCraft core model, geometry, scene, transforms, and serialization.
//! Free of OS-specific dependencies (WASM-compatible).

pub mod binding;
pub mod bounds;
pub mod collision;
pub mod colors;
pub mod constants;
pub mod duplicate;
pub mod elbow;
pub mod element;
pub mod eraser;
pub mod frame;
pub mod groups;
pub mod heading;
pub mod history;
pub mod io;
pub mod library;
pub mod scene;
pub mod shape;
pub mod snapping;
pub mod text;
pub mod trail;
pub mod transform;
pub mod zindex;

pub use binding::{
    bind_arrow_endpoint, find_bindable_target, fix_bindings_after_deletion, get_binding_gap,
    is_bindable_element, max_binding_distance, unbind_arrow_endpoint, update_bound_elements,
};
pub use bounds::{
    bounds_contain_bounds, do_bounds_intersect, element_center_point, get_common_bounds,
    get_diamond_points, get_element_absolute_coords, get_element_bounds, get_element_line_segments,
    get_transform_handles, get_transform_handles_from_coords, get_triangle_points,
    hit_test_transform_handles, is_inside_transform_handle, Bounds, TransformHandleDirection,
    TransformHandleType, TransformHandles,
};
pub use collision::{
    distance_to_element, hit_element_bounding_box, hit_element_itself, is_point_in_element,
};
pub use colors::*;
pub use constants::*;
pub use duplicate::{
    build_clipboard_json, duplicate_elements, duplicate_single_element,
    fix_duplicated_bindings_after_duplication, parse_clipboard_json, translate_elements,
    ClipboardData, DuplicateResult, CLIPBOARD_TYPE,
};
pub use element::{
    is_transparent, BoundElement, Element, FillStyle, FixedPointBinding, ImageCrop, Roundness,
    RoundnessType, StrokeStyle,
};
pub use eraser::{eraser_test, EraserState, ELEMENT_READY_TO_ERASE_OPACITY};
pub use frame::{
    add_elements_to_frame, bind_elements_to_frames_after_duplication, element_overlaps_with_frame,
    elements_are_in_frame_bounds, find_frame_at_point, get_default_frame_name,
    get_elements_in_new_frame_ids, get_frame_child_ids, get_frame_children,
    get_frame_children_insertion_index, get_frame_like_title, get_frame_name_bounds,
    is_cursor_in_frame, is_element_containing_frame, is_element_intersecting_frame,
    is_frame_clippable, remove_all_elements_from_frame, remove_elements_from_frame,
    replace_all_elements_in_frame, should_apply_frame_clip, truncate_frame_title,
    DEFAULT_AI_FRAME_NAME, DEFAULT_FRAME_NAME, FRAME_NAME_COLOR_DARK, FRAME_NAME_COLOR_LIGHT,
    FRAME_NAME_FONT_SIZE, FRAME_NAME_LINE_HEIGHT, FRAME_NAME_OFFSET_Y, FRAME_PADDING, FRAME_RADIUS,
    FRAME_STROKE_COLOR, FRAME_STROKE_WIDTH,
};
pub use history::{History, HistoryEntry, DEFAULT_HISTORY_LIMIT};
pub use io::{
    parse_scene, serialize_scene, try_serialize_scene, BinaryFileData, IoError, LoadedScene,
    MAX_SCENE_JSON_BYTES,
};
pub use library::{
    instantiate_library_item, merge_library_items, parse_library, serialize_library,
    try_serialize_library, LibraryItem, DRAWCRAFT_LIBRARY_TYPE, DRAWCRAFT_LIBRARY_VERSION,
    LEGACY_LIBRARY_TYPE,
};
pub use scene::{Camera, Scene};
pub use shape::{
    adjust_roughness, generate_element_shape, generate_element_shapes, generate_rough_options,
    get_arrowhead_points, get_curve_path_ops, get_freedraw_outline_points, is_path_a_loop,
    linear_element_segments, linear_segment_midpoint, linear_segment_point_at,
    nearest_point_on_linear_segments, ArrowheadPoints, FillColorRole, FreehandOp,
    GeneratedShapeItem, LinearSegment,
};
pub use snapping::{
    get_grid_point, get_snap_distance, get_snap_lines_at_pointer, is_snapping_enabled,
    snap_dragged_elements, snap_new_element, snap_resizing_elements, PointerSnapResult,
    SnapDirection, SnapLine, SnapResult, SNAP_DISTANCE,
};
pub use text::{
    build_text_outline_ops, compute_bound_text_position, get_bound_text_element,
    get_bound_text_element_id, get_bound_text_max_height, get_bound_text_max_width,
    get_bound_text_position_on_arrow, get_container_coords, get_container_element, get_line_height,
    get_line_height_in_px, get_line_width, get_path_parameter_at_point,
    get_point_at_path_parameter, get_text_height, get_text_width, get_vertical_offset,
    is_valid_text_container, measure_text, normalize_text, update_bound_text_for_container,
    wrap_text, FontRegistry, TextOutlineOp, BOUND_TEXT_PADDING, DEFAULT_BOUND_TEXT_LABEL_POSITION,
    DEFAULT_FONT_FAMILY, DEFAULT_FONT_SIZE, FONT_FAMILY_ASSISTANT, FONT_FAMILY_CASCADIA,
    FONT_FAMILY_COMIC_SHANNS, FONT_FAMILY_EXCALIFONT, FONT_FAMILY_HELVETICA,
    FONT_FAMILY_LIBERATION_SANS, FONT_FAMILY_LILITA_ONE, FONT_FAMILY_NUNITO, FONT_FAMILY_VIRGIL,
};
pub use trail::{
    douglas_peucker, ease_out, LaserPointerConfig, LaserPointerTrail, TrailPoint,
    DEFAULT_LASER_COLOR, ERASER_DECAY_LENGTH, ERASER_DECAY_TIME_MS, ERASER_SIZE, ERASER_STREAMLINE,
    LASER_DECAY_LENGTH, LASER_DECAY_TIME_MS, LASER_SIZE, LASER_STREAMLINE,
};
