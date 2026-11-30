//! Application logic shared by the window, the tray and the DPI button: what the user changed,
//! what still has to be written to the mouse, and what the mouse reported. No UI code.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::actions::{Action, Event, MAX_DELAY, MAX_EVENTS};
use crate::profile::{
    BUTTON_ORDER, Button, Macro, PROFILE_COUNT, Profile, State, apply_button, apply_dpi,
    apply_lighting, apply_power, apply_profile,
};
use crate::protocol::{DeviceInfo, Mouse, Result, Transport, snap_dpi};

/// A part of the configuration that is written to the mouse as one unit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Section {
    FactoryReset,
    All,
    Dpi,
    Colors,
    Polling,
    Lighting,
    Power,
    Wakeup,
    Button(Button),
}

impl Section {
    /// Sliders, color pickers and macro edits fire continuously, so their writes are coalesced.
    fn delay(self) -> Duration {
        match self {
            Self::FactoryReset | Self::All | Self::Polling | Self::Wakeup => Duration::ZERO,
            _ => Duration::from_millis(250),
        }
    }
}

/// Everything the device thread needs, detached from the live state.
pub struct Write {
    pub section: Section,
    pub profile: Profile,
    pub macros: BTreeMap<String, Macro>,
}

impl Write {
    pub fn run<T: Transport>(&self, mouse: &mut Mouse<T>) -> Result<()> {
        let p = &self.profile;
        match self.section {
            Section::FactoryReset => mouse.factory_reset(),
            Section::All => apply_profile(mouse, &self.macros, p),
            Section::Dpi => apply_dpi(mouse, p),
            Section::Colors => mouse.set_dpi_colors(&p.dpi.colors),
            Section::Polling => mouse.set_polling(p.polling),
            Section::Lighting => apply_lighting(mouse, p),
            Section::Power => apply_power(mouse, p),
            Section::Wakeup => mouse.set_motion_wakeup(p.power.motion_wakeup),
            Section::Button(b) => apply_button(mouse, &self.macros, p, b),
        }
    }
}

pub struct Core {
    pub state: State,
    path: PathBuf,
    /// Last answer from the mouse and how it is connected; `None` while unreachable.
    pub info: Option<(DeviceInfo, &'static str)>,
    pub error: Option<String>,
    /// Short message for the window's status bar.
    pub toast: Option<(String, Instant)>,
    /// Changes made while the mouse was asleep or unplugged.
    dirty: bool,
    pending: BTreeMap<Section, Instant>,
    writing: usize,
    battery_warned: bool,
}

impl Core {
    pub fn load(path: PathBuf) -> Result<Self> {
        Ok(Self {
            state: State::load(&path)?,
            path,
            info: None,
            error: None,
            toast: None,
            dirty: false,
            pending: BTreeMap::new(),
            writing: 0,
            battery_warned: false,
        })
    }

    pub fn say(&mut self, text: impl Into<String>) {
        self.toast = Some((text.into(), Instant::now()));
    }

    pub fn save(&mut self) {
        if let Err(e) = self.state.save(&self.path) {
            self.say(e);
        }
    }

    fn online(&self) -> bool {
        self.info.as_ref().is_some_and(|(i, _)| i.online)
    }

    // -- writing to the mouse ---------------------------------------------------

    /// Save, and schedule `section` to be written.
    pub fn touch(&mut self, section: Section) {
        self.save();
        self.dirty |= !self.online();
        self.pending
            .insert(section, Instant::now() + section.delay());
    }

    pub fn next_deadline(&self) -> Option<Instant> {
        self.pending.values().min().copied()
    }

    /// Writes whose delay has passed. Each must be answered with [`Core::written`].
    pub fn take_due(&mut self, now: Instant) -> Vec<Write> {
        let due: Vec<Section> = self
            .pending
            .iter()
            .filter(|(_, at)| **at <= now)
            .map(|(s, _)| *s)
            .collect();
        due.into_iter()
            .map(|section| {
                self.pending.remove(&section);
                self.writing += 1;
                Write {
                    section,
                    profile: self.state.profile().clone(),
                    macros: self.state.macros.clone(),
                }
            })
            .collect()
    }

    pub fn written(&mut self, result: Result<()>) {
        self.writing = self.writing.saturating_sub(1);
        if let Err(e) = result {
            self.dirty = true;
            self.info = None;
            self.error = Some(e);
        }
    }

    pub fn busy(&self) -> bool {
        self.writing > 0
    }

    // -- what the mouse reports ---------------------------------------------------

    /// Returns the battery level when a low-battery warning should be shown.
    pub fn on_info(&mut self, result: Result<(DeviceInfo, &'static str)>) -> Option<u8> {
        let (info, mode) = match result {
            Ok(ok) => ok,
            Err(e) => {
                self.info = None;
                self.error = Some(e);
                return None;
            }
        };
        let was_online = self.online();
        self.info = Some((info.clone(), mode));
        self.error = None;
        if info.online && !was_online && self.dirty {
            self.dirty = false;
            self.touch(Section::All);
            self.say("Chuột đã kết nối lại — đã đồng bộ các thay đổi");
        }
        // An answer read before our own write landed would undo the user's choice.
        if info.online && self.pending.is_empty() && !self.busy() {
            self.sync_current_dpi(&info);
        }
        self.check_battery(&info)
    }

    fn sync_current_dpi(&mut self, info: &DeviceInfo) {
        let d = &mut self.state.profile_mut().dpi;
        let enabled: Vec<usize> = (0..6).filter(|&i| d.enabled[i]).collect();
        if usize::from(info.dpi_count) != enabled.len() {
            return;
        }
        let level = usize::from(info.dpi_current).checked_sub(1);
        if let Some(&i) = level.and_then(|l| enabled.get(l))
            && i != d.current
        {
            d.current = i;
            self.save();
        }
    }

    fn check_battery(&mut self, info: &DeviceInfo) -> Option<u8> {
        if info.charging != 0 {
            self.battery_warned = false;
        } else if info.online && info.battery <= 15 && !self.battery_warned {
            self.battery_warned = true;
            let wanted = self.state.settings.get("notify_battery") != Some(&json!(false));
            return wanted.then_some(info.battery);
        } else if info.online && info.battery >= 25 {
            self.battery_warned = false;
        }
        None
    }

    /// The DPI button on the mouse was pressed (`level` is 1-based).
    pub fn on_dpi_button(&mut self, level: u8, dpi: u32) {
        let Some(i) = usize::from(level).checked_sub(1).filter(|&i| i < 6) else {
            return;
        };
        let d = &mut self.state.profile_mut().dpi;
        if d.current != i || d.values[i] != dpi {
            d.current = i;
            d.values[i] = dpi;
            self.save();
        }
    }

    // -- user actions -------------------------------------------------------------

    pub fn current_dpi(&self) -> u32 {
        let d = &self.state.profile().dpi;
        d.values[d.current]
    }

    pub fn setting(&self, key: &str) -> Option<&Value> {
        self.state.settings.get(key)
    }

    pub fn set_setting(&mut self, key: &str, value: Value) {
        self.state.settings.insert(key.into(), value);
        self.save();
    }

    pub fn select_level(&mut self, i: usize) {
        let d = &mut self.state.profile_mut().dpi;
        if i < 6 && d.enabled[i] && d.current != i {
            d.current = i;
            self.touch(Section::Dpi);
        }
    }

    pub fn set_level_value(&mut self, i: usize, dpi: u32) {
        let dpi = snap_dpi(dpi);
        let d = &mut self.state.profile_mut().dpi;
        if d.values[i] != dpi {
            d.values[i] = dpi;
            self.touch(Section::Dpi);
        }
    }

    /// At least one level stays enabled; disabling the active one moves to another.
    pub fn set_level_enabled(&mut self, i: usize, on: bool) {
        let d = &mut self.state.profile_mut().dpi;
        if d.enabled[i] == on {
            return;
        }
        let other = (0..6).find(|&j| j != i && d.enabled[j]);
        if !on && other.is_none() {
            self.say("Phải bật ít nhất một mức DPI");
            return;
        }
        d.enabled[i] = on;
        if !on && d.current == i {
            d.current = other.unwrap_or(i);
        }
        self.touch(Section::Dpi);
    }

    pub fn switch_profile(&mut self, k: usize) {
        if k < PROFILE_COUNT && k != self.state.current {
            self.state.current = k;
            self.pending.clear();
            self.touch(Section::All);
            self.say(format!("Đã chuyển sang {}", self.state.profile().name));
        }
    }

    fn replace_profile(&mut self, profile: Profile, section: Section) {
        *self.state.profile_mut() = profile;
        self.pending.clear();
        self.touch(section);
    }

    pub fn reset_profile(&mut self) {
        let fresh = Profile::factory(&self.state.profile().name);
        self.replace_profile(fresh, Section::All);
    }

    pub fn factory_reset(&mut self) {
        let fresh = Profile::factory(&self.state.profile().name);
        self.replace_profile(fresh, Section::FactoryReset);
    }

    pub fn reset_buttons(&mut self) {
        let factory = Profile::factory("");
        self.state.profile_mut().buttons = factory.buttons;
        for b in BUTTON_ORDER {
            self.touch(Section::Button(b));
        }
        self.say("Đã khôi phục chức năng nút mặc định");
    }

    pub fn export_profile(&self, file: &Path) -> Result<()> {
        let p = self.state.profile();
        let used: BTreeMap<&String, &Macro> = p
            .buttons
            .values()
            .filter_map(|a| match a {
                Action::Macro { name, .. } => self.state.macros.get_key_value(name),
                _ => None,
            })
            .collect();
        let data = json!({"profile": p, "macros": used});
        serde_json::to_vec_pretty(&data)
            .map_err(|e| e.to_string())
            .and_then(|bytes| fs::write(file, bytes).map_err(|e| e.to_string()))
            .map_err(|e| format!("Không xuất được hồ sơ: {e}"))
    }

    /// Replaces the current profile. Macros that already exist keep their local content.
    pub fn import_profile(&mut self, file: &Path) -> Result<()> {
        let invalid = || "Tệp hồ sơ không hợp lệ".to_string();
        let text = fs::read_to_string(file).map_err(|_| invalid())?;
        let mut data: Value = serde_json::from_str(&text).map_err(|_| invalid())?;
        let stored = data.get_mut("profile").map(Value::take);
        let stored = stored.filter(Value::is_object).ok_or_else(invalid)?;
        let profile =
            Profile::from_value(stored, &self.state.profile().name).map_err(|_| invalid())?;
        let macros: BTreeMap<String, Macro> = match data.get_mut("macros") {
            Some(m) => serde_json::from_value(m.take()).map_err(|_| invalid())?,
            None => BTreeMap::new(),
        };
        for (name, m) in macros {
            self.state.macros.entry(name).or_insert(m);
        }
        self.replace_profile(profile, Section::All);
        Ok(())
    }

    // -- macros ---------------------------------------------------------------------

    fn check_macro_name(&self, name: &str) -> Result<()> {
        if name.is_empty() {
            Err("Tên macro không được để trống".into())
        } else if name.chars().count() > 40 {
            Err("Tên macro quá dài".into())
        } else if self.state.macros.contains_key(name) {
            Err("Tên macro đã tồn tại".into())
        } else {
            Ok(())
        }
    }

    pub fn new_macro(&mut self, name: &str) -> Result<()> {
        self.check_macro_name(name)?;
        self.state.macros.insert(name.into(), Macro::default());
        self.save();
        Ok(())
    }

    /// Also renames it in every profile that uses it.
    pub fn rename_macro(&mut self, old: &str, new: &str) -> Result<()> {
        if old == new {
            return Ok(());
        }
        self.check_macro_name(new)?;
        let Some(m) = self.state.macros.remove(old) else {
            return Ok(());
        };
        self.state.macros.insert(new.into(), m);
        for p in &mut self.state.profiles {
            for action in p.buttons.values_mut() {
                if let Action::Macro { name, .. } = action
                    && name == old
                {
                    *name = new.into();
                }
            }
        }
        self.save();
        Ok(())
    }

    /// Names of the profiles that assign this macro to a button.
    pub fn macro_users(&self, wanted: &str) -> Vec<String> {
        let uses = |p: &&Profile| {
            p.buttons
                .values()
                .any(|a| matches!(a, Action::Macro { name, .. } if name == wanted))
        };
        self.state
            .profiles
            .iter()
            .filter(uses)
            .map(|p| p.name.clone())
            .collect()
    }

    pub fn delete_macro(&mut self, name: &str) -> Result<()> {
        let users = self.macro_users(name);
        if !users.is_empty() {
            return Err(format!("Macro đang được gán trong: {}", users.join(", ")));
        }
        self.state.macros.remove(name);
        self.save();
        Ok(())
    }

    /// Save, and rewrite the buttons of the current profile that play this macro.
    pub fn macro_changed(&mut self, wanted: &str) {
        self.save();
        let buttons: Vec<Button> = self
            .state
            .profile()
            .buttons
            .iter()
            .filter(|(_, a)| matches!(a, Action::Macro { name, .. } if name == wanted))
            .map(|(b, _)| *b)
            .collect();
        for b in buttons {
            self.touch(Section::Button(b));
        }
    }

    /// Appends a recorded event. The previous event waits `gap` ms (the measured time) or the
    /// default delay. Returns false when the macro is full.
    pub fn record_event(
        &mut self,
        name: &str,
        mut event: Event,
        gap: Option<u32>,
        delay: u32,
    ) -> bool {
        if self.macro_is_full(name, 1) {
            return false;
        }
        let Some(m) = self.state.macros.get_mut(name) else {
            return false;
        };
        if let Some(previous) = m.events.last_mut() {
            *previous.delay_mut() = gap.unwrap_or(delay).min(MAX_DELAY);
        }
        *event.delay_mut() = delay;
        m.events.push(event);
        self.macro_changed(name);
        true
    }

    pub fn macro_is_full(&self, name: &str, extra: usize) -> bool {
        self.state
            .macros
            .get(name)
            .is_some_and(|m| m.events.len() + extra > MAX_EVENTS)
    }
}
