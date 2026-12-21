//! `Quad`'s builders: boxes, pictures, small shapes, segments, cameras,
//! clips and gradients, and how a quad packs into the shader's `Instance`.

use super::{rgba, to_linear, Cap, Dash, End, Gradient, Instance, Picture, Quad, Ramp, Reach, Segment, Stroke, CAMERAS, END_BUTT, END_JOIN, END_ROUND, END_SQUARE, FILL_FLAT, FILL_LINEAR, FILL_RADIAL, NO_CLIP};

impl Quad {
    pub fn solid(x: f32, y: f32, w: f32, h: f32, rgb: [u8; 3], alpha: f32) -> Self {
        Quad { rect: [x, y, w, h], tint: rgba(rgb, alpha), picture: None, shape: [0.0; 4], segment: None, camera: 0, clip: None, ripple: false, gradient: None, feather: false, multiply: false }
    }

    pub fn picture(x: f32, y: f32, w: f32, h: f32, picture: &Picture, rgb: [u8; 3], alpha: f32) -> Self {
        Quad { picture: Some(picture.clone()), ..Quad::solid(x, y, w, h, rgb, alpha) }
    }

    /// A picture repeated across the box from its top left corner, each
    /// tile `tile` pixels square. Use a picture from `Gpu::tile`, whose
    /// sampler repeats.
    #[allow(clippy::too_many_arguments)] // Reads like the other constructors.
    #[allow(dead_code)] // For the looks' textures (`looks::Ctx::tiled`).
    pub fn tiled(x: f32, y: f32, w: f32, h: f32, picture: &Picture, tile: f32, rgb: [u8; 3], alpha: f32) -> Self {
        Quad { shape: [0.0, 0.0, 0.0, tile.max(1.0)], ..Quad::picture(x, y, w, h, picture, rgb, alpha) }
    }

    /// A filled box with round corners.
    pub fn rounded(x: f32, y: f32, w: f32, h: f32, radius: f32, rgb: [u8; 3], alpha: f32) -> Self {
        Quad { shape: [radius, 0.0, 0.0, 0.0], ..Quad::solid(x, y, w, h, rgb, alpha) }
    }

    /// An outline with round corners; `dash` 0 is a solid line.
    #[allow(clippy::too_many_arguments)] // Reads like the other constructors.
    pub fn outline(x: f32, y: f32, w: f32, h: f32, radius: f32, width: f32, dash: f32, rgb: [u8; 3], alpha: f32) -> Self {
        Quad { shape: [radius.max(0.01), width, dash, 0.0], ..Quad::solid(x, y, w, h, rgb, alpha) }
    }

    /// A filled square `side` wide centred on (cx, cy): a via, a pad, a pin.
    /// Snapped to whole pixels so it stays crisp (the side is rounded too,
    /// to at least 1).
    pub fn square(cx: f32, cy: f32, side: f32, rgb: [u8; 3], alpha: f32) -> Self {
        let (x, side) = snap_box(cx, side);
        let (y, _) = snap_box(cy, side);
        Quad::solid(x, y, side, side, rgb, alpha)
    }

    /// A square outline `side` wide, the line `width` thick, inside the side.
    /// Snapped like `square`.
    pub fn square_outline(cx: f32, cy: f32, side: f32, width: f32, rgb: [u8; 3], alpha: f32) -> Self {
        let (x, side) = snap_box(cx, side);
        let (y, _) = snap_box(cy, side);
        Quad::outline(x, y, side, side, 0.01, width, 0.0, rgb, alpha)
    }

    /// A filled circle `diameter` across centred on (cx, cy). The centre is
    /// snapped so a whole-pixel diameter sits on the pixel grid.
    pub fn circle(cx: f32, cy: f32, diameter: f32, rgb: [u8; 3], alpha: f32) -> Self {
        let (x, _) = snap_box(cx, diameter.round());
        let (y, _) = snap_box(cy, diameter.round());
        let shift = (diameter.round().max(1.0) - diameter) * 0.5;
        Quad::rounded(x + shift, y + shift, diameter, diameter, diameter * 0.5, rgb, alpha)
    }

    /// A circle outline `diameter` across, the line `width` thick, inside it.
    pub fn ring(cx: f32, cy: f32, diameter: f32, width: f32, rgb: [u8; 3], alpha: f32) -> Self {
        let Quad { rect, .. } = Quad::circle(cx, cy, diameter, rgb, alpha);
        Quad::outline(rect[0], rect[1], diameter, diameter, diameter * 0.5, width, 0.0, rgb, alpha)
    }

    /// One straight segment with the stroke's caps at both ends. For a run
    /// of segments that should join, use `polyline`.
    pub fn segment(from: [f32; 2], to: [f32; 2], stroke: Stroke, rgb: [u8; 3], alpha: f32) -> Self {
        Quad::from_segment(Segment { from, to, stroke, ends: [End::Cap, End::Cap] }, rgb, alpha)
    }

    /// A quad for a segment built by hand (its own ends).
    pub fn from_segment(segment: Segment, rgb: [u8; 3], alpha: f32) -> Self {
        Quad { rect: segment.bounds(), tint: rgba(rgb, alpha), picture: None, shape: [0.0; 4], segment: Some(segment), camera: 0, clip: None, ripple: false, gradient: None, feather: false, multiply: false }
    }

    /// The same picture quad, as the die's dot fill: the view's ripple
    /// lifts its dots. Only for `silicon::fill_mask`'s picture, drawn at
    /// its own size on no camera.
    /// It draws flat: a gradient set before is dropped (its first stop
    /// kept as the colour), and `linear` or `radial` after do nothing.
    pub fn rippled(self) -> Self {
        let tint = match self.gradient {
            Some(g) => [g.from[0], g.from[1], g.from[2], g.from[3] * self.tint[3]],
            None => self.tint,
        };
        Quad { ripple: true, gradient: None, tint, ..self }
    }

    /// The same quad, moved by camera `slot` (0 = none).
    pub fn with_camera(self, slot: u8) -> Self {
        Quad { camera: slot, ..self }
    }

    /// The same quad, drawn only inside `x, y, w, h` (its own pixels).
    pub fn clipped(self, x: f32, y: f32, w: f32, h: f32) -> Self {
        Quad { clip: Some([x, y, w, h]), ..self }
    }

    /// The same box, filled with a linear gradient from its own colour to
    /// `rgb`, `alpha`, at `angle` degrees as CSS has it (180 = top to
    /// bottom, 90 = left to right). Called again, it keeps the first stop,
    /// the middle and the span and changes the rest.
    pub fn linear(self, angle: f32, rgb: [u8; 3], alpha: f32) -> Self {
        self.with_gradient(Ramp::Linear { angle }, rgb, alpha)
    }

    /// The same box, filled with a radial gradient from its own colour at
    /// `centre` (fractions of the box) to `rgb`, `alpha` at the reach
    /// (`Reach::Cover` until `reach` says otherwise).
    pub fn radial(self, centre: [f32; 2], rgb: [u8; 3], alpha: f32) -> Self {
        self.with_gradient(Ramp::Radial { centre, reach: Reach::Cover }, rgb, alpha)
    }

    fn with_gradient(self, ramp: Ramp, rgb: [u8; 3], alpha: f32) -> Self {
        if self.segment.is_some() || self.ripple {
            // Segments and the die's rippled dots draw flat; leave them as they are.
            return self;
        }
        let to = rgba(rgb, alpha);
        let gradient = match self.gradient {
            Some(g) => Gradient { ramp, to, ..g },
            None => Gradient { ramp, from: self.tint, mid: None, to, span: [0.0, 1.0] },
        };
        // From now on the tint's alpha is the whole quad's opacity.
        let tint = [self.tint[0], self.tint[1], self.tint[2], 1.0];
        Quad { gradient: Some(gradient), tint, ..self }
    }

    /// A middle stop at `at` (0 to 1, between the span's ends). Needs
    /// `linear` or `radial` first; on a flat box it does nothing.
    pub fn mid(self, at: f32, rgb: [u8; 3], alpha: f32) -> Self {
        Quad { gradient: self.gradient.map(|g| Gradient { mid: Some((at, rgba(rgb, alpha))), ..g }), ..self }
    }

    /// Where the first and last stops sit along the gradient (CSS's stop
    /// positions: `#241507, #140c04 72%` is `span(0.0, 0.72)`). Needs a
    /// gradient first.
    pub fn span(self, from: f32, to: f32) -> Self {
        Quad { gradient: self.gradient.map(|g| Gradient { span: [from, to], ..g }), ..self }
    }

    /// How far a radial gradient reaches. Needs `radial` first.
    pub fn reach(self, reach: Reach) -> Self {
        let gradient = self.gradient.map(|g| match g.ramp {
            Ramp::Radial { centre, .. } => Gradient { ramp: Ramp::Radial { centre, reach }, ..g },
            Ramp::Linear { .. } => g,
        });
        Quad { gradient, ..self }
    }

    /// An outline that fades from full at the box's edge to nothing at its
    /// inner edge: with a gradient, CSS's `inset box-shadow`. On a filled
    /// box it does nothing.
    pub fn feather(self) -> Self {
        Quad { feather: true, ..self }
    }

    /// Multiplied into what's under it (a marker on paper): `under ×
    /// (1 − α + α × colour)`, so black stays black under any number of
    /// them, and on white it draws as a plain quad would.
    pub fn multiply(self) -> Self {
        Quad { multiply: true, ..self }
    }

    /// The gradient's kind (FILL_*), geometry, stops' places and colours.
    fn gradient_instance(&self) -> (f32, [f32; 4], [f32; 4], [u32; 4]) {
        let feather = if self.feather { 1.0 } else { 0.0 };
        let Some(g) = &self.gradient else {
            return (FILL_FLAT, [0.0; 4], [0.0, 0.0, 0.0, feather], [0; 4]);
        };
        let (w, h) = (self.rect[2].max(1e-6), self.rect[3].max(1e-6));
        let (kind, geo) = match g.ramp {
            Ramp::Linear { angle } => {
                let (sin, cos) = angle.to_radians().sin_cos();
                // Screen y runs down, so "up" (0°) is -y.
                let (dx, dy) = (sin, -cos);
                let half = ((w * sin).abs() + (h * cos).abs()) * 0.5;
                let (cx, cy) = (w * 0.5, h * 0.5);
                (FILL_LINEAR, [(cx - dx * half) / w, (cy - dy * half) / h, (cx + dx * half) / w, (cy + dy * half) / h])
            }
            Ramp::Radial { centre, reach } => {
                let far = [centre[0].max(1.0 - centre[0]), centre[1].max(1.0 - centre[1])];
                let radii = match reach {
                    // The farthest side's shape, grown to the corner (CSS).
                    Reach::Cover => [far[0] * std::f32::consts::SQRT_2, far[1] * std::f32::consts::SQRT_2],
                    Reach::CoverCircle => {
                        let r = ((far[0] * w).powi(2) + (far[1] * h).powi(2)).sqrt();
                        [r / w, r / h]
                    }
                    Reach::Box(rx, ry) => [rx, ry],
                    Reach::Circle(r) => [r / w, r / h],
                };
                (FILL_RADIAL, [centre[0], centre[1], radii[0], radii[1]])
            }
        };
        // The quad's opacity (1 when built; fades scale it) scales every stop.
        let opacity = self.tint[3];
        let pack = |c: [f32; 4]| {
            let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
            u32::from_le_bytes([byte(c[0]), byte(c[1]), byte(c[2]), byte(c[3] * opacity)])
        };
        let (mid_at, mid) = g.mid.map(|(at, c)| (at, pack(c))).unwrap_or((-1.0, 0));
        (kind, geo, [mid_at, g.span[0], g.span[1], feather], [pack(g.from), mid, pack(g.to), 0])
    }

    pub(super) fn instance(&self) -> Instance {
        let a = self.tint[3];
        let tint = [to_linear(self.tint[0]) * a, to_linear(self.tint[1]) * a, to_linear(self.tint[2]) * a, a];
        let camera = if (self.camera as usize) <= CAMERAS { self.camera as f32 } else { 0.0 };
        let clip = self.clip.map(|[x, y, w, h]| [x, y, x + w, y + h]).unwrap_or(NO_CLIP);
        match &self.segment {
            None => {
                let (kind, geo, fill, stops) = self.gradient_instance();
                Instance { rect: self.rect, tint, shape: self.shape, seg: [0.0; 4], join: [0.0; 4], meta: [0.0, camera, kind, if self.ripple { 1.0 } else { 0.0 }], clip, geo, fill, stops }
            }
            Some(s) => {
                let cap = match s.stroke.cap {
                    Cap::Butt => END_BUTT,
                    Cap::Square => END_SQUARE,
                    Cap::Round => END_ROUND,
                };
                let end = |e: End| match e {
                    End::Cap => (cap, [0.0, 0.0]),
                    End::Round => (END_ROUND, [0.0, 0.0]),
                    End::Join(n) => (END_JOIN, n),
                };
                let ((e0, n0), (e1, n1)) = (end(s.ends[0]), end(s.ends[1]));
                // A dash with no gap is a solid line.
                let dash = s.stroke.dash.filter(|d| d.off > 0.0).unwrap_or(Dash { on: 0.0, off: 0.0, phase: 0.0, speed: 0.0 });
                Instance {
                    rect: [s.from[0], s.from[1], s.to[0], s.to[1]],
                    tint,
                    shape: [s.stroke.width, dash.on.max(0.0), dash.off, dash.phase],
                    seg: [e0, e1, dash.speed, s.stroke.hollow.max(0.0)],
                    join: [n0[0], n0[1], n1[0], n1[1]],
                    meta: [1.0, camera, cap, 0.0],
                    clip,
                    geo: [0.0; 4],
                    fill: [0.0; 4],
                    stops: [0; 4],
                }
            }
        }
    }
}

/// A box `size` wide centred on `centre`, on whole pixels: (left, size).
fn snap_box(centre: f32, size: f32) -> (f32, f32) {
    let size = size.round().max(1.0);
    ((centre - size * 0.5).round(), size)
}
