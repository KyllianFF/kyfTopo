//! Les images des étiquettes, à plusieurs zooms, dans `artifacts/`. Aucune fenêtre.

use crate::images::root;
use kyf_app::samples::{self, Template};
use kyf_app::session::Session;
use kyf_model::Document;
use kyf_scene::theme::Theme;
use kyf_scene::{Point, View};
use std::error::Error;
use std::path::Path;

const SIZE: (u32, u32) = (1600, 1000);

/// Écrit les images dans ce sous-dossier de `artifacts`.
pub fn run(folder: Option<String>) -> Result<(), Box<dyn Error>> {
    let folder = root()
        .join("artifacts")
        .join(folder.unwrap_or_else(|| "etiquettes".to_owned()));
    std::fs::create_dir_all(&folder)?;
    let siege = samples::siege()?;
    let rack = samples::template(Template::DataCenter)?;
    let large = samples::generated(500)?;
    let zooms = [0.4, 0.6, 0.9, 2.0];
    write(&folder, "siege", &siege, None, &zooms)?;
    write(&folder, "datacenter", &rack, None, &zooms)?;
    let near = large
        .devices()
        .iter()
        .find(|device| device.name.starts_with("DIST"));
    let near = near.map(|device| Point::new(device.position.x, device.position.y));
    write(&folder, "500", &large, near, &zooms)?;
    let bundles = samples::bundles()?;
    for (name, x, y) in [
        ("agregat", 0.0, 165.0),
        ("agregat-couche", 220.0, 470.0),
        ("paralleles-un-reglage", 360.0, 165.0),
        ("paralleles-un-reglage-couche", 900.0, 470.0),
        ("paralleles-trois-reglages", 720.0, 165.0),
        ("paralleles-trois-reglages-couche", 190.0, 640.0),
        ("trunk-long", 900.0, 640.0),
    ] {
        write(&folder, name, &bundles, Some(Point::new(x, y)), &[2.0])?;
    }
    write(&folder, "faisceaux", &bundles, None, &[0.6, 1.0])?;
    // Chaque câble écrit ses propres ports, même parmi des câbles parallèles.
    let mut links = bundles.links().to_vec();
    for link in &mut links {
        link.shows_ports = Some(true);
    }
    let own = Document::new(bundles.title(), bundles.devices().to_vec(), links)?
        .with_cabling(bundles.cabling())
        .with_labels(bundles.labels());
    for (name, x) in [
        ("paralleles-ports-propres", 360.0),
        ("paralleles-trois-reglages-ports-propres", 720.0),
    ] {
        write(&folder, name, &own, Some(Point::new(x, 165.0)), &[1.0, 2.0])?;
    }
    Ok(())
}

/// Un document à chaque zoom, dans les deux thèmes, centré sur `center` ou sur lui-même.
fn write(
    folder: &Path,
    name: &str,
    document: &Document,
    center: Option<Point>,
    zooms: &[f64],
) -> Result<(), Box<dyn Error>> {
    let session = Session::new(document.clone());
    let bounds = session.scene().bounds().ok_or("un exemple est vide")?;
    let center = center.unwrap_or(bounds.center());
    for zoom in zooms.iter().copied() {
        let half = |pixels: u32| f64::from(pixels) / 2.0 / zoom;
        let view = View {
            zoom,
            origin: Point::new(center.x - half(SIZE.0), center.y - half(SIZE.1)),
        };
        for (suffix, theme) in [("clair", Theme::Light), ("fonce", Theme::Dark)] {
            let path = folder.join(format!("{name}-{:.0}-{suffix}.png", zoom * 100.0));
            std::fs::write(&path, kyf_render::to_png(session.scene(), &view, SIZE, theme)?)?;
            println!("{}", path.display());
        }
    }
    Ok(())
}
