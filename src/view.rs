use std::io;
use std::path::Path;

use kargui::{Align, App, Locale, Size, Ui};

use crate::art::{self, AMBER, MINT, QUIET, VIOLET};
use crate::input::{Code, HISTORY_LIMIT, Input, PadModel};
use crate::language::LocaleText;
use crate::linux::{
    Backend, Command, Connected, Monitor, Motors, Pad, RUMBLE_MS, Rumble, Transport, Worker,
};

mod inspection;
#[cfg(test)]
mod tests;

#[derive(Default)]
pub(crate) struct Dashboard {
    worker: Option<io::Result<Worker>>,
    panel: Panel,
}

impl App for Dashboard {
    fn view(&mut self, ui: &mut Ui) {
        match self.worker.get_or_insert_with(|| Worker::start(ui.waker())) {
            Ok(worker) => {
                let action = self.panel.show(ui, &mut worker.monitor(), None);
                if let Some(action) = action {
                    worker.request(action);
                }
            }
            Err(error) => {
                self.panel.show(ui, &mut Monitor::default(), Some(error));
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Live,
    Analog,
    Events,
    Diagnose,
}

struct Panel {
    page: Page,
    selected: u64,
    deadzone: u8,
    controller: art::ControllerArt,
    test_device: Option<u64>,
}

impl Default for Panel {
    fn default() -> Self {
        Self {
            page: Page::Live,
            selected: 0,
            deadzone: 8,
            controller: art::ControllerArt::default(),
            test_device: None,
        }
    }
}

impl Panel {
    fn show(
        &mut self,
        ui: &mut Ui,
        monitor: &mut Monitor,
        startup_error: Option<&io::Error>,
    ) -> Option<Command> {
        let locale = ui.locale();
        ui.set_padding(20.0, 17.0);
        ui.set_gap(12.0);
        let error = startup_error.or(monitor.fatal.as_ref());
        header(ui, monitor, error.is_some());
        if !monitor.pads.iter().any(|p| p.id == self.selected) {
            self.selected = monitor
                .pads
                .iter()
                .find(|p| p.connected.is_some())
                .or_else(|| monitor.pads.first())
                .map_or(0, |p| p.id);
        }
        let refresh = device_bar(ui, &monitor.pads, &mut self.selected, error.is_none());
        ui.row(|ui| {
            ui.segmented(
                &mut self.page,
                &[
                    (Page::Live, locale.text("Input Monitor", "入力モニター")),
                    (Page::Analog, locale.text("Analog", "アナログ")),
                    (Page::Events, locale.text("Event Log", "イベントログ")),
                    (Page::Diagnose, locale.text("Diagnostics", "接続診断")),
                ],
            );
            ui.fill();
            ui.label("LINUX INPUT LAB").monospace().small().weak();
        });
        if let Some(error) = error.or(monitor.scan_error.as_ref()) {
            let prefix = locale.text("Device monitoring error", "デバイス監視のエラー");
            ui.label(format!("{prefix}: {error}")).wrap();
        }
        if self.page == Page::Diagnose
            && let Some(id) = self.test_device
        {
            let target = monitor.pads.iter_mut().find(|p| p.id == id);
            if inspection::station(ui, target, self.selected == id, &mut self.controller) {
                self.test_device = None;
                ui.request_frame();
            }
            return refresh.then_some(Command::Scan);
        }
        let pad = monitor.pads.iter_mut().find(|p| p.id == self.selected);
        let action = match self.page {
            Page::Live => {
                live(ui, pad.as_deref(), &mut self.controller);
                None
            }
            Page::Analog => {
                let input = pad
                    .as_deref()
                    .and_then(|p| p.connected.as_ref())
                    .map(|c| &c.input);
                ui.scroll(|ui| motion(ui, input, &mut self.deadzone)).grow();
                None
            }
            Page::Events => {
                events(ui, pad);
                None
            }
            Page::Diagnose => diagnose(
                ui,
                pad,
                monitor.found,
                monitor.removed,
                &mut self.test_device,
            ),
        };
        action.or_else(|| refresh.then_some(Command::Scan))
    }
}

fn header(ui: &mut Ui, monitor: &Monitor, failed: bool) {
    let locale = ui.locale();
    let ready = monitor
        .pads
        .iter()
        .filter(|p| p.connected.is_some())
        .count();
    let (status, color) = if failed {
        (locale.text("Monitoring stopped", "監視停止"), AMBER)
    } else if !monitor.scanned {
        (locale.text("Searching", "検出中"), QUIET)
    } else if ready != 0 {
        (locale.text("Input ready", "読み取り可能"), MINT)
    } else if !monitor.pads.is_empty() || monitor.scan_error.is_some() {
        (locale.text("Check diagnostics", "接続診断を確認"), AMBER)
    } else {
        (locale.text("Waiting for a gamepad", "接続待ち"), QUIET)
    };
    ui.row(|ui| {
        art::brand(ui);
        ui.column(|ui| {
            ui.heading("PadScope").size(32.0);
            ui.label(locale.text("Linux gamepad diagnostics", "Linux ゲームパッド診断")).size(13.0).weak();
        })
        .gap(0.0);
        ui.fill();
        ui.card(|ui| {
            ui.row(|ui| {
                art::dot(ui, color);
                ui.column(|ui| {
                    ui.label(status).bold();
                    let found = monitor.pads.len();
                    ui.label(if locale == Locale::Japanese {
                        format!("読み取り {ready} 台  /  検出 {found} 台")
                    } else {
                        format!("{ready} readable  /  {found} detected")
                    }).small().weak();
                })
                .gap(1.0);
            })
            .gap(9.0);
        })
        .padding(13.0, 7.0);
    })
    .gap(12.0);
}

fn device_bar(ui: &mut Ui, pads: &[Pad], selected: &mut u64, can_refresh: bool) -> bool {
    let locale = ui.locale();
    let mut refresh = false;
    ui.card(|ui| {
        ui.row(|ui| {
            ui.label("DEVICE").monospace().small().weak();
            if let [pad] = pads {
                let name = pad.display_name().unwrap_or(locale.text("Unknown gamepad", "名称不明のゲームパッド"));
                ui.label(name).size(17.0).bold().grow();
            } else if pads.is_empty() {
                ui.label(locale.text("No gamepad found", "ゲームパッドが見つかりません")).size(16.0).grow();
            } else {
                let choices: Vec<_> = pads
                    .iter()
                    .map(|pad| (pad.id, pad.choice.as_str()))
                    .collect();
                if ui
                    .dropdown(selected, &choices)
                    .label(locale.text("Select a gamepad", "ゲームパッドを選択"))
                    .grow()
                    .changed()
                {
                    ui.request_frame();
                }
            }
            if let Some(pad) = pads.iter().find(|p| p.id == *selected) {
                ui.label(transport_name(pad.transport, locale)).weak().small();
                ui.row(|ui| {
                    let backend = pad.connected.as_ref().map(Connected::backend);
                    art::dot(
                        ui,
                        match backend {
                            Some(Backend::Evdev) => MINT,
                            Some(Backend::Joydev) => AMBER,
                            None => QUIET,
                        },
                    );
                    ui.label(backend.map_or(locale.text("Not readable", "読み取り不可"), Backend::name))
                        .monospace()
                        .small();
                })
                .gap(4.0);
            }
            refresh = ui.button(locale.text("Rescan", "再検出")).enabled(can_refresh).clicked();
        })
        .gap(14.0);
    })
    .padding(14.0, 9.0);
    refresh
}

fn transport_name(transport: Transport, locale: Locale) -> &'static str {
    match transport {
        Transport::Usb => "USB",
        Transport::Bluetooth => "Bluetooth",
        Transport::Virtual => locale.text("Virtual device", "仮想デバイス"),
        Transport::I2c => "I²C",
        Transport::Unknown => locale.text("Unknown", "不明"),
    }
}

fn section(ui: &mut Ui, index: &str, title: &str) {
    ui.column(|ui| {
        ui.label(index).monospace().size(11.0).weak();
        ui.heading(title).size(19.0);
    })
    .gap(2.0);
}

fn live(ui: &mut Ui, pad: Option<&Pad>, controller: &mut art::ControllerArt) {
    let locale = ui.locale();
    let input = pad.and_then(|p| p.connected.as_ref()).map(|c| &c.input);
    let model = pad.map_or(PadModel::Generic, |p| p.model);
    ui.scroll(|ui| {
        ui.card(|ui| {
            ui.row(|ui| {
                section(ui, "01  /  INPUT MAP", locale.text("Controller", "コントローラー"));
                ui.fill();
                let received = input.is_some_and(|p| p.received != 0);
                art::dot(ui, if received { MINT } else { QUIET });
                ui.label(if received {
                    locale.text("Input received", "入力を受信済み")
                } else {
                    locale.text("Waiting for input", "操作待ち")
                })
                .small();
            })
            .gap(6.0);
            ui.column(|ui| controller.show(ui, model, input))
                .align(Align::Center);
            let hint = match (pad, input) {
                (_, Some(_)) if model == PadModel::TegenariaLite => locale.text(
                    "Standard front layout. M, CAPTURE, and the rear buttons are not shown as separate inputs.",
                    "標準配列の前面。M・CAPTURE・背面ボタンの押下は個別には表示しません。",
                ),
                (_, Some(_)) => locale.text(
                    "Buttons light up when pressed. N/E/S/W mark the face-button positions.",
                    "ボタンを押すと点灯します。N/E/S/W はフェイスボタンの位置です。",
                ),
                (Some(_), None) => locale.text(
                    "Check this device's read permissions in the Diagnostics tab.",
                    "接続診断タブで、このデバイスの読み取り権限を確認してください。",
                ),
                (None, None) => locale.text(
                    "Connect a gamepad over USB or Bluetooth to see its input here.",
                    "USB または Bluetooth で接続すると、ここで入力を確認できます。",
                ),
            };
            ui.label(hint).small().weak().wrap();
            ui.separator();
            ui.grid(&[Size::Fill(1.0); 3], |ui| {
                let received = input.map_or_else(|| "—".into(), |p| p.received.to_string());
                let buttons = input.map_or_else(
                    || "—".into(),
                    |p| {
                        format!(
                            "{} / {}",
                            p.buttons.iter().filter(|b| b.tested).count(),
                            p.buttons.len()
                        )
                    },
                );
                let axes = input.map_or_else(
                    || "—".into(),
                    |p| {
                        format!(
                            "{} / {}",
                            p.axes.iter().filter(|a| a.tested).count(),
                            p.axes.len()
                        )
                    },
                );
                stat(ui, locale.text("Events received", "受信イベント"), received);
                stat(ui, locale.text("Buttons checked", "反応を確認したボタン"), buttons);
                stat(ui, locale.text("Axes checked", "動きを確認した軸"), axes);
            })
            .gap(14.0);
        })
        .padding(14.0, 12.0)
        .gap(8.0);
    })
    .grow();
}

fn stat(ui: &mut Ui, label: &str, value: String) {
    ui.column(|ui| {
        ui.label(label).small().weak();
        ui.label(value).monospace().size(20.0).bold();
    })
    .gap(1.0);
}

fn motion(ui: &mut Ui, input: Option<&Input>, deadzone: &mut u8) {
    let locale = ui.locale();
    ui.card(|ui| {
        section(ui, "02  /  ANALOG SIGNALS", locale.text("Sticks & Triggers", "スティック・トリガー"));
        let left = input.and_then(|s| s.stick(false));
        let right = input.and_then(|s| s.stick(true));
        let zone = f32::from(*deadzone) / 100.0;
        ui.row(|ui| {
            stick(ui, locale.text("Left Stick", "左スティック"), left, zone, MINT);
            stick(ui, locale.text("Right Stick", "右スティック"), right, zone, VIOLET);
        })
        .gap(10.0);
        ui.separator();
        ui.row(|ui| {
            ui.label(locale.text("Deadzone (display only)", "デッドゾーン（表示のみ）")).small().weak();
            ui.fill();
            ui.label(format!("{deadzone}%")).monospace().small();
        });
        if ui
            .slider(deadzone, 0..=30)
            .width(Size::Fill(1.0))
            .label(locale.text("Display deadzone (%)", "表示用のデッドゾーン %"))
            .changed()
        {
            ui.request_frame();
        }
        ui.separator();
        trigger(ui, "L2", input.and_then(|s| s.trigger(false)), MINT);
        trigger(ui, "R2", input.and_then(|s| s.trigger(true)), VIOLET);
    })
    .padding(16.0, 13.0)
    .gap(9.0);
}

fn stick(ui: &mut Ui, label: &str, value: Option<(f32, f32)>, deadzone: f32, color: u32) {
    ui.column(|ui| {
        ui.row(|ui| {
            art::dot(ui, if value.is_some() { color } else { QUIET });
            ui.label(label).small().bold();
        })
        .gap(4.0);
        art::plot(ui, value, deadzone, color, label);
        if let Some((x, y)) = value {
            ui.label(format!("X {x:+.2}  Y {y:+.2}"))
                .monospace()
                .size(11.0);
        } else {
            ui.label("—").weak().size(11.0);
        }
    })
    .align(Align::Center)
    .grow()
    .gap(6.0);
}

fn trigger(ui: &mut Ui, label: &str, value: Option<f32>, color: u32) {
    ui.row(|ui| {
        ui.label(label)
            .monospace()
            .small()
            .bold()
            .width(Size::Fixed(24.0));
        art::meter(ui, value.unwrap_or_default(), color, 412.0, label);
        ui.label(value.map_or_else(|| "—".into(), |v| format!("{:.0}%", v * 100.0)))
            .monospace()
            .size(12.0)
            .right()
            .grow();
    })
    .gap(8.0);
}

fn events(ui: &mut Ui, pad: Option<&mut Pad>) {
    let locale = ui.locale();
    let input = pad.and_then(|p| p.connected.as_mut().map(|c| (p.id, &mut c.input)));
    let mut input = input;
    ui.card(|ui| {
        ui.row(|ui| {
            section(ui, "03  /  EVENT STREAM", locale.text("Event Log", "イベントログ"));
            ui.fill();
            let can_clear = input.as_ref().is_some_and(|(_, p)| !p.history.is_empty());
            if ui.button(locale.text("Clear Log", "ログを消去")).enabled(can_clear).clicked()
                && let Some((_, p)) = &mut input
            {
                p.history.clear();
            }
        });
        let hint = if locale == Locale::Japanese {
            format!("直近 {HISTORY_LIMIT} 件を新しい順に表示。時刻は今回の読み取り開始からの経過秒です。")
        } else {
            format!("Latest {HISTORY_LIMIT} events, newest first. Times are seconds since input monitoring began.")
        };
        ui.label(hint).small().weak().wrap();
        let Some((id, input)) = input else {
            ui.separator();
            ui.label(locale.text(
                "Connect a readable gamepad to record input events.",
                "入力を読み取れるゲームパッドを接続すると、ここに記録されます。",
            )).weak().wrap();
            return;
        };
        ui.row(|ui| {
            ui.label(locale.text("Elapsed (s)", "経過 (秒)"))
                .weak()
                .small()
                .width(Size::Fixed(104.0));
            ui.label(locale.text("Linux Input Code", "Linux 入力コード")).weak().small().grow();
            ui.label(locale.text("Type", "種類")).weak().small().width(Size::Fixed(108.0));
            ui.label(locale.text("Value", "値"))
                .weak()
                .small()
                .right()
                .width(Size::Fixed(84.0));
        })
        .padding(8.0, 0.0);
        ui.separator();
        if input.history.is_empty() {
            ui.label(locale.text(
                "No events yet. Press a button or move a stick or trigger.",
                "まだ記録がありません。ボタンを押すか、スティックやトリガーを動かしてください。",
            )).weak().wrap();
        } else {
            let history = &input.history;
            let report = |i| &history[history.len() - 1 - i];
            ui.keyed(id, |ui| {
                ui.list(history.len(), 30.0).grow().show_keyed(
                    |i| report(i).sequence,
                    |ui, i| {
                        let event = report(i);
                        ui.label(format!(
                            "{}.{:03}",
                            event.elapsed.as_secs(),
                            event.elapsed.subsec_millis()
                        ))
                        .monospace()
                        .width(Size::Fixed(104.0));
                        ui.label(event.code.to_string()).monospace().grow();
                        ui.label(match (event.code, event.value) {
                            (Code::Button(_), 0) => locale.text("Released", "離す"),
                            (Code::Button(_), 2) => locale.text("Repeat", "リピート"),
                            (Code::Button(_), _) => locale.text("Pressed", "押す"),
                            (Code::Axis(_), _) => locale.text("Axis", "軸"),
                        })
                        .width(Size::Fixed(108.0));
                        ui.label(event.value.to_string())
                            .monospace()
                            .right()
                            .width(Size::Fixed(84.0));
                    },
                );
            });
        }
    })
    .padding(16.0, 13.0)
    .gap(10.0)
    .grow();
}

fn diagnose(
    ui: &mut Ui,
    mut pad: Option<&mut Pad>,
    found: u64,
    removed: u64,
    test_device: &mut Option<u64>,
) -> Option<Command> {
    let mut command = None;
    ui.scroll(|ui| {
        *test_device = inspection::launch(ui, pad.as_deref_mut());
        command = tools(ui, pad.as_deref_mut());
        device_details(ui, pad.as_deref(), found, removed);
        if let Some(input) = pad
            .as_deref()
            .and_then(|p| p.connected.as_ref())
            .map(|c| &c.input)
        {
            if !input.axes.is_empty() {
                axis_details(ui, input);
            }
            if !input.buttons.is_empty() {
                button_details(ui, input);
            }
        }
    })
    .grow()
    .gap(12.0);
    command
}

fn device_details(ui: &mut Ui, pad: Option<&Pad>, found: u64, removed: u64) {
    let locale = ui.locale();
    let unknown = locale.text("Unknown", "不明");
    ui.card(|ui| {
        section(ui, "06  /  DEVICE HEALTH", locale.text("Device & Permissions", "接続とアクセス権"));
        let counts = if locale == Locale::Japanese {
            format!("{found} 回  /  {removed} 回")
        } else {
            format!("{found} / {removed}")
        };
        fact(ui, locale.text("Detected / Removed", "起動後の検出 / 切断"), counts);
        let Some(pad) = pad else {
            ui.separator();
            ui.label(locale.text(
                "Plug in a gamepad over USB or pair it in your desktop's Bluetooth settings. Reconnection is detected automatically.",
                "ゲームパッドを USB でつなぐか、デスクトップの Bluetooth 設定で接続してください。再接続は自動検出されます。",
            )).wrap();
            return;
        };
        fact(ui, locale.text("Device Name", "デバイス名"), pad.name.as_deref().unwrap_or(unknown));
        fact(ui, locale.text("Connection", "接続方式"), transport_name(pad.transport, locale));
        fact(ui, locale.text("Linux Driver", "Linux ドライバー"), pad.driver.as_deref().unwrap_or(unknown));
        let device_id = pad.vid_pid.map_or_else(
            || unknown.into(), |(v, p)| format!("{v:04x}:{p:04x}"),
        );
        fact(ui, locale.text("Vendor : Product ID", "ベンダー : 製品 ID"), device_id);
        fact(ui, locale.text("evdev Node", "evdev ノード"), path_name(pad.nodes.event.as_deref(), locale));
        fact(ui, locale.text("joydev Node", "joydev ノード"), path_name(pad.nodes.joystick.as_deref(), locale));
        let backend = pad.connected.as_ref().map(Connected::backend);
        fact(
            ui,
            locale.text("Input Backend", "使用中の入力方式"),
            backend.map_or(locale.text("Not readable", "読み取り不可"), Backend::name),
        );
        if let Some(error) = &pad.event_error {
            issue(ui, "evdev", error);
        }
        if let Some(error) = &pad.joystick_error {
            issue(ui, "joydev", error);
        }
        if let Some(error) = &pad.read_error {
            issue(ui, locale.text("Input", "入力"), error);
        }
        if backend == Some(Backend::Joydev) {
            ui.label(locale.text(
                "joydev is active. Linux has already calibrated the axis values. Rumble testing requires evdev.",
                "joydev で入力を確認中です。軸の値は Linux 側で補正済みで、振動テストには evdev が必要です。",
            )).small().wrap();
        }
        if [&pad.event_error, &pad.joystick_error].into_iter().flatten().any(|e| e.kind() == io::ErrorKind::PermissionDenied) {
            ui.label(locale.text(
                "To use evdev, check your distro's udev rules or session ACLs so the desktop user can open this device's input node.",
                "evdev を使うには、この機器の入力ノードを現在のデスクトップユーザーが開けるよう、ディストリビューションの udev 設定やセッション ACL を確認してください。",
            )).small().weak().wrap();
        }
        if removed != 0 {
            ui.label(locale.text(
                "If the device keeps disconnecting, try another USB port or a data-capable cable.",
                "切断が繰り返されるときは、別の USB ポートやデータ通信対応ケーブルを試してください。",
            )).small().weak().wrap();
        }
    }).padding(16.0, 13.0).gap(8.0);
}

fn path_name(path: Option<&Path>, locale: Locale) -> &str {
    path.and_then(Path::to_str).unwrap_or(locale.text("None", "なし"))
}

fn fact(ui: &mut Ui, key: &str, value: impl Into<String>) {
    ui.row(|ui| {
        ui.label(key).small().weak().width(Size::Fixed(154.0));
        ui.label(value).wrap().grow();
    })
    .gap(10.0);
}

fn issue(ui: &mut Ui, source: &str, error: &io::Error) {
    let locale = ui.locale();
    let message = if error.kind() == io::ErrorKind::PermissionDenied {
        locale.text("Permission denied", "アクセス権がありません")
    } else {
        locale.text("Read error", "読み取りエラー")
    };
    ui.row(|ui| {
        art::dot(ui, AMBER);
        ui.label(format!("{source}: {message} ({error})"))
            .small()
            .wrap()
            .grow();
    })
    .gap(6.0);
}

fn tools(ui: &mut Ui, pad: Option<&mut Pad>) -> Option<Command> {
    let locale = ui.locale();
    let mut command = None;
    let id = pad.as_ref().map(|p| p.id);
    let model = pad.as_ref().map_or(PadModel::Generic, |p| p.model);
    let xpad = pad
        .as_ref()
        .is_some_and(|p| p.driver.as_deref() == Some("xpad"));
    let mut connected = pad.and_then(|p| p.connected.as_mut());
    ui.card(|ui| {
        section(ui, "05  /  FORCE FEEDBACK", locale.text("Rumble Test", "振動テスト"));
        let rumble = connected.as_ref().map(|c| c.rumble);
        let (status, detail) = match rumble {
            Some(Rumble::Ready) => (
                locale.text("Ready to test", "テスト可能"),
                locale.text(
                    "Send a short pulse to the selected motor using Linux FF_RUMBLE.",
                    "Linux の FF_RUMBLE を使い、指定したモーターへ短いパルスを送ります。",
                ),
            ),
            Some(Rumble::ReadOnly) => (
                locale.text("Write access required", "書き込み権限が必要"),
                locale.text(
                    "This device's evdev node is not writable. Check udev or session permissions, then select Rescan.",
                    "このデバイスの evdev ノードに書き込めません。udev やセッションのアクセス権を確認し、「再検出」を押してください。",
                ),
            ),
            Some(Rumble::Unsupported) if model == PadModel::TegenariaLite && !xpad => (
                locale.text("Rumble is unavailable in this mode", "現在のモードでは振動を送れません"),
                locale.text(
                    "This mode does not expose FF_RUMBLE. Hold HOME and X (the left face button) for 2 seconds to switch to Xbox mode; the indicator turns green.",
                    "本体にモーターはありますが、現在の接続は FF_RUMBLE を公開していません。HOME と X（左側のフェイスボタン）を同時に2秒長押しし、緑に点灯する Xbox モードへ切り替えてください。",
                ),
            ),
            Some(Rumble::Unsupported) if xpad => (
                locale.text("xpad does not expose rumble", "xpad が振動を公開していません"),
                locale.text(
                    "Xbox mode is active. Check whether CONFIG_JOYSTICK_XPAD_FF is enabled in your Linux kernel.",
                    "Xbox モードは認識されています。Linux カーネルで CONFIG_JOYSTICK_XPAD_FF が有効か確認してください。",
                ),
            ),
            Some(Rumble::Unsupported) => (
                locale.text("Rumble unavailable", "振動を利用できません"),
                locale.text(
                    "The current Linux driver does not expose FF_RUMBLE.",
                    "現在の Linux ドライバーが FF_RUMBLE を公開していません。",
                ),
            ),
            Some(Rumble::Legacy) => (
                locale.text("joydev is input only", "joydev は入力専用です"),
                locale.text(
                    "Rumble needs a writable evdev node. Check Device & Permissions below.",
                    "振動テストには書き込み可能な evdev ノードが必要です。下の接続とアクセス権を確認してください。",
                ),
            ),
            None => (
                locale.text("No gamepad available for rumble", "振動テスト未接続"),
                locale.text("Connect a readable gamepad.", "読み取り可能なデバイスを接続してください。"),
            ),
        };
        let ready = rumble == Some(Rumble::Ready);
        ui.row(|ui| {
            art::dot(ui, if ready { MINT } else { AMBER });
            ui.label(status).bold();
        }).gap(6.0);
        ui.label(detail).small().wrap();
        if rumble == Some(Rumble::Unsupported) && model == PadModel::TegenariaLite && !xpad {
            ui.label(locale.text(
                "Reconnection is detected automatically. Wait until the test is ready.",
                "再接続は自動検出されます。「テスト可能」に変わってから試してください。",
            )).small().weak().wrap();
        }
        ui.row(|ui| {
            for motors in Motors::ALL {
                let mut button = ui.button(motor_label(motors, locale)).enabled(ready);
                if motors == Motors::Both { button = button.primary(); }
                if button.clicked() && let Some(id) = id {
                    command = Some(Command::Rumble(id, motors));
                }
            }
        }).gap(8.0);
        if let Some((motors, feedback)) = connected.as_ref().and_then(|c| c.feedback.as_ref()) {
            let motor = motor_label(*motors, locale);
            let message = match (locale, feedback) {
                (Locale::Japanese, Ok(())) => format!("{motor}: {RUMBLE_MS} ms の振動を要求しました。手元で確認してください。"),
                (Locale::Japanese, Err(error)) => format!("{motor}: 振動の要求に失敗しました ({error})。"),
                (_, Ok(())) => format!("{motor}: requested {RUMBLE_MS} ms of rumble. Check the controller."),
                (_, Err(error)) => format!("{motor}: could not start rumble ({error})."),
            };
            ui.label(message).small().wrap();
        }
        ui.separator();
        ui.label(locale.text(
            "Circle the sticks, then release them. Check their ranges and resting values below.",
            "スティックを一周させた後に手を離すと、下の表で値の範囲と中心を確認できます。",
        )).small().weak().wrap();
        if ui
            .button(locale.text("Reset Observations", "観測をリセット"))
            .enabled(connected.is_some())
            .clicked()
            && let Some(c) = &mut connected
        {
            c.input.reset_observations();
            ui.request_frame();
        }
        ui.label(locale.text(
            "System calibration and deadzone settings are not changed.",
            "システムの補正・デッドゾーン設定は変更しません。",
        )).small().weak().wrap();
    })
    .padding(16.0, 13.0)
    .gap(9.0);
    command
}

fn motor_label(motors: Motors, locale: Locale) -> &'static str {
    match motors {
        Motors::Both => locale.text("Both Motors", "両方"),
        Motors::Strong => locale.text("Strong Motor", "強モーター"),
        Motors::Weak => locale.text("Weak Motor", "弱モーター"),
    }
}

fn axis_details(ui: &mut Ui, input: &Input) {
    let locale = ui.locale();
    let columns = [
        Size::Fill(1.0),
        Size::Fixed(64.0),
        Size::Fixed(115.0),
        Size::Fixed(115.0),
        Size::Fixed(60.0),
    ];
    ui.card(|ui| {
        section(ui, "07  /  AXIS RANGE", locale.text("Axis Values & Range", "軸の値と観測範囲"));
        ui.grid(&columns, |ui| {
            for label in [
                locale.text("Linux Input Code", "Linux 入力コード"),
                locale.text("Current", "現在値"),
                locale.text("Reported Range", "報告範囲"),
                locale.text("Observed Range", "観測範囲"),
                locale.text("Status", "反応"),
            ] {
                ui.label(label).small().weak();
            }
            for axis in &input.axes {
                ui.label(format!("{:?}", axis.code)).monospace();
                ui.label(axis.value.map_or_else(|| "—".into(), |v| v.to_string()))
                    .monospace();
                ui.label(format!("{} … {}", axis.min, axis.max))
                    .monospace()
                    .small();
                ui.label(
                    axis.observed
                        .map_or_else(|| "—".into(), |(lo, hi)| format!("{lo} … {hi}")),
                )
                .monospace()
                .small();
                ui.label(if axis.tested {
                    locale.text("Checked", "確認済み")
                } else {
                    locale.text("Pending", "未確認")
                })
                .small();
            }
        })
        .gap(8.0);
    })
    .padding(16.0, 13.0)
    .gap(10.0);
}

fn button_details(ui: &mut Ui, input: &Input) {
    let locale = ui.locale();
    ui.card(|ui| {
        section(ui, "08  /  BUTTON CHECK", locale.text("Button Status", "ボタンの確認状況"));
        ui.grid(&[Size::Fill(1.0); 2], |ui| {
            for button in &input.buttons {
                ui.row(|ui| {
                    art::dot(
                        ui,
                        if button.down {
                            MINT
                        } else if button.tested {
                            VIOLET
                        } else {
                            QUIET
                        },
                    );
                    ui.label(format!("{:?}", button.code)).monospace().small();
                    ui.fill();
                    ui.label(if button.down {
                        locale.text("Pressed", "押下")
                    } else if button.tested {
                        locale.text("Checked", "確認済み")
                    } else {
                        locale.text("Pending", "未確認")
                    })
                    .small();
                })
                .gap(5.0);
            }
        })
        .gap(10.0);
    })
    .padding(16.0, 13.0)
    .gap(10.0);
}
