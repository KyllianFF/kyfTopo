//! Ignorer un point de la revue, le reprendre, et aller régler un agrégat qui ne s'accorde pas (planches 2J et 2S).

use super::add::message;
use super::cable::shown;
use super::modify::focused;
use super::ports::key;
use super::properties::{is_open, undo};
use super::review::{chosen, document, enter, on_list, plain, planche, put, read, said, sized, wait};
use super::*;
use kyf_app::Command;
use kyf_app::model::{Document, Lacp};
use kyf_app::review::{review, texts};
use std::sync::Arc;

const REVIEW: &str = "Revue";
const BACK: &str = "Revenir à la revue";

/// Un bouton par le début de ce qu'en dit le lecteur d'écran.
fn button<'a>(window: &'a Window, start: &str) -> Option<egui_kittest::Node<'a>> {
    let mut all = window.query_all_by_role(Role::Button);
    all.find(|node| {
        let label = node.accesskit_node().label();
        label.is_some_and(|label| label.starts_with(start))
    })
}

#[track_caller]
fn push(window: &mut Window, start: &str) {
    let found = button(window, start);
    assert!(found.is_some(), "{start}");
    let place = found.unwrap().rect();
    super::modify::click(window, place.center(), Modifiers::NONE);
    settle(window);
}

/// Les deux bouts de chaque agrégat attendent l'autre.
pub(crate) fn passive() -> Document {
    let mut session = Session::new(kyf_app::samples::bundles().unwrap());
    let all: Vec<ObjectId> = session
        .document()
        .aggregates()
        .iter()
        .map(|own| own.id.clone())
        .collect();
    for bundle in all {
        let lacp = Some(Lacp::Passive);
        session.play(&Command::SetLacp { bundle, lacp }).unwrap();
    }
    session.document().clone()
}

/// Il quitte la liste et le plan tout de suite, reste sous « Ignorés », et Ctrl+Z le rend : un seul pas.
#[test]
fn un_point_ignore_quitte_la_liste_et_se_reprend() {
    for size in [[470.0, 540.0], [1280.0, 800.0], [3440.0, 1440.0]] {
        let mut window = sized(size, planche());
        let before = document(&window);
        let all = review(&before).findings;
        enter(&mut window);
        key(&mut window, Key::Space);
        settle(&mut window);
        assert!(chosen(&window).unwrap().contains(&all[0].title));
        // Au clavier : Tab va aux boutons du point.
        let ignore = format!("Ignorer : {}", all[0].title);
        for _ in 0..6 {
            if focused(&window).as_deref() == Some(&*ignore) {
                break;
            }
            key(&mut window, Key::Tab);
        }
        assert_eq!(focused(&window).as_deref(), Some(&*ignore), "{size:?}");
        key(&mut window, Key::Enter);
        // Aussitôt, sans attendre le calcul.
        window.step();
        window.step();
        let now = said(&window);
        assert!(!now.iter().any(|one| one.contains(&all[0].title)), "{now:?}");
        assert!(message(&window).contains("Point ignoré."), "{}", message(&window));
        wait(&mut window);
        on_list(&window);
        assert_eq!(document(&window).ignored().len(), 1);
        assert!(button(&window, "Ignorés (1)").is_some());
        assert_eq!(chosen(&window), None, "le suivant n'est pas choisi");
        undo(&mut window);
        wait(&mut window);
        assert_eq!(*document(&window), *before);
        assert!(!window.state().session().can_undo());
        assert!(button(&window, "Ignorés").is_none());

        // Ignoré de nouveau, puis repris dans son groupe.
        on_list(&window);
        window.run();
        key(&mut window, Key::Home);
        settle(&mut window);
        push(&mut window, &ignore);
        wait(&mut window);
        push(&mut window, "Ignorés (1)");
        assert!(shown(&window, &all[0].title));
        push(&mut window, "Rétablir : ");
        wait(&mut window);
        assert_eq!(*document(&window), *before, "{size:?}");
        assert!(button(&window, "Ignorés").is_none());
        on_list(&window);
    }
}

/// Le dernier point ignoré : la page le dit, et le clavier va au groupe.
#[test]
fn tout_ignorer_laisse_le_groupe() {
    let mut window = sized([1280.0, 800.0], planche());
    enter(&mut window);
    let count = said(&window).len();
    for _ in 0..count {
        key(&mut window, Key::Space);
        settle(&mut window);
        push(&mut window, "Ignorer : ");
        wait(&mut window);
    }
    assert!(said(&window).is_empty());
    assert!(read(&window).contains("Rien d'autre à vérifier."));
    assert!(!read(&window).contains("Rien trouvé."));
    assert_eq!(focused(&window).as_deref(), Some("Ignorés (3)"));
    key(&mut window, Key::Enter);
    settle(&mut window);
    assert!(button(&window, "Rétablir : ").is_some());
    // Ce qui est écrit dans le fichier revient avec lui.
    let same = Document::clone(&document(&window));
    put(&mut window, same);
    wait(&mut window);
    assert!(said(&window).is_empty());
}

/// En lecture seule, le point et ses boutons se lisent ; rien ne s'écrit.
#[test]
fn en_lecture_seule_rien_ne_s_ignore() {
    let mut window = sized([1280.0, 800.0], planche());
    window.state_mut().session_mut().freeze(true);
    enter(&mut window);
    key(&mut window, Key::Space);
    settle(&mut window);
    let before = document(&window);
    let node = button(&window, "Ignorer : ").unwrap();
    assert!(node.accesskit_node().is_disabled());
    push(&mut window, "Ignorer : ");
    assert!(Arc::ptr_eq(&before, &document(&window)));
}

/// « Agrégat : [SW-…] » ouvre sa négociation, qui dit ce que fait l'autre ; « Revue » revient au même point.
#[test]
fn un_agregat_en_desaccord_se_regle_et_la_revue_revient() {
    for size in [[470.0, 540.0], [1280.0, 800.0]] {
        let mut window = sized(size, passive());
        enter(&mut window);
        let count = said(&window).len();
        let found = review(&document(&window));
        let rank = found.findings.iter().position(|own| !own.bundles.is_empty());
        for _ in 0..rank.unwrap() {
            key(&mut window, Key::ArrowDown);
        }
        key(&mut window, Key::Space);
        settle(&mut window);
        let own = &found.findings[rank.unwrap()];
        let plan = document(&window);
        let device = &plan.device(&own.bundles[1].0).unwrap().name;
        let bundle = document(&window);
        let bundle = bundle.aggregates().iter().find(|one| one.id == own.bundles[1].1);
        let name = &bundle.unwrap().name;
        push(&mut window, &format!("Régler l'agrégat {name} de {device}"));
        assert!(is_open(&window) && !is_shown(&window, REVIEW), "{size:?}");
        assert_eq!(focused(&window).as_deref(), Some("LACP passif"));
        assert!(shown(&window, " est passif lui aussi : aucun ne commencera."));
        // L'un des deux commence : le désaccord s'en va, ici et dans la revue.
        key(&mut window, Key::ArrowLeft);
        settle(&mut window);
        assert!(shown(&window, " est passif : ils s'accordent."));
        push(&mut window, BACK);
        wait(&mut window);
        assert!(is_shown(&window, REVIEW) && !is_open(&window));
        assert!(said(&window).len() < count || size[0] < 600.0);
        undo(&mut window);
        wait(&mut window);
        // Aller ailleurs oublie d'où l'on venait.
        push(&mut window, "Fermer la revue");
        super::ports::click_on(&mut window, device);
        super::properties::calm(&mut window);
        if !is_open(&window) {
            // Étroite, un clic ne les ouvre pas.
            super::properties::alt_enter(&mut window);
        }
        assert!(is_open(&window), "{size:?}");
        assert!(button(&window, BACK).is_none());
    }
}

/// « Revue » revient au point que l'on avait quitté, pas au premier.
#[test]
fn la_revue_revient_au_point_quitte() {
    let mut window = sized([1280.0, 800.0], planche());
    enter(&mut window);
    key(&mut window, Key::ArrowDown);
    settle(&mut window);
    let before = chosen(&window).unwrap();
    super::properties::alt_enter(&mut window);
    settle(&mut window);
    assert!(is_open(&window));
    push(&mut window, BACK);
    wait(&mut window);
    assert_eq!(chosen(&window).as_ref(), Some(&before));
}

/// Un seul conseil pour toutes les négociations qui ne sont pas dites, et jamais un point.
#[test]
fn une_negociation_non_precisee_n_est_qu_un_conseil() {
    let mut session = Session::new(passive());
    let all = session.document().aggregates().to_vec();
    for own in &all {
        let lacp = None;
        let bundle = own.id.clone();
        session.play(&Command::SetLacp { bundle, lacp }).unwrap();
    }
    let mut window = sized([1280.0, 800.0], session.document().clone());
    enter(&mut window);
    let found = review(&document(&window));
    assert!(found.findings.iter().all(|own| own.bundles.is_empty()));
    let advice = texts::unsaid(found.unsaid.len()).unwrap();
    assert!(read(&window).contains(&advice), "{}", read(&window));
}

#[cfg(windows)]
mod images {
    use super::super::voice;
    use super::*;
    use std::path::PathBuf;
    use std::sync::PoisonError;

    type Act = fn(&mut Window);

    fn clash(window: &mut Window) {
        put(window, passive());
        enter(window);
        let found = review(&document(window));
        let rank = found.findings.iter().position(|own| !own.bundles.is_empty());
        for _ in 0..rank.unwrap() {
            key(window, Key::ArrowDown);
        }
        key(window, Key::Space);
    }

    fn ignored(window: &mut Window) {
        enter(window);
        for _ in 0..2 {
            key(window, Key::Space);
            settle(window);
            push(window, "Ignorer : ");
            wait(window);
        }
        push(window, "Ignorés (2)");
    }

    #[test]
    #[ignore = "ne contrôle rien : à lancer avec --ignored pour regarder les images"]
    fn ecrire_ignorer_et_voix() {
        let folder = std::env::var_os("KYFTOPO_CAPTURES").map(PathBuf::from).unwrap();
        let _turn = crate::images::TURN.lock().unwrap_or_else(PoisonError::into_inner);
        std::fs::create_dir_all(&folder).unwrap();
        let scenes: [(&str, Act); 10] = [
            ("01-point-choisi", |window| {
                enter(window);
                key(window, Key::Space);
            }),
            ("02-ignores", ignored),
            ("03-agregat", clash),
            ("04-negociation", |window| {
                clash(window);
                settle(window);
                push(window, "Régler l'agrégat");
            }),
            ("05-port", voice::port),
            ("06-port-refus", voice::refused),
            ("07-plusieurs-ports", voice::several),
            ("08-cable", voice::wire),
            ("09-vlan-du-schema", voice::listed),
            ("10-liste", voice::list),
        ];
        let only = std::env::var("KYFTOPO_SCENE").unwrap_or_default();
        for (theme, tone) in [
            (Theme::Light, "clair"),
            (Theme::Dark, "fonce"),
            (Theme::Dark, "contraste"),
        ] {
            for size in [[470.0, 540.0], [900.0, 700.0], [1280.0, 800.0], [3440.0, 1440.0]] {
                for (name, act) in scenes {
                    let file = format!("{name}-{tone}-{}x{}.png", size[0], size[1]);
                    if !only.split(',').all(|part| file.contains(part)) {
                        continue;
                    }
                    let app = App::open(planche(), "Carte d'essai".to_owned());
                    let mut window = fresh(builder(theme, size, 1.0).wgpu(), app);
                    window.state_mut().draw_window(true);
                    if tone == "contraste" {
                        theme::set_contrast(&window.ctx, true);
                    }
                    settle(&mut window);
                    act(&mut window);
                    settle(&mut window);
                    window.render().unwrap().save(folder.join(file)).unwrap();
                }
            }
        }
    }
}

/// Les boutons du dernier point allongent la liste : elle se pose d'un coup, sans le rebond de fin de liste, qui redessine pendant des
/// secondes.
#[test]
fn le_dernier_point_se_pose_sans_rebond() {
    let devices = (0..60).map(|rank| {
        let mut device = plain(&format!("PC-{rank}"));
        device.address = Some(format!("10.0.0.{}/24", rank / 2 + 1));
        device
    });
    let document = Document::new("Long", devices.collect(), Vec::new()).unwrap();
    let mut window = sized([1280.0, 800.0], document);
    enter(&mut window);
    window.key_press(egui::Key::End);
    let images = window.run();
    assert!(images < 20, "{images}");
    let last = chosen(&window).unwrap();
    let place = window.get_by_role_and_label(Role::ListBoxOption, &last).rect();
    let ignore = button(&window, "Ignorer : ").unwrap().rect();
    assert!(place.contains_rect(ignore) && area(&window, REVIEW).contains_rect(place));
}
