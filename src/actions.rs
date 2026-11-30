//! Button functions and macro events with their 3-byte firmware encodings.

use serde::{Deserialize, Serialize};

pub const MAX_DELAY: u32 = 4095;
/// 15 chunks x 25 bytes / 3
pub const MAX_EVENTS: usize = 125;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MouseButton {
    Left = 0x01,
    Right = 0x02,
    Middle = 0x04,
    Back = 0x08,
    Forward = 0x10,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DpiOp {
    Loop = 1,
    Up = 2,
    Down = 3,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MacroMode {
    #[default]
    Count = 2,
    UntilRelease = 1,
    Toggle = 4,
}

fn default_interval() -> i64 {
    50
}

fn one() -> i64 {
    1
}

fn yes() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Action {
    Mouse {
        button: MouseButton,
    },
    Fire {
        #[serde(default = "default_interval")]
        interval: i64,
        #[serde(default)]
        loops: i64,
    },
    Triple,
    Dpi {
        op: DpiOp,
    },
    DpiLock {
        dpi: u32,
    },
    SwitchEffect,
    Combo {
        #[serde(default)]
        mods: u8,
        #[serde(default)]
        key: u8,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
    },
    Media {
        usage: u16,
    },
    Macro {
        #[serde(default, rename = "macro")]
        name: String,
        #[serde(default)]
        mode: MacroMode,
        #[serde(default = "one")]
        count: i64,
    },
    #[serde(other)]
    Disable,
}

impl Action {
    pub fn encode(&self, macro_slot: u8) -> [u8; 3] {
        let byte = |v: i64, min: i64| v.clamp(min, 255) as u8;
        match *self {
            Self::Mouse { button } => [0x10, button as u8, 0],
            Self::Fire { interval, loops } => [0x30, byte(interval, 5), byte(loops, 0)],
            Self::Triple => [0x30, 0x32, 0x03],
            Self::Dpi { op } => [0x40, op as u8, 0],
            Self::DpiLock { dpi } => [0x50, (dpi / 100).saturating_sub(1) as u8, 0],
            Self::SwitchEffect => [0x60, 0x04, 0],
            Self::Combo { mods, key, .. } => [0x70, mods, key],
            Self::Media { usage } => [0x80, usage as u8, (usage >> 8) as u8],
            Self::Macro { mode, count, .. } => {
                let count = if mode == MacroMode::Count {
                    byte(count, 0)
                } else {
                    0
                };
                [0x90, ((mode as u8) << 4) | (macro_slot & 0x0F), count]
            }
            Self::Disable => [0; 3],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Axis {
    X = 0x40,
    Y = 0x50,
    Wheel = 0x60,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "lowercase")]
pub enum Event {
    /// `code` is a HID keyboard usage.
    Key {
        code: u8,
        #[serde(default = "yes")]
        down: bool,
        #[serde(default)]
        delay: u32,
    },
    Mouse {
        button: MouseButton,
        #[serde(default = "yes")]
        down: bool,
        #[serde(default)]
        delay: u32,
    },
    Move {
        axis: Axis,
        value: i32,
        #[serde(default)]
        delay: u32,
    },
}

impl Event {
    /// Milliseconds to wait after this event.
    pub fn delay_mut(&mut self) -> &mut u32 {
        match self {
            Self::Key { delay, .. } | Self::Mouse { delay, .. } | Self::Move { delay, .. } => delay,
        }
    }

    /// `[flags | type | delay_hi4, delay_lo8, code]`; flag 0x80 = release.
    pub fn encode(&self) -> [u8; 3] {
        let release = |down: bool| if down { 0 } else { 0x80 };
        let (head, delay, code) = match *self {
            // Modifiers 0xE0..=0xE7 are sent as a bit mask.
            Self::Key {
                code: code @ 0xE0..=0xE7,
                down,
                delay,
            } => (release(down) | 0x20, delay, 1 << (code - 0xE0)),
            Self::Key { code, down, delay } => (release(down) | 0x30, delay, code),
            Self::Mouse {
                button,
                down,
                delay,
            } => (release(down) | 0x10, delay, button as u8),
            Self::Move { axis, value, delay } => (axis as u8, delay, value as u8),
        };
        let delay = delay.min(MAX_DELAY);
        [head | (delay >> 8) as u8, delay as u8, code]
    }
}

pub fn encode_events(events: &[Event]) -> Vec<u8> {
    events
        .iter()
        .take(MAX_EVENTS)
        .flat_map(Event::encode)
        .collect()
}
