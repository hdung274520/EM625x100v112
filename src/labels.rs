//! Vietnamese display names and the catalogue of button functions.

use crate::actions::{Action, Axis, DpiOp, Event, MacroMode, MouseButton};
use crate::profile::Button;

pub const MOUSE_BUTTONS: [MouseButton; 5] = [
    MouseButton::Left,
    MouseButton::Right,
    MouseButton::Middle,
    MouseButton::Back,
    MouseButton::Forward,
];

pub const DPI_LOCK_VALUES: [u32; 11] = [200, 300, 400, 500, 600, 700, 800, 900, 1000, 1100, 1200];

/// Consumer-page usages offered by the vendor tool.
pub const MEDIA: [(u16, &str); 11] = [
    (0x0183, "Trình phát media"),
    (0x00B6, "Bài trước"),
    (0x00B5, "Bài tiếp theo"),
    (0x00B7, "Dừng"),
    (0x00CD, "Phát / Tạm dừng"),
    (0x00E2, "Tắt tiếng"),
    (0x00E9, "Tăng âm lượng"),
    (0x00EA, "Giảm âm lượng"),
    (0x018A, "Thư điện tử"),
    (0x0192, "Máy tính bỏ túi"),
    (0x0194, "Trình quản lý tệp"),
];

/// Shortcut presets: (name, modifier bits, HID usage).
pub const OFFICE: [(&str, u8, u8); 9] = [
    ("Sao chép", 0x01, 0x06),
    ("Dán", 0x01, 0x19),
    ("Cắt", 0x01, 0x1B),
    ("Chọn tất cả", 0x01, 0x04),
    ("Tạo mới", 0x01, 0x11),
    ("Lưu", 0x01, 0x16),
    ("In", 0x01, 0x13),
    ("Mở (Win+E)", 0x08, 0x08),
    ("Hoàn tác", 0x01, 0x1D),
];

pub const WINDOW: [(&str, u8, u8); 5] = [
    ("Đóng cửa sổ (Alt+F4)", 0x04, 0x3D),
    ("Hiện màn hình nền (Win+D)", 0x08, 0x07),
    ("Chạy (Win+R)", 0x08, 0x15),
    ("Thu nhỏ (Win+↓)", 0x08, 0x51),
    ("Phóng to (Win+↑)", 0x08, 0x52),
];

pub fn button_name(b: Button) -> &'static str {
    match b {
        Button::Left => "Nút trái",
        Button::Right => "Nút phải",
        Button::Middle => "Nút giữa (cuộn)",
        Button::Forward => "Nút bên trước",
        Button::Back => "Nút bên sau",
        Button::Dpi => "Nút DPI",
    }
}

pub fn mouse_name(b: MouseButton) -> &'static str {
    match b {
        MouseButton::Left => "Chuột trái",
        MouseButton::Right => "Chuột phải",
        MouseButton::Middle => "Chuột giữa",
        MouseButton::Back => "Lùi lại",
        MouseButton::Forward => "Tiến tới",
    }
}

pub fn dpi_op_name(op: DpiOp) -> &'static str {
    match op {
        DpiOp::Loop => "DPI vòng lặp",
        DpiOp::Up => "DPI tăng",
        DpiOp::Down => "DPI giảm",
    }
}

pub fn macro_mode_name(mode: MacroMode) -> &'static str {
    match mode {
        MacroMode::Count => "Lặp số lần chỉ định",
        MacroMode::UntilRelease => "Lặp tới khi nhả nút",
        MacroMode::Toggle => "Lặp tới khi nhấn lại",
    }
}

/// HID keyboard-page usage -> name.
pub fn key_name(usage: u8) -> String {
    let name = match usage {
        0x04..=0x1D => return char::from(b'A' + usage - 0x04).to_string(),
        0x1E..=0x26 => return char::from(b'1' + usage - 0x1E).to_string(),
        0x27 => "0",
        0x3A..=0x45 => return format!("F{}", usage - 0x39),
        0x68..=0x73 => return format!("F{}", usage - 0x68 + 13),
        0x59..=0x61 => return format!("Num {}", usage - 0x58),
        0x28 => "Enter",
        0x29 => "Esc",
        0x2A => "Backspace",
        0x2B => "Tab",
        0x2C => "Space",
        0x2D => "-",
        0x2E => "=",
        0x2F => "[",
        0x30 => "]",
        0x31 => "\\",
        0x33 => ";",
        0x34 => "'",
        0x35 => "`",
        0x36 => ",",
        0x37 => ".",
        0x38 => "/",
        0x39 => "Caps Lock",
        0x46 => "Print Screen",
        0x47 => "Scroll Lock",
        0x48 => "Pause",
        0x49 => "Insert",
        0x4A => "Home",
        0x4B => "Page Up",
        0x4C => "Delete",
        0x4D => "End",
        0x4E => "Page Down",
        0x4F => "→",
        0x50 => "←",
        0x51 => "↓",
        0x52 => "↑",
        0x53 => "Num Lock",
        0x54 => "Num /",
        0x55 => "Num *",
        0x56 => "Num -",
        0x57 => "Num +",
        0x58 => "Num Enter",
        0x62 => "Num 0",
        0x63 => "Num .",
        0x64 => "\\ (ISO)",
        0x65 => "Menu",
        0xE0 => "Ctrl",
        0xE1 => "Shift",
        0xE2 => "Alt",
        0xE3 => "Win",
        0xE4 => "Ctrl phải",
        0xE5 => "Shift phải",
        0xE6 => "Alt phải",
        0xE7 => "Win phải",
        _ => return format!("0x{usage:02X}"),
    };
    name.into()
}

pub fn combo_name(mods: u8, usage: u8) -> String {
    let mut parts: Vec<String> = [
        (0x01, "Ctrl"),
        (0x02, "Shift"),
        (0x04, "Alt"),
        (0x08, "Win"),
    ]
    .into_iter()
    .filter(|&(bit, _)| mods & (bit | bit << 4) != 0)
    .map(|(_, name)| name.to_string())
    .collect();
    if usage != 0 {
        parts.push(key_name(usage));
    }
    if parts.is_empty() {
        "—".into()
    } else {
        parts.join("+")
    }
}

pub fn describe(action: &Action) -> String {
    match action {
        Action::Mouse { button } => mouse_name(*button).into(),
        Action::Fire { interval, loops } => {
            let times = if *loops == 0 {
                "giữ".into()
            } else {
                format!("{loops} lần")
            };
            format!("Phím bắn ({interval} ms, {times})")
        }
        Action::Triple => "Nhấn ba lần".into(),
        Action::Dpi { op } => dpi_op_name(*op).into(),
        Action::DpiLock { dpi } => format!("Khóa DPI {dpi}"),
        Action::SwitchEffect => "Chuyển hiệu ứng đèn".into(),
        Action::Combo { mods, key, label } => match label.as_deref().filter(|l| !l.is_empty()) {
            Some(label) => format!("{label} — {}", combo_name(*mods, *key)),
            None => combo_name(*mods, *key),
        },
        Action::Media { usage } => MEDIA.iter().find(|(u, _)| u == usage).map_or_else(
            || format!("Media 0x{usage:04X}"),
            |(_, name)| (*name).into(),
        ),
        Action::Macro { name, .. } => format!("Macro: {name}"),
        Action::Disable => "Tắt".into(),
    }
}

pub fn describe_event(event: &Event) -> String {
    let press = |down: bool| if down { "↓ Nhấn" } else { "↑ Nhả" };
    match *event {
        Event::Key { code, down, .. } => format!("{} {}", press(down), key_name(code)),
        Event::Mouse { button, down, .. } => format!("{} {}", press(down), mouse_name(button)),
        Event::Move { axis, value, .. } => {
            let axis = match axis {
                Axis::X => "Di chuyển ngang",
                Axis::Y => "Di chuyển dọc",
                Axis::Wheel => "Cuộn",
            };
            format!("{axis} {value:+}")
        }
    }
}

/// `800`, `1.6k`, `10k`: fits on a tray icon.
pub fn short_dpi(dpi: u32) -> String {
    if dpi < 1000 {
        return dpi.to_string();
    }
    let tenths = (dpi + 50) / 100;
    match tenths % 10 {
        0 => format!("{}k", tenths / 10),
        rest => format!("{}.{rest}k", tenths / 10),
    }
}
