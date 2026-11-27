use tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, Rect, Transform};

// A small 5×7 stencil. Drawing from its ink box instead of a font baseline keeps
// the lettering centered regardless of the system font, DPI or press state.
pub(super) fn stamp(
    pixmap: &mut Pixmap,
    (x, y): (f32, f32),
    text: &[u8],
    cell: f32,
    color: u32,
    transform: Transform,
) {
    let left = x - (6 * text.len() - 1) as f32 * cell * 0.5;
    let top = y - 3.5 * cell;
    let mut path = PathBuilder::new();
    for (i, &letter) in text.iter().enumerate() {
        for (r, mut row) in glyph(letter).into_iter().enumerate() {
            while row != 0 {
                let from = row.trailing_zeros();
                let span = (row >> from).trailing_ones();
                row &= !(((1 << span) - 1) << from);
                path.push_rect(
                    Rect::from_xywh(
                        left + (6 * i + from as usize) as f32 * cell,
                        top + r as f32 * cell,
                        span as f32 * cell,
                        cell,
                    )
                    .unwrap(),
                );
            }
        }
    }
    let mut paint = Paint {
        anti_alias: true,
        ..Paint::default()
    };
    paint.set_color_rgba8((color >> 16) as u8, (color >> 8) as u8, color as u8, 255);
    pixmap.fill_path(
        &path.finish().unwrap(),
        &paint,
        FillRule::Winding,
        transform,
        None,
    );
}

fn glyph(letter: u8) -> [u8; 7] {
    match letter {
        b'A' => [
            0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
        ],
        b'B' => [
            0b01111, 0b10001, 0b10001, 0b01111, 0b10001, 0b10001, 0b01111,
        ],
        b'C' => [
            0b11110, 0b00001, 0b00001, 0b00001, 0b00001, 0b00001, 0b11110,
        ],
        b'E' => [
            0b11111, 0b00001, 0b00001, 0b01111, 0b00001, 0b00001, 0b11111,
        ],
        b'H' => [
            0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
        ],
        b'M' => [
            0b10001, 0b11011, 0b10101, 0b10001, 0b10001, 0b10001, 0b10001,
        ],
        b'O' => [
            0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
        ],
        b'P' => [
            0b01111, 0b10001, 0b10001, 0b01111, 0b00001, 0b00001, 0b00001,
        ],
        b'R' => [
            0b01111, 0b10001, 0b10001, 0b01111, 0b00101, 0b01001, 0b10001,
        ],
        b'T' => [
            0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100,
        ],
        b'U' => [
            0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
        ],
        b'X' => [
            0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001,
        ],
        b'Y' => [
            0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100,
        ],
        _ => unreachable!("unknown controller legend"),
    }
}
