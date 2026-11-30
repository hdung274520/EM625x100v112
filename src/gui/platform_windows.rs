//! Windows: notification-area icon, DPI box, notifications, autostart and single instance.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, LazyLock, Mutex, Once, PoisonError};
use std::thread::{self, JoinHandle};
use std::{env, io, ptr};

use nplayaim::palette::Palette;
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use windows_sys::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, WAIT_OBJECT_0};
use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
use windows_sys::Win32::System::Threading::{
    CreateEventW, GetCurrentThreadId, INFINITE, SetEvent, WaitForSingleObject,
};
use windows_sys::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetMessageW, MSG, PostThreadMessageW, SetTimer, TranslateMessage, WM_APP,
    WM_QUIT,
};
use winreg::RegKey;
use winreg::enums::HKEY_CURRENT_USER;

use super::{APP_NAME, Event, Snapshot, TrayCommand, badge, osd};

const APP_ID: &str = "io.github.nplayaim.Control";
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const DPI_LABELS: [(&str, &str); 3] = [
    ("flash", "Hiện nhanh khi đổi DPI"),
    ("always", "Luôn hiện trên icon"),
    ("off", "Không hiện"),
];

/// A NUL-terminated UTF-16 string for the Win32 API.
pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// Call first thing in `main`.
pub fn prepare(command_line: bool) {
    // SAFETY: both calls take no pointers; failure only means "no console" or "already set".
    unsafe {
        // The exe has no console of its own, so print into the one it was started from.
        if command_line {
            AttachConsole(ATTACH_PARENT_PROCESS);
        }
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}

/// Menu item id -> what it does.
fn command(id: &str) -> Option<Event> {
    let (kind, value) = id.split_once(':').unwrap_or((id, ""));
    Some(match kind {
        "open" => Event::Open,
        "quit" => Event::Quit,
        "notify" => Event::Tray(TrayCommand::ToggleNotify),
        "level" => Event::Tray(TrayCommand::SelectLevel(value.parse().ok()?)),
        "profile" => Event::Tray(TrayCommand::Profile(value.parse().ok()?)),
        "label" => {
            let (mode, _) = DPI_LABELS.iter().find(|(m, _)| *m == value)?;
            Event::Tray(TrayCommand::DpiLabel(mode))
        }
        _ => return None,
    })
}

/// `&` marks mnemonics in Windows menus.
fn literal(label: &str) -> String {
    label.replace('&', "&&")
}

fn check(id: String, label: &str, on: bool) -> CheckMenuItem {
    CheckMenuItem::with_id(id, literal(label), true, on, None)
}

fn menu(s: &Snapshot) -> tray_icon::menu::Result<Menu> {
    let menu = Menu::new();
    menu.append(&MenuItem::new(literal(&s.title), false, None))?;
    menu.append(&PredefinedMenuItem::separator())?;
    for (i, label) in &s.levels {
        menu.append(&check(format!("level:{i}"), label, *i == s.level))?;
    }
    menu.append(&PredefinedMenuItem::separator())?;
    let profiles = Submenu::new("Hồ sơ", true);
    for (k, name) in s.profiles.iter().enumerate() {
        profiles.append(&check(format!("profile:{k}"), name, k == s.profile))?;
    }
    menu.append(&profiles)?;
    let modes = Submenu::new("Hiển thị DPI", true);
    for (mode, label) in DPI_LABELS {
        modes.append(&check(format!("label:{mode}"), label, s.dpi_label == mode))?;
    }
    menu.append(&modes)?;
    let notify = "Thông báo hệ thống khi đổi DPI";
    menu.append(&check("notify".into(), notify, s.notify_dpi))?;
    menu.append(&PredefinedMenuItem::separator())?;
    menu.append(&MenuItem::with_id("open", "Mở cài đặt", true, None))?;
    menu.append(&MenuItem::with_id("quit", "Thoát", true, None))?;
    Ok(menu)
}

fn icon(s: &Snapshot) -> Option<Icon> {
    const SIZE: u32 = 64;
    let rgba: Vec<u8> = if s.dpi_label == "always" {
        badge::badge(&s.short_dpi, SIZE as i32, s.badge)
            .flat_map(|[r, g, b]| [r, g, b, 255])
            .collect()
    } else {
        badge::app_icon(SIZE)
    };
    Icon::from_rgba(rgba, SIZE, SIZE).ok()
}

fn show(tray: &TrayIcon, s: &Snapshot) {
    match menu(s) {
        Ok(menu) => tray.set_menu(Some(Box::new(menu))),
        Err(e) => eprintln!("Không tạo được menu khay: {e}"),
    }
    if let Err(e) = tray.set_tooltip(Some(&s.title)).and(tray.set_icon(icon(s))) {
        eprintln!("Không cập nhật được icon khay: {e}");
    }
}

pub struct Tray {
    snapshots: Sender<Snapshot>,
    thread_id: u32,
    thread: Option<JoinHandle<()>>,
}

impl Tray {
    /// The icon and its menu belong to a thread with its own message loop.
    pub fn spawn(events: Sender<Event>) -> Option<Self> {
        let (snapshots, incoming) = channel::<Snapshot>();
        let (ready_tx, ready) = channel();
        let thread = thread::spawn(move || {
            let mut shown = Snapshot::default();
            let mut builder = TrayIconBuilder::new()
                .with_tooltip(APP_NAME)
                .with_menu_on_left_click(false);
            if let Some(icon) = icon(&shown) {
                builder = builder.with_icon(icon);
            }
            let tray = match builder.build() {
                Ok(tray) => tray,
                Err(e) => {
                    eprintln!("Không tạo được icon khay: {e}");
                    return;
                }
            };
            // Clicking a check item flips its mark by itself, so redraw after every click.
            let clicked = Arc::new(AtomicBool::new(false));
            let (redraw, menu_events) = (clicked.clone(), events.clone());
            MenuEvent::set_event_handler(Some(Arc::new(move |e: MenuEvent| {
                redraw.store(true, Ordering::SeqCst);
                if let Some(event) = command(&e.id.0) {
                    let _ = menu_events.send(event);
                }
            })));
            TrayIconEvent::set_event_handler(Some(move |e| {
                let open = matches!(
                    e,
                    TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    }
                );
                if open {
                    let _ = events.send(Event::Open);
                }
            }));
            // SAFETY: plain Win32 message loop on this thread; `message` outlives each call.
            unsafe {
                let _ = ready_tx.send(GetCurrentThreadId());
                // Wakes the loop in case a posted message was swallowed by an open menu.
                SetTimer(ptr::null_mut(), 0, 500, None);
                let mut message: MSG = std::mem::zeroed();
                while GetMessageW(&mut message, ptr::null_mut(), 0, 0) > 0 {
                    TranslateMessage(&message);
                    DispatchMessageW(&message);
                    let newest = incoming.try_iter().last();
                    if newest.is_some() | clicked.swap(false, Ordering::SeqCst) {
                        if let Some(snapshot) = newest {
                            shown = snapshot;
                        }
                        show(&tray, &shown);
                    }
                }
            }
        });
        let thread_id = ready.recv().ok()?;
        Some(Self {
            snapshots,
            thread_id,
            thread: Some(thread),
        })
    }

    pub fn available(&self) -> Arc<AtomicBool> {
        Arc::new(AtomicBool::new(true))
    }

    pub fn show(&self, snapshot: Snapshot) {
        if self.snapshots.send(snapshot).is_ok() {
            // SAFETY: no pointers; fails harmlessly if the thread has ended.
            unsafe { PostThreadMessageW(self.thread_id, WM_APP, 0, 0) };
        }
    }
}

impl Drop for Tray {
    /// Removes the icon; Windows would otherwise keep a dead one until it is hovered.
    fn drop(&mut self) {
        // SAFETY: as above.
        unsafe { PostThreadMessageW(self.thread_id, WM_QUIT, 0, 0) };
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Never blocks the caller, except for a start-up error.
pub fn notify(topic: &'static str, summary: &str, body: &str) {
    static REGISTER: Once = Once::new();
    REGISTER.call_once(|| {
        // Toasts of an unpackaged app need its id to be known, or they carry another name.
        let key = format!(r"Software\Classes\AppUserModelId\{APP_ID}");
        let result = RegKey::predef(HKEY_CURRENT_USER)
            .create_subkey(key)
            .and_then(|(key, _)| key.set_value("DisplayName", &APP_NAME));
        if let Err(e) = result {
            eprintln!("Không đăng ký được thông báo: {e}");
        }
    });
    let (summary, body) = (summary.to_string(), body.to_string());
    let send = move || {
        let result = notify_rust::Notification::new()
            .app_id(APP_ID)
            .summary(&summary)
            .body(&body)
            .show();
        if let Err(e) = result {
            eprintln!("Không gửi được thông báo: {e}");
        }
    };
    if topic == "error" {
        send();
    } else {
        thread::spawn(send);
    }
}

pub fn osd(text: &str, palette: Palette) {
    static OSD: LazyLock<Mutex<Sender<osd::Message>>> = LazyLock::new(|| {
        let (tx, rx) = channel();
        thread::spawn(move || osd::run(rx, |text| notify("dpi", text, "")));
        Mutex::new(tx)
    });
    let _ = OSD
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .send((text.into(), palette));
}

/// Light or dark and the accent color, as set in Windows' personalisation.
pub fn appearance() -> Option<Palette> {
    let user = RegKey::predef(HKEY_CURRENT_USER);
    let light: u32 = user
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
        .and_then(|k| k.get_value("AppsUseLightTheme"))
        .ok()?;
    // Stored as 0xAABBGGRR.
    let accent = user
        .open_subkey(r"Software\Microsoft\Windows\DWM")
        .and_then(|k| k.get_value::<u32, _>("AccentColor"))
        .ok()
        .map(|v| {
            let [r, g, b, _] = v.to_le_bytes();
            [r, g, b]
        });
    Some(Palette::fallback(light == 0, accent))
}

/// A value under the user's `Run` key; the installer writes the same one.
struct Autostart(&'static str);

impl Autostart {
    fn enabled(&self) -> bool {
        RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey(RUN_KEY)
            .and_then(|k| k.get_value::<String, _>(self.0))
            .is_ok()
    }

    fn set(&self, on: bool) -> io::Result<()> {
        let (key, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(RUN_KEY)?;
        if on {
            let exe = env::current_exe()?;
            key.set_value(self.0, &format!("\"{}\" --background", exe.display()))
        } else {
            match key.delete_value(self.0) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            }
        }
    }
}

/// `None` when autostart is not supported.
pub fn autostart_enabled() -> Option<bool> {
    Some(Autostart(APP_NAME).enabled())
}

pub fn set_autostart(on: bool) -> io::Result<()> {
    Autostart(APP_NAME).set(on)
}

/// False when another instance is already running (it is then asked to show its window, unless
/// this launch was a background one).
pub fn single_instance(background: bool, open: impl Fn() + Send + 'static) -> bool {
    let name = wide(&format!(r"Local\{APP_ID}.open"));
    // SAFETY: `name` is NUL-terminated and outlives the call. The handle is deliberately kept for
    // the life of the process.
    let (event, existed) = unsafe {
        let event = CreateEventW(ptr::null(), 0, 0, name.as_ptr());
        (event, GetLastError() == ERROR_ALREADY_EXISTS)
    };
    if event.is_null() {
        eprintln!("Không khoá được phiên chạy duy nhất");
        return true;
    }
    if existed {
        if !background {
            // SAFETY: `event` is a valid event handle.
            unsafe { SetEvent(event) };
        }
        return false;
    }
    let event = event as isize;
    thread::spawn(move || {
        // SAFETY: the handle stays valid until the process ends.
        while unsafe { WaitForSingleObject(event as _, INFINITE) } == WAIT_OBJECT_0 {
            open();
        }
    });
    true
}

/// Opens the desktop's own mouse settings.
pub fn system_mouse_settings() -> bool {
    std::process::Command::new("explorer")
        .arg("ms-settings:mousetouchpad")
        .spawn()
        .is_ok()
}

pub const PERMISSION_HELP: &str = "";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_ids_map_to_commands() {
        assert!(matches!(command("open"), Some(Event::Open)));
        assert!(matches!(command("quit"), Some(Event::Quit)));
        let tray = |id| match command(id) {
            Some(Event::Tray(c)) => Some(format!("{c:?}")),
            _ => None,
        };
        assert_eq!(tray("level:3").as_deref(), Some("SelectLevel(3)"));
        assert_eq!(tray("profile:0").as_deref(), Some("Profile(0)"));
        assert_eq!(
            tray("label:always").as_deref(),
            Some("DpiLabel(\"always\")")
        );
        assert_eq!(tray("notify").as_deref(), Some("ToggleNotify"));
        for bad in ["", "level:x", "label:never", "0"] {
            assert!(command(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn autostart_writes_and_removes_the_run_value() {
        let entry = Autostart("Nplay AIM (test)");
        entry.set(false).unwrap();
        assert!(!entry.enabled());
        entry.set(true).unwrap();
        assert!(entry.enabled());
        entry.set(false).unwrap();
        assert!(!entry.enabled());
    }
}
