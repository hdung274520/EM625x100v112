//! Icons drawn by the app: the mouse picture and the DPI badge in a 3x5 pixel font.

use nplayaim::protocol::Rgb;

pub const MOUSE_PNG: &[u8] = include_bytes!("../../assets/mouse.png");

/// 3x5 glyphs, rows top first. shortcut: only what DPI texts need; use a real font if these
/// ever have to show words.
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

pub fn text_columns(text: &str) -> i32 {
    text.len() as i32 * 4 - 1
}

/// Is the pixel inside `text`, centred in a `w` x `h` box with cells of `cx` x `cy`?
pub fn lit(text: &str, (w, h): (i32, i32), (cx, cy): (i32, i32), x: i32, y: i32) -> bool {
    let col = (x - (w - text_columns(text) * cx) / 2).div_euclid(cx);
    let row = (y - (h - 5 * cy) / 2).div_euclid(cy);
    if col < 0 || !(0..5).contains(&row) || col % 4 == 3 {
        return false;
    }
    text.as_bytes()
        .get(col as usize / 4)
        .is_some_and(|&c| glyph(c)[row as usize] & (4 >> (col % 4)) != 0)
}

/// Square icon with `text` in `ink` on `fill`, as one color per pixel.
pub fn badge(text: &str, size: i32, (fill, ink): (Rgb, Rgb)) -> impl Iterator<Item = Rgb> {
    let cx = ((size - 4) / text_columns(text).max(1)).max(1);
    let cy = (cx * 2).min((size - 8) / 5);
    (0..size * size).map(move |i| {
        if lit(text, (size, size), (cx, cy), i % size, i / size) {
            ink
        } else {
            fill
        }
    })
}

/// The mouse picture centred on a transparent square, as RGBA bytes.
pub fn app_icon(size: u32) -> Vec<u8> {
    let mut canvas = image::RgbaImage::new(size, size);
    if let Ok(art) = image::load_from_memory(MOUSE_PNG) {
        let art = art.thumbnail(size, size).to_rgba8();
        let (x, y) = ((size - art.width()) / 2, (size - art.height()) / 2);
        image::imageops::overlay(&mut canvas, &art, x.into(), y.into());
    }
    canvas.into_raw()
}
