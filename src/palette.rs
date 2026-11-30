//! The app's colors, derived from the desktop's. Whatever the desktop picks, text drawn with these
//! keeps a contrast of at least 4.5:1.

use std::collections::HashMap;

use crate::protocol::Rgb;

const MIN_CONTRAST: f32 = 4.5;

/// What a desktop tells us.
#[derive(Clone, Copy)]
pub struct Base {
    pub bg: Rgb,
    pub sidebar: Rgb,
    pub card: Rgb,
    pub control: Rgb,
    pub text: Rgb,
    pub muted: Rgb,
    pub accent: Rgb,
    pub ok: Rgb,
    pub warn: Rgb,
    pub danger: Rgb,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub dark: bool,
    pub bg: Rgb,
    pub sidebar: Rgb,
    pub card: Rgb,
    pub control: Rgb,
    pub border: Rgb,
    pub text: Rgb,
    pub muted: Rgb,
    /// Fill of the main action; draw `on_accent` on it.
    pub accent: Rgb,
    pub on_accent: Rgb,
    /// Fill of a selected item; `text` is readable on it.
    pub selected: Rgb,
    /// The accent adjusted to be readable on the surfaces.
    pub accent_text: Rgb,
    pub ok: Rgb,
    pub warn: Rgb,
    pub danger: Rgb,
}

fn luminance(c: Rgb) -> f32 {
    let linear = c.map(|v| {
        let v = f32::from(v) / 255.0;
        if v <= 0.040_45 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    });
    0.2126 * linear[0] + 0.7152 * linear[1] + 0.0722 * linear[2]
}

pub fn contrast(a: Rgb, b: Rgb) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

fn mix(from: Rgb, to: Rgb, t: f32) -> Rgb {
    std::array::from_fn(|i| {
        let (a, b) = (f32::from(from[i]), f32::from(to[i]));
        (a + (b - a) * t).round() as u8
    })
}

/// `color`, moved toward `toward` only as far as needed to be readable on every surface.
fn readable(color: Rgb, surfaces: &[Rgb], toward: Rgb) -> Rgb {
    (0..=20)
        .map(|step| mix(color, toward, step as f32 / 20.0))
        .find(|&c| surfaces.iter().all(|&s| contrast(c, s) >= MIN_CONTRAST))
        .unwrap_or(toward)
}

impl From<Base> for Palette {
    fn from(b: Base) -> Self {
        let dark = luminance(b.bg) < luminance(b.text);
        // The far end of the scale, in case the desktop's own text color is too weak.
        let extreme = if dark { [255; 3] } else { [0; 3] };
        // Light schemes often make buttons the same white as the cards and rely on borders.
        let control = if contrast(b.control, b.card) < 1.08 {
            mix(b.card, b.text, 0.1)
        } else {
            b.control
        };
        let surfaces = [b.bg, b.sidebar, b.card, control];
        let text = readable(b.text, &surfaces, extreme);
        // A tint of the accent, faded until the text on it is readable.
        let selected = readable_fill(mix(b.card, b.accent, 0.55), b.card, text);
        let on_accent = if contrast([255; 3], b.accent) >= contrast([0; 3], b.accent) {
            [255; 3]
        } else {
            [0; 3]
        };
        let fix = |c| readable(c, &surfaces, text);
        Self {
            dark,
            bg: b.bg,
            sidebar: b.sidebar,
            card: b.card,
            control,
            border: mix(b.card, text, 0.14),
            text,
            muted: fix(b.muted),
            accent: b.accent,
            on_accent,
            selected,
            accent_text: fix(b.accent),
            ok: fix(b.ok),
            warn: fix(b.warn),
            danger: fix(b.danger),
        }
    }
}

fn readable_fill(fill: Rgb, toward: Rgb, text: Rgb) -> Rgb {
    (0..=20)
        .map(|step| mix(fill, toward, step as f32 / 20.0))
        .find(|&f| contrast(text, f) >= MIN_CONTRAST)
        .unwrap_or(toward)
}

impl Default for Palette {
    fn default() -> Self {
        Self::fallback(true, None)
    }
}

impl Palette {
    /// Neutral surfaces for desktops that only say "dark or light" and perhaps an accent.
    pub fn fallback(dark: bool, accent: Option<Rgb>) -> Self {
        let accent = accent.unwrap_or([0xE1, 0x1D, 0x48]);
        let base = if dark {
            Base {
                bg: [0x0E, 0x0F, 0x13],
                sidebar: [0x14, 0x16, 0x1C],
                card: [0x18, 0x1B, 0x22],
                control: [0x23, 0x27, 0x31],
                text: [0xEC, 0xEE, 0xF2],
                muted: [0xA6, 0xAD, 0xBB],
                accent,
                ok: [0x34, 0xD3, 0x99],
                warn: [0xFB, 0xBF, 0x24],
                danger: [0xFF, 0x6B, 0x84],
            }
        } else {
            Base {
                bg: [0xF3, 0xF4, 0xF7],
                sidebar: [0xE9, 0xEB, 0xF0],
                card: [0xFF, 0xFF, 0xFF],
                control: [0xE6, 0xE8, 0xEE],
                text: [0x16, 0x1A, 0x22],
                muted: [0x55, 0x5D, 0x6B],
                accent,
                ok: [0x05, 0x7A, 0x55],
                warn: [0x92, 0x5F, 0x00],
                danger: [0xC0, 0x12, 0x3C],
            }
        };
        base.into()
    }

    /// KDE writes the active color scheme into `kdeglobals`. `None` if it holds no colors.
    pub fn from_kdeglobals(file: &str) -> Option<Self> {
        let mut group = "";
        let mut colors = HashMap::new();
        for line in file.lines().map(str::trim) {
            if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                group = name;
            } else if let Some((key, value)) = line.split_once('=') {
                let parts: Vec<u8> = value
                    .split(',')
                    .filter_map(|v| v.trim().parse().ok())
                    .collect();
                if let [r, g, b, ..] = parts[..] {
                    colors.insert((group, key.trim()), [r, g, b]);
                }
            }
        }
        let get = |group, key| colors.get(&(group, key)).copied();
        let bg = get("Colors:Window", "BackgroundNormal")?;
        let text = get("Colors:Window", "ForegroundNormal")?;
        let card = get("Colors:View", "BackgroundNormal").unwrap_or(bg);
        let accent = get("General", "AccentColor")
            .or_else(|| get("Colors:Selection", "BackgroundNormal"))?;
        let window = |key, or| get("Colors:Window", key).unwrap_or(or);
        let fallback = Self::fallback(luminance(bg) < luminance(text), None);
        Some(
            Base {
                bg,
                sidebar: window("BackgroundAlternate", bg),
                card,
                control: get("Colors:Button", "BackgroundNormal").unwrap_or(card),
                text,
                muted: window("ForegroundInactive", fallback.muted),
                accent,
                ok: window("ForegroundPositive", fallback.ok),
                warn: window("ForegroundNeutral", fallback.warn),
                danger: window("ForegroundNegative", fallback.danger),
            }
            .into(),
        )
    }
}
