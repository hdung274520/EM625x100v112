//! Modal dialogs and keyboard capture.

use std::collections::BTreeSet;

use eframe::egui::{self, Key};
use nplayaim::actions::{Action, Axis, Event, MacroMode, MouseButton};
use nplayaim::core::{Core, Section};
use nplayaim::labels::{self, combo_name};
use nplayaim::profile::Button;

use super::theme::{colors, icon};
use super::{platform, widgets};

/// Physical key -> HID keyboard usage. egui reports the numeric keypad as the main keys.
pub fn hid_usage(key: Key) -> Option<u8> {
    use Key::*;
    const RUNS: [(Key, u8); 36] = [
        (A, 0x04),
        (B, 0x05),
        (C, 0x06),
        (D, 0x07),
        (E, 0x08),
        (F, 0x09),
        (G, 0x0A),
        (H, 0x0B),
        (I, 0x0C),
        (J, 0x0D),
        (K, 0x0E),
        (L, 0x0F),
        (M, 0x10),
        (N, 0x11),
        (O, 0x12),
        (P, 0x13),
        (Q, 0x14),
        (R, 0x15),
        (S, 0x16),
        (T, 0x17),
        (U, 0x18),
        (V, 0x19),
        (W, 0x1A),
        (X, 0x1B),
        (Y, 0x1C),
        (Z, 0x1D),
        (Num1, 0x1E),
        (Num2, 0x1F),
        (Num3, 0x20),
        (Num4, 0x21),
        (Num5, 0x22),
        (Num6, 0x23),
        (Num7, 0x24),
        (Num8, 0x25),
        (Num9, 0x26),
        (Num0, 0x27),
    ];
    if let Some((_, usage)) = RUNS.iter().find(|(k, _)| *k == key) {
        return Some(*usage);
    }
    const F_KEYS: [Key; 24] = [
        F1, F2, F3, F4, F5, F6, F7, F8, F9, F10, F11, F12, F13, F14, F15, F16, F17, F18, F19, F20,
        F21, F22, F23, F24,
    ];
    if let Some(i) = F_KEYS.iter().position(|k| *k == key) {
        let i = i as u8;
        return Some(if i < 12 { 0x3A + i } else { 0x68 + i - 12 });
    }
    Some(match key {
        Enter => 0x28,
        Escape => 0x29,
        Backspace => 0x2A,
        Tab => 0x2B,
        Space => 0x2C,
        Minus => 0x2D,
        Equals => 0x2E,
        OpenBracket => 0x2F,
        CloseBracket => 0x30,
        Backslash => 0x31,
        Semicolon => 0x33,
        Quote => 0x34,
        Backtick => 0x35,
        Comma => 0x36,
        Period => 0x37,
        Slash => 0x38,
        CapsLock => 0x39,
        PrintScreen => 0x46,
        ScrollLock => 0x47,
        Pause => 0x48,
        Insert => 0x49,
        Home => 0x4A,
        PageUp => 0x4B,
        Delete => 0x4C,
        End => 0x4D,
        PageDown => 0x4E,
        ArrowRight => 0x4F,
        ArrowLeft => 0x50,
        ArrowDown => 0x51,
        ArrowUp => 0x52,
        NumLock => 0x53,
        Plus => 0x57,
        IntlBackslash => 0x64,
        Menu => 0x65,
        ControlLeft => 0xE0,
        ShiftLeft => 0xE1,
        AltLeft => 0xE2,
        SuperLeft => 0xE3,
        ControlRight => 0xE4,
        ShiftRight => 0xE5,
        AltRight => 0xE6,
        SuperRight => 0xE7,
        _ => return None,
    })
}

/// Turns raw egui input into (HID usage, pressed) pairs.
#[derive(Default)]
pub struct Keyboard {
    held: BTreeSet<u8>,
}

impl Keyboard {
    /// Removes the keyboard events from `events`, so that keys do not also drive the UI.
    pub fn take(&mut self, events: &mut Vec<egui::Event>) -> Vec<(u8, bool)> {
        let mut out = Vec::new();
        events.retain(|e| {
            let (key, down) = match e {
                egui::Event::Key {
                    key,
                    physical_key,
                    pressed,
                    ..
                } => (physical_key.unwrap_or(*key), *pressed),
                // egui swallows the press of Ctrl+X/C/V and reports these instead.
                egui::Event::Cut => (Key::X, true),
                egui::Event::Copy => (Key::C, true),
                egui::Event::Paste(_) => (Key::V, true),
                egui::Event::Text(_) | egui::Event::Ime(_) => return false,
                _ => return true,
            };
            let Some(usage) = hid_usage(key) else {
                return false;
            };
            if down {
                // auto-repeat is ignored
                if self.held.insert(usage) {
                    out.push((usage, true));
                }
            } else {
                // Ctrl+V with an empty clipboard only ever reports the release.
                if !self.held.remove(&usage) {
                    out.push((usage, true));
                }
                out.push((usage, false));
            }
            false
        });
        out
    }

    pub fn reset(&mut self) {
        self.held.clear();
    }
}

/// "Click, then press a key", with the modifiers as check boxes.
#[derive(Default)]
pub struct Capture {
    pub mods: u8,
    pub key: u8,
    pub armed: bool,
}

impl Capture {
    pub fn feed(&mut self, usage: u8, down: bool) {
        if !self.armed || !down {
            return;
        }
        if usage >= 0xE0 {
            let bit = 1u8 << (usage - 0xE0);
            self.mods |= (bit | bit >> 4) & 0x0F;
        } else {
            self.key = usage;
            self.armed = false;
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui) {
        let text = if self.armed {
            "Nhấn một phím…".into()
        } else if self.key != 0 {
            combo_name(self.mods, self.key)
        } else {
            "Bấm để chọn phím".into()
        };
        if ui
            .add_sized([260.0, 32.0], egui::Button::new(text).selected(self.armed))
            .clicked()
        {
            self.armed = !self.armed;
        }
        ui.horizontal(|ui| {
            for (bit, name) in [(1, "Ctrl"), (2, "Shift"), (4, "Alt"), (8, "Win")] {
                let mut on = self.mods & bit != 0;
                if ui.checkbox(&mut on, name).changed() {
                    self.mods ^= bit;
                }
            }
        });
    }
}

#[derive(Clone, Copy)]
pub enum Confirm {
    ResetProfile,
    FactoryReset,
}

pub struct ActionDraft {
    button: Button,
    lock: u32,
    interval: i64,
    loops: i64,
    pub capture: Capture,
    macro_name: String,
    mode: MacroMode,
    count: i64,
}

pub enum Dialog {
    Action(ActionDraft),
    RenameProfile(String),
    Confirm(Confirm),
    /// `old` is `None` for a new macro.
    MacroName {
        old: Option<String>,
        text: String,
    },
    DeleteMacro(String),
    InsertKey(Capture),
    InsertClick(MouseButton),
    InsertMove(Axis, i32),
    PermissionHelp,
    About,
}

/// What the macro page has to do after a dialog closed.
pub enum Outcome {
    Nothing,
    Select(String),
    Insert(Vec<Event>),
}

impl Dialog {
    pub fn action(core: &Core, button: Button) -> Self {
        let current = core.state.profile().buttons.get(&button);
        let mut d = ActionDraft {
            button,
            lock: 400,
            interval: 50,
            loops: 0,
            capture: Capture::default(),
            macro_name: core.state.macros.keys().next().cloned().unwrap_or_default(),
            mode: MacroMode::Count,
            count: 1,
        };
        match current {
            Some(Action::DpiLock { dpi }) => d.lock = *dpi,
            Some(Action::Fire { interval, loops }) => (d.interval, d.loops) = (*interval, *loops),
            Some(Action::Combo { mods, key, .. }) => {
                (d.capture.mods, d.capture.key) = (*mods, *key)
            }
            Some(Action::Macro { name, mode, count }) => {
                (d.macro_name, d.mode, d.count) = (name.clone(), *mode, *count);
            }
            _ => {}
        }
        Self::Action(d)
    }

    /// The key capture that should receive keyboard input.
    pub fn capture(&mut self) -> Option<&mut Capture> {
        match self {
            Self::Action(d) => Some(&mut d.capture),
            Self::InsertKey(c) => Some(c),
            _ => None,
        }
        .filter(|c| c.armed)
    }

    /// Returns `Some` when the dialog is finished.
    pub fn show(&mut self, ctx: &egui::Context, core: &mut Core, delay: u32) -> Option<Outcome> {
        let modal = egui::Modal::new(egui::Id::unique("dialog"))
            .frame(widgets::card_frame().inner_margin(20))
            .backdrop_color(egui::Color32::from_black_alpha(170));
        let response = modal.show(ctx, |ui| {
            ui.set_width(460.0);
            self.body(ui, core, delay)
        });
        // Esc belongs to the key capture while it is armed.
        let dismissed = self.capture().is_none() && response.should_close();
        response.inner.or(dismissed.then_some(Outcome::Nothing))
    }

    fn body(&mut self, ui: &mut egui::Ui, core: &mut Core, delay: u32) -> Option<Outcome> {
        match self {
            Self::Action(draft) => draft.body(ui, core),
            Self::RenameProfile(name) => {
                ui.heading("Đổi tên hồ sơ");
                let enter = entry(ui, name);
                let (ok, cancel) = buttons(ui, "Đổi tên");
                if (ok || enter) && !name.trim().is_empty() {
                    core.state.profile_mut().name = name.trim().into();
                    core.save();
                    return Some(Outcome::Nothing);
                }
                cancel.then_some(Outcome::Nothing)
            }
            Self::Confirm(what) => {
                let (title, text, ok) = match what {
                    Confirm::ResetProfile => (
                        "Đặt lại hồ sơ?",
                        "Mọi thiết lập của hồ sơ hiện tại sẽ trở về mặc định của nhà sản xuất.",
                        "Đặt lại",
                    ),
                    Confirm::FactoryReset => (
                        "Khôi phục cài đặt gốc?",
                        "Chuột sẽ trở về thiết lập của nhà sản xuất và hồ sơ hiện tại cũng được đặt lại.",
                        "Khôi phục",
                    ),
                };
                ui.heading(title);
                ui.label(text);
                let (ok, cancel) = buttons(ui, ok);
                if ok {
                    match what {
                        Confirm::ResetProfile => core.reset_profile(),
                        Confirm::FactoryReset => core.factory_reset(),
                    }
                }
                (ok || cancel).then_some(Outcome::Nothing)
            }
            Self::MacroName { old, text } => {
                ui.heading(if old.is_some() {
                    "Đổi tên macro"
                } else {
                    "Tên macro mới"
                });
                let enter = entry(ui, text);
                let (ok, cancel) = buttons(ui, "Đồng ý");
                if ok || enter {
                    let name = text.trim();
                    let result = match old {
                        Some(old) => core.rename_macro(old, name),
                        None => core.new_macro(name),
                    };
                    return match result {
                        Ok(()) => Some(Outcome::Select(name.into())),
                        Err(e) => {
                            core.say(e);
                            Some(Outcome::Nothing)
                        }
                    };
                }
                cancel.then_some(Outcome::Nothing)
            }
            Self::DeleteMacro(name) => {
                ui.heading("Xóa macro?");
                ui.label(format!("“{name}” sẽ bị xóa vĩnh viễn."));
                let (ok, cancel) = buttons(ui, "Xóa");
                if ok && let Err(e) = core.delete_macro(name) {
                    core.say(e);
                }
                (ok || cancel).then_some(Outcome::Nothing)
            }
            Self::InsertKey(capture) => {
                ui.heading("Chèn phím (nhấn + nhả)");
                capture.ui(ui);
                let (ok, cancel) = buttons(ui, "Chèn");
                if ok {
                    let mods = (0..4).filter(|i| capture.mods & (1 << i) != 0);
                    let mut keys: Vec<u8> = mods.map(|i| 0xE0 + i).collect();
                    let key = |code, down| Event::Key { code, down, delay };
                    let release: Vec<Event> = keys.iter().rev().map(|&m| key(m, false)).collect();
                    let mut events: Vec<Event> = keys.drain(..).map(|m| key(m, true)).collect();
                    if capture.key != 0 {
                        events.extend([key(capture.key, true), key(capture.key, false)]);
                    }
                    events.extend(release);
                    return Some(Outcome::Insert(events));
                }
                cancel.then_some(Outcome::Nothing)
            }
            Self::InsertClick(button) => {
                ui.heading("Chèn click chuột");
                for b in labels::MOUSE_BUTTONS {
                    ui.radio_value(button, b, labels::mouse_name(b));
                }
                let (ok, cancel) = buttons(ui, "Chèn");
                if ok {
                    let click = |down| Event::Mouse {
                        button: *button,
                        down,
                        delay,
                    };
                    return Some(Outcome::Insert(vec![click(true), click(false)]));
                }
                cancel.then_some(Outcome::Nothing)
            }
            Self::InsertMove(axis, value) => {
                ui.heading("Chèn di chuyển / cuộn");
                ui.horizontal(|ui| {
                    ui.radio_value(axis, Axis::X, "Ngang (X)");
                    ui.radio_value(axis, Axis::Y, "Dọc (Y)");
                    ui.radio_value(axis, Axis::Wheel, "Cuộn");
                });
                ui.add(egui::Slider::new(value, -127..=127));
                let (ok, cancel) = buttons(ui, "Chèn");
                if ok {
                    let event = Event::Move {
                        axis: *axis,
                        value: *value,
                        delay,
                    };
                    return Some(Outcome::Insert(vec![event]));
                }
                cancel.then_some(Outcome::Nothing)
            }
            Self::PermissionHelp => {
                ui.heading("Cần quyền truy cập thiết bị");
                ui.add(egui::Label::new(platform::PERMISSION_HELP).selectable(true));
                ui.button("Đã hiểu").clicked().then_some(Outcome::Nothing)
            }
            Self::About => {
                ui.heading(format!("Nplay AIM {}", env!("CARGO_PKG_VERSION")));
                ui.label("Phần mềm cấu hình chuột Nplay AIM10 / M220.\nGiao thức được dịch ngược từ phần mềm Windows của hãng.");
                ui.button("Đóng").clicked().then_some(Outcome::Nothing)
            }
        }
    }
}

/// A focused text field; true when Enter was pressed in it.
fn entry(ui: &mut egui::Ui, text: &mut String) -> bool {
    let response = ui.text_edit_singleline(text);
    let enter = response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
    if !enter {
        response.request_focus();
    }
    enter
}

/// (confirmed, cancelled)
fn buttons(ui: &mut egui::Ui, ok: &str) -> (bool, bool) {
    ui.add_space(12.0);
    ui.horizontal(|ui| {
        let ok = ui.add(widgets::primary(ok)).clicked();
        (ok, ui.button("Hủy").clicked())
    })
    .inner
}

impl ActionDraft {
    fn body(&mut self, ui: &mut egui::Ui, core: &mut Core) -> Option<Outcome> {
        ui.heading(labels::button_name(self.button));
        ui.colored_label(colors().muted, "Chọn một chức năng cho nút này.");
        let current = core.state.profile().buttons.get(&self.button).cloned();
        let mut picked: Option<Action> = None;
        let height = (ui.ctx().content_rect().height() - 230.0).max(160.0);
        egui::ScrollArea::vertical()
            .max_height(height)
            .show(ui, |ui| {
                let mut choice = |ui: &mut egui::Ui, text: &str, action: Action| {
                    let selected = current
                        .as_ref()
                        .is_some_and(|c| c.encode(1) == action.encode(1));
                    if ui.add(egui::Button::new(text).selected(selected)).clicked() {
                        picked = Some(action);
                    }
                };
                widgets::section(ui, icon::MOUSE, "Chuột");
                ui.horizontal_wrapped(|ui| {
                    for button in labels::MOUSE_BUTTONS {
                        choice(ui, labels::mouse_name(button), Action::Mouse { button });
                    }
                });
                ui.separator();
                widgets::section(ui, icon::GAUGE, "DPI");
                ui.horizontal_wrapped(|ui| {
                    use nplayaim::actions::DpiOp;
                    for op in [DpiOp::Loop, DpiOp::Up, DpiOp::Down] {
                        choice(ui, labels::dpi_op_name(op), Action::Dpi { op });
                    }
                });
                ui.separator();
                widgets::section(ui, icon::GEAR, "Khác");
                ui.horizontal_wrapped(|ui| {
                    choice(ui, "Nhấn ba lần", Action::Triple);
                    choice(ui, "Chuyển hiệu ứng đèn", Action::SwitchEffect);
                    choice(ui, "Tắt nút", Action::Disable);
                });
                for (title, presets) in [
                    ("Văn phòng", &labels::OFFICE[..]),
                    ("Quản lý cửa sổ", &labels::WINDOW[..]),
                ] {
                    ui.collapsing(title, |ui| {
                        for &(name, mods, key) in presets {
                            let action = Action::Combo {
                                mods,
                                key,
                                label: Some(name.into()),
                            };
                            choice(ui, &format!("{name}  ({})", combo_name(mods, key)), action);
                        }
                    });
                }
                ui.collapsing("Phím media", |ui| {
                    for (usage, name) in labels::MEDIA {
                        choice(ui, name, Action::Media { usage });
                    }
                });
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label("Khóa DPI (giữ nút để tạm hạ DPI)");
                    egui::ComboBox::from_id_salt("lock")
                        .selected_text(self.lock.to_string())
                        .show_ui(ui, |ui| {
                            for v in labels::DPI_LOCK_VALUES {
                                ui.selectable_value(&mut self.lock, v, v.to_string());
                            }
                        });
                    if ui.button("Gán").clicked() {
                        picked = Some(Action::DpiLock { dpi: self.lock });
                    }
                });
                ui.separator();
                widgets::section(ui, icon::CLICK, "Phím bắn (lặp lại click trái)");
                ui.add(egui::Slider::new(&mut self.interval, 5..=255).text("Chu kỳ (ms)"));
                ui.add(egui::Slider::new(&mut self.loops, 0..=255).text("Số lần (0 = khi giữ)"));
                if ui.button("Gán phím bắn").clicked() {
                    picked = Some(Action::Fire {
                        interval: self.interval,
                        loops: self.loops,
                    });
                }
                ui.separator();
                widgets::section(ui, icon::KEYBOARD, "Phím đơn / tổ hợp phím");
                self.capture.ui(ui);
                let ready = self.capture.key != 0 || self.capture.mods != 0;
                if ui
                    .add_enabled(ready, egui::Button::new("Gán phím"))
                    .clicked()
                {
                    let (mods, key) = (self.capture.mods, self.capture.key);
                    picked = Some(Action::Combo {
                        mods,
                        key,
                        label: None,
                    });
                }
                ui.separator();
                widgets::section(ui, icon::MACRO, "Macro");
                if core.state.macros.is_empty() {
                    ui.colored_label(
                        colors().muted,
                        "Chưa có macro nào — tạo ở trang Macro trước.",
                    );
                } else {
                    if !core.state.macros.contains_key(&self.macro_name) {
                        self.macro_name =
                            core.state.macros.keys().next().cloned().unwrap_or_default();
                    }
                    egui::ComboBox::from_label("Tên")
                        .selected_text(self.macro_name.as_str())
                        .show_ui(ui, |ui| {
                            for name in core.state.macros.keys() {
                                ui.selectable_value(&mut self.macro_name, name.clone(), name);
                            }
                        });
                    egui::ComboBox::from_label("Chế độ lặp")
                        .selected_text(labels::macro_mode_name(self.mode))
                        .show_ui(ui, |ui| {
                            for m in [MacroMode::Count, MacroMode::UntilRelease, MacroMode::Toggle]
                            {
                                ui.selectable_value(&mut self.mode, m, labels::macro_mode_name(m));
                            }
                        });
                    let counting = self.mode == MacroMode::Count;
                    ui.add_enabled(
                        counting,
                        egui::Slider::new(&mut self.count, 1..=255).text("Số lần lặp"),
                    );
                    if ui.button("Gán macro").clicked() {
                        let name = self.macro_name.clone();
                        picked = Some(Action::Macro {
                            name,
                            mode: self.mode,
                            count: self.count,
                        });
                    }
                }
            });
        ui.separator();
        let cancel = ui.button("Hủy").clicked();
        if let Some(action) = picked {
            core.state.profile_mut().buttons.insert(self.button, action);
            core.touch(Section::Button(self.button));
            return Some(Outcome::Nothing);
        }
        cancel.then_some(Outcome::Nothing)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(key: Key, pressed: bool) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: Some(key),
            pressed,
            repeat: false,
            modifiers: Default::default(),
        }
    }

    #[test]
    fn captured_keys_include_clipboard_shortcuts_and_skip_repeats() {
        let mut keyboard = Keyboard::default();
        let mut events = vec![
            key(Key::ControlLeft, true),
            egui::Event::Copy,
            egui::Event::Copy,
            key(Key::C, false),
            key(Key::V, false), // empty clipboard: no press was reported
            key(Key::ControlLeft, false),
            egui::Event::Text("c".into()),
            egui::Event::PointerGone,
        ];
        let got = keyboard.take(&mut events);
        let want = [
            (0xE0, true),
            (6, true),
            (6, false),
            (0x19, true),
            (0x19, false),
            (0xE0, false),
        ];
        assert_eq!(got, want);
        assert_eq!(events, [egui::Event::PointerGone]);
        assert_eq!(
            [Key::F1, Key::F13, Key::Num0].map(hid_usage),
            [Some(0x3A), Some(0x68), Some(0x27)]
        );
    }

    #[test]
    fn capture_collapses_right_modifiers() {
        let mut capture = Capture {
            armed: true,
            ..Default::default()
        };
        for (usage, down) in [(0xE4, true), (0xE5, true), (4, true), (5, true)] {
            capture.feed(usage, down);
        }
        assert_eq!((capture.mods, capture.key, capture.armed), (3, 4, false));
    }
}
