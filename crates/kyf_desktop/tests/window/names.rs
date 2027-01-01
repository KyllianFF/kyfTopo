//! Les noms longs, tels que la fenêtre les écrit.

use super::*;
use kyf_app::model::Document;
use kyf_scene::label::Owner;

/// Un nom long d'après celui de l'équipement et son rang.
type Naming = fn(&str, usize) -> String;

/// Le même schéma, avec ces noms.
fn rename(window: &mut Window, naming: Naming) {
    let session = window.state_mut().session_mut();
    let made = renamed(session.document(), naming);
    assert!(made.is_some());
    if let Some(made) = made {
        *session = Session::new(made);
    }
    settle(window);
    window.get_by_label("Tout voir").click_accesskit();
    settle(window);
}

fn renamed(document: &Document, naming: Naming) -> Option<Document> {
    let devices = document.devices().iter().cloned().enumerate();
    let devices = devices.map(|(rank, mut device)| {
        device.name = naming(&device.name, rank);
        device
    });
    let made = Document::new(document.title(), devices.collect(), document.links().to_vec()).ok()?;
    let made = made.with_aggregates(document.aggregates().to_vec()).ok()?;
    let made = made.with_vlans(document.vlans().to_vec()).ok()?;
    Some(
        made.with_cabling(document.cabling())
            .with_labels(document.labels()),
    )
}

/// Les noms écrits : celui de l'équipement, le texte à l'écran, et s'il y manque quelque chose.
fn written(window: &Window) -> Vec<(String, String, bool)> {
    let session = window.state().session();
    let zoom = session.view().zoom;
    let labels = session.scene().items.iter().filter_map(|item| match &item.shape {
        kyf_scene::Shape::Label(label) if label.owner == Owner::Device && label.shows(zoom) => {
            let device = session.document().device(&ObjectId::new(&*item.object))?;
            let name = label.lines.iter().filter(|line| line.face() == Face::Strong);
            let text: Vec<&str> = name.map(|line| line.text()).collect();
            Some((device.name.clone(), text.join(" "), label.full.is_some()))
        }
        _ => None,
    });
    labels.collect()
}

const LONG: Naming = |name, _| format!("{name} du bâtiment des archives, au fond");
#[cfg(windows)]
const FLOORS: Naming = |_, rank| format!("Commutateur du bâtiment A, étage {rank}");

/// Un nom coupé se lit en entier quand on survole l'équipement : sur le plan s'il a la place, sinon dans une bulle. Le lecteur
/// d'écran et la recherche l'ont toujours.
#[test]
fn un_nom_coupe_se_lit_en_entier_au_survol() {
    let mut window = build(builder(Theme::Light, [470.0, 540.0], 1.0), Sample::Siege);
    rename(&mut window, LONG);
    // « Tout voir » d'une si petite fenêtre est trop loin pour écrire des noms.
    let session = window.state_mut().session_mut();
    session.zoom_to(0.4, Point::new(235.0, 270.0));
    settle(&mut window);
    let cuts: Vec<(String, String, bool)> = written(&window)
        .into_iter()
        .filter(|(.., is_cut)| *is_cut)
        .collect();
    assert!(!cuts.is_empty());
    for (name, text, _) in cuts {
        assert!(text.contains('…'), "{text}");
        assert!(
            window.query_all_by_label_contains(&name).next().is_some(),
            "{name}"
        );
        let session = window.state().session();
        let device = session
            .document()
            .devices()
            .iter()
            .find(|one| one.name == name)
            .unwrap();
        let place = session
            .view()
            .to_screen(Point::new(device.position.x, device.position.y));
        window.hover_at(pos2(place.x as f32, place.y as f32));
        settle(&mut window);
        let session = window.state().session();
        let whole = |text: &str| text.replace(' ', "") == name.replace(' ', "");
        let on_plan = session.revealed().any(|(item, _)| match &item.shape {
            kyf_scene::Shape::Label(label) => {
                let name = label.lines.iter().filter(|line| line.face() == Face::Strong);
                whole(&name.map(|line| line.text()).collect::<String>())
            }
            _ => false,
        });
        let in_bubble = session.entire(None).is_some_and(|(_, text)| text == name);
        assert!(on_plan || in_bubble, "{name}");
    }
}

#[cfg(windows)]
mod images {
    use super::*;
    use std::path::PathBuf;
    use std::sync::PoisonError;

    /// Les noms courts et longs, sur de petits et de grands réseaux. Écrit dans le dossier que nomme `KYFTOPO_CAPTURES`.
    #[test]
    #[ignore = "ne contrôle rien : à lancer avec --ignored pour regarder les images"]
    fn ecrire_les_noms_longs() {
        let folder = std::env::var_os("KYFTOPO_CAPTURES").map(PathBuf::from).unwrap();
        let only = std::env::var("KYFTOPO_SCENE").unwrap_or_default();
        let _turn = super::super::images::TURN
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        std::fs::create_dir_all(&folder).unwrap();
        let short: Naming = |name, _| name.to_owned();
        let scenes: [(&str, Sample, Naming, Option<f64>); 8] = [
            ("1-siege-courts", Sample::Siege, short, None),
            ("2-siege-longs", Sample::Siege, LONG, None),
            ("3-siege-etages", Sample::Siege, FLOORS, None),
            ("4-50-courts", Sample::Generated(50), short, Some(0.6)),
            ("5-50-longs", Sample::Generated(50), LONG, Some(0.6)),
            ("6-2000-courts", Sample::Generated(2000), short, Some(0.6)),
            ("7-2000-longs", Sample::Generated(2000), LONG, Some(0.6)),
            ("8-2000-longs-pres", Sample::Generated(2000), LONG, Some(1.0)),
        ];
        for (theme, tone) in [
            (Theme::Light, "clair"),
            (Theme::Dark, "fonce"),
            (Theme::Dark, "contraste"),
        ] {
            for size in [[470.0, 540.0], [900.0, 700.0], [1280.0, 800.0], [3440.0, 1440.0]] {
                for (name, sample, naming, zoom) in scenes {
                    if !name.contains(&*only) {
                        continue;
                    }
                    let mut window = build(builder(theme, size, 1.0).wgpu(), sample);
                    if tone == "contraste" {
                        theme::set_contrast(&window.ctx, true);
                    }
                    rename(&mut window, naming);
                    if let Some(zoom) = zoom {
                        let session = window.state_mut().session_mut();
                        let id = session.document().devices()[40].id.clone();
                        session.reveal(&id);
                        let middle = Point::new(f64::from(size[0]) / 2.0, f64::from(size[1]) / 2.0);
                        session.zoom_to(zoom, middle);
                        session.select(None);
                    }
                    settle(&mut window);
                    let view = window.state().session().view().zoom * 100.0;
                    let image = window.render().unwrap();
                    let file = format!("{name}-{tone}-{}x{}.png", size[0], size[1]);
                    image.save(folder.join(&file)).unwrap();
                    let all = written(&window);
                    let cut = all.iter().filter(|(.., is_cut)| *is_cut).count();
                    println!("{file} : {view:.0} %, {} noms, {cut} coupés", all.len());
                }
            }
        }
    }
}
