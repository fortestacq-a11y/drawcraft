use tiny_skia::{
    BlendMode, Color, FillRule, FilterQuality, Mask, Paint, Path, PathBuilder, Pixmap, PixmapPaint,
    Rect, Stroke, StrokeDash, Transform,
};

pub struct Painter<'a> {
    pixmap: &'a mut Pixmap,
    current: Transform,
    saved: Vec<Transform>,
    clips: Vec<Mask>,
}

impl<'a> Painter<'a> {
    pub fn new(pixmap: &'a mut Pixmap, device_scale: f32) -> Self {
        let base = Transform::from_scale(device_scale, device_scale);
        Self {
            pixmap,
            current: base,
            saved: Vec::new(),
            clips: Vec::new(),
        }
    }

    pub fn save(&mut self) {
        self.saved.push(self.current);
    }

    pub fn restore(&mut self) {
        if let Some(t) = self.saved.pop() {
            self.current = t;
        }
    }

    pub fn pixmap_width(&self) -> u32 {
        self.pixmap.width()
    }

    pub fn translate(&mut self, x: f32, y: f32) {
        self.current = self.current.pre_concat(Transform::from_translate(x, y));
    }

    pub fn scale_by(&mut self, sx: f32, sy: f32) {
        self.current = self.current.pre_concat(Transform::from_scale(sx, sy));
    }

    pub fn rotate(&mut self, radians: f32) {
        let (sin, cos) = radians.sin_cos();
        self.current = self
            .current
            .pre_concat(Transform::from_row(cos, sin, -sin, cos, 0.0, 0.0));
    }

    pub fn push_clip_path(&mut self, path: &Path) -> bool {
        let mut mask = match Mask::new(self.pixmap.width(), self.pixmap.height()) {
            Some(m) => m,
            None => return false,
        };
        mask.fill_path(path, FillRule::Winding, true, self.current);
        if let Some(prev) = self.clips.last() {
            for (d, p) in mask.data_mut().iter_mut().zip(prev.data().iter()) {
                *d = ((*d as u16 * *p as u16) / 255) as u8;
            }
        }
        self.clips.push(mask);
        true
    }

    pub fn push_clip_rect(&mut self, x: f32, y: f32, w: f32, h: f32) -> bool {
        if let Some(r) = Rect::from_xywh(x, y, w, h) {
            self.push_clip_path(&PathBuilder::from_rect(r))
        } else {
            false
        }
    }

    pub fn push_clip_round_rect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32) -> bool {
        if r <= 0.0 {
            return self.push_clip_rect(x, y, w, h);
        }
        if let Some(path) = round_rect_path(x, y, w, h, r) {
            self.push_clip_path(&path)
        } else {
            false
        }
    }

    /// Cuts an axis-aligned rectangular `hole` out of an `outer` clipping rectangle
    /// using the even-odd fill rule (matches DrawCraft arrow label gap clipping).
    pub fn push_even_odd_hole_clip(&mut self, outer: [f32; 4], hole: [f32; 4]) -> bool {
        let mut pb = PathBuilder::new();
        let Some(ro) = Rect::from_xywh(outer[0], outer[1], outer[2], outer[3]) else {
            return false;
        };
        pb.push_rect(ro);
        if let Some(rh) = Rect::from_xywh(hole[0], hole[1], hole[2], hole[3]) {
            pb.push_rect(rh);
        }
        let Some(path) = pb.finish() else {
            return false;
        };
        let mut mask = match Mask::new(self.pixmap.width(), self.pixmap.height()) {
            Some(m) => m,
            None => return false,
        };
        mask.fill_path(&path, FillRule::EvenOdd, true, self.current);
        if let Some(prev) = self.clips.last() {
            for (d, p) in mask.data_mut().iter_mut().zip(prev.data().iter()) {
                *d = ((*d as u16 * *p as u16) / 255) as u8;
            }
        }
        self.clips.push(mask);
        true
    }

    pub fn pop_clip(&mut self) {
        self.clips.pop();
    }

    pub fn draw_pixmap(
        &mut self,
        src: &Pixmap,
        dest_x: f32,
        dest_y: f32,
        dest_w: f32,
        dest_h: f32,
        crop: Option<(f32, f32, f32, f32)>,
        opacity: f32,
    ) {
        if dest_w.abs() <= 0.0 || dest_h.abs() <= 0.0 || src.width() == 0 || src.height() == 0 {
            return;
        }
        let (cx, cy, cw, ch) = crop.unwrap_or((0.0, 0.0, src.width() as f32, src.height() as f32));
        if cw <= 0.0 || ch <= 0.0 {
            return;
        }
        let sx = dest_w / cw;
        let sy = dest_h / ch;
        let xform = self
            .current
            .pre_concat(Transform::from_translate(
                dest_x - cx * sx,
                dest_y - cy * sy,
            ))
            .pre_concat(Transform::from_scale(sx, sy));

        let clipped = self.push_clip_rect(dest_x, dest_y, dest_w, dest_h);
        let paint = PixmapPaint {
            opacity,
            blend_mode: BlendMode::SourceOver,
            quality: FilterQuality::Bilinear,
        };
        self.pixmap
            .draw_pixmap(0, 0, src.as_ref(), &paint, xform, self.clips.last());
        if clipped {
            self.pop_clip();
        }
    }

    pub fn clear_all(&mut self, color: Color) {
        self.pixmap.fill(color);
    }

    pub fn fill(&mut self, path: &Path, color: Color) {
        let mut paint = Paint::default();
        paint.set_color(color);
        paint.anti_alias = true;
        self.pixmap.fill_path(
            path,
            &paint,
            FillRule::Winding,
            self.current,
            self.clips.last(),
        );
    }

    pub fn stroke(&mut self, path: &Path, color: Color, stroke: &Stroke) {
        let mut paint = Paint::default();
        paint.set_color(color);
        paint.anti_alias = true;
        self.pixmap
            .stroke_path(path, &paint, stroke, self.current, self.clips.last());
    }

    pub fn fill_rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: Color) {
        if let Some(r) = Rect::from_xywh(x, y, w, h) {
            self.fill(&PathBuilder::from_rect(r), color);
        }
    }

    pub fn stroke_rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: Color, stroke: &Stroke) {
        if let Some(r) = Rect::from_xywh(x, y, w, h) {
            self.stroke(&PathBuilder::from_rect(r), color, stroke);
        }
    }

    pub fn stroke_rect_dashed(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        color: Color,
        width: f32,
        dash: Option<&[f32]>,
    ) {
        let stroke = Stroke {
            width,
            dash: dash.and_then(|d| StrokeDash::new(d.to_vec(), 0.0)),
            ..Default::default()
        };
        self.stroke_rect(x, y, w, h, color, &stroke);
    }

    pub fn stroke_line(
        &mut self,
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        color: Color,
        stroke: &Stroke,
    ) {
        let mut pb = PathBuilder::new();
        pb.move_to(x1, y1);
        pb.line_to(x2, y2);
        if let Some(p) = pb.finish() {
            self.stroke(&p, color, stroke);
        }
    }

    pub fn fill_round_rect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, color: Color) {
        if let Some(p) = round_rect_path(x, y, w, h, r) {
            self.fill(&p, color);
        }
    }

    pub fn stroke_round_rect(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
        color: Color,
        stroke: &Stroke,
    ) {
        if let Some(p) = round_rect_path(x, y, w, h, r) {
            self.stroke(&p, color, stroke);
        }
    }

    pub fn fill_circle(&mut self, cx: f32, cy: f32, r: f32, color: Color) {
        if let Some(p) = circle_path(cx, cy, r) {
            self.fill(&p, color);
        }
    }

    pub fn stroke_circle(&mut self, cx: f32, cy: f32, r: f32, color: Color, stroke: &Stroke) {
        if let Some(p) = circle_path(cx, cy, r) {
            self.stroke(&p, color, stroke);
        }
    }
}

pub fn round_rect_path(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<Path> {
    let r = r.min(w.abs() / 2.0).min(h.abs() / 2.0);
    if r <= 0.0 {
        return Rect::from_xywh(x, y, w, h).map(PathBuilder::from_rect);
    }
    let k = 0.552_284_8 * r;
    let mut pb = PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h);
    pb.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
    pb.line_to(x, y + r);
    pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    pb.close();
    pb.finish()
}

pub fn circle_path(cx: f32, cy: f32, r: f32) -> Option<Path> {
    let k = 0.552_284_8 * r;
    let mut pb = PathBuilder::new();
    pb.move_to(cx + r, cy);
    pb.cubic_to(cx + r, cy + k, cx + k, cy + r, cx, cy + r);
    pb.cubic_to(cx - k, cy + r, cx - r, cy + k, cx - r, cy);
    pb.cubic_to(cx - r, cy - k, cx - k, cy - r, cx, cy - r);
    pb.cubic_to(cx + k, cy - r, cx + r, cy - k, cx + r, cy);
    pb.close();
    pb.finish()
}
