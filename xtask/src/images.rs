//! Les PNG d'exemple, et le temps qu'ils prennent. Aucune fenêtre : tout passe par `kyf_render`.

use kyf_app::samples;
use kyf_app::session::{Insets, Session};
use kyf_model::Document;
use kyf_scene::theme::Theme;
use std::error::Error;
use std::hint::black_box;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const SIZE: (u32, u32) = (1920, 1200);
const REPEATS: usize = 9;

/// La racine du dépôt.
pub fn root() -> PathBuf {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    here.parent().unwrap_or(here).to_path_buf()
}

/// Écrit chaque exemple en clair et en foncé, vu en entier.
pub fn run() -> Result<(), Box<dyn Error>> {
    let folder = root().join("artifacts");
    std::fs::create_dir_all(&folder)?;
    if cfg!(debug_assertions) {
        println!("Temps sans valeur : ajouter --release (cargo run --release -p xtask -- images).");
    }
    let mut examples: Vec<(String, Document)> = vec![("siege".to_owned(), samples::siege()?)];
    for count in [50, 500, 2_000] {
        examples.push((count.to_string(), samples::generated(count)?));
    }
    for (name, document) in examples {
        let (devices, links) = (document.devices().len(), document.links().len());
        let (_, scene_time) = median(|| Ok(black_box(kyf_layout::build_scene(&document))))?;
        let mut session = Session::new(document);
        session.resize(f64::from(SIZE.0), f64::from(SIZE.1));
        session.fit(Insets {
            side: 24.0,
            top: 24.0,
            bottom: 24.0,
        });
        for (suffix, theme) in [("clair", Theme::Light), ("fonce", Theme::Dark)] {
            let (png, png_time) =
                median(|| Ok(kyf_render::to_png(session.scene(), &session.view(), SIZE, theme)?))?;
            let path = folder.join(format!("{name}-{suffix}.png"));
            std::fs::write(&path, png)?;
            println!(
                "{} : {devices} équipements, {links} câbles, zoom {:.0} %, scène {:.3} ms, PNG {:.0} ms",
                path.display(),
                session.view().zoom * 100.0,
                scene_time.as_secs_f64() * 1e3,
                png_time.as_secs_f64() * 1e3
            );
        }
    }
    Ok(())
}

/// Le dernier résultat, et la durée médiane de [`REPEATS`] passages.
fn median<T>(mut work: impl FnMut() -> Result<T, Box<dyn Error>>) -> Result<(T, Duration), Box<dyn Error>> {
    let mut durations = Vec::with_capacity(REPEATS);
    loop {
        let start = Instant::now();
        let result = work()?;
        durations.push(start.elapsed());
        if durations.len() == REPEATS {
            durations.sort_unstable();
            return Ok((result, durations[REPEATS / 2]));
        }
    }
}
