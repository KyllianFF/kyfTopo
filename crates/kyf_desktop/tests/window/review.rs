//! L'écran « Revue » : ce qu'il montre, ce qu'il choisit sur le plan, et tout ce qu'il ne change pas.

use super::legend::{is_folded, open_legend, title};
use super::modify::{at, click, focused, names_chosen};
use super::ports::{click_on, id, key};
use super::properties::{DRAWER, alt_enter, calm, show};
use super::*;
use kyf_app::exporting::{Backdrop, Format, Sight, Subject, Wish, make};
use kyf_app::model::{Device, Document, Interface, Link, Medium, Position, VlanList};
use kyf_app::review::{Outages, Review, review, texts};
use kyf_app::tools::Grip;
use kyf_app::{Command, PageCommand};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

const REVIEW: &str = "Revue";
const CLOSE: &str = "Fermer la revue";
const LEGEND: &str = "Légende";

/// Le même document, un équipement changé.
fn changed(document: &Document, name: &str, change: impl Fn(&mut Device)) -> Document {
    let mut devices = document.devices().to_vec();
    change(devices.iter_mut().find(|device| device.name == name).unwrap());
    Document::new(document.title(), devices, document.links().to_vec()).unwrap()
}

/// Les deux erreurs de la planche 2D.
pub(crate) fn planche() -> Document {
    let document = changed(&kyf_app::samples::siege().unwrap(), "PC-201", |device| {
        device.interfaces[0].address = Some("10.0.10.101/24".to_owned());
    });
    changed(&document, "SW-Etage2", |device| {
        let port = device.interfaces.iter_mut().find(|port| port.name == "1/25");
        port.unwrap().vlans.as_mut().unwrap().tagged = VlanList::parse("10,99");
    })
}

pub(crate) fn put(window: &mut Window, document: Document) {
    *window.state_mut().session_mut() = Session::new(document);
    settle(window);
}

fn with(builder: HarnessBuilder<App>, document: Document) -> Window {
    let app = App::open(document, "Carte d'essai".to_owned());
    let mut window = fresh(builder, app);
    settle(&mut window);
    window
}

pub(crate) fn sized(size: [f32; 2], document: Document) -> Window {
    with(builder(Theme::Light, size, 1.0), document)
}

/// Attend que la revue montre bien ce document.
#[track_caller]
pub(crate) fn wait(window: &mut Window) {
    window.run_steps(30);
    let start = Instant::now();
    while !window.state().review().is_settled(window.state().session()) {
        assert!(start.elapsed() < Duration::from_secs(60), "la revue n'arrive pas");
        std::thread::sleep(Duration::from_millis(1));
        window.step();
    }
    settle(window);
}

/// Le bouton, à la souris.
fn press(window: &mut Window) {
    let name = review_name(window, Role::Button).unwrap();
    let place = window.get_by_role_and_label(Role::Button, &name).rect();
    click(window, place.center(), Modifiers::NONE);
    window.run();
}

/// L'ouvre au clavier, même sous « ··· ».
#[track_caller]
pub(crate) fn enter(window: &mut Window) {
    if let Some(name) = review_name(window, Role::Button) {
        window.get_by_role_and_label(Role::Button, &name).focus();
        window.run();
        key(window, Key::Enter);
    } else {
        window.get_by_label("Menu de kyfTopo").focus();
        window.run();
        key(window, Key::Enter);
        let name = review_name(window, Role::MenuItem).unwrap();
        window.get_by_role_and_label(Role::MenuItem, &name).focus();
        window.run();
        key(window, Key::Enter);
    }
    wait(window);
    assert!(is_shown(window, REVIEW));
}

/// Ce que dit chaque point, dans l'ordre.
pub(crate) fn said(window: &Window) -> Vec<String> {
    let points = window.query_all_by_role(Role::ListBoxOption);
    points
        .filter_map(|point| point.accesskit_node().label())
        .collect()
}

/// Le point choisi, s'il y en a un.
pub(crate) fn chosen(window: &Window) -> Option<String> {
    let mut points = window.query_all_by_role(Role::ListBoxOption);
    let point = points.find(|point| point.accesskit_node().is_selected() == Some(true))?;
    point.accesskit_node().label()
}

/// Tous ses paragraphes.
pub(crate) fn read(window: &Window) -> String {
    let labels = window.query_all_by_role(Role::Label);
    let labels: Vec<String> = labels.filter_map(|node| node.accesskit_node().value()).collect();
    labels.join(" ")
}

pub(crate) fn document(window: &Window) -> Arc<Document> {
    Arc::clone(window.state().session().shared())
}

/// Le clavier est à la liste. Un lecteur d'écran, lui, lit son point courant.
#[track_caller]
pub(crate) fn on_list(window: &Window) {
    let focused = window.ctx.memory(|memory| memory.focused());
    assert_eq!(focused, Some(egui::Id::unique("Points de la revue")));
}

/// La revue du siège, avec ses deux erreurs : trois points, dans l'ordre du moteur. L'ouvrir ne choisit rien et ne change rien.
#[test]
fn la_planche_a_trois_points() {
    let mut window = sized([1280.0, 800.0], planche());
    let (before, view) = (document(&window), window.state().session().view());
    press(&mut window);
    wait(&mut window);
    assert!(is_shown(&window, REVIEW));
    let said = said(&window);
    let all: Vec<&str> = said.iter().map(String::as_str).collect();
    assert_eq!(all.len(), 3, "{all:?}");
    let found = review(&before);
    for (said, finding) in all.iter().zip(&found.findings) {
        assert!(said.contains(&finding.title), "{said}");
        assert!(said.contains(&finding.reason), "{said}");
    }
    assert_eq!(chosen(&window), None);
    assert!(window.state().session().selection().is_empty());
    assert_eq!(window.state().session().view(), view);
    on_list(&window);
    // Tout parcourir, puis fermer : le schéma est le même, et rien n'est à annuler.
    for to in [
        Key::ArrowDown,
        Key::ArrowDown,
        Key::ArrowDown,
        Key::Home,
        Key::End,
    ] {
        key(&mut window, to);
        settle(&mut window);
    }
    assert!(chosen(&window).unwrap().contains(&found.findings[2].title));
    press(&mut window);
    assert!(!is_shown(&window, REVIEW));
    assert!(Arc::ptr_eq(&before, &document(&window)));
    assert!(!window.state().session().is_changed());
}

/// Ce qu'un point met en cause est choisi sur le plan et s'y voit, à toutes les tailles, d'où que l'on soit parti.
#[test]
fn ce_que_dit_un_point_se_voit() {
    for size in [
        [470.0, 540.0],
        [620.0, 540.0],
        [900.0, 700.0],
        [1280.0, 800.0],
        [3440.0, 1440.0],
    ] {
        let mut window = sized(size, planche());
        let found = review(&document(&window));
        enter(&mut window);
        for (rank, finding) in found.findings.iter().enumerate() {
            // De très loin du schéma.
            let mut away = window.state().session().view();
            (away.zoom, away.origin) = (2.5, Point::new(-9000.0, 9000.0));
            window.state_mut().session_mut().set_view(away);
            if rank == 0 {
                key(&mut window, Key::Space);
            } else {
                key(&mut window, Key::ArrowDown);
            }
            settle(&mut window);
            assert!(chosen(&window).unwrap().contains(&finding.title));
            let session = window.state().session();
            let wanted = if finding.links.is_empty() {
                &finding.devices
            } else {
                &finding.links
            };
            let selection: Vec<&ObjectId> = session.selection().iter().collect();
            assert_eq!(selection.len(), wanted.len(), "{}", finding.title);
            assert!(wanted.iter().all(|id| selection.contains(&id)));
            let (all, panel) = (window.ctx.content_rect(), area(&window, REVIEW));
            assert!(all.contains_rect(panel), "{size:?} {panel:?}");
            for device in &finding.devices {
                let place = session.document().device(device).unwrap();
                let place = at(&window, &place.name);
                assert!(all.contains(place), "{size:?} {} {place:?}", finding.title);
                assert!(!panel.contains(place), "{size:?} {} {place:?}", finding.title);
            }
        }
    }
}

/// Avec les animations, la vue y va peu à peu, même si le tiroir bouge encore, et s'arrête dès que l'utilisateur la prend en main.
#[test]
fn la_vue_y_va_peu_a_peu() {
    for size in [[470.0, 540.0], [1280.0, 800.0]] {
        for takes_over in [false, true] {
            let mut window = sized(size, planche());
            enter(&mut window);
            animate(&mut window);
            let mut away = window.state().session().view();
            away.origin.x -= 3000.0;
            window.state_mut().session_mut().set_view(away);
            window.key_press(Key::End);
            window.step();
            window.step();
            window.step();
            let view = window.state().session().view();
            assert_ne!(view, away, "{size:?}");
            let on_screen = |window: &Window| {
                let all = window.ctx.content_rect();
                ["PC-101", "PC-201"].iter().all(|name| {
                    let place = at(window, name);
                    all.contains(place) && !area(window, REVIEW).contains(place)
                })
            };
            assert!(!on_screen(&window), "{size:?} : d'un coup");
            if takes_over {
                window.state_mut().session_mut().pan_by(0.0, 40.0);
                let taken = window.state().session().view();
                window.run_steps(60);
                let moved = window.state().session().view().origin.x - taken.origin.x;
                assert!(moved.abs() < 1.0, "{size:?} {moved}");
            } else {
                window.run_steps(60);
                assert!(on_screen(&window), "{size:?}");
            }
        }
    }
}

/// Un clic sur un point le choisit aussi. Le clavier va à la liste, et la vue ne bouge pas si tout se voit déjà.
#[test]
fn un_clic_choisit_un_point() {
    let mut window = sized([1280.0, 800.0], planche());
    press(&mut window);
    wait(&mut window);
    let second = said(&window)[1].clone();
    let press = |window: &mut Window| {
        let place = window.get_by_role_and_label(Role::ListBoxOption, &second).rect();
        click(window, place.center(), Modifiers::NONE);
        settle(window);
        assert_eq!(chosen(window).as_ref(), Some(&second));
        on_list(window);
        assert!(!window.state().session().selection().is_empty());
        window.state().session().view()
    };
    let view = press(&mut window);
    assert_eq!(press(&mut window), view);
}

/// Un clic n'importe où sur elle lui laisse le clavier : ce qui se tape ensuite ne va pas au plan, où Suppr effacerait SW-Core.
#[test]
fn un_clic_ne_donne_pas_le_clavier_au_plan() {
    for size in [[470.0, 540.0], [900.0, 700.0], [1280.0, 800.0]] {
        for what in ["un point", "une flèche", "le titre", "le pied", "à côté du titre"] {
            if what == "une flèche" && size[0] > 620.0 {
                continue;
            }
            let mut window = sized(size, planche());
            enter(&mut window);
            key(&mut window, Key::Space);
            settle(&mut window);
            let panel = area(&window, REVIEW);
            let place = match what {
                "un point" => {
                    let mut points = window.query_all_by_role(Role::ListBoxOption);
                    points.next().unwrap().rect().center()
                }
                "une flèche" => window.get_by_label("Point suivant").rect().center(),
                "le titre" => panel.min + vec2(30.0, 22.0),
                "le pied" => pos2(panel.center().x, panel.bottom() - 12.0),
                _ => pos2(panel.center().x + 30.0, panel.top() + 22.0),
            };
            click(&mut window, place, Modifiers::NONE);
            settle(&mut window);
            on_list(&window);
            let before = document(&window);
            let rank = |window: &Window| chosen(window).unwrap()[..1].parse::<usize>().unwrap();
            let start = rank(&window);
            for press in [Key::Delete, Key::Backspace, Key::A] {
                window.key_press(press);
                if press == Key::A {
                    typed(&window, "a");
                }
                window.run();
                settle(&mut window);
                assert!(
                    Arc::ptr_eq(&before, &document(&window)),
                    "{size:?} {what} {press:?}"
                );
                assert_eq!(rank(&window), start, "{size:?} {what} {press:?}");
                on_list(&window);
            }
            key(&mut window, Key::ArrowDown);
            settle(&mut window);
            assert!(Arc::ptr_eq(&before, &document(&window)), "{size:?} {what} : Bas");
            assert_eq!(rank(&window), start + 1, "{size:?} {what} : Bas");
        }
        // Sans point, c'est sa croix qui le garde.
        let mut window = sized(size, fair());
        enter(&mut window);
        let core = id(&window, "SW-1");
        window.state_mut().session_mut().select(Some(core));
        window.run();
        let panel = area(&window, REVIEW);
        click(&mut window, panel.center(), Modifiers::NONE);
        settle(&mut window);
        assert_eq!(focused(&window).as_deref(), Some(CLOSE), "{size:?}");
        let before = document(&window);
        key(&mut window, Key::Delete);
        assert!(Arc::ptr_eq(&before, &document(&window)), "{size:?}");
        // Un clic sur le plan, lui, le lui rend.
        click_on(&mut window, "FW-1");
        calm(&mut window);
        key(&mut window, Key::Delete);
        assert!(!Arc::ptr_eq(&before, &document(&window)), "{size:?}");
    }
}

/// Les raccourcis avec Ctrl non plus : dupliquer, couper, coller. Annuler et rétablir passent.
#[test]
fn les_raccourcis_ne_changent_pas_le_schema() {
    for size in [[470.0, 540.0], [1280.0, 800.0]] {
        for on_close in [false, true] {
            let mut window = sized(size, planche());
            nudge(&mut window);
            enter(&mut window);
            key(&mut window, Key::Space);
            settle(&mut window);
            assert_eq!(names_chosen(&window), ["SW-Core"]);
            if on_close {
                window.get_by_label(CLOSE).focus();
                window.run();
            }
            let before = document(&window);
            window.event(Event::Copy);
            window.run();
            for press in [Key::D, Key::V, Key::X, Key::A] {
                window.key_press_modifiers(Modifiers::COMMAND, press);
                window.run();
                settle(&mut window);
                assert!(
                    Arc::ptr_eq(&before, &document(&window)),
                    "{size:?} Ctrl+{press:?}"
                );
            }
            assert_eq!(names_chosen(&window), ["SW-Core"], "{size:?} Ctrl+A");
            for event in [Event::Paste("x".to_owned()), Event::Cut] {
                window.event(event);
                window.run();
                settle(&mut window);
                assert!(Arc::ptr_eq(&before, &document(&window)), "{size:?}");
            }
            key(&mut window, Key::F2);
            let fields = window.query_all_by_role(Role::TextInput);
            let fields = fields.filter_map(|node| node.accesskit_node().label());
            // Celui de l'en-tête est toujours là.
            assert!(fields.into_iter().all(|name| name == SEARCH), "{size:?} F2");
            for press in [Key::Z, Key::Y] {
                let before = document(&window);
                window.key_press_modifiers(Modifiers::COMMAND, press);
                window.run();
                assert!(
                    !Arc::ptr_eq(&before, &document(&window)),
                    "{size:?} Ctrl+{press:?}"
                );
            }
        }
    }
}

/// Une tuile ou un câble en main se repose quand elle s'ouvre : dans une petite fenêtre, il lui prendrait sa place.
#[test]
fn l_ouvrir_repose_ce_qui_est_en_main() {
    for size in [[470.0, 540.0], [620.0, 540.0], [1280.0, 800.0]] {
        for letter in ["c", "s"] {
            let mut window = sized(size, planche());
            super::add::letters(&mut window, letter);
            settle(&mut window);
            let before = document(&window);
            let is_held = |window: &Window| {
                let tools = window.state().tools();
                tools.cable().is_some() || tools.placing().is_some()
            };
            if letter == "c" {
                assert!(is_held(&window), "{size:?}");
            }
            enter(&mut window);
            assert!(
                !is_held(&window) && is_shown(&window, REVIEW),
                "{size:?} {letter}"
            );
            assert!(Arc::ptr_eq(&before, &document(&window)));
            on_list(&window);
        }
    }
}

/// Dans la liste, rien de ce qui se tape ne change le schéma : ni Suppr, ni une lettre, ni une flèche.
#[test]
fn rien_de_ce_qui_se_tape_ne_change_le_schema() {
    for size in [[470.0, 540.0], [1280.0, 800.0]] {
        let mut window = sized(size, planche());
        let before = document(&window);
        enter(&mut window);
        key(&mut window, Key::Space);
        for to in [
            Key::Delete,
            Key::Backspace,
            Key::ArrowDown,
            Key::ArrowLeft,
            Key::ArrowRight,
        ] {
            key(&mut window, to);
            settle(&mut window);
        }
        for (key, text) in [(Key::A, "a"), (Key::S, "s"), (Key::F, "f"), (Key::Slash, "/")] {
            window.key_press(key);
            typed(&window, text);
            window.run();
            settle(&mut window);
        }
        assert!(Arc::ptr_eq(&before, &document(&window)), "{size:?}");
        assert!(is_shown(&window, REVIEW), "{size:?}");
        on_list(&window);
    }
}

/// Un câble choisi par la revue ne part pas avec Suppr tapé sur ses autres boutons non plus.
#[test]
fn suppr_sur_la_croix_ne_supprime_rien() {
    let mut window = sized([1280.0, 800.0], planche());
    let before = document(&window);
    enter(&mut window);
    key(&mut window, Key::End);
    window.get_by_label(CLOSE).focus();
    window.run();
    key(&mut window, Key::Delete);
    settle(&mut window);
    assert!(Arc::ptr_eq(&before, &document(&window)));
}

/// Échap la ferme et rend le clavier au bouton qui l'ouvre, ou au menu de kyfTopo quand il y est rangé.
#[test]
fn echap_rend_le_clavier_au_bouton() {
    // Avec les boutons de la fenêtre, à 470, « Revue » n'a plus sa place dans l'en-tête.
    for (size, is_ours, opener) in [
        ([470.0, 540.0], false, REVIEW),
        ([470.0, 540.0], true, "Menu de kyfTopo"),
        ([900.0, 700.0], true, REVIEW),
        ([1280.0, 800.0], true, REVIEW),
    ] {
        let mut window = sized(size, planche());
        window.state_mut().draw_window(is_ours);
        settle(&mut window);
        enter(&mut window);
        on_list(&window);
        key(&mut window, Key::ArrowDown);
        let selection = window.state().session().selection().iter().count();
        assert!(selection > 0);
        key(&mut window, Key::Escape);
        settle(&mut window);
        assert!(!is_shown(&window, REVIEW), "{size:?}");
        let opener = if opener == REVIEW {
            review_name(&window, Role::Button)
        } else {
            Some(opener.to_owned())
        };
        assert_eq!(focused(&window), opener, "{size:?}");
        // Ce qui est choisi le reste : Échap n'a fait qu'une chose.
        assert_eq!(window.state().session().selection().iter().count(), selection);
    }
}

/// Étroite, un point à la fois, et deux flèches qui s'arrêtent aux bouts.
#[test]
fn etroite_un_point_a_la_fois() {
    let mut window = sized([470.0, 540.0], planche());
    enter(&mut window);
    assert_eq!(said(&window).len(), 1);
    let heading = |window: &Window| {
        let all = window.query_all_by_role(Role::Heading);
        let all: Vec<String> = all.filter_map(|node| node.accesskit_node().label()).collect();
        all.join(" ")
    };
    assert!(heading(&window).contains("1 sur 3"), "{}", heading(&window));
    let is_off = |window: &Window, name: &str| {
        let node = window.get_by_label(name);
        node.accesskit_node().is_disabled()
    };
    assert!(is_off(&window, "Point précédent") && !is_off(&window, "Point suivant"));
    for _ in 0..2 {
        window.get_by_label("Point suivant").click();
        settle(&mut window);
    }
    assert!(heading(&window).contains("3 sur 3"), "{}", heading(&window));
    assert!(!is_off(&window, "Point précédent") && is_off(&window, "Point suivant"));
    let panel = area(&window, REVIEW);
    let all = window.ctx.content_rect();
    // Posée sur le pied.
    let foot = area(&window, FOOT);
    assert_eq!((panel.width(), panel.bottom()), (all.width(), foot.top()));
}

/// Un réseau juste, relié deux fois à Internet : rien à signaler, et tout est vérifié.
fn fair() -> Document {
    let device = |(name, kind, x, y): (&str, &str, f64, f64)| {
        Device::new(ObjectId::new(name), kind, name, Position { x, y })
    };
    let devices = [
        ("Internet", "internet", 300.0, 0.0),
        ("FW-1", "pare-feu", 150.0, 160.0),
        ("FW-2", "pare-feu", 450.0, 160.0),
        ("SW-1", "switch", 150.0, 320.0),
        ("SW-2", "switch", 450.0, 320.0),
        ("PC-1", "pc", 150.0, 480.0),
        ("PC-2", "pc", 450.0, 480.0),
    ];
    let links = [
        ("Internet", "FW-1"),
        ("Internet", "FW-2"),
        ("FW-1", "SW-1"),
        ("FW-1", "SW-2"),
        ("FW-2", "SW-1"),
        ("FW-2", "SW-2"),
        ("SW-1", "SW-2"),
        ("SW-1", "PC-1"),
        ("SW-2", "PC-2"),
    ];
    let links = links.iter().enumerate().map(|(rank, (a, b))| {
        let id = ObjectId::new(format!("l{rank}"));
        Link::new(id, ObjectId::new(a), ObjectId::new(b), Medium::Copper)
    });
    let document = Document::new("Juste", devices.map(device).to_vec(), links.collect()).unwrap();
    let found = review(&Arc::new(document.clone()));
    assert_eq!(
        (found.findings.len(), found.outages),
        (0, Outages::Checked),
        "{:?}",
        found.findings
    );
    document
}

/// La planche, sans « Internet » ni ses câbles.
fn without_internet() -> Document {
    let all = planche();
    let (mut devices, links) = (all.devices().to_vec(), all.links().to_vec());
    let source = devices
        .iter()
        .position(|device| device.name == "Internet")
        .unwrap();
    let gone = devices.remove(source).id;
    let links = links
        .into_iter()
        .filter(|link| link.a.device != gone && link.b.device != gone);
    Document::new("Essai", devices, links.collect()).unwrap()
}

pub(crate) fn plain(name: &str) -> Device {
    Device::new(ObjectId::new(name), "pc", name, Position { x: 0.0, y: 0.0 })
}

/// Sans « Internet » sur le schéma, les pannes ne sont pas vérifiées : la phrase paraît, liste vide ou non. Sans équipement, elle invite.
#[test]
fn ce_qui_n_est_pas_verifie_se_dit() {
    let unchecked = |window: &Window| {
        let all = window.query_all_by_role(Role::Label);
        let mut all = all.filter_map(|node| node.accesskit_node().value());
        all.find(|text| text.starts_with("Pannes : pas vérifiées."))
    };
    for size in [[470.0, 540.0], [1280.0, 800.0]] {
        let alone = Document::new("Seul", vec![plain("SW-1")], Vec::new()).unwrap();
        let mut window = sized(size, alone);
        enter(&mut window);
        assert!(said(&window).is_empty());
        assert!(read(&window).contains("Rien trouvé."), "{size:?}");
        assert!(unchecked(&window).is_some(), "{size:?}");
        assert_eq!(focused(&window).as_deref(), Some(CLOSE), "{size:?}");

        let mut window = sized(size, planche());
        enter(&mut window);
        assert_eq!(unchecked(&window), None, "{size:?}");

        let empty = Document::new("Vide", Vec::new(), Vec::new()).unwrap();
        put(&mut window, empty);
        wait(&mut window);
        assert!(said(&window).is_empty() && unchecked(&window).is_none());
        assert_eq!(window.state().review().runs(), 1, "aucun calcul sans équipement");
    }
}

/// Un changement du schéma, comme un autre.
fn nudge(window: &mut Window) {
    let core = id(window, "SW-Core");
    let by = Position { x: 0.0, y: 10.0 };
    let objects = vec![core];
    let session = window.state_mut().session_mut();
    session.play(&Command::Move { objects, by }).unwrap();
}

/// Une rafale de changements ne lance qu'un calcul, et le point choisi le reste. Fermée, elle attend une seconde.
#[test]
fn une_rafale_ne_lance_qu_un_calcul() {
    let mut window = sized([1280.0, 800.0], planche());
    assert_eq!(window.state().review().runs(), 0);
    enter(&mut window);
    assert_eq!(window.state().review().runs(), 1);
    key(&mut window, Key::End);
    settle(&mut window);
    let last = chosen(&window).unwrap();
    for _ in 0..8 {
        nudge(&mut window);
        window.step();
    }
    wait(&mut window);
    assert_eq!(window.state().review().runs(), 2);
    assert_eq!(chosen(&window).map(|point| point.len()), Some(last.len()));
    press(&mut window);
    for _ in 0..8 {
        nudge(&mut window);
        window.run_steps(5);
    }
    window.run_steps(50);
    assert_eq!(window.state().review().runs(), 2, "pas avant une seconde");
    count(&mut window);
    assert_eq!(window.state().review().runs(), 3);
}

/// Attend que le nombre de son bouton soit bien celui de ce schéma.
#[track_caller]
fn count(window: &mut Window) -> usize {
    let start = Instant::now();
    loop {
        window.run_steps(5);
        match window.state().review().points() {
            Some(points) if points.is_sure => return points.count,
            _ => assert!(
                start.elapsed() < Duration::from_secs(60),
                "le nombre n'arrive pas"
            ),
        }
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// Le nombre de son bouton : il se sait sans l'ouvrir, et l'ouvrir ne refait pas le calcul.
#[test]
fn le_nombre_se_sait_sans_l_ouvrir() {
    let mut window = sized([1280.0, 800.0], planche());
    assert_eq!(window.state().review().points(), None);
    assert_eq!(count(&mut window), 3);
    assert_eq!(window.state().review().runs(), 1);
    press(&mut window);
    // Sans attendre : la liste est là dès la première image.
    window.run();
    assert_eq!(said(&window).len(), 3);
    wait(&mut window);
    assert_eq!(window.state().review().runs(), 1);
    // Ouverte, son propre calcul donne le nombre.
    nudge(&mut window);
    window.step();
    let points = window.state().review().points().unwrap();
    assert_eq!(
        (points.count, points.is_sure),
        (3, false),
        "l'ancien nombre attend"
    );
    wait(&mut window);
    assert_eq!(count(&mut window), 3);
    assert_eq!(window.state().review().runs(), 2);
}

/// Déjà calculée, la revue se dit quand même en s'ouvrant.
#[test]
fn ouverte_apres_coup_la_revue_se_dit() {
    let alone = Document::new("Seul", vec![plain("SW-1")], Vec::new()).unwrap();
    let mut window = sized([1280.0, 800.0], alone);
    assert_eq!(count(&mut window), 0);
    enter(&mut window);
    let wanted = texts::said(&review(&document(&window)));
    let said = super::add::message(&window);
    assert!(said.contains(&wanted), "{said}");
}

/// Un point ignoré ne se compte plus, tout de suite. Annulé, la revue fermée, il se compte de nouveau.
#[test]
fn le_nombre_laisse_ce_que_l_on_ignore() {
    let mut window = sized([1280.0, 800.0], planche());
    enter(&mut window);
    let point = window.state().review().finding(0, false).unwrap().point;
    let ignore = Command::SetIgnored(vec![point]);
    window.state_mut().session_mut().play(&ignore).unwrap();
    window.step();
    assert_eq!(window.state().review().points().unwrap().count, 2);
    assert_eq!(count(&mut window), 2);
    press(&mut window);
    window.state_mut().session_mut().undo().unwrap();
    assert_eq!(count(&mut window), 3);
}

/// Chaque schéma a le sien. Revenir à un onglet le montre aussitôt, sans rien refaire.
#[test]
fn chaque_onglet_a_son_nombre() {
    let mut window = sized([1280.0, 800.0], planche());
    assert_eq!(count(&mut window), 3);
    start_model(&mut window, Sample::Siege);
    let own = review(&document(&window)).findings.len();
    assert_eq!(count(&mut window), own);
    let runs = window.state().review().runs();
    let first = window.query_all_by_role(Role::Tab).find(|tab| {
        tab.accesskit_node()
            .label()
            .is_some_and(|name| name.contains("onglet 1 sur"))
    });
    first.unwrap().click_accesskit();
    window.run();
    let points = window.state().review().points().unwrap();
    assert_eq!((points.count, points.is_sure), (3, true));
    window.run_steps(90);
    assert_eq!(window.state().review().runs(), runs);
    // Vide, un schéma n'a rien à vérifier.
    put(
        &mut window,
        Document::new("Vide", Vec::new(), Vec::new()).unwrap(),
    );
    window.run_steps(90);
    assert_eq!(window.state().review().points(), None);
}

/// Un calcul qui dure ne retient ni la fenêtre, ni sa fermeture, et l'ancien nombre reste, marqué.
#[test]
fn le_nombre_ne_retient_pas_la_fenetre() {
    fn endless(document: &Arc<Document>) -> Review {
        // Le premier état se compte ; le suivant ne finit pas de tout l'essai.
        static FIRST: AtomicUsize = AtomicUsize::new(0);
        if FIRST.fetch_add(1, Ordering::SeqCst) > 0 {
            std::thread::sleep(Duration::from_secs(20));
        }
        review(document)
    }
    let mut window = sized([1280.0, 800.0], planche());
    window.state_mut().review_with(endless);
    assert_eq!(count(&mut window), 3);
    nudge(&mut window);
    let start = Instant::now();
    window.run_steps(90);
    assert_eq!(window.state().review().runs(), 2);
    let points = window.state().review().points().unwrap();
    assert_eq!((points.count, points.is_sure), (3, false));
    drop(window);
    assert!(start.elapsed() < Duration::from_secs(15), "{:?}", start.elapsed());
}

/// Le calcul d'un essai attend qu'on le lâche.
static GATE: AtomicUsize = AtomicUsize::new(0);

fn slow(document: &Arc<Document>) -> Review {
    let start = Instant::now();
    while GATE.load(Ordering::SeqCst) == 0 && start.elapsed() < Duration::from_secs(30) {
        std::thread::sleep(Duration::from_millis(1));
    }
    review(document)
}

/// Changer de schéma pendant un calcul : rien de l'autre ne se montre, ni avant ni après.
#[test]
fn un_autre_schema_n_a_pas_les_points_du_premier() {
    let mut window = sized([1280.0, 800.0], planche());
    window.state_mut().review_with(slow);
    press(&mut window);
    window.run_steps(5);
    assert!(is_shown(&window, REVIEW) && said(&window).is_empty());
    start_model(&mut window, Sample::Siege);
    window.run_steps(5);
    assert!(said(&window).is_empty());
    GATE.store(1, Ordering::SeqCst);
    wait(&mut window);
    let own = review(&document(&window));
    assert_eq!(said(&window).len(), own.findings.len());
}

fn broken(_: &Arc<Document>) -> Review {
    std::panic::resume_unwind(Box::new("essai"))
}

/// Un calcul qui échoue le dit, sans liste ni « Rien trouvé », et ne recommence pas en boucle.
#[test]
fn un_calcul_qui_echoue_le_dit() {
    let mut window = sized([1280.0, 800.0], planche());
    window.state_mut().review_with(broken);
    enter(&mut window);
    window.run_steps(60);
    assert!(said(&window).is_empty());
    assert_eq!(window.state().review().runs(), 1);
    let all = read(&window);
    assert!(all.contains(texts::FAILED), "{all}");
    assert!(!all.contains("Rien trouvé"), "{all}");
}

/// Elle prend la place des propriétés sans que le plan bouge, et la leur rend.
#[test]
fn elle_prend_la_place_des_proprietes_et_la_rend() {
    let mut window = sized([1280.0, 800.0], planche());
    show(&mut window, "SW-Core");
    let view = window.state().session().view();
    let place = area(&window, DRAWER);
    press(&mut window);
    wait(&mut window);
    assert!(is_shown(&window, REVIEW) && !is_shown(&window, DRAWER));
    assert_eq!(
        (area(&window, REVIEW), window.state().session().view()),
        (place, view)
    );
    // Un clic sur le plan choisit, sans rouvrir les propriétés.
    click_on(&mut window, "PC-101");
    calm(&mut window);
    assert_eq!(names_chosen(&window), ["PC-101"]);
    assert!(is_shown(&window, REVIEW) && !is_shown(&window, DRAWER));
    press(&mut window);
    settle(&mut window);
    assert!(!is_shown(&window, REVIEW) && is_shown(&window, DRAWER));
    assert_eq!(window.state().session().view(), view);
    // Alt+Entrée prend la place.
    press(&mut window);
    wait(&mut window);
    alt_enter(&mut window);
    assert!(!is_shown(&window, REVIEW) && is_shown(&window, DRAWER));
}

/// Ce qui se tapait dans les propriétés se garde quand la revue prend leur place.
#[test]
fn ouvrir_la_revue_garde_la_saisie() {
    let mut window = sized([1280.0, 800.0], planche());
    show(&mut window, "SW-Core");
    super::properties::enter(&mut window, "Nom");
    super::add::letters(&mut window, "X");
    press(&mut window);
    wait(&mut window);
    let session = window.state().session();
    let mut names = session.document().devices().iter().map(|device| &device.name);
    assert!(names.any(|name| name != "SW-Core" && name.contains("SW-Core")));
}

/// Au clavier aussi, une saisie en cours est gardée, même inachevée.
#[test]
fn l_ouvrir_au_clavier_garde_la_saisie() {
    for size in [[470.0, 540.0], [900.0, 700.0], [1280.0, 800.0]] {
        for text in ["10.9.8.7/24", "10.9.8."] {
            let mut window = sized(size, planche());
            let core = id(&window, "SW-Core");
            window.state_mut().session_mut().select(Some(core));
            window.run();
            alt_enter(&mut window);
            super::properties::tab(&mut window, "Réseau");
            super::properties::enter(&mut window, "Adresse de gestion");
            window.key_press_modifiers(Modifiers::COMMAND, Key::A);
            window.step();
            window.key_press(Key::Backspace);
            window.step();
            super::add::letters(&mut window, text);
            enter(&mut window);
            assert!(is_shown(&window, REVIEW));
            let kept = super::properties::address(&window, "SW-Core");
            assert_eq!(kept, text, "{size:?}");
        }
    }
}

/// Les numéros du plan, et leur place.
fn marks(window: &Window) -> Vec<(String, egui::Rect)> {
    let buttons = window.query_all_by_role(Role::Button);
    let marks = buttons.filter_map(|button| {
        let name = button.accesskit_node().label()?;
        let name = name.strip_prefix("Montrer le point ")?.to_owned();
        Some((name, button.rect()))
    });
    marks.collect()
}

/// Ce qui s'écrit à l'écran, et où.
fn painted(window: &Window) -> Vec<(String, egui::Rect)> {
    let shapes = window.output().shapes.iter();
    let texts = shapes.filter_map(|clipped| match &clipped.shape {
        egui::Shape::Text(text) => {
            let place = text.galley.rect.translate(text.pos.to_vec2());
            clipped
                .clip_rect
                .intersects(place)
                .then(|| (text.galley.text().to_owned(), place))
        }
        _ => None,
    });
    texts.collect()
}

/// Zoome au milieu de ce qui reste du plan.
fn zoom(window: &mut Window, zoom: f64) {
    let session = window.state_mut().session_mut();
    session.fit(Default::default());
    let size = session.size();
    session.zoom_to(zoom, kyf_scene::Point::new(size.x / 3.0, size.y / 3.0));
    settle(window);
}

/// La liste a ses numéros, et le plan les mêmes, seulement quand elle est ouverte. Cliquer un numéro du plan choisit son point, et rien ne
/// change dans le schéma.
#[test]
fn un_numero_du_plan_choisit_son_point() {
    for size in [[470.0, 540.0], [900.0, 700.0], [1280.0, 800.0], [3440.0, 1440.0]] {
        let mut window = sized(size, planche());
        window.state_mut().session_mut().fit(Default::default());
        zoom(&mut window, 0.5);
        assert!(marks(&window).is_empty(), "{size:?} : fermée");
        let before = document(&window);
        enter(&mut window);
        let count = said(&window).len();
        let panel = area(&window, REVIEW);
        let listed = painted(&window).into_iter();
        let listed =
            listed.filter(|(text, place)| panel.contains_rect(*place) && text.parse::<usize>().is_ok());
        assert_eq!(listed.count(), count, "{size:?} : la liste");
        let all = marks(&window);
        assert!(!all.is_empty(), "{size:?}");
        for (name, _) in all {
            // Choisir un point a pu faire glisser le plan.
            let Some((_, place)) = marks(&window).into_iter().find(|(own, _)| *own == name) else {
                continue;
            };
            click(&mut window, place.center(), Modifiers::NONE);
            settle(&mut window);
            let point = chosen(&window).unwrap();
            assert!(point.starts_with(&format!("{name}, ")), "{size:?} {name} {point}");
            on_list(&window);
            key(&mut window, Key::Delete);
            assert!(Arc::ptr_eq(&before, &document(&window)), "{size:?} {name}");
        }
        key(&mut window, Key::Escape);
        settle(&mut window);
        assert!(marks(&window).is_empty(), "{size:?} : refermée");
    }
}

/// Un numéro ne couvre ni nom, ni étiquette, ni dessin, ni un autre numéro, et ne va pas sous les barres.
#[test]
fn un_numero_ne_couvre_rien_de_ce_qui_se_lit() {
    let (mut seen, mut over) = (0, 0);
    for size in [[620.0, 540.0], [900.0, 700.0], [1280.0, 800.0], [3440.0, 1440.0]] {
        for near in [0.4, 0.74, 1.0, 1.4] {
            for rank in 0..4 {
                let mut window = sized(size, planche());
                enter(&mut window);
                for _ in 0..rank {
                    key(&mut window, if rank == 1 { Key::Home } else { Key::ArrowDown });
                }
                zoom(&mut window, near);
                let panel = area(&window, REVIEW);
                let session = window.state().session();
                let all = marks(&window);
                for (at, (name, place)) in all.iter().enumerate() {
                    seen += 1;
                    let told = format!("{size:?} {near} {rank} : {name} {place:?}");
                    assert!(!panel.intersects(*place), "{told}");
                    let point = |at: egui::Pos2| kyf_scene::Point::new(at.x.into(), at.y.into());
                    let zone = kyf_scene::Rect::from_points(point(place.min), point(place.max));
                    for item in session.visible(0.0) {
                        let is_read = matches!(
                            item.shape,
                            kyf_scene::Shape::Label(_) | kyf_scene::Shape::Icon { .. }
                        );
                        let own = item.on_screen(&session.view()).unwrap();
                        if is_read && own.intersects(&zone) {
                            println!("{told} {}", item.object);
                            over += 1;
                        }
                    }
                    for (_, other) in &all[at + 1..] {
                        assert!(!other.intersects(*place), "{told}");
                    }
                }
            }
        }
    }
    assert!(seen > 100 && over * 20 < seen, "{over} sur {seen}");
}

/// Un agrégat n'a qu'un numéro, sur le premier de ses câbles, et ses équipements n'en ont pas.
#[test]
fn un_agregat_n_a_qu_un_numero() {
    fn compute(document: &Arc<Document>) -> Review {
        let mut all = review(document);
        all.findings.retain(|finding| !finding.links.is_empty());
        let links = document.links().iter().map(|link| link.id.clone());
        all.findings[0].links = links.take(3).collect();
        all
    }
    let mut window = sized([1280.0, 800.0], planche());
    window.state_mut().review_with(compute);
    enter(&mut window);
    zoom(&mut window, 0.5);
    let all = marks(&window);
    assert_eq!(all.len(), 1, "{all:?}");
}

/// Un objet de plusieurs points n'a qu'un repère : le premier numéro, et « + ».
#[test]
fn un_objet_n_a_qu_un_numero() {
    let mut window = sized(
        [1280.0, 800.0],
        changed(&planche(), "SW-Core", |device| {
            device.address = Some("10.0.10.101/24".to_owned());
        }),
    );
    enter(&mut window);
    zoom(&mut window, 0.5);
    let found = review(window.state().session().shared());
    let core = id(&window, "SW-Core");
    let own = found
        .findings
        .iter()
        .filter(|finding| finding.links.is_empty() && finding.devices.contains(&core));
    assert_eq!(own.count(), 2);
    let all = marks(&window);
    let firsts: Vec<_> = all.iter().filter(|(name, _)| name.starts_with("1")).collect();
    assert_eq!(firsts.len(), 1, "{all:?}");
    assert_eq!(firsts[0].0, "1, le premier de cet objet");
    let place = firsts[0].1;
    let texts = painted(&window);
    assert!(
        texts
            .iter()
            .any(|(text, at)| text == "1+" && place.contains_rect(*at)),
        "{texts:?}"
    );
    // Un équipement supprimé n'en a plus, dès l'image suivante.
    let session = window.state_mut().session_mut();
    session.select(Some(core));
    session.delete_selection().unwrap();
    window.step();
    assert!(!marks(&window).iter().any(|(name, _)| name.starts_with("1")));
}

/// De loin, le plan n'écrit aucun nom : ceux du point choisi se lisent quand même. Et aucun rond ne dit que l'on modifie.
#[test]
fn le_point_choisi_a_toujours_ses_noms() {
    for size in [[470.0, 540.0], [620.0, 540.0], [1280.0, 800.0]] {
        for far in [0.15, 0.3, 0.36, 0.5] {
            let mut window = sized(size, planche());
            enter(&mut window);
            for (press, names) in [
                (Key::Home, &["SW-Core"][..]),
                (Key::ArrowDown, &["SW-Core", "SW-Etage2"]),
                (Key::ArrowDown, &["PC-101", "PC-201"]),
            ] {
                key(&mut window, press);
                zoom(&mut window, far);
                let all = window.ctx.content_rect();
                let panel = area(&window, REVIEW);
                let texts = painted(&window);
                for name in names {
                    let place = at(&window, name);
                    if !all.shrink(70.0).contains(place) || panel.expand(20.0).contains(place) {
                        continue;
                    }
                    let is_read = texts
                        .iter()
                        .any(|(text, at)| text.contains(name) && at.distance_to_pos(place) < 60.0);
                    assert!(is_read, "{size:?} {far} {name}");
                }
                assert!(
                    window.state().tools().grips().is_empty(),
                    "{size:?} {far} {names:?}"
                );
            }
        }
    }
}

/// Un plan serré tait des noms pour rester lisible : pas ceux du point choisi.
#[test]
fn les_noms_du_point_choisi_s_ecrivent_dans_un_plan_serre() {
    let same = [44, 45, 46, 54, 55, 56, 64, 65, 66];
    let devices = (0..100).map(|rank| {
        let (id, name) = (
            ObjectId::new(format!("d{rank}")),
            format!("Serveur-numero-{rank:03}"),
        );
        let (x, y) = (f64::from(rank % 10) * 40.0, f64::from(rank / 10) * 40.0);
        let mut device = Device::new(id, "pc", name, Position { x, y });
        let own = if same.contains(&rank) { 44 } else { rank };
        device.address = Some(format!("10.0.0.{}/24", own + 1));
        device
    });
    let document = Document::new("Serré", devices.collect(), Vec::new()).unwrap();
    let mut window = sized([1280.0, 800.0], document);
    zoom(&mut window, 0.5);
    let count = |window: &Window| {
        // La liste les dit aussi : seul compte un nom écrit sur le plan, parfois sur deux lignes.
        let texts = painted(window);
        let names = same.map(|rank| format!("numero-{rank:03}"));
        let names = names
            .iter()
            .filter(|name| texts.iter().any(|(text, _)| text.ends_with(*name)));
        names.count()
    };
    enter(&mut window);
    assert_eq!(count(&window), 0, "l'essai ne prouverait rien");
    key(&mut window, Key::Home);
    zoom(&mut window, 0.5);
    assert_eq!(said(&window).len(), 1);
    assert_eq!(count(&window), same.len());
}

/// Cent équipements très serrés, deux par adresse : choisir un point déplace les numéros des autres.
fn packed() -> Document {
    let devices = (0..100).map(|rank| {
        let (id, name) = (ObjectId::new(format!("d{rank}")), format!("Serveur-{rank:03}"));
        let (x, y) = (f64::from(rank % 10) * 40.0, f64::from(rank / 10) * 40.0);
        let mut device = Device::new(id, "pc", name, Position { x, y });
        device.address = Some(format!("10.0.0.{}/24", rank / 2 + 1));
        device
    });
    Document::new("Serré", devices.collect(), Vec::new()).unwrap()
}

/// Un double clic sur un numéro choisit son point, et rien d'autre : pas le nom d'un voisin, pas un autre point, et la liste garde le
/// clavier, même quand le premier clic a déplacé les numéros.
#[test]
fn un_double_clic_sur_un_numero_ne_touche_pas_au_plan() {
    let mut window = sized([1280.0, 800.0], packed());
    enter(&mut window);
    let (mut seen, mut moved) = (0, 0);
    for near in [0.36, 0.5] {
        zoom(&mut window, near);
        let view = window.state().session().view();
        for (name, place) in marks(&window).into_iter().step_by(2) {
            window.state_mut().session_mut().set_view(view);
            settle(&mut window);
            let now = marks(&window);
            if !now.iter().any(|(own, at)| *own == name && *at == place) {
                continue;
            }
            let before = document(&window);
            click(&mut window, place.center(), Modifiers::NONE);
            // Deux numéros qui se touchent : celui du dessus.
            let first = chosen(&window);
            assert!(first.is_some());
            moved += usize::from(!marks(&window).iter().any(|(_, at)| at.contains(place.center())));
            click(&mut window, place.center(), Modifiers::NONE);
            let told = format!("{near} {name}");
            assert!(!window.ctx.text_edit_focused(), "{told}");
            settle(&mut window);
            assert_eq!(chosen(&window), first, "{told}");
            on_list(&window);
            typed(&window, "xyz");
            key(&mut window, Key::Delete);
            assert!(Arc::ptr_eq(&before, &document(&window)), "{told}");
            seen += 1;
        }
    }
    assert!(seen > 20 && moved > 0, "{seen} {moved}");
}

/// Une image lente reçoit le premier relâchement et le second appui ensemble : le point se choisit quand même.
#[test]
fn un_double_clic_dans_une_image_lente_choisit_son_point() {
    let mut window = sized([1280.0, 800.0], planche());
    enter(&mut window);
    zoom(&mut window, 0.7);
    let all = marks(&window);
    let (_, place) = all.iter().find(|(name, _)| name == "2").unwrap();
    let pos = place.center();
    window.event(Event::PointerMoved(pos));
    window.step();
    for events in [vec![true], vec![false, true], vec![false]] {
        for pressed in events {
            // Directement : `event` donnerait une image à chacun.
            let event = button(PointerButton::Primary, pos, pressed);
            window.input_mut().events.push(event);
        }
        window.step();
    }
    settle(&mut window);
    assert!(chosen(&window).is_some_and(|point| point.starts_with("2, ")));
    assert!(!window.ctx.text_edit_focused());
}

/// Un numéro reste sous le pointeur qui l'atteint : rien ne se survole dessous.
#[test]
fn un_numero_reste_sous_le_pointeur() {
    let mut window = sized([1280.0, 800.0], packed());
    enter(&mut window);
    zoom(&mut window, 0.36);
    let mut seen = 0;
    for (name, place) in marks(&window) {
        // D'abord loin de tout.
        window.event(Event::PointerMoved(pos2(300.0, 600.0)));
        settle(&mut window);
        if !marks(&window).contains(&(name.clone(), place)) {
            continue;
        }
        window.event(Event::PointerMoved(place.center()));
        window.step();
        settle(&mut window);
        assert!(marks(&window).contains(&(name.clone(), place)), "{name}");
        seen += 1;
    }
    assert!(seen > 20, "{seen}");
}

/// Un double clic sur un équipement ouvre toujours son nom, même si un numéro vient sous le pointeur.
#[test]
fn un_double_clic_sur_un_equipement_ouvre_son_nom() {
    let mut window = sized([1280.0, 800.0], planche());
    enter(&mut window);
    zoom(&mut window, 0.7);
    let place = at(&window, "FW-1");
    for _ in 0..2 {
        click(&mut window, place, Modifiers::NONE);
    }
    assert!(window.ctx.text_edit_focused());
}

/// Le plan glisse d'un numéro comme de partout ailleurs : bouton du milieu, outil main, ou Espace tenue. Un simple clic de la main
/// choisit encore.
#[test]
fn le_plan_glisse_depuis_un_numero() {
    let by = vec2(60.0, 30.0);
    for way in ["milieu", "main", "espace"] {
        let mut window = sized([1280.0, 800.0], planche());
        enter(&mut window);
        zoom(&mut window, 0.6);
        let before = document(&window);
        let held = match way {
            "milieu" => PointerButton::Middle,
            "main" => {
                click_on(&mut window, "Internet");
                typed(&window, "h");
                window.run();
                PointerButton::Primary
            }
            _ => {
                let empty = at(&window, "Internet") + vec2(150.0, 0.0);
                click(&mut window, empty, Modifiers::NONE);
                window.key_down(Key::Space);
                PointerButton::Primary
            }
        };
        settle(&mut window);
        let all = marks(&window);
        let (_, place) = all.iter().find(|(name, _)| name == "1").unwrap();
        let (from, origin) = (place.center(), window.state().session().view().origin);
        let told = chosen(&window);
        window.event(Event::PointerMoved(from));
        window.event(button(held, from, true));
        window.step();
        for part in [0.5, 1.0] {
            window.event(Event::PointerMoved(from + by * part));
            window.step();
        }
        window.event(button(held, from + by, false));
        window.step();
        settle(&mut window);
        let view = window.state().session().view();
        let moved = vec2(
            (origin.x - view.origin.x) as f32,
            (origin.y - view.origin.y) as f32,
        ) * view.zoom as f32;
        assert!((moved - by).length() < 1.0, "{way} {moved:?}");
        assert_eq!(chosen(&window), told, "{way}");
        assert!(Arc::ptr_eq(&before, &document(&window)), "{way}");
        if way == "main" {
            let (_, place) = marks(&window).into_iter().find(|(name, _)| name == "2").unwrap();
            click(&mut window, place.center(), Modifiers::NONE);
            settle(&mut window);
            assert!(chosen(&window).unwrap().starts_with("2, "));
            on_list(&window);
        }
    }
}

/// Un schéma en lecture seule se relit comme un autre.
#[test]
fn en_lecture_seule_aussi() {
    let mut window = sized([1280.0, 800.0], planche());
    window.state_mut().session_mut().freeze(true);
    let before = document(&window);
    enter(&mut window);
    assert_eq!(said(&window).len(), 3);
    key(&mut window, Key::End);
    settle(&mut window);
    assert!(!window.state().session().selection().is_empty());
    for gone in ["Équipement choisi", "Câble choisi"] {
        assert!(!is_shown(&window, gone), "{gone}");
    }
    assert!(window.state().tools().grips().is_empty());
    for name in ["Ajouter", "Connecter"] {
        let button = window.get_by_role_and_label(Role::Button, name);
        assert!(button.accesskit_node().is_disabled(), "{name}");
    }
    for pressed in [Key::A, Key::C, Key::F2, Key::Delete] {
        key(&mut window, pressed);
        settle(&mut window);
        assert!(
            is_shown(&window, REVIEW) && !is_shown(&window, "Catalogue"),
            "{pressed:?}"
        );
        assert!(window.state().tools().cable().is_none(), "{pressed:?}");
    }
    assert!(Arc::ptr_eq(&before, &document(&window)));
    // Ses numéros aussi choisissent leur point, sur le plan.
    zoom(&mut window, 0.5);
    let all = marks(&window);
    let (name, place) = all.iter().find(|(name, _)| name == "2").unwrap();
    click(&mut window, place.center(), Modifiers::NONE);
    settle(&mut window);
    assert!(chosen(&window).unwrap().starts_with(&format!("{name}, ")));
    assert!(window.state().tools().grips().is_empty());
    assert!(Arc::ptr_eq(&before, &document(&window)));
}

/// Le câble d'un point se montre sans sa barre, même en lecture. Choisi sur le plan, il l'a.
#[test]
fn en_lecture_seule_le_cable_d_un_point_n_a_pas_de_barre() {
    let mut window = sized([1280.0, 800.0], planche());
    window.state_mut().session_mut().freeze(true);
    enter(&mut window);
    key(&mut window, Key::Home);
    while !chosen(&window).unwrap().contains("VLAN") {
        key(&mut window, Key::ArrowDown);
    }
    settle(&mut window);
    assert!(window.state().session().chosen_cables().is_some());
    assert!(!is_shown(&window, "Câble choisi"));
    press(&mut window);
    super::swap::choose(&mut window, "SW-Core", "SW-Serveurs");
    settle(&mut window);
    assert!(is_shown(&window, "Câble choisi"));
}

/// Ouvrir les propriétés pendant que la vue va au point choisi ne la fait pas sauter : elle y va toujours peu à peu, et arrive au même
/// endroit.
#[test]
fn les_proprietes_n_arretent_pas_la_vue_en_route() {
    let ends = [false, true].map(|opens| {
        let mut window = sized([1280.0, 800.0], planche());
        enter(&mut window);
        // Le premier point n'a qu'un équipement. On part du dernier.
        key(&mut window, Key::End);
        animate(&mut window);
        let mut away = window.state().session().view();
        away.origin.x -= 3000.0;
        window.state_mut().session_mut().set_view(away);
        window.key_press(Key::Home);
        window.step();
        window.step();
        window.step();
        assert_eq!(names_chosen(&window), ["SW-Core"]);
        if opens {
            window.key_press_modifiers(Modifiers::ALT, Key::Enter);
            window.step();
        }
        let on_the_way = window.state().session().view();
        window.run_steps(90);
        let left = window.state().session().view().origin.x - on_the_way.origin.x;
        assert!(left.abs() > 200.0, "{opens} : d'un coup, {left}");
        assert_eq!(is_shown(&window, super::properties::DRAWER), opens);
        window.state().session().view()
    });
    assert!((ends[0].origin.x - ends[1].origin.x).abs() < 1.0, "{ends:?}");
    assert!((ends[0].zoom - ends[1].zoom).abs() < 1e-6, "{ends:?}");
}

/// Deux mille postes qui ont la même adresse deux par deux : la fenêtre répond, et seuls les points qui se voient se dessinent.
#[test]
fn des_milliers_de_points_ne_ralentissent_pas() {
    let devices = (0..2000).map(|rank| {
        let mut device = plain(&format!("PC-{rank}"));
        device.address = Some(format!("10.0.{}.{}/16", rank / 2 / 250, rank / 2 % 250 + 1));
        device
    });
    let links = (1..2000).map(|rank| {
        let end = |rank: usize| ObjectId::new(format!("PC-{rank}"));
        let id = ObjectId::new(format!("l{rank}"));
        Link::new(id, end(rank - 1), end(rank), Medium::Copper)
    });
    let document = Document::new("Grand", devices.collect(), links.collect()).unwrap();
    let mut window = sized([1280.0, 800.0], document);
    press(&mut window);
    wait(&mut window);
    let shown = said(&window).len();
    assert!((3..40).contains(&shown), "{shown}");
    let start = Instant::now();
    key(&mut window, Key::End);
    settle(&mut window);
    assert!(start.elapsed() < Duration::from_secs(20), "{:?}", start.elapsed());
    let last = chosen(&window).unwrap();
    let total = review(window.state().session().shared()).findings.len();
    let rank = last.split(',').next().unwrap().chars();
    let rank: String = rank.filter(char::is_ascii_digit).collect();
    assert!(total >= 1000 && rank == total.to_string(), "{total} {last}");
    let panel = area(&window, REVIEW);
    let place = window.get_by_role_and_label(Role::ListBoxOption, &last).rect();
    assert!(panel.contains_rect(place), "{panel:?} {place:?}");
    // Les numéros du plan sont bornés, et n'alourdissent pas l'image.
    for near in [0.05, 0.35, 1.0] {
        zoom(&mut window, near);
        assert!(marks(&window).len() <= 300);
    }
}

/// Ce que l'on exporte ne dépend pas de la revue.
#[test]
fn elle_n_entre_pas_dans_l_export() {
    let mut window = sized([1280.0, 800.0], planche());
    let scene = |window: &Window| format!("{:?}", window.state().session().plan().scene());
    let bytes = |window: &Window, format: Format| {
        let session = window.state().session();
        let subject = Subject {
            saving: session.saving(),
            name: "Essai".to_owned(),
        };
        let wish = Wish {
            backdrop: Backdrop::Light,
            ..Wish::new(format, Default::default())
        };
        make(&subject, wish, Sight::default(), &|| false).unwrap().bytes
    };
    let all =
        |window: &Window| [Format::Svg, Format::DrawIo, Format::Kyftopo].map(|format| bytes(window, format));
    let (before, files) = (scene(&window), all(&window));
    enter(&mut window);
    key(&mut window, Key::End);
    settle(&mut window);
    assert!(!marks(&window).is_empty());
    assert_eq!(before, scene(&window));
    assert!(files == all(&window), "un export a changé");
}

/// Sur un schéma vide, l'invite se range à côté d'elle.
#[test]
fn l_invite_d_un_schema_vide_reste_a_cote() {
    for size in [[620.0, 540.0], [900.0, 700.0], [1280.0, 800.0], [3440.0, 1440.0]] {
        let mut window = sized(size, Document::new("Vide", Vec::new(), Vec::new()).unwrap());
        press(&mut window);
        wait(&mut window);
        let panel = area(&window, REVIEW);
        for sample in Sample::MODELS {
            let name = format!("Partir du modèle « {} »", sample.name());
            let card = window.get_by_label(&name);
            assert!(card.rect().right() <= panel.left(), "{size:?} {}", sample.name());
        }
    }
}

/// À gauche, elle se range à côté de la légende.
#[test]
fn l_invite_d_un_schema_vide_evite_la_legende() {
    for size in [[900.0, 700.0], [1280.0, 800.0], [3440.0, 1440.0]] {
        for reviews in [false, true] {
            let mut window = sized(size, Document::new("Vide", Vec::new(), Vec::new()).unwrap());
            open_legend(&mut window);
            if reviews {
                enter(&mut window);
            }
            let legend = area(&window, LEGEND);
            let mut places = vec![window.get_by_label_contains("Commencez par").rect()];
            for sample in Sample::MODELS {
                let name = format!("Partir du modèle « {} »", sample.name());
                places.push(window.get_by_label(&name).rect());
            }
            for place in places {
                assert!(
                    !legend.intersects(place),
                    "{size:?} {reviews} {legend:?} {place:?}"
                );
            }
        }
    }
}

/// Ouvre la légende, dépliée même dans une fenêtre étroite.
fn unfold(window: &mut Window) {
    open_legend(window);
    if window.ctx.content_rect().width() < 620.0 {
        title(window);
    }
    assert!(!is_folded(window));
}

/// Le clavier sur ce qui ouvre ou ferme la revue : il ne manque qu'Entrée.
fn aim(window: &mut Window, line: &str) {
    if let Some(name) = review_name(window, Role::Button) {
        window.get_by_role_and_label(Role::Button, &name).focus();
    } else {
        window.get_by_label("Menu de kyfTopo").focus();
        window.run();
        key(window, Key::Enter);
        let review = review_name(window, Role::MenuItem).filter(|_| line == REVIEW);
        let line = review.as_deref().unwrap_or(line);
        window.get_by_role_and_label(Role::MenuItem, line).focus();
    }
    window.run();
}

/// Presse cette touche, et regarde chacune des images qui suivent. Rend, pour chacune, si la légende est pliée et quel panneau se voit.
#[track_caller]
fn watch(window: &mut Window, modifiers: Modifiers, pressed: Key) -> Vec<(bool, [bool; 2])> {
    window.key_press_modifiers(modifiers, pressed);
    let (mut seen, mut had_list) = (Vec::new(), !said(window).is_empty());
    for _ in 0..60 {
        window.step();
        let panels = [REVIEW, DRAWER].map(|name| is_shown(window, name));
        for (name, _) in [REVIEW, DRAWER].iter().zip(panels).filter(|(_, is)| *is) {
            let (legend, panel) = (area(window, LEGEND), area(window, name));
            assert!(!legend.intersects(panel), "{name} {legend:?} {panel:?}");
        }
        // Une fois là, la liste ne se vide plus avant que le panneau parte.
        had_list |= !said(window).is_empty();
        assert!(
            !panels[0] || !had_list || !said(window).is_empty(),
            "elle se vide"
        );
        seen.push((is_folded(window), panels));
    }
    settle(window);
    seen
}

/// Ce que l'on a vu, sans les images pareilles à celle d'avant.
fn changes(mut seen: Vec<(bool, [bool; 2])>) -> Vec<(bool, [bool; 2])> {
    seen.dedup();
    seen
}

/// La légende se plie pour la revue quand la place manque, une seule fois. De la revue aux propriétés et retour, elle ne bouge pas, et
/// elle se rouvre quand la place revient.
#[test]
fn la_legende_lui_laisse_la_place_et_la_reprend() {
    const NONE: [bool; 2] = [false, false];
    const OWN: [bool; 2] = [true, false];
    const OTHER: [bool; 2] = [false, true];
    for (size, folds) in [
        ([470.0, 540.0], true),
        ([620.0, 540.0], true),
        ([900.0, 700.0], true),
        ([1280.0, 800.0], false),
    ] {
        let mut window = sized(size, planche());
        unfold(&mut window);
        aim(&mut window, REVIEW);
        let seen = changes(watch(&mut window, Modifiers::NONE, Key::Enter));
        assert_eq!(seen.last(), Some(&(folds, OWN)), "{size:?}");
        assert!(
            seen.iter().all(|(folded, own)| *folded == (folds && *own == OWN)),
            "{size:?} {seen:?}"
        );
        wait(&mut window);

        let moves = changes(watch(&mut window, Modifiers::NONE, Key::End));
        assert_eq!(moves, [(folds, OWN)], "{size:?} : choisir un point");
        let over = changes(watch(&mut window, Modifiers::ALT, Key::Enter));
        let over: Vec<_> = over.into_iter().skip_while(|one| one.1 == OWN).collect();
        assert_eq!(over, [(folds, OTHER)], "{size:?} : vers les propriétés");

        aim(&mut window, REVIEW);
        let back = changes(watch(&mut window, Modifiers::NONE, Key::Enter));
        let back: Vec<_> = back.into_iter().skip_while(|one| one.1 == OTHER).collect();
        assert_eq!(back, [(folds, OWN)], "{size:?} : retour");
        wait(&mut window);

        // Fermée, elle rend leur place aux propriétés ; fermées aussi, elles la rendent à la légende.
        let last = changes(watch(&mut window, Modifiers::NONE, Key::Escape));
        let last: Vec<_> = last.into_iter().skip_while(|one| one.1 == OWN).collect();
        assert_eq!(last, [(folds, OTHER)], "{size:?} : Échap");
        // Le clavier est au bouton « Revue » : Échap le lui retire d'abord.
        let still = changes(watch(&mut window, Modifiers::NONE, Key::Escape));
        assert_eq!(still, [(folds, OTHER)], "{size:?}");
        let end = changes(watch(&mut window, Modifiers::NONE, Key::Escape));
        let end: Vec<_> = end.into_iter().skip_while(|one| one.1 == OTHER).collect();
        assert_eq!(end, [(false, NONE)], "{size:?} : plus rien à droite");
    }
}

/// Le premier point a le cadre sans être choisi : Entrée le choisit, Espace aussi.
#[test]
fn le_premier_point_se_choisit_au_clavier() {
    for size in [[470.0, 540.0], [1280.0, 800.0]] {
        for press in [Key::Enter, Key::Space] {
            let mut window = sized(size, planche());
            enter(&mut window);
            assert_eq!(chosen(&window), None);
            assert!(names_chosen(&window).is_empty());
            key(&mut window, press);
            settle(&mut window);
            assert!(chosen(&window).unwrap().starts_with("1, "), "{size:?} {press:?}");
            assert_eq!(names_chosen(&window), ["SW-Core"], "{size:?} {press:?}");
            on_list(&window);
        }
    }
}

/// Choisi depuis la revue, un objet se montre sans petite barre ni « + ». Choisi sur le plan, il les a.
#[test]
fn un_point_choisi_n_a_pas_de_petite_barre() {
    const BARS: [&str; 2] = ["Équipement choisi", "Câble choisi"];
    let bars = |window: &Window| BARS.map(|name| is_shown(window, name));
    let plus = |window: &Window| {
        let mut grips = window.state().tools().grips().iter();
        grips.any(|(grip, _)| matches!(grip, Grip::Device(_)))
    };
    for size in [[900.0, 700.0], [1280.0, 800.0]] {
        let mut window = sized(size, planche());
        enter(&mut window);
        for to in [Key::Home, Key::ArrowDown, Key::ArrowDown] {
            window.key_press(to);
            for _ in 0..40 {
                window.step();
                assert_eq!(bars(&window), [false, false], "{size:?} {to:?}");
                assert!(!plus(&window), "{size:?} {to:?}");
            }
            settle(&mut window);
            assert!(!window.state().session().selection().is_empty());
        }
        key(&mut window, Key::Home);
        settle(&mut window);
        click_on(&mut window, "SW-Core");
        calm(&mut window);
        assert_eq!(names_chosen(&window), ["SW-Core"]);
        assert_eq!(bars(&window), [true, false], "{size:?}");
        assert!(plus(&window), "{size:?}");
        window
            .ctx
            .memory_mut(|memory| memory.request_focus(egui::Id::unique("Points de la revue")));
        window.run();
        key(&mut window, Key::Home);
        key(&mut window, Key::ArrowDown);
        settle(&mut window);
        assert_eq!(bars(&window), [false, false], "{size:?}");
        let session = window.state().session();
        let cable = session.selection()[0].clone();
        let [a, b] = session.ends(&cable).unwrap();
        let on = pos2(
            (a.x + (b.x - a.x) * 0.25) as f32,
            (a.y + (b.y - a.y) * 0.25) as f32,
        );
        click(&mut window, on, Modifiers::NONE);
        assert_eq!(window.state().session().selection(), [cable], "{size:?}");
        calm(&mut window);
        assert_eq!(bars(&window), [false, true], "{size:?}");
    }
}

/// Après un changement, rien ne reste de ce qui n'est peut-être plus vrai : ni « Rien trouvé », ni le pied.
#[test]
fn rien_d_ancien_ne_se_lit() {
    for size in [[470.0, 540.0], [1280.0, 800.0]] {
        let mut window = sized(size, fair());
        enter(&mut window);
        assert!(read(&window).contains("quatre choses") && !read(&window).contains("pas vérifiées"));
        let all = |window: &Window| {
            let nodes = window.root().children_recursive();
            let texts = nodes.flat_map(|node| {
                let node = node.accesskit_node();
                [node.label(), node.value()]
            });
            texts.flatten().collect::<Vec<_>>().join(" ")
        };
        let internet = id(&window, "Internet");
        window.state_mut().session_mut().select(Some(internet));
        window.state_mut().session_mut().delete_selection().unwrap();
        for _ in 0..12 {
            window.step();
            assert!(!all(&window).contains("Rien trouvé"), "{size:?} {}", all(&window));
            assert!(read(&window).contains(texts::BUSY), "{size:?}");
        }
        wait(&mut window);
        assert!(read(&window).contains("Rien trouvé.") && read(&window).contains("pas vérifiées"));

        // Une liste reste, sans son pied.
        let mut window = sized(size, without_internet());
        enter(&mut window);
        assert!(read(&window).contains("pas vérifiées"));
        let shown = said(&window);
        nudge(&mut window);
        for _ in 0..12 {
            window.step();
            assert_eq!(said(&window), shown, "{size:?}");
            let read = read(&window);
            assert!(
                !read.contains("pas vérifiées") && !read.contains("cherche seulement"),
                "{read}"
            );
        }
        wait(&mut window);
        assert!(read(&window).contains("pas vérifiées"));
    }
}

/// Glisser un équipement change le schéma au milieu d'une image : celle-là ne dit déjà plus « Rien trouvé ».
#[test]
fn rien_d_ancien_ne_se_lit_apres_un_glissement() {
    let mut window = sized([1280.0, 800.0], fair());
    enter(&mut window);
    let before = document(&window);
    assert!(read(&window).contains("Rien trouvé."));
    let (from, to) = (at(&window, "FW-1"), at(&window, "FW-1") + vec2(48.0, 0.0));
    super::modify::drag(&mut window, from, to);
    window.event(button(PointerButton::Primary, to, false));
    for _ in 0..12 {
        window.step();
        if !Arc::ptr_eq(&before, &document(&window)) {
            let nodes = window.root().children_recursive();
            let texts = nodes.flat_map(|node| {
                let node = node.accesskit_node();
                [node.label(), node.value()]
            });
            let all = texts.flatten().collect::<Vec<_>>().join(" ");
            assert!(!all.contains("Rien trouvé"), "{all}");
        }
    }
    assert!(!Arc::ptr_eq(&before, &document(&window)));
    wait(&mut window);
    assert!(read(&window).contains("Rien trouvé."));
}

/// Un schéma dont une partie est sur une autre page : la revue dit qu'elle ne voit que celle-ci.
#[test]
fn une_page_parmi_d_autres_se_dit() {
    for size in [[470.0, 540.0], [1280.0, 800.0]] {
        let mut device = plain("SW-1");
        device.interfaces.push(Interface {
            wired_elsewhere: true,
            ..Interface::new(ObjectId::new("p"), "1")
        });
        let mut window = sized(size, Document::new("Page", vec![device], Vec::new()).unwrap());
        enter(&mut window);
        let read = read(&window);
        assert!(read.contains(texts::PART), "{size:?} {read}");
        assert!(
            read.contains("il n'y en a pas sur cette page.") && !read.contains("Ajoutez-le"),
            "{read}"
        );
    }
}

/// La planche, le second étage seul sur sa page : le câble en cause part du cœur par un renvoi, et l'adresse est des deux côtés.
fn apart(window: &mut Window) {
    let show = |objects, on| {
        let from = 0;
        Command::Pages(PageCommand::Show { objects, from, on })
    };
    let objects = ["SW-Etage2", "PC-201"].map(|name| id(window, name)).to_vec();
    let session = window.state_mut().session_mut();
    session.play(&show(objects.clone(), None)).unwrap().unwrap();
    session.go_to_page(0);
    session.play(&Command::Delete { objects }).unwrap().unwrap();
    settle(window);
}

/// D'une page à l'autre, les numéros du plan sont ceux de la liste, posés sur ce que l'on voit : rien ne reste de l'autre page, et un câble
/// qui en part a le sien sur son renvoi.
#[test]
fn les_numeros_suivent_la_page_que_l_on_regarde() {
    let mut window = sized([1280.0, 800.0], planche());
    apart(&mut window);
    enter(&mut window);
    let points = said(&window);
    for step in 0..3 {
        let page = window.state().session().page();
        let exit = {
            let session = window.state().session();
            let mut exits = 0..session.sheet().beyond().unwrap().leads.len();
            let blamed = exits.find(|rank| {
                let text = session.exit_hint(*rank).unwrap();
                text.contains("SW-Etage2") || text.contains("SW-Core")
            });
            session.plan().exit(blamed.unwrap()).unwrap().clone()
        };
        let session = window.state_mut().session_mut();
        let size = session.size();
        session.set_view(View {
            zoom: 1.0,
            origin: kyf_scene::Point::new(exit.from.x - size.x / 2.0, exit.from.y - size.y / 2.0),
        });
        settle(&mut window);
        let view = window.state().session().view();
        let trace = view.exit(&exit, true).path;
        let trace: Vec<egui::Pos2> = trace
            .points()
            .map(|point| view.to_screen(point))
            .map(|point| egui::pos2(point.x as f32, point.y as f32))
            .collect();
        let on_exit = egui::Rect::from_points(&trace).expand(2.0);
        let found = marks(&window);
        let case = format!("étape {step}, page {page} : {on_exit:?} {found:?}");
        assert!(!found.is_empty() && found.len() <= points.len(), "{case}");
        assert!(
            found.iter().any(|(_, place)| on_exit.contains(place.center())),
            "{case}"
        );
        assert_eq!(said(&window), points, "{case} : la liste est celle du schéma");
        let pressed = if page == 0 { Key::PageDown } else { Key::PageUp };
        window.key_press_modifiers(Modifiers::COMMAND, pressed);
        wait(&mut window);
        assert_eq!(window.state().session().page(), 1 - page);
        assert!(is_shown(&window, REVIEW), "la revue reste ouverte");
    }
}

/// Elle part avec ce qu'elle montrait : pas une image où la liste est déjà vide.
#[test]
fn elle_ne_se_vide_pas_avant_de_partir() {
    for (modifiers, press) in [(Modifiers::NONE, Key::Escape), (Modifiers::ALT, Key::Enter)] {
        let mut window = sized([1280.0, 800.0], planche());
        enter(&mut window);
        key(&mut window, Key::Space);
        settle(&mut window);
        // L'appui seul : chaque événement a son image, et c'est la première qui compte.
        window.event(Event::Key {
            key: press,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        });
        for _ in 0..10 {
            window.step();
            assert!(!read(&window).contains(texts::BUSY), "{press:?}");
            assert!(
                !is_shown(&window, REVIEW) || !said(&window).is_empty(),
                "{press:?}"
            );
        }
    }
}

/// Annuler un changement ne la ferme pas : elle se remet à jour.
#[test]
fn annuler_la_remet_a_jour() {
    let mut window = sized([1280.0, 800.0], planche());
    enter(&mut window);
    assert_eq!(said(&window).len(), 3);
    let pc = id(&window, "PC-201");
    window.state_mut().session_mut().select(Some(pc));
    window.state_mut().session_mut().delete_selection().unwrap();
    wait(&mut window);
    assert!(said(&window).len() < 3);
    window.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    window.run();
    wait(&mut window);
    assert_eq!(said(&window).len(), 3);
}

#[cfg(windows)]
mod images {
    use super::*;
    use std::path::PathBuf;
    use std::sync::PoisonError;

    #[test]
    #[ignore = "ne contrôle rien : à lancer avec --ignored pour regarder les images"]
    fn ecrire_la_revue() {
        let folder = std::env::var_os("KYFTOPO_CAPTURES").map(PathBuf::from).unwrap();
        let _turn = crate::images::TURN.lock().unwrap_or_else(PoisonError::into_inner);
        std::fs::create_dir_all(&folder).unwrap();
        type Act = fn(&mut Window);
        let scenes: [(&str, Act); 11] = [
            ("9-adresses", |window| {
                window.state_mut().session_mut().fit(Default::default());
                enter(window);
                key(window, Key::End);
            }),
            ("10-plusieurs", |window| {
                let core = |device: &mut Device| device.address = Some("10.0.10.101/24".to_owned());
                put(window, changed(&planche(), "SW-Core", core));
                zoom(window, 0.6);
                enter(window);
                key(window, Key::Home);
            }),
            ("11-vide-legende", |window| {
                put(window, Document::new("Vide", Vec::new(), Vec::new()).unwrap());
                unfold(window);
                enter(window);
            }),
            ("1-ouverte", enter),
            ("2-choisie", |window| {
                enter(window);
                key(window, Key::ArrowDown);
            }),
            ("3-rien", |window| {
                let alone = Document::new("Seul", vec![plain("SW-1")], Vec::new()).unwrap();
                put(window, alone);
                enter(window);
            }),
            ("4-vide", |window| {
                put(window, Document::new("Vide", Vec::new(), Vec::new()).unwrap());
                enter(window);
            }),
            ("5-sans-internet", |window| {
                put(window, without_internet());
                enter(window);
                key(window, Key::End);
            }),
            ("7-juste", |window| {
                put(window, fair());
                window.state_mut().session_mut().fit(Default::default());
                enter(window);
            }),
            ("8-lecture-seule", |window| {
                window.state_mut().session_mut().freeze(true);
                enter(window);
                key(window, Key::ArrowDown);
            }),
            ("6-legende", |window| {
                unfold(window);
                enter(window);
                key(window, Key::ArrowDown);
            }),
        ];
        let only = std::env::var("KYFTOPO_SCENE").unwrap_or_default();
        for (theme, tone) in [
            (Theme::Light, "clair"),
            (Theme::Dark, "fonce"),
            (Theme::Dark, "contraste"),
        ] {
            for size in [
                [470.0, 540.0],
                [620.0, 540.0],
                [900.0, 700.0],
                [1280.0, 800.0],
                [3440.0, 1440.0],
            ] {
                for (name, act) in scenes {
                    let file = format!("{name}-{tone}-{}x{}.png", size[0], size[1]);
                    if !only.split(',').all(|part| file.contains(part)) {
                        continue;
                    }
                    let mut window = with(builder(theme, size, 1.0).wgpu(), planche());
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
