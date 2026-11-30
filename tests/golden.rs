//! Whole profiles, byte for byte. `golden.json` was recorded from the former Python app, which
//! this one replaces; the file format and the packets must stay the same.

use std::time::Duration;

use nplayaim::profile::{State, apply_all};
use nplayaim::protocol::{
    DPI_CODES, Mouse, REPORT_LEN, Result, Transport, code_to_dpi, dpi_to_code, snap_dpi,
};
use serde_json::Value;

#[derive(Default)]
struct Recorder {
    sent: Vec<String>,
}

impl Transport for Recorder {
    fn send_feature(&mut self, pkt: &[u8; REPORT_LEN]) -> Result<()> {
        self.sent
            .push(pkt.iter().map(|b| format!("{b:02x}")).collect());
        Ok(())
    }

    fn get_feature(&mut self, buf: &mut [u8; REPORT_LEN]) -> Result<usize> {
        buf[..22].copy_from_slice(&[
            0x0C, 1, 0x20, 0, 1, 0, 0, 0, b'M', b'2', b'2', b'0', 0x05, 1, 0, 0x25, 0x26, 0, 80, 2,
            0, 1,
        ]);
        Ok(REPORT_LEN)
    }

    fn pause(&self, _: Duration) {}
}

#[test]
fn packets_match_python() {
    let cases: Vec<Value> = serde_json::from_str(include_str!("golden.json")).unwrap();
    assert!(!cases.is_empty());
    for case in cases {
        let state = State::parse(&case["state"].to_string()).unwrap();
        let mut mouse = Mouse::new(Recorder::default(), "wired");
        apply_all(&mut mouse, &state).unwrap();
        let expected: Vec<String> = serde_json::from_value(case["packets"].clone()).unwrap();
        assert_eq!(mouse.transport.sent, expected, "{}", case["name"]);

        // Saving and reloading must not change what gets written to the mouse.
        let saved = serde_json::to_string(&state).unwrap();
        let mut again = Mouse::new(Recorder::default(), "wired");
        apply_all(&mut again, &State::parse(&saved).unwrap()).unwrap();
        assert_eq!(again.transport.sent, expected, "reload {}", case["name"]);
    }
}

#[test]
fn info_and_dpi_snapping() {
    let info = Mouse::new(Recorder::default(), "wired").info().unwrap();
    assert_eq!(
        (info.model.as_str(), info.firmware.as_str()),
        ("M220", "1.05")
    );
    assert_eq!(
        (info.battery, info.dpi_current, info.dpi_count),
        (100, 2, 6)
    );
    assert_eq!(
        [snap_dpi(0), snap_dpi(250), snap_dpi(99999)],
        [200, 200, 10000]
    );
}

#[test]
fn dpi_codes_round_trip() {
    assert!((1..=DPI_CODES).all(|c| code_to_dpi(c).map(dpi_to_code) == Some(c)));
    assert_eq!([code_to_dpi(0), code_to_dpi(DPI_CODES + 1)], [None, None]);
}

#[test]
fn broken_state_file_is_not_replaced_by_defaults() {
    let path = std::env::temp_dir().join(format!("nplayaim-test-{}.json", std::process::id()));
    std::fs::write(&path, "{ broken").unwrap();
    assert!(State::load(&path).is_err());
    std::fs::remove_file(&path).unwrap();
    assert!(State::load(&path).is_ok(), "missing file means defaults");
}
