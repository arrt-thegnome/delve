//! The event loop's edges (winit 0.31, step 10.7a): what wakes it from
//! another thread, and the handler `run_app` owns.
//!
//! winit 0.31's proxy only wakes the loop (`EventLoopProxy::wake_up`); what
//! woke it travels down a channel beside it (`Waker`), and the loop takes
//! every message in send order when it wakes (`App::woken`). `run_app`
//! takes its handler as a `Box<dyn ApplicationHandler>` and drops it before
//! it returns, so the App lives in `Running`'s `Rc` and comes back to
//! `open_window` for what runs after the window closes.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::mpsc;

use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, EventLoopProxy};
use winit::window::WindowId;

use super::{App, AppEvent};

/// The sending end, cloned into each thread that answers (the IPC
/// listener, the dialogs, the import): a message for the loop, then a
/// wake-up.
#[derive(Clone)]
pub(super) struct Waker {
    tx: mpsc::Sender<AppEvent>,
    proxy: EventLoopProxy,
}

impl Waker {
    /// A waker on `proxy`, and the receiving end the loop takes them from.
    pub(super) fn new(proxy: EventLoopProxy) -> (Waker, mpsc::Receiver<AppEvent>) {
        let (tx, rx) = mpsc::channel();
        (Waker { tx, proxy }, rx)
    }

    /// Sends `event`, then wakes the loop (nothing once the loop is gone).
    pub(super) fn send(&self, event: AppEvent) {
        if self.tx.send(event).is_ok() {
            self.proxy.wake_up();
        }
    }
}

/// The App while the loop runs it, given back when `run_app` returns.
pub(super) struct Running(pub(super) Rc<RefCell<App>>);

impl ApplicationHandler for Running {
    fn can_create_surfaces(&mut self, event_loop: &dyn ActiveEventLoop) {
        self.0.borrow_mut().can_create_surfaces(event_loop);
    }

    fn proxy_wake_up(&mut self, event_loop: &dyn ActiveEventLoop) {
        self.0.borrow_mut().proxy_wake_up(event_loop);
    }

    fn about_to_wait(&mut self, event_loop: &dyn ActiveEventLoop) {
        self.0.borrow_mut().about_to_wait(event_loop);
    }

    fn window_event(&mut self, event_loop: &dyn ActiveEventLoop, window: WindowId, event: WindowEvent) {
        self.0.borrow_mut().window_event(event_loop, window, event);
    }
}

/// winit 0.31 has no `exiting`: the loop's end drops its handler, and this
/// is Delve's quit hook (the PDF reader's place, the windows).
impl Drop for Running {
    fn drop(&mut self) {
        if let Ok(mut app) = self.0.try_borrow_mut() {
            app.loop_ended();
        }
    }
}

impl App {
    /// Every message that woke the loop, taken in the order sent.
    pub(super) fn woken(&mut self) {
        while let Some(event) = self.wakes.as_ref().and_then(|w| w.try_recv().ok()) {
            #[cfg(test)]
            self.woke.push(format!("{event:?}"));
            match event {
                AppEvent::DeepLink(link) => {
                    self.scene.apply_deep_link(&link, std::time::Instant::now());
                    self.raise();
                    self.sync_ime();
                }
                AppEvent::Raise => self.raise(),
                AppEvent::Chosen => _ = self.poll_chosen(),
                AppEvent::Imported => _ = self.poll_import(),
                AppEvent::Picked => {
                    if self.poll_picked() {
                        self.redraw();
                    }
                }
                AppEvent::LookedUp => {
                    if self.poll_lookups() {
                        self.redraw();
                    }
                }
                AppEvent::WebRead => {
                    if self.poll_web_reads() {
                        self.redraw();
                    }
                }
                AppEvent::WebKept => {
                    if self.poll_web_keeps() {
                        self.redraw();
                    }
                }
            }
        }
    }

    /// The main window to the front (a second `delve`, a `delve://` link).
    fn raise(&mut self) {
        #[cfg(test)]
        self.woke.push("raised".into());
        if let Some(surface) = &self.surface {
            super::platform::focus_window(&*surface.window);
        }
        self.redraw();
    }
}
