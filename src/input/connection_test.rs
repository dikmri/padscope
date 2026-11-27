use std::borrow::Cow;

use kargui::Locale;

use super::{Abs, Axis, Code, Input, Key, PadModel};
use crate::language::LocaleText;

const DPAD_KEYS: [Key; 4] = [
    Key::BTN_DPAD_UP,
    Key::BTN_DPAD_RIGHT,
    Key::BTN_DPAD_DOWN,
    Key::BTN_DPAD_LEFT,
];
type LabelText = (&'static str, &'static str);
const DIRECTION_LABELS: [&LabelText; 4] = [
    &("D-pad Up", "十字 上"),
    &("D-pad Right", "十字 右"),
    &("D-pad Down", "十字 下"),
    &("D-pad Left", "十字 左"),
];
const ENDS: f32 = 0.85;
const CENTER: f32 = 0.15;
const TRAVEL: f32 = 0.90;

pub(crate) struct ConnectionTest {
    // Slots use the same indices as Input's immutable capability lists. A live report
    // updates its one slot without searching the test matrix or keeping another log.
    slots: Vec<Option<Check>>,
    axis_offset: usize,
    directions: [Option<Check>; 4],
    dpad_down: [bool; 4],
    passed: usize,
    total: usize,
}

pub(crate) struct Check {
    label: CheckLabel,
    progress: Progress,
}

enum CheckLabel {
    Invariant(Cow<'static, str>),
    Translated(&'static LabelText),
}

#[derive(Clone, Copy)]
enum Progress {
    Press { pressed: bool },
    Centered { ends: u8 },
    Travel { peak: bool },
    Change,
    Pass,
}

impl Check {
    fn button(label: CheckLabel) -> Self {
        Self {
            label,
            progress: Progress::Press { pressed: false },
        }
    }

    fn press(&mut self, down: bool) -> bool {
        match &mut self.progress {
            Progress::Press { pressed } if down => {
                *pressed = true;
                false
            }
            Progress::Press { pressed: true } => {
                self.progress = Progress::Pass;
                true
            }
            _ => false,
        }
    }

    fn move_axis(&mut self, axis: &Axis, had_value: bool) -> bool {
        let pass = match &mut self.progress {
            Progress::Centered { ends } => {
                let Some(value) = axis.centered() else {
                    return false;
                };
                if value <= -ENDS {
                    *ends |= 1;
                }
                if value >= ENDS {
                    *ends |= 2;
                }
                *ends == 3 && value.abs() <= CENTER
            }
            Progress::Travel { peak } => {
                let Some(value) = axis.unit() else {
                    return false;
                };
                *peak |= value >= TRAVEL;
                *peak && value <= 1.0 - TRAVEL
            }
            Progress::Change => had_value,
            _ => false,
        };
        if pass {
            self.progress = Progress::Pass;
        }
        pass
    }

    pub(crate) fn passed(&self) -> bool {
        matches!(self.progress, Progress::Pass)
    }

    pub(crate) fn label(&self, locale: Locale) -> &str {
        match &self.label {
            CheckLabel::Invariant(label) => label,
            CheckLabel::Translated((english, japanese)) => locale.text(english, japanese),
        }
    }

    pub(crate) fn status(&self, locale: Locale) -> &'static str {
        match self.progress {
            Progress::Pass => "PASS",
            Progress::Press { pressed: false } => locale.text("Press", "押す"),
            Progress::Press { pressed: true } | Progress::Travel { peak: true } => {
                locale.text("Release", "離す")
            }
            Progress::Centered { ends: 0 } => locale.text("To both ends", "両端へ"),
            Progress::Centered { ends: 1 } => locale.text("Move to + end", "+ 側へ"),
            Progress::Centered { ends: 2 } => locale.text("Move to − end", "− 側へ"),
            Progress::Centered { .. } => locale.text("Center stick", "中央へ戻す"),
            Progress::Travel { peak: false } => locale.text("Press fully", "最後まで押す"),
            Progress::Change => locale.text("Move", "動かす"),
        }
    }
}

impl ConnectionTest {
    pub(super) fn new(input: &Input, model: PadModel) -> Self {
        let has_axis = |code| input.axis(code).is_some_and(testable_axis);
        let direction_values = input.dpad();
        let directions = std::array::from_fn(|i| {
            let hat = if i % 2 == 0 {
                Abs::ABS_HAT0Y
            } else {
                Abs::ABS_HAT0X
            };
            (has_axis(hat) || input.button(DPAD_KEYS[i]).is_some())
                .then(|| Check::button(CheckLabel::Translated(DIRECTION_LABELS[i])))
        });
        let analog = input.triggers.map(|code| code.is_some_and(has_axis));
        let slots: Vec<_> = input
            .buttons
            .iter()
            .map(|button| {
                let code = button.code;
                let duplicate = match code {
                    Key::BTN_TL2 => analog[0],
                    Key::BTN_TR2 => analog[1],
                    _ => DPAD_KEYS.contains(&code),
                };
                (!duplicate && testable_button(model, code))
                    .then(|| Check::button(button_label(model, code)))
            })
            .chain(input.axes.iter().map(|axis| {
                let code = axis.code;
                (testable_axis(axis) && !matches!(code, Abs::ABS_HAT0X | Abs::ABS_HAT0Y))
                    .then(|| axis_check(input, code))
            }))
            .collect();
        let total = slots.iter().chain(&directions).flatten().count();
        Self {
            slots,
            axis_offset: input.buttons.len(),
            directions,
            dpad_down: direction_values.map(|v| v == Some(true)),
            passed: 0,
            total,
        }
    }

    pub(super) fn button(&mut self, index: usize, down: bool) {
        if let Some(check) = &mut self.slots[index]
            && check.press(down)
        {
            self.passed += 1;
        }
    }

    pub(super) fn axis(&mut self, index: usize, axis: &Axis, had_value: bool) {
        if let Some(check) = &mut self.slots[self.axis_offset + index]
            && check.move_axis(axis, had_value)
        {
            self.passed += 1;
        }
    }

    pub(super) fn dpad(&mut self, values: [Option<bool>; 4], live: bool) {
        for (i, value) in values.into_iter().enumerate() {
            if let Some(down) = value {
                let before = std::mem::replace(&mut self.dpad_down[i], down);
                if live
                    && down != before
                    && let Some(check) = &mut self.directions[i]
                    && check.press(down)
                {
                    self.passed += 1;
                }
            }
        }
    }

    pub(crate) fn checks(&self) -> impl Iterator<Item = &Check> {
        self.directions.iter().chain(&self.slots).flatten()
    }

    pub(crate) fn counts(&self) -> (usize, usize) {
        (self.passed, self.total)
    }

    pub(crate) fn cleared(&self) -> bool {
        self.total != 0 && self.passed == self.total
    }
}

pub(super) fn can_test(input: &Input, model: PadModel) -> bool {
    input.buttons.iter().any(|b| testable_button(model, b.code))
        || input.axes.iter().any(testable_axis)
}

pub(super) fn dpad_report(code: Code) -> bool {
    match code {
        Code::Button(code) => DPAD_KEYS.contains(&code),
        Code::Axis(code) => matches!(code, Abs::ABS_HAT0X | Abs::ABS_HAT0Y),
    }
}

fn testable_button(model: PadModel, code: Key) -> bool {
    // The Tegenaria's generic HID interface declares a sequential range with C/Z
    // slots but has no independent controls for them in the standard layout.
    !(model == PadModel::TegenariaLite && matches!(code, Key::BTN_C | Key::BTN_Z))
}

fn testable_axis(axis: &Axis) -> bool {
    axis.max > axis.min && axis.code.0 < Abs::ABS_MT_SLOT.0 && axis.code.0 != 0x21 // ABS_PROFILE is configuration.
}

fn button_label(model: PadModel, code: Key) -> CheckLabel {
    let label = match code {
        Key::BTN_SOUTH if model == PadModel::TegenariaLite => "A",
        Key::BTN_EAST if model == PadModel::TegenariaLite => "B",
        Key::BTN_NORTH if model == PadModel::TegenariaLite => "X",
        Key::BTN_WEST if model == PadModel::TegenariaLite => "Y",
        Key::BTN_SOUTH => return CheckLabel::Translated(&("South", "下 (SOUTH)")),
        Key::BTN_EAST => return CheckLabel::Translated(&("East", "右 (EAST)")),
        Key::BTN_NORTH => return CheckLabel::Translated(&("North", "上 (NORTH)")),
        Key::BTN_WEST => return CheckLabel::Translated(&("West", "左 (WEST)")),
        Key::BTN_TL => "L1",
        Key::BTN_TR => "R1",
        Key::BTN_TL2 => "L2",
        Key::BTN_TR2 => "R2",
        Key::BTN_SELECT => "VIEW / SELECT",
        Key::BTN_START => "MENU / START",
        Key::BTN_MODE => "HOME",
        Key::BTN_THUMBL => return CheckLabel::Translated(&("L3 / Stick Click", "L3 / 左押し込み")),
        Key::BTN_THUMBR => return CheckLabel::Translated(&("R3 / Stick Click", "R3 / 右押し込み")),
        _ => return CheckLabel::Invariant(format!("{code:?}").into()),
    };
    CheckLabel::Invariant(label.into())
}

fn axis_check(input: &Input, code: Abs) -> Check {
    let centered = Progress::Centered { ends: 0 };
    let travel = Progress::Travel { peak: false };
    let (label, progress) = match code {
        code if input.triggers[0] == Some(code) => (&("L2 / Analog", "L2 / アナログ"), travel),
        code if input.triggers[1] == Some(code) => (&("R2 / Analog", "R2 / アナログ"), travel),
        Abs::ABS_X => (&("Left Stick X", "左スティック X"), centered),
        Abs::ABS_Y => (&("Left Stick Y", "左スティック Y"), centered),
        code if input.right.is_some_and(|[x, _]| x == code) => (&("Right Stick X", "右スティック X"), centered),
        code if input.right.is_some_and(|[_, y]| y == code) => (&("Right Stick Y", "右スティック Y"), centered),
        Abs::ABS_HAT1Y => (&("L1 / Analog", "L1 / アナログ"), travel),
        Abs::ABS_HAT1X => (&("R1 / Analog", "R1 / アナログ"), travel),
        _ => {
            return Check {
                label: CheckLabel::Invariant(format!("{code:?}").into()),
                progress: Progress::Change,
            };
        }
    };
    Check {
        label: CheckLabel::Translated(label),
        progress,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::Button;
    use std::time::Instant;

    fn button(code: Key, down: bool) -> Button {
        Button {
            code,
            down,
            tested: false,
        }
    }

    #[test]
    fn held_buttons_and_initial_or_repeat_reports_do_not_pass() {
        let now = Instant::now();
        let code = Code::Button(Key::BTN_SOUTH);
        let mut input = Input::new(vec![button(Key::BTN_SOUTH, true)], vec![], now);
        input.start_test(PadModel::Generic);
        for (value, live) in [(2, true), (0, true), (1, false), (0, true)] {
            input.update(code, value, live, now);
            assert!(!input.test.as_ref().unwrap().cleared());
        }
        input.update(code, 1, true, now);
        assert_eq!(input.test.as_ref().unwrap().counts(), (0, 1));
        input.update(code, 0, true, now);
        assert!(input.test.as_ref().unwrap().cleared());
        input.start_test(PadModel::Generic);
        assert_eq!(input.test.as_ref().unwrap().counts(), (0, 1));
    }

    #[test]
    fn checklist_relabels_the_same_pending_input_without_resetting_progress() {
        let now = Instant::now();
        let key = Key::BTN_DPAD_RIGHT;
        let mut input = Input::new(vec![button(key, false)], vec![], now);
        input.start_test(PadModel::Generic);
        let check = input.test.as_ref().unwrap().checks().next().unwrap();
        assert_eq!(check.label(Locale::English), "D-pad Right");
        assert_eq!(check.label(Locale::Japanese), "十字 右");
        assert_eq!(check.status(Locale::English), "Press");

        input.update(Code::Button(key), 1, true, now);
        let check = input.test.as_ref().unwrap().checks().next().unwrap();
        assert_eq!(check.status(Locale::English), "Release");
        assert_eq!(check.status(Locale::Japanese), "離す");

        input.update(Code::Button(key), 0, true, now);
        assert!(input.test.as_ref().unwrap().cleared());
    }

    #[test]
    fn mixed_test_requires_range_release_and_each_dpad_direction() {
        let now = Instant::now();
        let mut input = Input::new(
            vec![
                button(Key::BTN_C, false),
                button(Key::BTN_TL2, false),
                button(Key::BTN_DPAD_RIGHT, false),
            ],
            vec![
                Axis::new(Abs::ABS_X, -100, 100, Some(0)),
                Axis::new(Abs::ABS_Z, 0, 100, Some(0)),
                Axis::new(Abs::ABS_HAT0X, -1, 1, Some(0)),
            ],
            now,
        );
        input.start_test(PadModel::TegenariaLite);
        assert_eq!(input.test.as_ref().unwrap().counts(), (0, 4));
        let hat = Code::Axis(Abs::ABS_HAT0X);
        let right = Code::Button(Key::BTN_DPAD_RIGHT);
        let stick = Code::Axis(Abs::ABS_X);
        let trigger = Code::Axis(Abs::ABS_Z);
        for (code, value) in [
            (right, 1),
            (hat, 1),
            (right, 0),
            (stick, -84),
            (stick, 86),
            (stick, 0),
            (trigger, 60),
            (trigger, 0),
        ] {
            input.update(code, value, true, now);
        }
        // No release while the duplicate hat indication is held; insufficient stick and trigger travel.
        assert_eq!(input.test.as_ref().unwrap().counts(), (0, 4));
        for (code, value) in [
            (hat, 0),
            (hat, -1),
            (hat, 0),
            (stick, -86),
            (trigger, 91),
            (trigger, 0),
        ] {
            input.update(code, value, true, now);
        }
        assert_eq!(input.test.as_ref().unwrap().counts(), (3, 4));
        input.update(stick, 0, true, now);
        assert!(input.test.as_ref().unwrap().cleared());
    }

    #[test]
    fn an_empty_plan_is_not_a_pass() {
        let now = Instant::now();
        let mut input = Input::new(
            vec![button(Key::BTN_Z, false)],
            vec![Axis::new(Abs::ABS_X, 0, 0, Some(0))],
            now,
        );
        assert!(!can_test(&input, PadModel::TegenariaLite));
        input.start_test(PadModel::TegenariaLite);
        assert!(!input.test.as_ref().unwrap().cleared());
    }
}
