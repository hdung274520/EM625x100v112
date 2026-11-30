//! Windows is not ported yet: no tray, so closing the window quits.

use std::io;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::Sender;

use nplayaim::palette::Palette;

use super::{Event, Snapshot};

pub struct Tray;

impl Tray {
    pub fn spawn(_: Sender<Event>) -> Option<Self> {
        None
    }

    pub fn available(&self) -> Arc<AtomicBool> {
        Arc::default()
    }

    pub fn show(&self, _: Snapshot) {}
}

pub fn notify(_topic: &'static str, summary: &str, body: &str) {
    eprintln!("{summary} {body}");
}

pub fn osd(_: &str, _: Palette) {}

/// The window system's light/dark setting is used instead.
pub fn appearance() -> Option<Palette> {
    None
}

pub fn autostart_enabled() -> Option<bool> {
    None
}

pub fn set_autostart(_: bool) -> io::Result<()> {
    Err(io::ErrorKind::Unsupported.into())
}

pub fn single_instance(_background: bool, _open: impl Fn() + Send + 'static) -> bool {
    true
}

pub fn system_mouse_settings() -> bool {
    false
}

pub const PERMISSION_HELP: &str = "";
