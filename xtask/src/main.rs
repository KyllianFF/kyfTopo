//! Les tâches du dépôt : `cargo xtask architecture`, `cargo xtask images`, `cargo xtask etiquettes`, `cargo xtask icone`, `cargo xtask licences`,
//! `cargo xtask reorganiser` et `cargo xtask temoins`.

mod architecture;
mod etiquettes;
mod icone;
mod images;
mod licences;
mod reorganiser;
mod temoins;

use std::error::Error;
use std::process::ExitCode;

fn main() -> ExitCode {
    let task = std::env::args().nth(1).unwrap_or_default();
    let result: Result<(), Box<dyn Error>> = match task.as_str() {
        "architecture" => architecture::run(),
        "images" => images::run(std::env::args().nth(2)),
        "etiquettes" => etiquettes::run(std::env::args().nth(2)),
        "icone" => icone::run(),
        "licences" => licences::run(std::env::args().nth(2)),
        "reorganiser" => reorganiser::run(std::env::args().nth(2)),
        "temoins" => temoins::run(std::env::args().nth(2)),
        _ => Err(
            "tâches : architecture (règles des couches), images et etiquettes [sous-dossier] (PNG d'exemple dans artifacts/), icone (l'icône du programme, dans assets/app/), licences [--verifier] (les avis de \
             licence du programme, dans docs/), reorganiser [sous-dossier] (des réseaux inventés avant et après « Ranger \
             par rôle », dans artifacts/, et le temps du calcul), temoins <dossier de \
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
