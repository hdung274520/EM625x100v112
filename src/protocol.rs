//! HID protocol of the NPLAYAIM10 / M220 mouse. Every command is a 33-byte feature report:
//! `[0]=0x0c [1]=0x01 [2]=cmd [3]=0 [4]=seq [5]=sub [6]=len [7..]=payload`.

use std::thread::sleep;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use hidapi::{HidApi, HidDevice};

pub const VENDOR_ID: u16 = 0x248A;
pub const PID_WIRED: u16 = 0x5B2E;
pub const PID_WIRELESS: u16 = 0x5B2F;
pub const REPORT_ID: u8 = 0x0C;
pub const REPORT_LEN: usize = 33;
/// The vendor tool sleeps 60 ms after every report.
const WRITE_DELAY: Duration = Duration::from_millis(60);

const CMD_KEY: u8 = 0x04;
const CMD_DPI: u8 = 0x05;
const CMD_DPI_COLORS: u8 = 0x06;
const CMD_POLLING: u8 = 0x07;
const CMD_LIGHTING: u8 = 0x08;
const CMD_POWER: u8 = 0x0B;
const CMD_MOTION_WAKEUP: u8 = 0x0C;
const CMD_MACRO: u8 = 0x0E;
const CMD_FACTORY_RESET: u8 = 0x0F;
const CMD_INFO: u8 = 0x20;

pub const LIGHT_OFF: u8 = 0;
pub const LIGHT_BREATHING: u8 = 2;
pub const LIGHT_STEADY: u8 = 3;
pub const LIGHT_NEON: u8 = 4;

/// DPI steps of the PAW3325 sensor. DPI = step * 50, device code = index + 1.
const DPI_STEPS: [u16; 59] = [
    4, 6, 8, 10, 12, 14, 16, 18, 20, 22, 24, 26, 28, 30, 32, 34, 36, 38, 40, 42, 44, 46, 48, 50,
    52, 54, 56, 58, 60, 62, 64, 66, 68, 70, 72, 74, 76, 78, 80, 82, 84, 86, 88, 90, 92, 94, 96, 98,
    100, 110, 120, 128, 140, 150, 160, 170, 180, 190, 200,
];

pub type Rgb = [u8; 3];
pub type Result<T> = std::result::Result<T, String>;

/// Nearest supported DPI -> device code.
pub fn dpi_to_code(dpi: u32) -> u16 {
    let i = (0..DPI_STEPS.len())
        .min_by_key(|&i| (u32::from(DPI_STEPS[i]) * 50).abs_diff(dpi))
        .unwrap_or(0);
    i as u16 + 1
}

/// Highest device code; codes start at 1.
pub const DPI_CODES: u16 = DPI_STEPS.len() as u16;

/// Device code -> DPI.
pub fn code_to_dpi(code: u16) -> Option<u32> {
    let step = DPI_STEPS.get(usize::from(code).checked_sub(1)?)?;
    Some(u32::from(*step) * 50)
}

pub fn snap_dpi(dpi: u32) -> u32 {
    code_to_dpi(dpi_to_code(dpi)).unwrap_or(dpi)
}

#[derive(Clone, Debug)]
pub struct DeviceInfo {
    pub model: String,
    pub sensor: u8,
    pub firmware: String,
    pub battery: u8,
    /// 0 = no, 1 = charging, 2 = full
    pub charging: u8,
    pub online: bool,
    /// 1-based index among enabled levels
    pub dpi_current: u8,
    pub dpi_count: u8,
}

impl DeviceInfo {
    pub fn parse(buf: &[u8]) -> Result<Self> {
        if buf.len() < 22 || buf[2] != CMD_INFO {
            return Err("Phản hồi không hợp lệ".into());
        }
        Ok(Self {
            model: String::from_utf8_lossy(&buf[8..12]).into_owned(),
            sensor: buf[15],
            firmware: format!("{:x}.{:02x}", buf[13], buf[12]),
            battery: if buf[19] == 2 { 100 } else { buf[18] },
            charging: buf[19],
            online: buf[21] != 0,
            dpi_current: buf[16] >> 4,
            dpi_count: buf[16] & 0x0F,
        })
    }

    pub fn sensor_name(&self) -> String {
        match self.sensor {
            0x04 => "PAW3104".into(),
            0x25 => "PAW3325".into(),
            0x27 => "PAW3327".into(),
            0x12 => "PAW3212".into(),
            n => format!("0x{n:02x}"),
        }
    }
}

/// Input report `05 06 01 02 <level 1-6> <dpi code>`: the DPI button was pressed.
pub fn parse_dpi_event(data: &[u8]) -> Option<(u8, u32)> {
    match *data {
        [0x05, 0x06, _, _, level @ 1..=6, code, ..] => Some((level, code_to_dpi(code.into())?)),
        _ => None,
    }
}

/// Raw feature-report I/O; tests substitute a recorder.
pub trait Transport {
    fn send_feature(&mut self, pkt: &[u8; REPORT_LEN]) -> Result<()>;
    fn get_feature(&mut self, buf: &mut [u8; REPORT_LEN]) -> Result<usize>;
    fn pause(&self, time: Duration) {
        sleep(time);
    }
}

impl Transport for HidDevice {
    fn send_feature(&mut self, pkt: &[u8; REPORT_LEN]) -> Result<()> {
        self.send_feature_report(pkt).map_err(|e| e.to_string())
    }

    fn get_feature(&mut self, buf: &mut [u8; REPORT_LEN]) -> Result<usize> {
        self.get_feature_report(buf).map_err(|e| e.to_string())
    }
}

pub struct Mouse<T: Transport = HidDevice> {
    pub transport: T,
    /// "wired" or "wireless"
    pub mode: &'static str,
    seq: u8,
}

impl Mouse<HidDevice> {
    /// Opens the vendor collection (usage page 0xff00, usage 1); the wired cable wins.
    pub fn open_first() -> Result<Self> {
        let api = HidApi::new().map_err(|e| e.to_string())?;
        let dev = api
            .device_list()
            .filter(|d| {
                d.vendor_id() == VENDOR_ID
                    && [PID_WIRED, PID_WIRELESS].contains(&d.product_id())
                    && d.usage_page() == 0xFF00
                    && d.usage() == 1
            })
            .min_by_key(|d| d.product_id() != PID_WIRED)
            .ok_or("Không tìm thấy chuột (248a:5b2e / 248a:5b2f)")?;
        let mode = if dev.product_id() == PID_WIRED {
            "wired"
        } else {
            "wireless"
        };
        let handle = dev
            .open_device(&api)
            .map_err(|e| format!("Không mở được chuột: {e} (trên Linux cần cài udev rule)"))?;
        let mut mouse = Self::new(handle, mode);
        // The receiver ignores a command that repeats the previous sequence number, so a new
        // process must not always start at the same one.
        mouse.seq = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(1, |d| d.subsec_micros() as u8);
        Ok(mouse)
    }
}

// `&mut self` on every command replaces the Python lock: one owner at a time.
impl<T: Transport> Mouse<T> {
    pub fn new(transport: T, mode: &'static str) -> Self {
        Self {
            transport,
            mode,
            seq: 1,
        }
    }

    fn packet(&mut self, cmd: u8, payload: &[u8], sub: u8, length: usize) -> [u8; REPORT_LEN] {
        let mut pkt = [0; REPORT_LEN];
        pkt[..7].copy_from_slice(&[REPORT_ID, 0x01, cmd, 0, self.seq, sub, length as u8]);
        self.seq = self.seq.wrapping_add(1);
        let n = payload.len().min(REPORT_LEN - 7);
        pkt[7..7 + n].copy_from_slice(&payload[..n]);
        pkt
    }

    fn write(&mut self, cmd: u8, payload: &[u8], sub: u8, length: usize) -> Result<()> {
        let pkt = self.packet(cmd, payload, sub, length);
        self.transport
            .send_feature(&pkt)
            .map_err(|e| format!("Gửi lệnh thất bại: {e}"))?;
        self.transport.pause(WRITE_DELAY);
        Ok(())
    }

    fn send(&mut self, cmd: u8, payload: &[u8]) -> Result<()> {
        self.write(cmd, payload, 0x01, payload.len())
    }

    pub fn info(&mut self) -> Result<DeviceInfo> {
        let pkt = self.packet(CMD_INFO, &[], 0x00, 0);
        let mut buf = [0; REPORT_LEN];
        buf[0] = REPORT_ID;
        let fail = |e| format!("Đọc thông tin thất bại: {e}");
        self.transport.send_feature(&pkt).map_err(fail)?;
        self.transport.pause(Duration::from_millis(10));
        let n = self.transport.get_feature(&mut buf).map_err(fail)?;
        DeviceInfo::parse(&buf[..n.min(REPORT_LEN)])
    }

    /// `slot`: firmware key slot (HID button bit order).
    pub fn set_key(&mut self, slot: u8, action: [u8; 3]) -> Result<()> {
        self.send(CMD_KEY, &[slot, action[0], action[1], action[2]])
    }

    /// `current`: 0-based index of the active level (must be enabled).
    pub fn set_dpi(&mut self, dpis: &[u32; 6], enabled: &[bool; 6], current: usize) -> Result<()> {
        let on = |levels: &[bool]| levels.iter().filter(|&&e| e).count() as u8;
        let mask = (0..6).fold(0u8, |m, i| m | (u8::from(enabled[i]) << i));
        let cur = match enabled.get(current) {
            Some(true) => on(&enabled[..=current]),
            _ => 1,
        };
        let mut payload = vec![(cur << 4) | on(enabled), mask];
        for &dpi in dpis {
            payload.extend(dpi_to_code(dpi).to_le_bytes());
        }
        payload.resize(18, 0);
        self.send(CMD_DPI, &payload)
    }

    pub fn set_dpi_colors(&mut self, colors: &[Rgb]) -> Result<()> {
        let mut all = colors.to_vec();
        all.resize(colors.len() + 8, [255; 3]);
        self.send(CMD_DPI_COLORS, all[..8].as_flattened())
    }

    pub fn set_polling(&mut self, hz: u32) -> Result<()> {
        let interval = match hz {
            125 => 8,
            250 => 4,
            500 => 2,
            1000 => 1,
            _ => return Err(format!("Polling rate không hỗ trợ: {hz} Hz")),
        };
        self.send(CMD_POLLING, &[interval])
    }

    /// speed 1..3, brightness 1..4 (25 %..100 %).
    pub fn set_lighting(
        &mut self,
        mode: u8,
        speed: u8,
        brightness: u8,
        colors: &[Rgb],
    ) -> Result<()> {
        const RED: &[Rgb] = &[[255, 0, 0]];
        let colors = if colors.is_empty() { RED } else { colors };
        let mut payload = vec![mode, ((brightness & 0x0F) << 4) | (speed & 0x0F)];
        if mode == LIGHT_BREATHING {
            let colors = &colors[..colors.len().min(7)];
            payload.push(colors.len() as u8);
            payload.extend_from_slice(colors.as_flattened());
        } else if mode == LIGHT_STEADY {
            payload.extend(colors[0]);
        }
        self.send(CMD_LIGHTING, &payload)
    }

    pub fn set_power(&mut self, sleep_minutes: u8, light_off_when_moving: bool) -> Result<()> {
        self.send(CMD_POWER, &[sleep_minutes, u8::from(light_off_when_moving)])
    }

    pub fn set_motion_wakeup(&mut self, on: bool) -> Result<()> {
        self.send(CMD_MOTION_WAKEUP, &[u8::from(on)])
    }

    pub fn factory_reset(&mut self) -> Result<()> {
        self.send(CMD_FACTORY_RESET, &[0xFF])
    }

    /// `events`: encoded 3-byte macro events, sent in chunks of 25 bytes.
    pub fn upload_macro(&mut self, slot: u8, events: &[u8]) -> Result<()> {
        let chunks = events.len().div_ceil(25).max(1);
        for k in 0..chunks {
            let part = &events[(k * 25).min(events.len())..((k + 1) * 25).min(events.len())];
            let mut payload = [0; 26];
            payload[0] = slot & 0x0F;
            payload[1..1 + part.len()].copy_from_slice(part);
            let sub = ((k << 4) | (chunks & 0x0F)) as u8;
            self.write(CMD_MACRO, &payload, sub, part.len() + 1)?;
        }
        Ok(())
    }
}
