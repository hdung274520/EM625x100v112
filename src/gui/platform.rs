//! Linux: StatusNotifierItem tray, DPI box, notifications, autostart and single instance.

use std::collections::HashMap;
use std::io::Write;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};
use std::{env, fs, io, thread};

use ksni::blocking::{Handle, TrayMethods};
use ksni::menu::{CheckmarkItem, RadioGroup, RadioItem, StandardItem, SubMenu};
use ksni::{MenuItem, OfflineReason};
use nplayaim::palette::Palette;
use zbus::blocking::Connection;
use zbus::zvariant::OwnedValue;

use super::{APP_NAME, Event, Snapshot, TrayCommand, badge, osd};

const APP_ID: &str = "io.github.nplayaim.Control";
const DPI_LABELS: [(&str, &str); 3] = [
    ("flash", "Hiện nhanh khi đổi DPI"),
    ("always", "Luôn hiện trên icon"),
    ("off", "Không hiện"),
];

/// Nothing to set up before the app starts.
pub fn prepare(_command_line: bool) {}

struct Icon {
    events: Sender<Event>,
    shown: Snapshot,
    available: Arc<AtomicBool>,
}

impl Icon {
    fn send(&self, event: Event) {
        let _ = self.events.send(event);
    }
}

fn item(label: &str, event: fn() -> Event) -> MenuItem<Icon> {
    StandardItem {
        label: label.into(),
        activate: Box::new(move |t: &mut Icon| t.send(event())),
        ..Default::default()
    }
    .into()
}

/// Underscores mark mnemonics in D-Bus menus.
fn literal(label: &str) -> String {
    label.replace('_', "__")
}

fn radio(
    labels: Vec<String>,
    selected: usize,
    command: impl Fn(usize) -> Option<TrayCommand> + Send + 'static,
) -> MenuItem<Icon> {
    RadioGroup {
        selected,
        select: Box::new(move |t: &mut Icon, i| {
            if let Some(c) = command(i) {
                t.send(Event::Tray(c));
            }
        }),
        options: labels
            .iter()
            .map(|l| RadioItem {
                label: literal(l),
                ..Default::default()
            })
            .collect(),
    }
    .into()
}

impl ksni::Tray for Icon {
    fn id(&self) -> String {
        APP_ID.into()
    }

    fn title(&self) -> String {
        self.shown.title.clone()
    }

    fn icon_name(&self) -> String {
        if self.shown.dpi_label == "always" {
            String::new()
        } else {
            "input-mouse".into()
        }
    }

    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        if self.shown.dpi_label != "always" {
            return Vec::new();
        }
        vec![ksni::Icon {
            width: 64,
            height: 64,
            // ARGB in network byte order
            data: badge::badge(&self.shown.short_dpi, 64, self.shown.badge)
                .flat_map(|[r, g, b]| [255, r, g, b])
                .collect(),
        }]
    }

    fn tool_tip(&self) -> ksni::ToolTip {
        ksni::ToolTip {
            title: self.shown.title.clone(),
            ..Default::default()
        }
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        self.send(Event::Open);
    }

    fn watcher_online(&self) {
        self.available.store(true, Ordering::SeqCst);
    }

    fn watcher_offline(&self, _: OfflineReason) -> bool {
        self.available.store(false, Ordering::SeqCst);
        true
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        let s = &self.shown;
        let mut menu: Vec<MenuItem<Self>> = vec![
            StandardItem {
                label: literal(&s.title),
                enabled: false,
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
        ];
        let indexes: Vec<usize> = s.levels.iter().map(|(i, _)| *i).collect();
        let current = indexes.iter().position(|&i| i == s.level).unwrap_or(0);
        let labels = s.levels.iter().map(|(_, l)| l.clone()).collect();
        menu.push(radio(labels, current, move |k| {
            indexes.get(k).copied().map(TrayCommand::SelectLevel)
        }));
        menu.push(MenuItem::Separator);
        let profiles = radio(s.profiles.clone(), s.profile, |k| {
            Some(TrayCommand::Profile(k))
        });
        let mode = DPI_LABELS
            .iter()
            .position(|(m, _)| *m == s.dpi_label)
            .unwrap_or(0);
        let modes = radio(
            DPI_LABELS.iter().map(|(_, l)| (*l).into()).collect(),
            mode,
            |k| DPI_LABELS.get(k).map(|(m, _)| TrayCommand::DpiLabel(m)),
        );
        for (label, content) in [("Hồ sơ", profiles), ("Hiển thị DPI", modes)] {
            menu.push(
                SubMenu {
                    label: label.into(),
                    submenu: vec![content],
                    ..Default::default()
                }
                .into(),
            );
        }
        menu.push(
            CheckmarkItem {
                label: "Thông báo hệ thống khi đổi DPI".into(),
                checked: s.notify_dpi,
                activate: Box::new(|t: &mut Self| t.send(Event::Tray(TrayCommand::ToggleNotify))),
                ..Default::default()
            }
            .into(),
        );
        menu.push(MenuItem::Separator);
        menu.push(item("Mở cài đặt", || Event::Open));
        menu.push(item("Thoát", || Event::Quit));
        menu
    }
}

pub struct Tray {
    handle: Handle<Icon>,
    available: Arc<AtomicBool>,
}

impl Tray {
    pub fn spawn(events: Sender<Event>) -> Option<Self> {
        let available = Arc::new(AtomicBool::new(true));
        let icon = Icon {
            events,
            shown: Snapshot::default(),
            available: available.clone(),
        };
        // At login the panel may not be up yet; the icon appears once it is.
        match icon.assume_sni_available(true).spawn() {
            Ok(handle) => Some(Self { handle, available }),
            Err(e) => {
                eprintln!("Không tạo được icon khay: {e}");
                None
            }
        }
    }

    /// False while no panel is showing the icon.
    pub fn available(&self) -> Arc<AtomicBool> {
        self.available.clone()
    }

    pub fn show(&self, snapshot: Snapshot) {
        self.handle.update(|icon| icon.shown = snapshot);
    }
}

/// One bubble per topic, replaced in place. Never blocks the caller.
pub fn notify(topic: &'static str, summary: &str, body: &str) {
    static IDS: LazyLock<Mutex<HashMap<&str, u32>>> = LazyLock::new(Default::default);
    let (summary, body) = (summary.to_string(), body.to_string());
    let send = move || {
        let mut ids = IDS.lock().unwrap_or_else(PoisonError::into_inner);
        let mut n = notify_rust::Notification::new();
        n.appname(APP_NAME)
            .summary(&summary)
            .body(&body)
            .icon("input-mouse")
            .timeout(if topic == "dpi" { 1500 } else { 6000 });
        if let Some(&id) = ids.get(topic) {
            n.id(id);
        }
        match n.show() {
            Ok(handle) => {
                ids.insert(topic, handle.id());
            }
            Err(e) => eprintln!("Không gửi được thông báo: {e}"),
        }
    };
    // The caller may be about to exit, so the error message is sent in place.
    if topic == "error" {
        send();
    } else {
        thread::spawn(send);
    }
}

/// The corner box, or a notification where the compositor has no layer shell (GNOME, X11).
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

/// KDE's full color scheme, otherwise the light/dark preference and accent that any desktop
/// publishes through the settings portal.
pub fn appearance() -> Option<Palette> {
    let desktop = env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    if desktop.split(':').any(|d| d == "KDE")
        && let Some(palette) = fs::read_to_string(config_dir()?.join("kdeglobals"))
            .ok()
            .and_then(|file| Palette::from_kdeglobals(&file))
    {
        return Some(palette);
    }
    // 0 = no preference, 1 = dark, 2 = light
    let scheme = u32::try_from(portal_setting("color-scheme")?).ok()?;
    let accent = portal_setting("accent-color")
        .and_then(|v| <(f64, f64, f64)>::try_from(v).ok())
        .map(|(r, g, b)| [r, g, b])
        // Values outside 0..=1 mean "no accent".
        .filter(|c| c.iter().all(|v| (0.0..=1.0).contains(v)))
        .map(|c| c.map(|v| (v * 255.0).round() as u8));
    Some(Palette::fallback(scheme != 2, accent))
}

fn portal_setting(key: &str) -> Option<OwnedValue> {
    static BUS: LazyLock<Option<Connection>> = LazyLock::new(|| Connection::session().ok());
    let reply = BUS
        .as_ref()?
        .call_method(
            Some("org.freedesktop.portal.Desktop"),
            "/org/freedesktop/portal/desktop",
            Some("org.freedesktop.portal.Settings"),
            "ReadOne",
            &("org.freedesktop.appearance", key),
        )
        .ok()?;
    reply.body().deserialize().ok()
}

fn config_dir() -> Option<PathBuf> {
    env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
}

/// Autostart as defined by XDG: the package installs a system-wide entry, and a file of the same
/// name in the user's config overrides it (`Hidden=true` switches it off).
struct Autostart {
    user: PathBuf,
    system: PathBuf,
}

impl Autostart {
    fn new() -> Option<Self> {
        let name = format!("{APP_ID}.desktop");
        Some(Self {
            user: config_dir()?.join("autostart").join(&name),
            system: PathBuf::from("/etc/xdg/autostart").join(name),
        })
    }

    fn enabled(&self) -> bool {
        match fs::read_to_string(&self.user) {
            Ok(entry) => !entry.lines().any(|l| l.trim() == "Hidden=true"),
            Err(_) => self.system.exists(),
        }
    }

    /// `exe` is only needed when there is no system-wide entry to fall back on.
    fn set(&self, on: bool, exe: &Path) -> io::Result<()> {
        let packaged = self.system.exists();
        if on == packaged {
            // The system entry (or its absence) already says what is wanted.
            return match fs::remove_file(&self.user) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            };
        }
        let line = if on {
            format!("Exec=\"{}\" --background", exe.display())
        } else {
            "Hidden=true".into()
        };
        if let Some(dir) = self.user.parent() {
            fs::create_dir_all(dir)?;
        }
        fs::write(
            &self.user,
            format!(
                "[Desktop Entry]\nType=Application\nName={APP_NAME}\n{line}\n\
                 Icon=input-mouse\nNoDisplay=true\n"
            ),
        )
    }
}

/// `None` when autostart is not supported.
pub fn autostart_enabled() -> Option<bool> {
    Autostart::new().map(|a| a.enabled())
}

pub fn set_autostart(on: bool) -> io::Result<()> {
    let autostart = Autostart::new().ok_or(io::ErrorKind::NotFound)?;
    autostart.set(on, &env::current_exe()?)
}

/// False when another instance is already running (it is then asked to show its window, unless
/// this launch was a background one).
pub fn single_instance(background: bool, open: impl Fn() + Send + 'static) -> bool {
    let Some(dir) = env::var_os("XDG_RUNTIME_DIR") else {
        return true;
    };
    let path = PathBuf::from(dir).join("nplayaim.sock");
    if let Ok(mut running) = UnixStream::connect(&path) {
        if !background {
            let _ = running.write_all(b"open");
        }
        return false;
    }
    let _ = fs::remove_file(&path);
    match UnixListener::bind(&path) {
        Ok(listener) => {
            thread::spawn(move || {
                for stream in listener.incoming().flatten() {
                    if io::read_to_string(stream).is_ok_and(|s| s == "open") {
                        open();
                    }
                }
            });
        }
        Err(e) => eprintln!("Không khoá được phiên chạy duy nhất: {e}"),
    }
    true
}

/// Opens the desktop's own mouse settings.
pub fn system_mouse_settings() -> bool {
    [
        ("systemsettings", &["kcm_mouse"][..]),
        ("gnome-control-center", &["mouse"]),
        ("xfce4-mouse-settings", &[]),
    ]
    .iter()
    .any(|(cmd, args)| std::process::Command::new(cmd).args(*args).spawn().is_ok())
}

pub const PERMISSION_HELP: &str = "Linux cần udev rule để mở chuột. Gói RPM đã cài sẵn rule này; \
nếu vừa cài xong thì rút và cắm lại đầu thu. Khi chạy từ mã nguồn, chạy một lần trong thư mục dự án:\n\n\
sudo install -m 644 packaging/70-nplayaim.rules /etc/udev/rules.d/ && \
sudo udevadm control --reload && sudo udevadm trigger";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn autostart_follows_the_user_override_of_the_system_entry() {
        let dir = env::temp_dir().join(format!("nplayaim-autostart-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let a = Autostart {
            user: dir.join("user/app.desktop"),
            system: dir.join("system.desktop"),
        };
        let exe = Path::new("/opt/my app/nplayaim");
        // from source: only the user entry exists
        assert!(!a.enabled());
        a.set(true, exe).unwrap();
        assert!(a.enabled());
        assert!(
            fs::read_to_string(&a.user)
                .unwrap()
                .contains("Exec=\"/opt/my app/nplayaim\" --background")
        );
        a.set(false, exe).unwrap();
        assert!(!a.enabled() && !a.user.exists());
        // packaged: on by default, switched off by an override
        fs::write(&a.system, "[Desktop Entry]").unwrap();
        assert!(a.enabled());
        a.set(false, exe).unwrap();
        assert!(!a.enabled() && a.user.exists());
        a.set(true, exe).unwrap();
        assert!(a.enabled() && !a.user.exists());
        fs::remove_dir_all(dir).unwrap();
    }
}
