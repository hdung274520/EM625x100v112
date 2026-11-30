//! Profiles (5 slots) and the shared macro library, stored in the same JSON file as the Python app.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::{env, fs, io};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::actions::{Action, Event, encode_events};
use crate::protocol::{LIGHT_BREATHING, LIGHT_STEADY, Mouse, Result, Rgb, Transport, snap_dpi};

pub const PROFILE_COUNT: usize = 5;

/// Discriminant = firmware key slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Button {
    Left = 0,
    Right = 1,
    Middle = 2,
    Back = 3,
    Forward = 4,
    Dpi = 5,
}

/// UI order; macro slots are numbered in this order, like the vendor tool.
pub const BUTTON_ORDER: [Button; 6] = [
    Button::Left,
    Button::Right,
    Button::Middle,
    Button::Forward,
    Button::Back,
    Button::Dpi,
];

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Dpi {
    pub values: [u32; 6],
    pub enabled: [bool; 6],
    pub current: usize,
    pub colors: Vec<Rgb>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Lighting {
    pub mode: u8,
    /// Keyed by the light mode as a string.
    pub speed: BTreeMap<String, u8>,
    pub brightness: BTreeMap<String, u8>,
    pub palette: Vec<Rgb>,
    pub selected: Vec<bool>,
    pub steady_color: Rgb,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Power {
    pub sleep: u8,
    pub light_off_moving: bool,
    pub motion_wakeup: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Profile {
    pub name: String,
    pub buttons: BTreeMap<Button, Action>,
    pub dpi: Dpi,
    pub polling: u32,
    pub lighting: Lighting,
    pub power: Power,
}

fn default_value(name: &str) -> Value {
    json!({
        "name": name,
        "buttons": {
            "left": {"kind": "mouse", "button": "left"},
            "right": {"kind": "mouse", "button": "right"},
            "middle": {"kind": "mouse", "button": "middle"},
            "forward": {"kind": "mouse", "button": "forward"},
            "back": {"kind": "mouse", "button": "back"},
            "dpi": {"kind": "dpi", "op": "loop"},
        },
        "dpi": {
            "values": [800, 1600, 2400, 3200, 6400, 10000],
            "enabled": [true, true, true, true, true, true],
            "current": 1,
            "colors": [[255, 0, 0], [0, 255, 0], [0, 0, 255], [0, 255, 255],
                       [255, 255, 0], [255, 0, 255], [255, 255, 255], [255, 255, 255]],
        },
        "polling": 500,
        "lighting": {
            "mode": LIGHT_BREATHING,
            "speed": {"0": 2, "2": 2, "3": 2, "4": 2},
            "brightness": {"0": 2, "2": 2, "3": 4, "4": 2},
            "palette": [[255, 0, 0], [0, 255, 0], [0, 0, 255], [0, 255, 255],
                        [255, 255, 0], [255, 0, 255], [255, 255, 255]],
            "selected": [true, true, true, true, true, true, true],
            "steady_color": [255, 0, 255],
        },
        "power": {"sleep": 6, "light_off_moving": false, "motion_wakeup": true},
    })
}

fn merge(base: &mut Value, new: Value) {
    match (base, new) {
        (Value::Object(base), Value::Object(new)) => {
            for (k, v) in new {
                merge(base.entry(k).or_insert(Value::Null), v);
            }
        }
        (base, new) => *base = new,
    }
}

impl Profile {
    /// A stored profile may be partial: missing keys come from the factory settings.
    pub fn from_value(stored: Value, fallback_name: &str) -> serde_json::Result<Self> {
        let mut value = default_value(fallback_name);
        merge(&mut value, stored);
        let mut p: Self = serde_json::from_value(value)?;
        p.normalize();
        Ok(p)
    }

    pub fn factory(name: &str) -> Self {
        serde_json::from_value(default_value(name)).expect("factory profile is valid")
    }

    /// Hand-edited or imported files must not be able to make the UI index out of range.
    fn normalize(&mut self) {
        self.dpi.current = self.dpi.current.min(5);
        self.dpi.colors.resize(8, [255; 3]);
        self.lighting.palette.resize(7, [255; 3]);
        self.lighting.selected.resize(7, true);
        if ![125, 250, 500, 1000].contains(&self.polling) {
            self.polling = 500;
        }
        for v in &mut self.dpi.values {
            *v = snap_dpi(*v);
        }
    }

    /// Button -> firmware macro slot (1-based, sequential).
    fn macro_slot(&self, button: Button) -> u8 {
        let is_macro = |b: &&Button| matches!(self.buttons.get(b), Some(Action::Macro { .. }));
        let before = BUTTON_ORDER.iter().take_while(|&&b| b != button);
        before.filter(is_macro).count() as u8 + 1
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Macro {
    #[serde(default)]
    pub events: Vec<Event>,
}

#[derive(Debug, Serialize)]
pub struct State {
    pub current: usize,
    pub profiles: Vec<Profile>,
    pub macros: BTreeMap<String, Macro>,
    pub settings: Map<String, Value>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Stored {
    current: i64,
    profiles: Vec<Value>,
    macros: BTreeMap<String, Macro>,
    settings: Map<String, Value>,
}

pub fn state_file() -> PathBuf {
    let var = |name| {
        env::var_os(name)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    var("APPDATA")
        .or_else(|| var("XDG_CONFIG_HOME"))
        .unwrap_or_else(|| var("HOME").unwrap_or_default().join(".config"))
        .join("nplayaim/state.json")
}

impl State {
    pub fn parse(text: &str) -> serde_json::Result<Self> {
        let stored: Stored = serde_json::from_str(text)?;
        let mut stored_profiles = stored.profiles.into_iter();
        let profiles = (0..PROFILE_COUNT)
            .map(|i| {
                let value = stored_profiles.next().unwrap_or_else(|| json!({}));
                Profile::from_value(value, &format!("Hồ sơ {}", i + 1))
            })
            .collect::<serde_json::Result<_>>()?;
        let mut settings = Map::new();
        settings.insert("notify_dpi".into(), json!(false));
        settings.insert("notify_battery".into(), json!(true));
        settings.insert("dpi_label".into(), json!("flash"));
        settings.extend(stored.settings);
        Ok(Self {
            current: stored.current.rem_euclid(PROFILE_COUNT as i64) as usize,
            profiles,
            macros: stored.macros,
            settings,
        })
    }

    /// A missing file means factory settings. An unreadable one is an error, so that a later
    /// `save` can never overwrite the user's profiles with defaults.
    pub fn load(path: &Path) -> Result<Self> {
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) if e.kind() == io::ErrorKind::NotFound => "{}".into(),
            Err(e) => return Err(format!("Không đọc được {}: {e}", path.display())),
        };
        Self::parse(&text).map_err(|e| format!("Tệp hồ sơ lỗi {}: {e}", path.display()))
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        let write = || -> io::Result<()> {
            if let Some(dir) = path.parent() {
                fs::create_dir_all(dir)?;
            }
            let tmp = path.with_extension("tmp");
            fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
            fs::rename(tmp, path)
        };
        write().map_err(|e| format!("Không lưu được {}: {e}", path.display()))
    }

    pub fn profile(&self) -> &Profile {
        &self.profiles[self.current]
    }

    pub fn profile_mut(&mut self) -> &mut Profile {
        &mut self.profiles[self.current]
    }
}

// -- pushing settings to the mouse ----------------------------------------------

pub fn apply_dpi<T: Transport>(mouse: &mut Mouse<T>, p: &Profile) -> Result<()> {
    mouse.set_dpi(&p.dpi.values, &p.dpi.enabled, p.dpi.current)
}

pub fn apply_lighting<T: Transport>(mouse: &mut Mouse<T>, p: &Profile) -> Result<()> {
    let l = &p.lighting;
    let key = l.mode.to_string();
    let colors: Vec<Rgb> = match l.mode {
        LIGHT_BREATHING => l
            .palette
            .iter()
            .zip(&l.selected)
            .filter(|(_, on)| **on)
            .map(|(c, _)| *c)
            .collect(),
        LIGHT_STEADY => vec![l.steady_color],
        _ => Vec::new(),
    };
    let setting = |m: &BTreeMap<String, u8>| m.get(&key).copied().unwrap_or(2);
    mouse.set_lighting(l.mode, setting(&l.speed), setting(&l.brightness), &colors)
}

pub fn apply_power<T: Transport>(mouse: &mut Mouse<T>, p: &Profile) -> Result<()> {
    mouse.set_power(p.power.sleep, p.power.light_off_moving)?;
    mouse.set_motion_wakeup(p.power.motion_wakeup)
}

pub fn apply_button<T: Transport>(
    mouse: &mut Mouse<T>,
    macros: &BTreeMap<String, Macro>,
    p: &Profile,
    button: Button,
) -> Result<()> {
    let action = p.buttons.get(&button).unwrap_or(&Action::Disable);
    let slot = p.macro_slot(button);
    if let Action::Macro { name, .. } = action {
        let events = macros.get(name).map_or(&[][..], |m| &m.events);
        mouse.upload_macro(slot, &encode_events(events))?;
    }
    mouse.set_key(button as u8, action.encode(slot))
}

pub fn apply_profile<T: Transport>(
    mouse: &mut Mouse<T>,
    macros: &BTreeMap<String, Macro>,
    p: &Profile,
) -> Result<()> {
    apply_dpi(mouse, p)?;
    mouse.set_dpi_colors(&p.dpi.colors)?;
    mouse.set_polling(p.polling)?;
    apply_lighting(mouse, p)?;
    apply_power(mouse, p)?;
    BUTTON_ORDER
        .into_iter()
        .try_for_each(|b| apply_button(mouse, macros, p, b))
}

pub fn apply_all<T: Transport>(mouse: &mut Mouse<T>, state: &State) -> Result<()> {
    apply_profile(mouse, &state.macros, state.profile())
}
