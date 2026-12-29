//! Les tâches du dépôt : `cargo xtask architecture`, `cargo xtask images` et `cargo xtask temoins`.

mod architecture;
mod images;
mod temoins;

use std::error::Error;
use std::process::ExitCode;

fn main() -> ExitCode {
    let task = std::env::args().nth(1).unwrap_or_default();
    let result: Result<(), Box<dyn Error>> = match task.as_str() {
        "architecture" => architecture::run(),
        "images" => images::run(std::env::args().nth(2)),
        "temoins" => temoins::run(std::env::args().nth(2)),
        _ => Err(
            "tâches : architecture (règles des couches), images [sous-dossier] (PNG d'exemple dans artifacts/), temoins <dossier de \
             kyfRev> (ce que kyfRev calcule, dans testdata/temoins/)"
                .into(),
        ),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
