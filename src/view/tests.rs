use kargui::test::Harness;

use super::*;

#[derive(Default)]
struct DisconnectedPanel(Panel);

impl App for DisconnectedPanel {
    fn view(&mut self, ui: &mut Ui) {
        self.0.show(ui, &mut Monitor::default(), None);
    }
}

#[test]
fn the_dashboard_uses_the_selected_locale_across_tabs() {
    let cases = [
        (
            Locale::English,
            [
                ("Input Monitor", "No gamepad found"),
                ("Analog", "Left Stick"),
                ("Event Log", "Connect a readable gamepad to record input events."),
                ("Diagnostics", "Start Test"),
            ],
        ),
        (
            Locale::Japanese,
            [
                ("入力モニター", "ゲームパッドが見つかりません"),
                ("アナログ", "左スティック"),
                ("イベントログ", "入力を読み取れるゲームパッドを接続すると、ここに記録されます。"),
                ("接続診断", "テスト開始"),
            ],
        ),
    ];
    for (locale, screens) in cases {
        let mut h = Harness::new(DisconnectedPanel::default());
        h.set_locale(locale);
        for (tab, label) in screens {
            h.click(tab);
            assert!(h.find(label).is_some(), "{locale:?}: {tab} is missing {label:?}");
        }
    }
}
