//! No-op explainer player stub when built without the `explainer` Cargo feature.

use std::path::PathBuf;
use std::time::Instant;

use winit::keyboard::Key;

use super::bar::BarGroup;
use super::panel::{Lamp, ScreenLine};
use super::Scene;
use crate::gpu::{Gpu, Quad};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {}

pub struct PlayerPane;

pub struct Exporting;

impl Scene {
    pub fn player_open(&self) -> bool {
        false
    }

    pub fn playable_sheet(&self) -> Option<PathBuf> {
        None
    }

    pub fn open_player(&mut self, _now: Instant) -> bool {
        false
    }

    /// (The PDF reader has the player's place, and gives it up the same way.)
    pub(super) fn player_gives_way(&mut self) {
        self.pdf_gives_way();
    }

    pub fn export_poll(&mut self) -> bool {
        false
    }

    pub fn export_abandon(&mut self) {}

    pub fn player_wait(&mut self) {}

    pub fn shot_player(&mut self, _state: &str, _now: Instant) -> Result<Instant, String> {
        Err("explainer support is not enabled in this build (rebuild with --features explainer)".into())
    }

    pub(super) fn player_click(&mut self, _hit: Hit, _now: Instant) {}

    pub(super) fn player_tick(&mut self, _now: Instant) {}

    pub(super) fn player_wake(&self, _now: Instant) -> Option<Instant> {
        None
    }

    pub(super) fn player_key(&mut self, _key: &Key, _ctrl: bool, _alt: bool, _now: Instant) -> bool {
        false
    }

    pub(super) fn player_groups(&self) -> Option<Vec<BarGroup>> {
        None
    }

    pub(super) fn player_lamp(&self, _key: &str) -> Option<Lamp> {
        None
    }

    pub(super) fn player_screen_lines(&self) -> Option<Vec<ScreenLine>> {
        None
    }

    pub(super) fn player_quads(&mut self, _gpu: &Gpu, _now: Instant) -> Vec<Quad> {
        Vec::new()
    }
}
