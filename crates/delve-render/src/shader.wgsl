// Everything on screen is one quad per item:
// - a box: a picture of text, a plain bar, or a box with round corners
//   (filled, outlined, or outlined with dashes);
// - a segment: a line at any angle, with caps or cut along a join, solid,
//   dashed or with moving dashes, filled or hollow.
// Each item may be moved by a camera (scale, then offset), for the map.
// A box may fill with a linear or radial gradient of up to three stops
// instead of its flat tint (mixed as CSS mixes, in premultiplied sRGB, and
// dithered), and an outline may feather inward.

struct Globals {
    size: vec2<f32>,
    // Seconds, for moving dashes.
    time: f32,
    unused: f32,
    // Scale, offset x, offset y, unused. Slot 0 is always no camera.
    cameras: array<vec4<f32>, 4>,
    // The ripple on the die's dots (physical pixels; see `gpu::Ripple`):
    // ring count, strength (0 = none), UI scale, a dot's side.
    ripple: vec4<f32>,
    // What a lifted dot goes toward, in linear light, and how far a full
    // lift goes (w).
    ripple_colour: vec4<f32>,
    // The dot grid: the picture's left, top, the step, the offset to a dot.
    grid: vec4<f32>,
    // The wake: x, y, how much is left.
    wake: vec4<f32>,
    // Each ring: x, y, radius, how much is left.
    rings: array<vec4<f32>, 32>,
};

@group(0) @binding(0) var<uniform> globals: Globals;
@group(1) @binding(0) var picture: texture_2d<f32>;
@group(1) @binding(1) var picture_sampler: sampler;

struct Instance {
    // Box: left, top, width, height. Segment: from x, y, to x, y. Pixels.
    @location(0) rect: vec4<f32>,
    // Premultiplied tint, in linear light.
    @location(1) tint: vec4<f32>,
    // Box: corner radius, outline width (0 = filled), dash length (0 = solid).
    // Segment: width, dash on, dash off (0 = solid), dash phase.
    @location(2) shape: vec4<f32>,
    // Segment: start end, finish end (0 butt, 1 square, 2 round, 3 join),
    // dash speed (pixels a second), hollow edge (0 = filled).
    @location(3) seg: vec4<f32>,
    // Segment: the join normal at the start (xy) and the finish (zw).
    @location(4) join: vec4<f32>,
    // Kind (0 box, 1 segment), camera slot, the stroke's cap for dashes or
    // a box's gradient (0 flat, 1 linear, 2 radial), 1 for the dot fill.
    @location(5) info: vec4<f32>,
    // Drawn only inside: left, top, right, bottom (pixels, before the camera).
    @location(6) clip: vec4<f32>,
    // Gradient, fractions of the box: linear start xy, end zw; radial
    // centre xy, radii zw.
    @location(7) geo: vec4<f32>,
    // Gradient: the middle stop's place (-1 none), the first and last
    // stops' places; 1 for a feathered outline.
    @location(8) fill: vec4<f32>,
    // Gradient: first, middle, last stop, straight sRGB + alpha, 8 bits each.
    @location(9) stops: vec4<u32>,
};

struct Varying {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) tint: vec4<f32>,
    // Box: its shape, scaled by the camera.
    @location(2) shape: vec4<f32>,
    @location(3) size: vec2<f32>,
    // Segment, in screen pixels: from, to.
    @location(4) @interpolate(flat) ends: vec4<f32>,
    // Half width, dash on, dash off, dash offset (phase less time × speed).
    @location(5) @interpolate(flat) line: vec4<f32>,
    // Start end, finish end, hollow edge, the stroke's cap.
    @location(6) @interpolate(flat) look: vec4<f32>,
    @location(7) @interpolate(flat) join: vec4<f32>,
    // Kind.
    @location(8) @interpolate(flat) kind: f32,
    // The clip box on screen: left, top, right, bottom.
    @location(9) @interpolate(flat) clip: vec4<f32>,
    // x: 1 for the die's dot fill (the ripple lifts its dots). y: a box's
    // gradient (0 flat, 1 linear, 2 radial).
    @location(10) @interpolate(flat) effect: vec2<f32>,
    @location(11) @interpolate(flat) geo: vec4<f32>,
    @location(12) @interpolate(flat) fill: vec4<f32>,
    @location(13) @interpolate(flat) stops: vec4<u32>,
};

@vertex
fn vertex(@builtin(vertex_index) index: u32, instance: Instance) -> Varying {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 0.0), vec2<f32>(0.0, 1.0),
        vec2<f32>(0.0, 1.0), vec2<f32>(1.0, 0.0), vec2<f32>(1.0, 1.0),
    );
    let corner = corners[index];
    let camera = globals.cameras[u32(instance.info.y)];
    let scale = camera.x;
    let offset = camera.yz;
    var out: Varying;
    out.uv = corner;
    out.tint = instance.tint;
    out.kind = instance.info.x;
    out.effect = vec2<f32>(instance.info.w, 0.0);
    out.geo = instance.geo;
    out.fill = instance.fill;
    out.stops = instance.stops;
    out.clip = vec4<f32>(instance.clip.xy * scale + offset, instance.clip.zw * scale + offset);
    var pixel: vec2<f32>;
    if (instance.info.x < 0.5) {
        out.effect.y = instance.info.z;
        pixel = (instance.rect.xy + corner * instance.rect.zw) * scale + offset;
        // (w: a tiled picture's tile, in pixels; 0 stretches it once.)
        out.shape = instance.shape * scale;
        out.size = instance.rect.zw * scale;
    } else {
        let a = instance.rect.xy * scale + offset;
        let b = instance.rect.zw * scale + offset;
        let half = instance.shape.x * scale * 0.5;
        let d = b - a;
        let len = length(d);
        var dir = vec2<f32>(1.0, 0.0);
        if (len > 0.000001) {
            dir = d / len;
        }
        let normal = vec2<f32>(-dir.y, dir.x);
        // Room for caps and mitres (up to twice the half width) and the
        // soft edge.
        let reach = half * 2.0 + 1.0;
        let side = half + 1.0;
        let t = mix(-reach, len + reach, corner.x);
        let s = mix(-side, side, corner.y);
        pixel = a + dir * t + normal * s;
        out.ends = vec4<f32>(a, b);
        let dash_offset = (instance.shape.w - globals.time * instance.seg.z) * scale;
        out.line = vec4<f32>(half, instance.shape.y * scale, instance.shape.z * scale, dash_offset);
        out.look = vec4<f32>(instance.seg.x, instance.seg.y, instance.seg.w * scale, instance.info.z);
        out.join = instance.join;
        out.shape = vec4<f32>(0.0);
        out.size = vec2<f32>(0.0);
    }
    out.position = vec4<f32>(pixel.x / globals.size.x * 2.0 - 1.0, 1.0 - pixel.y / globals.size.y * 2.0, 0.0, 1.0);
    return out;
}

// Distance from p to the edge of a rounded box of half-size b; negative inside.
fn rounded(p: vec2<f32>, b: vec2<f32>, r: f32) -> f32 {
    let q = abs(p) - b + vec2<f32>(r, r);
    return length(max(q, vec2<f32>(0.0, 0.0))) + min(max(q.x, q.y), 0.0) - r;
}

// How far past a segment's end a point is (t along from the end, s across),
// for an end of this kind; negative inside. A join adds no limit of its own.
fn past_end(t: f32, s: f32, half: f32, kind: f32) -> f32 {
    if (kind > 2.5) {
        return -1.0e9;
    }
    if (kind > 1.5) {
        if (t > 0.0) {
            return length(vec2<f32>(t, s)) - half;
        }
        return abs(s) - half;
    }
    if (kind > 0.5) {
        return max(t - half, abs(s) - half);
    }
    return max(t, abs(s) - half);
}

fn segment(in: Varying) -> f32 {
    let p = in.position.xy;
    let a = in.ends.xy;
    let b = in.ends.zw;
    let half = in.line.x;
    let d = b - a;
    let len = length(d);
    var dir = vec2<f32>(1.0, 0.0);
    if (len > 0.000001) {
        dir = d / len;
    }
    let normal = vec2<f32>(-dir.y, dir.x);
    let t = dot(p - a, dir);
    let s = dot(p - a, normal);

    // Joins are hard cuts at the pixel centre, worked out the same way by
    // both segments from the same point and normal, so every pixel belongs
    // to exactly one of them.
    // Metal can fuse the two dot products differently at an exact diagonal
    // tie. Move the shared cut a fraction of a pixel toward the incoming
    // segment so a centre on the bisector belongs to the outgoing one.
    let cut = -0.0001;
    if (in.look.x > 2.5 && dot(p - a, in.join.xy) < cut) {
        return 0.0;
    }
    if (in.look.y > 2.5 && dot(p - b, in.join.zw) >= cut) {
        return 0.0;
    }

    var dist = abs(s) - half;
    dist = max(dist, past_end(-t, s, half, in.look.x));
    dist = max(dist, past_end(t - len, s, half, in.look.y));

    let on = in.line.y;
    let off = in.line.z;
    if (off > 0.0) {
        let period = on + off;
        // Distance along from the middle of the nearest dash.
        var m = t + in.line.w - on * 0.5;
        m = m - period * floor(m / period);
        if (m > period * 0.5) {
            m = m - period;
        }
        let du = abs(m) - on * 0.5;
        var dash: f32;
        let cap = in.look.w;
        if (cap > 1.5) {
            dash = length(vec2<f32>(max(du, 0.0), s)) - half;
        } else if (cap > 0.5) {
            dash = max(du - half, abs(s) - half);
        } else {
            dash = max(du, abs(s) - half);
        }
        dist = max(dist, dash);
    }

    var cover = clamp(0.5 - dist, 0.0, 1.0);
    let edge = in.look.z;
    if (edge > 0.0) {
        cover = cover * clamp(dist + edge + 0.5, 0.0, 1.0);
    }
    return cover;
}

// How much a dot centred at `c` lifts (x, 0 to 1) and how far it's nudged
// (yz), from the rings passing it and the wake round the pointer. From the
// browser mock the user saw (Nov 26 2026), softened when he asked for it
// smoother, then many faint rings (Nov 26): a ring is a band 32 px wide with soft edges (smoothstep, no
// sharp crest), its level eased in and out on the CPU (ring.w); the wake
// reaches 110 px, also with a soft edge.
fn soft(t: f32) -> f32 {
    let x = clamp(t, 0.0, 1.0);
    return x * x * (3.0 - 2.0 * x);
}

fn ripple_at(c: vec2<f32>) -> vec3<f32> {
    let scale = globals.ripple.z;
    let band_w = 32.0 * scale;
    var lift = 0.0;
    var push = vec2<f32>(0.0, 0.0);
    let n = u32(globals.ripple.x);
    for (var i = 0u; i < n; i = i + 1u) {
        let ring = globals.rings[i];
        let v = c - ring.xy;
        let d = length(v);
        let band = 1.0 - abs(d - ring.z) / band_w;
        if (band > 0.0) {
            // Each of the many rings (one per dot step of travel) is faint;
            // together they read as one soft wave.
            let a = soft(band) * ring.w;
            lift = lift + a * 0.3;
            if (d > 0.001) {
                push = push + v / d * a * 0.25 * scale;
            }
        }
    }
    if (globals.wake.z > 0.0) {
        let a = soft(1.0 - length(c - globals.wake.xy) / (110.0 * scale));
        lift = lift + a * globals.wake.z * 0.8;
    }
    // Overlaps level off softly instead of adding up to a bright spot.
    lift = 1.0 - exp(-lift);
    let k = globals.ripple.y;
    return vec3<f32>(min(1.0, lift * k), push * k);
}

// The die's dot fill with the ripple on it. Each pixel finds its own dot
// (one per grid cell), works out that dot's lift and nudge at the dot's
// centre, and samples the mask where the dot was: so a dot moves and
// grows whole, staying inside its own cell, and keeps its edges.
fn rippled(in: Varying) -> vec4<f32> {
    let g = globals.grid;
    let pitch = g.z;
    let side = globals.ripple.w;
    let scale = globals.ripple.z;
    let local = in.position.xy - g.xy;
    let cell = floor(local / pitch);
    let centre = cell * pitch + vec2<f32>(g.w + side * 0.5);
    let f = ripple_at(centre + g.xy);
    let lift = f.x;
    // Up to 0.5 px bigger at the top of a lift (more shimmered).
    let grow = 1.0 + lift * 0.5 * scale / side;
    // Never out of its cell: what's left of half a step past the dot.
    var push = f.yz;
    let room = max(0.0, pitch * 0.5 - side * 0.5 * grow - scale);
    let len = length(push);
    if (len > room) {
        push = push * (room / len);
    }
    let source = centre + (local - centre - push) / grow;
    let colour = textureSampleLevel(picture, picture_sampler, source / in.size, 0.0) * in.tint;
    let lifted = mix(colour.rgb, globals.ripple_colour.rgb * colour.a, min(1.0, lift * globals.ripple_colour.w));
    return vec4<f32>(lifted, colour.a);
}

fn to_linear(c: vec3<f32>) -> vec3<f32> {
    let low = c / 12.92;
    let high = pow((c + vec3<f32>(0.055)) / 1.055, vec3<f32>(2.4));
    return select(high, low, c <= vec3<f32>(0.04045));
}

// How far from `low` to `high` t is, 0 to 1 (a hard step when they meet).
fn ramp(t: f32, low: f32, high: f32) -> f32 {
    return clamp((t - low) / max(high - low, 0.000001), 0.0, 1.0);
}

// A stop, premultiplied, still in sRGB (CSS mixes stops this way).
fn stop(packed: u32) -> vec4<f32> {
    let c = unpack4x8unorm(packed);
    return vec4<f32>(c.rgb * c.a, c.a);
}

// The box's gradient colour here: premultiplied, linear light.
fn gradient(in: Varying) -> vec4<f32> {
    var t: f32;
    if (in.effect.y < 1.5) {
        // Linear: how far along the line from its start to its end, in
        // pixels (so angles stay true on a wide box).
        let p = in.uv * in.size;
        let a = in.geo.xy * in.size;
        let d = in.geo.zw * in.size - a;
        t = dot(p - a, d) / max(dot(d, d), 0.000001);
    } else {
        // Radial: out from the centre, 1 at the radii (an ellipse on the box).
        t = length((in.uv - in.geo.xy) / max(in.geo.zw, vec2<f32>(0.000001)));
    }
    let first = stop(in.stops.x);
    let last = stop(in.stops.z);
    let middle_at = in.fill.x;
    var c: vec4<f32>;
    if (middle_at < 0.0) {
        c = mix(first, last, ramp(t, in.fill.y, in.fill.z));
    } else if (t <= middle_at) {
        c = mix(first, stop(in.stops.y), ramp(t, in.fill.y, middle_at));
    } else {
        c = mix(stop(in.stops.y), last, ramp(t, middle_at, in.fill.z));
    }
    if (c.a <= 0.0) {
        return vec4<f32>(0.0);
    }
    // Half a step of noise either way (interleaved gradient noise, fixed
    // per pixel) before the 8-bit target rounds: a slow gradient's steps
    // dissolve instead of showing as bands.
    let noise = fract(52.9829189 * fract(dot(in.position.xy, vec2<f32>(0.06711056, 0.00583715)))) - 0.5;
    let straight = clamp(c.rgb / c.a + vec3<f32>(noise / 255.0), vec3<f32>(0.0), vec3<f32>(1.0));
    return vec4<f32>(to_linear(straight) * c.a, c.a);
}

@fragment
fn fragment(in: Varying) -> @location(0) vec4<f32> {
    // Sampled first, where every pixel takes the same path. A tiled
    // picture (`shape.w`, its tile in pixels) repeats from the box's corner
    // (its sampler repeats).
    let uv = select(in.uv, in.uv * in.size / max(in.shape.w, 0.0001), in.shape.w > 0.0);
    let sample = textureSample(picture, picture_sampler, uv);
    var colour = sample * in.tint;
    // Outside the clip box: nothing (a pixel counts by its centre).
    let p_screen = in.position.xy;
    if (p_screen.x < in.clip.x || p_screen.y < in.clip.y || p_screen.x >= in.clip.z || p_screen.y >= in.clip.w) {
        return vec4<f32>(0.0);
    }
    if (in.kind > 0.5) {
        return in.tint * segment(in);
    }
    // The die's dots, while a ring or the wake is on them.
    if (in.effect.x > 0.5 && globals.ripple.y > 0.0) {
        return rippled(in);
    }
    // A gradient instead of the flat tint (it tints a picture the same way).
    if (in.effect.y > 0.5) {
        colour = sample * gradient(in);
    }
    let radius = in.shape.x;
    let border = in.shape.y;
    if (radius <= 0.0 && border <= 0.0) {
        return colour;
    }
    let half = in.size * 0.5;
    let p = in.uv * in.size - half;
    let d = rounded(p, half, min(radius, min(half.x, half.y)));
    var cover = clamp(0.5 - d, 0.0, 1.0);
    if (border > 0.0) {
        if (in.fill.w > 0.5) {
            // Feathered: full at the edge, easing to nothing at the inner edge.
            cover = cover * soft(1.0 + d / border);
        } else {
            cover = cover * clamp(d + border + 0.5, 0.0, 1.0);
        }
        let dash = in.shape.z;
        if (dash > 0.0) {
            // Along the top and bottom edges count x, along the sides y.
            let edge_x = abs(p.y) > half.y - border - radius;
            let along = select(p.y + half.y, p.x + half.x, edge_x);
            if (fract(along / (dash * 2.0)) > 0.5) {
                cover = 0.0;
            }
        }
    }
    return colour * cover;
}
