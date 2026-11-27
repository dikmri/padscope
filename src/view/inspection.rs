use kargui::{Align, Size, Ui};

use super::section;
use crate::art::{self, AMBER, ControllerArt, MINT, QUIET};
use crate::linux::Pad;

pub(super) fn launch(ui: &mut Ui, pad: Option<&mut Pad>) -> Option<u64> {
    let mut started = None;
    let Some(pad) = pad else {
        start_card(ui, false, "読み取り可能なゲームパッドを接続してください。");
        return None;
    };
    let input = pad.connected.as_mut().map(|c| &mut c.input);
    let ready = input
        .as_ref()
        .is_some_and(|input| input.can_test(pad.model));
    let hint = if ready {
        "好きな順番で操作してください。ボタン・十字キー・軸を一つずつ検査し、すべて通過すると PASS になります。"
    } else {
        "検査できる入力が見つかりません。接続とアクセス権を確認してください。"
    };
    if start_card(ui, ready, hint)
        && let Some(input) = input
    {
        input.start_test(pad.model);
        started = Some(pad.id);
        ui.request_frame();
    }
    started
}

fn start_card(ui: &mut Ui, ready: bool, hint: &str) -> bool {
    let mut start = false;
    ui.card(|ui| {
        ui.row(|ui| {
            section(ui, "04  /  QUALITY CONTROL", "接続テスト");
            ui.fill();
            start = ui.button("テスト開始").primary().enabled(ready).clicked();
        });
        ui.label(hint).small().weak().wrap();
    })
    .padding(16.0, 13.0)
    .gap(6.0);
    start
}

/// Returns true when the operator closes this run.
pub(super) fn station(
    ui: &mut Ui,
    mut pad: Option<&mut Pad>,
    selected: bool,
    art: &mut ControllerArt,
) -> bool {
    let input_available = |pad: &Pad| {
        pad.connected
            .as_ref()
            .is_some_and(|c| c.input.test.is_some())
    };
    let available = selected && pad.as_deref().is_some_and(input_available);
    let mut close = false;
    let mut restart = false;
    let mut jump = false;
    ui.card(|ui| {
        ui.row(|ui| {
            section(ui, "LINE 01  /  INPUT INSPECTION", "接続テスト");
            ui.fill();
            if available {
                jump = ui.button("項目一覧").clicked();
                restart = ui.button("やり直す").clicked();
            }
            close = ui.button("診断に戻る").clicked();
        });
        let test = pad.as_deref().filter(|_| available)
            .and_then(|p| p.connected.as_ref()).and_then(|c| c.input.test.as_ref());
        if let Some(test) = test {
            let (passed, total) = test.counts();
            let clear = test.cleared();
            ui.row(|ui| {
                art::dot(ui, if clear { MINT } else { AMBER });
                ui.label(if clear { "PASS  /  合格" } else { "RUN  /  検査中" }).monospace().bold().size(17.0);
                ui.fill();
                ui.label(format!("{passed:02} / {total:02}  確認済み")).monospace().bold();
            }).gap(7.0);
            ui.progress(passed as f32 / total as f32).label("入力検査の進捗");
            ui.label(if clear {
                "すべての検査項目で入力を確認しました。"
            } else {
                "ボタンと十字キーを押して離す。スティックは各方向の端まで動かして中央へ。トリガーは最後まで押して離す。"
            }).small().wrap();
        } else {
            ui.row(|ui| {
                art::dot(ui, AMBER);
                ui.label("対象の接続が変わりました。元の機器を選び直すか、診断に戻ってやり直してください。").wrap().grow();
            });
        }
    }).padding(16.0, 11.0).gap(5.0);

    if close {
        if let Some(connected) = pad.and_then(|p| p.connected.as_mut()) {
            connected.input.test = None;
        }
        return true;
    }
    if available
        && let Some(pad) = pad.as_deref_mut()
        && let Some(connected) = &mut pad.connected
    {
        let input = &mut connected.input;
        if restart {
            input.start_test(pad.model);
            ui.request_frame();
        }
        let test = input.test.as_ref().unwrap();
        ui.scroll(|ui| {
            ui.column(|ui| art.inspection(ui, pad.model, input, test.cleared())).align(Align::Center);
            ui.card(|ui| {
                ui.row(|ui| {
                    let heading = ui.heading("検査項目").size(17.0);
                    if jump {
                        heading.scroll_into_view();
                    }
                    ui.fill();
                    ui.label("CHECK MATRIX").monospace().small().weak();
                });
                ui.grid(&[Size::Fill(1.0); 4], |ui| {
                    for check in test.checks() {
                        ui.card(|ui| {
                            ui.label(check.label.as_ref()).small().bold().wrap();
                            ui.row(|ui| {
                                art::dot(ui, if check.passed() { MINT } else { QUIET });
                                ui.label(check.status()).monospace().small();
                            }).gap(4.0);
                        }).padding(7.0, 5.0).gap(3.0);
                    }
                }).gap(6.0);
                ui.label("接続中の入力方式で確認できる操作が対象です。モーターや、OS に独立して届かない本体機能は判定に含みません。").small().weak().wrap();
                ui.label("軸の基準: スティックは各端 85%・中央 ±15%、トリガーは 90% まで押して 10% 以下へ戻す。").small().weak().wrap();
            }).padding(11.0, 9.0).gap(7.0);
        }).grow().gap(10.0);
    }
    false
}
