mod art;
mod input;
mod language;
mod linux;
mod view;

use std::process::ExitCode;

use kargui::Locale;

use crate::language::LocaleText;

fn main() -> ExitCode {
    let locale = Locale::system();
    let mut options = kargui::Options::new(
        locale.text("PadScope — Gamepad Diagnostics", "PadScope — ゲームパッド診断"),
    );
    options.locale = Some(locale);
    options.size = (660.0, 680.0);
    options.min_size = Some((620.0, 460.0));
    options.dark = Some(true);
    options.default_icon = false;
    match kargui::run(options, view::Dashboard::default()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!(
                "{}: {error}",
                locale.text("Could not open the PadScope window", "PadScope のウィンドウを開けませんでした"),
            );
            ExitCode::FAILURE
        }
    }
}
