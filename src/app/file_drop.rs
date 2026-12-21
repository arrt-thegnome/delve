//! Window-level drag-and-drop event handling for files dropped onto pages
//! (step 10.7b), for both the main window and the detached page window.
//!
//! Uses winit 0.31's `DragEntered`, `DragPosition`, `DragDropped`, `DragLeft`,
//! and `DataTransferReceived` events (which work on Wayland, X11, and macOS).

use std::path::PathBuf;

use winit::data_transfer::TypeHint;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, AsyncRequestSerial, DndAction};

use super::platform::uri_list_paths;
use super::{App, Win};

/// Active and pending drag-and-drop state on `App`.
#[derive(Default)]
pub(super) struct DropState {
    /// Last drag position from `DragEntered` / `DragPosition`, and whether it carries `UriList`.
    active: Option<(Win, (f32, f32), bool)>,
    /// A file drop waiting for `DataTransferReceived` with the dropped URI list.
    pending: Option<PendingDrop>,
}

struct PendingDrop {
    serial: AsyncRequestSerial,
    win: Win,
    pos: (f32, f32),
}

impl App {
    /// Handles winit 0.31 drag-and-drop events for `win` when the Welcome Hub
    /// is not open. Returns `None` when consumed, or `Some(event)` otherwise.
    pub(super) fn file_drop_event(&mut self, event_loop: &dyn ActiveEventLoop, win: Win, event: WindowEvent) -> Option<WindowEvent> {
        if self.welcome.is_some() {
            return Some(event);
        }
        match event {
            WindowEvent::DragEntered { id, position } => {
                let has_uris = event_loop.data_transfer(id).is_ok_and(|d| d.has_type(&TypeHint::UriList));
                let _ = event_loop.set_valid_dnd_actions(id, if has_uris { &[DndAction::Copy] } else { &[] });
                if let Some(p) = position {
                    let pos = (p.x as f32, p.y as f32);
                    self.page_drop.active = Some((win, pos, has_uris));
                    if has_uris && self.drag_hover(win, pos) {
                        self.redraw();
                    }
                } else {
                    let pos = match win {
                        Win::Main => self.cursor,
                        Win::Page => self.page_cursor,
                    };
                    self.page_drop.active = Some((win, pos, has_uris));
                }
            }
            WindowEvent::DragPosition { id, position, .. } => {
                let has_uris = self
                    .page_drop
                    .active
                    .map_or_else(|| event_loop.data_transfer(id).is_ok_and(|d| d.has_type(&TypeHint::UriList)), |(_, _, u)| u);
                let pos = (position.x as f32, position.y as f32);
                self.page_drop.active = Some((win, pos, has_uris));
                if has_uris && self.drag_hover(win, pos) {
                    self.redraw();
                }
            }
            WindowEvent::DragLeft { .. } => {
                if self.page_drop.active.is_some_and(|(w, _, _)| w == win) {
                    self.page_drop.active = None;
                    if self.drag_leave() {
                        self.redraw();
                    }
                }
            }
            WindowEvent::DragDropped { id, .. } => {
                let had_hover = self.drag_leave();
                let (pos, has_uris) = match self.page_drop.active.take() {
                    Some((w, pos, u)) if w == win => (pos, u),
                    _ => {
                        let pos = match win {
                            Win::Main => self.cursor,
                            Win::Page => self.page_cursor,
                        };
                        let u = event_loop.data_transfer(id).is_ok_and(|d| d.has_type(&TypeHint::UriList));
                        (pos, u)
                    }
                };
                if has_uris {
                    if let Ok(serial) = event_loop.fetch_data_transfer(id, &TypeHint::UriList) {
                        self.page_drop.pending = Some(PendingDrop { serial, win, pos });
                    }
                }
                if had_hover {
                    self.redraw();
                }
            }
            WindowEvent::DataTransferReceived { serial, value, .. } if self.page_drop.pending.as_ref().is_some_and(|p| p.serial == serial) => match value.try_as_uris() {
                Ok(uris) => {
                    if let Some(pending) = self.page_drop.pending.take() {
                        let paths = uri_list_paths(&uris.join("\n"));
                        if self.apply_file_drop(pending.win, pending.pos, &paths) {
                            self.redraw();
                        }
                    }
                }
                // Not ready yet: read on the next `DataTransferReceived`.
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
                Err(_) => {
                    self.page_drop.pending = None;
                }
            },
            other => return Some(other),
        }
        None
    }

    /// Updates drag-hover state for physical `pos` in `win`.
    /// Returns `true` only when the resolved target changed.
    pub(super) fn drag_hover(&mut self, win: Win, pos: (f32, f32)) -> bool {
        match win {
            Win::Main => self.scene.drag_hover_at(pos.0, pos.1),
            Win::Page => self.scene.on_page(|scene| {
                let (x, y) = scene.page_point(pos.0, pos.1);
                scene.drag_hover_at(x, y)
            }),
        }
    }

    /// Clears active drag-hover state.
    pub(super) fn drag_leave(&mut self) -> bool {
        self.scene.drag_leave()
    }

    /// Applies a resolved list of file paths dropped at physical `pos` in `win`.
    pub(super) fn apply_file_drop(&mut self, win: Win, pos: (f32, f32), paths: &[PathBuf]) -> bool {
        match win {
            Win::Main => self.scene.drop_files_at(pos.0, pos.1, paths),
            Win::Page => self.scene.on_page(|scene| {
                let (x, y) = scene.page_point(pos.0, pos.1);
                scene.drop_files_at(x, y, paths)
            }),
        }
    }
}
