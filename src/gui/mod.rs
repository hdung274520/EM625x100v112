//! The graphical app. A controller thread keeps talking to the mouse and the tray while no window
//! exists; the main thread only creates a window when one is asked for.

mod app;
mod dialogs;
mod macros;
#[cfg(target_os = "linux")]
mod osd;
#[cfg_attr(not(target_os = "linux"), path = "platform_stub.rs")]
mod platform;
mod theme;
mod widgets;

use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use eframe::egui;
use nplayaim::core::Core;
use nplayaim::device::{Job, Reply, spawn_listener, spawn_worker};
use nplayaim::palette::Palette;
use nplayaim::profile::state_file;
use serde_json::json;

const APP_NAME: &str = "Nplay AIM";
const POLL: Duration = Duration::from_secs(5);

#[derive(Clone, Copy, Debug)]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))] // sent by the tray
pub enum TrayCommand {
    SelectLevel(usize),
    Profile(usize),
    DpiLabel(&'static str),
    ToggleNotify,
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub enum Event {
    /// The window changed something: refresh the tray and the write schedule.
    Changed,
    Device(Reply),
    DpiButton(u8, u32),
    Tray(TrayCommand),
    Open,
    Quit,
}

/// What the tray shows.
#[derive(Clone, Default, PartialEq)]
pub struct Snapshot {
    pub title: String,
    pub short_dpi: String,
    /// (level index, text) of the enabled levels
    pub levels: Vec<(usize, String)>,
    pub level: usize,
    pub profiles: Vec<String>,
    pub profile: usize,
    pub dpi_label: String,
    pub notify_dpi: bool,
    /// Fill and text of the tray badge.
    pub badge: ([u8; 3], [u8; 3]),
}

impl Snapshot {
    fn of(core: &Core) -> Self {
        let p = core.state.profile();
        let battery = match &core.info {
            Some((i, _)) if i.online => format!(" · pin {}%", i.battery),
            _ => String::new(),
        };
        Self {
            title: format!("{APP_NAME} — {} DPI{battery}", core.current_dpi()),
            short_dpi: nplayaim::labels::short_dpi(core.current_dpi()),
            levels: (0..6)
                .filter(|&i| p.dpi.enabled[i])
                .map(|i| (i, format!("Mức {}: {} DPI", i + 1, p.dpi.values[i])))
                .collect(),
            level: p.dpi.current,
            profiles: core.state.profiles.iter().map(|p| p.name.clone()).collect(),
            profile: core.state.current,
            dpi_label: dpi_label(core),
            notify_dpi: flag(core, "notify_dpi"),
            badge: Default::default(),
        }
    }
}

pub fn dpi_label(core: &Core) -> String {
    let mode = core.setting("dpi_label").and_then(|v| v.as_str());
    mode.unwrap_or("flash").into()
}

pub fn flag(core: &Core, key: &str) -> bool {
    core.setting(key).and_then(|v| v.as_bool()).unwrap_or(false)
}

pub struct Shared {
    core: Mutex<Core>,
    /// Set while a window exists.
    window: Mutex<Option<egui::Context>>,
    window_open: AtomicBool,
    quitting: AtomicBool,
    events: Sender<Event>,
    /// The desktop's colors, if it tells.
    appearance: Mutex<Option<Palette>>,
}

impl Shared {
    pub fn appearance(&self) -> Option<Palette> {
        *self
            .appearance
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn refresh_appearance(&self) {
        let now = platform::appearance();
        *self
            .appearance
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = now;
    }

    pub fn core(&self) -> MutexGuard<'_, Core> {
        self.core.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn window(&self) -> Option<egui::Context> {
        self.window
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    pub fn send(&self, event: Event) {
        let _ = self.events.send(event);
    }

    pub fn repaint(&self) {
        if let Some(ctx) = self.window() {
            ctx.request_repaint();
        }
    }
}

enum Ui {
    Show,
    Quit,
}

struct Controller {
    shared: Arc<Shared>,
    tray: Option<platform::Tray>,
    ui: Sender<Ui>,
    jobs: Sender<Job>,
    worker: JoinHandle<()>,
}

impl Controller {
    fn run(self, events: Receiver<Event>) {
        let mut next_poll = Instant::now();
        let mut polling = false;
        let mut shown = Snapshot::default();
        loop {
            let now = Instant::now();
            // Picks up a changed color scheme within one poll.
            if now >= next_poll {
                self.shared.refresh_appearance();
            }
            let timeout = {
                let mut core = self.shared.core();
                for write in core.take_due(now) {
                    let _ = self.jobs.send(Job::Write(Box::new(write)));
                }
                if now >= next_poll {
                    if !polling && !core.busy() {
                        polling = self.jobs.send(Job::Info).is_ok();
                    }
                    next_poll = now + POLL;
                }
                let mut snapshot = Snapshot::of(&core);
                let palette = self.shared.appearance().unwrap_or_default();
                snapshot.badge = (palette.accent, palette.on_accent);
                if snapshot != shown {
                    shown = snapshot;
                    drop(core);
                    if let Some(tray) = &self.tray {
                        tray.show(shown.clone());
                    }
                    core = self.shared.core();
                }
                let wake = core.next_deadline().map_or(next_poll, |d| d.min(next_poll));
                wake.saturating_duration_since(Instant::now())
            };
            self.shared.repaint();
            match events.recv_timeout(timeout) {
                Ok(Event::Quit) | Err(RecvTimeoutError::Disconnected) => break,
                Ok(event) => self.handle(event, &mut polling),
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
        self.shutdown();
    }

    fn handle(&self, event: Event, polling: &mut bool) {
        match event {
            Event::Changed | Event::Quit => {}
            Event::Device(Reply::Info(result)) => {
                *polling = false;
                let low = self.shared.core().on_info(result);
                if let Some(level) = low {
                    platform::notify(
                        "battery",
                        &format!("Pin chuột yếu: {level}%"),
                        "Hãy sạc chuột sớm.",
                    );
                }
            }
            Event::Device(Reply::Written(_, result)) => self.shared.core().written(result),
            Event::DpiButton(level, dpi) => {
                let mut core = self.shared.core();
                core.on_dpi_button(level, dpi);
                self.flash(&core);
                if flag(&core, "notify_dpi") {
                    let body = format!("Mức {level} · {}", core.state.profile().name);
                    platform::notify("dpi", &format!("DPI {dpi}"), &body);
                }
            }
            Event::Tray(command) => {
                let mut core = self.shared.core();
                match command {
                    TrayCommand::SelectLevel(i) => {
                        core.select_level(i);
                        self.flash(&core);
                    }
                    TrayCommand::Profile(k) => core.switch_profile(k),
                    TrayCommand::DpiLabel(mode) => core.set_setting("dpi_label", json!(mode)),
                    TrayCommand::ToggleNotify => {
                        let on = !flag(&core, "notify_dpi");
                        core.set_setting("notify_dpi", json!(on));
                    }
                }
            }
            Event::Open => {
                if !self.shared.window_open.swap(true, Ordering::SeqCst) {
                    let _ = self.ui.send(Ui::Show);
                } else if let Some(ctx) = self.shared.window() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                }
            }
        }
    }

    fn flash(&self, core: &Core) {
        if dpi_label(core) == "flash" {
            let palette = self.shared.appearance().unwrap_or_default();
            platform::osd(&format!("{} DPI", core.current_dpi()), palette);
        }
    }

    /// Writes what is still pending before the process ends.
    fn shutdown(self) {
        let pending = self
            .shared
            .core()
            .take_due(Instant::now() + Duration::from_secs(60));
        for write in pending {
            let _ = self.jobs.send(Job::Write(Box::new(write)));
        }
        drop(self.jobs);
        let _ = self.worker.join();
        self.shared.quitting.store(true, Ordering::SeqCst);
        let _ = self.ui.send(Ui::Quit);
        if let Some(ctx) = self.shared.window() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            ctx.request_repaint();
        }
    }
}

/// `background`: start in the tray without opening the window.
pub fn run(background: bool) -> ExitCode {
    let (events_tx, events_rx) = channel();
    let instance = events_tx.clone();
    let opened = move || {
        let _ = instance.send(Event::Open);
    };
    if !platform::single_instance(background, opened) {
        return ExitCode::SUCCESS;
    }
    let core = match Core::load(state_file()) {
        Ok(core) => core,
        Err(e) => {
            eprintln!("Lỗi: {e}");
            platform::notify("error", "Nplay AIM không khởi động được", &e);
            return ExitCode::FAILURE;
        }
    };
    let shared = Arc::new(Shared {
        core: Mutex::new(core),
        window: Mutex::new(None),
        window_open: AtomicBool::new(false),
        quitting: AtomicBool::new(false),
        events: events_tx.clone(),
        appearance: Mutex::new(platform::appearance()),
    });
    let replies = events_tx.clone();
    let (jobs, worker) = spawn_worker(move |reply| {
        let _ = replies.send(Event::Device(reply));
    });
    let presses = events_tx.clone();
    spawn_listener(move |level, dpi| {
        let _ = presses.send(Event::DpiButton(level, dpi));
    });
    let tray = platform::Tray::spawn(events_tx.clone());
    let tray_up = tray.as_ref().map(platform::Tray::available);
    if !background || tray.is_none() {
        let _ = events_tx.send(Event::Open);
    }
    let (ui_tx, ui_rx) = channel();
    let controller = Controller {
        shared: shared.clone(),
        tray,
        ui: ui_tx,
        jobs,
        worker,
    };
    let controller = thread::spawn(move || controller.run(events_rx));

    let mut status = ExitCode::SUCCESS;
    for message in ui_rx {
        if matches!(message, Ui::Quit) {
            break;
        }
        let result = app::show(shared.clone());
        *shared.window.lock().unwrap_or_else(PoisonError::into_inner) = None;
        shared.window_open.store(false, Ordering::SeqCst);
        if shared.quitting.load(Ordering::SeqCst) {
            break;
        }
        // Without a tray there would be no way back to a hidden app.
        let in_tray = tray_up.as_ref().is_some_and(|up| up.load(Ordering::SeqCst));
        if let Err(e) = result {
            eprintln!("Lỗi: không mở được cửa sổ: {e}");
            status = ExitCode::FAILURE;
        }
        if !in_tray {
            shared.send(Event::Quit);
            continue;
        }
        let mut core = shared.core();
        if !flag(&core, "tray_hint_shown") {
            core.set_setting("tray_hint_shown", json!(true));
            platform::notify(
                "hint",
                "Nplay AIM vẫn chạy nền",
                "Bấm vào biểu tượng chuột ở khay hệ thống để mở lại.",
            );
        }
    }
    let _ = controller.join();
    status
}
