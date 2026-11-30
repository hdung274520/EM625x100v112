//! Without arguments (or with `--background`): the app. Otherwise a small CLI.

// No console window behind the app on Windows; the CLI attaches to its parent's console.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod gui;

use std::process::ExitCode;

use nplayaim::profile::{PROFILE_COUNT, State, apply_all, apply_dpi, state_file};
use nplayaim::protocol::{Mouse, Result, snap_dpi};

const USAGE: &str = "Cách dùng:
  nplayaim [--background]                mở giao diện (hoặc chỉ chạy ở khay)
  nplayaim info                          thông tin thiết bị và pin
  nplayaim apply [1-5]                   ghi hồ sơ đã lưu vào chuột
  nplayaim dpi 800 1600 ... [--current N]  đặt các mức DPI (tối đa 6)
  nplayaim polling 125|250|500|1000      đặt polling rate
  nplayaim reset                         khôi phục cài đặt gốc";

enum Command {
    Info,
    Apply(Option<usize>),
    Dpi(Vec<u32>, usize),
    Polling(u32),
    Reset,
}

fn parse(args: &[&str]) -> Option<Command> {
    Some(match args {
        ["info"] => Command::Info,
        ["apply"] => Command::Apply(None),
        ["apply", n] => Command::Apply(Some(
            n.parse().ok().filter(|n| (1..=PROFILE_COUNT).contains(n))?,
        )),
        ["dpi", rest @ ..] => {
            let mut values = Vec::new();
            let mut current = 1;
            let mut rest = rest.iter();
            while let Some(&arg) = rest.next() {
                if arg == "--current" {
                    current = rest.next()?.parse().ok()?;
                } else {
                    values.push(snap_dpi(arg.parse().ok()?));
                }
            }
            values.truncate(6);
            if values.is_empty() {
                return None;
            }
            Command::Dpi(values, current)
        }
        ["polling", hz] => Command::Polling(
            hz.parse()
                .ok()
                .filter(|h| [125, 250, 500, 1000].contains(h))?,
        ),
        ["reset"] => Command::Reset,
        _ => return None,
    })
}

fn run(command: Command) -> Result<()> {
    let mut mouse = Mouse::open_first()?;
    let path = state_file();
    match command {
        Command::Info => {
            let i = mouse.info()?;
            let charging = ["", "(đang sạc)", "(đầy)"]
                .get(usize::from(i.charging))
                .unwrap_or(&"");
            println!("Kết nối : {}", mouse.mode);
            println!(
                "Mẫu     : {}   cảm biến {}   firmware {}",
                i.model,
                i.sensor_name(),
                i.firmware
            );
            println!("Chuột   : {}", if i.online { "online" } else { "offline" });
            println!("Pin     : {}% {charging}", i.battery);
            println!("DPI     : mức {}/{}", i.dpi_current, i.dpi_count);
        }
        Command::Apply(n) => {
            let mut state = State::load(&path)?;
            if let Some(n) = n {
                state.current = n - 1;
                state.save(&path)?;
            }
            apply_all(&mut mouse, &state)?;
            println!("Đã ghi {}", state.profile().name);
        }
        Command::Dpi(values, current) => {
            let mut state = State::load(&path)?;
            let dpi = &mut state.profile_mut().dpi;
            dpi.values[..values.len()].copy_from_slice(&values);
            dpi.enabled = std::array::from_fn(|i| i < values.len());
            dpi.current = current.clamp(1, values.len()) - 1;
            state.save(&path)?;
            apply_dpi(&mut mouse, state.profile())?;
            println!(
                "DPI: {}",
                values
                    .iter()
                    .map(u32::to_string)
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        }
        Command::Polling(hz) => {
            let mut state = State::load(&path)?;
            state.profile_mut().polling = hz;
            state.save(&path)?;
            mouse.set_polling(hz)?;
            println!("Polling {hz} Hz");
        }
        Command::Reset => {
            mouse.factory_reset()?;
            println!("Đã khôi phục cài đặt gốc");
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    gui::prepare(!matches!(args[..], [] | ["--background"]));
    match args[..] {
        [] => return gui::run(false),
        ["--background"] => return gui::run(true),
        _ => {}
    }
    let Some(command) = parse(&args) else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    match run(command) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Lỗi: {e}");
            ExitCode::FAILURE
        }
    }
}
