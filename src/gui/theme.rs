//! Design tokens, bundled fonts and the egui style. Colors are named here and nowhere else.

use std::cell::Cell;
use std::sync::Arc;

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle,
};
use nplayaim::palette::Palette;

/// The current palette as egui colors. Only meaningful on the UI thread, after [`apply`].
#[derive(Clone, Copy)]
pub struct Colors {
    pub bg: Color32,
    pub sidebar: Color32,
    pub card: Color32,
    pub control: Color32,
    pub border: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub accent: Color32,
    pub on_accent: Color32,
    pub selected: Color32,
    pub accent_text: Color32,
    pub ok: Color32,
    pub warn: Color32,
    pub danger: Color32,
}

impl From<Palette> for Colors {
    fn from(p: Palette) -> Self {
        let c = |[r, g, b]: [u8; 3]| Color32::from_rgb(r, g, b);
        Self {
            bg: c(p.bg),
            sidebar: c(p.sidebar),
            card: c(p.card),
            control: c(p.control),
            border: c(p.border),
            text: c(p.text),
            muted: c(p.muted),
            accent: c(p.accent),
            on_accent: c(p.on_accent),
            selected: c(p.selected),
            accent_text: c(p.accent_text),
            ok: c(p.ok),
            warn: c(p.warn),
            danger: c(p.danger),
        }
    }
}

thread_local! {
    static CURRENT: Cell<Option<Colors>> = const { Cell::new(None) };
}

pub fn colors() -> Colors {
    CURRENT.get().unwrap_or_else(|| Palette::default().into())
}

/// Icons from the Phosphor font (regular weight).
pub mod icon {
    pub const MOUSE: &str = "\u{e33a}";
    pub const GAUGE: &str = "\u{e628}";
    pub const LIGHT: &str = "\u{e2dc}";
    pub const POLLING: &str = "\u{e2de}";
    pub const BATTERY: &str = "\u{e0c2}";
    pub const RECORD: &str = "\u{e3ee}";
    pub const STOP: &str = "\u{e46c}";
    pub const CHIP: &str = "\u{e610}";
    pub const WARNING: &str = "\u{e4e2}";
    pub const CHECK: &str = "\u{e184}";
    pub const PLUS: &str = "\u{e3d4}";
    pub const PENCIL: &str = "\u{e3b4}";
    pub const TRASH: &str = "\u{e4a6}";
    pub const UP: &str = "\u{e08e}";
    pub const DOWN: &str = "\u{e03e}";
    pub const UPLOAD: &str = "\u{e4c0}";
    pub const DOWNLOAD: &str = "\u{e20c}";
    pub const RESET: &str = "\u{e038}";
    pub const GEAR: &str = "\u{e270}";
    pub const CARET: &str = "\u{e13a}";
    pub const KEYBOARD: &str = "\u{e2d8}";
    pub const CLICK: &str = "\u{e7c8}";
    pub const MOVE: &str = "\u{e0a4}";
    pub const SAVE: &str = "\u{e248}";
    pub const PROFILE: &str = "\u{e4c4}";
    pub const MACRO: &str = "\u{e2f0}";
}

pub fn heading_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("heading".into()))
}

fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    for (name, bytes) in [
        (
            "body",
            &include_bytes!("../../assets/fonts/BeVietnamPro-Regular.ttf")[..],
        ),
        (
            "display",
            &include_bytes!("../../assets/fonts/ChakraPetch-SemiBold.ttf")[..],
        ),
        (
            "icons",
            &include_bytes!("../../assets/fonts/Phosphor.ttf")[..],
        ),
    ] {
        fonts
            .font_data
            .insert(name.into(), Arc::new(FontData::from_static(bytes)));
    }
    // egui's own fonts stay as the fallback for arrows and other symbols.
    let defaults = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    for (family, first) in [
        (FontFamily::Proportional, "body"),
        (FontFamily::Name("heading".into()), "display"),
    ] {
        let mut list = vec![first.to_string(), "icons".into()];
        list.extend(defaults.iter().cloned());
        fonts.families.insert(family, list);
    }
    fonts
}

/// Once per window.
pub fn install_fonts(ctx: &egui::Context) {
    ctx.set_fonts(fonts());
}

/// Switches the window to `palette`; call again when the desktop's colors change.
pub fn apply(ctx: &egui::Context, palette: Palette) {
    let c = Colors::from(palette);
    CURRENT.set(Some(c));
    let theme = if palette.dark {
        egui::Theme::Dark
    } else {
        egui::Theme::Light
    };
    ctx.set_theme(theme);
    ctx.style_mut_of(theme, |style| {
        style.text_styles = [
            (TextStyle::Small, FontId::proportional(12.0)),
            (TextStyle::Body, FontId::proportional(14.0)),
            (TextStyle::Button, FontId::proportional(14.0)),
            (TextStyle::Monospace, FontId::monospace(13.0)),
            (TextStyle::Heading, heading_font(22.0)),
        ]
        .into();
        style.spacing.item_spacing = egui::vec2(8.0, 8.0);
        style.spacing.button_padding = egui::vec2(12.0, 6.0);
        style.spacing.interact_size = egui::vec2(40.0, 32.0);
        style.spacing.icon_width = 18.0;

        let v = &mut style.visuals;
        *v = if palette.dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };
        v.panel_fill = c.bg;
        v.window_fill = c.card;
        v.window_stroke = Stroke::new(1.0, c.border);
        v.extreme_bg_color = c.bg;
        v.faint_bg_color = c.control;
        v.weak_text_color = Some(c.muted);
        v.warn_fg_color = c.warn;
        v.error_fg_color = c.danger;
        v.hyperlink_color = c.accent_text;
        v.selection.bg_fill = c.selected;
        v.selection.stroke = Stroke::new(1.0, c.text);
        v.slider_trailing_fill = true;
        v.interact_cursor = Some(egui::CursorIcon::PointingHand);
        v.menu_corner_radius = CornerRadius::same(10);
        v.window_corner_radius = CornerRadius::same(14);

        let radius = CornerRadius::same(8);
        let widgets = &mut v.widgets;
        widgets.noninteractive.bg_stroke = Stroke::new(1.0, c.border);
        widgets.noninteractive.fg_stroke = Stroke::new(1.0, c.text);
        for (w, fill, border) in [
            (&mut widgets.inactive, c.control, Stroke::NONE),
            (&mut widgets.hovered, c.border, Stroke::new(1.0, c.muted)),
            // egui draws keyboard focus with the "active" visuals.
            (
                &mut widgets.active,
                c.border,
                Stroke::new(2.0, c.accent_text),
            ),
            (&mut widgets.open, c.control, Stroke::new(1.0, c.border)),
        ] {
            w.bg_fill = fill;
            w.weak_bg_fill = fill;
            w.bg_stroke = border;
            w.fg_stroke = Stroke::new(1.5, c.text);
            w.corner_radius = radius;
        }
    });
}
