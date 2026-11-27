use std::collections::VecDeque;
use std::time::{Duration, Instant};

use evdev::{AbsoluteAxisCode as Abs, KeyCode as Key};

mod connection_test;

pub(crate) use connection_test::ConnectionTest;

pub(crate) const HISTORY_LIMIT: usize = 256;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum PadModel {
    Generic,
    TegenariaLite,
}

impl PadModel {
    pub(crate) fn identify(vid_pid: Option<(u16, u16)>) -> Self {
        match vid_pid {
            Some((0x3537, 0x1093 | 0x1094)) => Self::TegenariaLite,
            _ => Self::Generic,
        }
    }
}

pub(crate) fn controller_button(code: u16) -> bool {
    // Do not record keyboard keys, mouse buttons, or touch/digitizer buttons.
    matches!(code, 0x100..=0x10f | 0x120..=0x13f | 0x150..=0x151 | 0x220..=0x223 | 0x2c0..=0x2ff)
}

pub(crate) struct Button {
    pub(crate) code: Key,
    pub(crate) down: bool,
    pub(crate) tested: bool,
}

pub(crate) struct Axis {
    pub(crate) code: Abs,
    pub(crate) min: i32,
    pub(crate) max: i32,
    pub(crate) value: Option<i32>,
    pub(crate) observed: Option<(i32, i32)>,
    pub(crate) tested: bool,
}

impl Axis {
    pub(crate) fn new(code: Abs, min: i32, max: i32, value: Option<i32>) -> Self {
        Self {
            code,
            min,
            max,
            value,
            observed: value.map(|v| (v, v)),
            tested: false,
        }
    }

    fn set(&mut self, value: i32, live: bool) {
        self.tested |= live && self.value != Some(value);
        self.value = Some(value);
        self.observed = Some(match self.observed {
            Some((lo, hi)) => (lo.min(value), hi.max(value)),
            None => (value, value),
        });
    }

    fn unit(&self) -> Option<f32> {
        let value = f64::from(self.value?);
        let span = f64::from(self.max) - f64::from(self.min);
        (span > 0.0).then(|| ((value - f64::from(self.min)) / span).clamp(0.0, 1.0) as f32)
    }

    fn centered(&self) -> Option<f32> {
        if self.min < 0 && self.max > 0 {
            let value = f64::from(self.value?);
            let span = if value < 0.0 {
                -f64::from(self.min)
            } else {
                f64::from(self.max)
            };
            Some((value / span).clamp(-1.0, 1.0) as f32)
        } else {
            self.unit().map(|u| u * 2.0 - 1.0)
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Code {
    Button(Key),
    Axis(Abs),
}

impl std::fmt::Display for Code {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Button(code) => write!(f, "{code:?}"),
            Self::Axis(code) => write!(f, "{code:?}"),
        }
    }
}

pub(crate) struct Report {
    pub(crate) sequence: u64,
    pub(crate) elapsed: Duration,
    pub(crate) code: Code,
    pub(crate) value: i32,
}

pub(crate) struct Input {
    pub(crate) buttons: Vec<Button>,
    pub(crate) axes: Vec<Axis>,
    pub(crate) history: VecDeque<Report>,
    pub(crate) received: u64,
    pub(crate) test: Option<ConnectionTest>,
    started: Instant,
    right: Option<[Abs; 2]>,
    triggers: [Option<Abs>; 2],
}

impl Input {
    pub(crate) fn new(mut buttons: Vec<Button>, mut axes: Vec<Axis>, started: Instant) -> Self {
        buttons.sort_unstable_by_key(|b| b.code.0);
        axes.sort_unstable_by_key(|a| a.code.0);
        let has = |code| axes.binary_search_by_key(&code, |a| a.code.0).is_ok();
        let has_pair = |a: Abs, b: Abs| has(a.0) && has(b.0);
        let alternate_triggers =
            has_pair(Abs::ABS_BRAKE, Abs::ABS_GAS) || has_pair(Abs::ABS_HAT2Y, Abs::ABS_HAT2X);
        let right = if has_pair(Abs::ABS_RX, Abs::ABS_RY) {
            Some([Abs::ABS_RX, Abs::ABS_RY])
        } else if alternate_triggers && has_pair(Abs::ABS_Z, Abs::ABS_RZ) {
            // Generic HID pads can expose the right stick on Z/RZ and separate pedal axes.
            Some([Abs::ABS_Z, Abs::ABS_RZ])
        } else {
            None
        };
        let trigger = |candidates: [Abs; 3]| {
            candidates
                .into_iter()
                .find(|a| has(a.0) && !right.is_some_and(|pair| pair.contains(a)))
        };
        let triggers = [
            trigger([Abs::ABS_HAT2Y, Abs::ABS_BRAKE, Abs::ABS_Z]),
            trigger([Abs::ABS_HAT2X, Abs::ABS_GAS, Abs::ABS_RZ]),
        ];
        Self {
            buttons,
            axes,
            history: VecDeque::with_capacity(HISTORY_LIMIT),
            received: 0,
            test: None,
            started,
            right,
            triggers,
        }
    }

    pub(crate) fn update(&mut self, code: Code, value: i32, live: bool, now: Instant) -> bool {
        match code {
            Code::Button(key) => {
                let Ok(i) = self.buttons.binary_search_by_key(&key.0, |b| b.code.0) else {
                    return false;
                };
                let button = &mut self.buttons[i];
                if live
                    && matches!((button.down, value), (false, 1) | (true, 0))
                    && let Some(test) = &mut self.test
                    && !test.cleared()
                {
                    test.button(i, value == 1);
                }
                button.tested |= live && button.down != (value != 0);
                button.down = value != 0;
            }
            Code::Axis(axis) => {
                let Ok(i) = self.axes.binary_search_by_key(&axis.0, |a| a.code.0) else {
                    return false;
                };
                let axis = &mut self.axes[i];
                let before = axis.value;
                axis.set(value, live);
                if live
                    && before != Some(value)
                    && let Some(test) = &mut self.test
                    && !test.cleared()
                {
                    test.axis(i, axis, before.is_some());
                }
            }
        }
        if self.test.as_ref().is_some_and(|test| !test.cleared())
            && connection_test::dpad_report(code)
        {
            let directions = self.dpad();
            if let Some(test) = &mut self.test {
                test.dpad(directions, live);
            }
        }
        if live {
            self.received += 1;
            if self.history.len() == HISTORY_LIMIT {
                self.history.pop_front();
            }
            self.history.push_back(Report {
                sequence: self.received,
                elapsed: now.saturating_duration_since(self.started),
                code,
                value,
            });
        }
        true
    }

    pub(crate) fn can_test(&self, model: PadModel) -> bool {
        connection_test::can_test(self, model)
    }

    pub(crate) fn start_test(&mut self, model: PadModel) {
        self.test = Some(ConnectionTest::new(self, model));
    }

    pub(crate) fn reset_observations(&mut self) {
        for button in &mut self.buttons {
            button.tested = false;
        }
        for axis in &mut self.axes {
            axis.observed = axis.value.map(|v| (v, v));
            axis.tested = false;
        }
    }

    fn axis(&self, code: Abs) -> Option<&Axis> {
        self.axes
            .binary_search_by_key(&code.0, |a| a.code.0)
            .ok()
            .map(|i| &self.axes[i])
    }

    pub(crate) fn button(&self, code: Key) -> Option<bool> {
        self.buttons
            .binary_search_by_key(&code.0, |b| b.code.0)
            .ok()
            .map(|i| self.buttons[i].down)
    }

    /// Physical north, east, south, west in the device's default firmware layout.
    pub(crate) fn faces(&self, model: PadModel) -> [Option<bool>; 4] {
        let codes = match model {
            PadModel::Generic => [Key::BTN_NORTH, Key::BTN_EAST, Key::BTN_SOUTH, Key::BTN_WEST],
            // GameSir's sequential HID reports and xpad both use the Linux Xbox
            // aliases: BTN_X = BTN_NORTH (physical west), BTN_Y = BTN_WEST (north).
            PadModel::TegenariaLite => {
                [Key::BTN_WEST, Key::BTN_EAST, Key::BTN_SOUTH, Key::BTN_NORTH]
            }
        };
        codes.map(|code| self.button(code))
    }

    pub(crate) fn stick(&self, right: bool) -> Option<(f32, f32)> {
        let [x, y] = if right {
            self.right?
        } else {
            [Abs::ABS_X, Abs::ABS_Y]
        };
        Some((self.axis(x)?.centered()?, self.axis(y)?.centered()?))
    }

    pub(crate) fn trigger(&self, right: bool) -> Option<f32> {
        self.triggers[usize::from(right)]
            .and_then(|code| self.axis(code)?.unit())
            .or_else(|| {
                self.button(if right { Key::BTN_TR2 } else { Key::BTN_TL2 })
                    .map(|down| u8::from(down) as f32)
            })
    }

    pub(crate) fn shoulder(&self, right: bool) -> Option<bool> {
        let (key, axis) = if right {
            (Key::BTN_TR, Abs::ABS_HAT1X)
        } else {
            (Key::BTN_TL, Abs::ABS_HAT1Y)
        };
        active(
            self.button(key),
            self.axis(axis).and_then(Axis::unit).map(|v| v > 0.1),
        )
    }

    /// UP, RIGHT, DOWN, LEFT. Drivers may report either buttons, a hat, or both.
    pub(crate) fn dpad(&self) -> [Option<bool>; 4] {
        let x = self.axis(Abs::ABS_HAT0X).and_then(Axis::centered);
        let y = self.axis(Abs::ABS_HAT0Y).and_then(Axis::centered);
        [
            active(self.button(Key::BTN_DPAD_UP), y.map(|v| v < -0.5)),
            active(self.button(Key::BTN_DPAD_RIGHT), x.map(|v| v > 0.5)),
            active(self.button(Key::BTN_DPAD_DOWN), y.map(|v| v > 0.5)),
            active(self.button(Key::BTN_DPAD_LEFT), x.map(|v| v < -0.5)),
        ]
    }
}

fn active(a: Option<bool>, b: Option<bool>) -> Option<bool> {
    if a.is_none() && b.is_none() {
        None
    } else {
        Some(a == Some(true) || b == Some(true))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tegenaria_face_map_routes_linux_x_and_y_to_the_printed_buttons() {
        let now = Instant::now();
        let model = PadModel::identify(Some((0x3537, 0x1093)));
        let buttons = [
            Key::BTN_SOUTH,
            Key::BTN_EAST,
            Key::BTN_C,
            Key::BTN_NORTH,
            Key::BTN_WEST,
            Key::BTN_Z,
        ]
        .into_iter()
        .map(|code| Button {
            code,
            down: false,
            tested: false,
        })
        .collect();
        let mut input = Input::new(buttons, Vec::new(), now);
        input.update(Code::Button(Key::BTN_NORTH), 1, true, now);
        assert_eq!(
            input.faces(model),
            [Some(false), Some(false), Some(false), Some(true)]
        );
        assert_eq!(
            input.faces(PadModel::Generic),
            [Some(true), Some(false), Some(false), Some(false)]
        );
        input.update(Code::Button(Key::BTN_NORTH), 0, true, now);
        input.update(Code::Button(Key::BTN_WEST), 1, true, now);
        assert_eq!(
            input.faces(model),
            [Some(true), Some(false), Some(false), Some(false)]
        );
        assert!(matches!(
            input.history.back().unwrap().code,
            Code::Button(Key::BTN_WEST)
        ));
    }

    #[test]
    fn normalizes_signed_and_unsigned_axes_without_overflow() {
        let mut axis = Axis::new(Abs::ABS_X, i32::MIN, i32::MAX, Some(0));
        assert_eq!(axis.centered(), Some(0.0));
        axis.set(i32::MIN, true);
        assert_eq!(axis.centered(), Some(-1.0));
        axis.set(i32::MAX, true);
        assert_eq!(axis.centered(), Some(1.0));
        let axis = Axis::new(Abs::ABS_X, 0, 255, Some(999));
        assert_eq!(axis.centered(), Some(1.0));
        assert_eq!(Axis::new(Abs::ABS_X, 1, 1, Some(1)).centered(), None);
    }

    #[test]
    fn separate_pedals_keep_z_and_rz_on_the_right_stick() {
        let now = Instant::now();
        let axes = [
            (Abs::ABS_Z, 255),
            (Abs::ABS_RZ, 0),
            (Abs::ABS_BRAKE, 0),
            (Abs::ABS_GAS, 128),
        ]
        .into_iter()
        .map(|(code, value)| Axis::new(code, 0, 255, Some(value)))
        .collect();
        let input = Input::new(Vec::new(), axes, now);
        assert_eq!(input.stick(true), Some((1.0, -1.0)));
        assert_eq!(input.trigger(false), Some(0.0));
        assert_eq!(input.trigger(true), Some(128.0 / 255.0));
    }

    #[test]
    fn initialization_does_not_count_as_user_input_and_reset_keeps_current_values() {
        let now = Instant::now();
        let axes = vec![Axis::new(Abs::ABS_HAT0Y, -32767, 32767, None)];
        let mut input = Input::new(Vec::new(), axes, now);
        input.update(Code::Axis(Abs::ABS_HAT0Y), -32767, false, now);
        assert_eq!(input.dpad(), [Some(true), None, Some(false), None]);
        assert_eq!(input.received, 0);
        assert!(input.history.is_empty());
        input.update(Code::Axis(Abs::ABS_HAT0Y), 32767, true, now);
        assert_eq!(input.axes[0].observed, Some((-32767, 32767)));
        input.reset_observations();
        assert_eq!(input.dpad(), [Some(false), None, Some(true), None]);
        assert_eq!(input.axes[0].observed, Some((32767, 32767)));
        assert!(!input.axes[0].tested);
    }

    #[test]
    fn history_retains_newest_reports_in_arrival_order() {
        let now = Instant::now();
        let code = Key::BTN_SOUTH;
        let mut input = Input::new(
            vec![Button {
                code,
                down: false,
                tested: false,
            }],
            Vec::new(),
            now,
        );
        for i in 0..HISTORY_LIMIT + 2 {
            input.update(Code::Button(code), (i % 2) as i32, true, now);
        }
        assert!(
            input
                .history
                .iter()
                .map(|r| r.sequence)
                .eq(3..=HISTORY_LIMIT as u64 + 2)
        );
        assert_eq!(input.history.back().unwrap().value, 1);
        assert_eq!(input.button(code), Some(true));
    }
}
