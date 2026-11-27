use evdev::KeyCode as Key;
use kargui::ui::Drawing;
use kargui::{Image, Rect, rgb};
use tiny_skia::{
    Color, FillRule, GradientStop, LinearGradient, Paint, PathBuilder, Pixmap, Point, SpreadMode,
    Stroke, Transform,
};

use super::legend;
use super::{AMBER, CORAL, EDGE, FIELD, INK, MINT, QUIET, VIOLET, disc, dpad, fill, symbol, thumb};
use crate::input::{Input, PadModel};

const BOUNDS: Rect = Rect::new(73.0, 24.0, 394.0, 263.0);
const FACE_LETTERS: [u8; 4] = *b"YBAX";

pub(super) struct Artwork {
    shell: Image,
    faces: [[Image; 3]; 4],
}

impl Artwork {
    pub(super) fn new() -> Self {
        let faces = FACE_LETTERS.map(|letter| {
            [FIELD, INK, QUIET].map(|color| {
                let mut pixmap = Pixmap::new(24, 30).unwrap();
                legend::stamp(
                    &mut pixmap,
                    (12.0, 15.0),
                    &[letter],
                    2.8,
                    color,
                    Transform::identity(),
                );
                into_image(pixmap)
            })
        });
        Self {
            shell: shell(),
            faces,
        }
    }
}

fn into_image(pixmap: Pixmap) -> Image {
    Image::from_rgba(pixmap.width(), pixmap.height(), pixmap.take_demultiplied()).unwrap()
}

// Original drawing; proportions and positions follow the manufacturer's front-view diagram.
fn shell() -> Image {
    let mut pixmap = Pixmap::new(2 * BOUNDS.w as u32, 2 * BOUNDS.h as u32).unwrap();
    let transform = Transform::from_row(2.0, 0.0, 0.0, 2.0, -2.0 * BOUNDS.x, -2.0 * BOUNDS.y);
    let mut paint = Paint {
        anti_alias: true,
        ..Paint::default()
    };

    let mut boot = PathBuilder::new();
    boot.move_to(263.0, 26.0);
    boot.line_to(277.0, 26.0);
    boot.line_to(277.0, 47.0);
    boot.cubic_to(277.0, 56.0, 281.0, 63.0, 282.0, 78.0);
    boot.line_to(258.0, 78.0);
    boot.cubic_to(259.0, 63.0, 263.0, 56.0, 263.0, 47.0);
    boot.close();
    paint.set_color_rgba8(41, 54, 71, 255);
    pixmap.fill_path(
        &boot.finish().unwrap(),
        &paint,
        FillRule::Winding,
        transform,
        None,
    );
    for (y, w) in [(45.0, 14.0), (52.0, 15.0), (59.0, 17.0), (66.0, 20.0)] {
        let rib = tiny_skia::Rect::from_xywh(270.0 - w / 2.0, y, w, 1.5).unwrap();
        paint.set_color_rgba8(87, 102, 121, 255);
        pixmap.fill_rect(rib, &paint, transform, None);
    }

    let mut body = PathBuilder::new();
    body.move_to(151.0, 74.0);
    body.cubic_to(178.0, 71.0, 362.0, 71.0, 389.0, 74.0);
    body.cubic_to(416.0, 74.0, 432.0, 90.0, 439.0, 117.0);
    body.cubic_to(448.0, 150.0, 457.0, 185.0, 459.0, 217.0);
    body.cubic_to(462.0, 248.0, 452.0, 273.0, 432.0, 278.0);
    body.cubic_to(411.0, 284.0, 394.0, 267.0, 384.0, 243.0);
    body.line_to(370.0, 208.0);
    body.cubic_to(366.0, 198.0, 360.0, 195.0, 350.0, 195.0);
    body.line_to(190.0, 195.0);
    body.cubic_to(180.0, 195.0, 174.0, 198.0, 170.0, 208.0);
    body.line_to(156.0, 243.0);
    body.cubic_to(146.0, 267.0, 129.0, 284.0, 108.0, 278.0);
    body.cubic_to(88.0, 273.0, 78.0, 248.0, 81.0, 217.0);
    body.cubic_to(83.0, 185.0, 92.0, 150.0, 101.0, 117.0);
    body.cubic_to(108.0, 90.0, 124.0, 74.0, 151.0, 74.0);
    body.close();
    let body = body.finish().unwrap();
    paint.set_color_rgba8(8, 12, 19, 200);
    pixmap.fill_path(
        &body,
        &paint,
        FillRule::Winding,
        transform.post_translate(0.0, 9.0),
        None,
    );
    let stop = |pos, r, g, b| GradientStop::new(pos, Color::from_rgba8(r, g, b, 255));
    paint.shader = LinearGradient::new(
        Point::from_xy(270.0, 73.0),
        Point::from_xy(270.0, 278.0),
        vec![
            stop(0.0, 175, 185, 202),
            stop(0.40, 137, 149, 171),
            stop(0.54, 110, 124, 147),
            stop(1.0, 63, 74, 94),
        ],
        SpreadMode::Pad,
        Transform::identity(),
    )
    .unwrap();
    pixmap.fill_path(&body, &paint, FillRule::Winding, transform, None);
    paint.set_color_rgba8(185, 201, 220, 220);
    pixmap.stroke_path(
        &body,
        &paint,
        &Stroke {
            width: 1.2,
            ..Stroke::default()
        },
        transform,
        None,
    );

    let mut seam = PathBuilder::new();
    seam.move_to(98.0, 163.0);
    seam.cubic_to(123.0, 148.0, 157.0, 167.0, 187.0, 170.0);
    seam.move_to(442.0, 163.0);
    seam.cubic_to(417.0, 148.0, 383.0, 167.0, 353.0, 170.0);
    paint.set_color_rgba8(44, 56, 76, 84);
    pixmap.stroke_path(
        &seam.finish().unwrap(),
        &paint,
        &Stroke {
            width: 1.2,
            ..Stroke::default()
        },
        transform,
        None,
    );
    legend::stamp(
        &mut pixmap,
        (253.0, 135.5),
        b"CAPTURE",
        0.82,
        0x25344c,
        transform,
    );
    legend::stamp(
        &mut pixmap,
        (287.0, 135.5),
        b"HOME",
        0.82,
        0x25344c,
        transform,
    );
    into_image(pixmap)
}

pub(super) fn draw(d: &mut Drawing, art: &Artwork, input: Option<&Input>) {
    let key = |code| input.and_then(|s| s.button(code));
    for (right, x, color) in [(false, 137.0, MINT), (true, 341.0, VIOLET)] {
        let trigger = input.and_then(|s| s.trigger(right));
        let shoulder = input.and_then(|s| s.shoulder(right));
        fill(d, x + 4.0, 34.0, 54.0, 26.0, 8.0, EDGE);
        fill(d, x + 5.0, 35.0, 52.0, 24.0, 7.0, FIELD);
        if let Some(value) = trigger
            && value > 0.0
        {
            fill(d, x + 7.0, 54.0, 48.0 * value, 3.0, 1.5, color);
        }
        fill(
            d,
            x,
            59.0,
            62.0,
            22.0,
            6.0,
            if shoulder == Some(true) {
                color
            } else {
                0x354258
            },
        );
        d.text(
            (x + 22.0, 35.0),
            if right { "R2" } else { "L2" },
            rgb(if trigger.is_some() { INK } else { QUIET }),
        );
        d.text(
            (x + 22.0, 55.5),
            if right { "R1" } else { "L1" },
            rgb(symbol(shoulder)),
        );
    }
    d.image(BOUNDS, &art.shell);

    for center in [(161.0, 119.0), (379.0, 119.0)] {
        d.circle(center, 39.0, rgb(0x617185));
        d.circle(center, 37.8, rgb(0x9ca8bc));
    }
    dpad(d, (161.0, 119.0), input.map_or([None; 4], Input::dpad));

    let faces = input.map_or([None; 4], |state| state.faces(PadModel::TegenariaLite));
    for (i, (state, ((x, y), color))) in faces
        .into_iter()
        .zip([
            ((379.0, 94.0), VIOLET),
            ((404.0, 119.0), CORAL),
            ((379.0, 144.0), MINT),
            ((354.0, 119.0), AMBER),
        ])
        .enumerate()
    {
        disc(d, (x, y), 11.5, state, color);
        let ink = match state {
            Some(true) => 0,
            Some(false) => 1,
            None => 2,
        };
        d.image(Rect::new(x - 6.0, y - 7.5, 12.0, 15.0), &art.faces[i][ink]);
    }
    for (at, color) in [
        ((379.0, 112.0), VIOLET),
        ((386.0, 119.0), CORAL),
        ((379.0, 126.0), MINT),
        ((372.0, 119.0), AMBER),
    ] {
        d.circle(at, 1.4, rgb(color));
    }

    for (right, at, code, accent) in [
        (false, (214.0, 171.0), Key::BTN_THUMBL, MINT),
        (true, (326.0, 171.0), Key::BTN_THUMBR, VIOLET),
    ] {
        d.circle(at, 33.0, rgb(0x8e9db4));
        d.circle(at, 30.5, rgb(0x526177));
        thumb(d, at, input.and_then(|s| s.stick(right)), key(code), accent);
    }

    d.text((238.0, 82.0), "GAMESIR", rgb(0x233248));
    for (x, code) in [(196.0, Key::BTN_SELECT), (329.0, Key::BTN_START)] {
        let down = key(code) == Some(true);
        fill(d, x, 76.0, 15.0, 22.0, 5.0, 0x4e6077);
        fill(
            d,
            x + 1.0,
            77.0,
            13.0,
            19.0,
            4.0,
            if down { MINT } else { 0xb2bdd0 },
        );
    }
    for (x, y) in [(215.0, 83.0), (218.5, 86.5)] {
        fill(d, x, y, 5.0, 4.0, 1.0, 0x344258);
    }
    for y in [83.0, 86.0, 89.0] {
        fill(d, 319.0, y, 6.0, 1.1, 0.5, 0x344258);
    }
    fill(d, 233.0, 107.0, 74.0, 23.0, 11.0, 0x5e6d83);
    fill(d, 234.0, 108.0, 72.0, 21.0, 10.0, 0xaab6c9);
    fill(d, 239.0, 113.0, 28.0, 11.0, 5.0, FIELD);
    let home = key(Key::BTN_MODE);
    fill(
        d,
        273.0,
        113.0,
        28.0,
        11.0,
        5.0,
        if home == Some(true) { MINT } else { FIELD },
    );
    d.circle((253.0, 118.5), 2.0, rgb(QUIET));
    d.circle((287.0, 118.5), 2.0, rgb(symbol(home)));

    fill(d, 258.0, 169.0, 24.0, 14.0, 7.0, FIELD);
    d.text((265.0, 166.0), "M", rgb(QUIET));
}
