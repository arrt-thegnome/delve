use super::*;

fn close(a: [f32; 2], b: [f32; 2]) -> bool {
    (a[0] - b[0]).abs() < 1e-4 && (a[1] - b[1]).abs() < 1e-4
}

fn seg(quad: &Quad) -> Segment {
    quad.segment.expect("a segment")
}

#[test]
fn polyline_mitres_45_and_90_degree_turns() {
    let quads = polyline(&[[0.0, 0.0], [10.0, 0.0], [20.0, 10.0], [20.0, 30.0]], Stroke::new(4.0), [1, 2, 3], 1.0);
    assert_eq!(quads.len(), 3);
    let (a, b, c) = (seg(&quads[0]), seg(&quads[1]), seg(&quads[2]));
    assert_eq!(a.ends[0], End::Cap);
    assert_eq!(c.ends[1], End::Cap);
    // Both sides of a join carry the very same normal, so they cut the
    // same line.
    assert_eq!(a.ends[1], b.ends[0]);
    assert_eq!(b.ends[1], c.ends[0]);
    // 45°: halfway between east and south-east. 90° (south-east to south): between those.
    let End::Join(n) = a.ends[1] else { panic!("a mitre") };
    let h = std::f32::consts::FRAC_1_SQRT_2;
    let want = [(1.0 + h) / ((1.0 + h).powi(2) + h * h).sqrt(), h / ((1.0 + h).powi(2) + h * h).sqrt()];
    assert!(close(n, want), "{n:?}");
    let End::Join(n) = b.ends[1] else { panic!("a mitre") };
    let len = (h * h + (1.0 + h).powi(2)).sqrt();
    assert!(close(n, [h / len, (1.0 + h) / len]), "{n:?}");
}

#[test]
fn polyline_rounds_sharp_turns_and_drops_repeats() {
    let quads = polyline(&[[0.0, 0.0], [10.0, 0.0], [10.0, 0.0], [0.0, 1.0]], Stroke::new(2.0), [0; 3], 1.0);
    assert_eq!(quads.len(), 2, "the repeated point is dropped");
    assert_eq!(seg(&quads[0]).ends[1], End::Round);
    assert_eq!(seg(&quads[1]).ends[0], End::Round);
    assert!(polyline(&[[1.0, 1.0], [1.0, 1.0]], Stroke::new(2.0), [0; 3], 1.0).is_empty());
    assert!(polyline(&[], Stroke::new(2.0), [0; 3], 1.0).is_empty());
}

#[test]
fn dash_phase_carries_along_the_polyline() {
    let stroke = Stroke::new(1.0).dashed(4.0, 3.0).phase(2.0).moving(30.0);
    let quads = polyline(&[[0.0, 0.0], [10.0, 0.0], [10.0, 5.0], [13.0, 9.0]], stroke, [0; 3], 1.0);
    let phases: Vec<f32> = quads.iter().map(|q| seg(q).stroke.dash.unwrap().phase).collect();
    assert_eq!(phases, vec![2.0, 12.0, 17.0]);
    assert!(quads.iter().all(|q| seg(q).stroke.dash.unwrap().speed == 30.0));
}

#[test]
fn stroke_builders() {
    let s = Stroke::new(9.0).cap(Cap::Square).hollow(2.25);
    assert_eq!(s, Stroke { width: 9.0, cap: Cap::Square, dash: None, hollow: 2.25 });
    // Moving or phase need dashes first.
    assert_eq!(Stroke::new(1.0).moving(5.0).dash, None);
    let d = Stroke::new(1.0).dashed(2.0, 3.0).moving(5.0).dashed(4.0, 1.0).dash.unwrap();
    assert_eq!(d, Dash { on: 4.0, off: 1.0, phase: 0.0, speed: 5.0 });
}

#[test]
fn zigzag_is_at_45_degrees_and_ends_on_the_line() {
    let points = zigzag([0.0, 0.0], [100.0, 0.0], 5.0, 3);
    assert!(close(points[0], [0.0, 0.0]) && close(*points.last().unwrap(), [100.0, 0.0]));
    assert_eq!(points.len(), 2 + 2 * 3 + 2);
    for pair in points[1..points.len() - 1].windows(2) {
        let (dx, dy) = (pair[1][0] - pair[0][0], pair[1][1] - pair[0][1]);
        assert!((dx.abs() - dy.abs()).abs() < 1e-3, "{pair:?} isn't at 45°");
    }
    // Too many teeth for the length: the amplitude shrinks to fit.
    let tight = zigzag([0.0, 0.0], [20.0, 0.0], 10.0, 4);
    assert!(tight.iter().all(|p| p[0] >= 0.0 && p[0] <= 20.0 && p[1].abs() <= 1.0 + 1e-4));
}

#[test]
fn meander_matches_the_mockup() {
    let points = meander([0.0, 0.0], [100.0, 0.0], 4.4, 5);
    assert_eq!(points.len(), 2 + 10 + 2);
    assert!(close(points[1], [10.0, 0.0]));
    // `along` puts positive sides to the left walking east: up the screen.
    assert!(close(points[2], [10.0, -4.4]) && close(points[3], [26.0, -4.4]));
    assert!(close(points[4], [26.0, 4.4]));
    assert!(close(points[12], [90.0, 0.0]));
    // Every turn is 90°.
    let quads = polyline(&points, Stroke::new(2.4), [0; 3], 1.0);
    assert!(quads.iter().all(|q| seg(q).ends.iter().all(|e| *e != End::Round)));
}

#[test]
fn broken_takes_the_gap_from_the_middle() {
    let [(a0, a1), (b0, b1)] = broken([0.0, 0.0], [0.0, 100.0], 20.0);
    assert!(close(a0, [0.0, 0.0]) && close(a1, [0.0, 40.0]) && close(b0, [0.0, 60.0]) && close(b1, [0.0, 100.0]));
}

#[test]
fn small_shapes_snap_to_whole_pixels() {
    let q = Quad::square(10.3, 20.6, 3.8, [0; 3], 1.0);
    assert_eq!(q.rect, [8.0, 19.0, 4.0, 4.0]);
    assert_eq!(q.shape, [0.0; 4], "filled squares take the plain, unsoftened path");
    let o = Quad::square_outline(10.0, 10.0, 5.0, 1.0, [0; 3], 1.0);
    assert_eq!(o.rect, [8.0, 8.0, 5.0, 5.0]);
    assert_eq!(o.shape[1], 1.0);
    let c = Quad::circle(10.0, 10.0, 5.0, [0; 3], 1.0);
    assert_eq!(c.rect, [8.0, 8.0, 5.0, 5.0]);
    assert_eq!(c.shape[0], 2.5);
    assert_eq!(snap_line(10.2, 1.0), 10.5);
    assert_eq!(snap_line(10.2, 2.0), 10.0);
}

#[test]
fn old_constructors_pack_as_before() {
    let q = Quad::outline(1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, [255, 0, 0], 0.5);
    let i = q.instance();
    assert_eq!(i.rect, [1.0, 2.0, 3.0, 4.0]);
    assert_eq!(i.shape, [5.0, 6.0, 7.0, 0.0]);
    assert_eq!(i.tint, [0.5, 0.0, 0.0, 0.5]);
    assert_eq!(i.meta, [0.0; 4], "a box on no camera");
    assert_eq!(Quad::solid(0.0, 0.0, 1.0, 1.0, [0; 3], 1.0).with_camera(2).instance().meta[1], 2.0);
    // An unknown slot falls back to no camera.
    assert_eq!(Quad::solid(0.0, 0.0, 1.0, 1.0, [0; 3], 1.0).with_camera(9).instance().meta[1], 0.0);
    // No gradient: the new fields are empty, so the shader takes the flat path.
    assert_eq!((i.geo, i.fill, i.stops), ([0.0; 4], [0.0; 4], [0; 4]));
    let flat = Quad::rounded(1.0, 2.0, 3.0, 4.0, 2.0, [10, 20, 30], 0.75).with_camera(1).clipped(0.0, 0.0, 9.0, 9.0).instance();
    assert_eq!(flat, Instance { rect: [1.0, 2.0, 3.0, 4.0], tint: flat.tint, shape: [2.0, 0.0, 0.0, 0.0], seg: [0.0; 4], join: [0.0; 4], meta: [0.0, 1.0, FILL_FLAT, 0.0], clip: [0.0, 0.0, 9.0, 9.0], geo: [0.0; 4], fill: [0.0; 4], stops: [0; 4] });
    // Gradient builders on a flat box need a gradient first.
    assert_eq!(Quad::solid(0.0, 0.0, 1.0, 1.0, [0; 3], 1.0).mid(0.5, [1; 3], 1.0).span(0.1, 0.9).reach(Reach::Cover).gradient, None);
}

fn unpack(c: u32) -> [u8; 4] {
    c.to_le_bytes()
}

#[test]
fn gradients_pack_their_stops_and_geometry() {
    // linear-gradient(180deg, #d8dce1, #9aa0a8 40%, #4a5058) on a 200 × 100 box.
    let q = Quad::rounded(10.0, 20.0, 200.0, 100.0, 8.0, [0xd8, 0xdc, 0xe1], 0.5).linear(180.0, [0x4a, 0x50, 0x58], 1.0).mid(0.4, [0x9a, 0xa0, 0xa8], 1.0).span(0.1, 0.9);
    assert_eq!(q.tint[3], 1.0, "the tint's alpha becomes the quad's opacity");
    let i = q.instance();
    assert_eq!(i.meta[2], FILL_LINEAR);
    assert_eq!(i.shape, [8.0, 0.0, 0.0, 0.0], "the box's shape is untouched");
    assert_eq!(unpack(i.stops[0]), [0xd8, 0xdc, 0xe1, 128], "the first stop keeps the box's own alpha");
    assert_eq!(unpack(i.stops[1]), [0x9a, 0xa0, 0xa8, 255]);
    assert_eq!(unpack(i.stops[2]), [0x4a, 0x50, 0x58, 255]);
    assert_eq!(i.fill, [0.4, 0.1, 0.9, 0.0]);
    let near = |a: [f32; 4], b: [f32; 4]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-5);
    // 180°: top middle to bottom middle.
    assert!(near(i.geo, [0.5, 0.0, 0.5, 1.0]), "{:?}", i.geo);
    // 90°: left to right; 45° on a 2:1 box: CSS's line is corner to corner across it, 150 px each side.
    assert!(near(Quad::solid(0.0, 0.0, 200.0, 100.0, [0; 3], 1.0).linear(90.0, [0; 3], 1.0).instance().geo, [0.0, 0.5, 1.0, 0.5]));
    let g = Quad::solid(0.0, 0.0, 200.0, 100.0, [0; 3], 1.0).linear(45.0, [0; 3], 1.0).instance().geo;
    let h = 150.0 * std::f32::consts::FRAC_1_SQRT_2 * std::f32::consts::FRAC_1_SQRT_2;
    assert!(near(g, [(100.0 - h) / 200.0, (50.0 + h) / 100.0, (100.0 + h) / 200.0, (50.0 - h) / 100.0]), "{g:?}");
    // Radial: CSS's ellipse (farthest-corner) is box-shaped, √2 × the farthest side.
    let r = Quad::solid(0.0, 0.0, 200.0, 100.0, [0; 3], 1.0).radial([0.5, 0.3], [9; 3], 1.0).instance();
    assert_eq!(r.meta[2], FILL_RADIAL);
    let s2 = std::f32::consts::SQRT_2;
    assert!(near(r.geo, [0.5, 0.3, 0.5 * s2, 0.7 * s2]), "{:?}", r.geo);
    assert_eq!(r.fill[0], -1.0, "no middle stop");
    // A circle reaching the farthest corner, and one of 50 px, are round on a wide box.
    let c = Quad::solid(0.0, 0.0, 200.0, 100.0, [0; 3], 1.0).radial([0.0, 0.0], [9; 3], 1.0).reach(Reach::CoverCircle).instance().geo;
    let far = (200.0f32 * 200.0 + 100.0 * 100.0).sqrt();
    assert!(near(c, [0.0, 0.0, far / 200.0, far / 100.0]), "{c:?}");
    let c = Quad::solid(0.0, 0.0, 200.0, 100.0, [0; 3], 1.0).radial([0.5, 0.5], [9; 3], 1.0).reach(Reach::Circle(50.0)).instance().geo;
    assert!(near(c, [0.5, 0.5, 0.25, 0.5]));
    // A fade (scaling tint[3]) scales every stop.
    let mut faded = q.clone();
    faded.tint[3] *= 0.5;
    let f = faded.instance();
    assert_eq!([unpack(f.stops[0])[3], unpack(f.stops[1])[3], unpack(f.stops[2])[3]], [64, 128, 128]);
    // Setting it again keeps the first stop, the middle and the span.
    let again = q.clone().linear(90.0, [1, 2, 3], 1.0).gradient.unwrap();
    assert_eq!((again.from, again.mid, again.span, again.to), (q.gradient.unwrap().from, q.gradient.unwrap().mid, [0.1, 0.9], [1.0 / 255.0, 2.0 / 255.0, 3.0 / 255.0, 1.0]));
    // Feathering works with or without a gradient; segments carry none.
    assert_eq!(Quad::outline(0.0, 0.0, 9.0, 9.0, 2.0, 3.0, 0.0, [0; 3], 1.0).feather().instance().fill, [0.0, 0.0, 0.0, 1.0]);
    let seg = Quad::segment([0.0, 0.0], [5.0, 0.0], Stroke::new(1.0), [0; 3], 0.5).linear(90.0, [9; 3], 1.0);
    assert_eq!((seg.gradient, seg.tint[3]), (None, 0.5));
    assert_eq!((seg.instance().meta[2], seg.instance().stops), (END_BUTT, [0; 4]));
    // The die's rippled dots too, whichever comes first.
    let dots = Quad::solid(0.0, 0.0, 9.0, 9.0, [0; 3], 0.6);
    assert_eq!(dots.clone().rippled().linear(90.0, [9; 3], 1.0).instance(), dots.clone().rippled().instance());
    assert_eq!(dots.clone().linear(90.0, [9; 3], 1.0).rippled().instance(), dots.rippled().instance());
}

#[test]
fn segments_pack_their_ends_and_dashes() {
    let quads = polyline(&[[0.0, 0.0], [10.0, 0.0], [10.0, 10.0]], Stroke::new(2.0).cap(Cap::Round).dashed(3.0, 1.0).moving(4.0).hollow(0.5), [0; 3], 1.0);
    let (a, b) = (quads[0].instance(), quads[1].instance());
    assert_eq!(a.rect, [0.0, 0.0, 10.0, 0.0]);
    assert_eq!(a.shape, [2.0, 3.0, 1.0, 0.0]);
    assert_eq!(a.seg, [END_ROUND, END_JOIN, 4.0, 0.5]);
    assert_eq!(b.seg[0], END_JOIN);
    assert_eq!([a.join[2], a.join[3]], [b.join[0], b.join[1]]);
    assert_eq!(a.meta, [1.0, 0.0, END_ROUND, 0.0]);
    // A dash with no gap is drawn solid.
    let solid = Quad::segment([0.0, 0.0], [1.0, 0.0], Stroke::new(1.0).dashed(3.0, 0.0), [0; 3], 1.0).instance();
    assert_eq!(solid.shape[2], 0.0);
    // The box around it is for hit tests and covers the caps.
    assert_eq!(quads[0].rect, [-3.0, -3.0, 16.0, 6.0]);
}

#[test]
fn cameras_and_globals() {
    assert_eq!(Camera::about([100.0, 50.0], 2.0).apply([100.0, 50.0]), [100.0, 50.0]);
    assert_eq!(Camera::about([0.0, 0.0], 4.0).apply([1.0, 2.0]), [4.0, 8.0]);
    let view = View { time: 1.5, cameras: [Camera { scale: 2.0, offset: [3.0, 4.0] }, Camera::IDENTITY, Camera::IDENTITY], ..View::default() };
    let g = globals(800, 600, &view);
    assert_eq!(&g[..8], &[800.0, 600.0, 1.5, 0.0, 1.0, 0.0, 0.0, 0.0]);
    assert_eq!(&g[8..12], &[2.0, 3.0, 4.0, 0.0]);
    // No ripple: no rings and nothing to lift.
    let at = 4 + 4 * (CAMERAS + 1);
    assert_eq!((g[at], g[at + 1], g[at + 14]), (0.0, 0.0, 0.0));
    // A ripple: its count, strength, grid, wake and first ring, in place.
    let mut rings = [[0.0; 4]; RINGS];
    rings[0] = [10.0, 20.0, 30.0, 0.5];
    let ripple = Ripple { rings, count: 1, wake: [5.0, 6.0, 0.25], k: 0.5, scale: 2.0, colour: [255, 255, 255], gain: 0.55, grid: [1.0, 2.0, 28.0, 10.0, 8.0] };
    let g = globals(800, 600, &View { ripple, ..View::default() });
    assert_eq!(&g[at..at + 4], &[1.0, 0.5, 2.0, 8.0]);
    assert_eq!(&g[at + 4..at + 8], &[1.0, 1.0, 1.0, 0.55]);
    assert_eq!(&g[at + 8..at + 12], &[1.0, 2.0, 28.0, 10.0]);
    assert_eq!(&g[at + 12..at + 15], &[5.0, 6.0, 0.25]);
    assert_eq!(&g[at + 16..at + 20], &[10.0, 20.0, 30.0, 0.5]);
    assert_eq!(Quad::solid(0.0, 0.0, 1.0, 1.0, [0; 3], 1.0).rippled().instance().meta[3], 1.0);
    // Strength 0 (Off) sends nothing, whatever is left of the rings.
    let off = globals(800, 600, &View { ripple: Ripple { k: 0.0, ..ripple }, ..View::default() });
    assert_eq!((off[at], off[at + 14]), (0.0, 0.0));
    let mut quads = vec![Quad::solid(0.0, 0.0, 1.0, 1.0, [0; 3], 1.0); 3];
    on_camera(&mut quads[1..], 3);
    assert_eq!(quads.iter().map(|q| q.camera).collect::<Vec<_>>(), vec![0, 3, 3]);
}

use crate::shared_gpu::test_gpu as gpu;

fn pixel(pixels: &[u8], width: u32, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * width + x) * 4) as usize;
    [pixels[i], pixels[i + 1], pixels[i + 2], pixels[i + 3]]
}

#[test]
fn see_through_joins_have_no_seams() {
    let Some(mut gpu) = gpu() else { return };
    let (w, h) = (120, 120);
    // 90° and 45° turns, 8 wide, half see-through.
    let quads = [
        polyline(&[[10.0, 20.5], [60.5, 20.5], [60.5, 100.0]], Stroke::new(8.0), [255, 255, 255], 0.5),
        polyline(&[[70.0, 20.0], [90.0, 20.0], [110.0, 40.0], [110.0, 100.0]], Stroke::new(8.0), [255, 255, 255], 0.5),
    ]
    .concat();
    let pixels = gpu.draw_to_pixels(w, h, [0, 0, 0], &quads).unwrap();
    let body = pixel(&pixels, w, 30, 20);
    assert!(body[0] > 100 && body[0] < 255, "{body:?}");
    // Every pixel inside the 90° corner square is the body's colour:
    // nothing drawn twice, nothing missed.
    for y in 17..24 {
        for x in 57..64 {
            assert_eq!(pixel(&pixels, w, x, y), body, "at {x},{y}");
        }
    }
    // Along the 45° route's middle and a pixel either side, through
    // both joins.
    let middle = (75..90).map(|x| (x, 20)).chain((0..20).map(|k| (90 + k, 20 + k))).chain((40..95).map(|y| (110, y)));
    for (x, y) in middle {
        for (dx, dy) in [(0, 0), (1, -1), (-1, 1)] {
            let (x, y) = ((x + dx) as u32, (y + dy) as u32);
            assert_eq!(pixel(&pixels, w, x, y), body, "at {x},{y}");
        }
    }
}

#[test]
fn cameras_move_only_their_quads() {
    let Some(mut gpu) = gpu() else { return };
    let (w, h) = (64, 64);
    let quads = [Quad::solid(2.0, 2.0, 4.0, 4.0, [255, 0, 0], 1.0), Quad::solid(2.0, 2.0, 4.0, 4.0, [0, 255, 0], 1.0).with_camera(1)];
    let view = View { time: 0.0, cameras: [Camera { scale: 4.0, offset: [20.0, 30.0] }, Camera::IDENTITY, Camera::IDENTITY], ..View::default() };
    let pixels = gpu.draw_to_pixels_view(w, h, [0, 0, 0], &quads, &view).unwrap();
    assert_eq!(pixel(&pixels, w, 3, 3), [255, 0, 0, 255], "slot 0 stays put");
    // 2..6 at 4× plus 20, 30: x 28..44, y 38..54.
    assert_eq!(pixel(&pixels, w, 28, 38), [0, 255, 0, 255]);
    assert_eq!(pixel(&pixels, w, 43, 53), [0, 255, 0, 255]);
    assert_eq!(pixel(&pixels, w, 44, 54), [0, 0, 0, 255]);
    assert_eq!(pixel(&pixels, w, 27, 37), [0, 0, 0, 255]);
    // draw() is draw_view() with no cameras: the green box sits on the red one.
    let plain = gpu.draw_to_pixels(w, h, [0, 0, 0], &quads).unwrap();
    assert_eq!(pixel(&plain, w, 3, 3), [0, 255, 0, 255]);
    assert_eq!(pixel(&plain, w, 30, 40), [0, 0, 0, 255]);
}

#[test]
fn a_clip_cuts_a_quad_and_moves_with_its_camera() {
    let Some(mut gpu) = gpu() else { return };
    let (w, h) = (64, 64);
    // A 20×20 box shown only in its top 8 rows.
    let quads = [Quad::solid(4.0, 4.0, 20.0, 20.0, [255, 0, 0], 1.0).clipped(4.0, 4.0, 20.0, 8.0), Quad::solid(2.0, 2.0, 4.0, 4.0, [0, 255, 0], 1.0).clipped(2.0, 2.0, 2.0, 4.0).with_camera(1)];
    let view = View { time: 0.0, cameras: [Camera { scale: 4.0, offset: [30.0, 30.0] }, Camera::IDENTITY, Camera::IDENTITY], ..View::default() };
    let pixels = gpu.draw_to_pixels_view(w, h, [0, 0, 0], &quads, &view).unwrap();
    assert_eq!(pixel(&pixels, w, 10, 5), [255, 0, 0, 255]);
    assert_eq!(pixel(&pixels, w, 10, 11), [255, 0, 0, 255]);
    assert_eq!(pixel(&pixels, w, 10, 12), [0, 0, 0, 255], "cut below the clip");
    // On the camera, x 38..54 drawn, but the clip (2..4 → 38..46) keeps the left half.
    assert_eq!(pixel(&pixels, w, 40, 40), [0, 255, 0, 255]);
    assert_eq!(pixel(&pixels, w, 50, 40), [0, 0, 0, 255], "the clip moved with the camera");
    assert_eq!(Quad::solid(0.0, 0.0, 1.0, 1.0, [0; 3], 1.0).instance().clip, NO_CLIP);
}

#[test]
fn a_multiplied_quad_keeps_black_black_and_tints_white_as_over_does() {
    let Some(mut gpu) = gpu() else { return };
    let (w, h) = (40, 8);
    let marker = [245, 214, 74];
    // Black print on the left half, white paper on the right; a marker
    // tint at 0.45 multiplied over both, twice over x 10..30 (clipped off
    // past x 25); a plain one over black at x 30..40; then a plain red
    // box, so the plain pipeline comes back.
    let quads = [
        Quad::solid(0.0, 0.0, 20.0, 8.0, [0, 0, 0], 1.0),
        Quad::solid(20.0, 0.0, 20.0, 8.0, [255, 255, 255], 1.0),
        Quad::solid(0.0, 0.0, 30.0, 8.0, marker, 0.45).multiply(),
        Quad::solid(10.0, 0.0, 20.0, 8.0, marker, 0.45).multiply().clipped(10.0, 0.0, 15.0, 8.0),
        Quad::solid(30.0, 0.0, 10.0, 4.0, marker, 0.45),
        Quad::solid(30.0, 4.0, 10.0, 4.0, [255, 0, 0], 1.0),
    ];
    let pixels = gpu.draw_to_pixels(w, h, [0, 0, 0], &quads).unwrap();
    assert_eq!(pixel(&pixels, w, 5, 2), [0, 0, 0, 255], "black under one tint stays black");
    assert_eq!(pixel(&pixels, w, 15, 2), [0, 0, 0, 255], "and under two");
    let over = gpu.draw_to_pixels(1, 1, [255, 255, 255], &[Quad::solid(0.0, 0.0, 1.0, 1.0, marker, 0.45)]).unwrap();
    let one = pixel(&pixels, w, 27, 2);
    assert!((0..3).all(|i| (one[i] as i32 - over[i] as i32).abs() <= 1), "on white one tint is the plain tint: {one:?} {over:?}");
    let two = pixel(&pixels, w, 22, 2);
    assert!((0..3).all(|i| two[i] <= one[i]) && two[2] + 20 < one[2], "two tints darker than one: {two:?} {one:?}");
    assert!(pixel(&pixels, w, 35, 2)[0] > 60, "a plain tint over black is not black");
    assert_eq!(pixel(&pixels, w, 35, 6), [255, 0, 0, 255], "the plain pipeline comes back");
}

#[test]
fn dashes_move_with_time_unless_still() {
    let Some(mut gpu) = gpu() else { return };
    let (w, h) = (64, 8);
    let moving = Quad::segment([0.0, 4.0], [64.0, 4.0], Stroke::new(2.0).dashed(4.0, 4.0).moving(2.0), [255, 255, 255], 1.0);
    let still = Quad::segment([0.0, 4.0], [64.0, 4.0], Stroke::new(2.0).dashed(4.0, 4.0), [255, 255, 255], 1.0);
    let at = |gpu: &mut Gpu, quad: &Quad, time: f32| {
        let pixels = gpu.draw_to_pixels_view(w, h, [0, 0, 0], std::slice::from_ref(quad), &View { time, ..View::default() }).unwrap();
        (0..w).map(|x| pixel(&pixels, w, x, 4)[0] > 127).collect::<Vec<bool>>()
    };
    let (m0, m1) = (at(&mut gpu, &moving, 0.0), at(&mut gpu, &moving, 1.0));
    // Dashes on 0..4, 8..12…; a second later 2 pixels on.
    assert!(m0[0] && m0[3] && !m0[4] && !m0[7] && m0[8]);
    assert!(!m1[1] && m1[2] && m1[5] && !m1[6] && m1[10]);
    assert_eq!(at(&mut gpu, &still, 0.0), at(&mut gpu, &still, 1.0));
}

#[test]
fn the_ripple_lifts_and_nudges_dots_only_where_it_passes() {
    let Some(mut gpu) = gpu() else { return };
    // Four cells of the die's dots (14 px apart, 4 px squares at 5).
    let (w, h) = (56u32, 14u32);
    let picture = gpu.picture(&[crate::silicon::fill_mask(w, h, 1.0)]);
    let grey = [100, 100, 100];
    let fill = Quad::picture(0.0, 0.0, w as f32, h as f32, &picture, grey, 1.0).rippled();
    let plain = gpu.draw_to_pixels(w, h, [0, 0, 0], std::slice::from_ref(&fill)).unwrap();
    assert_eq!(pixel(&plain, w, 6, 6)[0], 100, "no ripple: the dot as it was");
    // A ring centred left of the first dot, its band on the first two
    // dots' centres (7 and 21); none on the last (49).
    let mut rings = [[0.0; 4]; RINGS];
    rings[0] = [0.0, 7.0, 14.0, 1.0];
    let ripple = Ripple { rings, count: 1, k: 1.0, scale: 1.0, colour: [255, 255, 255], gain: 0.55, grid: [0.0, 0.0, 14.0, 5.0, 4.0], ..Ripple::default() };
    let lit = gpu.draw_to_pixels_view(w, h, [0, 0, 0], std::slice::from_ref(&fill), &View { ripple, ..View::default() }).unwrap();
    let brightest = |pixels: &[u8], x0: u32| (x0..x0 + 14).flat_map(|x| (0..h).map(move |y| (x, y))).map(|(x, y)| pixel(pixels, w, x, y)[0]).max().unwrap();
    assert!(brightest(&lit, 14) > 130, "the dot on the ring brightens: {}", brightest(&lit, 14));
    assert_eq!(brightest(&lit, 42), 100, "the dot it hasn't reached stays");
    // Nudged outward (right, away from the centre): its right edge moves on.
    let right_edge = |pixels: &[u8]| (14..28).rev().find(|x| pixel(pixels, w, *x, 7)[0] > 40).unwrap();
    assert!(right_edge(&lit) > right_edge(&plain), "{} vs {}", right_edge(&lit), right_edge(&plain));
    // Every dot stays inside its own cell.
    for x in [0u32, 13, 14, 27, 28, 41] {
        for y in 0..h {
            assert_eq!(pixel(&lit, w, x, y)[0], 0, "a cell's edge stays empty at {x},{y}");
        }
    }
}

#[test]
fn a_tiled_picture_repeats_across_its_box() {
    let Some(mut gpu) = gpu() else { return };
    // A 4 × 4 tile: red on the left half, green on the right.
    let mut tile = Bitmap::filled(4, 4, [255, 0, 0, 255]);
    for y in 0..4 {
        for x in 2..4 {
            let at = ((y * 4 + x) * 4) as usize;
            tile.data[at..at + 4].copy_from_slice(&[0, 255, 0, 255]);
        }
    }
    let picture = gpu.tile(&tile);
    let (w, h) = (32, 8);
    let quads = [Quad::tiled(0.0, 0.0, 16.0, 4.0, &picture, 4.0, [255, 255, 255], 1.0)];
    let pixels = gpu.draw_to_pixels(w, h, [0, 0, 0], &quads).unwrap();
    for x in 0..16 {
        let want = if x % 4 < 2 { [255, 0, 0, 255] } else { [0, 255, 0, 255] };
        assert_eq!(pixel(&pixels, w, x, 1), want, "tile repeats at x {x}");
    }
    assert_eq!(pixel(&pixels, w, 20, 1), [0, 0, 0, 255], "nothing past the box");
    // At 2× on a camera the tiles grow with it.
    let view = View { cameras: [Camera { scale: 2.0, offset: [0.0, 0.0] }, Camera::IDENTITY, Camera::IDENTITY], ..View::default() };
    let pixels = gpu.draw_to_pixels_view(w, h, [0, 0, 0], &[quads[0].clone().with_camera(1)], &view).unwrap();
    assert_eq!(pixel(&pixels, w, 2, 1), [255, 0, 0, 255]);
    assert_eq!(pixel(&pixels, w, 5, 1), [0, 255, 0, 255]);
    assert_eq!(pixel(&pixels, w, 9, 1), [255, 0, 0, 255]);
}

#[test]
fn a_linear_gradient_ramps_as_css_does() {
    let Some(mut gpu) = gpu() else { return };
    let (w, h) = (8u32, 256u32);
    // Black to white down 256 rows: each row's centre is (y + ½) / 256 of the way.
    let quads = [Quad::solid(0.0, 0.0, w as f32, h as f32, [0; 3], 1.0).linear(180.0, [255; 3], 1.0)];
    let pixels = gpu.draw_to_pixels(w, h, [255, 0, 0], &quads).unwrap();
    for y in 0..h {
        let want = (y as f32 + 0.5) / h as f32 * 255.0;
        for x in 0..w {
            let p = pixel(&pixels, w, x, y);
            // Within the dither's half step, plus the GPU's own sRGB rounding.
            assert!((p[0] as f32 - want).abs() <= 1.5, "row {y}: {p:?}, want {want}");
            assert_eq!((p[0], p[1], p[2]), (p[1], p[2], p[0]), "grey at {x},{y}");
        }
    }
    // 90°: across instead; and a middle stop holds its colour at its place.
    let quads = [Quad::solid(0.0, 0.0, 200.0, 4.0, [0, 0, 0], 1.0).linear(90.0, [0, 0, 200], 1.0).mid(0.25, [0, 200, 0], 1.0)];
    let pixels = gpu.draw_to_pixels(200, 4, [0, 0, 0], &quads).unwrap();
    let at = pixel(&pixels, 200, 50, 1);
    assert!(at[1] >= 198 && at[0] <= 1 && at[2] <= 2, "the middle stop at 25%: {at:?}");
    let end = pixel(&pixels, 200, 199, 1);
    assert!(end[2] >= 198 && end[1] <= 3, "{end:?}");
}

#[test]
fn a_slow_dark_gradient_is_dithered_not_banded() {
    let Some(mut gpu) = gpu() else { return };
    // #241507 to #140c04 across 640 px: red falls 16 levels, one each 40 px.
    let (w, h) = (640u32, 32u32);
    let quads = [Quad::solid(0.0, 0.0, w as f32, h as f32, [0x24, 0x15, 0x07], 1.0).linear(90.0, [0x14, 0x0c, 0x04], 1.0)];
    let pixels = gpu.draw_to_pixels(w, h, [0, 0, 0], &quads).unwrap();
    for x in (0..w).step_by(8) {
        let want = 36.0 - 16.0 * (x as f32 + 0.5) / w as f32;
        let reds: Vec<f32> = (0..h).map(|y| pixel(&pixels, w, x, y)[0] as f32).collect();
        let mean = reds.iter().sum::<f32>() / h as f32;
        // Each pixel within a step of the true value; the column's average close to it.
        assert!(reds.iter().all(|r| (r - want).abs() <= 1.5), "column {x}: {reds:?}, want {want}");
        assert!((mean - want).abs() < 0.3, "column {x}: mean {mean}, want {want}");
    }
    // Midway between two levels the noise mixes both, so there's no hard step.
    let x = 20 + 40 * 5;
    let mut levels: Vec<u8> = (0..h).map(|y| pixel(&pixels, w, x, y)[0]).collect();
    levels.sort();
    levels.dedup();
    assert!(levels.len() >= 2, "column {x} is one flat level: {levels:?}");
}

#[test]
fn a_radial_gradient_follows_the_box() {
    let Some(mut gpu) = gpu() else { return };
    let (w, h) = (200u32, 100u32);
    // Inner white to black at the radii (half the width and height): an ellipse.
    let quads = [Quad::solid(0.0, 0.0, w as f32, h as f32, [255; 3], 1.0).radial([0.5, 0.5], [0; 3], 1.0).reach(Reach::Box(0.5, 0.5))];
    let pixels = gpu.draw_to_pixels(w, h, [0, 0, 255], &quads).unwrap();
    assert!(pixel(&pixels, w, 100, 50)[0] >= 250, "white in the middle");
    // Halfway out along each axis: the same grey (the ellipse's shape), ≈ 50%.
    let (across, down) = (pixel(&pixels, w, 150, 50)[0], pixel(&pixels, w, 100, 75)[0]);
    assert!((across as i32 - down as i32).abs() <= 3 && (122..=132).contains(&across), "{across} {down}");
    assert!(pixel(&pixels, w, 0, 0)[..3].iter().all(|v| *v <= 1), "past the radii the last stop carries on (dithered)");
}

#[test]
fn gradients_tint_pictures_and_feather_outlines() {
    let Some(mut gpu) = gpu() else { return };
    // A picture: left half red, right half white; tinted by a black-to-white ramp down it.
    let mut bitmap = Bitmap::filled(2, 1, [255, 0, 0, 255]);
    bitmap.data[4..8].copy_from_slice(&[255, 255, 255, 255]);
    let picture = gpu.picture(&[bitmap]);
    let quads = [Quad::picture(0.0, 0.0, 32.0, 64.0, &picture, [0; 3], 1.0).linear(180.0, [255; 3], 1.0)];
    let pixels = gpu.draw_to_pixels(32, 64, [0, 0, 0], &quads).unwrap();
    let (top, bottom) = (pixel(&pixels, 32, 28, 1), pixel(&pixels, 32, 28, 62));
    assert!(top[0] <= 8 && bottom[0] >= 247 && bottom[1] >= 247, "{top:?} {bottom:?}");
    let red = pixel(&pixels, 32, 2, 62);
    assert!(red[0] >= 247 && red[1] <= 1, "the picture's own colour, tinted: {red:?}");
    // A feathered outline 10 wide on a 40 box: full at the edge, half at 5 in, gone at 10.
    let quads = [Quad::outline(0.0, 0.0, 40.0, 40.0, 0.01, 10.0, 0.0, [255; 3], 1.0).feather()];
    let pixels = gpu.draw_to_pixels(40, 40, [0, 0, 0], &quads).unwrap();
    let level = |x: u32| pixel(&pixels, 40, x, 20)[0];
    assert!(level(0) >= 250, "{}", level(0));
    // Coverage ½ of white over black is mid-grey in sRGB (about 188).
    assert!((170..=205).contains(&level(4)) || (170..=205).contains(&level(5)), "{} {}", level(4), level(5));
    assert_eq!(level(11), 0);
    assert_eq!(level(20), 0);
}

#[test]
fn gradients_stay_put_on_a_camera_and_under_a_clip() {
    let Some(mut gpu) = gpu() else { return };
    let ramp = Quad::solid(0.0, 0.0, 16.0, 16.0, [0; 3], 1.0).linear(90.0, [255; 3], 1.0);
    let view = View { cameras: [Camera { scale: 4.0, offset: [0.0, 0.0] }, Camera::IDENTITY, Camera::IDENTITY], ..View::default() };
    let quads = [ramp.clone().with_camera(1).clipped(0.0, 0.0, 8.0, 16.0)];
    let pixels = gpu.draw_to_pixels_view(64, 64, [0, 0, 255], &quads, &view).unwrap();
    // 4×: 64 px wide, a quarter of the way is x 16, ¼ grey; the clip keeps x < 32.
    let quarter = pixel(&pixels, 64, 16, 30)[0];
    assert!((63..=68).contains(&quarter), "{quarter}");
    assert_eq!(pixel(&pixels, 64, 40, 30), [0, 0, 255, 255], "clipped");
}

#[test]
fn small_shapes_are_crisp() {
    let Some(mut gpu) = gpu() else { return };
    let (w, h) = (32, 32);
    let quads = [Quad::square(8.0, 8.0, 4.0, [255, 255, 255], 1.0), Quad::square_outline(20.0, 20.0, 6.0, 1.0, [255, 255, 255], 1.0)];
    let pixels = gpu.draw_to_pixels(w, h, [0, 0, 0], &quads).unwrap();
    for y in 0..h {
        for x in 0..w {
            let v = pixel(&pixels, w, x, y)[0];
            assert!(v == 0 || v == 255, "a soft pixel at {x},{y}: {v}");
        }
    }
    assert_eq!(pixel(&pixels, w, 6, 6)[0], 255);
    assert_eq!(pixel(&pixels, w, 17, 17)[0], 255, "outline corner");
    assert_eq!(pixel(&pixels, w, 19, 19)[0], 0, "outline middle");
}
