//! The few building blocks egui does not provide.

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Rect, Response, Role, Sense, Stroke, StrokeKind,
    Ui, WidgetInfo, WidgetText, pos2, vec2,
};

use super::theme::{self, colors};

pub fn card_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(colors().card)
        .stroke(Stroke::new(1.0, colors().border))
        .corner_radius(12)
        .inner_margin(16)
}

/// A bordered block that takes the full width.
pub fn card<R>(ui: &mut Ui, content: impl FnOnce(&mut Ui) -> R) -> R {
    card_frame()
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            content(ui)
        })
        .inner
}

pub fn section(ui: &mut Ui, icon: &str, title: &str) {
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(icon)
                .size(18.0)
                .color(colors().accent_text),
        );
        ui.label(egui::RichText::new(title).font(theme::heading_font(16.0)));
    });
}

/// The one call to action of a view.
pub fn primary(text: impl Into<String>) -> egui::Button<'static> {
    egui::Button::new(egui::RichText::new(text).color(colors().on_accent)).fill(colors().accent)
}

/// Destructive actions are outlined, so they never look like the primary one.
pub fn danger(text: impl Into<String>) -> egui::Button<'static> {
    egui::Button::new(egui::RichText::new(text).color(colors().danger))
        .stroke(Stroke::new(1.0, colors().danger))
}

/// Background, hover and focus ring shared by the painted widgets.
fn surface(ui: &Ui, response: &Response, rect: Rect, selected: bool, idle: Color32) {
    let fill = if selected {
        colors().selected.gamma_multiply(0.7)
    } else if response.hovered() {
        colors().control
    } else {
        idle
    };
    let stroke = if response.has_focus() {
        Stroke::new(2.0, colors().accent_text)
    } else if selected {
        Stroke::new(1.0, colors().accent)
    } else if response.hovered() {
        Stroke::new(1.0, colors().muted)
    } else {
        Stroke::NONE
    };
    ui.painter()
        .rect(rect, 10.0, fill, stroke, StrokeKind::Inside);
}

fn describe(response: &Response, ui: &Ui, selected: bool, label: &str) {
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::selected(Role::Button, enabled, selected, label));
}

fn text(ui: &Ui, at: egui::Pos2, anchor: Align2, value: &str, font: FontId, color: Color32) {
    ui.painter().text(at, anchor, value, font, color);
}

/// One entry of the sidebar; icon only when `compact`.
pub fn nav_item(ui: &mut Ui, icon: &str, label: &str, selected: bool, compact: bool) -> Response {
    let size = vec2(ui.available_width(), 40.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    describe(&response, ui, selected, label);
    surface(ui, &response, rect, selected, Color32::TRANSPARENT);
    if selected {
        let bar = Rect::from_min_size(rect.min + vec2(0.0, 8.0), vec2(3.0, rect.height() - 16.0));
        ui.painter()
            .rect_filled(bar, CornerRadius::same(2), colors().accent);
    }
    let color = if selected {
        colors().text
    } else {
        colors().muted
    };
    let icon_color = if selected {
        colors().accent_text
    } else {
        colors().muted
    };
    let icon_x = if compact {
        rect.center().x
    } else {
        rect.left() + 24.0
    };
    let at = pos2(icon_x, rect.center().y);
    text(
        ui,
        at,
        Align2::CENTER_CENTER,
        icon,
        FontId::proportional(20.0),
        icon_color,
    );
    if compact {
        return response.on_hover_text(label);
    }
    let at = pos2(rect.left() + 46.0, rect.center().y);
    text(
        ui,
        at,
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(14.0),
        color,
    );
    response
}

/// A numbered row that opens something: "(3)  Name  ········  value  >".
pub fn setting_row(ui: &mut Ui, number: usize, name: &str, value: &str) -> Response {
    let size = vec2(ui.available_width(), 52.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    describe(&response, ui, false, &format!("{name}: {value}"));
    surface(ui, &response, rect, false, colors().card);
    let hot = response.hovered() || response.has_focus();
    let center = pos2(rect.left() + 28.0, rect.center().y);
    badge(ui, center, number, hot);
    let y = rect.center().y;
    let at = pos2(rect.left() + 52.0, y);
    text(
        ui,
        at,
        Align2::LEFT_CENTER,
        name,
        FontId::proportional(14.0),
        colors().muted,
    );
    let at = pos2(rect.right() - 36.0, y);
    // The value is elided rather than allowed to run into the name.
    let width = (rect.width() - 230.0).max(80.0);
    let galley = WidgetText::from(value).into_galley(
        ui,
        Some(egui::TextWrapMode::Truncate),
        width,
        FontId::proportional(14.0),
    );
    let top_left = at - vec2(galley.size().x, galley.size().y / 2.0);
    ui.painter().galley(top_left, galley, colors().text);
    let at = pos2(rect.right() - 18.0, y);
    text(
        ui,
        at,
        Align2::CENTER_CENTER,
        theme::icon::CARET,
        FontId::proportional(14.0),
        colors().muted,
    );
    response
}

/// The round number that ties a row to a marker on the mouse picture.
pub fn badge(ui: &Ui, center: egui::Pos2, number: usize, hot: bool) {
    let fill = if hot {
        colors().accent
    } else {
        colors().control
    };
    let ring = Stroke::new(
        1.5,
        if hot {
            colors().on_accent
        } else {
            colors().muted
        },
    );
    ui.painter().circle(center, 12.0, fill, ring);
    let font = theme::heading_font(13.0);
    let color = if hot {
        colors().on_accent
    } else {
        colors().text
    };
    text(
        ui,
        center,
        Align2::CENTER_CENTER,
        &number.to_string(),
        font,
        color,
    );
}

/// A large selectable choice.
pub fn tile(
    ui: &mut Ui,
    size: egui::Vec2,
    title: &str,
    subtitle: &str,
    selected: bool,
) -> Response {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    describe(&response, ui, selected, &format!("{title} {subtitle}"));
    surface(ui, &response, rect, selected, colors().card);
    if !selected && !response.hovered() && !response.has_focus() {
        let border = Stroke::new(1.0, colors().border);
        ui.painter()
            .rect_stroke(rect, 10.0, border, StrokeKind::Inside);
    }
    let shift = if subtitle.is_empty() { 0.0 } else { 10.0 };
    let at = rect.center() - vec2(0.0, shift);
    text(
        ui,
        at,
        Align2::CENTER_CENTER,
        title,
        theme::heading_font(18.0),
        colors().text,
    );
    if !subtitle.is_empty() {
        let at = rect.center() + vec2(0.0, 15.0);
        let color = if selected {
            colors().text
        } else {
            colors().muted
        };
        text(
            ui,
            at,
            Align2::CENTER_CENTER,
            subtitle,
            FontId::proportional(12.0),
            color,
        );
    }
    response
}

/// A labelled on/off switch spanning the width. Returns true when toggled.
pub fn switch(ui: &mut Ui, on: &mut bool, title: &str, help: &str) -> bool {
    let size = vec2(ui.available_width(), 48.0);
    let (rect, mut response) = ui.allocate_exact_size(size, Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let (enabled, state) = (ui.is_enabled(), *on);
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, enabled, state, title));
    surface(ui, &response, rect, false, Color32::TRANSPARENT);
    let at = pos2(rect.left() + 8.0, rect.center().y - 9.0);
    text(
        ui,
        at,
        Align2::LEFT_CENTER,
        title,
        FontId::proportional(14.0),
        colors().text,
    );
    let at = pos2(rect.left() + 8.0, rect.center().y + 11.0);
    text(
        ui,
        at,
        Align2::LEFT_CENTER,
        help,
        FontId::proportional(12.0),
        colors().muted,
    );
    let track =
        Rect::from_center_size(pos2(rect.right() - 34.0, rect.center().y), vec2(44.0, 24.0));
    let fill = if *on {
        colors().accent
    } else {
        colors().control
    };
    let stroke = Stroke::new(1.0, if *on { colors().accent } else { colors().muted });
    ui.painter()
        .rect(track, 12.0, fill, stroke, StrokeKind::Inside);
    let x = if *on {
        track.right() - 12.0
    } else {
        track.left() + 12.0
    };
    ui.painter().circle_filled(
        pos2(x, track.center().y),
        8.0,
        if *on {
            colors().on_accent
        } else {
            colors().muted
        },
    );
    response.changed()
}
