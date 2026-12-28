//! Les tâches du dépôt : `cargo xtask architecture` et `cargo xtask images`.

mod architecture;
mod images;

use std::error::Error;
use std::process::ExitCode;

fn main() -> ExitCode {
    let task = std::env::args().nth(1).unwrap_or_default();
    let result: Result<(), Box<dyn Error>> = match task.as_str() {
        "architecture" => architecture::run(),
        "images" => images::run(),
        _ => Err("tâches : architecture (règles des couches), images (PNG d'exemple dans artifacts/)".into()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
