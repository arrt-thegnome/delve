//! The renderer's test cards: `delve shot --shapes` and `--fills`.

use super::lines::distance;
use super::{along, broken, meander, on_camera, polyline, snap_line, zigzag, Camera, Cap, Quad, Reach, Stroke, View};

/// `delve shot --shapes`: every kind of shape on one card, for checking the
/// renderer by eye at 1440×900 (`s` is the UI scale, `time` the clock in
/// seconds). Left: unscaled shapes. Right: one small cluster drawn plain,
/// then on cameras at 1×, 2× and 4×. Returns the quads, the view and the
/// background colour.
pub fn shapes_card(s: f32, time: f32) -> (Vec<Quad>, View, [u8; 3]) {
    const BG: [u8; 3] = [16, 19, 26];
    const DIE: [u8; 3] = [27, 32, 44];
    const INK: [u8; 3] = [222, 228, 238];
    const COPPER: [u8; 3] = [214, 160, 90];
    const AGENT: [u8; 3] = [167, 139, 250];
    const GREY: [u8; 3] = [122, 130, 148];
    const WHITE: [u8; 3] = [255, 255, 255];
    let p = |x: f32, y: f32| [x * s, y * s];
    let pts = |list: &[(f32, f32)], dx: f32, dy: f32| list.iter().map(|&(x, y)| p(x + dx, y + dy)).collect::<Vec<_>>();
    let mut q: Vec<Quad> = Vec::new();

    // Rows 1 and 2: 90° and 45° routes, opaque then see-through (overdraw
    // would show as darker joins), with vias on the first.
    let right_angles = [(40.0, 40.0), (180.0, 40.0), (180.0, 110.0), (300.0, 110.0), (300.0, 60.0)];
    let diagonal = [(40.0, 150.0), (110.0, 150.0), (160.0, 200.0), (240.0, 200.0), (240.0, 250.0), (290.0, 300.0)];
    for (dx, alpha) in [(0.0, 1.0), (330.0, 0.5)] {
        q.extend(polyline(&pts(&right_angles, dx, 0.0), Stroke::new(8.0 * s), COPPER, alpha));
        q.extend(polyline(&pts(&diagonal, dx, 0.0), Stroke::new(8.0 * s).cap(Cap::Square), INK, alpha));
    }
    for k in 0..4 {
        let at = along(p(40.0, 40.0), p(180.0, 40.0), (k + 1) as f32 / 5.0, 0.0);
        q.push(Quad::square(at[0], at[1], 3.8 * s, DIE, 1.0));
    }

    // Row 3: dashed routes, the pattern running on through the joins, and dots.
    let route = [(40.0, 330.0), (120.0, 330.0), (160.0, 370.0), (260.0, 370.0), (260.0, 330.0), (330.0, 330.0)];
    q.extend(polyline(&pts(&route, 0.0, 0.0), Stroke::new(1.6 * s).dashed(4.0 * s, 3.0 * s), GREY, 1.0));
    q.extend(polyline(&pts(&route, 330.0, 0.0), Stroke::new(2.4 * s).dashed(6.0 * s, 4.0 * s), INK, 1.0));
    q.extend(polyline(&pts(&route, 0.0, 60.0), Stroke::new(2.4 * s).cap(Cap::Round).dashed(0.0, 5.0 * s), INK, 1.0));
    q.extend(polyline(&pts(&route, 330.0, 60.0), Stroke::new(4.0 * s).cap(Cap::Square).dashed(4.0 * s, 6.0 * s), COPPER, 0.6));

    // Row 4: resistors (zigzag at 45°, the mockup's serpentine) and a fuse.
    q.extend(polyline(&zigzag(p(40.0, 470.0), p(300.0, 470.0), 6.0 * s, 5), Stroke::new(2.4 * s), INK, 1.0));
    q.extend(polyline(&meander(p(330.0, 470.0), p(620.0, 470.0), 4.4 * s, 5), Stroke::new(2.4 * s), INK, 1.0));
    // The same at an angle, with a hollow and a dashed one beside them.
    q.extend(polyline(&zigzag(p(800.0, 870.0), p(980.0, 700.0), 5.0 * s, 4), Stroke::new(2.0 * s), COPPER, 1.0));
    q.extend(polyline(&meander(p(900.0, 880.0), p(1100.0, 720.0), 5.0 * s, 5), Stroke::new(2.0 * s), INK, 1.0));
    q.extend(polyline(&pts(&[(1140.0, 700.0), (1140.0, 760.0), (1200.0, 820.0), (1300.0, 820.0), (1360.0, 760.0)], 0.0, 0.0), Stroke::new(9.0 * s).hollow(2.0 * s), AGENT, 0.6));
    q.extend(polyline(&pts(&[(1140.0, 860.0), (1240.0, 860.0), (1270.0, 830.0), (1400.0, 830.0)], 0.0, 0.0), Stroke::new(1.0 * s).dashed(3.0 * s, 2.0 * s), INK, 1.0));
    let (a, b) = (p(360.0, 540.0), p(620.0, 510.0));
    let [(a0, a1), (b0, b1)] = broken(a, b, 0.28 * distance(a, b));
    q.push(Quad::segment(a0, a1, Stroke::new(3.0 * s), GREY, 1.0));
    q.push(Quad::segment(b0, b1, Stroke::new(3.0 * s), GREY, 1.0));
    let (n0, n1) = (along(a, b, 0.43, 0.0), along(a, b, 0.57, 0.0));
    q.push(Quad::segment(a1, n0, Stroke::new(1.4 * s), GREY, 1.0));
    q.push(Quad::segment(n1, b0, Stroke::new(1.4 * s), GREY, 1.0));
    for side in [2.6 * s, -2.6 * s] {
        q.push(Quad::segment(n0, along(a, b, 0.47, side), Stroke::new(1.1 * s), GREY, 1.0));
        q.push(Quad::segment(n1, along(a, b, 0.53, side), Stroke::new(1.1 * s), GREY, 1.0));
    }

    // Row 5: hollow routes (the agent's proposal), open and closed ends,
    // see-through.
    let proposal = [(40.0, 580.0), (130.0, 580.0), (180.0, 630.0), (300.0, 630.0), (300.0, 680.0)];
    q.extend(polyline(&pts(&proposal, 0.0, 0.0), Stroke::new(9.0 * s).hollow(2.25 * s), AGENT, 0.9));
    q.extend(polyline(&pts(&proposal, 330.0, 0.0), Stroke::new(9.0 * s).cap(Cap::Square).hollow(2.25 * s), AGENT, 0.9));

    // Row 6: caps (butt, square, round) level and at 30°, and thin lines.
    for (k, cap) in [Cap::Butt, Cap::Square, Cap::Round].into_iter().enumerate() {
        let x = 60.0 + k as f32 * 90.0;
        q.push(Quad::segment(p(x, 720.0), p(x + 50.0, 720.0), Stroke::new(10.0 * s).cap(cap), INK, 1.0));
        q.push(Quad::segment(p(x, 760.0), p(x + 43.3, 785.0), Stroke::new(10.0 * s).cap(cap), INK, 1.0));
        // Where the line starts and ends, to see what the cap adds.
        for at in [p(x, 720.0), p(x + 50.0, 720.0)] {
            q.push(Quad::square(at[0], at[1], 1.0, AGENT, 1.0));
        }
    }
    let y = snap_line(720.0 * s, 1.0);
    q.push(Quad::segment([340.0 * s, y], [420.0 * s, y], Stroke::new(1.0), INK, 1.0));
    let x = snap_line(440.0 * s, 1.0);
    q.push(Quad::segment([x, 700.0 * s], [x, 790.0 * s], Stroke::new(1.0), INK, 1.0));
    q.push(Quad::segment(p(460.0, 700.0), p(550.0, 790.0), Stroke::new(1.0), INK, 1.0));
    q.push(Quad::segment(p(570.0, 700.0), p(620.0, 790.0), Stroke::new(1.0), INK, 1.0));

    // Row 7: pads, vias, pins: filled and outlined squares and circles.
    for (k, size) in [3.0, 4.0, 5.0, 6.0, 8.0].into_iter().enumerate() {
        let x = (60.0 + k as f32 * 24.0) * s;
        q.push(Quad::square(x, 830.0 * s, size * s, INK, 1.0));
        q.push(Quad::square_outline(x, 852.0 * s, size * s, 1.0 * s, INK, 1.0));
        q.push(Quad::circle(x + 140.0 * s, 830.0 * s, size * s, COPPER, 1.0));
        q.push(Quad::ring(x + 140.0 * s, 852.0 * s, size * s, 1.0 * s, COPPER, 1.0));
    }

    // Row 8: moving pulses on a bus, beside the same dashes held still.
    let bus = [(360.0, 830.0), (440.0, 830.0), (470.0, 860.0), (620.0, 860.0)];
    q.extend(polyline(&pts(&bus, 0.0, 0.0), Stroke::new(3.0 * s), COPPER, 1.0));
    q.extend(polyline(&pts(&bus, 0.0, 0.0), Stroke::new(3.0 * s).dashed(8.0 * s, 52.0 * s).moving(60.0), WHITE, 0.6));
    q.extend(polyline(&pts(&bus, 0.0, -30.0), Stroke::new(3.0 * s).dashed(8.0 * s, 52.0 * s).phase(-20.0 * s), GREY, 1.0));

    // Right: one cluster, plain, then on cameras 1 (1×), 2 (2×) and 3 (4×).
    let cluster = |slot: u8| {
        let mut c = vec![Quad::rounded(0.0, 0.0, 120.0 * s, 80.0 * s, 4.0 * s, DIE, 1.0), Quad::outline(0.0, 0.0, 120.0 * s, 80.0 * s, 4.0 * s, 1.5 * s, 0.0, INK, 1.0)];
        c.extend(polyline(&pts(&[(10.0, 20.0), (40.0, 20.0), (60.0, 40.0), (110.0, 40.0)], 0.0, 0.0), Stroke::new(4.0 * s), COPPER, 1.0));
        c.push(Quad::square(25.0 * s, 20.0 * s, 2.0 * s, DIE, 1.0));
        c.push(Quad::square(85.0 * s, 40.0 * s, 2.0 * s, DIE, 1.0));
        c.extend(polyline(&pts(&[(10.0, 65.0), (50.0, 65.0), (60.0, 55.0), (110.0, 55.0)], 0.0, 0.0), Stroke::new(1.0 * s).dashed(3.0 * s, 2.0 * s).moving(10.0), GREY, 1.0));
        c.extend(polyline(&pts(&[(10.0, 8.0), (110.0, 8.0)], 0.0, 0.0), Stroke::new(5.0 * s).hollow(1.25 * s), AGENT, 1.0));
        c.push(Quad::circle(110.0 * s, 70.0 * s, 4.0 * s, COPPER, 1.0));
        on_camera(&mut c, slot);
        c.push(Quad::ring(100.0 * s, 70.0 * s, 5.0 * s, 1.0 * s, INK, 1.0).with_camera(slot));
        c
    };
    let mut plain = cluster(0);
    for quad in &mut plain {
        // Moved by hand to sit beside camera 1's copy.
        quad.rect[0] += 780.0 * s;
        quad.rect[1] += 40.0 * s;
        if let Some(seg) = &mut quad.segment {
            for point in [&mut seg.from, &mut seg.to] {
                point[0] += 780.0 * s;
                point[1] += 40.0 * s;
            }
        }
    }
    q.extend(plain);
    for slot in 1..=3 {
        q.extend(cluster(slot));
    }
    let view = View {
        time,
        cameras: [
            Camera { scale: 1.0, offset: [930.0 * s, 40.0 * s] },
            Camera { scale: 2.0, offset: [780.0 * s, 150.0 * s] },
            Camera { scale: 4.0, offset: [780.0 * s, 330.0 * s] },
        ],
        ..View::default()
    };
    (q, view, BG)
}

/// `delve shot --fills`: the gradient fills on one card, for checking by
/// eye at 1440×900 (`s` is the UI scale), with the mock-ups' own colours.
/// Row 1: a vertical linear key, a three-stop dome, a horizontal and an
/// angled ramp, a round knob, a lamp. Row 2: an elliptical glow on a wide box
/// (Bakelite's dial) and a dark warm screen over 660 px (the banding
/// check). Row 3: a slow dark ramp, chrome bezels (shaded outlines), an
/// inner shadow (a feathered outline), a sheen over a flat box. Row 4: a
/// key and glow plain, then on a 3× camera, and a glow clipped to its
/// left half. Returns the quads, the view and the background colour.
pub fn fills_card(s: f32) -> (Vec<Quad>, View, [u8; 3]) {
    const BG: [u8; 3] = [24, 20, 17];
    const INK: [u8; 3] = [222, 228, 238];
    let mut q: Vec<Quad> = Vec::new();
    let r = |x: f32, y: f32, w: f32, h: f32| [x * s, y * s, w * s, h * s];

    // Row 1. linear-gradient(180deg, #9ba1a8, #3a3f47) on a rounded key.
    let [x, y, w, h] = r(40.0, 40.0, 200.0, 140.0);
    q.push(Quad::rounded(x, y, w, h, 16.0 * s, [0x9b, 0xa1, 0xa8], 1.0).linear(180.0, [0x3a, 0x3f, 0x47], 1.0));
    // The dome: linear-gradient(180deg, #d8dce1, #9aa0a8 40%, #4a5058).
    let [x, y, w, h] = r(270.0, 40.0, 200.0, 140.0);
    q.push(Quad::rounded(x, y, w, h, 16.0 * s, [0xd8, 0xdc, 0xe1], 1.0).linear(180.0, [0x4a, 0x50, 0x58], 1.0).mid(0.4, [0x9a, 0xa0, 0xa8], 1.0));
    // 90° (left to right), black to the cabinet's highlight.
    let [x, y, w, h] = r(500.0, 40.0, 260.0, 140.0);
    q.push(Quad::rounded(x, y, w, h, 8.0 * s, [0, 0, 0], 1.0).linear(90.0, [0x8a, 0x90, 0x97], 1.0));
    // 165°, three stops (the Silicon rig's chuck).
    let [x, y, w, h] = r(790.0, 40.0, 260.0, 140.0);
    q.push(Quad::rounded(x, y, w, h, 8.0 * s, [0xc9, 0xcd, 0xd2], 1.0).linear(165.0, [0x5a, 0x60, 0x68], 1.0).mid(0.58, [0x8f, 0x95, 0x9c], 1.0));
    // A knob: radial-gradient(circle at 35% 35%, #f1f2f4, #9da2a8 55%, #5d6168).
    q.push(Quad::circle(1170.0 * s, 110.0 * s, 140.0 * s, [0xf1, 0xf2, 0xf4], 1.0).radial([0.35, 0.35], [0x5d, 0x61, 0x68], 1.0).mid(0.55, [0x9d, 0xa2, 0xa8], 1.0).reach(Reach::CoverCircle));
    // A lamp: radial-gradient(circle closest-side, #ffd27a, #e08a12 65%,
    // #8a4a00), a circle 25 px in radius filling its 50 px round box.
    let [x, y, w, h] = r(1300.0, 85.0, 50.0, 50.0);
    q.push(Quad::rounded(x, y, w, h, 25.0 * s, [0xff, 0xd2, 0x7a], 1.0).radial([0.5, 0.5], [0x8a, 0x4a, 0x00], 1.0).mid(0.65, [0xe0, 0x8a, 0x12], 1.0).reach(Reach::Circle(25.0 * s)));

    // Row 2. Bakelite's dial: radial-gradient(ellipse at 50% 70%, #fff3d2, #ecd496 70%, #cfac66).
    let [x, y, w, h] = r(40.0, 220.0, 660.0, 200.0);
    q.push(Quad::rounded(x, y, w, h, 20.0 * s, [0xff, 0xf3, 0xd2], 1.0).radial([0.5, 0.7], [0xcf, 0xac, 0x66], 1.0).mid(0.7, [0xec, 0xd4, 0x96], 1.0));
    // The dark warm screen: radial-gradient(ellipse at 50% 30%, #241507, #140c04 72%).
    let [x, y, w, h] = r(740.0, 220.0, 660.0, 200.0);
    q.push(Quad::rounded(x, y, w, h, 20.0 * s, [0x24, 0x15, 0x07], 1.0).radial([0.5, 0.3], [0x14, 0x0c, 0x04], 1.0).span(0.0, 0.72));

    // Row 3. The banding check: #241507 to #140c04 across 660 px (16
    // levels of red: an undithered ramp steps every 40 px).
    let [x, y, w, h] = r(40.0, 460.0, 660.0, 120.0);
    q.push(Quad::rounded(x, y, w, h, 10.0 * s, [0x24, 0x15, 0x07], 1.0).linear(90.0, [0x14, 0x0c, 0x04], 1.0));
    // Chrome bezels: a shaded outline round a dark face, and a ring.
    let [x, y, w, h] = r(740.0, 460.0, 200.0, 120.0);
    q.push(Quad::rounded(x, y, w, h, 14.0 * s, [0x1c, 0x1f, 0x23], 1.0));
    q.push(Quad::outline(x, y, w, h, 14.0 * s, 6.0 * s, 0.0, [0xf4, 0xf5, 0xf6], 1.0).linear(180.0, [0x4a, 0x50, 0x58], 1.0).mid(0.5, [0x8d, 0x94, 0x9c], 1.0));
    q.push(Quad::ring(1030.0 * s, 520.0 * s, 110.0 * s, 8.0 * s, [0x22, 0x26, 0x2b], 1.0).linear(180.0, [0xa6, 0xad, 0xb5], 1.0));
    // An inner shadow: inset 0 3px 6px rgba(0,0,0,.6) on a cream key, as a
    // feathered outline dark at the top only.
    let [x, y, w, h] = r(1110.0, 460.0, 140.0, 120.0);
    q.push(Quad::rounded(x, y, w, h, 12.0 * s, [0xf6, 0xee, 0xdb], 1.0));
    q.push(Quad::outline(x, y, w, h, 12.0 * s, 10.0 * s, 0.0, [0, 0, 0], 0.6).feather().linear(180.0, [0, 0, 0], 0.0).span(0.0, 0.45));
    // A sheen: a see-through white ramp over a flat brown panel.
    let [x, y, w, h] = r(1280.0, 460.0, 120.0, 120.0);
    q.push(Quad::rounded(x, y, w, h, 10.0 * s, [0x5c, 0x2b, 0x15], 1.0));
    q.push(Quad::rounded(x, y, w, h, 10.0 * s, [255, 255, 255], 0.28).linear(160.0, [255, 255, 255], 0.0).span(0.0, 0.6));

    // Row 4: the same key and glow plain (left), then on camera 1 at 3×
    // (middle), and a glow clipped to its left half (right).
    let pair = |slot: u8| {
        let mut c = vec![
            Quad::rounded(0.0, 0.0, 60.0 * s, 44.0 * s, 6.0 * s, [0xd8, 0xdc, 0xe1], 1.0).linear(180.0, [0x4a, 0x50, 0x58], 1.0).mid(0.4, [0x9a, 0xa0, 0xa8], 1.0),
            Quad::rounded(70.0 * s, 0.0, 90.0 * s, 44.0 * s, 8.0 * s, [0xff, 0xf3, 0xd2], 1.0).radial([0.5, 0.7], [0xcf, 0xac, 0x66], 1.0).mid(0.7, [0xec, 0xd4, 0x96], 1.0),
            Quad::outline(70.0 * s, 0.0, 90.0 * s, 44.0 * s, 8.0 * s, 2.0 * s, 0.0, [0xf4, 0xf5, 0xf6], 1.0).linear(180.0, [0x4a, 0x50, 0x58], 1.0),
        ];
        on_camera(&mut c, slot);
        c
    };
    let mut plain = pair(0);
    for quad in &mut plain {
        quad.rect[0] += 40.0 * s;
        quad.rect[1] += 640.0 * s;
    }
    q.extend(plain);
    q.extend(pair(1));
    // (The Oscilloscope's sizing: radial-gradient(ellipse 75% 70% at 50% 46%, …).)
    let [x, y, w, h] = r(1000.0, 640.0, 400.0, 200.0);
    q.push(Quad::rounded(x, y, w, h, 20.0 * s, [0xff, 0xf3, 0xd2], 1.0).radial([0.5, 0.46], [0xcf, 0xac, 0x66], 1.0).reach(Reach::Box(0.75, 0.7)).mid(0.7, [0xec, 0xd4, 0x96], 1.0).clipped(x, y, w * 0.5, h));
    q.push(Quad::outline(x, y, w, h, 20.0 * s, 1.0 * s, 4.0 * s, INK, 0.5));
    let view = View { cameras: [Camera { scale: 3.0, offset: [330.0 * s, 640.0 * s] }, Camera::IDENTITY, Camera::IDENTITY], ..View::default() };
    (q, view, BG)
}
