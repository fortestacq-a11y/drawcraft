//! Pure-Rust DrawCraft renderer using `tiny-skia` with a cached static layer.
//! Free of OS-specific dependencies (WASM-compatible).

pub mod color;
pub mod export;
pub mod image_cache;
pub mod interactive_scene;
pub mod painter;
pub mod static_scene;

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use drawcraft_core::{Scene, SnapDirection, SnapLine};
use tiny_skia::Pixmap;

pub use export::{
    decode_scene_metadata, encode_scene_metadata, export_to_png_bytes, export_to_svg_string,
    extract_png_scene_metadata, extract_svg_scene_metadata, inject_png_text_chunk, ExportConfig,
    DEFAULT_EXPORT_PADDING, DRAWCRAFT_MIME_TYPE, LEGACY_EXCALIDRAW_MIME_TYPE,
};

pub use image_cache::{
    decode_binary_file, decode_data_url_bytes, decode_raster_bytes, encode_data_url, ImageCache,
};
use interactive_scene::render_interactive_scene;
pub use interactive_scene::InteractiveOverlay;
use painter::Painter;
use static_scene::{render_static_scene_with_options, ShapeCache};

#[derive(Clone, PartialEq, Eq, Debug)]
struct StaticCacheKey {
    static_revision: u64,
    pixel_w: u32,
    pixel_h: u32,
    dpr_bits: u32,
    scroll_x_bits: u64,
    scroll_y_bits: u64,
    zoom_bits: u64,
    dark_mode: bool,
    view_background_color: String,
    grid_mode_enabled: bool,
    erasure_hash: u64,
}

impl StaticCacheKey {
    fn from_scene(
        scene: &Scene,
        overlay: &InteractiveOverlay,
        pixel_w: u32,
        pixel_h: u32,
        dpr: f32,
    ) -> Self {
        let erasure_hash = if overlay.elements_pending_erasure.is_empty() {
            0
        } else {
            let mut ids: Vec<&str> = overlay
                .elements_pending_erasure
                .iter()
                .map(String::as_str)
                .collect();
            ids.sort_unstable();
            let mut h = DefaultHasher::new();
            ids.hash(&mut h);
            h.finish().max(1)
        };
        Self {
            static_revision: scene.static_revision,
            pixel_w,
            pixel_h,
            dpr_bits: dpr.to_bits(),
            scroll_x_bits: scene.camera.scroll_x.to_bits(),
            scroll_y_bits: scene.camera.scroll_y.to_bits(),
            zoom_bits: scene.camera.zoom.to_bits(),
            dark_mode: scene.dark_mode,
            view_background_color: scene.view_background_color.clone(),
            grid_mode_enabled: scene.grid_mode_enabled,
            erasure_hash,
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
struct CompositeCacheKey {
    static_render_count: u64,
    pixel_w: u32,
    pixel_h: u32,
    selected_ids: Vec<String>,
    marquee_bits: Option<[u64; 4]>,
    editing_linear_element_id: Option<String>,
    highlighted_binding_target_ids: Vec<String>,
    snap_lines_bits: Vec<(u8, u8, Vec<[u64; 2]>)>,
    frame_to_highlight_id: Option<String>,
    laser_trails_bits: Vec<Vec<[u64; 3]>>,
    eraser_trail_bits: Vec<[u64; 3]>,
}

impl CompositeCacheKey {
    fn snap_dir_code(dir: SnapDirection) -> u8 {
        match dir {
            SnapDirection::Horizontal => 0,
            SnapDirection::Vertical => 1,
        }
    }

    fn from_scene_and_overlay(
        static_render_count: u64,
        scene: &Scene,
        overlay: &InteractiveOverlay,
        pixel_w: u32,
        pixel_h: u32,
    ) -> Self {
        let mut selected_ids: Vec<String> = scene.selected_element_ids.iter().cloned().collect();
        selected_ids.sort_unstable();

        let snap_lines_bits = overlay
            .snap_lines
            .iter()
            .map(|line| match line {
                SnapLine::Points { points } => (
                    0,
                    0,
                    points
                        .iter()
                        .map(|[x, y]| [x.to_bits(), y.to_bits()])
                        .collect(),
                ),
                SnapLine::Gap { direction, points } => (
                    1,
                    Self::snap_dir_code(*direction),
                    points
                        .iter()
                        .map(|[x, y]| [x.to_bits(), y.to_bits()])
                        .collect(),
                ),
                SnapLine::Pointer { points, direction } => (
                    2,
                    Self::snap_dir_code(*direction),
                    points
                        .iter()
                        .map(|[x, y]| [x.to_bits(), y.to_bits()])
                        .collect(),
                ),
            })
            .collect();

        Self {
            static_render_count,
            pixel_w,
            pixel_h,
            selected_ids,
            marquee_bits: overlay.marquee.map(|m| m.map(f64::to_bits)),
            editing_linear_element_id: overlay.editing_linear_element_id.clone(),
            highlighted_binding_target_ids: overlay.highlighted_binding_target_ids.clone(),
            snap_lines_bits,
            frame_to_highlight_id: overlay.frame_to_highlight_id.clone(),
            laser_trails_bits: overlay
                .laser_trails
                .iter()
                .map(|trail| trail.iter().map(|p| p.map(f64::to_bits)).collect())
                .collect(),
            eraser_trail_bits: overlay
                .eraser_trail
                .iter()
                .map(|p| p.map(f64::to_bits))
                .collect(),
        }
    }
}

/// Two-layer DrawCraft renderer:
/// 1. Cached static scene `Pixmap` (re-rendered only when `StaticCacheKey` changes).
/// 2. Live interactive overlay (`selection`, `handles`, `marquee`) composited on top.
pub struct Renderer {
    shape_cache: ShapeCache,
    image_cache: ImageCache,
    static_cache_key: Option<StaticCacheKey>,
    static_pixmap: Option<Pixmap>,
    composite_pixmap: Option<Pixmap>,
    composite_cache_key: Option<CompositeCacheKey>,
    composite_revision: u64,
    pub static_render_count: u64,
    pub static_cache_hits: u64,
    pub composite_cache_hits: u64,
}

impl Default for Renderer {
    fn default() -> Self {
        Self::new()
    }
}

impl Renderer {
    pub fn new() -> Self {
        Self {
            shape_cache: ShapeCache::new(),
            image_cache: ImageCache::new(),
            static_cache_key: None,
            static_pixmap: None,
            composite_pixmap: None,
            composite_cache_key: None,
            composite_revision: 0,
            static_render_count: 0,
            static_cache_hits: 0,
            composite_cache_hits: 0,
        }
    }

    pub fn composite_revision(&self) -> u64 {
        self.composite_revision
    }

    pub fn invalidate_static_cache(&mut self) {
        self.static_cache_key = None;
        self.composite_cache_key = None;
    }

    pub fn clear_caches(&mut self) {
        self.shape_cache.clear();
        self.image_cache.clear();
        self.static_cache_key = None;
        self.composite_cache_key = None;
    }

    /// Render the scene at logical viewport size `(logical_w, logical_h)` and `dpr`,
    /// returning a reference to the composited RGBA `Pixmap`.
    pub fn render(
        &mut self,
        scene: &Scene,
        overlay: &InteractiveOverlay,
        logical_w: f32,
        logical_h: f32,
        dpr: f32,
    ) -> Option<&Pixmap> {
        self.render_with_revision(scene, overlay, logical_w, logical_h, dpr)
            .map(|(pm, _)| pm)
    }

    /// Render the scene at logical viewport size `(logical_w, logical_h)` and `dpr`,
    /// returning the composited RGBA `Pixmap` alongside the current `composite_revision`.
    pub fn render_with_revision(
        &mut self,
        scene: &Scene,
        overlay: &InteractiveOverlay,
        logical_w: f32,
        logical_h: f32,
        dpr: f32,
    ) -> Option<(&Pixmap, u64)> {
        let dpr = if dpr.is_finite() {
            dpr.clamp(1.0, 8.0)
        } else {
            1.0
        };
        let safe_w = if logical_w.is_finite() {
            logical_w.max(1.0)
        } else {
            1.0
        };
        let safe_h = if logical_h.is_finite() {
            logical_h.max(1.0)
        } else {
            1.0
        };
        let pixel_w = (safe_w * dpr).round().clamp(1.0, 16_384.0) as u32;
        let pixel_h = (safe_h * dpr).round().clamp(1.0, 16_384.0) as u32;

        let key = StaticCacheKey::from_scene(scene, overlay, pixel_w, pixel_h, dpr);
        let cache_valid = self.static_cache_key.as_ref() == Some(&key)
            && self
                .static_pixmap
                .as_ref()
                .is_some_and(|p| p.width() == pixel_w && p.height() == pixel_h);

        if cache_valid {
            self.static_cache_hits += 1;
        } else {
            self.composite_cache_key = None;
            let needs_alloc = self
                .static_pixmap
                .as_ref()
                .is_none_or(|p| p.width() != pixel_w || p.height() != pixel_h);
            if needs_alloc {
                self.static_pixmap = Pixmap::new(pixel_w, pixel_h);
            }
            if let Some(static_pm) = self.static_pixmap.as_mut() {
                let mut painter = Painter::new(static_pm, dpr);
                render_static_scene_with_options(
                    &mut painter,
                    scene,
                    &mut self.shape_cache,
                    &mut self.image_cache,
                    safe_w,
                    safe_h,
                    &overlay.elements_pending_erasure,
                    false,
                );
                self.static_cache_key = Some(key);
                self.static_render_count += 1;
            }
        }

        let comp_key = CompositeCacheKey::from_scene_and_overlay(
            self.static_render_count,
            scene,
            overlay,
            pixel_w,
            pixel_h,
        );
        let composite_valid = cache_valid
            && self.composite_cache_key.as_ref() == Some(&comp_key)
            && self
                .composite_pixmap
                .as_ref()
                .is_some_and(|p| p.width() == pixel_w && p.height() == pixel_h);
        if composite_valid {
            self.composite_cache_hits += 1;
            let rev = self.composite_revision;
            return self.composite_pixmap.as_ref().map(|pm| (pm, rev));
        }

        let static_pm = self.static_pixmap.as_ref()?;
        let comp_needs_alloc = self
            .composite_pixmap
            .as_ref()
            .is_none_or(|p| p.width() != pixel_w || p.height() != pixel_h);
        if comp_needs_alloc {
            self.composite_pixmap = Pixmap::new(pixel_w, pixel_h);
        }
        let comp_pm = self.composite_pixmap.as_mut()?;
        comp_pm.data_mut().copy_from_slice(static_pm.data());

        let mut painter = Painter::new(comp_pm, dpr);
        render_interactive_scene(&mut painter, scene, overlay);

        self.composite_cache_key = Some(comp_key);
        self.composite_revision = self.composite_revision.wrapping_add(1).max(1);
        let rev = self.composite_revision;
        self.composite_pixmap.as_ref().map(|pm| (pm, rev))
    }
}
