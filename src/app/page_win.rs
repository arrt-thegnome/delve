//! The page window (Ctrl+Shift+P): opening and closing it, its frame and
//! its events. Out of `app.rs` on Dec 9 2026, so 9.5e has room under the
//! line cap. The keys typed in it go back to `app.rs`'s main path.

use std::sync::Arc;
use std::time::Instant;

use winit::cursor::CursorIcon;
use winit::dpi::{LogicalSize, PhysicalPosition};
use winit::event::{ButtonSource, ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::ActiveEventLoop;
use winit::window::{Window, WindowAttributes};

use super::platform::{allow_ime, with_platform};
use super::{App, PageSurface, Win};
use crate::{plex, scene};

/// The wheel's lines across (right > 0): with Shift the up-and-down
/// wheel's `lines`, else a sideways wheel's, and only when it's mostly
/// sideways (a touchpad's scroll down drifts a little across; the PDF
/// reader over 100%, either window).
pub(super) fn across_of(delta: MouseScrollDelta, lines: f32, shift: bool) -> f32 {
    let (x, y) = match delta {
        _ if shift => return lines,
        MouseScrollDelta::LineDelta(x, y) => (-x, y),
        MouseScrollDelta::PixelDelta(PhysicalPosition { x, y }) => (-(x as f32) / 40.0, y as f32 / 40.0),
        _ => (0.0, 0.0),
    };
    if x.abs() > y.abs() { x } else { 0.0 }
}

impl App {
    /// Opens or closes the page window, as Ctrl+Shift+P or the setting
    /// asked (`want_page`). A window that can't open says why, and the
    /// side panel stays in the main window.
    pub(super) fn apply_page(&mut self, event_loop: &dyn ActiveEventLoop) {
        let Some(want) = self.want_page.take() else { return };
        match (want, self.page.is_some()) {
            (true, false) => match self.open_page(event_loop) {
                Ok(()) => self.scene.keep_page_window(true),
                Err(problem) => {
                    self.scene.keep_page_window(false);
                    self.scene.say(format!("The page window didn't open: {problem}"), true);
                }
            },
            (false, true) => {
                self.close_window(Win::Page);
            }
            _ => {}
        }
        self.redraw();
    }

    /// The page window: its own app id (`delve-page`, so a window rule can
    /// send it to another screen), drawn with the main window's GPU.
    fn open_page(&mut self, event_loop: &dyn ActiveEventLoop) -> Result<(), String> {
        let main = self.surface.as_ref().ok_or("the main window isn't open")?;
        let title = super::window_title(true, self.scene.board.fresh_sandbox.is_some());
        let attributes = WindowAttributes::default().with_title(title).with_surface_size(LogicalSize::new(720.0, 1280.0)).with_min_surface_size(LogicalSize::new(plex::PAGE_MIN.0, plex::PAGE_MIN.1));
        let attributes = with_platform(attributes, event_loop, "delve-page", None);
        let window: Arc<dyn Window> = Arc::from(event_loop.create_window(attributes).map_err(|e| format!("the window could not be made ({e})"))?);
        let surface = main.instance.create_surface(window.clone()).map_err(|e| format!("it can't be drawn to ({e})"))?;
        let size = window.surface_size();
        let mut config = surface.get_default_config(&main.adapter, size.width.max(1), size.height.max(1)).ok_or("this graphics card can't draw to it")?;
        // (The GPU's drawing is set up for the main window's colours.)
        if !surface.get_capabilities(&main.adapter).formats.contains(&main.config.format) {
            return Err("its screen can't take the main window's colours".into());
        }
        config.format = main.config.format;
        config.present_mode = wgpu::PresentMode::AutoVsync;
        surface.configure(&main.gpu.device, &config);
        allow_ime(&*window, self.ime);
        self.scene.open_page_window(size.width as f32, size.height as f32, window.scale_factor() as f32);
        self.page = Some(PageSurface { window, surface, config });
        Ok(())
    }

    /// The page window's quads for a frame; then a file the PDF reader
    /// couldn't open, landed from its thread in this frame, goes to the
    /// system app (with the main window hidden, only this window draws).
    pub(super) fn page_drew(&mut self, gpu: &crate::gpu::Gpu, now: Instant) -> Vec<crate::gpu::Quad> {
        let quads = self.scene.page_frame(gpu, now);
        self.take_opened_url();
        quads
    }

    /// The page window's frame.
    fn draw_page(&mut self) {
        let now = Instant::now();
        if self.page.is_none() {
            return;
        }
        // (The GPU is the main window's: lent for the page's quads.)
        let Some(main) = self.surface.take() else { return };
        let quads = self.page_drew(&main.gpu, now);
        self.surface = Some(main);
        let (Some(main), Some(page)) = (self.surface.as_mut(), self.page.as_ref()) else { return };
        use wgpu::CurrentSurfaceTexture as Frame;
        let frame = match page.surface.get_current_texture() {
            Frame::Success(frame) | Frame::Suboptimal(frame) => frame,
            Frame::Outdated | Frame::Lost => {
                page.surface.configure(&main.gpu.device, &page.config);
                page.window.request_redraw();
                return;
            }
            Frame::Timeout => {
                page.window.request_redraw();
                return;
            }
            _ => return,
        };
        let view = frame.texture.create_view(&wgpu::TextureViewDescriptor::default());
        let camera = self.scene.view(now);
        main.gpu.draw_view(&view, page.config.width, page.config.height, self.scene.background(), &quads, &camera);
        page.window.pre_present_notify();
        main.gpu.queue.present(frame);
        // Pictures still decoding: a frame soon, even with the main window
        // hidden (its own frames, which ask for this, have stopped).
        if let Some(at) = self.scene.pictures_due(Instant::now()) {
            self.next_frame = Some(self.next_frame.map_or(at, |n| n.min(at)));
        }
        // The web reader here let go of its link: the main window's bar is
        // due, asked for once (a hidden one draws when it's shown again).
        if self.scene.web_bar_asked() {
            main.window.request_redraw();
        }
    }

    /// The page window's pointer, where the scene has it.
    pub(super) fn page_point(&mut self) -> (f32, f32) {
        let (x, y) = self.page_cursor;
        self.scene.on_page(|scene| scene.page_point(x, y))
    }

    /// An event in the page window. Returns the ones that do the same in
    /// either window (keys, dictation, modifiers, the back button) for the
    /// main path.
    pub(super) fn page_event(&mut self, event_loop: &dyn ActiveEventLoop, event: WindowEvent) -> Option<WindowEvent> {
        if page_event_blocked_by_welcome(self.welcome.is_some(), &event) {
            return None;
        }
        let event = self.file_drop_event(event_loop, Win::Page, event)?;
        match event {
            WindowEvent::CloseRequested => {
                self.close_window(Win::Page);
                self.redraw();
            }
            WindowEvent::RedrawRequested => self.draw_page(),
            WindowEvent::SurfaceResized(size) => {
                let (Some(main), Some(page)) = (self.surface.as_ref(), self.page.as_mut()) else { return None };
                page.config.width = size.width.max(1);
                page.config.height = size.height.max(1);
                page.surface.configure(&main.gpu.device, &page.config);
                let scale = page.window.scale_factor() as f32;
                self.scene.open_page_window(size.width as f32, size.height as f32, scale);
                self.redraw();
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                if let Some(page) = &self.page {
                    let size = page.window.surface_size();
                    self.scene.open_page_window(size.width as f32, size.height as f32, scale_factor as f32);
                    self.redraw();
                }
            }
            WindowEvent::Focused(focused) => {
                self.focused[1] = focused;
                self.focus_changed(focused);
            }
            // (No `PointerMoved` comes after `PointerEntered` in winit 0.31:
            // the spot it enters at counts as a move.)
            WindowEvent::PointerMoved { position, .. } | WindowEvent::PointerEntered { position, .. } => {
                self.page_cursor = (position.x as f32, position.y as f32);
                let (x, y) = self.page_point();
                let dragged = (self.scene.input_dragging() && self.scene.on_page(|scene| scene.input_mouse_drag(x, y)))
                    || (self.scene.edit_dragging() && self.scene.on_page(|scene| scene.edit_mouse_drag(x, y)));
                if self.scene.on_page(|scene| scene.point_at(x, y)) || dragged {
                    self.redraw();
                }
                self.update_page_cursor();
            }
            WindowEvent::PointerLeft { .. } => {
                if self.scene.point_away() {
                    self.redraw();
                }
            }
            WindowEvent::PointerButton { state: ElementState::Pressed, button: ButtonSource::Mouse(MouseButton::Left), .. } => {
                let (x, y) = self.page_point();
                self.scene.pointer_shift(self.modifiers.shift_key());
                if self.scene.on_page(|scene| scene.cap_press(x, y))
                    || self.scene.on_page(|scene| scene.input_mouse_down(x, y))
                    || self.scene.on_page(|scene| scene.bar_mouse_down(x, y))
                    || self.scene.on_page(|scene| scene.edit_mouse_down(x, y, Instant::now()))
                    || self.scene.on_page(|scene| scene.text_mouse_down(x, y, Instant::now()))
                {
                    self.redraw();
                }
            }
            WindowEvent::PointerButton { state: ElementState::Released, button: ButtonSource::Mouse(MouseButton::Left), .. } => {
                let (x, y) = self.page_point();
                let quit = match self.scene.on_page(|scene| scene.cap_release(x, y)) {
                    scene::caps::Release::Fire(chord) => self.press_cap(&chord),
                    scene::caps::Release::Cancelled => false,
                    scene::caps::Release::NotCaps => {
                        if !self.scene.on_page(|scene| scene.input_mouse_up())
                            && !self.scene.on_page(|scene| scene.edit_mouse_up())
                            && !self.scene.on_page(|scene| scene.text_mouse_up())
                        {
                            let now = Instant::now();
                            let action = self.scene.on_page(|scene| scene.click(x, y, now));
                            self.take_copied();
                            self.take_opened_url();
                            self.take_lookup();
                            self.take_web_read();
                            self.take_web_keep();
                            if let Some(action_id) = action {
                                self.run_palette_action(&action_id, now)
                            } else {
                                false
                            }
                        } else {
                            false
                        }
                    }
                };
                self.scene.on_page(|scene| scene.point_at(x, y));
                self.update_page_cursor();
                self.redraw();
                if quit {
                    event_loop.exit();
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let lines = match delta {
                    MouseScrollDelta::LineDelta(_, y) => -y,
                    MouseScrollDelta::PixelDelta(PhysicalPosition { y, .. }) => -(y as f32) / 40.0,
                    _ => 0.0,
                };
                let across = across_of(delta, lines, self.modifiers.shift_key());
                let (x, y) = self.page_point();
                if across != 0.0 && self.scene.on_page(|scene| scene.scroll_across_at(x, y, across)) {
                    self.redraw();
                } else if lines != 0.0 {
                    self.scene.on_page(|scene| {
                        scene.scroll_at(x, y, lines);
                        scene.point_at(x, y);
                    });
                    self.redraw();
                }
            }
            // (The right-click menu is the map's; the page window's
            // visibility is the main window's to watch.)
            WindowEvent::PointerButton { button: ButtonSource::Mouse(MouseButton::Right), .. } | WindowEvent::Occluded(_) => {}
            other => return Some(other),
        }
        None
    }

    fn update_page_cursor(&mut self) {
        let (x, y) = self.page_point();
        let pointing = self.scene.on_page(|scene| scene.pointing(x, y));
        if let Some(page) = &self.page {
            page.window.set_cursor(if pointing { CursorIcon::Pointer } else { CursorIcon::Default }.into());
        }
    }
}

/// Interactive pointer and wheel events in the detached page window are ignored
/// while the Welcome screen / Library Hub is open so the page window cannot
/// mutate the underlying scene behind the Hub.
pub(super) fn page_event_blocked_by_welcome(has_welcome: bool, event: &WindowEvent) -> bool {
    has_welcome
        && matches!(
            event,
            WindowEvent::PointerMoved { .. }
                | WindowEvent::PointerEntered { .. }
                | WindowEvent::PointerLeft { .. }
                | WindowEvent::PointerButton { .. }
                | WindowEvent::MouseWheel { .. }
                | WindowEvent::DragEntered { .. }
                | WindowEvent::DragPosition { .. }
                | WindowEvent::DragDropped { .. }
                | WindowEvent::DragLeft { .. }
                | WindowEvent::DataTransferReceived { .. }
        )
}
