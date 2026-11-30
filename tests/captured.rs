//! Packets must equal the feature reports captured from the vendor's GamingMS.exe (the rolling
//! sequence byte is ignored).

use std::time::Duration;

use nplayaim::actions::{Action, Axis, DpiOp, Event, MacroMode, MouseButton};
use nplayaim::protocol::{Mouse, REPORT_LEN, Result, Rgb, Transport};

const CAPTURED: [(&str, &str); 24] = [
    (
        "dpi_default",
        "0c010500040112463f07000f0017001f0034003b00000000000000000000000000",
    ),
    (
        "dpi_level2_off",
        "0c010500030112353d07000f0017001f0034003b00000000000000000000000000",
    ),
    (
        "poll_1000",
        "0c0107000601010100000000000000000000000000000000000000000000000000",
    ),
    (
        "poll_125",
        "0c0107000701010800000000000000000000000000000000000000000000000000",
    ),
    (
        "light_breath7",
        "0c010800070118022207ff000000ff000000ff00ffffffff00ff00ffffffff0000",
    ),
    (
        "light_breath6",
        "0c0108001a011502220600ff000000ff00ffffffff00ff00ffffffff0000000000",
    ),
    (
        "light_steady",
        "0c0108001e01050342ff00ff000000000000000000000000000000000000000000",
    ),
    (
        "light_steady_25",
        "0c0108001f01050312ff00ff000000000000000000000000000000000000000000",
    ),
    (
        "light_neon",
        "0c0108000f01020422000000000000000000000000000000000000000000000000",
    ),
    (
        "light_off",
        "0c0108000b01020022000000000000000000000000000000000000000000000000",
    ),
    (
        "light_breath_speed1",
        "0c010800160118022107ff000000ff000000ff00ffffffff00ff00ffffffff0000",
    ),
    (
        "power",
        "0c010b002401020601000000000000000000000000000000000000000000000000",
    ),
    (
        "wakeup_off",
        "0c010c002501010000000000000000000000000000000000000000000000000000",
    ),
    (
        "reset",
        "0c010f00040101ff00000000000000000000000000000000000000000000000000",
    ),
    (
        "dpi_colors",
        "0c0106008201180080ff00ff000000ff00ffffffff00ff00ffffffffffffff0000",
    ),
    (
        "key_fwd_left",
        "0c0104003201040410010000000000000000000000000000000000000000000000",
    ),
    (
        "key_back_left",
        "0c0104007901040310010000000000000000000000000000000000000000000000",
    ),
    (
        "key_combo",
        "0c0104006b01040470060400000000000000000000000000000000000000000000",
    ),
    (
        "key_media",
        "0c0104004101040480830100000000000000000000000000000000000000000000",
    ),
    (
        "key_dpi_up",
        "0c0104003e01040440020000000000000000000000000000000000000000000000",
    ),
    (
        "key_triple",
        "0c0104003b01040430320300000000000000000000000000000000000000000000",
    ),
    (
        "key_dpilock200",
        "0c0104004401040450010000000000000000000000000000000000000000000000",
    ),
    (
        "key_disable",
        "0c0104003901040400000000000000000000000000000000000000000000000000",
    ),
    (
        "key_effect",
        "0c0104003801040460040000000000000000000000000000000000000000000000",
    ),
];

#[derive(Default)]
struct Recorder(Vec<[u8; REPORT_LEN]>);

impl Transport for Recorder {
    fn send_feature(&mut self, pkt: &[u8; REPORT_LEN]) -> Result<()> {
        let mut pkt = *pkt;
        pkt[4] = 0;
        self.0.push(pkt);
        Ok(())
    }

    fn get_feature(&mut self, _: &mut [u8; REPORT_LEN]) -> Result<usize> {
        Ok(0)
    }

    fn pause(&self, _: Duration) {}
}

type Command = fn(&mut Mouse<Recorder>) -> Result<()>;

fn sent(command: impl FnOnce(&mut Mouse<Recorder>) -> Result<()>) -> Vec<[u8; REPORT_LEN]> {
    let mut mouse = Mouse::new(Recorder::default(), "wired");
    command(&mut mouse).unwrap();
    mouse.transport.0
}

const PALETTE: [Rgb; 7] = [
    [255, 0, 0],
    [0, 255, 0],
    [0, 0, 255],
    [0, 255, 255],
    [255, 255, 0],
    [255, 0, 255],
    [255, 255, 255],
];
const DPIS: [u32; 6] = [800, 1600, 2400, 3200, 6400, 10000];
/// Firmware slot of the forward and back buttons.
const FORWARD: u8 = 4;
const BACK: u8 = 3;

fn key(m: &mut Mouse<Recorder>, slot: u8, action: Action) -> Result<()> {
    m.set_key(slot, action.encode(1))
}

fn command(name: &str) -> Command {
    match name {
        "dpi_default" => |m| m.set_dpi(&DPIS, &[true; 6], 3),
        "dpi_level2_off" => |m| m.set_dpi(&DPIS, &[true, false, true, true, true, true], 3),
        "dpi_colors" => |m| {
            let mut colors = PALETTE.to_vec();
            colors[0] = [0, 0x80, 0xFF];
            colors.push([255; 3]);
            m.set_dpi_colors(&colors)
        },
        "poll_1000" => |m| m.set_polling(1000),
        "poll_125" => |m| m.set_polling(125),
        "light_breath7" => |m| m.set_lighting(2, 2, 2, &PALETTE),
        "light_breath6" => |m| m.set_lighting(2, 2, 2, &PALETTE[1..]),
        "light_breath_speed1" => |m| m.set_lighting(2, 1, 2, &PALETTE),
        "light_steady" => |m| m.set_lighting(3, 2, 4, &[[255, 0, 255]]),
        "light_steady_25" => |m| m.set_lighting(3, 2, 1, &[[255, 0, 255]]),
        "light_neon" => |m| m.set_lighting(4, 2, 2, &[]),
        "light_off" => |m| m.set_lighting(0, 2, 2, &[]),
        "power" => |m| m.set_power(6, true),
        "wakeup_off" => |m| m.set_motion_wakeup(false),
        "reset" => |m| m.factory_reset(),
        "key_fwd_left" => |m| {
            key(
                m,
                FORWARD,
                Action::Mouse {
                    button: MouseButton::Left,
                },
            )
        },
        "key_back_left" => |m| {
            key(
                m,
                BACK,
                Action::Mouse {
                    button: MouseButton::Left,
                },
            )
        },
        "key_combo" => |m| {
            key(
                m,
                FORWARD,
                Action::Combo {
                    mods: 6,
                    key: 4,
                    label: None,
                },
            )
        },
        "key_media" => |m| key(m, FORWARD, Action::Media { usage: 0x183 }),
        "key_dpi_up" => |m| key(m, FORWARD, Action::Dpi { op: DpiOp::Up }),
        "key_triple" => |m| key(m, FORWARD, Action::Triple),
        "key_dpilock200" => |m| key(m, FORWARD, Action::DpiLock { dpi: 200 }),
        "key_disable" => |m| key(m, FORWARD, Action::Disable),
        "key_effect" => |m| key(m, FORWARD, Action::SwitchEffect),
        other => panic!("no command for capture {other}"),
    }
}

#[test]
fn packets_match_the_vendor_tool() {
    for (name, hex) in CAPTURED {
        let mut expected: [u8; REPORT_LEN] =
            std::array::from_fn(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).unwrap());
        expected[4] = 0;
        assert_eq!(sent(command(name)), [expected], "{name}");
    }
}

#[test]
fn macro_events_and_chunks() {
    let events = [
        (
            Event::Key {
                code: 0x04,
                down: true,
                delay: 172,
            },
            [0x30, 0xAC, 0x04],
        ),
        (
            Event::Key {
                code: 0x04,
                down: false,
                delay: 0x123,
            },
            [0xB1, 0x23, 0x04],
        ),
        (
            Event::Key {
                code: 0xE1,
                down: true,
                delay: 5,
            },
            [0x20, 0x05, 0x02],
        ),
        (
            Event::Mouse {
                button: MouseButton::Right,
                down: false,
                delay: 10,
            },
            [0x90, 0x0A, 0x02],
        ),
        (
            Event::Move {
                axis: Axis::Wheel,
                value: -1,
                delay: 0,
            },
            [0x60, 0x00, 0xFF],
        ),
    ];
    for (event, bytes) in events {
        assert_eq!(event.encode(), bytes);
    }
    let data: Vec<u8> = (0..30).collect(); // 10 events -> 2 chunks
    let packets = sent(|m| m.upload_macro(2, &data));
    assert_eq!(packets[0][..8], [0x0C, 1, 0x0E, 0, 0, 0x02, 26, 2]);
    assert_eq!(packets[0][8..], data[..25]);
    assert_eq!(packets[1][..8], [0x0C, 1, 0x0E, 0, 0, 0x12, 6, 2]);
    assert_eq!(packets[1][8..13], data[25..]);
    let play = |mode, count| Action::Macro {
        name: String::new(),
        mode,
        count,
    };
    assert_eq!(play(MacroMode::Count, 3).encode(1), [0x90, 0x21, 3]);
    assert_eq!(play(MacroMode::Toggle, 1).encode(2), [0x90, 0x42, 0]);
}
