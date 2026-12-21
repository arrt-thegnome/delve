//! The graphics card without a window: one connection to it for the whole
//! process, for `delve shot` and for every test that draws.
//!
//! Tests used to start a Vulkan instance each, about 37 of them on as many
//! threads as the machine has. The test program crashed inside the Vulkan
//! loader, two test runs at once used up the card (its memory, and the
//! driver's limited command channels, which every device takes some of),
//! and a test that couldn't open the card passed without a word. Now:
//! - [`instance`] starts Vulkan once and never stops it.
//! - [`test_gpu`] gives a test its own `Gpu`, all of them on one device and
//!   queue. A `Gpu`'s buffers and pictures are its own, so tests don't see
//!   each other's work.
//! - A card that can't be opened fails the test ([`card_or_skip`]), unless
//!   `DELVE_TEST_NO_GPU=1` says this machine may have none.
//!
//! `delve`'s `testdir` has the check that nothing else starts Vulkan or
//! opens the card, but for the window.
//!
//! `pub` (not `#[cfg(test)]`), like `testdir`, because the program's tests
//! use it from outside this crate's own test build.

use std::ffi::OsStr;
use std::sync::{Mutex, OnceLock};

use crate::gpu::{self, Gpu};

/// Set to 1 where there may be no graphics card: drawing tests then pass
/// without drawing.
pub const NO_GPU: &str = "DELVE_TEST_NO_GPU";

/// The process's one Vulkan instance with no window, never dropped.
fn instance() -> &'static wgpu::Instance {
    static INSTANCE: OnceLock<wgpu::Instance> = OnceLock::new();
    INSTANCE.get_or_init(|| wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle()))
}

/// The card opened on the shared instance: a device and queue of the
/// caller's own (`delve shot`'s).
///
/// One thread at a time: listing the cards makes the instance's one OpenGL
/// context current, and wgpu panics ("BadAccess") if another thread has it.
pub fn open() -> Result<(wgpu::Device, wgpu::Queue), String> {
    static OPENING: Mutex<()> = Mutex::new(());
    // (It guards nothing that a panic could leave half done.)
    let _one = OPENING.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let (adapter, device, queue) = gpu::open(instance(), None)?;
    // Before the next thread's turn: dropping it can take the context too.
    drop(adapter);
    Ok((device, queue))
}

/// A test's own `Gpu`, on the device every test shares. None only where
/// there's no card and [`NO_GPU`] allows that; otherwise a card that can't
/// be opened panics.
pub fn test_gpu() -> Option<Gpu> {
    static SHARED: OnceLock<Result<(wgpu::Device, wgpu::Queue), String>> = OnceLock::new();
    let (device, queue) = card_or_skip(SHARED.get_or_init(open).clone())?;
    // Most tests lay a scene out and never submit, and wgpu keeps every
    // picture they uploaded until something does. Send what's waiting and
    // free what earlier tests are done with, or a run fills the card.
    queue.submit([]);
    device.poll(wgpu::PollType::Poll).unwrap_or_else(|error| panic!("the graphics card stopped answering: {error}"));
    Some(Gpu::new(device, queue, gpu::OFFSCREEN_FORMAT))
}

/// What a test does with an attempt to open the card: what opened, or None
/// (said) where [`NO_GPU`] allows a missing card, else a panic.
pub fn card_or_skip<T>(opened: Result<T, String>) -> Option<T> {
    decide(opened, std::env::var_os(NO_GPU).as_deref())
}

/// [`card_or_skip`] for a test that starts `delve shot`: whether the shot
/// was drawn. One that failed for anything but the card always panics.
pub fn shot_or_skip(drawn: bool, stderr: &str) -> bool {
    shot(drawn, stderr, std::env::var_os(NO_GPU).as_deref())
}

/// [`shot_or_skip`]'s rule, on `NO_GPU`'s value.
fn shot(drawn: bool, stderr: &str, setting: Option<&OsStr>) -> bool {
    let no_card = [gpu::NO_CARD, gpu::CARD_NOT_OPENED].iter().any(|start| stderr.contains(start));
    assert!(drawn || no_card, "delve shot failed: {stderr}");
    decide(if drawn { Ok(()) } else { Err(stderr.to_string()) }, setting).is_some()
}

/// The rule, on `NO_GPU`'s value: only `1` allows a missing card.
fn decide<T>(opened: Result<T, String>, setting: Option<&OsStr>) -> Option<T> {
    match opened {
        Ok(card) => Some(card),
        Err(error) if setting.is_some_and(|v| v == "1") => {
            eprintln!("skipped, no GPU: {error}");
            None
        }
        Err(error) => panic!("this test draws, and the graphics card can't be used: {error}\n(On a machine with no graphics card, set {NO_GPU}=1 to let drawing tests pass without one.)"),
    }
}

#[cfg(test)]
mod tests;
