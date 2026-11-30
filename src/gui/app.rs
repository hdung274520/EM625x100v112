//! The settings window.

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::thread;
use std::time::Duration;

use eframe::egui;
use nplayaim::core::{Core, Section};
use nplayaim::labels;
use nplayaim::palette::Palette;
use nplayaim::profile::BUTTON_ORDER;
use nplayaim::protocol::{
    DPI_CODES, LIGHT_BREATHING, LIGHT_NEON, LIGHT_OFF, LIGHT_STEADY, code_to_dpi, dpi_to_code,
    snap_dpi,
};
use serde_json::json;

use super::dialogs::{Confirm, Dialog, Keyboard, Outcome};
use super::macros::MacroPage;
use super::theme::{self, colors, icon};
use super::{APP_NAME, Event, Shared, Snapshot, badge, dpi_label, flag, platform, widgets};

const LIGHT_MODES: [(u8, &str); 4] = [
    (LIGHT_OFF, "Tắt"),
    (LIGHT_BREATHING, "Nhịp thở"),
    (LIGHT_STEADY, "Đứng yên"),
    (LIGHT_NEON, "Neon (đổi màu)"),
];

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Buttons,
    Dpi,
    Light,
    Polling,
    Power,
    Macro,
    Device,
}

/// (page, icon, name, what it is for)
const PAGES: [(Page, &str, &str, &str); 7] = [
    (
        Page::Buttons,
        icon::MOUSE,
        "Nút bấm",
        "Gán chức năng cho 6 nút. Thay đổi được ghi vào chuột ngay.",
    ),
    (
        Page::Dpi,
        icon::GAUGE,
        "DPI",
        "Nút DPI chuyển vòng qua các mức đang bật.",
    ),
    (
        Page::Light,
        icon::LIGHT,
        "Đèn LED",
        "Hiệu ứng và màu đèn trên chuột.",
    ),
    (
        Page::Polling,
        icon::POLLING,
        "Tần số",
        "Tần số cao cho độ trễ thấp hơn nhưng tốn pin hơn.",
    ),
    (
        Page::Power,
        icon::BATTERY,
        "Nguồn",
        "Pin và chế độ tiết kiệm điện.",
    ),
    (
        Page::Macro,
        icon::MACRO,
        "Macro",
        "Ghi chuỗi phím và chuột để gán vào nút.",
    ),
    (
        Page::Device,
        icon::CHIP,
        "Thiết bị",
        "Thông tin chuột và khôi phục cài đặt.",
    ),
];

struct App {
    shared: Arc<Shared>,
    page: Page,
    dialog: Option<Dialog>,
    macros: MacroPage,
    keyboard: Keyboard,
    keys: Vec<(u8, bool)>,
    art: Option<egui::TextureHandle>,
    /// The colors currently applied.
    palette: Palette,
}

/// The desktop's colors, or neutral ones following the window system's light/dark setting.
fn palette(shared: &Shared, ctx: &egui::Context) -> Palette {
    shared
        .appearance()
        .unwrap_or_else(|| Palette::fallback(ctx.system_theme() != Some(egui::Theme::Light), None))
}

fn load_art(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    let png = image::load_from_memory(badge::MOUSE_PNG).ok()?.to_rgba8();
    let size = [png.width() as usize, png.height() as usize];
    let pixels = egui::ColorImage::from_rgba_unmultiplied(size, &png);
    Some(ctx.load_texture("mouse", pixels, egui::TextureOptions::LINEAR))
}

/// Blocks until the window is closed.
pub fn show(shared: Arc<Shared>) -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(APP_NAME)
            .with_app_id("io.github.nplayaim.Control")
            .with_inner_size([1040.0, 700.0])
            .with_min_inner_size([760.0, 520.0])
            // Linux takes the icon from the desktop entry instead.
            .with_icon(egui::IconData {
                rgba: badge::app_icon(64),
                width: 64,
                height: 64,
            }),
        ..Default::default()
    };
    eframe::run_native(
        APP_NAME,
        options,
        Box::new(move |cc| {
            *shared.window.lock().unwrap_or_else(|e| e.into_inner()) = Some(cc.egui_ctx.clone());
            theme::install_fonts(&cc.egui_ctx);
            let palette = palette(&shared, &cc.egui_ctx);
            theme::apply(&cc.egui_ctx, palette);
            Ok(Box::new(App {
                page: Page::Buttons,
                dialog: None,
                macros: MacroPage::default(),
                keyboard: Keyboard::default(),
                keys: Vec::new(),
                art: load_art(&cc.egui_ctx),
                palette,
                shared,
            }))
        }),
    )
}

impl App {
    fn capturing(&mut self) -> bool {
        match &mut self.dialog {
            Some(d) => d.capture().is_some(),
            None => self.page == Page::Macro && self.macros.recording,
        }
    }

    fn sidebar(&mut self, ui: &mut egui::Ui, core: &Core, compact: bool) {
        egui::Panel::bottom("status")
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::new())
            .show(ui, |ui| device_status(ui, core, compact));
        ui.horizontal(|ui| {
            ui.add_space(if compact { 6.0 } else { 8.0 });
            ui.label(
                egui::RichText::new(icon::MOUSE)
                    .size(26.0)
                    .color(colors().accent_text),
            );
            if !compact {
                ui.label(egui::RichText::new("NPLAY AIM").font(theme::heading_font(19.0)));
            }
        });
        ui.add_space(12.0);
        for (page, glyph, name, _) in PAGES {
            if widgets::nav_item(ui, glyph, name, self.page == page, compact).clicked() {
                self.page = page;
                self.macros.recording = false;
            }
        }
    }

    fn header(&mut self, ui: &mut egui::Ui, core: &mut Core) {
        let Some(&(_, _, title, help)) = PAGES.iter().find(|p| p.0 == self.page) else {
            return;
        };
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.set_width((ui.available_width() - 360.0).max(160.0));
                ui.heading(title);
                ui.add(egui::Label::new(egui::RichText::new(help).color(colors().muted)).wrap());
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                ui.menu_button(format!("{}  Tùy chọn", icon::GEAR), |ui| {
                    self.options_menu(ui, core)
                });
                ui.menu_button(format!("{}  Hồ sơ", icon::PROFILE), |ui| {
                    self.profile_menu(ui, core)
                });
                let mut profile = core.state.current;
                egui::ComboBox::from_id_salt("profile")
                    .width(140.0)
                    .truncate()
                    .selected_text(core.state.profile().name.as_str())
                    .show_ui(ui, |ui| {
                        for (k, p) in core.state.profiles.iter().enumerate() {
                            ui.selectable_value(&mut profile, k, &p.name);
                        }
                    });
                core.switch_profile(profile);
            });
        });
        let warning = match (&core.error, &core.info) {
            (Some(e), _) => Some(e.clone()),
            (None, Some((i, _))) if !i.online => {
                Some("Chuột đang ngủ hoặc tắt — di chuyển chuột để đánh thức".into())
            }
            _ => None,
        };
        if let Some(text) = warning {
            widgets::card_frame()
                .stroke(egui::Stroke::new(1.0, colors().warn))
                .inner_margin(10)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal_wrapped(|ui| {
                        ui.colored_label(colors().warn, format!("{}  {text}", icon::WARNING));
                        if text.contains("udev") && ui.button("Hướng dẫn quyền").clicked() {
                            self.dialog = Some(Dialog::PermissionHelp);
                        }
                    });
                });
        }
    }

    fn profile_menu(&mut self, ui: &mut egui::Ui, core: &mut Core) {
        if ui
            .button(format!("{}  Ghi toàn bộ hồ sơ vào chuột", icon::UPLOAD))
            .clicked()
        {
            core.touch(Section::All);
            core.say("Đang ghi toàn bộ hồ sơ vào chuột");
        }
        ui.separator();
        if ui
            .button(format!("{}  Đổi tên hồ sơ…", icon::PENCIL))
            .clicked()
        {
            self.dialog = Some(Dialog::RenameProfile(core.state.profile().name.clone()));
        }
        if ui
            .button(format!("{}  Nhập hồ sơ…", icon::DOWNLOAD))
            .clicked()
        {
            self.file_dialog(None);
        }
        if ui.button(format!("{}  Xuất hồ sơ…", icon::SAVE)).clicked() {
            self.file_dialog(Some(format!("{}.json", core.state.profile().name)));
        }
        if ui
            .button(format!("{}  Đặt lại hồ sơ về mặc định…", icon::RESET))
            .clicked()
        {
            self.dialog = Some(Dialog::Confirm(Confirm::ResetProfile));
        }
    }

    /// Imports, or exports when a file name is suggested. Runs aside so the window stays alive.
    fn file_dialog(&self, save_as: Option<String>) {
        let shared = self.shared.clone();
        thread::spawn(move || {
            let dialog = rfd::FileDialog::new().add_filter("Hồ sơ JSON", &["json"]);
            let (file, export) = match save_as {
                Some(name) => (
                    dialog.set_file_name(name.replace('/', "-")).save_file(),
                    true,
                ),
                None => (dialog.pick_file(), false),
            };
            let Some(file) = file else { return };
            let mut core = shared.core();
            let result = if export {
                core.export_profile(&file).map(|()| "Đã xuất hồ sơ")
            } else {
                core.import_profile(&file).map(|()| "Đã nhập hồ sơ")
            };
            match result {
                Ok(done) => core.say(done),
                Err(e) => core.say(e),
            }
            drop(core);
            shared.send(Event::Changed);
        });
    }

    fn options_menu(&mut self, ui: &mut egui::Ui, core: &mut Core) {
        ui.menu_button("Hiển thị DPI", |ui| {
            let current = dpi_label(core);
            for (mode, text) in [
                ("flash", "Hiện nhanh khi đổi DPI"),
                ("always", "Luôn hiện trên icon khay"),
                ("off", "Không hiện"),
            ] {
                if ui.radio(current == mode, text).clicked() {
                    core.set_setting("dpi_label", json!(mode));
                }
            }
        });
        for (key, text) in [
            ("notify_dpi", "Thông báo hệ thống khi đổi DPI"),
            ("notify_battery", "Cảnh báo pin yếu"),
        ] {
            let mut on = flag(core, key);
            if ui.checkbox(&mut on, text).changed() {
                core.set_setting(key, json!(on));
            }
        }
        if let Some(mut on) = platform::autostart_enabled()
            && ui.checkbox(&mut on, "Chạy nền khi đăng nhập").changed()
            && let Err(e) = platform::set_autostart(on)
        {
            core.say(format!("Không đổi được tự khởi động: {e}"));
        }
        ui.separator();
        if ui.button("Cài đặt chuột của hệ thống").clicked() && !platform::system_mouse_settings()
        {
            core.say("Không tìm thấy trình cài đặt chuột của hệ thống");
        }
        if ui.button("Giới thiệu").clicked() {
            self.dialog = Some(Dialog::About);
        }
        if ui.button("Thoát").clicked() {
            self.shared.send(Event::Quit);
        }
    }

    fn buttons_page(&mut self, ui: &mut egui::Ui, core: &mut Core) {
        let wide = ui.available_width() > 640.0;
        ui.horizontal_top(|ui| {
            // The picture is drawn after the rows so that it knows which one is hovered, but it
            // keeps its place on the left.
            let art_slot = wide.then(|| {
                let size = egui::vec2(240.0, 400.0);
                let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                ui.add_space(8.0);
                rect
            });
            let mut hot = None;
            let mut open = None;
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                for (n, button) in BUTTON_ORDER.into_iter().enumerate() {
                    let action = core.state.profile().buttons.get(&button);
                    let value = action.map_or_else(|| "Tắt".into(), labels::describe);
                    let row = widgets::setting_row(ui, n + 1, labels::button_name(button), &value);
                    if row.hovered() || row.has_focus() {
                        hot = Some(n);
                    }
                    if row.clicked() {
                        open = Some(button);
                    }
                }
                ui.add_space(8.0);
                if ui
                    .button(format!(
                        "{}  Khôi phục mặc định cho tất cả nút",
                        icon::RESET
                    ))
                    .clicked()
                {
                    core.reset_buttons();
                }
            });
            if let (Some(rect), Some(art)) = (art_slot, &self.art)
                && let Some(clicked) = mouse_picture(ui, rect, art, hot)
            {
                open = BUTTON_ORDER.get(clicked).copied();
            }
            if let Some(button) = open {
                self.dialog = Some(Dialog::action(core, button));
            }
        });
    }

    fn device_page(&mut self, ui: &mut egui::Ui, core: &mut Core) {
        widgets::card(ui, |ui| {
            widgets::section(ui, icon::CHIP, "Thông tin");
            egui::Grid::new("device")
                .num_columns(2)
                .spacing([32.0, 10.0])
                .show(ui, |ui| {
                    let mut row = |name: &str, value: String| {
                        ui.colored_label(colors().muted, name);
                        ui.label(value);
                        ui.end_row();
                    };
                    match &core.info {
                        Some((i, mode)) => {
                            let state = if i.online {
                                "đang hoạt động"
                            } else {
                                "đang ngủ/tắt"
                            };
                            row("Mẫu", format!("Nplay AIM ({})", i.model));
                            row("Kết nối", format!("{} — chuột {state}", link_name(mode)));
                            row("Cảm biến", i.sensor_name());
                            row("Firmware", i.firmware.clone());
                        }
                        None => row("Kết nối", "Không kết nối".into()),
                    }
                });
        });
        widgets::card(ui, |ui| {
            widgets::section(ui, icon::SAVE, "Đồng bộ");
            ui.colored_label(colors().muted, "Ghi lại toàn bộ hồ sơ đang chọn vào chuột.");
            if ui
                .add(widgets::primary(format!(
                    "{}  Ghi toàn bộ hồ sơ vào chuột",
                    icon::UPLOAD
                )))
                .clicked()
            {
                core.touch(Section::All);
                core.say("Đang ghi toàn bộ hồ sơ vào chuột");
            }
        });
        widgets::card(ui, |ui| {
            widgets::section(ui, icon::WARNING, "Vùng nguy hiểm");
            ui.colored_label(
                colors().muted,
                "Đưa chuột và hồ sơ hiện tại về thiết lập của nhà sản xuất.",
            );
            if ui
                .add(widgets::danger(format!(
                    "{}  Khôi phục cài đặt gốc…",
                    icon::RESET
                )))
                .clicked()
            {
                self.dialog = Some(Dialog::Confirm(Confirm::FactoryReset));
            }
        });
    }
}

fn link_name(mode: &str) -> &'static str {
    match mode {
        "wired" => "Cáp USB",
        _ => "Đầu thu 2.4 GHz",
    }
}

fn battery_color(percent: u8) -> egui::Color32 {
    match percent {
        0..=15 => colors().danger,
        16..=30 => colors().warn,
        _ => colors().ok,
    }
}

/// Connection, battery and DPI, always visible at the bottom of the sidebar.
fn device_status(ui: &mut egui::Ui, core: &Core, compact: bool) {
    let (dot, state, battery) = match &core.info {
        Some((i, mode)) if i.online => {
            let charging = if i.charging == 1 {
                " · đang sạc"
            } else {
                ""
            };
            (
                colors().ok,
                format!("{}{charging}", link_name(mode)),
                Some(i.battery),
            )
        }
        Some(_) => (colors().warn, "Ngoại tuyến".to_string(), None),
        None => (colors().muted, "Không kết nối".to_string(), None),
    };
    if compact {
        let text = battery.map_or_else(|| "—".into(), |b| format!("{b}%"));
        ui.vertical_centered(|ui| ui.colored_label(dot, text).on_hover_text(state));
        return;
    }
    widgets::card_frame().inner_margin(12).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(egui::vec2(8.0, 16.0), egui::Sense::hover());
            ui.painter().circle_filled(rect.center(), 4.0, dot);
            ui.label(egui::RichText::new(state).small());
        });
        ui.label(
            egui::RichText::new(format!("{} DPI", core.current_dpi()))
                .font(theme::heading_font(20.0)),
        );
        if let Some(b) = battery {
            ui.add(
                egui::ProgressBar::new(f32::from(b) / 100.0)
                    .desired_height(6.0)
                    .fill(battery_color(b)),
            );
            ui.label(
                egui::RichText::new(format!("Pin {b}%"))
                    .small()
                    .color(colors().muted),
            );
        }
    });
}

/// Where each button of [`BUTTON_ORDER`] sits on the picture, as fractions of its size.
const MARKERS: [(f32, f32); 6] = [
    (0.27, 0.17), // left
    (0.76, 0.17), // right
    (0.50, 0.15), // wheel
    (0.07, 0.37), // front side
    (0.09, 0.52), // back side
    (0.50, 0.33), // DPI
];

/// Draws the mouse with a numbered marker per button; returns the marker that was clicked.
fn mouse_picture(
    ui: &mut egui::Ui,
    slot: egui::Rect,
    art: &egui::TextureHandle,
    hot: Option<usize>,
) -> Option<usize> {
    let size = art.size_vec2();
    let size = size * (slot.width() / size.x).min(slot.height() / size.y);
    let rect = egui::Rect::from_center_size(slot.center(), size);
    ui.painter().circle_filled(
        rect.center(),
        slot.width() * 0.5,
        colors().accent.gamma_multiply(0.07),
    );
    egui::Image::new(art).paint_at(ui, rect);
    let mut clicked = None;
    for (n, (x, y)) in MARKERS.into_iter().enumerate() {
        let center = rect.min + egui::vec2(x * rect.width(), y * rect.height());
        let area = egui::Rect::from_center_size(center, egui::vec2(28.0, 28.0));
        // The rows are the keyboard path; the markers are a pointer shortcut.
        let response = ui.interact(area, ui.scope_id().with(("marker", n)), egui::Sense::CLICK);
        widgets::badge(ui, center, n + 1, hot == Some(n) || response.hovered());
        if response.clicked() {
            clicked = Some(n);
        }
    }
    clicked
}

fn dpi_page(ui: &mut egui::Ui, core: &mut Core) {
    ui.spacing_mut().item_spacing.y = 6.0;
    for i in 0..6 {
        let d = &core.state.profile().dpi;
        let (value, enabled, current, color) =
            (d.values[i], d.enabled[i], d.current == i, d.colors[i]);
        let border = if current {
            colors().accent
        } else {
            colors().border
        };
        widgets::card_frame()
            .stroke(egui::Stroke::new(if current { 2.0 } else { 1.0 }, border))
            .inner_margin(egui::Margin::symmetric(14, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let mut on = enabled;
                    if ui
                        .checkbox(&mut on, "")
                        .on_hover_text("Bật/tắt mức này")
                        .changed()
                    {
                        core.set_level_enabled(i, on);
                    }
                    ui.add_enabled_ui(enabled, |ui| {
                        ui.allocate_ui_with_layout(
                            egui::vec2(78.0, 40.0),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| {
                                ui.set_min_width(78.0);
                                ui.spacing_mut().item_spacing.y = 0.0;
                                ui.label(
                                    egui::RichText::new(format!("Mức {}", i + 1))
                                        .small()
                                        .color(colors().muted),
                                );
                                ui.label(
                                    egui::RichText::new(value.to_string())
                                        .font(theme::heading_font(22.0)),
                                );
                            },
                        );
                        ui.spacing_mut().slider_width = (ui.available_width() - 270.0).max(100.0);
                        // The slider walks the sensor's own DPI table.
                        let mut code = dpi_to_code(value);
                        let slider = egui::Slider::new(&mut code, 1..=DPI_CODES).show_value(false);
                        if ui.add(slider).changed()
                            && let Some(dpi) = code_to_dpi(code)
                        {
                            core.set_level_value(i, dpi);
                        }
                        let mut typed = value;
                        let field = egui::DragValue::new(&mut typed)
                            .range(200..=10000)
                            .speed(50.0)
                            .update_while_editing(false);
                        if ui.add_sized([64.0, 32.0], field).changed() && snap_dpi(typed) != value {
                            core.set_level_value(i, typed);
                        }
                        let mut rgb = color;
                        if ui
                            .color_edit_button_srgb(&mut rgb)
                            .on_hover_text("Màu đèn báo")
                            .changed()
                            && rgb != color
                        {
                            core.state.profile_mut().dpi.colors[i] = rgb;
                            core.touch(Section::Colors);
                        }
                        let label = if current {
                            format!("{} Đang dùng", icon::CHECK)
                        } else {
                            "Chọn".into()
                        };
                        let pick = egui::Button::new(label).selected(current);
                        if ui.add_sized([104.0, 32.0], pick).clicked() {
                            core.select_level(i);
                        }
                    });
                });
            });
    }
    ui.colored_label(
        colors().muted,
        "PixArt PAW3325: 200 – 10000 DPI, bước 100 tới 5000 DPI, sau đó theo bảng của cảm biến.",
    );
}

fn light_page(ui: &mut egui::Ui, core: &mut Core) {
    let mut changed = false;
    let mut save_only = false;
    let mut last_color = false;
    let lighting = &mut core.state.profile_mut().lighting;
    ui.horizontal_wrapped(|ui| {
        for (mode, name) in LIGHT_MODES {
            let size = egui::vec2(150.0, 56.0);
            if widgets::tile(ui, size, name, "", lighting.mode == mode).clicked()
                && lighting.mode != mode
            {
                lighting.mode = mode;
                changed = true;
            }
        }
    });
    let mode = lighting.mode;
    let key = mode.to_string();
    widgets::card(ui, |ui| {
        ui.spacing_mut().slider_width = 260.0;
        if mode == LIGHT_OFF {
            ui.colored_label(colors().muted, "Đèn đang tắt — tiết kiệm pin nhất.");
        }
        if matches!(mode, LIGHT_BREATHING | LIGHT_NEON) {
            let mut speed = lighting.speed.get(&key).copied().unwrap_or(2);
            if ui
                .add(egui::Slider::new(&mut speed, 1..=3).text("Tốc độ"))
                .changed()
            {
                lighting.speed.insert(key.clone(), speed);
                changed = true;
            }
        }
        if mode == LIGHT_STEADY {
            let mut level = lighting.brightness.get(&key).copied().unwrap_or(4);
            let slider = egui::Slider::new(&mut level, 1..=4)
                .text("Độ sáng")
                .custom_formatter(|v, _| format!("{}%", v * 25.0))
                .custom_parser(|s| {
                    s.trim_end_matches('%')
                        .parse::<f64>()
                        .ok()
                        .map(|v| v / 25.0)
                });
            if ui.add(slider).changed() {
                lighting.brightness.insert(key, level);
                changed = true;
            }
            ui.horizontal(|ui| {
                ui.spacing_mut().interact_size = egui::vec2(56.0, 36.0);
                changed |= ui
                    .color_edit_button_srgb(&mut lighting.steady_color)
                    .changed();
                ui.label("Màu đèn");
            });
        }
        if mode == LIGHT_BREATHING {
            ui.add_space(4.0);
            ui.colored_label(
                colors().muted,
                "Đánh dấu các màu được dùng (theo thứ tự). Bấm vào ô màu để đổi màu.",
            );
            ui.horizontal_top(|ui| {
                ui.spacing_mut().interact_size = egui::vec2(56.0, 40.0);
                ui.spacing_mut().item_spacing.x = 16.0;
                let chosen = lighting.selected.iter().filter(|&&on| on).count();
                for (color, selected) in lighting.palette.iter_mut().zip(&mut lighting.selected) {
                    ui.allocate_ui_with_layout(
                        egui::vec2(56.0, 80.0),
                        egui::Layout::top_down(egui::Align::Center),
                        |ui| {
                            if ui.color_edit_button_srgb(color).changed() {
                                changed |= *selected;
                                save_only |= !*selected;
                            }
                            let mut on = *selected;
                            if ui.checkbox(&mut on, "").changed() {
                                if !on && chosen <= 1 {
                                    last_color = true;
                                } else {
                                    *selected = on;
                                    changed = true;
                                }
                            }
                        },
                    );
                }
            });
        }
    });
    if last_color {
        core.say("Chọn ít nhất một màu");
    }
    if changed {
        core.touch(Section::Lighting);
    } else if save_only {
        core.save();
    }
}

fn polling_page(ui: &mut egui::Ui, core: &mut Core) {
    let current = core.state.profile().polling;
    let mut hz = current;
    ui.horizontal_wrapped(|ui| {
        for value in [125u32, 250, 500, 1000] {
            let delay = 1000u32.checked_div(value).unwrap_or(0);
            let size = egui::vec2(150.0, 96.0);
            let title = format!("{value} Hz");
            if widgets::tile(
                ui,
                size,
                &title,
                &format!("trễ {delay} ms"),
                value == current,
            )
            .clicked()
            {
                hz = value;
            }
        }
    });
    if hz != current {
        core.state.profile_mut().polling = hz;
        core.touch(Section::Polling);
    }
    ui.colored_label(
        colors().muted,
        format!("Chuột đang được đặt báo cáo {hz} lần mỗi giây."),
    );
}

fn power_page(ui: &mut egui::Ui, core: &mut Core) {
    widgets::card(ui, |ui| {
        widgets::section(ui, icon::BATTERY, "Pin");
        match &core.info {
            Some((i, _)) if i.online => {
                let state = match i.charging {
                    1 => "Đang sạc",
                    2 => "Đã sạc đầy",
                    _ => "Đang dùng pin",
                };
                ui.horizontal(|ui| {
                    let percent = egui::RichText::new(format!("{}%", i.battery))
                        .font(theme::heading_font(44.0))
                        .color(battery_color(i.battery));
                    ui.label(percent);
                    ui.colored_label(colors().muted, state);
                });
                ui.add(
                    egui::ProgressBar::new(f32::from(i.battery) / 100.0)
                        .desired_height(10.0)
                        .fill(battery_color(i.battery)),
                );
            }
            _ => {
                ui.colored_label(colors().muted, "Chuột ngoại tuyến");
            }
        }
    });
    let power = &mut core.state.profile_mut().power;
    let (changed, wakeup) = widgets::card(ui, |ui| {
        widgets::section(ui, icon::POLLING, "Tiết kiệm điện");
        ui.spacing_mut().slider_width = 260.0;
        let slider = egui::Slider::new(&mut power.sleep, 3..=10)
            .clamping(egui::SliderClamping::Edits)
            .suffix(" phút")
            .text("Tự ngủ sau");
        let mut changed = ui.add(slider).changed();
        changed |= widgets::switch(
            ui,
            &mut power.light_off_moving,
            "Tắt đèn khi di chuột",
            "Tiết kiệm pin khi đang sử dụng",
        );
        let wakeup = widgets::switch(
            ui,
            &mut power.motion_wakeup,
            "Di chuyển để đánh thức",
            "Tắt thì phải bấm nút để đánh thức chuột",
        );
        (changed, wakeup)
    });
    if changed {
        core.touch(Section::Power);
    }
    if wakeup {
        core.touch(Section::Wakeup);
    }
}

impl eframe::App for App {
    fn raw_input_hook(&mut self, _: &egui::Context, input: &mut egui::RawInput) {
        if self.capturing() {
            self.keys.extend(self.keyboard.take(&mut input.events));
        } else {
            self.keyboard.reset();
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if self.shared.quitting.load(Ordering::SeqCst) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        let wanted = palette(&self.shared, &ctx);
        if wanted != self.palette {
            self.palette = wanted;
            theme::apply(&ctx, wanted);
            ctx.request_repaint();
        }
        let shared = self.shared.clone();
        let mut core = shared.core();
        let before = (Snapshot::of(&core), core.next_deadline());

        let keys = std::mem::take(&mut self.keys);
        match &mut self.dialog {
            Some(d) => {
                if let Some(capture) = d.capture() {
                    keys.into_iter()
                        .for_each(|(usage, down)| capture.feed(usage, down));
                }
            }
            None => self.macros.record_input(&ctx, &mut core, keys),
        }

        let compact = ctx.content_rect().width() < 900.0;
        egui::Panel::left("nav")
            .resizable(false)
            .exact_size(if compact { 64.0 } else { 204.0 })
            .frame(
                egui::Frame::new()
                    .fill(colors().sidebar)
                    .inner_margin(egui::Margin::symmetric(8, 14)),
            )
            .show(ui, |ui| self.sidebar(ui, &core, compact));
        let content = egui::Frame::new().fill(colors().bg).inner_margin(20);
        egui::CentralPanel::default().frame(content).show(ui, |ui| {
            self.header(ui, &mut core);
            ui.add_space(12.0);
            if self.page == Page::Macro {
                self.macros.ui(ui, &mut core, &mut self.dialog);
                return;
            }
            egui::ScrollArea::vertical()
                .auto_shrink(false)
                .show(ui, |ui| {
                    // Very wide rows are harder to scan.
                    ui.set_max_width(ui.available_width().min(900.0));
                    ui.spacing_mut().item_spacing.y = 12.0;
                    match self.page {
                        Page::Buttons => self.buttons_page(ui, &mut core),
                        Page::Dpi => dpi_page(ui, &mut core),
                        Page::Light => light_page(ui, &mut core),
                        Page::Polling => polling_page(ui, &mut core),
                        Page::Power => power_page(ui, &mut core),
                        Page::Device => self.device_page(ui, &mut core),
                        Page::Macro => {}
                    }
                });
        });
        let toast = core
            .toast
            .as_ref()
            .filter(|(_, at)| at.elapsed() < Duration::from_secs(4));
        if let Some((text, _)) = toast {
            // Floats over the page, so that nothing jumps when it appears.
            egui::Area::new(egui::Id::unique("toast"))
                .anchor(egui::Align2::CENTER_BOTTOM, [0.0, -16.0])
                .interactable(false)
                .order(egui::Order::Foreground)
                .show(&ctx, |ui| {
                    widgets::card_frame()
                        .stroke(egui::Stroke::new(1.0, colors().muted))
                        .inner_margin(12)
                        .show(ui, |ui| ui.add(egui::Label::new(text).extend()));
                });
            ctx.request_repaint_after(Duration::from_secs(1));
        }

        if let Some(mut dialog) = self.dialog.take() {
            match dialog.show(&ctx, &mut core, self.macros.default_delay) {
                None => self.dialog = Some(dialog),
                Some(Outcome::Nothing) => {}
                Some(Outcome::Select(name)) => self.macros.select(name),
                Some(Outcome::Insert(events)) => self.macros.insert(&mut core, events),
            }
        }

        let changed = before != (Snapshot::of(&core), core.next_deadline());
        drop(core);
        if changed {
            self.shared.send(Event::Changed);
        }
    }
}
