//! « Redresser… » et « Ranger par rôle… » (planche 2I) : le menu, l'aperçu et son bandeau, dans l'application entière.

use super::add::message;
use super::display::{bar_button, press};
use super::modify::focused;
use super::ports::{id, key};
use super::*;
use kyf_app::Command;
use kyf_app::model::{
    Area, CableShape, Cabling, Device, Document, Extent, Link, Medium, Note, NoteKind, ObjectId, Page,
    Position, Presence,
};
use kyf_app::plan::Version;
use kyf_app::session::Refused;
use kyf_app::tidy::{Order, Preview};
use std::sync::Arc;

const BAND: &str = "Aperçu du rangement";
const STRAIGHTEN: &str = "Redresser…";
const BY_ROLE: &str = "Ranger par rôle…";
const BUTTONS: [&str; 3] = ["Garder", "Voir avant", "Refuser"];
const ANGLED: &str = "Passer aux câbles à angle";
const SAID: &str =
    "Aperçu. 11 équipements déplacés, 1 verrouillé reste en place. 1 câble plié à la main sera retracé.";

/// Le réseau de la planche, de travers : douze équipements, dont un verrouillé, et un câble plié à la main.
fn askew() -> Document {
    let device = |(name, kind, x, y): (&str, &str, f64, f64)| Device {
        locked: name == "PC-201",
        ..Device::new(ObjectId::new(name), kind, name, Position { x, y })
    };
    let devices = [
        ("Internet", "internet", -420.0, -330.0),
        ("FW-1", "pare-feu", -130.0, -250.0),
        ("FW-2", "pare-feu", 250.0, -290.0),
        ("SW-Core", "switch-coeur", 20.0, -110.0),
        ("SW-Etage1", "switch", -340.0, -40.0),
        ("SW-Etage2", "switch", 190.0, 130.0),
        ("SW-Serveurs", "switch", 330.0, -10.0),
        ("PC-101", "pc", -560.0, 70.0),
        ("Borne-Etage1", "point-acces", -190.0, 100.0),
        ("SRV-Web", "serveur", 530.0, -150.0),
        ("Tel-201", "telephone-ip", 20.0, 280.0),
        ("PC-201", "pc", 320.0, 270.0),
    ];
    let ends = [
        ("Internet", "FW-1"),
        ("Internet", "FW-2"),
        ("FW-1", "FW-2"),
        ("FW-1", "SW-Core"),
        ("FW-2", "SW-Core"),
        ("SW-Core", "SW-Etage1"),
        ("SW-Core", "SW-Etage2"),
        ("SW-Core", "SW-Serveurs"),
        ("SW-Etage1", "PC-101"),
        ("SW-Etage1", "Borne-Etage1"),
        ("SW-Serveurs", "SRV-Web"),
        ("SW-Etage2", "Tel-201"),
        ("SW-Etage2", "PC-201"),
    ];
    let link = |(rank, (a, b)): (usize, &(&str, &str))| Link {
        waypoints: match rank {
            8 => vec![Position { x: -500.0, y: -60.0 }],
            _ => Vec::new(),
        },
        ..Link::new(
            ObjectId::new(format!("c{rank}")),
            ObjectId::new(*a),
            ObjectId::new(*b),
            Medium::Copper,
        )
    };
    let links = ends.iter().enumerate().map(link).collect();
    Document::new("Atelier", devices.map(device).to_vec(), links).unwrap()
}

/// Deux étages de postes sous un cœur, aux câbles courbes : rangés, des câbles passent sur des postes.
fn crowded() -> Document {
    let mut devices = vec![("SW-Core".to_owned(), "switch-coeur")];
    let mut ends = Vec::new();
    for floor in 1..=2 {
        let switch = format!("SW-Etage{floor}");
        ends.push(("SW-Core".to_owned(), switch.clone()));
        devices.push((switch.clone(), "switch"));
        for rank in 1..=16 {
            let host = format!("PC-{floor}{rank:02}");
            ends.push((switch.clone(), host.clone()));
            devices.push((host, "pc"));
        }
    }
    let devices = devices.iter().enumerate().map(|(rank, (name, kind))| {
        let place = Position {
            x: (rank * 7 % 11) as f64 * 90.0,
            y: (rank * 5 % 13) as f64 * 70.0,
        };
        Device::new(ObjectId::new(&**name), *kind, name.as_str(), place)
    });
    let links = ends.iter().enumerate().map(|(rank, (a, b))| {
        let [a, b] = [a, b].map(|own| ObjectId::new(&**own));
        Link::new(ObjectId::new(format!("c{rank}")), a, b, Medium::Copper)
    });
    let (devices, links) = (devices.collect(), links.collect());
    let document = Document::new("Étages", devices, links).unwrap();
    document.with_cabling(Cabling {
        shape: CableShape::Curved,
        combed: false,
    })
}

/// Dix équipements en grille, aux câbles courbes. En ranger quatre n'y vaut mieux qu'avec des câbles à angle.
fn gridded() -> Document {
    let devices = [
        ("Internet", "internet"),
        ("FW-0-0", "pare-feu"),
        ("FW-0-1", "pare-feu"),
        ("COEUR-0-0", "switch-coeur"),
        ("SRV-0-0", "serveur"),
        ("SRV-0-1", "serveur"),
        ("SRV-0-2", "serveur"),
        ("SRV-0-3", "serveur"),
        ("SRV-0-4", "serveur"),
        ("SW-0-0", "switch"),
    ];
    let devices = devices.iter().enumerate().map(|(rank, (name, kind))| {
        let place = Position {
            x: (rank % 4) as f64 * 200.0,
            y: (rank / 4) as f64 * 170.0,
        };
        Device::new(ObjectId::new(*name), *kind, *name, place)
    });
    let ends = [
        ("Internet", "FW-0-0"),
        ("Internet", "FW-0-1"),
        ("FW-0-0", "FW-0-1"),
        ("FW-0-0", "COEUR-0-0"),
        ("FW-0-1", "COEUR-0-0"),
        ("COEUR-0-0", "SRV-0-0"),
        ("COEUR-0-0", "SRV-0-1"),
        ("COEUR-0-0", "SRV-0-2"),
        ("COEUR-0-0", "SRV-0-3"),
        ("COEUR-0-0", "SRV-0-4"),
        ("COEUR-0-0", "SW-0-0"),
    ];
    let links = ends.iter().enumerate().map(|(rank, (a, b))| {
        let [a, b] = [a, b].map(|own| ObjectId::new(*own));
        Link::new(ObjectId::new(format!("c{rank}")), a, b, Medium::Copper)
    });
    let document = Document::new("Grille", devices.collect(), links.collect()).unwrap();
    document.with_cabling(Cabling {
        shape: CableShape::Curved,
        combed: false,
    })
}

/// Le réseau de la planche, aux câbles à angle.
fn angled() -> Document {
    askew().with_cabling(Cabling {
        shape: CableShape::Angled,
        combed: false,
    })
}

/// Le même réseau, avec deux zones : l'étage 1 et la salle des serveurs.
fn zoned(locked: bool) -> Document {
    let area = |name: &str, x: f64, y: f64, width: f64, height: f64| Area {
        name: name.to_owned(),
        locked,
        ..Area::new(ObjectId::new(name), Position { x, y }, Extent { width, height })
    };
    let floor = area("Étage 1", -375.0, 30.0, 560.0, 300.0);
    let room = area("Salle serveurs", 430.0, -80.0, 400.0, 300.0);
    let document = askew().with_cabling(Cabling {
        shape: CableShape::Angled,
        combed: false,
    });
    document.with_areas(vec![floor, room]).unwrap()
}

/// Le même, avec une note dans la salle, une près d'un switch qui n'aura plus de place pour elle, une près d'Internet et une à l'écart.
fn noted() -> Document {
    let note = |name: &str, kind, x: f64, y: f64, text: &str| Note {
        size: Some(Extent {
            width: 190.0,
            height: 50.0,
        }),
        ..Note::new(ObjectId::new(name), kind, text, Position { x, y })
    };
    let notes = vec![
        note(
            "salle",
            NoteKind::Warning,
            260.0,
            10.0,
            "Ne pas couper sans prévenir",
        ),
        note(
            "milieu",
            NoteKind::Info,
            -60.0,
            120.0,
            "Un seul câble vers le cœur",
        ),
        note("internet", NoteKind::Text, -700.0, -330.0, "Fibre, 1 Gbit/s"),
        note("loin", NoteKind::Text, -700.0, 250.0, "Plan à revoir"),
    ];
    zoned(false).with_notes(notes).unwrap()
}

/// Cadre le schéma entre les îles.
fn fit(window: &mut Window) {
    let insets = kyf_app::session::Insets {
        left: 24.0,
        right: 24.0,
        top: 120.0,
        bottom: 80.0,
    };
    window.state_mut().session_mut().fit(insets);
}

fn open_askew(builder: HarnessBuilder<App>, document: Document, chosen: &[&str]) -> Window {
    let mut window = build(builder, Sample::Siege);
    *window.state_mut().session_mut() = Session::new(document);
    settle(&mut window);
    fit(&mut window);
    let all: Vec<ObjectId> = chosen.iter().map(|name| id(&window, name)).collect();
    window.state_mut().session_mut().select_only(all);
    settle(&mut window);
    window
}

fn plain(chosen: &[&str]) -> Window {
    open_askew(builder(Theme::Light, [1280.0, 800.0], 1.0), askew(), chosen)
}

fn show_menu(window: &mut Window) {
    press(window, "Réorganiser");
}

/// Choisit cette ligne, à la souris, et attend l'aperçu.
fn preview(window: &mut Window, name: &str) {
    show_menu(window);
    press(window, name);
    window.event(Event::PointerGone);
    settle(window);
    window.run_steps(20);
    assert!(is_shown(window, BAND), "{}", message(window));
}

/// Tout ce que l'aperçu ne doit pas toucher : le document, son état, son historique et la vue.
fn kept(window: &Window) -> (Document, Version, bool, View) {
    let session = window.state().session();
    (
        session.document().clone(),
        session.version(),
        session.can_undo(),
        session.view(),
    )
}

fn undo(window: &mut Window) {
    window.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    settle(window);
}

fn y(window: &Window, name: &str) -> f64 {
    let document = window.state().session().document();
    document.device(&ObjectId::new(name)).unwrap().position.y
}

#[test]
fn rien_ne_s_ecrit_avant_garder_puis_un_seul_ctrl_z_rend_tout() {
    for (name, said) in [
        (BY_ROLE, SAID),
        (STRAIGHTEN, "équipements redressés, 1 verrouillé reste en place."),
    ] {
        let mut window = plain(&[]);
        let before = kept(&window);
        show_menu(&mut window);
        window.get_by_label("Tout le schéma");
        key(&mut window, Key::Escape);
        preview(&mut window, name);
        assert_eq!(kept(&window), before);
        assert!(message(&window).contains(said), "{}", message(&window));
        assert!(message(&window).contains("Entrée pour garder, Échap pour refuser."));
        // La barre du bas laisse la place au bandeau, et Ctrl+Z n'a rien à défaire.
        assert!(bar_button(&window, "Ajouter").is_none());
        undo(&mut window);
        assert_eq!(kept(&window), before);

        key(&mut window, Key::Enter);
        settle(&mut window);
        assert!(!is_shown(&window, BAND));
        assert!(message(&window).contains("Schéma réorganisé."));
        assert_ne!(*window.state().session().document(), before.0);
        assert_eq!(y(&window, "PC-201"), 270.0);
        undo(&mut window);
        assert_eq!(*window.state().session().document(), before.0);
        assert!(!window.state().session().can_undo());
    }
}

#[test]
fn refuser_rend_le_schema_et_son_cadrage() {
    for by_key in [true, false] {
        let mut window = plain(&[]);
        let view = View {
            zoom: 1.5,
            ..window.state().session().view()
        };
        window.state_mut().session_mut().set_view(view);
        settle(&mut window);
        let before = kept(&window);
        preview(&mut window, BY_ROLE);
        // On s'y déplace et on y zoome : le schéma, derrière, ne bouge pas.
        window.key_press_modifiers(Modifiers::COMMAND, Key::Plus);
        window.run();
        if by_key {
            key(&mut window, Key::Escape);
        } else {
            press(&mut window, "Refuser");
        }
        settle(&mut window);
        assert!(!is_shown(&window, BAND));
        assert_eq!(kept(&window), before);
        assert!(bar_button(&window, "Ajouter").is_some());
    }
}

#[test]
fn voir_avant_montre_l_ancien_plan_et_garder_attend() {
    let mut window = plain(&[]);
    let before = kept(&window);
    preview(&mut window, BY_ROLE);
    press(&mut window, "Voir avant");
    assert!(message(&window).contains("Avant. Rien n'est changé."));
    let keep = window.get_by_label("Garder");
    assert!(keep.accesskit_node().is_disabled());
    let place = keep.rect();
    // Ni Entrée ni un clic ne gardent ce que l'on ne voit pas.
    window.ctx.memory_mut(|memory| {
        if let Some(own) = memory.focused() {
            memory.surrender_focus(own);
        }
    });
    key(&mut window, Key::Enter);
    press(&mut window, "Garder");
    assert!(is_shown(&window, BAND));
    assert_eq!(kept(&window), before);
    press(&mut window, "Voir avant");
    assert!(message(&window).contains(SAID));
    assert_eq!(window.get_by_label("Garder").rect(), place);
    press(&mut window, "Garder");
    assert!(!is_shown(&window, BAND));
    assert_ne!(*window.state().session().document(), before.0);
}

/// Le clavier commence sur « Garder » ; Tab va aux deux autres, et rend la main d'où l'on venait.
#[test]
fn l_apercu_se_suit_au_clavier() {
    let mut window = plain(&[]);
    window.get_by_label("Réorganiser").focus();
    window.run();
    key(&mut window, Key::Enter);
    key(&mut window, Key::ArrowDown);
    assert_eq!(focused(&window).as_deref(), Some(BY_ROLE));
    key(&mut window, Key::Enter);
    settle(&mut window);
    for (rank, name) in BUTTONS.into_iter().enumerate() {
        if rank > 0 {
            key(&mut window, Key::Tab);
        }
        assert_eq!(focused(&window).as_deref(), Some(name));
    }
    key(&mut window, Key::Enter);
    settle(&mut window);
    assert!(!is_shown(&window, BAND));
    assert!(!window.state().session().can_undo());
    assert_eq!(focused(&window).as_deref(), Some("Réorganiser"));
}

/// Entrée, encore enfoncée depuis le menu, ne garde pas l'aperçu à peine arrivé.
#[test]
fn une_touche_tenue_ne_repond_pas() {
    let mut window = plain(&[]);
    let enter = |window: &mut Window, pressed| {
        window.event(Event::Key {
            key: Key::Enter,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Modifiers::NONE,
        });
        window.run();
    };
    show_menu(&mut window);
    window.get_by_label(BY_ROLE).focus();
    window.run();
    // Enfoncée, sans jamais se relâcher : egui dit lui-même que les suivantes se répètent.
    enter(&mut window, true);
    settle(&mut window);
    for _ in 0..3 {
        enter(&mut window, true);
        assert!(is_shown(&window, BAND));
    }
    enter(&mut window, false);
    enter(&mut window, true);
    assert!(!is_shown(&window, BAND));
    assert!(window.state().session().can_undo());
}

#[test]
fn seuls_les_choisis_bougent_et_le_titre_le_dit() {
    let chosen = ["SW-Serveurs", "SRV-Web", "SW-Etage2"];
    let mut window = open_askew(builder(Theme::Light, [1280.0, 800.0], 1.0), angled(), &chosen);
    let before = window.state().session().document().clone();
    show_menu(&mut window);
    window.get_by_label("Les 3 équipements choisis");
    key(&mut window, Key::Escape);
    preview(&mut window, BY_ROLE);
    press(&mut window, "Garder");
    let after = window.state().session().document().clone();
    for (old, new) in before.devices().iter().zip(after.devices()) {
        assert!(
            old.position == new.position || chosen.contains(&&*old.name),
            "{}",
            old.name
        );
    }
    assert_ne!(before, after);
}

/// Où se lit le nom de cette zone.
fn title_place(window: &Window, name: &str) -> egui::Pos2 {
    let places = super::modify::written(window);
    places.iter().find(|(text, _)| text == name).unwrap().1
}

/// Où se lisent les noms des deux zones.
fn titles(window: &Window) -> [egui::Pos2; 2] {
    ["Étage 1", "Salle serveurs"].map(|name| title_place(window, name))
}

/// Vrai si ces noms sont l'un par rapport à l'autre comme les coins de leurs zones. L'aperçu a son propre cadrage.
fn is_drawn(titles: [egui::Pos2; 2], document: &Document) -> bool {
    let corner = |area: &Area| {
        let (x, y) = (area.size.width / 2.0, area.size.height / 2.0);
        egui::pos2((area.position.x - x) as f32, (area.position.y - y) as f32)
    };
    let areas = document.areas();
    let wanted = corner(&areas[1]) - corner(&areas[0]);
    let drawn = titles[1] - titles[0];
    // De combien de pixels l'un s'écarte de la ligne attendue.
    (wanted.x * drawn.y - wanted.y * drawn.x).abs() / wanted.length() < 2.0
}

/// Dans l'aperçu, les zones sont déjà à leur place future ; « Voir avant » et Annuler les remettent.
#[test]
fn les_zones_se_voient_a_leur_place_future() {
    for how in [BY_ROLE, STRAIGHTEN] {
        let mut window = open_askew(builder(Theme::Light, [1280.0, 800.0], 1.0), zoned(false), &[]);
        let before = window.state().session().document().clone();
        preview(&mut window, how);
        let next = titles(&window);
        // Redresser les bouge de trop peu pour que cela se mesure ici.
        assert!(how == STRAIGHTEN || !is_drawn(next, &before), "{how}");
        press(&mut window, "Voir avant");
        window.run_steps(20);
        assert!(is_drawn(titles(&window), &before), "{how}");
        press(&mut window, "Voir avant");
        window.run_steps(20);
        assert_eq!(titles(&window), next, "{how}");
        press(&mut window, "Garder");
        window.run_steps(20);
        let after = window.state().session().document().clone();
        assert_ne!(before.areas(), after.areas(), "{how}");
        assert!(
            is_drawn(next, &after) && is_drawn(titles(&window), &after),
            "{how}"
        );
        undo(&mut window);
        fit(&mut window);
        window.run();
        assert!(is_drawn(titles(&window), &before), "{how}");
        assert_eq!(*window.state().session().document(), before, "{how}");
    }
}

/// Un câble et une relation à retracer se disent ensemble : à 470, le bandeau n'en est pas plus haut.
#[test]
fn une_relation_retracee_se_dit_sans_allonger_le_bandeau() {
    use kyf_app::model::{Relation, RelationKind};
    let [id_a, id_b] = ["Internet", "FW-1"].map(ObjectId::new);
    let relation = Relation {
        waypoints: vec![Position { x: -300.0, y: -200.0 }],
        ..Relation::new(ObjectId::new("relation"), RelationKind::Dependency, id_a, id_b)
    };
    let bent = askew().with_relations(vec![relation]).unwrap();
    for size in [[470.0, 540.0], [1280.0, 800.0]] {
        let [alone, both] = [askew(), bent.clone()].map(|document| {
            let mut window = open_askew(builder(Theme::Light, size, 1.0), document, &[]);
            preview(&mut window, BY_ROLE);
            window
        });
        let said = SAID.replace(
            "1 câble plié à la main sera retracé.",
            "1 câble et 1 relation pliés seront retracés.",
        );
        let text = both.get_by_label(&said).rect();
        let [old, band] = [&alone, &both].map(|window| area(window, BAND));
        assert!(band.contains_rect(text), "{size:?} {text:?}");
        assert_eq!(old.height(), band.height(), "{size:?}");
    }
}

/// Les notes se voient à leur place future, le bandeau compte celles qui bougent, à toutes les tailles, et un seul Ctrl+Z rend tout.
#[test]
fn les_notes_suivent_dans_l_apercu_et_le_bandeau_le_dit() {
    for size in [[470.0, 540.0], [900.0, 590.0], [1280.0, 800.0]] {
        let mut window = open_askew(builder(Theme::Light, size, 1.0), noted(), &[]);
        let before = window.state().session().document().clone();
        preview(&mut window, BY_ROLE);
        let band = area(&window, BAND);
        let said = "Aperçu. 11 équipements déplacés, 1 verrouillé reste en place. 2 notes suivent, 2 restent à part. 1 câble plié à la main sera retracé.";
        let text = window.get_by_label(said).rect();
        assert!(window.ctx.content_rect().shrink(11.0).contains_rect(band));
        assert!(band.contains_rect(text), "{size:?} {text:?}");
        for name in BUTTONS {
            assert!(!window.get_by_label(name).rect().intersects(text), "{size:?}");
        }
        assert_eq!(*window.state().session().document(), before);
        press(&mut window, "Garder");
        window.run_steps(20);
        let after = window.state().session().document().clone();
        let places = |document: &Document| -> Vec<Position> {
            let notes = document.notes().iter();
            notes.map(|note| note.position).collect()
        };
        let (from, to) = (places(&before), places(&after));
        let have_moved: Vec<bool> = from.iter().zip(&to).map(|(from, to)| from != to).collect();
        assert_eq!(have_moved, [true, true, true, false], "{to:?}");
        undo(&mut window);
        assert_eq!(*window.state().session().document(), before);
    }
}

#[test]
fn une_zone_verrouillee_reste_et_le_bandeau_le_dit() {
    let mut window = open_askew(builder(Theme::Light, [1280.0, 800.0], 1.0), zoned(true), &[]);
    let areas = window.state().session().document().areas().to_vec();
    preview(&mut window, BY_ROLE);
    let said = message(&window);
    assert!(
        said.contains("2 zones restent en place avec leurs équipements."),
        "{said}"
    );
    press(&mut window, "Garder");
    assert_eq!(window.state().session().document().areas(), areas);
}

/// Deux zones choisies : le titre les dit, et seul ce qu'elles contiennent se range.
#[test]
fn deux_zones_choisies_rangent_ce_qu_elles_contiennent() {
    let mut window = open_askew(builder(Theme::Light, [1280.0, 800.0], 1.0), zoned(false), &[]);
    let before = window.state().session().document().clone();
    let areas: Vec<ObjectId> = before.areas().iter().map(|area| area.id.clone()).collect();
    window.state_mut().session_mut().select_only(areas);
    settle(&mut window);
    show_menu(&mut window);
    window.get_by_label("Les 2 zones choisies");
    key(&mut window, Key::Escape);
    preview(&mut window, STRAIGHTEN);
    press(&mut window, "Garder");
    let after = window.state().session().document().clone();
    assert_ne!(before, after);
    for (old, new) in before.devices().iter().zip(after.devices()) {
        let is_held = before.areas().iter().any(|area| area.holds(old.position));
        assert!(old.position == new.position || is_held, "{}", old.name);
    }
}

#[test]
fn en_lecture_seule_ou_vide_les_lignes_disent_pourquoi() {
    // En lecture seule, le bouton lui-même le dit : aucune de ses lignes ne servirait.
    let mut window = plain(&[]);
    window.state_mut().session_mut().freeze(true);
    settle(&mut window);
    let button = bar_button(&window, "Réorganiser").unwrap();
    assert!(button.accesskit_node().is_disabled());
    let why = button.accesskit_node().description();
    assert_eq!(why.as_deref(), Some("Lecture seule : rien ne se change ici."));
    show_menu(&mut window);
    assert!(window.query_by_label(BY_ROLE).is_none());

    let mut window = plain(&[]);
    *window.state_mut().session_mut() = Session::new(Document::default());
    settle(&mut window);
    show_menu(&mut window);
    for name in [STRAIGHTEN, BY_ROLE] {
        let line = window.get_by_role_and_label(Role::MenuItem, name);
        let line = line.accesskit_node();
        assert!(line.is_disabled());
        let why = line.description();
        assert_eq!(why.as_deref(), Some("Ajoutez d'abord un équipement."));
    }
    press(&mut window, BY_ROLE);
    assert!(!is_shown(&window, BAND));
}

#[test]
fn deja_en_ordre_un_message_le_dit() {
    let mut window = plain(&[]);
    *window.state_mut().session_mut() = Session::new(
        Document::new(
            "Seul",
            vec![Device::new(ObjectId::new("a"), "pc", "PC", Position::default())],
            Vec::new(),
        )
        .unwrap(),
    );
    settle(&mut window);
    let before = kept(&window);
    for (name, said) in [
        (STRAIGHTEN, "Tout est déjà en ligne."),
        (BY_ROLE, "Tout est déjà rangé."),
    ] {
        show_menu(&mut window);
        press(&mut window, name);
        assert!(!is_shown(&window, BAND));
        assert!(message(&window).contains(said), "{}", message(&window));
        assert_eq!(kept(&window), before);
    }
}

/// Le schéma change, se ferme à la modification, ou un autre se montre : l'aperçu n'a plus lieu d'être.
#[test]
fn l_apercu_tombe_si_le_schema_change() {
    type Act = fn(&mut Window);
    let acts: [Act; 3] = [
        |window| {
            let objects = vec![ObjectId::new("FW-1")];
            let by = Position { x: 7.0, y: 0.0 };
            let moved = Command::Move { objects, by };
            window.state_mut().session_mut().play(&moved).unwrap().unwrap();
        },
        |window| window.state_mut().session_mut().freeze(true),
        |window| window.key_press_modifiers(Modifiers::COMMAND, Key::N),
    ];
    for act in acts {
        let mut window = plain(&[]);
        preview(&mut window, BY_ROLE);
        act(&mut window);
        settle(&mut window);
        assert!(!is_shown(&window, BAND));
    }
}

/// Le schéma change pendant le calcul : il se refait, et l'aperçu est celui du schéma d'aujourd'hui.
#[test]
fn un_schema_modifie_pendant_le_calcul_se_range_quand_meme() {
    let chosen = ["SW-Serveurs", "SRV-Web", "SW-Etage2"];
    let mut window = open_askew(builder(Theme::Light, [1280.0, 800.0], 1.0), angled(), &chosen);
    window.state_mut().tidy_with(|order: Order, stop| {
        std::thread::sleep(Duration::from_millis(200));
        order.compute(stop)
    });
    show_menu(&mut window);
    let place = window.get_by_label(BY_ROLE).rect().center();
    super::modify::click(&mut window, place, Modifiers::NONE);
    window.step();
    let session = window.state_mut().session_mut();
    session
        .play(&Command::Move {
            objects: vec![ObjectId::new("FW-1")],
            by: Position { x: 7.0, y: 0.0 },
        })
        .unwrap()
        .unwrap();
    session.select_only([ObjectId::new("FW-1")]);
    let changed = session.document().clone();
    settle(&mut window);
    window.run_steps(5);
    assert!(is_shown(&window, BAND), "{}", message(&window));
    press(&mut window, "Garder");
    let after = window.state().session().document().clone();
    assert_ne!(after, changed);
    // Toujours ceux que l'on avait choisis.
    for name in ["FW-1", "FW-2", "SW-Core", "PC-101"] {
        let own = |document: &Document| document.device(&ObjectId::new(name)).unwrap().position;
        assert_eq!(own(&after), own(&changed), "{name}");
    }
}

/// Des câbles passeraient sur des icônes : le bandeau les compte, et propose des câbles à angle. C'est le même aperçu, et le même Ctrl+Z.
#[test]
fn des_cables_sur_des_icones_se_disent_et_s_evitent() {
    for size in [[470.0, 540.0], [1280.0, 800.0], [3440.0, 1440.0]] {
        let mut window = open_askew(builder(Theme::Light, size, 1.0), crowded(), &[]);
        let before = kept(&window);
        preview(&mut window, BY_ROLE);
        assert!(
            message(&window).contains("passeront sur des icônes."),
            "{}",
            message(&window)
        );
        let band = area(&window, BAND);
        let more = window.get_by_label(ANGLED).rect();
        assert!(band.shrink(4.0).contains_rect(more), "{size:?} {band:?} {more:?}");
        assert!(
            window.ctx.content_rect().shrink(11.0).contains_rect(band),
            "{size:?}"
        );
        for name in BUTTONS {
            assert!(
                !window.get_by_label(name).rect().intersects(more),
                "{size:?} {name}"
            );
        }
        press(&mut window, ANGLED);
        window.run_steps(5);
        assert!(is_shown(&window, BAND));
        assert!(window.query_by_label(ANGLED).is_none());
        let said = message(&window);
        assert!(said.contains("Les câbles passent à angle."), "{said}");
        assert!(!said.contains("icône"), "{said}");
        assert_eq!(focused(&window).as_deref(), Some("Garder"));
        assert_eq!(kept(&window), before);
        press(&mut window, "Garder");
        settle(&mut window);
        let shape = window.state().session().document().cabling().shape;
        assert_eq!(shape, CableShape::Angled);
        undo(&mut window);
        assert_eq!(*window.state().session().document(), before.0);
        assert!(!window.state().session().can_undo());
    }
}

/// Un long calcul se dit au bout d'une seconde, et s'arrête.
/// Ranger n'y gagne qu'avec des câbles à angle : l'aperçu les montre et le dit. Refuser rend tout, leur forme comprise.
#[test]
fn a_defaut_l_apercu_montre_des_cables_a_angle() {
    let chosen = ["FW-0-0", "SRV-0-1", "SRV-0-3", "SW-0-0"];
    let mut window = open_askew(builder(Theme::Light, [1280.0, 800.0], 1.0), gridded(), &chosen);
    let before = kept(&window);
    preview(&mut window, BY_ROLE);
    let said = message(&window);
    assert!(said.contains("Les câbles passent à angle."), "{said}");
    assert!(window.query_by_label(ANGLED).is_none(), "ils le sont déjà");
    assert_eq!(kept(&window).0, before.0);
    press(&mut window, "Refuser");
    settle(&mut window);
    assert_eq!(kept(&window), before);
    preview(&mut window, BY_ROLE);
    press(&mut window, "Garder");
    settle(&mut window);
    let shape = window.state().session().document().cabling().shape;
    assert_eq!(shape, CableShape::Angled);
    undo(&mut window);
    assert_eq!(*window.state().session().document(), before.0);
    assert!(!window.state().session().can_undo());
}

#[test]
fn un_long_calcul_se_dit_puis_s_arrete() {
    let mut window = plain(&[]);
    window.state_mut().tidy_with(|order: Order, stop| {
        while !stop.load(std::sync::atomic::Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(1));
        }
        order.compute(stop)
    });
    let before = kept(&window);
    show_menu(&mut window);
    let place = window.get_by_label(BY_ROLE).rect().center();
    super::modify::click(&mut window, place, Modifiers::NONE);
    window.run_steps(30);
    assert!(!message(&window).contains("Rangement en cours…"));
    window.run_steps(60);
    assert!(message(&window).contains("Rangement en cours…"));
    // Le plan répond toujours.
    assert!(bar_button(&window, "Ajouter").is_some());
    press(&mut window, "Arrêter");
    assert!(window.query_by_label("Arrêter").is_none());
    assert!(!is_shown(&window, BAND));
    assert_eq!(kept(&window), before);
}

/// L'aperçu qui arrive pendant qu'un menu est ouvert attend qu'il se ferme : Entrée y choisit toujours la ligne que l'on voit.
#[test]
fn l_apercu_attend_la_fin_d_un_menu() {
    use std::sync::atomic::{AtomicBool, Ordering};
    static IS_FREE: AtomicBool = AtomicBool::new(false);
    static IS_DONE: AtomicBool = AtomicBool::new(false);
    let mut window = plain(&[]);
    window.state_mut().tidy_with(|order: Order, stop| {
        let start = Instant::now();
        while !IS_FREE.load(Ordering::SeqCst) && start.elapsed() < Duration::from_secs(30) {
            std::thread::sleep(Duration::from_millis(1));
        }
        let end = order.compute(stop);
        IS_DONE.store(true, Ordering::SeqCst);
        end
    });
    show_menu(&mut window);
    let place = window.get_by_label(BY_ROLE).rect().center();
    super::modify::click(&mut window, place, Modifiers::NONE);
    window.run_steps(3);
    window
        .get_by_role_and_label(Role::Button, "Menu de kyfTopo")
        .click();
    window.run_steps(3);
    let line = "Enregistrer sous…";
    window.get_by_role_and_label(Role::MenuItem, line).focus();
    window.run_steps(3);
    IS_FREE.store(true, Ordering::SeqCst);
    let start = Instant::now();
    while !IS_DONE.load(Ordering::SeqCst) {
        assert!(start.elapsed() < Duration::from_secs(60));
        std::thread::sleep(Duration::from_millis(1));
    }
    std::thread::sleep(Duration::from_millis(50));
    window.run_steps(10);
    assert_eq!(focused(&window).as_deref(), Some(line));
    assert!(!is_shown(&window, BAND));
    key(&mut window, Key::Escape);
    settle(&mut window);
    assert!(is_shown(&window, BAND), "{}", message(&window));
    assert_eq!(focused(&window).as_deref(), Some("Garder"));
}

#[test]
fn un_calcul_qui_plante_ne_change_rien() {
    let mut window = plain(&[]);
    window.state_mut().tidy_with(|_, _| panic!("panne voulue"));
    let before = kept(&window);
    show_menu(&mut window);
    press(&mut window, BY_ROLE);
    assert!(message(&window).contains("Le rangement n'a pas abouti. Rien n'a changé."));
    assert_eq!(kept(&window), before);
}

/// Le réseau de la planche, de travers sur la seconde de deux pages, que l'on regarde. La première en montre quatre, à leur place à elle.
fn paged() -> Window {
    let (first, second) = (ObjectId::new("p1"), ObjectId::new("p2"));
    let mut devices = askew().devices().to_vec();
    for (rank, device) in devices.iter_mut().enumerate() {
        device.page = Some(second.clone());
        if rank < 4 {
            device.elsewhere = vec![Presence {
                page: first.clone(),
                position: Position {
                    x: rank as f64 * 170.0,
                    y: (rank * 130 % 400) as f64,
                },
            }];
        }
    }
    devices.push(Device {
        page: Some(first.clone()),
        ..Device::new(ObjectId::new("NAS"), "nas", "NAS", Position { x: 900.0, y: 60.0 })
    });
    let link = |link: &Link| Link {
        page: Some(second.clone()),
        ..link.clone()
    };
    let mut links: Vec<Link> = askew().links().iter().map(link).collect();
    let [a, b] = ["NAS", "SW-Serveurs"].map(ObjectId::new);
    links.push(link(&Link::new(ObjectId::new("nas"), a, b, Medium::Copper)));
    let pages = [(first, "Ensemble"), (second, "Étage")].map(|(id, name)| Page {
        id,
        name: name.to_owned(),
    });
    let document = Document::paged("Atelier", pages.to_vec(), devices, links).unwrap();
    let mut window = open_askew(builder(Theme::Light, [1280.0, 800.0], 1.0), document, &[]);
    assert!(window.state_mut().session_mut().go_to_page(1));
    settle(&mut window);
    window
}

/// Le même équipement reste où il est sur l'autre page, et le titre le dit. Annuler de là-bas ramène à celle que l'on avait rangée.
#[test]
fn ranger_ne_touche_que_la_page_montree() {
    for name in [BY_ROLE, STRAIGHTEN] {
        let mut window = paged();
        let before = Arc::clone(window.state().session().shared());
        show_menu(&mut window);
        window.get_by_label("Toute cette page");
        key(&mut window, Key::Escape);
        preview(&mut window, name);
        press(&mut window, "Garder");
        assert!(
            message(&window).contains("Page réorganisée."),
            "{}",
            message(&window)
        );
        let after = Arc::clone(window.state().session().shared());
        assert_ne!(after.on_page(1), before.on_page(1));
        assert_eq!(after.on_page(0), before.on_page(0));
        window.state_mut().session_mut().go_to_page(0);
        settle(&mut window);
        undo(&mut window);
        let session = window.state().session();
        assert_eq!((session.page(), session.shared()), (1, &before));
    }
}

/// L'aperçu d'une page ne se pose pas sur une autre, ni le calcul en route : rien n'y est écrit.
#[test]
fn changer_de_page_ferme_l_apercu_et_arrete_le_calcul() {
    let mut window = paged();
    preview(&mut window, BY_ROLE);
    let before = window.state().session().document().clone();
    window.state_mut().session_mut().go_to_page(0);
    settle(&mut window);
    assert!(!is_shown(&window, BAND));
    assert!(bar_button(&window, "Ajouter").is_some());

    window.state_mut().session_mut().go_to_page(1);
    settle(&mut window);
    assert!(!is_shown(&window, BAND), "il ne revient pas");
    window.state_mut().tidy_with(slow);
    show_menu(&mut window);
    let place = window.get_by_label(BY_ROLE).rect().center();
    super::modify::click(&mut window, place, Modifiers::NONE);
    window.step();
    window.state_mut().session_mut().go_to_page(0);
    settle(&mut window);
    std::thread::sleep(Duration::from_millis(400));
    window.run_steps(20);
    assert!(!is_shown(&window, BAND) && !message(&window).contains("Rangement"));
    assert_eq!(*window.state().session().document(), before);
}

/// Ctrl+Page suiv. pendant le calcul : la page tourne, et rien n'arrive ensuite.
#[test]
fn ctrl_page_suivante_arrete_le_calcul() {
    let mut window = paged();
    window.state_mut().session_mut().go_to_page(0);
    settle(&mut window);
    window.state_mut().tidy_with(slow);
    let before = Arc::clone(window.state().session().shared());
    show_menu(&mut window);
    let place = window.get_by_label(BY_ROLE).rect().center();
    super::modify::click(&mut window, place, Modifiers::NONE);
    window.step();
    window.key_press_modifiers(Modifiers::COMMAND, Key::PageDown);
    window.step();
    assert_eq!(window.state().session().page(), 1);
    std::thread::sleep(Duration::from_millis(400));
    window.run_steps(20);
    for page in [1, 0] {
        window.state_mut().session_mut().go_to_page(page);
        settle(&mut window);
        assert!(!is_shown(&window, BAND) && !message(&window).contains("Rangement"));
        assert!(bar_button(&window, "Ajouter").is_some());
    }
    assert_eq!(*window.state().session().shared(), before);
}

/// À plusieurs pages, la forme des câbles ne change pas : la phrase le dit, et tient dans la plus petite fenêtre.
#[test]
fn rien_de_mieux_a_plusieurs_pages_se_lit_a_toutes_les_tailles() {
    const UNFOUND: &str = "Rien de mieux trouvé avec cette forme de câbles.";
    for size in [[470.0, 540.0], [620.0, 540.0], [1280.0, 800.0]] {
        let whole = gridded();
        let pages = [("p1", "Ensemble"), ("p2", "Étage")].map(|(id, name)| Page {
            id: ObjectId::new(id),
            name: name.to_owned(),
        });
        let first = Some(ObjectId::new("p1"));
        let devices = whole.devices().iter().map(|device| Device {
            page: first.clone(),
            ..device.clone()
        });
        let links = whole.links().iter().map(|link| Link {
            page: first.clone(),
            ..link.clone()
        });
        let document = Document::paged("Grille", pages.to_vec(), devices.collect(), links.collect());
        let document = document.unwrap().with_cabling(whole.cabling());
        let mut window = open_askew(
            builder(Theme::Light, size, 1.0),
            document,
            &["FW-0-0", "SRV-0-1", "SRV-0-3", "SW-0-0"],
        );
        let before = kept(&window);
        show_menu(&mut window);
        press(&mut window, BY_ROLE);
        assert!(!is_shown(&window, BAND));
        assert!(message(&window).contains(UNFOUND), "{}", message(&window));
        let said = window.get_by_role_and_label(Role::Label, UNFOUND).rect();
        assert!(
            window.ctx.content_rect().shrink(11.0).contains_rect(said),
            "{size:?} {said:?}"
        );
        // Une seule ligne.
        assert!(said.height() < 34.0, "{size:?} {said:?}");
        for island in ISLANDS {
            assert!(
                !said.intersects(area(&window, island)),
                "{size:?} {island} {said:?}"
            );
        }
        assert_eq!(kept(&window), before);
    }
}

fn slow(order: Order, stop: &std::sync::atomic::AtomicBool) -> Result<Option<Preview>, Refused> {
    std::thread::sleep(Duration::from_millis(200));
    order.compute(stop)
}

/// Présenter arrête un calcul en route, comme tout ce qui fait quitter le plan : ni aperçu ni attente pendant, ni après.
#[test]
fn rien_du_rangement_ne_se_voit_en_presentation() {
    let mut window = paged();
    window.state_mut().tidy_with(slow);
    show_menu(&mut window);
    let place = window.get_by_label(BY_ROLE).rect().center();
    super::modify::click(&mut window, place, Modifiers::NONE);
    window.step();
    let before = kept(&window);
    let present = |window: &mut Window| {
        window.key_press(Key::P);
        window.event(Event::Text("p".to_owned()));
        window.step();
        window.step();
    };
    present(&mut window);
    assert!(window.state().presenting().is_some());
    std::thread::sleep(Duration::from_millis(400));
    // Assez pour que le message d'attente ait eu le temps de venir.
    window.run_steps(120);
    assert!(window.state().presenting().is_some());
    assert!(!is_shown(&window, BAND) && !is_shown(&window, "Rangement en cours"));
    assert_eq!(kept(&window), before);
    window.key_press(Key::Escape);
    settle(&mut window);
    window.run_steps(20);
    assert!(window.state().presenting().is_none() && !is_shown(&window, BAND));
    assert_eq!(kept(&window), before);
    // Et l'aperçu ouvert, on ne présente pas : la touche ne fait rien.
    preview(&mut window, BY_ROLE);
    present(&mut window);
    assert!(window.state().presenting().is_none() && is_shown(&window, BAND));
}

/// Choisit « Ranger par rôle… » dans le menu ouvert, et s'arrête au milieu du glissement.
fn halfway(window: &mut Window) {
    let place = window.get_by_label(BY_ROLE).rect().center();
    window.event(Event::PointerMoved(place));
    for pressed in [true, false] {
        window.event(button(PointerButton::Primary, place, pressed));
        window.step();
    }
    let start = Instant::now();
    while !is_shown(window, BAND) {
        assert!(start.elapsed() < Duration::from_secs(60));
        std::thread::sleep(Duration::from_millis(1));
        window.step();
    }
    window.run_steps(3);
}

/// Où s'écrit ce nom, sur le plan.
fn written_at(window: &Window, name: &str) -> egui::Pos2 {
    let places = super::modify::written(window);
    places.iter().find(|(text, _)| text == name).unwrap().1
}

/// Les équipements glissent vers leur place ; animations réduites, ils y sont d'un coup.
#[test]
fn ils_glissent_sauf_si_les_animations_sont_reduites() {
    for is_still in [false, true] {
        let mut window = plain(&[]);
        // Le banc les coupe de lui-même.
        let lasts = if is_still { 0.0 } else { 0.1 };
        window.ctx.all_styles_mut(|style| style.animation_time = lasts);
        show_menu(&mut window);
        halfway(&mut window);
        let on_the_way = written_at(&window, "SRV-Web");
        window.run_steps(30);
        let there = written_at(&window, "SRV-Web");
        assert_eq!(
            (on_the_way - there).length() < 1.0,
            is_still,
            "{on_the_way:?} {there:?}"
        );
    }
}

/// Le bandeau tient dans la fenêtre, ses boutons ne se couvrent pas, et le schéma se voit en entier au-dessus.
#[test]
fn le_bandeau_tient_a_toutes_les_tailles() {
    for size in [
        [470.0, 540.0],
        [619.0, 540.0],
        [620.0, 540.0],
        [900.0, 590.0],
        [1280.0, 800.0],
        [3440.0, 1440.0],
    ] {
        let mut window = open_askew(builder(Theme::Dark, size, 1.0), askew(), &[]);
        preview(&mut window, BY_ROLE);
        for is_before in [false, true] {
            let all = window.ctx.content_rect();
            let band = area(&window, BAND);
            assert!(all.shrink(11.0).contains_rect(band), "{size:?} {band:?}");
            let places = BUTTONS.map(|name| window.get_by_label(name).rect());
            for (rank, place) in places.iter().enumerate() {
                assert!(band.shrink(4.0).contains_rect(*place), "{size:?} {place:?}");
                let mut others = places[rank + 1..].iter();
                assert!(others.all(|other| !place.intersects(*other)), "{size:?}");
            }
            let said = if is_before {
                "Avant. Rien n'est changé."
            } else {
                SAID
            };
            let text = window.get_by_label(said).rect();
            assert!(band.contains_rect(text), "{size:?} {text:?}");
            assert!(places.iter().all(|place| !place.intersects(text)), "{size:?}");
            press(&mut window, "Voir avant");
        }
    }
}

/// Les images de l'aperçu, si `KYFTOPO_CAPTURES` dit où les écrire. Aucune fenêtre ne s'ouvre.
#[cfg(windows)]
mod images {
    use super::*;
    use std::path::PathBuf;
    use std::sync::PoisonError;

    /// Le même plan, avec ses deux zones.
    fn zones(window: &mut Window) {
        *window.state_mut().session_mut() = Session::new(zoned(false));
        settle(window);
        fit(window);
        settle(window);
    }

    /// Avec ses notes aussi.
    fn notes(window: &mut Window) {
        *window.state_mut().session_mut() = Session::new(noted());
        settle(window);
        fit(window);
        settle(window);
    }

    #[test]
    fn ecrire_l_apercu() {
        let Some(folder) = std::env::var_os("KYFTOPO_CAPTURES").map(PathBuf::from) else {
            return;
        };
        let _turn = crate::images::TURN.lock().unwrap_or_else(PoisonError::into_inner);
        std::fs::create_dir_all(&folder).unwrap();
        type Act = fn(&mut Window);
        let scenes: [(&str, Act); 14] = [
            ("notes0", |window| notes(window)),
            ("notes1", |window| {
                notes(window);
                preview(window, BY_ROLE);
            }),
            ("zones0", |window| zones(window)),
            ("zones1", |window| {
                zones(window);
                preview(window, BY_ROLE);
            }),
            ("zones2", |window| {
                zones(window);
                preview(window, BY_ROLE);
                press(window, "Garder");
                window.event(Event::PointerGone);
            }),
            ("icones", |window| {
                *window.state_mut().session_mut() = Session::new(crowded());
                settle(window);
                preview(window, BY_ROLE);
            }),
            ("angle", |window| {
                *window.state_mut().session_mut() = Session::new(crowded());
                settle(window);
                preview(window, BY_ROLE);
                press(window, ANGLED);
                window.event(Event::PointerGone);
            }),
            ("menu", |window| {
                show_menu(window);
                window.event(Event::PointerGone);
            }),
            ("apercu", |window| preview(window, BY_ROLE)),
            ("fleche", |window| {
                preview(window, BY_ROLE);
                // Le serveur est tout à droite, ou presque : on cherche son nom.
                let places = super::super::modify::written(window);
                let (_, at) = places.iter().find(|(text, _)| text == "SRV-Web").unwrap();
                window.event(Event::PointerMoved(*at + vec2(20.0, -16.0)));
                window.run();
            }),
            ("redresser", |window| preview(window, STRAIGHTEN)),
            ("avant", |window| {
                preview(window, BY_ROLE);
                press(window, "Voir avant");
                window.event(Event::PointerGone);
            }),
            ("garde", |window| {
                preview(window, BY_ROLE);
                press(window, "Garder");
                window.event(Event::PointerGone);
            }),
            ("glisse", |window| {
                window.ctx.all_styles_mut(|style| style.animation_time = 0.1);
                show_menu(window);
                halfway(window);
            }),
        ];
        let only = std::env::var("KYFTOPO_SCENE").unwrap_or_default();
        for (theme, tone) in [
            (Theme::Light, "clair"),
            (Theme::Dark, "fonce"),
            (Theme::Dark, "contraste"),
        ] {
            for size in [[470.0, 540.0], [1280.0, 800.0], [3440.0, 1440.0]] {
                for (name, act) in scenes {
                    let file = format!("{name}-{tone}-{}.png", size[0]);
                    if !only.split(',').all(|part| file.contains(part)) {
                        continue;
                    }
                    let mut window = open_askew(builder(theme, size, 1.0).wgpu(), askew(), &[]);
                    window.state_mut().draw_window(true);
                    if tone == "contraste" {
                        theme::set_contrast(&window.ctx, true);
                    }
                    settle(&mut window);
                    act(&mut window);
                    if name != "glisse" {
                        settle(&mut window);
                    }
                    window.render().unwrap().save(folder.join(file)).unwrap();
                }
            }
        }
    }
}
