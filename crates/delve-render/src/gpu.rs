//! The wgpu side: one pipeline that draws pictures, boxes and line segments,
//! and its twin that multiplies a quad into what's under it (`Quad::multiply`,
//! the PDF reader's highlight tint).
//! Started as a copy of Daybook's; boxes with round corners and dashed
//! outlines were added, then (for Silicon) segments at any angle, small
//! crisp shapes, cameras and a clock.
//!
//! Everything is still one instanced quad per item, drawn in order:
//! - **Boxes** (`Quad::solid`, `picture`, `rounded`, `outline`, and the small
//!   shapes `square`, `square_outline`, `circle`, `ring`).
//! - **Segments** (`Quad::segment`, or `polyline` for joined runs): any
//!   angle, a width, butt, square or round caps, solid, dashed or moving
//!   dashes, filled or hollow.
//!
//! **Cameras:** each quad names a camera slot (`Quad::camera`, 0 = none).
//! The `View` passed to `Gpu::draw_view` holds the slots' scale and offset
//! and the time, so a zoom is one change per frame, not a rebuild.
//!
//! **Gradients** (Nov 27 2026, for the looks' domed keys, glowing screens
//! and chrome bezels): any box (filled, outlined, round, a picture, on a
//! camera, clipped) can fill with a gradient instead of its flat colour.
//! The box's own colour is the first stop; the builders add the rest,
//! with CSS's meanings, so a mock-up's gradient copies across:
//!
//! ```ignore
//! // linear-gradient(180deg, #fff4c8, #ffdf8c): angle 0 is up, 90 right, 180 down.
//! Quad::rounded(x, y, w, h, 6.0, [0xff, 0xf4, 0xc8], 1.0).linear(180.0, [0xff, 0xdf, 0x8c], 1.0)
//! // linear-gradient(180deg, #4a4f57, #383c43 60%, #2c3035): a middle stop.
//! Quad::rounded(..., [0x4a, 0x4f, 0x57], 1.0).linear(180.0, [0x2c, 0x30, 0x35], 1.0).mid(0.6, [0x38, 0x3c, 0x43], 1.0)
//! // radial-gradient(ellipse at 50% 30%, #241507, #140c04 72%): the ellipse
//! // follows the box (CSS's farthest-corner); `span` places the end stops.
//! Quad::rounded(..., [0x24, 0x15, 0x07], 1.0).radial([0.5, 0.3], [0x14, 0x0c, 0x04], 1.0).span(0.0, 0.72)
//! // radial-gradient(circle at 35% 35%, …): a round one whatever the box.
//! Quad::circle(...).radial([0.35, 0.35], OUTER, 1.0).reach(Reach::CoverCircle)
//! // A bezel: the outline itself shaded.
//! Quad::outline(..., 3.0, 0.0, LIGHT, 1.0).linear(180.0, DARK, 1.0)
//! // An inner shadow (inset box-shadow): an outline fading inward, dark at the top only.
//! Quad::outline(..., 5.0, 0.0, [0; 3], 0.5).feather().linear(180.0, [0; 3], 0.0).span(0.0, 0.4)
//! ```
//!
//! Colours mix as CSS mixes them (premultiplied, in sRGB), so they match
//! the mock-ups, with a ±½ step dither so slow, dark gradients don't band.
//! On a picture the gradient tints it, as the flat colour does (so a white
//! texture takes the gradient; a sheen *over* a texture is a second,
//! see-through gradient quad on top). Once a gradient is set the tint's
//! alpha is the whole quad's opacity (1), so fades that scale `tint[3]`
//! fade every stop. Segments and the die's rippled dots ignore gradients.
//!
//! Split by job: `quads` holds `Quad`'s builders, `lines` the line
//! helpers (`polyline`, `zigzag`, `meander`, `broken` and the rest),
//! `cards` the test cards. This file keeps the types, the pipeline
//! (`Gpu`) and `open`.

use bytemuck::{Pod, Zeroable};

use crate::text::Bitmap;

mod cards;
mod lines;
mod quads;
pub use cards::{fills_card, shapes_card};
pub use lines::{along, broken, meander, on_camera, polyline, snap_line, zigzag};

/// A picture on the GPU, ready to draw.
#[derive(Clone)]
pub struct Picture {
    pub bind: wgpu::BindGroup,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
struct Instance {
    /// Box: left, top, width, height. Segment: from x, y, to x, y.
    rect: [f32; 4],
    tint: [f32; 4],
    /// Box: radius, outline width, dash. Segment: width, dash on, dash off, phase.
    shape: [f32; 4],
    /// Segment: start end, finish end (END_*), speed, hollow edge.
    seg: [f32; 4],
    /// Segment: the join planes' normals at the start and the finish.
    join: [f32; 4],
    /// Kind (0 box, 1 segment), camera slot, the stroke's cap (CAP_*) for a
    /// segment or the gradient (FILL_*) for a box, and 1 for the die's dot
    /// fill (the ripple lifts its dots).
    meta: [f32; 4],
    /// Drawn only inside this box: left, top, right, bottom, in the same
    /// pixels as `rect` (moved by the same camera). `NO_CLIP` is everywhere.
    clip: [f32; 4],
    /// Gradient, as fractions of the box: linear, its line's start x, y
    /// and end x, y; radial, its centre x, y and radii x, y.
    geo: [f32; 4],
    /// Gradient: the middle stop's place (-1 = none), the first and last
    /// stops' places (0 to 1 along the line or radius); then 1 for a
    /// feathered outline (fading inward), gradient or not.
    fill: [f32; 4],
    /// Gradient: the first, middle and last stops, straight sRGB and alpha,
    /// 8 bits each (`unpack4x8unorm`); the fourth is unused.
    stops: [u32; 4],
}

const FILL_FLAT: f32 = 0.0;
const FILL_LINEAR: f32 = 1.0;
const FILL_RADIAL: f32 = 2.0;

/// A clip that cuts nothing.
const NO_CLIP: [f32; 4] = [-1.0e9, -1.0e9, 1.0e9, 1.0e9];

const END_BUTT: f32 = 0.0;
const END_SQUARE: f32 = 1.0;
const END_ROUND: f32 = 2.0;
const END_JOIN: f32 = 3.0;

/// How many camera slots a `View` has (slots 1 to this; 0 is no camera).
pub const CAMERAS: usize = 3;

/// One thing to draw, in pixels. `picture` None means a plain colour.
#[derive(Clone)]
pub struct Quad {
    /// Left, top, width, height. For a segment, its bounding box (for hit
    /// tests); the segment itself is drawn from `segment`.
    pub rect: [f32; 4],
    /// Straight sRGB colour and opacity, 0 to 1.
    pub tint: [f32; 4],
    pub picture: Option<Picture>,
    /// Corner radius, outline width (0 = filled), dash length (0 = solid).
    /// Boxes only.
    pub shape: [f32; 4],
    /// Some for a line segment; then `shape` and `picture` are unused.
    pub segment: Option<Segment>,
    /// The camera slot that moves it: 0 = none (drawn where it is), 1 to
    /// `CAMERAS` = that slot of the `View`.
    pub camera: u8,
    /// Some: drawn only inside this box (x, y, width, height, the same
    /// pixels as `rect`, moved by the same camera). For text that rolls in.
    pub clip: Option<[f32; 4]>,
    /// The die's dot fill: the view's ripple lifts its dots (`rippled`).
    pub ripple: bool,
    /// Some: a gradient instead of the flat `tint` (`linear`, `radial`).
    /// Boxes only.
    pub gradient: Option<Gradient>,
    /// An outline that fades from full at the box's edge to nothing at its
    /// inner edge (`feather`): a soft inner shadow or glow.
    pub feather: bool,
    /// Multiplied into what's under it, as a marker on paper (`multiply`):
    /// black stays black under any number of them.
    pub multiply: bool,
}

/// Which way a gradient runs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ramp {
    /// Along a line through the box's centre at `angle` degrees, as CSS's
    /// `linear-gradient(<angle>deg, …)`: 0 runs up, 90 right, 180 down, 270
    /// left. The line is as long as CSS makes it (corner to corner across
    /// the angle), so stops land where the mock-up puts them.
    Linear { angle: f32 },
    /// Out from `centre` (fractions of the box: 0.5, 0.5 is the middle),
    /// as `radial-gradient(… at x% y%, …)`.
    Radial { centre: [f32; 2], reach: Reach },
}

/// Where a radial gradient's last stop lands (with `span` at 1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Reach {
    /// CSS's default, `ellipse` (farthest-corner): an ellipse shaped like
    /// the box, reaching its farthest corner.
    Cover,
    /// CSS's `circle` (farthest-corner): a circle reaching the farthest corner.
    CoverCircle,
    /// An ellipse with these radii, as fractions of the box's width and
    /// height: CSS's `ellipse 75% 70% at …` is `Box(0.75, 0.7)`.
    Box(f32, f32),
    /// A circle this many pixels in radius (grows with the camera).
    Circle(f32),
}

/// A gradient fill; build it on a quad with `Quad::linear` or
/// `Quad::radial`, then `mid`, `span` and `reach`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gradient {
    pub ramp: Ramp,
    /// The first stop: straight sRGB and alpha, 0 to 1 (the quad's colour
    /// when the gradient was set).
    pub from: [f32; 4],
    /// A middle stop: its place (between the span's ends) and colour.
    pub mid: Option<(f32, [f32; 4])>,
    /// The last stop.
    pub to: [f32; 4],
    /// Where the first and last stops sit, 0 to 1 along the line (or out
    /// to the reach): CSS's stop positions. Before the first and past the
    /// last, their colours carry on.
    pub span: [f32; 2],
}

/// The end of a line, at either end of a stroke and on every dash.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cap {
    /// Stops at the point.
    Butt,
    /// Goes on half the width past the point.
    Square,
    /// A half circle past the point.
    Round,
}

/// Dashes along a stroke, in pixels, like SVG's `stroke-dasharray`: `on`
/// is each dash's length before its caps (round and square caps add half
/// the width at each end, so `on: 0.0` with round caps draws dots).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dash {
    pub on: f32,
    pub off: f32,
    /// Where the pattern starts, along the line (like `stroke-dashoffset`,
    /// but positive moves the dashes back towards the start).
    pub phase: f32,
    /// Pixels per second the dashes move from start to finish (0 = still).
    /// Driven by `View::time`.
    pub speed: f32,
}

/// How a segment is drawn. Build with `Stroke::new(width)` and the
/// methods below: `Stroke::new(1.6).dashed(4.0, 3.0)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stroke {
    pub width: f32,
    pub cap: Cap,
    pub dash: Option<Dash>,
    /// 0 = filled. Otherwise each edge's width: two parallel edges with the
    /// middle empty (a hollow route). Square caps close the ends; butt caps
    /// leave them open.
    pub hollow: f32,
}

impl Stroke {
    /// A solid line `width` pixels wide with butt caps.
    pub fn new(width: f32) -> Self {
        Stroke { width, cap: Cap::Butt, dash: None, hollow: 0.0 }
    }

    pub fn cap(self, cap: Cap) -> Self {
        Stroke { cap, ..self }
    }

    /// Dashes `on` long with `off` between them.
    pub fn dashed(self, on: f32, off: f32) -> Self {
        let (phase, speed) = self.dash.map(|d| (d.phase, d.speed)).unwrap_or((0.0, 0.0));
        Stroke { dash: Some(Dash { on, off, phase, speed }), ..self }
    }

    /// Moves the dashes `speed` pixels a second towards the finish. Needs
    /// `dashed` first; on a solid stroke it does nothing.
    pub fn moving(self, speed: f32) -> Self {
        Stroke { dash: self.dash.map(|d| Dash { speed, ..d }), ..self }
    }

    /// Starts the dash pattern `phase` pixels in.
    pub fn phase(self, phase: f32) -> Self {
        Stroke { dash: self.dash.map(|d| Dash { phase, ..d }), ..self }
    }

    /// Two edges `edge` wide with the middle empty.
    pub fn hollow(self, edge: f32) -> Self {
        Stroke { hollow: edge, ..self }
    }
}

/// How one end of a segment finishes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum End {
    /// The stroke's own cap.
    Cap,
    /// A round cap whatever the stroke's cap is (used at sharp turns).
    Round,
    /// Cut along a line through the end point, the normal given (pointing
    /// on along the path). Two segments sharing a join and its normal meet
    /// exactly, with no gap and no pixel drawn twice.
    Join([f32; 2]),
}

/// A straight line from `from` to `to`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Segment {
    pub from: [f32; 2],
    pub to: [f32; 2],
    pub stroke: Stroke,
    /// The start's and the finish's end.
    pub ends: [End; 2],
}

impl Segment {
    fn bounds(&self) -> [f32; 4] {
        let pad = self.stroke.width * 0.5 * 2.0 + 1.0;
        let (x0, x1) = (self.from[0].min(self.to[0]) - pad, self.from[0].max(self.to[0]) + pad);
        let (y0, y1) = (self.from[1].min(self.to[1]) - pad, self.from[1].max(self.to[1]) + pad);
        [x0, y0, x1 - x0, y1 - y0]
    }
}

/// One camera: a map point `p` is drawn at `p * scale + offset`, in pixels.
/// Everything about a quad grows with it (widths, radii, dashes).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub scale: f32,
    pub offset: [f32; 2],
}

impl Camera {
    pub const IDENTITY: Camera = Camera { scale: 1.0, offset: [0.0, 0.0] };

    /// Grows by `scale` around a fixed point (it stays where it is).
    #[allow(dead_code)] // For the Silicon scene's zoom.
    pub fn about(point: [f32; 2], scale: f32) -> Self {
        Camera { scale, offset: [point[0] * (1.0 - scale), point[1] * (1.0 - scale)] }
    }

    /// Where a map point is drawn (for hit tests under a camera).
    pub fn apply(&self, p: [f32; 2]) -> [f32; 2] {
        [p[0] * self.scale + self.offset[0], p[1] * self.scale + self.offset[1]]
    }
}

impl Default for Camera {
    fn default() -> Self {
        Camera::IDENTITY
    }
}

/// What one frame is drawn with besides its quads.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct View {
    /// Seconds, for moving dashes. Any steady clock works (seconds since
    /// the window opened); keep it under a day or so for f32 precision.
    pub time: f32,
    /// Slots 1 to `CAMERAS`, in order (`cameras[0]` is slot 1).
    pub cameras: [Camera; CAMERAS],
    /// The ripple on the die's dots (none by default).
    pub ripple: Ripple,
}

/// The most rings the shader takes at once.
pub const RINGS: usize = 32;

/// The ripple on the die's dot fill, for one frame, in physical pixels.
/// The quad marked `rippled` (the dots' picture) draws each dot brighter
/// toward `colour` where a ring or the wake passes, a little bigger and
/// nudged outward from the ring's centre. All zero: nothing changes.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Ripple {
    /// Each ring: centre x, y, radius, and how much is left (1 new, 0 gone).
    pub rings: [[f32; 4]; RINGS],
    pub count: usize,
    /// The wake: x, y, how much is left (1 just moved, 0 settled).
    pub wake: [f32; 3],
    /// How strong (Faint 0.2, Medium 0.4, Strong 0.7, times 0.6 for Both).
    pub k: f32,
    /// The UI scale (band widths, reach and nudges grow with it).
    pub scale: f32,
    /// What a lifted dot goes toward (straight sRGB).
    pub colour: [u8; 3],
    /// How far a full lift goes toward `colour` (0.4 on the dark die; more
    /// on the pale one, where a darker dot shows less).
    pub gain: f32,
    /// The dot grid, as `silicon::fill_mask` draws it: the picture's left
    /// and top on screen, the step, the offset to a dot and its side.
    pub grid: [f32; 5],
}

impl Ripple {
    /// Something to lift.
    pub fn any(&self) -> bool {
        self.k > 0.0 && (self.count > 0 || self.wake[2] > 0.0)
    }
}

fn rgba(rgb: [u8; 3], alpha: f32) -> [f32; 4] {
    [rgb[0] as f32 / 255.0, rgb[1] as f32 / 255.0, rgb[2] as f32 / 255.0, alpha]
}

fn to_linear(value: f32) -> f32 {
    if value <= 0.04045 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

/// How many floats the shader's globals take: the size and clock, the
/// cameras, then the ripple (its numbers, colour, grid, wake and rings).
const GLOBALS: usize = 4 + 4 * (CAMERAS + 1) + 4 * 4 + 4 * RINGS;

/// The globals the shader reads, laid out as it expects.
fn globals(width: u32, height: u32, view: &View) -> [f32; GLOBALS] {
    let mut out = [0.0; GLOBALS];
    out[..4].copy_from_slice(&[width as f32, height as f32, view.time, 0.0]);
    let cameras = std::iter::once(Camera::IDENTITY).chain(view.cameras);
    for (slot, camera) in cameras.enumerate() {
        out[4 + slot * 4..8 + slot * 4].copy_from_slice(&[camera.scale, camera.offset[0], camera.offset[1], 0.0]);
    }
    let r = &view.ripple;
    let at = 4 + 4 * (CAMERAS + 1);
    let (count, k) = if r.any() { (r.count.min(RINGS) as f32, r.k) } else { (0.0, 0.0) };
    let wake = if r.any() { r.wake[2] } else { 0.0 };
    let c = r.colour.map(|v| to_linear(v as f32 / 255.0));
    out[at..at + 4].copy_from_slice(&[count, k, r.scale.max(0.01), r.grid[4]]);
    out[at + 4..at + 8].copy_from_slice(&[c[0], c[1], c[2], r.gain]);
    out[at + 8..at + 12].copy_from_slice(&r.grid[..4]);
    out[at + 12..at + 16].copy_from_slice(&[r.wake[0], r.wake[1], wake, 0.0]);
    for (i, ring) in r.rings.iter().enumerate() {
        out[at + 16 + i * 4..at + 20 + i * 4].copy_from_slice(ring);
    }
    out
}

pub struct Gpu {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pipeline: wgpu::RenderPipeline,
    /// The same, multiplying (`Quad::multiply`).
    multiply: wgpu::RenderPipeline,
    picture_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    /// For tiled pictures (`tile`): repeats past the edges.
    repeat: wgpu::Sampler,
    globals: wgpu::Buffer,
    globals_bind: wgpu::BindGroup,
    instances: wgpu::Buffer,
    capacity: usize,
    white: Picture,
}

impl Gpu {
    /// Builds the pipeline for a target of the given format.
    pub fn new(device: wgpu::Device, queue: wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::include_wgsl!("shader.wgsl"));

        let globals_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("globals"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                // The fragment stage reads the ripple.
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                count: None,
            }],
        });
        let picture_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("picture"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("quads"),
            bind_group_layouts: &[Some(&globals_layout), Some(&picture_layout)],
            immediate_size: 0,
        });
        // Multiplied (`Quad::multiply`): the shader's premultiplied colour
        // times what's under it, plus (1 − α) of it: under × (1 − α + α ×
        // colour).
        let multiplied = wgpu::BlendState {
            color: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Dst, dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha, operation: wgpu::BlendOperation::Add },
            alpha: wgpu::BlendComponent::OVER,
        };
        let build = |blend: wgpu::BlendState| device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("quads"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vertex"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<Instance>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 3 => Float32x4, 4 => Float32x4, 5 => Float32x4, 6 => Float32x4, 7 => Float32x4, 8 => Float32x4, 9 => Uint32x4],
                })],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fragment"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(blend),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let (pipeline, multiply) = (build(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING), build(multiplied));

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("picture"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let repeat = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("tile"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });

        let globals = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("globals"),
            size: std::mem::size_of::<[f32; GLOBALS]>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let globals_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("globals"),
            layout: &globals_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: globals.as_entire_binding() }],
        });

        let capacity = 1024;
        let instances = Self::instance_buffer(&device, capacity);
        let white = Self::upload(&device, &queue, &picture_layout, &sampler, &[Bitmap::filled(1, 1, [255, 255, 255, 255])]);
        Gpu { device, queue, pipeline, multiply, picture_layout, sampler, repeat, globals, globals_bind, instances, capacity, white }
    }

    fn instance_buffer(device: &wgpu::Device, capacity: usize) -> wgpu::Buffer {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("instances"),
            size: (capacity * std::mem::size_of::<Instance>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    /// The widest or tallest picture the GPU takes, in pixels.
    pub fn max_side(&self) -> u32 {
        self.device.limits().max_texture_dimension_2d
    }

    /// Sends a picture and its smaller sizes to the GPU.
    pub fn picture(&self, levels: &[Bitmap]) -> Picture {
        Self::upload(&self.device, &self.queue, &self.picture_layout, &self.sampler, levels)
    }

    /// Sends a tiling picture (a look's texture) to the GPU, to draw with
    /// `Quad::tiled`: it repeats past its edges.
    pub fn tile(&self, bitmap: &Bitmap) -> Picture {
        Self::upload(&self.device, &self.queue, &self.picture_layout, &self.repeat, std::slice::from_ref(bitmap))
    }

    fn upload(device: &wgpu::Device, queue: &wgpu::Queue, layout: &wgpu::BindGroupLayout, sampler: &wgpu::Sampler, levels: &[Bitmap]) -> Picture {
        let top = &levels[0];
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d { width: top.w, height: top.h, depth_or_array_layers: 1 },
            mip_level_count: levels.len() as u32,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        for (level, bitmap) in levels.iter().enumerate() {
            queue.write_texture(
                wgpu::TexelCopyTextureInfo { texture: &texture, mip_level: level as u32, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
                &bitmap.data,
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(4 * bitmap.w), rows_per_image: Some(bitmap.h) },
                wgpu::Extent3d { width: bitmap.w, height: bitmap.h, depth_or_array_layers: 1 },
            );
        }
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(sampler) },
            ],
        });
        Picture { bind }
    }

    /// Draws the quads, in order, onto a cleared target, with the view's
    /// cameras and time.
    pub fn draw_view(&mut self, target: &wgpu::TextureView, width: u32, height: u32, clear: [u8; 3], quads: &[Quad], view: &View) {
        self.queue.write_buffer(&self.globals, 0, bytemuck::cast_slice(&globals(width, height, view)));

        if quads.len() > self.capacity {
            self.capacity = quads.len().next_power_of_two();
            self.instances = Self::instance_buffer(&self.device, self.capacity);
        }
        let instances: Vec<Instance> = quads.iter().map(Quad::instance).collect();
        self.queue.write_buffer(&self.instances, 0, bytemuck::cast_slice(&instances));

        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("board"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: to_linear(clear[0] as f32 / 255.0) as f64,
                            g: to_linear(clear[1] as f32 / 255.0) as f64,
                            b: to_linear(clear[2] as f32 / 255.0) as f64,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.globals_bind, &[]);
            pass.set_vertex_buffer(0, self.instances.slice(..));
            let mut multiplying = false;
            for (index, quad) in quads.iter().enumerate() {
                if quad.multiply != multiplying {
                    multiplying = quad.multiply;
                    pass.set_pipeline(if multiplying { &self.multiply } else { &self.pipeline });
                }
                let picture = quad.picture.as_ref().unwrap_or(&self.white);
                pass.set_bind_group(1, &picture.bind, &[]);
                pass.draw(0..6, index as u32..index as u32 + 1);
            }
        }
        self.queue.submit([encoder.finish()]);
    }

    /// Draws into a picture in memory instead of a window, and returns its
    /// pixels as straight RGBA. No cameras, the clock at 0. (The window
    /// and shots draw with a view; the tests use this.)
    #[cfg(test)]
    pub fn draw_to_pixels(&mut self, width: u32, height: u32, clear: [u8; 3], quads: &[Quad]) -> Result<Vec<u8>, String> {
        self.draw_to_pixels_view(width, height, clear, quads, &View::default())
    }

    /// `draw_to_pixels` with the view's cameras and time.
    pub fn draw_to_pixels_view(&mut self, width: u32, height: u32, clear: [u8; 3], quads: &[Quad], view: &View) -> Result<Vec<u8>, String> {
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("shot"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: OFFSCREEN_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let target = texture.create_view(&wgpu::TextureViewDescriptor::default());
        self.draw_view(&target, width, height, clear, quads, view);

        // Rows in a copy must be a multiple of 256 bytes.
        let row = (4 * width).div_ceil(256) * 256;
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("shot"),
            size: (row * height) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo { texture: &texture, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            wgpu::TexelCopyBufferInfo { buffer: &buffer, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(height) } },
            wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        );
        self.queue.submit([encoder.finish()]);

        let (sender, receiver) = std::sync::mpsc::channel();
        buffer.slice(..).map_async(wgpu::MapMode::Read, move |result| {
            let _ = sender.send(result);
        });
        self.device.poll(wgpu::PollType::wait_indefinitely()).map_err(|error| error.to_string())?;
        receiver.recv().map_err(|error| error.to_string())?.map_err(|error| error.to_string())?;

        let mapped = buffer.slice(..).get_mapped_range().map_err(|error| error.to_string())?;
        let mut pixels = Vec::with_capacity((4 * width * height) as usize);
        for line in 0..height {
            let start = (line * row) as usize;
            pixels.extend_from_slice(&mapped[start..start + (4 * width) as usize]);
        }
        Ok(pixels)
    }
}

/// The format used when drawing without a window.
pub const OFFSCREEN_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

/// How [`open`]'s two errors start: no card was found, or the one found
/// didn't open. `shared_gpu::shot_or_skip` knows a missing card by them.
pub const NO_CARD: &str = "no graphics card could be used";
pub const CARD_NOT_OPENED: &str = "the graphics card could not be opened";

/// Finds a GPU and opens it. `surface` is the window to draw to, if any.
pub fn open(instance: &wgpu::Instance, surface: Option<&wgpu::Surface>) -> Result<(wgpu::Adapter, wgpu::Device, wgpu::Queue), String> {
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        // A board of flat pictures needs little; on a laptop this keeps a
        // second graphics chip asleep.
        power_preference: wgpu::PowerPreference::LowPower,
        compatible_surface: surface,
        force_fallback_adapter: false,
        apply_limit_buckets: false,
    }))
    .map_err(|error| format!("{NO_CARD}: {error}"))?;
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("delve"),
        required_limits: wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
        ..Default::default()
    }))
    .map_err(|error| format!("{CARD_NOT_OPENED}: {error}"))?;
    Ok((adapter, device, queue))
}

#[cfg(test)]
mod tests;
