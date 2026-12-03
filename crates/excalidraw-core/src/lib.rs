//! Pure-Rust Excalidraw core model, geometry, scene, transforms, and serialization.
//! Free of OS-specific dependencies (WASM-compatible).

pub mod bounds;
pub mod collision;
pub mod constants;
pub mod element;
pub mod groups;
pub mod io;
pub mod scene;
pub mod shape;
pub mod text;
pub mod transform;
pub mod zindex;

pub use bounds::{
    element_center_point, get_common_bounds, get_diamond_points, get_element_absolute_coords,
    get_element_bounds, get_transform_handles, get_transform_handles_from_coords,
    hit_test_transform_handles, is_inside_transform_handle, Bounds, TransformHandleDirection,
    TransformHandleType, TransformHandles,
};
pub use collision::{distance_to_element, hit_element_bounding_box, hit_element_itself, is_point_in_element};
pub use constants::*;
pub use element::{is_transparent, Element, FillStyle, ImageCrop, Roundness, RoundnessType, StrokeStyle};
pub use io::{parse_scene, serialize_scene, BinaryFileData, IoError, LoadedScene};
pub use scene::{Camera, Scene};
pub use shape::{
    adjust_roughness, generate_element_shape, generate_element_shapes, generate_rough_options,
    get_arrowhead_points, get_curve_path_ops, get_freedraw_outline_points, is_path_a_loop,
    ArrowheadPoints, FillColorRole, FreehandOp, GeneratedShapeItem,
};
pub use text::{
    build_text_outline_ops, get_line_height, get_line_height_in_px, get_line_width,
    get_text_height, get_text_width, get_vertical_offset, measure_text, normalize_text, wrap_text,
    TextOutlineOp, DEFAULT_FONT_FAMILY, DEFAULT_FONT_SIZE, FONT_FAMILY_ASSISTANT,
    FONT_FAMILY_CASCADIA, FONT_FAMILY_COMIC_SHANNS, FONT_FAMILY_EXCALIFONT,
    FONT_FAMILY_HELVETICA, FONT_FAMILY_LIBERATION_SANS, FONT_FAMILY_LILITA_ONE,
    FONT_FAMILY_NUNITO, FONT_FAMILY_VIRGIL,
};
