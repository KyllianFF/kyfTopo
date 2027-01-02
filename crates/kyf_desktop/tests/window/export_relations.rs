//! Les relations dans « Exporter » : ce que l'écran cache se dit, et se montre si l'on veut.

use super::*;
use crate::relations::{many, put_at};
use kyf_app::model::{Device, Document, Position, Relation, RelationKind};
use kyf_app::session::relations::Relations;

const SHOW: &str = "Les montrer";
const WITHOUT: &str = "Exporter sans elles";

fn says(window: &Window, text: &str) -> bool {
    window.query_all_by_label_contains(text).next().is_some()
}

/// Soixante-quatre relations, que l'écran ne montre pas : un clic les met dans le fichier, et l'écran reste comme il est.
#[test]
fn les_relations_cachees_se_montrent_dans_le_fichier() {
    for size in [[1280.0, 800.0], [470.0, 540.0]] {
        let mut bench = siege(builder(Theme::Light, size, 1.0));
        put_at(&mut bench.window, many());
        begin(&mut bench);
        for (card, line) in [(DRAWIO, "draw.io"), (SVG, "Image SVG")] {
            if has(&bench.window, card) {
                press(&mut bench, card);
                ready(&mut bench);
            } else if line == "draw.io" {
                choose(&mut bench, card, line);
            } else {
                continue;
            }
            if line == "draw.io" {
                assert!(says(&bench.window, "64 relations ne se voient pas."), "{size:?}");
                press(&mut bench, SHOW);
                ready(&mut bench);
            }
            assert!(!says(&bench.window, "ne se voient pas"), "{size:?} {card}");
            assert!(!has(&bench.window, SHOW), "{size:?} {card}");
        }
        assert_eq!(bench.window.state().session().relations(), Relations::Chosen);
    }
}

/// Quatre cents équipements et huit mille relations, que l'écran cache.
fn crowd() -> Document {
    let id = |rank: usize| ObjectId::new(format!("d{rank}"));
    let devices = (0..400_usize).map(|rank| {
        let at = Position {
            x: (rank % 20) as f64 * 160.0,
            y: (rank / 20) as f64 * 150.0,
        };
        Device::new(id(rank), "serveur", format!("SRV-{rank}"), at)
    });
    let all = (0..8_000_usize).map(|rank| {
        let own = ObjectId::new(format!("r{rank}"));
        let to = (rank + 1 + rank / 400) % 400;
        Relation::new(own, RelationKind::Dependency, id(rank % 400), id(to))
    });
    let document = Document::new("", devices.collect(), Vec::new()).unwrap();
    document.with_relations(all.collect()).unwrap()
}

/// Visio ne tient pas autant de relations : il le dit avant que l'on choisisse un fichier, et s'écrit sans elles.
#[test]
fn trop_de_relations_pour_visio_se_disent_avant_d_exporter() {
    let mut bench = bench();
    put_at(&mut bench.window, crowd());
    bench
        .window
        .state_mut()
        .session_mut()
        .show_relations(Relations::Hidden);
    begin(&mut bench);
    press(&mut bench, VISIO);
    ready(&mut bench);
    press(&mut bench, SHOW);
    bench.until("le refus", |window| has(window, WITHOUT));
    assert!(says(
        &bench.window,
        "8\u{202f}000 relations rendent ce dessin trop gros pour Visio."
    ));
    assert!(!is_ready(&bench.window));
    press(&mut bench, WITHOUT);
    ready(&mut bench);
    assert!(says(&bench.window, "ne se voient pas."));
}

/// Un titre qui annonce des changements en a au moins un dessous.
#[test]
fn rien_ne_change_et_rien_ne_l_annonce() {
    let mut bench = bench();
    put_at(&mut bench.window, crowd());
    bench
        .window
        .state_mut()
        .session_mut()
        .show_relations(Relations::Hidden);
    begin(&mut bench);
    choose(&mut bench, VISIO, "Visio (.vsdx)");
    assert!(has(&bench.window, SHOW));
    assert!(!has(&bench.window, texts::change(Format::Visio)));
}

#[cfg(windows)]
mod images {
    use super::*;
    use std::path::PathBuf;
    use std::sync::PoisonError;

    #[test]
    #[ignore = "ne contrôle rien : à lancer avec --ignored pour regarder les images"]
    fn ecrire_les_avis_sur_les_relations() {
        let folder = std::env::var_os("KYFTOPO_CAPTURES").map(PathBuf::from).unwrap();
        let _turn = crate::images::TURN.lock().unwrap_or_else(PoisonError::into_inner);
        std::fs::create_dir_all(&folder).unwrap();
        for (tone, theme, is_high, size) in [
            ("clair", Theme::Light, false, [1280.0, 800.0]),
            ("fonce", Theme::Dark, false, [470.0, 540.0]),
            ("contraste", Theme::Dark, true, [900.0, 700.0]),
        ] {
            let mut bench = siege(builder(theme, size, 1.0).wgpu());
            bench.window.state_mut().draw_window(true);
            if is_high {
                theme::set_contrast(&bench.window.ctx, true);
            }
            put_at(&mut bench.window, crowd());
            bench
                .window
                .state_mut()
                .session_mut()
                .show_relations(Relations::Hidden);
            begin(&mut bench);
            choose(&mut bench, VISIO, "Visio (.vsdx)");
            let save = |bench: &mut Bench, name: &str| {
                bench.window.run();
                let image = bench.window.render().unwrap();
                let file = format!("{name}-{:.0}-{tone}.png", size[0]);
                image.save(folder.join(file)).unwrap();
            };
            save(&mut bench, "s16-les-montrer");
            press(&mut bench, SHOW);
            bench.until("le refus", |window| has(window, WITHOUT));
            save(&mut bench, "s17-trop-pour-visio");
        }
    }

    #[test]
    #[ignore = "ne contrôle rien : à lancer avec --ignored pour regarder les images"]
    fn ecrire_l_export_de_tout_ensemble() {
        let folder = std::env::var_os("KYFTOPO_CAPTURES").map(PathBuf::from).unwrap();
        let _turn = crate::images::TURN.lock().unwrap_or_else(PoisonError::into_inner);
        std::fs::create_dir_all(&folder).unwrap();
        for (tone, theme, is_high, size) in [
            ("clair", Theme::Light, false, [1280.0, 800.0]),
            ("contraste", Theme::Dark, true, [470.0, 540.0]),
        ] {
            for (card, line) in [(DRAWIO, "draw.io"), (KYFREV, "kyfRev (.json)")] {
                let mut bench = siege(builder(theme, size, 1.0).wgpu());
                bench.window.state_mut().draw_window(true);
                if is_high {
                    theme::set_contrast(&bench.window.ctx, true);
                }
                put_at(&mut bench.window, crate::relating::everything());
                begin(&mut bench);
                choose(&mut bench, card, line);
                ready(&mut bench);
                bench.window.run();
                let image = bench.window.render().unwrap();
                let name = if card == DRAWIO { "drawio" } else { "kyfrev" };
                let file = format!("t05-export-{name}-{:.0}-{tone}.png", size[0]);
                image.save(folder.join(file)).unwrap();
            }
        }
    }
}
