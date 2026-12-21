//! The shared opener's rule for a missing card, and many tests on one card.
//! The tests that could crash run in a child process, so a crash fails one
//! test instead of ending the run.

use std::ffi::OsStr;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::process::Command;
use std::sync::Barrier;

use super::*;
use crate::gpu::Quad;
use crate::text::Bitmap;

fn said(panic: Box<dyn std::any::Any + Send>) -> String {
    match panic.downcast::<String>() {
        Ok(text) => *text,
        Err(other) => other.downcast::<&str>().map(|s| s.to_string()).unwrap_or_default(),
    }
}

/// `decide` on an open that failed: None, or what the panic said.
fn missing(setting: Option<&str>) -> Result<Option<u8>, String> {
    catch_unwind(AssertUnwindSafe(|| decide::<u8>(Err("no card in slot 7".into()), setting.map(OsStr::new)))).map_err(said)
}

#[test]
fn a_missing_card_fails_the_test_and_says_how_to_allow_it() {
    let text = missing(None).expect_err("it panics");
    assert!(text.contains("no card in slot 7"), "the card's own error: {text}");
    assert!(text.contains("DELVE_TEST_NO_GPU=1"), "the way to allow it: {text}");
}

#[test]
fn a_missing_card_is_allowed_by_1() {
    assert_eq!(missing(Some("1")), Ok(None));
}

#[test]
fn any_value_but_1_counts_as_unset() {
    for value in ["", "0", "true", "yes", "11", " 1"] {
        let text = missing(Some(value)).expect_err(value);
        assert_eq!(Err(text), missing(None), "{value:?}");
    }
}

#[test]
fn a_card_that_opens_is_used_whatever_the_setting() {
    for value in [None, Some(""), Some("0"), Some("1"), Some("other")] {
        assert_eq!(decide(Ok(7), value.map(OsStr::new)), Some(7), "{value:?}");
    }
}

/// A shot that failed for another reason than the card fails its test,
/// whatever the setting.
#[test]
fn a_shot_that_failed_for_another_reason_always_fails() {
    assert!(shot_or_skip(true, ""));
    let text = catch_unwind(|| shot_or_skip(false, "there is no thought 'x'")).map_err(said).expect_err("it panics");
    assert!(text.contains("there is no thought 'x'"), "{text}");
}

/// Both errors of opening the card are a missing card: allowed by 1, else
/// a failure that says how to allow it.
#[test]
fn a_shot_without_a_card_follows_the_setting() {
    for start in [gpu::NO_CARD, gpu::CARD_NOT_OPENED] {
        let stderr = format!("delve: {start}: slot 7\n");
        assert!(!shot(false, &stderr, Some(OsStr::new("1"))), "{start}");
        let text = catch_unwind(|| shot(false, &stderr, None)).map_err(said).expect_err(start);
        assert!(text.contains("slot 7") && text.contains("DELVE_TEST_NO_GPU=1"), "{text}");
    }
}

/// A card that opened and then failed isn't a missing one, though the
/// error names the graphics card.
#[test]
fn a_card_that_stops_during_a_shot_always_fails() {
    let text = catch_unwind(|| shot_or_skip(false, "the graphics card stopped answering: lost")).map_err(said).expect_err("it panics");
    assert!(text.starts_with("delve shot failed"), "{text}");
}

/// Runs the test `name` of this file again in a child process, which has to
/// pass there. True in that child: do the work.
fn in_child(name: &str) -> bool {
    const CHILD: &str = "DELVE_TEST_GPU_CHILD";
    if std::env::var_os(CHILD).is_some_and(|v| v == name) {
        return true;
    }
    let (_crate, module) = module_path!().split_once("::").unwrap();
    let test = format!("{module}::{name}");
    let out = Command::new(std::env::current_exe().unwrap()).args([test.as_str(), "--exact", "--nocapture"]).env(CHILD, name).output().unwrap();
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(out.status.success(), "{test} in a child process: {}\n{text}", out.status);
    assert!(text.contains("1 passed"), "the child ran {test}: {text}");
    false
}

/// A 32 × 32 picture only `at` draws: one uploaded pixel at its own place,
/// in its own colour, on black. Every pixel is checked.
fn draws_its_own_picture(gpu: &mut Gpu, at: usize) {
    const SIDE: usize = 32;
    let on = |bit: usize| if (at % 7 + 1) & bit == 0 { 0 } else { 255 };
    let colour = [on(1), on(2), on(4), 255];
    let place = at * 37 % (SIDE * SIDE);
    let dot = gpu.picture(&[Bitmap::filled(1, 1, colour)]);
    let quad = Quad::picture((place % SIDE) as f32, (place / SIDE) as f32, 1.0, 1.0, &dot, [255; 3], 1.0);
    let pixels = gpu.draw_to_pixels(SIDE as u32, SIDE as u32, [0; 3], &[quad]).unwrap();
    for (n, pixel) in pixels.chunks(4).enumerate() {
        assert_eq!(pixel, if n == place { colour } else { [0, 0, 0, 255] }, "picture {at}, pixel {n}");
    }
}

#[test]
fn many_tests_draw_at_once() {
    const THREADS: usize = 28;
    const TIMES: usize = 20;
    if !in_child("many_tests_draw_at_once") {
        return;
    }
    let start = Barrier::new(THREADS);
    std::thread::scope(|scope| {
        for thread in 0..THREADS {
            let start = &start;
            scope.spawn(move || {
                start.wait();
                for time in 0..TIMES {
                    let Some(mut gpu) = test_gpu() else { return };
                    draws_its_own_picture(&mut gpu, thread * TIMES + time);
                }
            });
        }
    });
}

/// Shots' tests each open a device of their own, at the same moment as
/// each other and as the first `test_gpu()`.
#[test]
fn many_threads_open_the_card_at_once() {
    const THREADS: usize = 8;
    if !in_child("many_threads_open_the_card_at_once") {
        return;
    }
    let start = Barrier::new(THREADS);
    std::thread::scope(|scope| {
        for _ in 0..THREADS {
            scope.spawn(|| {
                start.wait();
                for _ in 0..5 {
                    card_or_skip(open());
                }
            });
        }
    });
}

#[test]
fn one_failed_test_leaves_the_card_working() {
    if !in_child("one_failed_test_leaves_the_card_working") || test_gpu().is_none() {
        return;
    }
    let failed = std::thread::spawn(|| {
        let _held = test_gpu().unwrap();
        panic!("a failing test");
    });
    assert_eq!(said(failed.join().unwrap_err()), "a failing test");
    // A buffer can't be mapped both ways: wgpu's own check refuses it.
    let refused = std::thread::spawn(|| {
        let gpu = test_gpu().unwrap();
        let usage = wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::MAP_WRITE;
        let _ = gpu.device.create_buffer(&wgpu::BufferDescriptor { label: Some("refused"), size: 16, usage, mapped_at_creation: false });
    });
    let text = said(refused.join().expect_err("the error lands on the thread that made it"));
    assert!(text.contains("Validation Error") && text.contains("refused"), "{text}");
    std::thread::spawn(|| draws_its_own_picture(&mut test_gpu().unwrap(), 5)).join().unwrap();
}
