use excalidraw_rough::{Drawable, RoughGenerator, RoughOptions};

use crate::bounds::get_diamond_points;
use crate::constants::ROUGHNESS_CARTOONIST;
use crate::element::{is_transparent, Element, StrokeStyle};

/// Port of `adjustRoughness` from `packages/element/src/shape.ts`.
pub fn adjust_roughness(element: &Element) -> f64 {
    let roughness = element.roughness as f64;
    let max_size = element.width.max(element.height);
    let min_size = element.width.min(element.height);

    if (min_size >= 20.0 && max_size >= 50.0)
        || (min_size >= 15.0 && element.roundness.is_some() && element.can_change_roundness())
        || (element.is_linear() && max_size >= 50.0)
    {
        return roughness;
    }

    (roughness / if max_size < 10.0 { 3.0 } else { 2.0 }).min(2.5)
}

/// Port of `generateRoughOptions` from `packages/element/src/shape.ts`.
pub fn generate_rough_options(element: &Element, continuous_path: bool) -> RoughOptions {
    let is_solid = element.stroke_style == StrokeStyle::Solid;
    let mut options = RoughOptions {
        seed: element.seed,
        disable_multi_stroke: !is_solid,
        stroke_width: if !is_solid {
            element.stroke_width + 0.5
        } else {
            element.stroke_width
        },
        fill_weight: element.stroke_width / 2.0,
        hachure_gap: element.stroke_width * 4.0,
        roughness: adjust_roughness(element),
        has_stroke: !is_transparent(&element.stroke_color),
        preserve_vertices: continuous_path || element.roughness < ROUGHNESS_CARTOONIST,
        ..Default::default()
    };

    match element.kind.as_str() {
        "rectangle" | "iframe" | "embeddable" | "diamond" | "ellipse" => {
            options.fill_style = element.fill_style.as_rough_fill();
            options.has_fill = !is_transparent(&element.background_color);
            if element.kind == "ellipse" {
                options.curve_fitting = 1.0;
            }
        }
        _ => {}
    }

    options
}

/// Generate the `roughjs`-equivalent `Drawable` in element-local coordinates `(0, 0) .. (w, h)`.
/// Returns `None` for non-rough element types (e.g. text, image, frame, stickynote).
pub fn generate_element_shape(element: &Element) -> Option<Drawable> {
    let rg = RoughGenerator::new();
    match element.kind.as_str() {
        "rectangle" | "iframe" | "embeddable" => {
            let w = element.width;
            let h = element.height;
            if element.roundness.is_some() {
                let r = element.corner_radius(w.min(h));
                let d = format!(
                    "M {r} 0 L {} 0 Q {w} 0, {w} {r} L {w} {} Q {w} {h}, {} {h} L {r} {h} Q 0 {h}, 0 {} L 0 {r} Q 0 0, {r} 0",
                    w - r,
                    h - r,
                    w - r,
                    h - r,
                );
                let opts = generate_rough_options(element, true);
                Some(rg.path(&d, &opts))
            } else {
                let opts = generate_rough_options(element, false);
                Some(rg.rectangle(0.0, 0.0, w, h, &opts))
            }
        }
        "diamond" => {
            let [top_x, top_y, right_x, right_y, bottom_x, bottom_y, left_x, left_y] =
                get_diamond_points(element);
            if element.roundness.is_some() {
                let vertical_radius = element.corner_radius((top_x - left_x).abs());
                let horizontal_radius = element.corner_radius((right_y - top_y).abs());
                let d = format!(
                    "M {} {} L {} {} \
                     C {right_x} {right_y}, {right_x} {right_y}, {} {} \
                     L {} {} \
                     C {bottom_x} {bottom_y}, {bottom_x} {bottom_y}, {} {} \
                     L {} {} \
                     C {left_x} {left_y}, {left_x} {left_y}, {} {} \
                     L {} {} \
                     C {top_x} {top_y}, {top_x} {top_y}, {} {}",
                    top_x + vertical_radius,
                    top_y + horizontal_radius,
                    right_x - vertical_radius,
                    right_y - horizontal_radius,
                    right_x - vertical_radius,
                    right_y + horizontal_radius,
                    bottom_x + vertical_radius,
                    bottom_y - horizontal_radius,
                    bottom_x - vertical_radius,
                    bottom_y - horizontal_radius,
                    left_x + vertical_radius,
                    left_y + horizontal_radius,
                    left_x + vertical_radius,
                    left_y - horizontal_radius,
                    top_x - vertical_radius,
                    top_y + horizontal_radius,
                    top_x + vertical_radius,
                    top_y + horizontal_radius,
                );
                let opts = generate_rough_options(element, true);
                Some(rg.path(&d, &opts))
            } else {
                let opts = generate_rough_options(element, false);
                Some(rg.polygon(
                    &[
                        [top_x, top_y],
                        [right_x, right_y],
                        [bottom_x, bottom_y],
                        [left_x, left_y],
                    ],
                    &opts,
                ))
            }
        }
        "ellipse" => {
            let opts = generate_rough_options(element, false);
            Some(rg.ellipse(
                element.width / 2.0,
                element.height / 2.0,
                element.width,
                element.height,
                &opts,
            ))
        }
        _ => None,
    }
}
