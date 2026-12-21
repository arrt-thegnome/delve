//! Frames for the player, drawn off the window's thread: a frame of the
//! kit takes tens of milliseconds, too long to draw between two of the
//! window's. The worker loads its own copy of the sheet (a sheet holds its
//! pictures in `Rc`s, so it stays on one thread), takes the newest request
//! only (a request it hasn't started is dropped for a newer one) and sends
//! back RGBA at the size asked, ready for the GPU.

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Duration;

use super::render::Renderer;
use super::sheet::Sheet;
use super::time::Plan;

/// One frame wanted: step time `t`, `w` px wide.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Want {
    pub t: f64,
    pub w: u32,
}

/// A frame drawn: what was asked, and its pixels (RGBA, rows top down).
pub struct Drawn {
    pub want: Want,
    pub w: u32,
    pub h: u32,
    pub rgba: Vec<u8>,
}

pub struct Worker {
    tx: Sender<Want>,
    rx: Receiver<Result<Drawn, String>>,
    /// The newest request sent, and the frame last received.
    pub asked: Option<Want>,
    pub got: Option<Want>,
    /// The thread stopped with an error (the sheet couldn't load): nothing
    /// more will come, so nothing is pending.
    pub dead: bool,
}

/// RGB (the kit's frames) to RGBA.
pub fn rgba(rgb: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(rgb.len() / 3 * 4);
    for p in rgb.as_chunks::<3>().0 {
        out.extend_from_slice(&[p[0], p[1], p[2], 255]);
    }
    out
}

impl Worker {
    pub fn start(path: PathBuf) -> Worker {
        let (tx, wants) = mpsc::channel::<Want>();
        let (back, rx) = mpsc::channel();
        thread::Builder::new()
            .name("delve-explainer-frames".into())
            .spawn(move || {
                let sheet = match Sheet::load(&path) {
                    Ok(s) => s,
                    Err(e) => {
                        let _ = back.send(Err(e));
                        return;
                    }
                };
                let plan = Plan::new(&sheet);
                let stepped = plan.step_sheet(&sheet);
                let mut r = Renderer::new();
                while let Ok(mut want) = wants.recv() {
                    // Only the newest.
                    while let Ok(newer) = wants.try_recv() {
                        want = newer;
                    }
                    let f = r.frame_sized(&stepped, want.t, want.w);
                    if back.send(Ok(Drawn { want, w: f.w, h: f.h, rgba: rgba(&f.rgb) })).is_err() {
                        return;
                    }
                }
            })
            .expect("a thread for the explainer's frames");
        Worker { tx, rx, asked: None, got: None, dead: false }
    }

    /// Asks for a frame, unless it's the one asked last.
    pub fn ask(&mut self, want: Want) {
        if self.asked != Some(want) {
            self.asked = Some(want);
            let _ = self.tx.send(want);
        }
    }

    /// The newest frame drawn since last asked, if any.
    pub fn take(&mut self) -> Option<Result<Drawn, String>> {
        let mut last = None;
        while let Ok(d) = self.rx.try_recv() {
            last = Some(d);
        }
        match &last {
            Some(Ok(d)) => self.got = Some(d.want),
            Some(Err(_)) => self.dead = true,
            None => {}
        }
        last
    }

    /// Waits for the frame asked last (shots and tests: a picture, not a
    /// blank, on the first frame).
    pub fn wait(&mut self, most: Duration) -> Option<Result<Drawn, String>> {
        let until = std::time::Instant::now() + most;
        loop {
            let left = until.saturating_duration_since(std::time::Instant::now());
            match self.rx.recv_timeout(left) {
                Ok(Ok(d)) => {
                    self.got = Some(d.want);
                    if Some(d.want) == self.asked {
                        return Some(Ok(d));
                    }
                }
                Ok(Err(e)) => {
                    self.dead = true;
                    return Some(Err(e));
                }
                Err(_) => return None,
            }
        }
    }

    /// True while the frame asked last hasn't come.
    pub fn pending(&self) -> bool {
        !self.dead && self.asked.is_some() && self.asked != self.got
    }
}
