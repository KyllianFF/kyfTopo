//! Ouvre la fenêtre de kyfTopo.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use kyf_desktop::app::App;

fn main() -> eframe::Result {
    eframe::run_native(
        "kyfTopo",
        kyf_desktop::options(),
        Box::new(|context| Ok(Box::new(App::new(context)))),
    )
}
