//! Background threads that own the HID handles, so that the UI never blocks on I/O.

use std::sync::mpsc::{Sender, channel};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use hidapi::{HidApi, HidDevice};

use crate::core::{Section, Write};
use crate::protocol::{
    DeviceInfo, Mouse, PID_WIRED, PID_WIRELESS, Result, VENDOR_ID, parse_dpi_event,
};

pub enum Job {
    Info,
    Write(Box<Write>),
}

pub enum Reply {
    Info(Result<(DeviceInfo, &'static str)>),
    Written(Section, Result<()>),
}

/// Runs jobs in order on one thread and reconnects after an error. Dropping the sender lets the
/// queued writes finish, then ends the thread.
pub fn spawn_worker(reply: impl Fn(Reply) + Send + 'static) -> (Sender<Job>, JoinHandle<()>) {
    let (tx, rx) = channel::<Job>();
    let handle = thread::spawn(move || {
        let mut mouse: Option<Mouse> = None;
        for job in rx {
            match job {
                Job::Info => {
                    let result = with(&mut mouse, |m| m.info().map(|i| (i, m.mode)));
                    reply(Reply::Info(result));
                }
                Job::Write(w) => {
                    let result = with(&mut mouse, |m| w.run(m));
                    reply(Reply::Written(w.section, result));
                }
            }
        }
    });
    (tx, handle)
}

fn with<R>(slot: &mut Option<Mouse>, job: impl FnOnce(&mut Mouse) -> Result<R>) -> Result<R> {
    if slot.is_none() {
        *slot = Some(Mouse::open_first()?);
    }
    let result = job(slot.as_mut().expect("opened above"));
    if result.is_err() {
        *slot = None;
    }
    result
}

/// Reports DPI button presses for as long as the process lives.
pub fn spawn_listener(on_dpi: impl Fn(u8, u32) + Send + 'static) {
    thread::spawn(move || {
        loop {
            let mut devices = open_event_devices();
            // The Windows receiver exposes several such collections and some fail on read: drop
            // only the failing one, and retry everything once none are left.
            while !devices.is_empty() {
                devices.retain(|dev| {
                    let mut buf = [0; 64];
                    match dev.read_timeout(&mut buf, 500) {
                        Ok(n) => {
                            if let Some((level, dpi)) = parse_dpi_event(&buf[..n]) {
                                on_dpi(level, dpi);
                            }
                            true
                        }
                        Err(_) => false,
                    }
                });
            }
            thread::sleep(Duration::from_secs(3));
        }
    });
}

/// Linux has one hidraw node carrying both the vendor collection and input report 5; Windows
/// exposes the input report on separate usage page 1 / usage 0 collections.
fn open_event_devices() -> Vec<HidDevice> {
    let Ok(api) = HidApi::new() else {
        return Vec::new();
    };
    let wanted = if cfg!(windows) { (1, 0) } else { (0xFF00, 1) };
    let mut found: Vec<_> = api
        .device_list()
        .filter(|d| {
            d.vendor_id() == VENDOR_ID
                && [PID_WIRED, PID_WIRELESS].contains(&d.product_id())
                && (d.usage_page(), d.usage()) == wanted
        })
        .collect();
    found.sort_by_key(|d| d.product_id() != PID_WIRED);
    if !cfg!(windows) {
        found.truncate(1);
    }
    found
        .iter()
        .filter_map(|d| d.open_device(&api).ok())
        .collect()
}
