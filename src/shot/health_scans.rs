//! Each library a batch of shots reads, read once, and HEALTH's scan of
//! it, run once (brief health-shot-scan, Dec 10 2026: the 150 HEALTH shots
//! of `bin/shots` each ran the whole scan, 477 s of a 626 s run).
//!
//! What the scan reads (`Scene::health_scan`): the scene's pages, the wall
//! time, and git's log of the library folder for the week before it. A
//! stored report is keyed on the folder and the wall time, and is handed
//! out only while the scene's pages equal the pages as read (`Graph`'s
//! `PartialEq`): a shot that changed them first (`--demo`, say) gets a
//! scan of its own, which isn't kept. Nothing else a shot sets (its size,
//! palette, style, `folded`, `--saved`) feeds the scan: HEALTH folds and
//! draws the report after.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::graph::{self, Graph};
use crate::health::Health;
use crate::scene::Scene;

/// The libraries of one process, by folder.
#[derive(Default)]
pub(super) struct Libraries {
    read: HashMap<PathBuf, Library>,
    /// HEALTH scans run, stored or not (the tests count them).
    pub scans: usize,
}

struct Library {
    graph: Graph,
    stamp: (Option<SystemTime>, usize),
    /// The report scanned from `graph`, and the wall time it was scanned at.
    scanned: Option<(SystemTime, Health)>,
}

impl Libraries {
    /// A fresh scene on `dir`, its pages a copy of the ones read first (a
    /// shot changes only its own copy).
    pub fn scene(&mut self, dir: &Path) -> Scene {
        let library = self.read.entry(dir.to_path_buf()).or_insert_with(|| Library { graph: graph::load(dir), stamp: graph::stamp(dir), scanned: None });
        Scene::with_graph(dir.to_path_buf(), library.graph.clone(), library.stamp)
    }

    /// The report HEALTH opens with on `scene`: the stored one when the
    /// scene's pages are its library's as read, at the same wall time;
    /// else a scan, stored only when they are.
    pub fn health(&mut self, scene: &Scene) -> Health {
        let wall = crate::clock::wall_time();
        let Some(library) = self.read.get_mut(&scene.dir).filter(|l| l.graph == scene.graph) else {
            self.scans += 1;
            return scene.health_scan();
        };
        if let Some((_, report)) = library.scanned.as_ref().filter(|(at, _)| *at == wall) {
            return report.clone();
        }
        self.scans += 1;
        let report = scene.health_scan();
        library.scanned = Some((wall, report.clone()));
        report
    }
}

// (`--health` is a shot-harness flag.)
#[cfg(all(test, feature = "shot-harness"))]
mod tests;
