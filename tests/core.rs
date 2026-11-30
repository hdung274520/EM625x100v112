use std::path::PathBuf;
use std::time::{Duration, Instant};

use nplayaim::actions::{Action, Event, MacroMode};
use nplayaim::core::{Core, Section};
use nplayaim::labels::{combo_name, describe, key_name, short_dpi};
use nplayaim::profile::{Button, State};
use nplayaim::protocol::{DeviceInfo, parse_dpi_event};

fn temp(name: &str) -> PathBuf {
    let path =
        std::env::temp_dir().join(format!("nplayaim-core-{}-{name}.json", std::process::id()));
    let _ = std::fs::remove_file(&path);
    path
}

fn info(online: bool, battery: u8, charging: u8, current: u8, count: u8) -> DeviceInfo {
    DeviceInfo {
        model: "M220".into(),
        sensor: 0x25,
        firmware: "1.0".into(),
        battery,
        charging,
        online,
        dpi_current: current,
        dpi_count: count,
    }
}

fn later() -> Instant {
    Instant::now() + Duration::from_secs(1)
}

fn sections(core: &mut Core) -> Vec<Section> {
    core.take_due(later()).iter().map(|w| w.section).collect()
}

#[test]
fn changes_are_coalesced_and_saved() {
    let path = temp("coalesce");
    let mut core = Core::load(path.clone()).unwrap();
    core.set_level_value(0, 1234);
    core.set_level_value(0, 3200);
    assert!(
        core.take_due(Instant::now()).is_empty(),
        "slider writes wait"
    );
    assert_eq!(sections(&mut core), [Section::Dpi]);
    assert_eq!(State::load(&path).unwrap().profile().dpi.values[0], 3200);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn offline_changes_are_synced_on_reconnect() {
    let path = temp("dirty");
    let mut core = Core::load(path.clone()).unwrap();
    core.on_info(Ok((info(false, 50, 0, 1, 6), "wireless")));
    core.select_level(3);
    assert_eq!(sections(&mut core), [Section::Dpi]);
    core.written(Ok(()));
    core.on_info(Ok((info(true, 50, 0, 4, 6), "wireless")));
    assert_eq!(sections(&mut core), [Section::All]);
    core.written(Err("gone".into()));
    core.on_info(Ok((info(true, 50, 0, 4, 6), "wireless")));
    assert_eq!(
        sections(&mut core),
        [Section::All],
        "a failed write is retried"
    );
    std::fs::remove_file(path).unwrap();
}

#[test]
fn mouse_dpi_wins_only_when_nothing_is_in_flight() {
    let path = temp("sync");
    let mut core = Core::load(path.clone()).unwrap();
    core.on_info(Ok((info(true, 50, 0, 2, 6), "wired")));
    assert_eq!(core.state.profile().dpi.current, 1);
    core.select_level(4);
    core.on_info(Ok((info(true, 50, 0, 2, 6), "wired")));
    assert_eq!(core.state.profile().dpi.current, 4, "stale answer ignored");
    sections(&mut core);
    core.written(Ok(()));
    core.on_info(Ok((info(true, 50, 0, 3, 6), "wired")));
    assert_eq!(core.state.profile().dpi.current, 2);
    core.on_dpi_button(6, 10000);
    assert_eq!(core.current_dpi(), 10000);
    core.on_dpi_button(0, 200);
    core.on_dpi_button(7, 200);
    assert_eq!(core.current_dpi(), 10000);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn one_dpi_level_always_stays_enabled() {
    let path = temp("levels");
    let mut core = Core::load(path.clone()).unwrap();
    for i in 0..6 {
        core.set_level_enabled(i, false);
    }
    let d = &core.state.profile().dpi;
    assert_eq!(d.enabled, [false, false, false, false, false, true]);
    assert_eq!(d.current, 5);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn battery_warns_once_until_recovered() {
    let path = temp("battery");
    let mut core = Core::load(path).unwrap();
    let mut see =
        |battery, charging| core.on_info(Ok((info(true, battery, charging, 2, 6), "wired")));
    assert_eq!(see(15, 0), Some(15));
    assert_eq!(see(14, 0), None);
    assert_eq!(see(20, 0), None);
    assert_eq!(see(10, 0), None);
    assert_eq!(see(30, 0), None);
    assert_eq!(see(12, 0), Some(12));
    assert_eq!(see(12, 1), None);
    assert_eq!(see(12, 0), Some(12));
}

#[test]
fn macros_rename_delete_export_import() {
    let (path, file) = (temp("macros"), temp("export"));
    let mut core = Core::load(path.clone()).unwrap();
    core.new_macro("a").unwrap();
    assert!(core.new_macro("a").is_err());
    assert!(core.new_macro("").is_err());
    assert!(core.new_macro(&"x".repeat(41)).is_err());
    let key = Event::Key {
        code: 4,
        down: true,
        delay: 1,
    };
    core.state.macros.get_mut("a").unwrap().events.push(key);
    let play = Action::Macro {
        name: "a".into(),
        mode: MacroMode::Count,
        count: 2,
    };
    core.state.profiles[0]
        .buttons
        .insert(Button::Back, play.clone());
    core.state.profiles[2].buttons.insert(Button::Dpi, play);
    core.rename_macro("a", "b").unwrap();
    assert_eq!(core.macro_users("b").len(), 2);
    assert!(core.delete_macro("b").is_err());
    core.macro_changed("b");
    assert_eq!(sections(&mut core), [Section::Button(Button::Back)]);

    core.export_profile(&file).unwrap();
    core.reset_profile();
    core.state.macros.get_mut("b").unwrap().events.clear();
    core.import_profile(&file).unwrap();
    assert_eq!(core.macro_users("b").len(), 2);
    assert!(
        core.state.macros["b"].events.is_empty(),
        "local macro is kept"
    );

    let before = core.state.profile().name.clone();
    for bad in [
        "nonsense",
        "{}",
        r#"{"profile": 3}"#,
        r#"{"profile": {"polling": "x"}}"#,
    ] {
        std::fs::write(&file, bad).unwrap();
        assert!(core.import_profile(&file).is_err(), "{bad}");
    }
    assert_eq!(core.state.profile().name, before);
    std::fs::write(&file, r#"{"profile": {"polling": 7}}"#).unwrap();
    core.import_profile(&file).unwrap();
    assert_eq!(core.state.profile().polling, 500);
    // out-of-range values are repaired instead of crashing the UI
    std::fs::write(
        &file,
        r#"{"profile": {"dpi": {"current": 99, "colors": []}}}"#,
    )
    .unwrap();
    core.import_profile(&file).unwrap();
    assert_eq!(core.current_dpi(), 10000);
    assert_eq!(core.state.profile().dpi.colors.len(), 8);
    std::fs::remove_file(path).unwrap();
    std::fs::remove_file(file).unwrap();
}

#[test]
fn labels_and_events() {
    let names: Vec<String> = [
        0x04, 0x1D, 0x1E, 0x27, 0x3A, 0x45, 0x68, 0x73, 0x59, 0x61, 0x62,
    ]
    .map(key_name)
    .into();
    assert_eq!(
        names,
        [
            "A", "Z", "1", "0", "F1", "F12", "F13", "F24", "Num 1", "Num 9", "Num 0"
        ]
    );
    assert_eq!(combo_name(0x05, 6), "Ctrl+Alt+C");
    assert_eq!(combo_name(0, 0), "—");
    assert_eq!(
        describe(&Action::Fire {
            interval: 50,
            loops: 0
        }),
        "Phím bắn (50 ms, giữ)"
    );
    assert_eq!(
        [800, 1000, 1600, 5150, 10000].map(short_dpi),
        ["800", "1k", "1.6k", "5.2k", "10k"]
    );
    assert_eq!(parse_dpi_event(&[5, 6, 1, 2, 3, 15]), Some((3, 1600)));
    for bad in [
        &[5, 6, 1, 2, 0, 15][..],
        &[5, 6, 1, 2, 3, 0],
        &[5, 6, 1, 2, 3, 60],
        &[5, 6],
    ] {
        assert_eq!(parse_dpi_event(bad), None);
    }
}

#[test]
fn recording_keeps_real_gaps_and_stops_when_full() {
    let path = temp("record");
    let mut core = Core::load(path.clone()).unwrap();
    core.new_macro("m").unwrap();
    let key = |down| Event::Key {
        code: 4,
        down,
        delay: 0,
    };
    assert!(core.record_event("m", key(true), None, 50));
    assert!(core.record_event("m", key(false), Some(9999), 50));
    assert!(core.record_event("m", key(true), None, 20));
    let delays: Vec<u32> = core
        .state
        .macros
        .get_mut("m")
        .unwrap()
        .events
        .iter_mut()
        .map(|e| *e.delay_mut())
        .collect();
    assert_eq!(delays, [4095, 20, 20]);
    for _ in 3..125 {
        assert!(core.record_event("m", key(true), None, 1));
    }
    assert!(!core.record_event("m", key(true), None, 1));
    assert!(!core.record_event("nothing", key(true), None, 1));
    std::fs::remove_file(path).unwrap();
}
