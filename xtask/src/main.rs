//! Les tâches du dépôt : `cargo xtask architecture`, `cargo xtask images`, `cargo xtask etiquettes`, `cargo xtask icone`, `cargo xtask licences`, `cargo xtask paquet` et `cargo xtask temoins`.

mod architecture;
mod etiquettes;
mod icone;
mod images;
mod licences;
mod paquet;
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
        "paquet" => paquet::run(),
        "temoins" => temoins::run(std::env::args().nth(2)),
        _ => Err(
            "tâches : architecture (règles des couches), images et etiquettes [sous-dossier] (PNG d'exemple dans artifacts/), icone (l'icône du programme, dans assets/app/), licences [--verifier] (les avis de \
             licence du programme, dans docs/), paquet (l'installateur, prêt à donner, dans <cible>/paquet/), temoins <dossier de \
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
