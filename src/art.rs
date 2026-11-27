use evdev::KeyCode as Key;
use kargui::ui::Drawing;
use kargui::{Color, Image, Rect, Ui, rgb};
use tiny_skia::{FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Stroke, Transform};

use crate::input::{Input, PadModel};
use crate::language::LocaleText;

mod legend;
mod tegenaria;

pub(crate) const MINT: u32 = 0x67e5c2;
pub(crate) const VIOLET: u32 = 0xb7a8ff;
pub(crate) const AMBER: u32 = 0xffca85;
pub(crate) const CORAL: u32 = 0xff8fa6;
pub(crate) const QUIET: u32 = 0x8797aa;
const FIELD: u32 = 0x101723;
const GRID: u32 = 0x1d293b;
const EDGE: u32 = 0x34445b;
const INK: u32 = 0xdce7f6;

fn fill(d: &mut Drawing, x: f32, y: f32, w: f32, h: f32, radius: f32, color: u32) {
    d.rounded_rect(Rect::new(x, y, w, h), radius, rgb(color));
}

fn wash(color: u32, alpha: f32) -> Color {
    let [r, g, b, _] = rgb(color);
    [r, g, b, alpha]
}

pub(crate) fn brand(ui: &mut Ui) {
    let label = ui.locale().text("PadScope logo", "PadScope のマーク");
    ui.canvas(50.0, 50.0, |d| {
        fill(d, 0.0, 0.0, 50.0, 50.0, 14.0, 0x345852);
        fill(d, 1.0, 1.0, 48.0, 48.0, 13.0, 0x203333);
        d.polyline(
            &[
                (11.0, 20.0),
                (16.0, 15.0),
                (34.0, 15.0),
                (39.0, 20.0),
                (42.0, 32.0),
                (38.0, 36.0),
                (32.0, 31.0),
                (18.0, 31.0),
                (12.0, 36.0),
                (8.0, 32.0),
                (11.0, 20.0),
            ],
            1.6,
            rgb(MINT),
        );
        d.line((15.5, 23.5), (23.5, 23.5), 2.0, rgb(MINT));
        d.line((19.5, 19.5), (19.5, 27.5), 2.0, rgb(MINT));
        d.circle((32.0, 22.0), 1.6, rgb(VIOLET));
        d.circle((35.5, 25.5), 1.6, rgb(VIOLET));
    })
    .label(label);
}

pub(crate) fn dot(ui: &mut Ui, color: u32) {
    ui.canvas(14.0, 14.0, |d| {
        d.circle((7.0, 7.0), 6.0, wash(color, 0.18));
        d.circle((7.0, 7.0), 3.4, rgb(color));
    });
}

const WIDTH: f32 = 540.0;
const HEIGHT: f32 = 292.0;
const SHELL: [(f32, f32); 32] = [
    (153.0, 91.0),
    (183.0, 87.0),
    (357.0, 87.0),
    (387.0, 91.0),
    (406.0, 100.0),
    (421.0, 113.0),
    (431.0, 131.0),
    (448.0, 181.0),
    (464.0, 233.0),
    (466.0, 249.0),
    (463.0, 263.0),
    (453.0, 274.0),
    (441.0, 277.0),
    (429.0, 274.0),
    (415.0, 265.0),
    (388.0, 235.0),
    (373.0, 222.0),
    (358.0, 217.0),
    (182.0, 217.0),
    (167.0, 222.0),
    (152.0, 235.0),
    (125.0, 265.0),
    (111.0, 274.0),
    (99.0, 277.0),
    (87.0, 274.0),
    (77.0, 263.0),
    (74.0, 249.0),
    (76.0, 233.0),
    (92.0, 181.0),
    (109.0, 131.0),
    (119.0, 113.0),
    (134.0, 100.0),
];

const fn contour(sx: f32, sy: f32, dy: f32) -> [(f32, f32); SHELL.len()] {
    let mut out = SHELL;
    let mut i = 0;
    while i < out.len() {
        let (x, y) = out[i];
        out[i] = (270.0 + (x - 270.0) * sx, 168.0 + (y - 168.0) * sy + dy);
        i += 1;
    }
    out
}

const SHELL_RECT: Rect = Rect::new(64.0, 82.0, 412.0, 211.0);

fn generic_shell() -> Image {
    // Canvas polygons share kargui's glyph atlas. Cache this large, static artwork
    // as an image so its layers do not evict text at fractional display scales.
    let mut pixmap = Pixmap::new(824, 422).expect("valid controller artwork dimensions");
    let transform = Transform::from_row(2.0, 0.0, 0.0, 2.0, -128.0, -164.0);
    let mut paint = Paint::default();
    paint.anti_alias = true;
    let mut paint_path = |points: &[(f32, f32)], color: u32, filled: bool| {
        let mut path = PathBuilder::new();
        path.move_to(points[0].0, points[0].1);
        for &(x, y) in &points[1..] {
            path.line_to(x, y);
        }
        paint.set_color_rgba8((color >> 16) as u8, (color >> 8) as u8, color as u8, 255);
        if filled {
            path.close();
            pixmap.fill_path(
                &path.finish().unwrap(),
                &paint,
                FillRule::Winding,
                transform,
                None,
            );
        } else {
            let stroke = Stroke {
                width: 1.2,
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Stroke::default()
            };
            pixmap.stroke_path(&path.finish().unwrap(), &paint, &stroke, transform, None);
        }
    };
    paint_path(&contour(1.03, 1.02, 8.0), 0x0a1019, true);
    paint_path(&SHELL, 0x465777, true);
    paint_path(&contour(0.99, 0.978, 0.2), 0x253249, true);
    paint_path(&contour(0.96, 0.91, -2.0), 0x2b3a52, true);
    paint_path(
        &[
            (124.0, 117.0),
            (140.0, 103.0),
            (154.0, 98.0),
            (183.0, 93.0),
            (357.0, 93.0),
            (386.0, 98.0),
            (400.0, 103.0),
            (416.0, 117.0),
        ],
        0x50617d,
        false,
    );
    paint_path(
        &[
            (111.0, 188.0),
            (98.0, 232.0),
            (96.0, 248.0),
            (101.0, 258.0),
            (110.0, 259.0),
        ],
        0x465777,
        false,
    );
    paint_path(
        &[
            (429.0, 188.0),
            (442.0, 232.0),
            (444.0, 248.0),
            (439.0, 258.0),
            (430.0, 259.0),
        ],
        0x465777,
        false,
    );
    Image::from_rgba(pixmap.width(), pixmap.height(), pixmap.take_demultiplied())
        .expect("valid controller artwork pixels")
}

#[derive(Default)]
pub(crate) struct ControllerArt {
    generic: Option<Image>,
    tegenaria: Option<tegenaria::Artwork>,
}

impl ControllerArt {
    pub(crate) fn show(&mut self, ui: &mut Ui, model: PadModel, input: Option<&Input>) {
        let status = if input.is_some() {
            ("MONITOR ON", MINT)
        } else {
            ("STANDBY", QUIET)
        };
        self.draw(ui, model, input, "INPUT MAP", status);
    }

    pub(crate) fn inspection(&mut self, ui: &mut Ui, model: PadModel, input: &Input, clear: bool) {
        let status = if clear {
            ("QC PASS", MINT)
        } else {
            ("QC ACTIVE", AMBER)
        };
        self.draw(ui, model, Some(input), "TEST FIXTURE", status);
    }

    fn draw(
        &mut self,
        ui: &mut Ui,
        model: PadModel,
        input: Option<&Input>,
        title: &str,
        status: (&str, u32),
    ) {
        match model {
            PadModel::Generic => {
                let shell = self.generic.get_or_insert_with(generic_shell);
                controller(ui, title, status, |d| generic(d, input, shell));
            }
            PadModel::TegenariaLite => {
                let art = self.tegenaria.get_or_insert_with(tegenaria::Artwork::new);
                controller(ui, title, status, |d| tegenaria::draw(d, art, input));
            }
        }
    }
}

fn controller(
    ui: &mut Ui,
    title: &str,
    (status, color): (&str, u32),
    draw: impl FnOnce(&mut Drawing),
) {
    let label = ui.locale().text("Controller input map", "ゲームパッド入力の位置図");
    ui.canvas(WIDTH, HEIGHT, |d| {
        fill(d, 0.0, 0.0, WIDTH, HEIGHT, 16.0, EDGE);
        fill(d, 1.0, 1.0, WIDTH - 2.0, HEIGHT - 2.0, 15.0, FIELD);
        for x in (36..=504).step_by(36) {
            d.rect(Rect::new(x as f32, 36.0, 1.0, 243.0), rgb(GRID));
        }
        for y in (47..=271).step_by(28) {
            d.rect(Rect::new(20.0, y as f32, 500.0, 1.0), rgb(GRID));
        }
        for (x, y, dx, dy) in [
            (17.0, 17.0, 1.0, 1.0),
            (523.0, 17.0, -1.0, 1.0),
            (17.0, HEIGHT - 17.0, 1.0, -1.0),
            (523.0, HEIGHT - 17.0, -1.0, -1.0),
        ] {
            d.polyline(
                &[(x + dx * 10.0, y), (x, y), (x, y + dy * 10.0)],
                1.1,
                rgb(0x536887),
            );
        }
        d.text((32.0, 17.0), title, rgb(QUIET));
        d.text((419.0, 17.0), status, rgb(color));
        d.text((32.0, HEIGHT - 28.0), "L", rgb(QUIET));
        d.text((499.0, HEIGHT - 28.0), "R", rgb(QUIET));

        draw(d);
    })
    .label(label);
}

fn generic(d: &mut Drawing, input: Option<&Input>, shell: &Image) {
    let key = |code| input.and_then(|state| state.button(code));
    for (right, x, color) in [(false, 125.0, MINT), (true, 339.0, VIOLET)] {
        let trigger = input.and_then(|s| s.trigger(right));
        let bumper = input.and_then(|s| s.shoulder(right));
        fill(
            d,
            x + 8.0,
            42.0,
            68.0,
            31.0,
            9.0,
            if trigger.is_some() { EDGE } else { GRID },
        );
        fill(d, x + 9.0, 43.0, 66.0, 29.0, 8.0, FIELD);
        if let Some(value) = trigger
            && value > 0.0
        {
            fill(d, x + 11.0, 65.0, 62.0 * value, 4.0, 2.0, color);
        }
        d.text(
            (x + 33.0, 44.0),
            if right { "R2" } else { "L2" },
            rgb(if trigger.is_some() { INK } else { QUIET }),
        );
        fill(
            d,
            x,
            73.0,
            84.0,
            25.0,
            8.0,
            if bumper == Some(true) { color } else { EDGE },
        );
        fill(
            d,
            x + 1.0,
            74.0,
            82.0,
            23.0,
            7.0,
            if bumper == Some(true) { color } else { FIELD },
        );
        d.text(
            (x + 32.0, 73.0),
            if right { "R1" } else { "L1" },
            rgb(symbol(bumper)),
        );
    }

    d.image(SHELL_RECT, shell);

    thumb(
        d,
        (161.0, 145.0),
        input.and_then(|s| s.stick(false)),
        key(Key::BTN_THUMBL),
        MINT,
    );
    thumb(
        d,
        (324.0, 181.0),
        input.and_then(|s| s.stick(true)),
        key(Key::BTN_THUMBR),
        VIOLET,
    );
    dpad(d, (220.0, 183.5), input.map_or([None; 4], Input::dpad));

    let faces = input.map_or([None; 4], |state| state.faces(PadModel::Generic));
    for (state, ((x, y), name, color)) in faces.into_iter().zip([
        ((378.0, 117.0), "N", VIOLET),
        ((400.0, 139.0), "E", CORAL),
        ((378.0, 161.0), "S", MINT),
        ((356.0, 139.0), "W", AMBER),
    ]) {
        disc(d, (x, y), 12.5, state, color);
        d.text((x - 5.2, y - 9.0), name, rgb(symbol(state)));
    }
    for (x, code, mark) in [(229.0, Key::BTN_SELECT, "−"), (290.0, Key::BTN_START, "+")] {
        let state = key(code);
        fill(
            d,
            x,
            127.0,
            22.0,
            16.0,
            7.0,
            if state == Some(true) { MINT } else { EDGE },
        );
        if state != Some(true) {
            fill(d, x + 1.0, 128.0, 20.0, 14.0, 6.0, FIELD);
        }
        d.text((x + 6.0, 126.0), mark, rgb(symbol(state)));
    }
    let home = key(Key::BTN_MODE);
    disc(d, (270.0, 119.0), 10.0, home, MINT);
    d.circle((270.0, 119.0), 3.6, rgb(symbol(home)));
    for i in 0..3 {
        d.circle(
            (260.0 + i as f32 * 10.0, 166.0),
            1.8,
            rgb(if i == 0 && input.is_some() {
                MINT
            } else {
                0x617493
            }),
        );
    }
}

fn symbol(state: Option<bool>) -> u32 {
    match state {
        Some(true) => FIELD,
        Some(false) => INK,
        None => QUIET,
    }
}

fn disc(d: &mut Drawing, at: (f32, f32), r: f32, state: Option<bool>, accent: u32) {
    if state == Some(true) {
        d.circle(at, r + 4.0, wash(accent, 0.19));
        d.circle(at, r, rgb(accent));
    } else {
        d.circle(at, r, rgb(if state.is_some() { 0x5c6d89 } else { EDGE }));
        d.circle(at, r - 1.2, rgb(FIELD));
    }
}

fn thumb(
    d: &mut Drawing,
    (x, y): (f32, f32),
    movement: Option<(f32, f32)>,
    press: Option<bool>,
    accent: u32,
) {
    d.circle((x, y), 27.0, rgb(0x5b7293));
    d.circle((x, y), 25.4, rgb(FIELD));
    d.circle((x, y), 20.5, rgb(GRID));
    let (dx, dy) = movement.unwrap_or_default();
    let range = 9.0 / dx.hypot(dy).max(1.0);
    let at = (x + dx * range, y + dy * range);
    let visible = press.or(movement.map(|_| false));
    disc(d, at, 14.0, visible, accent);
    d.circle(
        at,
        10.0,
        rgb(if press == Some(true) {
            accent
        } else {
            0x2b3a52
        }),
    );
    d.circle(
        at,
        2.7,
        rgb(if press == Some(true) {
            FIELD
        } else if movement.is_some() {
            accent
        } else {
            QUIET
        }),
    );
}

fn dpad(d: &mut Drawing, (cx, cy): (f32, f32), directions: [Option<bool>; 4]) {
    fill(d, cx - 26.0, cy - 10.5, 52.0, 21.0, 6.0, FIELD);
    fill(d, cx - 10.5, cy - 26.0, 21.0, 52.0, 6.0, FIELD);
    for (state, (dx, dy)) in
        directions
            .into_iter()
            .zip([(0.0, -1.0), (1.0, 0.0), (0.0, 1.0), (-1.0, 0.0)])
    {
        let x = cx + 17.0 * dx;
        let y = cy + 17.0 * dy;
        fill(
            d,
            x - 7.8,
            y - 7.8,
            15.6,
            15.6,
            3.3,
            if state == Some(true) { MINT } else { GRID },
        );
        let arrow = [
            (x - 1.5 * dx + 3.5 * dy, y - 1.5 * dy - 3.5 * dx),
            (x + 2.5 * dx, y + 2.5 * dy),
            (x - 1.5 * dx - 3.5 * dy, y - 1.5 * dy + 3.5 * dx),
        ];
        d.polyline(&arrow, 1.3, rgb(symbol(state)));
    }
}

pub(crate) fn plot(ui: &mut Ui, value: Option<(f32, f32)>, deadzone: f32, color: u32, label: &str) {
    ui.canvas(214.0, 181.0, |d| {
        let center = (107.0, 90.5);
        let r = 71.0;
        fill(d, 0.0, 0.0, 214.0, 181.0, 13.0, EDGE);
        fill(d, 1.0, 1.0, 212.0, 179.0, 12.0, FIELD);
        d.circle(center, r + 0.6, rgb(EDGE));
        d.circle(center, r - 0.6, rgb(0x141e2b));
        d.circle(center, r * 0.5 + 0.6, rgb(GRID));
        d.circle(center, r * 0.5 - 0.6, rgb(0x141e2b));
        d.rect(
            Rect::new(center.0 - r, center.1 - 0.5, 2.0 * r, 1.0),
            rgb(EDGE),
        );
        d.rect(
            Rect::new(center.0 - 0.5, center.1 - r, 1.0, 2.0 * r),
            rgb(EDGE),
        );
        if deadzone > 0.0 {
            d.circle(center, r * deadzone, wash(color, 0.26));
        }
        if let Some((x, y)) = value {
            let active = x.hypot(y) > deadzone;
            let at = (center.0 + r * x, center.1 + r * y);
            d.circle(at, 7.0, wash(color, 0.2));
            d.circle(at, 3.7, rgb(if active { color } else { INK }));
        }
    })
    .label(label);
}

pub(crate) fn meter(ui: &mut Ui, value: f32, color: u32, width: f32, label: &str) {
    ui.canvas(width, 8.0, |d| {
        fill(d, 0.0, 0.0, width, 8.0, 4.0, 0x304057);
        if value > 0.0 {
            fill(d, 0.0, 0.0, width * value, 8.0, 4.0, color);
        }
    })
    .label(label);
}
