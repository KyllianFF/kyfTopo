//! Le tiroir d'un câble, et « Réunir en agrégat… » depuis le plan, le menu et les ports (planche 2M).

use super::add::{letters, message};
use super::modify::{click, focused, names_chosen};
use super::page_list::{open_list, row};
use super::ports::{click_on, id, key};
use super::properties::{
    DRAWER, alt_enter, calm, enter, is_open, retype, said, sized, tab, title, undo, value, wide,
};
use super::swap::{choose, link, port};
use super::*;
use kyf_app::focus::Target;
use kyf_app::model::{Document, Lacp, Medium, PortMode};
use kyf_app::session::Session;
use kyf_app::{Command, PageCommand};

const UNTAGGED: &str = "VLAN non tagué";
const TAGGED: &str = "VLAN tagués";
const SPEED: &str = "Débit nominal (Mbit/s)";
const UNITE: &str = "Réunir en agrégat…";
const NOW: &str = "Réunir";

pub(crate) fn document(window: &Window) -> Document {
    window.state().session().document().clone()
}

pub(crate) fn put(window: &mut Window, document: Document) {
    *window.state_mut().session_mut() = Session::new(document);
    settle(window);
    window.key_press_modifiers(Modifiers::COMMAND, Key::Num1);
    settle(window);
}

/// Le câble du cœur à cet étage dans le tiroir, clavier au premier bout.
pub(crate) fn cable(window: &mut Window, to: &str) {
    choose(window, "SW-Core", to);
    alt_enter(window);
    assert!(is_open(window), "{to}");
}

/// Un second câble du cœur au premier étage, pareil au premier.
pub(crate) fn twin(window: &mut Window) {
    let before = document(window);
    let ids = ["SW-Core", "SW-Etage1"].map(|name| id(window, name));
    let known = before.links().iter().find(|link| {
        let ends = [&link.a.device, &link.b.device];
        ids.iter().all(|id| ends.contains(&id))
    });
    let mut link = known.unwrap().clone();
    link.id = ObjectId::new("double");
    let wired = |port: &ObjectId, device: &ObjectId| {
        let mut ends = before.links().iter().flat_map(|link| [&link.a, &link.b]);
        ends.any(|end| end.device == *device && end.interface.as_ref() == Some(port))
    };
    let mut devices = before.devices().to_vec();
    for end in [&mut link.a, &mut link.b] {
        let device = devices.iter_mut().find(|device| device.id == end.device).unwrap();
        let mut ports = device.interfaces.iter();
        let model = ports
            .find(|port| Some(&port.id) == end.interface.as_ref())
            .unwrap()
            .clone();
        let free = device
            .interfaces
            .iter_mut()
            .find(|port| !wired(&port.id, &end.device));
        let free = free.unwrap();
        (free.speed, free.vlans) = (model.speed, model.vlans);
        end.interface = Some(free.id.clone());
    }
    let links = before.links().iter().cloned().chain([link]).collect();
    let next = Document::new("Réseau du siège", devices, links).unwrap();
    let next = next
        .with_cabling(before.cabling())
        .with_labels(before.labels())
        .with_vlans(before.vlans().to_vec())
        .unwrap();
    put(window, next);
}

/// Les deux câbles de l'étage, choisis.
fn pair(window: &mut Window) -> Vec<ObjectId> {
    let ids = ["SW-Core", "SW-Etage1"].map(|name| id(window, name));
    let links = document(window);
    let links = links.links().iter().filter(|link| {
        let ends = [&link.a.device, &link.b.device];
        ids.iter().all(|id| ends.contains(&id))
    });
    let links: Vec<_> = links.map(|link| link.id.clone()).collect();
    assert_eq!(links.len(), 2);
    window.state_mut().session_mut().select_only(links.clone());
    settle(window);
    links
}

/// Le tiroir des deux câbles.
pub(crate) fn both(window: &mut Window) -> Vec<ObjectId> {
    twin(window);
    let links = pair(window);
    alt_enter(window);
    links
}

pub(crate) fn find<'a>(window: &'a Window, role: Role, name: &str) -> Option<egui_kittest::Node<'a>> {
    let mut own = window.query_all_by_role(role);
    own.find(|node| {
        let node = node.accesskit_node();
        let own = node
            .label()
            .filter(|own| !own.is_empty())
            .or_else(|| node.value());
        own.as_deref() == Some(name) && node.raw_bounds().is_some()
    })
}

/// Appuie dans le tiroir, après l'avoir fait défiler jusque-là.
#[track_caller]
pub(crate) fn press(window: &mut Window, role: Role, name: &str) {
    if find(window, role, name).is_none() {
        // Hors de la vue, il n'a pas de place, mais il se laisse amener.
        {
            let mut all = window.query_all_by_role(role);
            let node = all.find(|node| node.accesskit_node().label().as_deref() == Some(name));
            assert!(node.is_some(), "{name} n'y est pas");
            node.unwrap().scroll_to_me();
        }
        window.run();
        settle(window);
    }
    let place = find(window, role, name).unwrap().rect();
    click(window, place.center(), Modifiers::NONE);
    window.run();
    settle(window);
}

fn is_grey(window: &Window, name: &str) -> bool {
    find(window, Role::Button, name)
        .unwrap()
        .accesskit_node()
        .is_disabled()
}

pub(crate) fn shown(window: &Window, text: &str) -> bool {
    window.query_all_by_label_contains(text).next().is_some()
}

/// Un libellé entier, et non un nœud qui le contient.
pub(crate) fn says(window: &Window, text: &str) -> bool {
    let mut all = window.query_all_by_label(text);
    all.any(|node| node.accesskit_node().role() != Role::TextInput)
}

fn vlans(window: &Window, name: &str) -> (Option<PortMode>, String, String) {
    let Some(own) = port(window, name).and_then(|port| port.vlans) else {
        return (None, String::new(), String::new());
    };
    let untagged = own.untagged.map(|number| number.to_string());
    let tagged = own.tagged.map(|list| list.to_string());
    (
        Some(own.mode),
        untagged.unwrap_or_default(),
        tagged.unwrap_or_default(),
    )
}

/// Un clic sur un câble l'ouvre là où il a la place, avec sa petite barre ; en bas d'une fenêtre étroite, il faut le demander.
#[test]
fn un_clic_sur_un_cable_ouvre_son_tiroir() {
    for (size, opens) in [
        ([470.0, 540.0], false),
        ([1280.0, 800.0], true),
        ([3440.0, 1440.0], true),
    ] {
        let mut window = sized(size, Sample::Siege);
        choose(&mut window, "SW-Core", "SW-Etage2");
        let own = link(&window).id;
        let ends = window.state().session().ends(&own).unwrap();
        window.state_mut().session_mut().select(None);
        window.run();
        let [from, to] = ends.map(|end| pos2(end.x as f32, end.y as f32));
        let mut spots = (4..28).flat_map(|x| (4..28).map(move |y| vec2(x as f32, y as f32) / 32.0));
        let near = spots.find_map(|part| {
            let spot = from + (to - from) * part;
            window.event(Event::PointerMoved(spot));
            window.run();
            let session = window.state().session();
            let Some(Target::Cable(rank)) = session.hovered() else {
                return None;
            };
            (session.document().links()[rank].id == own).then_some(spot)
        });
        click(&mut window, near.unwrap(), Modifiers::NONE);
        calm(&mut window);
        assert_eq!(window.state().session().selection(), [own], "{size:?}");
        assert_eq!(is_open(&window), opens, "{size:?}");
        alt_enter(&mut window);
        assert!(
            title(&window).starts_with("Câble, Fibre multimode"),
            "{}",
            title(&window)
        );
        assert_eq!(is_shown(&window, "Câble choisi"), size[0] > 620.0);
        assert_eq!(focused(&window).as_deref(), Some("Aller à SW-Core"));
        key(&mut window, Key::Escape);
        assert!(!is_open(&window));
    }
}

/// Les deux bouts d'abord, puis les VLAN et leurs noms, le support, le débit et le tracé. Rien de ce qui viendra plus tard.
#[test]
fn le_tiroir_montre_le_cable_entier() {
    let mut window = wide();
    cable(&mut window, "SW-Etage2");
    let tops: Vec<f32> = [
        (Role::Link, "Aller à SW-Core"),
        (Role::Link, "Aller à SW-Etage2"),
        (Role::RadioButton, "Trunk"),
        (Role::TextInput, UNTAGGED),
        (Role::Label, "10 Bureaux"),
        (Role::Button, "Support physique : Fibre multimode"),
        (Role::TextInput, SPEED),
        (Role::RadioButton, "Du schéma"),
    ]
    .into_iter()
    .map(|(role, name)| {
        let node = find(&window, role, name);
        assert!(node.is_some(), "{name}");
        node.unwrap().rect().top()
    })
    .collect();
    assert!(tops.is_sorted(), "{tops:?}");
    assert_eq!(value(&window, TAGGED), "10,30,99");
    assert!(says(&window, "30 Téléphonie") && says(&window, "99 Gestion"));
    assert!(find(&window, Role::Link, "VLAN du schéma…").is_some());
    for later in ["Repérage", "Négociation", "Voir où il passe"] {
        assert!(!shown(&window, later), "{later}");
    }
}

/// Une seule saisie règle les deux bouts, en un pas ; un refus garde le texte et dit pourquoi.
#[test]
fn les_vlan_se_reglent_aux_deux_bouts() {
    let mut window = wide();
    cable(&mut window, "SW-Etage2");
    let before = document(&window);
    enter(&mut window, TAGGED);
    retype(&mut window, "10,40,4095");
    key(&mut window, Key::Enter);
    assert_eq!(said(&window, TAGGED), "4095 : un VLAN va de 1 à 4094.");
    assert_eq!(value(&window, TAGGED), "10,40,4095");
    assert_eq!(document(&window), before);
    retype(&mut window, "10,40");
    key(&mut window, Key::Enter);
    settle(&mut window);
    for name in ["SW-Core", "SW-Etage2"] {
        assert_eq!(vlans(&window, name).2, "10,40", "{name}");
    }
    undo(&mut window);
    // Un numéro répété ne s'écrit qu'une fois : la liste se range, aux deux bouts.
    enter(&mut window, TAGGED);
    retype(&mut window, "10,10,9-11");
    key(&mut window, Key::Enter);
    settle(&mut window);
    for name in ["SW-Core", "SW-Etage2"] {
        assert_eq!(vlans(&window, name).2, "9-11", "{name}");
    }
    assert_eq!(value(&window, TAGGED), "9-11");
    undo(&mut window);
    assert_eq!(document(&window), before);
    press(&mut window, Role::RadioButton, "Hybride");
    for name in ["SW-Core", "SW-Etage2"] {
        assert_eq!(vlans(&window, name).0, Some(PortMode::Hybrid), "{name}");
    }
    undo(&mut window);
    assert_eq!(document(&window), before);
    assert!(!window.state().session().can_undo());
}

/// Une saisie commencée se garde quand on va ailleurs, et Échap la rend.
#[test]
fn la_saisie_d_un_cable_se_garde_comme_les_autres() {
    let mut window = wide();
    cable(&mut window, "SW-Etage2");
    let speed = value(&window, SPEED);
    enter(&mut window, SPEED);
    retype(&mut window, "2500");
    key(&mut window, Key::Escape);
    assert!(is_open(&window));
    assert_eq!(value(&window, SPEED), speed);
    assert!(!window.state().session().can_undo());
    retype(&mut window, "2500");
    let own = link(&window).id;
    click_on(&mut window, "PC-101");
    calm(&mut window);
    let speed = window.state().session().link(&own).unwrap().speed;
    assert_eq!(speed.map(|speed| speed.mbits()), Some(2_500));
    assert!(title(&window).contains("PC-101"), "{}", title(&window));
}

/// Deux bouts différents : le champ est vide, la phrase les dit, et passer dans le champ ne change rien.
#[test]
fn deux_bouts_differents_le_disent() {
    let mut window = wide();
    choose(&mut window, "SW-Core", "SW-Etage2");
    let own = link(&window);
    let before = document(&window);
    let mut devices = before.devices().to_vec();
    let end = devices
        .iter_mut()
        .find(|device| device.id == own.b.device)
        .unwrap();
    let port = end.interfaces.iter_mut();
    let port = port
        .into_iter()
        .find(|port| Some(&port.id) == own.b.interface.as_ref())
        .unwrap();
    let list = kyf_app::model::VlanList::parse("10,99").unwrap();
    port.vlans.as_mut().unwrap().tagged = Some(list);
    let next = Document::new("Différents", devices, before.links().to_vec()).unwrap();
    put(&mut window, next.with_vlans(before.vlans().to_vec()).unwrap());
    cable(&mut window, "SW-Etage2");
    let start = document(&window);
    assert_eq!(value(&window, TAGGED), "");
    assert!(shown(&window, "Différents : ") && says(&window, "Écrire ici règle les deux bouts."));
    enter(&mut window, TAGGED);
    key(&mut window, Key::Tab);
    assert_eq!(document(&window), start);
    for blank in [" ", ",", "\u{a0}"] {
        enter(&mut window, TAGGED);
        letters(&mut window, blank);
        key(&mut window, Key::Tab);
        settle(&mut window);
        assert_eq!(document(&window), start, "{blank:?} n'efface pas les deux bouts");
    }
    enter(&mut window, TAGGED);
    letters(&mut window, "20");
    key(&mut window, Key::Enter);
    settle(&mut window);
    for name in ["SW-Core", "SW-Etage2"] {
        assert_eq!(vlans(&window, name).2, "20", "{name}");
    }
    assert!(!shown(&window, "Différents : "));
}

/// Un bout sans port : les VLAN attendent, le reste se règle. « Choisir… » ouvre la liste des ports déjà construite.
#[test]
fn sans_port_le_support_et_le_trace_se_reglent() {
    let mut window = wide();
    choose(&mut window, "SW-Core", "SW-Etage2");
    let own = link(&window).id;
    let before = document(&window);
    let mut links = before.links().to_vec();
    let bare = links.iter_mut().find(|link| link.id == own).unwrap();
    bare.b.interface = None;
    put(
        &mut window,
        Document::new("Sans port", before.devices().to_vec(), links).unwrap(),
    );
    cable(&mut window, "SW-Etage2");
    assert!(says(&window, "Choisissez d'abord un port à chaque bout."));
    assert!(find(&window, Role::TextInput, TAGGED).is_none());
    press(&mut window, Role::RadioButton, "Courbe");
    assert!(link(&window).shape.is_some());
    press(&mut window, Role::RadioButton, "Du schéma");
    assert!(link(&window).shape.is_none());
    press(&mut window, Role::Button, "Support physique : Fibre multimode");
    press(&mut window, Role::MenuItemRadio, "Cuivre (Ethernet)");
    assert_eq!(link(&window).medium, Medium::Copper);
}

/// Le bouton d'un port montre ses ports sur le plan ; refermés, le clavier revient au bouton du tiroir.
#[test]
fn le_port_d_un_bout_se_change_depuis_le_tiroir() {
    for size in [[470.0, 700.0], [1280.0, 800.0]] {
        let mut window = sized(size, Sample::Siege);
        cable(&mut window, "SW-Etage2");
        let name = port(&window, "SW-Core").unwrap().name;
        let own = format!("Port de SW-Core : {name}");
        key(&mut window, Key::Tab);
        // Le nom de l'équipement, puis son port.
        assert_eq!(focused(&window).as_deref(), Some(&*own), "{size:?}");
        key(&mut window, Key::Enter);
        settle(&mut window);
        assert!(window.state().tools().swaps().is_some(), "{size:?}");
        let list = area(&window, "Ports");
        assert!(window.ctx.content_rect().contains_rect(list), "{size:?} {list:?}");
        key(&mut window, Key::Escape);
        settle(&mut window);
        assert!(window.state().tools().swaps().is_none());
        assert!(is_open(&window), "{size:?}");
        assert_eq!(focused(&window).as_deref(), Some(&*own), "{size:?}");
    }
}

/// Le nom d'un bout mène à son équipement.
#[test]
fn le_nom_d_un_bout_mene_a_l_equipement() {
    let mut window = wide();
    cable(&mut window, "SW-Etage2");
    press(&mut window, Role::Link, "Aller à SW-Etage2");
    assert_eq!(names_chosen(&window), ["SW-Etage2"]);
    assert!(title(&window).contains("SW-Etage2"));
}

/// Deux câbles se réunissent aux deux bouts, en un seul pas que Ctrl+Z défait. En bas aussi.
#[test]
fn deux_cables_se_reunissent_depuis_le_tiroir() {
    for size in [[470.0, 540.0], [700.0, 700.0], [900.0, 700.0], [1280.0, 800.0]] {
        let mut window = sized(size, Sample::Siege);
        both(&mut window);
        let before = document(&window);
        assert!(
            title(&window).contains("2 câbles, SW-Core — SW-Etage1"),
            "{}",
            title(&window)
        );
        let drawer = area(&window, DRAWER);
        assert!(drawer.height() > 200.0, "{size:?} {drawer:?}");
        press(&mut window, Role::Button, UNITE);
        assert_eq!(focused(&window).as_deref(), Some("Nom sur SW-Core"), "{size:?}");
        assert_eq!(value(&window, "Nom sur SW-Etage1"), "Po1");
        retype(&mut window, "Po5");
        press(&mut window, Role::Button, NOW);
        let now = document(&window);
        let names: Vec<_> = now.aggregates().iter().map(|one| &*one.name).collect();
        assert_eq!(names.len(), 2, "{size:?}");
        assert!(names.contains(&"Po5") && names.contains(&"Po1"));
        assert!(message(&window).contains("Agrégats"), "{}", message(&window));
        assert!(!shown(&window, "Nom sur "));
        assert!(shown(&window, "Réunis dans "));
        undo(&mut window);
        assert_eq!(document(&window), before, "{size:?}");
        assert!(!window.state().session().can_undo());
    }
}

/// Ce que dit un agrégat dont la négociation n'est pas connue.
const UNSAID: &str = "Non précisé";

fn is_on(window: &Window, name: &str) -> bool {
    // Même défilé plus loin, dans un tiroir bas.
    let node = window.get_by_role_and_label(Role::RadioButton, name);
    node.accesskit_node().toggled() == Some(egui::accesskit::Toggled::True)
}

fn lacps(window: &Window) -> [Option<Lacp>; 2] {
    let all = document(window);
    ["SW-Core", "SW-Etage1"].map(|name| {
        let device = id(window, name);
        let mut own = all.aggregates().iter().filter(|one| one.device == device);
        own.next().unwrap().lacp
    })
}

/// Rien n'est affirmé d'office. « LACP », actif aux deux bouts, ou « Statique » se choisit avant ; chaque bout se règle après, un pas chacun.
#[test]
fn la_negociation_se_choisit_avant_et_se_regle_apres() {
    for size in [[470.0, 540.0], [1280.0, 800.0]] {
        for (choice, wanted) in [
            (None, None),
            (Some("LACP"), Some(Lacp::Active)),
            (Some("Statique"), Some(Lacp::Static)),
        ] {
            let mut window = sized(size, Sample::Siege);
            twin(&mut window);
            let start = document(&window);
            let names = twins_of_core(&window);
            pair(&mut window);
            alt_enter(&mut window);
            press(&mut window, Role::Button, UNITE);
            assert!(is_on(&window, UNSAID) && !is_on(&window, "LACP") && !is_on(&window, "Statique"));
            if let Some(choice) = choice {
                press(&mut window, Role::RadioButton, choice);
                assert!(is_on(&window, choice) && !is_on(&window, UNSAID));
                assert_eq!(document(&window), start, "rien ne se crée encore");
            }
            press(&mut window, Role::Button, NOW);
            assert_eq!(lacps(&window), [wanted; 2], "{size:?}");
            undo(&mut window);
            assert_eq!(document(&window), start, "{size:?}");
            // Depuis les ports, la même question ; puis l'agrégat déplié.
            chosen_ports(&mut window, &names.iter().map(|name| &**name).collect::<Vec<_>>());
            press(&mut window, Role::Button, UNITE);
            if let Some(choice) = choice {
                press(&mut window, Role::RadioButton, choice);
            }
            press(&mut window, Role::Button, NOW);
            assert_eq!(lacps(&window), [wanted; 2], "{size:?}");
            let now = match choice {
                None => UNSAID,
                Some("LACP") => "LACP actif",
                Some(choice) => choice,
            };
            assert!(is_on(&window, now), "{now}");
            let made = document(&window);
            press(&mut window, Role::RadioButton, "LACP passif");
            assert_eq!(lacps(&window), [Some(Lacp::Passive), wanted], "{size:?}");
            assert!(is_on(&window, "LACP passif"));
            // On peut aussi revenir à ne rien dire.
            press(&mut window, Role::RadioButton, UNSAID);
            assert_eq!(lacps(&window), [None, wanted], "{size:?}");
            undo(&mut window);
            undo(&mut window);
            assert_eq!(document(&window), made, "{size:?}");
            window.state_mut().session_mut().freeze(true);
            settle(&mut window);
            press(&mut window, Role::RadioButton, "LACP passif");
            assert_eq!(document(&window), made, "lecture seule");
        }
    }
}

/// Une négociation d'une version plus récente se dit : aucun bouton n'est enfoncé, et rien ne la remplace avant un choix.
#[test]
fn une_negociation_plus_recente_se_dit() {
    const DETAILS: &[u8] = include_bytes!("../../../../testdata/format/format-1-details.kyftopo");
    const NEWER: &str = "Valeur d'une version plus récente";
    const ALL: [&str; 4] = ["LACP actif", "LACP passif", "Statique", UNSAID];
    for size in [[470.0, 700.0], [700.0, 700.0], [1280.0, 800.0]] {
        for choice in ALL {
            let mut window = sized(size, Sample::Siege);
            *window.state_mut().session_mut() = kyf_app::files::open(DETAILS).unwrap().session;
            settle(&mut window);
            window.state_mut().session_mut().select(Some(ObjectId::new("d0")));
            alt_enter(&mut window);
            tab(&mut window, "Ports");
            settle(&mut window);
            let row = |window: &Window, name: &str| {
                let all = window.query_all_by_role(Role::Button);
                let mut all = all.filter_map(|node| node.accesskit_node().label());
                all.find(|label| label.starts_with(name)).unwrap()
            };
            let title = row(&window, "Agrégats ");
            press(&mut window, Role::Button, &title);
            // Un agrégat dont la négociation se connaît n'en dit rien.
            let known = row(&window, "Agrégat Po2,");
            press(&mut window, Role::Button, &known);
            assert!(is_on(&window, "LACP passif") && !shown(&window, NEWER));
            let newer = row(&window, "Agrégat Po3,");
            press(&mut window, Role::Button, &newer);
            assert!(shown(&window, NEWER), "{size:?}");
            assert!(ALL.iter().all(|name| !is_on(&window, name)), "{size:?}");
            assert!(!window.state().session().can_undo());
            press(&mut window, Role::RadioButton, choice);
            assert!(
                is_on(&window, choice) && !shown(&window, NEWER),
                "{size:?} {choice}"
            );
            undo(&mut window);
            assert!(
                shown(&window, NEWER) && !is_on(&window, choice),
                "{size:?} {choice}"
            );
        }
    }
}

/// Le clavier : les flèches changent la négociation, Échap y referme la question, Entrée sur « Réunir » la garde.
#[test]
fn la_negociation_se_change_aux_fleches() {
    let mut window = wide();
    both(&mut window);
    press(&mut window, Role::Button, UNITE);
    for _ in 0..2 {
        key(&mut window, Key::Tab);
    }
    assert_eq!(focused(&window).as_deref(), Some(UNSAID));
    key(&mut window, Key::ArrowLeft);
    assert_eq!(focused(&window).as_deref(), Some("Statique"));
    assert!(is_on(&window, "Statique"));
    key(&mut window, Key::Escape);
    assert!(is_open(&window) && !shown(&window, "Nom sur "));
    assert!(document(&window).aggregates().is_empty());
}

/// Un nom pris ou vide se refuse sur place, le bouton grisé. Entrée crée, Échap referme la question puis le tiroir.
#[test]
fn la_question_se_refuse_et_se_referme_sans_rien_changer() {
    let mut window = wide();
    both(&mut window);
    let start = document(&window);
    press(&mut window, Role::Button, UNITE);
    retype(&mut window, " ");
    window.run();
    assert_eq!(said(&window, "Nom sur SW-Core"), "Un agrégat doit avoir un nom.");
    assert!(is_grey(&window, NOW));
    key(&mut window, Key::Enter);
    assert_eq!(document(&window), start);
    key(&mut window, Key::Escape);
    assert!(is_open(&window) && !shown(&window, "Nom sur "));
    assert_eq!(focused(&window).as_deref(), Some(UNITE));
    key(&mut window, Key::Enter);
    assert_eq!(value(&window, "Nom sur SW-Core"), "Po1");
    // Aller ailleurs abandonne la question.
    retype(&mut window, "Po9");
    click_on(&mut window, "SRV-Web");
    calm(&mut window);
    assert_eq!(names_chosen(&window), ["SRV-Web"]);
    assert_eq!(document(&window), start);
    pair(&mut window);
    window.run();
    assert!(!shown(&window, "Nom sur "));
    press(&mut window, Role::Button, UNITE);
    key(&mut window, Key::Enter);
    settle(&mut window);
    assert_eq!(document(&window).aggregates().len(), 2);
    assert!(
        message(&window).contains("Agrégat Po1 créé, avec 2 câbles."),
        "{}",
        message(&window)
    );
}

/// Ctrl+Z dans un nom proposé défait le schéma ; dans un nom tapé, il défait la frappe.
#[test]
fn ctrl_z_vise_la_frappe_puis_le_schema() {
    let mut window = wide();
    both(&mut window);
    let start = document(&window);
    let links = window.state().session().selection().to_vec();
    window.state_mut().session_mut().select(links.first().cloned());
    window.run();
    press(&mut window, Role::RadioButton, "Courbe");
    assert_ne!(document(&window), start);
    window.state_mut().session_mut().select_only(links);
    window.run();
    press(&mut window, Role::Button, UNITE);
    letters(&mut window, "x");
    undo(&mut window);
    assert_ne!(document(&window), start);
    assert_eq!(value(&window, "Nom sur SW-Core"), "Po1");
    undo(&mut window);
    assert_eq!(document(&window), start);
}

/// Tab, la croix et un autre onglet abandonnent la question : seuls Entrée et « Réunir » créent.
#[test]
fn quitter_la_question_ne_cree_rien() {
    for leave in 0..4 {
        let mut window = wide();
        twin(&mut window);
        let start = document(&window);
        if leave < 2 {
            pair(&mut window);
            alt_enter(&mut window);
        } else {
            let names = twins_of_core(&window);
            chosen_ports(&mut window, &names.iter().map(|name| &**name).collect::<Vec<_>>());
        }
        press(&mut window, Role::Button, UNITE);
        retype(&mut window, "Po7");
        match leave {
            0 => (0..3).for_each(|_| key(&mut window, Key::Tab)),
            1 | 2 => press(&mut window, Role::Button, "Fermer les propriétés"),
            _ => tab(&mut window, "Général"),
        }
        settle(&mut window);
        assert_eq!(document(&window), start, "{leave}");
        assert!(!window.state().session().can_undo(), "{leave}");
    }
}

/// Dans un agrégat, les VLAN du câble sont ceux de l'agrégat, aux deux bouts, et le tiroir le dit.
#[test]
fn un_cable_reuni_regle_ses_agregats() {
    let mut window = wide();
    let links = both(&mut window);
    press(&mut window, Role::Button, UNITE);
    press(&mut window, Role::Button, NOW);
    window.state_mut().session_mut().select_only([links[0].clone()]);
    window.run();
    assert!(says(
        &window,
        "Vaut pour les agrégats Po1 de SW-Core et Po1 de SW-Etage1."
    ));
    let before = document(&window);
    enter(&mut window, TAGGED);
    retype(&mut window, "10,20");
    key(&mut window, Key::Enter);
    settle(&mut window);
    for one in document(&window).aggregates() {
        let tagged = one.vlans.as_ref().and_then(|vlans| vlans.tagged.as_ref());
        assert_eq!(tagged.map(ToString::to_string).as_deref(), Some("10,20"));
    }
    undo(&mut window);
    assert_eq!(document(&window), before);
}

/// Contraste élevé : la bande est inversée, et son bouton plein et la négociation se lisent quand même.
#[test]
fn reunir_se_lit_dans_la_bande_en_contraste_eleve() {
    let app = App::with(Sample::Siege, "Carte d'essai".to_owned());
    let mut window = fresh(builder(Theme::Dark, [1280.0, 800.0], 1.0), app);
    theme::set_contrast(&window.ctx, true);
    settle(&mut window);
    twin(&mut window);
    let names = twins_of_core(&window);
    chosen_ports(&mut window, &names.iter().map(|name| &**name).collect::<Vec<_>>());
    press(&mut window, Role::Button, UNITE);
    for (role, name) in [
        (Role::Button, NOW),
        (Role::RadioButton, "LACP"),
        (Role::RadioButton, "Statique"),
        (Role::RadioButton, UNSAID),
    ] {
        let place = find(&window, role, name).unwrap().rect();
        let mut fill = None;
        let mut ink = None;
        for clipped in &window.output().shapes {
            match &clipped.shape {
                Shape::Rect(rect) if rect.rect.contains(place.center()) && rect.fill.a() == 255 => {
                    fill = Some(rect.fill);
                }
                Shape::Text(text) if text.galley.text() == name => {
                    ink = text.galley.job.sections.first().map(|part| part.format.color);
                    ink = text.override_text_color.or(ink);
                    if ink == Some(egui::Color32::PLACEHOLDER) {
                        ink = Some(text.fallback_color);
                    }
                }
                _ => {}
            }
        }
        assert!(
            fill.is_some() && ink.is_some() && fill != ink,
            "{name} {fill:?} {ink:?}"
        );
    }
}

/// Chaque raison se lit sous le bouton grisé.
#[test]
fn le_bouton_grise_dit_pourquoi() {
    let mut window = wide();
    let pick = |window: &mut Window, names: &[(&str, &str)]| {
        let mut all = Vec::new();
        for (a, b) in names {
            choose(window, a, b);
            all.push(link(window).id);
        }
        window.state_mut().session_mut().select_only(all);
        alt_enter(window);
    };
    pick(&mut window, &[("SW-Core", "SW-Etage1"), ("SW-Core", "SW-Etage2")]);
    assert!(title(&window).contains("2 câbles"));
    assert!(is_grey(&window, UNITE));
    assert!(says(
        &window,
        "Ces câbles ne relient pas les deux mêmes équipements."
    ));
}

/// Le clic droit propose la même chose, et ouvre la question.
#[test]
fn le_clic_droit_ouvre_la_question() {
    let mut window = wide();
    twin(&mut window);
    pair(&mut window);
    window.key_press_modifiers(Modifiers::SHIFT, Key::F10);
    window.run();
    let lines = window.query_all_by_role(Role::MenuItem);
    let lines: Vec<_> = lines.filter_map(|node| node.accesskit_node().label()).collect();
    assert_eq!(lines, [UNITE, "Propriétés", "Retirer"]);
    assert!(says(&window, "2 câbles"));
    press(&mut window, Role::MenuItem, UNITE);
    settle(&mut window);
    assert!(is_open(&window));
    assert_eq!(focused(&window).as_deref(), Some("Nom sur SW-Core"));
}

/// En lecture seule, tout se lit et rien ne se change.
#[test]
fn en_lecture_seule_rien_ne_se_reunit() {
    let mut window = wide();
    twin(&mut window);
    window.state_mut().session_mut().freeze(true);
    pair(&mut window);
    alt_enter(&mut window);
    let before = document(&window);
    assert!(is_grey(&window, UNITE) && shown(&window, "Lecture seule"));
    press(&mut window, Role::Button, UNITE);
    assert!(!shown(&window, "Nom sur "));
    cable(&mut window, "SW-Etage2");
    press(&mut window, Role::RadioButton, "Accès");
    enter(&mut window, TAGGED);
    letters(&mut window, "20");
    key(&mut window, Key::Enter);
    assert_eq!(document(&window), before);
    key(&mut window, Key::Escape);
    window.key_press_modifiers(Modifiers::SHIFT, Key::F10);
    window.run();
    assert_eq!(document(&window), before);
}

/// L'onglet Ports du cœur, ces ports choisis dans la façade.
fn chosen_ports(window: &mut Window, names: &[&str]) {
    let own = id(window, "SW-Core");
    window.state_mut().session_mut().select(Some(own));
    alt_enter(window);
    tab(window, "Ports");
    settle(window);
    for name in names {
        let start = format!("Port {name},");
        let all = window.query_all_by_role(Role::ListBoxOption);
        let own = all.filter(|node| {
            let node = node.accesskit_node();
            node.label().is_some_and(|label| label.starts_with(&start)) && node.raw_bounds().is_some()
        });
        let place = own
            .map(|node| node.rect())
            .min_by(|a, b| a.top().total_cmp(&b.top()));
        click(window, place.unwrap().center(), Modifiers::COMMAND);
        window.run();
        settle(window);
    }
}

/// Les ports du cœur qui portent les deux câbles de l'étage.
fn twins_of_core(window: &Window) -> Vec<String> {
    let (all, core) = (document(window), id(window, "SW-Core"));
    let links = all.links().iter().filter(|link| {
        let other = [&link.a.device, &link.b.device];
        other.contains(&&core) && other.contains(&&id(window, "SW-Etage1"))
    });
    let ports = links.map(|link| if link.a.device == core { &link.a } else { &link.b });
    let device = all.device(&core).unwrap();
    let name = |end: &kyf_app::model::End| {
        let mut ports = device.interfaces.iter();
        let port = ports.find(|port| Some(&port.id) == end.interface.as_ref());
        port.unwrap().name.clone()
    };
    ports.map(name).collect()
}

/// Décochée, la case retire aussi de l'avis ce qui ne parle que de l'autre bout.
#[test]
fn l_avis_ne_parle_que_de_ce_qui_se_reunit() {
    let mut window = wide();
    twin(&mut window);
    let before = document(&window);
    let mut devices = before.devices().to_vec();
    let far = id(&window, "SW-Etage1");
    let double = before
        .links()
        .iter()
        .find(|link| link.id == ObjectId::new("double"))
        .unwrap();
    let end = [&double.a, &double.b]
        .into_iter()
        .find(|end| end.device == far)
        .unwrap();
    let device = devices.iter_mut().find(|device| device.id == far).unwrap();
    let port = device
        .interfaces
        .iter_mut()
        .find(|port| Some(&port.id) == end.interface.as_ref());
    port.unwrap().vlans = None;
    put(
        &mut window,
        Document::new("Siège", devices, before.links().to_vec()).unwrap(),
    );
    let names = twins_of_core(&window);
    let names: Vec<&str> = names.iter().map(|name| &**name).collect();
    chosen_ports(&mut window, &names);
    press(&mut window, Role::Button, UNITE);
    assert!(shown(&window, "VLAN différents"));
    let case = {
        let all = window.query_all_by_role(Role::CheckBox);
        let mut all = all.filter_map(|node| node.accesskit_node().label());
        all.find(|label| label.starts_with("Aussi sur SW-Etage1"))
            .unwrap()
    };
    press(&mut window, Role::CheckBox, &case);
    assert!(!shown(&window, "VLAN différents"));
    press(&mut window, Role::CheckBox, &case);
    assert!(shown(&window, "VLAN différents"));
}

/// Depuis les ports : un nom, la case de l'autre bout, puis l'agrégat se montre déplié en tête de l'onglet, et se défait.
#[test]
fn des_ports_se_reunissent_se_reglent_et_se_defont() {
    for (size, other) in [
        ([1280.0, 800.0], true),
        ([1280.0, 800.0], false),
        ([470.0, 700.0], true),
    ] {
        let mut window = sized(size, Sample::Siege);
        twin(&mut window);
        let start = document(&window);
        let names = twins_of_core(&window);
        let names: Vec<&str> = names.iter().map(|name| &**name).collect();
        chosen_ports(&mut window, &names[..1]);
        assert!(is_grey(&window, UNITE), "un seul port");
        chosen_ports(&mut window, &[]);
        chosen_ports(&mut window, &names[1..]);
        press(&mut window, Role::Button, UNITE);
        assert_eq!(focused(&window).as_deref(), Some("Nom de l'agrégat"), "{size:?}");
        if !other {
            let case = window.query_all_by_role(Role::CheckBox);
            let case = case.filter_map(|node| node.accesskit_node().label());
            let case: Vec<_> = case
                .filter(|label| label.starts_with("Aussi sur SW-Etage1"))
                .collect();
            press(&mut window, Role::CheckBox, &case[0]);
        }
        press(&mut window, Role::Button, NOW);
        let made = document(&window).aggregates().len();
        assert_eq!(made, if other { 2 } else { 1 }, "{size:?}");
        assert!(find(&window, Role::Button, UNITE).is_none());
        // Il est déplié, et le clavier y est.
        assert!(
            focused(&window).unwrap().starts_with("Agrégat Po1, 2 ports"),
            "{:?}",
            focused(&window)
        );
        enter(&mut window, "Nom");
        retype(&mut window, "Po12");
        key(&mut window, Key::Enter);
        assert!(shown(&window, "Agrégat Po12, 2 ports"));
        press(&mut window, Role::Button, "Défaire l'agrégat");
        assert!(
            message(&window).contains("Agrégat Po12 défait."),
            "{}",
            message(&window)
        );
        assert_eq!(document(&window).aggregates().len(), made - 1);
        for _ in 0..3 {
            undo(&mut window);
        }
        assert_eq!(document(&window), start, "{size:?}");
        assert!(!window.state().session().can_undo());
    }
}

/// Un port entre et sort depuis la liste, un pas chacun, sans la fermer.
#[test]
fn les_ports_d_un_agregat_changent_dans_sa_liste() {
    let mut window = wide();
    twin(&mut window);
    let names = twins_of_core(&window);
    chosen_ports(&mut window, &names.iter().map(|name| &**name).collect::<Vec<_>>());
    press(&mut window, Role::Button, UNITE);
    press(&mut window, Role::Button, NOW);
    let list = window.query_all_by_role(Role::Button);
    let list = list.filter_map(|node| node.accesskit_node().label());
    let list = list.filter(|label| label.starts_with("Ports de l'agrégat : "));
    let list: Vec<String> = list.collect();
    press(&mut window, Role::Button, &list[0]);
    let members = |window: &Window| {
        let (all, core) = (document(window), id(window, "SW-Core"));
        let mut own = all.aggregates().iter().filter(|one| one.device == core);
        own.next().unwrap().members.len()
    };
    let free = {
        let (all, core) = (document(&window), id(&window, "SW-Core"));
        let device = all.device(&core).unwrap();
        let wired = |port: &ObjectId| {
            let mut ends = all.links().iter().flat_map(|link| [&link.a, &link.b]);
            ends.any(|end| end.interface.as_ref() == Some(port) && end.device == core)
        };
        let port = device.interfaces.iter().find(|port| !wired(&port.id)).unwrap();
        port.name.clone()
    };
    press(&mut window, Role::ListBoxOption, &free);
    assert_eq!(members(&window), 3);
    press(&mut window, Role::ListBoxOption, &free);
    assert_eq!(members(&window), 2);
    press(&mut window, Role::ListBoxOption, &names[0]);
    assert_eq!(members(&window), 2, "le dernier couple ne se sépare pas");
}

/// Réunis, les câbles mènent à leur agrégat dans l'onglet Ports.
#[test]
fn des_cables_reunis_menent_a_leur_agregat() {
    let mut window = wide();
    let links = both(&mut window);
    press(&mut window, Role::Button, UNITE);
    press(&mut window, Role::Button, NOW);
    assert_eq!(window.state().session().selection(), links);
    press(&mut window, Role::Link, "Réunis dans Po1 de SW-Etage1.");
    assert_eq!(names_chosen(&window), ["SW-Etage1"]);
    assert!(
        focused(&window).unwrap().starts_with("Agrégat Po1, 2 ports"),
        "{:?}",
        focused(&window)
    );
}

/// La largeur d'un texte en gras, comme celui d'une part retenue.
fn strong_width(window: &Window, text: &str) -> f32 {
    window.ctx.fonts_mut(|fonts| {
        let font = theme::strong(theme::TEXT);
        let galley = fonts.layout_no_wrap(text.to_owned(), font, egui::Color32::WHITE);
        galley.size().x
    })
}

/// À toutes les tailles, rien de ce qui se touche ne sort du tiroir ni ne se recouvre, et chaque choix tient dans sa part.
#[test]
fn rien_ne_deborde_du_tiroir() {
    for size in [
        [470.0, 540.0],
        [620.0, 540.0],
        [700.0, 700.0],
        [900.0, 700.0],
        [1280.0, 800.0],
        [3440.0, 1440.0],
    ] {
        for scene in 0..4 {
            let mut window = sized(size, Sample::Siege);
            match scene {
                0 => cable(&mut window, "SW-Etage2"),
                1 => {
                    both(&mut window);
                    press(&mut window, Role::Button, UNITE);
                }
                _ => {
                    twin(&mut window);
                    let names = twins_of_core(&window);
                    chosen_ports(&mut window, &names.iter().map(|name| &**name).collect::<Vec<_>>());
                    press(&mut window, Role::Button, UNITE);
                }
            }
            if scene == 3 {
                // L'agrégat fait, avec ses quatre négociations.
                press(&mut window, Role::Button, NOW);
            }
            let drawer = area(&window, DRAWER);
            let inside = window.get_by(|node| {
                let label = node.label().unwrap_or_default();
                node.role() != Role::Heading && label.starts_with("Propriétés de ")
            });
            let roles = [Role::Button, Role::TextInput, Role::RadioButton, Role::CheckBox];
            for role in roles {
                for node in inside.query_all_by_role(role) {
                    if node.accesskit_node().raw_bounds().is_none() {
                        continue;
                    }
                    let (own, name) = (node.rect(), node.accesskit_node().label());
                    if !drawer.intersects(own) || own.height() <= 0.0 {
                        continue;
                    }
                    let is_in = own.left() >= drawer.left() && own.right() <= drawer.right() + 0.5;
                    assert!(
                        is_in || !drawer.contains(own.center()),
                        "{size:?} {scene} {name:?} {own:?}"
                    );
                    if role == Role::RadioButton {
                        let need = strong_width(&window, &name.unwrap_or_default()) + 6.0;
                        assert!(own.width() >= need, "{size:?} {scene} {own:?} : il faut {need}");
                    }
                }
            }
        }
    }
}

#[cfg(windows)]
mod images {
    use super::*;
    use std::path::PathBuf;
    use std::sync::PoisonError;

    type Act = fn(&mut Window);

    fn twins(window: &mut Window) {
        twin(window);
        let names = twins_of_core(window);
        chosen_ports(window, &names.iter().map(|name| &**name).collect::<Vec<_>>());
    }

    #[test]
    #[ignore = "ne contrôle rien : à lancer avec --ignored pour regarder les images"]
    fn ecrire_le_cable() {
        let folder = std::env::var_os("KYFTOPO_CAPTURES").map(PathBuf::from).unwrap();
        let _turn = crate::images::TURN.lock().unwrap_or_else(PoisonError::into_inner);
        std::fs::create_dir_all(&folder).unwrap();
        let scenes: [(&str, Act); 12] = [
            ("01-cable", |window| cable(window, "SW-Etage2")),
            ("02-refus", |window| {
                cable(window, "SW-Etage2");
                enter(window, TAGGED);
                retype(window, "10,40,4095");
                key(window, Key::Enter);
            }),
            ("03-support", |window| {
                cable(window, "SW-Etage2");
                press(window, Role::Button, "Support physique : Fibre multimode");
            }),
            ("04-port", |window| {
                cable(window, "SW-Etage2");
                let name = port(window, "SW-Core").unwrap().name;
                press(window, Role::Button, &format!("Port de SW-Core : {name}"));
            }),
            ("05-deux", |window| drop(both(window))),
            ("06-question", |window| {
                both(window);
                press(window, Role::Button, UNITE);
            }),
            ("07-reunis", |window| {
                both(window);
                press(window, Role::Button, UNITE);
                press(window, Role::Button, NOW);
            }),
            ("08-menu", |window| {
                twin(window);
                pair(window);
                window.key_press_modifiers(Modifiers::SHIFT, Key::F10);
            }),
            ("09-ports", twins),
            ("10-ports-question", |window| {
                twins(window);
                press(window, Role::Button, UNITE);
            }),
            ("11-agregat", |window| {
                twins(window);
                press(window, Role::Button, UNITE);
                press(window, Role::Button, NOW);
            }),
            ("12-lecture-seule", |window| {
                window.state_mut().session_mut().freeze(true);
                cable(window, "SW-Etage2");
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
                [700.0, 700.0],
                [900.0, 700.0],
                [1280.0, 800.0],
                [3440.0, 1440.0],
            ] {
                for (name, act) in scenes {
                    let file = format!("{name}-{tone}-{}x{}.png", size[0], size[1]);
                    if !only.split(',').all(|part| file.contains(part)) {
                        continue;
                    }
                    let app = App::with(Sample::Siege, "Carte d'essai".to_owned());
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

/// Le cœur seul sur la première page ; lui et le premier étage sur la seconde, reliés par deux câbles.
fn on_two_pages(window: &mut Window) {
    twin(window);
    let show = |objects, on| {
        let from = 0;
        Command::Pages(PageCommand::Show { objects, from, on })
    };
    let floor = id(window, "SW-Etage1");
    let both = vec![id(window, "SW-Core"), floor.clone()];
    let session = window.state_mut().session_mut();
    session.play(&show(both, None)).unwrap().unwrap();
    session.go_to_page(0);
    let objects = vec![floor];
    session.play(&Command::Delete { objects }).unwrap().unwrap();
    settle(window);
}

fn turn(window: &mut Window, pressed: Key) {
    window.key_press_modifiers(Modifiers::COMMAND, pressed);
    window.run();
    settle(window);
}

/// Changer de page : le tiroir ne parle plus du câble que l'on a quitté, et ce qui s'y tapait est gardé. Réunir, aller ailleurs puis
/// annuler ramène à la page où l'on avait réuni.
#[test]
fn le_tiroir_d_un_cable_et_la_reunion_suivent_la_page() {
    let mut window = wide();
    on_two_pages(&mut window);
    turn(&mut window, Key::PageDown);
    assert_eq!(window.state().session().page(), 1);
    let links = pair(&mut window);
    window.state_mut().session_mut().select(Some(links[0].clone()));
    settle(&mut window);
    alt_enter(&mut window);
    let about = title(&window);
    enter(&mut window, SPEED);
    retype(&mut window, "2500");
    open_list(&mut window);
    let place = row(&window, "Page 1").center();
    click(&mut window, place, Modifiers::NONE);
    window.run();
    settle(&mut window);
    assert_eq!(window.state().session().page(), 0);
    assert!(window.state().session().selection().is_empty());
    assert!(!is_open(&window) || title(&window) != about, "{about}");
    let kept = document(&window);
    let own = kept.links().iter().find(|link| link.id == links[0]).unwrap();
    assert_eq!(own.speed.map(kyf_app::model::Speed::mbits), Some(2_500));
    // Réunir sur la seconde page.
    turn(&mut window, Key::PageDown);
    pair(&mut window);
    if !is_open(&window) {
        alt_enter(&mut window);
    }
    press(&mut window, Role::Button, UNITE);
    press(&mut window, Role::Button, NOW);
    let united = document(&window);
    assert_eq!(united.aggregates().len(), kept.aggregates().len() + 2);
    turn(&mut window, Key::PageUp);
    undo(&mut window);
    settle(&mut window);
    assert_eq!(window.state().session().page(), 1, "là où il a été fait");
    assert!(document(&window) == kept);
}

/// Un câble qui quitte la page a son agrégat à l'autre bout sur une autre : « Régler » y mène.
#[test]
fn regler_l_agregat_de_l_autre_bout_mene_a_sa_page() {
    let mut window = wide();
    on_two_pages(&mut window);
    turn(&mut window, Key::PageDown);
    pair(&mut window);
    alt_enter(&mut window);
    press(&mut window, Role::Button, UNITE);
    press(&mut window, Role::Button, NOW);
    turn(&mut window, Key::PageUp);
    let links = pair(&mut window);
    assert_eq!(links.len(), 2);
    if !is_open(&window) {
        alt_enter(&mut window);
    }
    press(&mut window, Role::Link, "Réunis dans Po1 de SW-Etage1.");
    assert_eq!(window.state().session().page(), 1);
    assert_eq!(names_chosen(&window), ["SW-Etage1"]);
}
