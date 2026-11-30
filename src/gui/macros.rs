//! Macro library editor: record keyboard and mouse input, edit events and delays.

use std::time::Instant;

use eframe::egui::{self, PointerButton};
use nplayaim::actions::{Axis, Event, MAX_DELAY, MAX_EVENTS, MouseButton};
use nplayaim::core::Core;
use nplayaim::labels::describe_event;

use super::dialogs::{Capture, Dialog};
use super::theme::{colors, icon};
use super::widgets;

pub struct MacroPage {
    current: String,
    selected: Option<usize>,
    pub recording: bool,
    real_delay: bool,
    pub default_delay: u32,
    last: Option<Instant>,
    /// Where mouse input is recorded, as drawn in the last frame.
    area: egui::Rect,
}

impl Default for MacroPage {
    fn default() -> Self {
        Self {
            current: String::new(),
            selected: None,
            recording: false,
            real_delay: true,
            default_delay: 50,
            last: None,
            area: egui::Rect::NOTHING,
        }
    }
}

fn recorded_button(button: PointerButton) -> MouseButton {
    match button {
        PointerButton::Primary => MouseButton::Left,
        PointerButton::Secondary => MouseButton::Right,
        PointerButton::Middle => MouseButton::Middle,
        PointerButton::Extra1 => MouseButton::Back,
        PointerButton::Extra2 => MouseButton::Forward,
    }
}

impl MacroPage {
    pub fn select(&mut self, name: String) {
        self.current = name;
        self.selected = None;
        self.recording = false;
    }

    fn record(&mut self, core: &mut Core, event: Event) {
        let now = Instant::now();
        let gap = self
            .last
            .filter(|_| self.real_delay)
            .map(|t| now.duration_since(t).as_millis().min(u128::from(MAX_DELAY)) as u32);
        self.last = Some(now);
        if !core.record_event(&self.current, event, gap, self.default_delay) {
            self.recording = false;
            core.say("Macro đã đầy");
        }
        self.selected = None;
    }

    /// Records the captured keys, and the clicks and scrolling inside the recording area.
    pub fn record_input(&mut self, ctx: &egui::Context, core: &mut Core, keys: Vec<(u8, bool)>) {
        if !self.recording {
            return;
        }
        for (code, down) in keys {
            self.record(
                core,
                Event::Key {
                    code,
                    down,
                    delay: 0,
                },
            );
        }
        let (events, pointer) = ctx.input(|i| (i.raw.events.clone(), i.pointer.latest_pos()));
        for event in events {
            match event {
                egui::Event::PointerButton {
                    pos,
                    button,
                    pressed,
                    ..
                } if self.area.contains(pos) => {
                    let button = recorded_button(button);
                    self.record(
                        core,
                        Event::Mouse {
                            button,
                            down: pressed,
                            delay: 0,
                        },
                    );
                }
                egui::Event::MouseWheel { delta, .. }
                    if delta.y != 0.0 && pointer.is_some_and(|p| self.area.contains(p)) =>
                {
                    let value = if delta.y > 0.0 { 1 } else { -1 };
                    self.record(
                        core,
                        Event::Move {
                            axis: Axis::Wheel,
                            value,
                            delay: 0,
                        },
                    );
                }
                _ => {}
            }
        }
    }

    /// Inserts after the selected event.
    pub fn insert(&mut self, core: &mut Core, events: Vec<Event>) {
        if core.macro_is_full(&self.current, events.len()) {
            core.say("Macro đã đầy");
            return;
        }
        let Some(m) = core.state.macros.get_mut(&self.current) else {
            return;
        };
        let at = self
            .selected
            .map_or(m.events.len(), |i| (i + 1).min(m.events.len()));
        let last = (at + events.len()).checked_sub(1);
        m.events.splice(at..at, events);
        self.selected = last;
        core.macro_changed(&self.current);
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, core: &mut Core, dialog: &mut Option<Dialog>) {
        if !core.state.macros.contains_key(&self.current) {
            let first = core.state.macros.keys().next().cloned().unwrap_or_default();
            self.select(first);
        }
        egui::Panel::left("macro-list")
            .resizable(false)
            .exact_size(230.0)
            .show_separator_line(false)
            .frame(egui::Frame::new().inner_margin(egui::Margin {
                right: 12,
                ..Default::default()
            }))
            .show(ui, |ui| {
                widgets::card(ui, |ui| {
                    ui.set_min_height(ui.available_height());
                    widgets::section(ui, icon::MACRO, "Danh sách");
                    if ui
                        .add(widgets::primary(format!("{}  Macro mới", icon::PLUS)))
                        .clicked()
                    {
                        let mut free = (1..).map(|n| format!("Macro {n}"));
                        let text = free.find(|n| !core.state.macros.contains_key(n));
                        *dialog = Some(Dialog::MacroName {
                            old: None,
                            text: text.unwrap_or_default(),
                        });
                    }
                    ui.horizontal(|ui| {
                        let some = !self.current.is_empty();
                        let rename = egui::Button::new(format!("{} Đổi tên", icon::PENCIL));
                        if ui.add_enabled(some, rename).clicked() {
                            let old = Some(self.current.clone());
                            *dialog = Some(Dialog::MacroName {
                                old,
                                text: self.current.clone(),
                            });
                        }
                        let delete = egui::Button::new(icon::TRASH);
                        if ui
                            .add_enabled(some, delete)
                            .on_hover_text("Xóa macro")
                            .clicked()
                        {
                            match core.macro_users(&self.current) {
                                users if users.is_empty() => {
                                    *dialog = Some(Dialog::DeleteMacro(self.current.clone()));
                                }
                                users => core.say(format!(
                                    "Macro đang được gán trong: {}",
                                    users.join(", ")
                                )),
                            }
                        }
                    });
                    ui.separator();
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        let names: Vec<String> = core.state.macros.keys().cloned().collect();
                        for name in names {
                            let row = egui::Button::new((name.as_str(), egui::Atom::grow()))
                                .selected(name == self.current)
                                .truncate()
                                .min_size(egui::vec2(ui.available_width(), 32.0));
                            if ui.add(row).clicked() {
                                self.select(name);
                            }
                        }
                    });
                });
            });
        egui::CentralPanel::default()
            .frame(egui::Frame::new())
            .show(ui, |ui| {
                widgets::card(ui, |ui| {
                    ui.set_min_height(ui.available_height());
                    self.editor(ui, core, dialog);
                });
            });
    }

    fn editor(&mut self, ui: &mut egui::Ui, core: &mut Core, dialog: &mut Option<Dialog>) {
        let Some(count) = core.state.macros.get(&self.current).map(|m| m.events.len()) else {
            ui.colored_label(
                colors().muted,
                "Chưa chọn macro. Bấm “Macro mới” ở bên trái để bắt đầu.",
            );
            return;
        };
        ui.horizontal_wrapped(|ui| {
            let record = if self.recording {
                widgets::primary(format!("{}  Dừng ghi", icon::STOP))
            } else {
                widgets::danger(format!("{}  Ghi", icon::RECORD))
            };
            if ui.add(record).clicked() {
                self.recording = !self.recording;
                self.last = None;
                self.selected = None;
            }
            ui.checkbox(&mut self.real_delay, "Tự chèn độ trễ thực");
            ui.label("Mặc định");
            ui.add(
                egui::DragValue::new(&mut self.default_delay)
                    .range(0..=MAX_DELAY)
                    .suffix(" ms"),
            );
        });
        let mut edit: Option<(usize, usize)> = None;
        let mut remove = None;
        let mut clear = false;
        ui.add_enabled_ui(!self.recording, |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui.button(format!("{} Phím…", icon::KEYBOARD)).clicked() {
                    *dialog = Some(Dialog::InsertKey(Capture::default()));
                }
                if ui.button(format!("{} Click…", icon::CLICK)).clicked() {
                    *dialog = Some(Dialog::InsertClick(MouseButton::Left));
                }
                if ui
                    .button(format!("{} Cuộn / di chuyển…", icon::MOVE))
                    .clicked()
                {
                    *dialog = Some(Dialog::InsertMove(Axis::X, 10));
                }
                ui.separator();
                let at = self.selected.filter(|&i| i < count);
                let up = at.is_some_and(|i| i > 0);
                if ui
                    .add_enabled(up, egui::Button::new(icon::UP))
                    .on_hover_text("Đưa lên")
                    .clicked()
                {
                    edit = at.map(|i| (i, i - 1));
                }
                let down = at.is_some_and(|i| i + 1 < count);
                if ui
                    .add_enabled(down, egui::Button::new(icon::DOWN))
                    .on_hover_text("Đưa xuống")
                    .clicked()
                {
                    edit = at.map(|i| (i, i + 1));
                }
                let delete = egui::Button::new(icon::TRASH);
                if ui
                    .add_enabled(at.is_some(), delete)
                    .on_hover_text("Xóa sự kiện đang chọn")
                    .clicked()
                {
                    remove = at;
                }
                clear = ui
                    .add_enabled(count > 0, egui::Button::new("Xóa hết"))
                    .clicked();
            });
        });
        if self.recording {
            let size = egui::vec2(ui.available_width(), 72.0);
            let (rect, _) = ui.allocate_exact_size(size, egui::Sense::click_and_drag());
            ui.painter().rect(
                rect,
                10.0,
                colors().accent.gamma_multiply(0.12),
                (2.0, colors().accent),
                egui::StrokeKind::Inside,
            );
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                format!(
                    "{}  Đang ghi — gõ phím, click hoặc cuộn trong ô này",
                    icon::RECORD
                ),
                egui::FontId::proportional(14.0),
                colors().accent_text,
            );
            self.area = rect;
        } else {
            self.area = egui::Rect::NOTHING;
        }
        ui.separator();
        ui.colored_label(colors().muted, format!("{count}/{MAX_EVENTS} sự kiện"));
        let mut delay_changed = false;
        let Some(m) = core.state.macros.get_mut(&self.current) else {
            return;
        };
        egui::ScrollArea::vertical()
            .stick_to_bottom(self.recording)
            .show(ui, |ui| {
                if m.events.is_empty() {
                    ui.label("Macro trống. Bấm Ghi rồi gõ phím / click chuột, hoặc chèn sự kiện.");
                }
                for (i, event) in m.events.iter_mut().enumerate() {
                    ui.horizontal(|ui| {
                        let number = egui::RichText::new(format!("{:>3}", i + 1))
                            .monospace()
                            .color(colors().muted);
                        ui.label(number);
                        // The growing atom pushes the text to the left edge.
                        let text = describe_event(event);
                        let row = egui::Button::new((text, egui::Atom::grow()))
                            .selected(self.selected == Some(i))
                            .min_size(egui::vec2((ui.available_width() - 110.0).max(160.0), 30.0));
                        if ui.add(row).clicked() {
                            self.selected = Some(i);
                        }
                        let delay = egui::DragValue::new(event.delay_mut())
                            .range(0..=MAX_DELAY)
                            .suffix(" ms");
                        delay_changed |= ui.add(delay).changed();
                    });
                }
            });
        let mut changed = delay_changed;
        if let Some((from, to)) = edit {
            m.events.swap(from, to);
            self.selected = Some(to);
            changed = true;
        }
        if let Some(i) = remove {
            m.events.remove(i);
            self.selected = m.events.len().checked_sub(1).map(|last| i.min(last));
            changed = true;
        }
        if clear {
            m.events.clear();
            self.selected = None;
            changed = true;
        }
        if changed {
            core.macro_changed(&self.current);
        }
    }
}
