//! A click-through DPI box in the bottom-right corner (Wayland layer shell), and the same pixel
//! font for the tray badge.

use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Duration;

use nplayaim::palette::Palette;
use nplayaim::protocol::Rgb;

use smithay_client_toolkit::compositor::{CompositorHandler, CompositorState, Region};
use smithay_client_toolkit::output::{OutputHandler, OutputState};
use smithay_client_toolkit::reexports::client::globals::registry_queue_init;
use smithay_client_toolkit::reexports::client::protocol::{wl_output, wl_shm, wl_surface};
use smithay_client_toolkit::reexports::client::{Connection, QueueHandle};
use smithay_client_toolkit::registry::{ProvidesRegistryState, RegistryState};
use smithay_client_toolkit::shell::WaylandSurface;
use smithay_client_toolkit::shell::wlr_layer::{
    Anchor, Layer, LayerShell, LayerShellHandler, LayerSurface, LayerSurfaceConfigure,
};
use smithay_client_toolkit::shm::{Shm, ShmHandler, slot::SlotPool};
use smithay_client_toolkit::{delegate_dispatch2, delegate_registry, registry_handlers};

/// Text to show and the colors to show it in.
pub type Message = (String, Palette);

const VISIBLE: Duration = Duration::from_millis(2500);
const CELL: i32 = 6;
const HEIGHT: i32 = 5 * CELL + 32;

/// 3x5 glyphs, rows top first. shortcut: only what DPI texts need; use a real font if the box
/// ever has to show words.
fn glyph(c: u8) -> [u8; 5] {
    match c {
        b'0' => [7, 5, 5, 5, 7],
        b'1' => [2, 6, 2, 2, 7],
        b'2' => [7, 1, 7, 4, 7],
        b'3' => [7, 1, 7, 1, 7],
        b'4' => [5, 5, 7, 1, 1],
        b'5' => [7, 4, 7, 1, 7],
        b'6' => [7, 4, 7, 5, 7],
        b'7' => [7, 1, 1, 1, 1],
        b'8' => [7, 5, 7, 5, 7],
        b'9' => [7, 5, 7, 1, 7],
        b'D' => [6, 5, 5, 5, 6],
        b'P' => [7, 5, 7, 4, 4],
        b'I' => [7, 2, 2, 2, 7],
        b'k' => [4, 5, 6, 6, 5],
        b'.' => [0, 0, 0, 0, 2],
        _ => [0; 5],
    }
}

fn text_columns(text: &str) -> i32 {
    text.len() as i32 * 4 - 1
}

/// Is the pixel inside `text`, centred in a `w` x `h` box with cells of `cx` x `cy`?
fn lit(text: &str, (w, h): (i32, i32), (cx, cy): (i32, i32), x: i32, y: i32) -> bool {
    let col = (x - (w - text_columns(text) * cx) / 2).div_euclid(cx);
    let row = (y - (h - 5 * cy) / 2).div_euclid(cy);
    if col < 0 || !(0..5).contains(&row) || col % 4 == 3 {
        return false;
    }
    text.as_bytes()
        .get(col as usize / 4)
        .is_some_and(|&c| glyph(c)[row as usize] & (4 >> (col % 4)) != 0)
}

/// Square red icon with white text, as ARGB bytes in network order.
pub fn badge(text: &str, size: i32, (fill, ink): (Rgb, Rgb)) -> Vec<u8> {
    let argb = |[r, g, b]: Rgb| [255, r, g, b];
    let cx = ((size - 4) / text_columns(text).max(1)).max(1);
    let cy = (cx * 2).min((size - 8) / 5);
    (0..size * size)
        .flat_map(|i| {
            if lit(text, (size, size), (cx, cy), i % size, i / size) {
                argb(ink)
            } else {
                argb(fill)
            }
        })
        .collect()
}

/// Shows each received text for a moment. `fallback` is used where the box cannot be drawn.
pub fn run(texts: Receiver<Message>, fallback: impl Fn(&str)) {
    while let Ok(mut message) = texts.recv() {
        if let Err(e) = show(&mut message, &texts) {
            eprintln!("Không vẽ được ô DPI: {e}");
            fallback(&message.0);
        }
    }
}

type AnyError = Box<dyn std::error::Error>;

/// Keeps the box up, redrawing for new texts, until none arrives for a while.
fn show(message: &mut Message, texts: &Receiver<Message>) -> Result<(), AnyError> {
    let conn = Connection::connect_to_env()?;
    let (globals, mut queue) = registry_queue_init(&conn)?;
    let qh = queue.handle();
    let compositor = CompositorState::bind(&globals, &qh)?;
    let shell = LayerShell::bind(&globals, &qh)?;
    let mut state = State {
        registry: RegistryState::new(&globals),
        outputs: OutputState::new(&globals, &qh),
        shm: Shm::bind(&globals, &qh)?,
        configured: false,
        closed: false,
    };
    let surface = compositor.create_surface(&qh);
    let layer =
        shell.create_layer_surface(&qh, surface, Layer::Overlay, Some("nplayaim-osd"), None);
    layer.set_anchor(Anchor::BOTTOM | Anchor::RIGHT);
    layer.set_margin(0, 24, 24, 0);
    let empty = Region::new(&compositor)?;
    layer.wl_surface().set_input_region(Some(empty.wl_region()));
    // Wide enough for "10000 DPI", so that new texts never need a resize.
    let width = text_columns("10000 DPI") * CELL + 48;
    layer.set_size(width as u32, HEIGHT as u32);
    layer.commit();
    while !state.configured && !state.closed {
        queue.blocking_dispatch(&mut state)?;
    }

    let mut pool = SlotPool::new((width * HEIGHT * 4) as usize * 2, &state.shm)?;
    while !state.closed {
        let (buffer, canvas) =
            pool.create_buffer(width, HEIGHT, width * 4, wl_shm::Format::Argb8888)?;
        for (i, pixel) in canvas.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let (x, y) = (i as i32 % width, i as i32 / width);
            let (text, colors) = &*message;
            let on = lit(text, (width, HEIGHT), (CELL, CELL), x, y);
            // digits on the card colour, with the accent stripe on the left
            let [r, g, b] = match () {
                () if on => colors.text,
                () if x < 5 => colors.accent,
                () => colors.card,
            };
            let color = u32::from_be_bytes([255, r, g, b]);
            *pixel = color.to_le_bytes();
        }
        buffer.attach_to(layer.wl_surface())?;
        layer.wl_surface().damage_buffer(0, 0, width, HEIGHT);
        layer.commit();
        queue.roundtrip(&mut state)?;
        match texts.recv_timeout(VISIBLE) {
            Ok(next) => *message = next,
            Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => break,
        }
    }
    drop(layer);
    queue.roundtrip(&mut state)?;
    Ok(())
}

struct State {
    registry: RegistryState,
    outputs: OutputState,
    shm: Shm,
    configured: bool,
    closed: bool,
}

impl LayerShellHandler for State {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &LayerSurface) {
        self.closed = true;
    }

    fn configure(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &LayerSurface,
        _: LayerSurfaceConfigure,
        _: u32,
    ) {
        self.configured = true;
    }
}

impl CompositorHandler for State {
    fn scale_factor_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: i32,
    ) {
    }
    fn transform_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: wl_output::Transform,
    ) {
    }
    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: u32) {}
    fn surface_enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: &wl_output::WlOutput,
    ) {
    }
    fn surface_leave(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: &wl_output::WlOutput,
    ) {
    }
}

impl OutputHandler for State {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.outputs
    }
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
}

impl ShmHandler for State {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

impl ProvidesRegistryState for State {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry
    }
    registry_handlers![OutputState];
}

delegate_registry!(State);
delegate_dispatch2!(State);
