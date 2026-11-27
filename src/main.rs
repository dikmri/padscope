mod art;
mod input;
mod linux;
mod view;

use std::process::ExitCode;

fn main() -> ExitCode {
    let mut options = kargui::Options::new("PadScope — ゲームパッド診断");
    options.size = (660.0, 680.0);
    options.min_size = Some((620.0, 460.0));
    options.dark = Some(true);
    options.default_icon = false;
    match kargui::run(options, view::Dashboard::default()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("PadScope のウィンドウを開けませんでした: {error}");
            ExitCode::FAILURE
        }
    }
}
