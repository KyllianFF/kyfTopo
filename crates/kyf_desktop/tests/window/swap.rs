//! Changer le port d'un bout de câble depuis sa barre (planche 2F), dans l'application entière.

use super::add::{letters, message};
use super::modify::{at, click, focused};
use super::ports::{close, id, key, menu, places, plan_rings, plugged, put, thick, view};
use super::*;
use kyf_app::model::{Aggregate, Device, Document, Interface, Link, Position};
use kyf_app::samples::Template;
use kyf_desktop::theme::Palette;

const BAR: &str = "Câble choisi";

/// Le siège, le câble du cœur au deuxième étage choisi.
pub(crate) fn chosen(theme: Theme, size: [f32; 2]) -> Window {
    let mut window = build(builder(theme, size, 1.0), Sample::Siege);
    choose(&mut window, "SW-Core", "SW-Etage2");
    window
}

/// Choisit le câble qui va d'un équipement à l'autre.
pub(crate) fn choose(window: &mut Window, a: &str, b: &str) {
    let ends = [id(window, a), id(window, b)];
    let session = window.state_mut().session_mut();
    let mut links = session.document().links().iter();
    let link = links.find(|link| {
        [&link.a.device, &link.b.device]
            .iter()
            .all(|end| ends.contains(end))
    });
    let link = link.unwrap().id.clone();
    session.select_only([link]);
    settle(window);
}

/// Le câble choisi.
pub(crate) fn link(window: &Window) -> Link {
    let session = window.state().session();
    session.link(&session.selection()[0]).unwrap().clone()
}

/// Le port du bout qui est sur cet équipement.
pub(crate) fn port(window: &Window, name: &str) -> Option<Interface> {
    let (link, own) = (link(window), id(window, name));
    let end = if link.a.device == own { link.a } else { link.b };
    assert_eq!(end.device, own);
    let device = window.state().session().document().device(&own).unwrap();
    let mut ports = device.interfaces.iter();
    let port = ports.find(|port| Some(&port.id) == end.interface.as_ref());
    port.cloned()
}

/// Le bouton du port de cet équipement, dans la barre.
fn button_of(window: &Window, name: &str) -> String {
    let start = format!("Port de {name} : ");
    let node = window.get_by(|node| {
        node.role() == Role::Button && node.label().is_some_and(|label| label.starts_with(&start))
    });
    node.accesskit_node().label().unwrap()
}

/// Le même schéma, après ce changement de ses équipements et de ses câbles.
fn remade(document: &Document, change: impl FnOnce(&mut Vec<Device>, &mut Vec<Link>)) -> Document {
    let (mut devices, mut links) = (document.devices().to_vec(), document.links().to_vec());
    change(&mut devices, &mut links);
    let made = Document::new(document.title(), devices, links).unwrap();
    let made = made.with_aggregates(document.aggregates().to_vec()).unwrap();
    let made = made.with_vlans(document.vlans().to_vec()).unwrap();
    made.with_cabling(document.cabling())
        .with_labels(document.labels())
}

/// Le remplace par celui-là, le même câble choisi.
fn replace(window: &mut Window, change: impl FnOnce(&mut Vec<Device>, &mut Vec<Link>)) {
    let session = window.state_mut().session_mut();
    let (chosen, view) = (session.selection().to_vec(), session.view());
    *session = Session::new(remade(session.document(), change));
    settle(window);
    let session = window.state_mut().session_mut();
    session.set_view(view);
    session.select_only(chosen);
    settle(window);
}

/// Des noms bien trop longs pour la barre.
fn long_names(devices: &mut Vec<Device>, _: &mut Vec<Link>) {
    for device in devices {
        device.name = format!("{} du bâtiment des archives, au fond", device.name);
        for port in &mut device.interfaces {
            port.name = format!("TenGigabitEthernet{}", port.name);
        }
    }
}

/// Met ces ports du cœur dans un agrégat.
fn bundle(window: &mut Window, ports: [&str; 2], name: &str) {
    let core = id(window, "SW-Core");
    let session = window.state_mut().session_mut();
    let (chosen, view) = (session.selection().to_vec(), session.view());
    let document = session.document().clone();
    let known = &document.device(&core).unwrap().interfaces;
    let ports = ports.map(|name| known.iter().find(|port| port.name == name).unwrap().id.clone());
    let group = Aggregate::new(ObjectId::new("po"), core, name, ports.to_vec());
    *session = Session::new(document.with_aggregates(vec![group]).unwrap());
    settle(window);
    let session = window.state_mut().session_mut();
    session.set_view(view);
    session.select_only(chosen);
    settle(window);
}

/// Le câble choisi revient sur le cœur, par le port 1/8. Son tracé est posé à la main : sans lui, une boucle ne se dessine pas.
fn loops(devices: &mut [Device], links: &mut [Link]) {
    let name = |id: &ObjectId| devices.iter().find(|one| one.id == *id).map(|one| &*one.name);
    let core = devices.iter().find(|one| one.name == "SW-Core").unwrap();
    let port = core.interfaces.iter().find(|port| port.name == "1/8").unwrap();
    let link = links.iter_mut().find(|link| {
        let ends = [name(&link.a.device), name(&link.b.device)];
        ends.contains(&Some("SW-Core")) && ends.contains(&Some("SW-Etage2"))
    });
    let link = link.unwrap();
    let end = if link.a.device == core.id {
        &mut link.b
    } else {
        &mut link.a
    };
    end.device = core.id.clone();
    end.interface = Some(port.id.clone());
    let corners = [(110.0, -50.0), (190.0, -50.0), (190.0, 60.0), (60.0, 60.0)];
    link.waypoints = corners
        .map(|(x, y)| Position {
            x: core.position.x + x,
            y: core.position.y + y,
        })
        .to_vec();
}

fn is_open(window: &Window) -> bool {
    window.state().tools().asks().is_some()
}

/// Ouvre les ports de cet équipement par son bouton, à la souris.
pub(crate) fn open_ports(window: &mut Window, name: &str) {
    let button = button_of(window, name);
    let place = window.get_by_label(&button).rect().center();
    click(window, place, Modifiers::NONE);
    window.run();
    assert!(is_open(window));
}

/// Le message d'un geste, sans ce que le lecteur d'écran dit de l'objet choisi, ni la touche qui annule.
fn told(window: &Window) -> String {
    let all = message(window);
    let last = all.rsplit(" | ").next().unwrap_or_default();
    if last.starts_with("Câble entre") {
        return String::new();
    }
    last.trim_end_matches(" Ctrl+Z annule.").to_owned()
}

/// Tout ce qui se dit d'un câble dans la barre, de gauche à droite.
fn buttons(window: &Window) -> Vec<String> {
    let bar = area(window, BAR);
    let nodes = window.root().children_recursive();
    // Un équipement du plan peut passer dessous.
    let own = ["Port de ", "Type de câble", "Câble coudé", "Retirer le câble"];
    let nodes = nodes.filter(|node| {
        let node = node.accesskit_node();
        let name = node.label().unwrap_or_default();
        node.role() == Role::Button && own.iter().any(|own| name.starts_with(own))
    });
    let mut all: Vec<_> = nodes
        .filter(|node| bar.expand(1.0).contains_rect(node.rect()))
        .map(|node| (node.rect(), node.accesskit_node().label().unwrap()))
        .collect();
    let row = |rect: &egui::Rect| (rect.top() / 20.0).round();
    all.sort_by(|(a, _), (b, _)| (row(a), a.left()).partial_cmp(&(row(b), b.left())).unwrap());
    all.into_iter().map(|(_, name)| name).collect()
}

/// Ce que la barre d'aujourd'hui avait déjà.
const REST: [&str; 3] = [
    "Type de câble : Fibre multimode",
    "Câble coudé à angle droit",
    "Retirer le câble",
];

/// Va au bouton qui commence par ce nom, au clavier.
fn tab_to(window: &mut Window, name: &str) {
    for _ in 0..60 {
        if focused(window).is_some_and(|focused| focused.starts_with(name)) {
            return;
        }
        key(window, Key::Tab);
    }
    assert_eq!(focused(window).as_deref(), Some(name), "Tab n'y arrive pas");
}

/// L'ordre du menu ne dépend pas du bout : on en change, tout le reste demeure, et un seul Ctrl+Z défait.
#[test]
fn chaque_bout_change_de_port_et_rien_d_autre() {
    for (name, other, new) in [("SW-Core", "SW-Etage2", "1/7"), ("SW-Etage2", "SW-Core", "1/26")] {
        let mut window = chosen(Theme::Light, [1280.0, 800.0]);
        let start = window.state().session().document().clone();
        let (before, old) = (link(&window), port(&window, name).unwrap());
        let kept = port(&window, other);
        // Son tracé et ses étiquettes, tels qu'ils se dessinent.
        let shown = |window: &Window| {
            let session = window.state().session();
            let own = session.plan().target(before.id.as_str());
            let items = session.scene().items.iter();
            let items = items.filter(|item| own.is_some() && session.plan().target(&item.object) == own);
            items.map(|item| format!("{:?}", item.shape)).collect::<Vec<_>>()
        };
        let labels = shown(&window);
        assert!(labels.iter().any(|shape| shape.starts_with("Path")));
        assert!(labels.iter().any(|shape| shape.starts_with("Label")));
        assert_eq!(
            buttons(&window),
            [&["Port de SW-Core : 1/5", "Port de SW-Etage2 : 1/25"], &REST[..]].concat()
        );
        open_ports(&mut window, name);
        let title = format!("{name} : changer de port");
        assert!(window.query_all_by_label(&title).next().is_some());
        // Le câble reste branché et choisi ; seul l'équipement du menu ressort.
        assert_eq!(link(&window), before);
        assert_eq!(plugged(&window), [name]);
        assert!(window.state().tools().cable().is_none());
        assert!(window.query_by_label_contains("Départ").is_none());
        let own = window
            .get_by_label(&format!("Port {}, ce câble", old.name))
            .rect();
        assert!(thick(&window).iter().any(|rect| rect.contains(own.center())));
        letters(&mut window, new);
        window.run();
        let place = window
            .get_by(|node| {
                let name = node.label().unwrap_or_default();
                node.role() == Role::Button && name.starts_with(&format!("Port {new}, libre"))
            })
            .rect()
            .center();
        click(&mut window, place, Modifiers::NONE);
        settle(&mut window);
        assert!(!is_open(&window) && plugged(&window).is_empty());
        assert_eq!(
            told(&window),
            format!("{name} : port {new} au lieu de {}.", old.name)
        );
        assert_eq!(port(&window, name).unwrap().name, new);
        assert_eq!(port(&window, other), kept);
        // Le type, le débit, le coude et le tracé.
        let after = link(&window);
        let same = Link {
            a: before.a.clone(),
            b: before.b.clone(),
            ..after.clone()
        };
        assert_eq!(same, before);
        assert_eq!(shown(&window), labels);
        assert_eq!(port(&window, name).unwrap().vlans, old.vlans);
        assert!(
            window
                .query_by_label(&format!("Port de {name} : {new}"))
                .is_some()
        );
        // Un seul pas, et le câble reste choisi.
        let changed = window.state().session().document().clone();
        window.key_press_modifiers(Modifiers::COMMAND, Key::Z);
        settle(&mut window);
        assert_eq!(*window.state().session().document(), start);
        assert_eq!(link(&window), before);
        assert!(!window.state().session().can_undo());
        window.key_press_modifiers(Modifiers::COMMAND, Key::Y);
        settle(&mut window);
        assert_eq!(*window.state().session().document(), changed);
        assert_eq!(link(&window), after);
    }
}

#[test]
fn un_port_pris_se_refuse_et_dit_quoi_faire() {
    let mut window = chosen(Theme::Light, [1280.0, 800.0]);
    let start = window.state().session().document().clone();
    open_ports(&mut window, "SW-Core");
    let place = window
        .get_by_label("Port 1/3, occupé, va vers SW-Serveurs")
        .rect()
        .center();
    window.hover_at(place);
    window.run_steps(60);
    let tip = "1/3 est pris par le câble vers SW-Serveurs. Déplacez d'abord ce câble.";
    assert!(window.query_by_label(tip).is_some());
    click(&mut window, place, Modifiers::NONE);
    window.run();
    // La phrase de la bulle, mot pour mot.
    assert_eq!(told(&window), tip);
    assert!(is_open(&window));
    assert_eq!(*window.state().session().document(), start);
    assert!(!window.state().session().can_undo());
}

/// La phrase d'un port pris tient dans la fenêtre, même étroite, avec des noms très longs ou sans nom. Elle ne cache ni le menu, ni
/// l'équipement.
#[test]
fn la_phrase_d_un_port_pris_tient_dans_la_fenetre() {
    type Change = fn(&mut Vec<Device>, &mut Vec<Link>);
    let nameless: Change = |devices, _| {
        for device in devices {
            device.name.clear();
            device.interfaces.iter_mut().for_each(|port| port.name.clear());
        }
    };
    let cases: [(Change, &str); 3] = [
        (|_, _| (), "1/3 est pris par le câble vers SW-Serveurs."),
        (
            long_names,
            "TenGigabitEthernet1/3 est pris par le câble vers SW-Serveurs du bâtiment des archives, au fond.",
        ),
        (
            nameless,
            "Ce port est pris par le câble vers Équipement sans nom.",
        ),
    ];
    for size in [[470.0, 540.0], [1280.0, 800.0]] {
        for (change, start) in cases {
            let mut window = chosen(Theme::Light, size);
            replace(&mut window, change);
            let core = buttons(&window)[0].clone();
            // Sans noms, les deux boutons se disent pareil : le premier est celui du départ.
            window
                .query_all_by_label(&core)
                .take(1)
                .for_each(|port| port.click_accesskit());
            settle(&mut window);
            // Dans l'ordre des ports : FW-1, FW-2, puis SW-Serveurs.
            let nodes = window.root().children_recursive();
            let taken = nodes.filter(|node| {
                let node = node.accesskit_node();
                node.role() == Role::Button && node.label().is_some_and(|name| name.contains(", occupé, "))
            });
            taken.skip(2).take(1).for_each(|port| port.click_accesskit());
            settle(&mut window);
            assert_eq!(told(&window), format!("{start} Déplacez d'abord ce câble."));
            let (said, menu) = (area(&window, "Message"), menu(&window));
            let screen = window.ctx.content_rect();
            assert!(screen.shrink(8.0).contains_rect(said), "{size:?} {said:?}");
            assert!(!said.intersects(menu), "{size:?} {said:?} {menu:?}");
            let device = &window.state().tools().asks().unwrap().0;
            let icon = window.state().session().place(device).unwrap().center();
            assert!(!said.contains(pos2(icon.x as f32, icon.y as f32)), "{size:?}");
        }
    }
}

/// Le port et le branchement ne font qu'un pas.
#[test]
fn un_port_ajoute_se_retire_avec_le_changement() {
    let mut window = chosen(Theme::Light, [1280.0, 800.0]);
    let start = window.state().session().document().clone();
    let count = |window: &Window| {
        let document = window.state().session().document();
        document
            .device(&id(window, "SW-Etage2"))
            .unwrap()
            .interfaces
            .len()
    };
    let before = count(&window);
    let vlans = port(&window, "SW-Etage2").unwrap().vlans;
    open_ports(&mut window, "SW-Etage2");
    window
        .get_by_label_contains("Ajouter un port et y brancher")
        .click();
    window.run();
    settle(&mut window);
    assert_eq!(count(&window), before + 1);
    let added = port(&window, "SW-Etage2").unwrap();
    assert_eq!(added.vlans, vlans);
    assert_eq!(
        told(&window),
        format!("SW-Etage2 : port {} au lieu de 1/25.", added.name)
    );
    window.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    settle(&mut window);
    assert_eq!(*window.state().session().document(), start);
}

/// Le port en place, au clavier puis à la souris : le menu se ferme, sans pas ni message.
#[test]
fn choisir_le_meme_port_ne_fait_rien() {
    for by_key in [true, false] {
        let mut window = chosen(Theme::Light, [1280.0, 800.0]);
        let (start, before) = (link(&window), view(&window));
        open_ports(&mut window, "SW-Etage2");
        if by_key {
            key(&mut window, Key::Enter);
        } else {
            let place = window.get_by_label("Port 1/25, ce câble").rect().center();
            click(&mut window, place, Modifiers::NONE);
        }
        settle(&mut window);
        assert!(!is_open(&window));
        assert_eq!(link(&window), start);
        assert!(!window.state().session().can_undo());
        assert_eq!(told(&window), "");
        assert_eq!(view(&window), before);
    }
}

/// Un bout sans port le dit, et en reçoit un.
#[test]
fn un_bout_sans_port_en_recoit_un() {
    let mut window = chosen(Theme::Light, [1280.0, 800.0]);
    let own = link(&window).id;
    replace(&mut window, |devices, links| {
        let link = links.iter_mut().find(|link| link.id == own).unwrap();
        let core = devices.iter().find(|device| device.name == "SW-Core").unwrap();
        let end = if link.a.device == core.id {
            &mut link.a
        } else {
            &mut link.b
        };
        end.interface = None;
    });
    assert_eq!(button_of(&window, "SW-Core"), "Port de SW-Core : Sans port");
    open_ports(&mut window, "SW-Core");
    assert!(window.query_by_label_contains("ce câble").is_none());
    key(&mut window, Key::Enter);
    settle(&mut window);
    let name = port(&window, "SW-Core").unwrap().name;
    assert_eq!(told(&window), format!("SW-Core : port {name}."));
}

/// Son câble disparaît, ou son schéma s'en va : le menu ne reste pas.
#[test]
fn le_menu_s_en_va_avec_son_cable() {
    // Retiré pendant que le menu est ouvert, par la touche ou d'ailleurs.
    let mut window = chosen(Theme::Light, [1280.0, 800.0]);
    let before = view(&window);
    open_ports(&mut window, "SW-Etage2");
    let gone = link(&window).id;
    let command = kyf_app::Command::Delete {
        objects: vec![gone.clone()],
    };
    window.state_mut().session_mut().play(&command).unwrap();
    settle(&mut window);
    assert!(!is_open(&window) && !is_shown(&window, "Ports") && !is_shown(&window, BAR));
    assert!(plugged(&window).is_empty());
    assert_eq!(view(&window), before);
    // Rétabli, il ne rouvre rien.
    window.state_mut().session_mut().undo().unwrap();
    settle(&mut window);
    assert!(!is_open(&window));
    // Un autre onglet, puis retour.
    choose(&mut window, "SW-Core", "SW-Etage2");
    open_ports(&mut window, "SW-Etage2");
    window.key_press_modifiers(Modifiers::COMMAND, Key::N);
    settle(&mut window);
    assert!(!is_open(&window) && !is_shown(&window, "Ports"));
    window.key_press_modifiers(Modifiers::COMMAND, Key::Tab);
    settle(&mut window);
    assert!(!is_open(&window) && !is_shown(&window, "Ports"));
    assert_eq!(link(&window).id, gone);
}

/// Annuler menu ouvert : le port montré n'est peut-être plus celui du câble.
#[test]
fn annuler_menu_ouvert_ferme_le_menu() {
    let mut window = chosen(Theme::Light, [1280.0, 800.0]);
    open_ports(&mut window, "SW-Etage2");
    key(&mut window, Key::ArrowRight);
    key(&mut window, Key::Enter);
    settle(&mut window);
    open_ports(&mut window, "SW-Etage2");
    window.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    settle(&mut window);
    assert!(!is_open(&window));
    assert_eq!(port(&window, "SW-Etage2").unwrap().name, "1/25");
}

/// Tout au clavier : Tab, les flèches d'un bouton à l'autre, Entrée, et le clavier qui revient à son bouton.
#[test]
fn tout_se_fait_au_clavier() {
    let mut window = chosen(Theme::Light, [900.0, 700.0]);
    let names = buttons(&window);
    tab_to(&mut window, "Port de SW-Core");
    for name in &names[1..] {
        key(&mut window, Key::ArrowRight);
        assert_eq!(focused(&window).as_ref(), Some(name));
    }
    key(&mut window, Key::ArrowRight);
    assert_eq!(focused(&window).as_ref(), names.last());
    for name in names[..4].iter().rev() {
        key(&mut window, Key::ArrowLeft);
        assert_eq!(focused(&window).as_ref(), Some(name));
    }
    key(&mut window, Key::ArrowLeft);
    assert_eq!(focused(&window).as_ref(), names.first());
    key(&mut window, Key::ArrowDown);
    key(&mut window, Key::Enter);
    assert!(is_open(&window));
    assert_eq!(focused(&window).as_deref(), Some("Port 1/25, ce câble"));
    // Échap garde le câble choisi.
    let own = link(&window).id;
    key(&mut window, Key::Escape);
    assert!(!is_open(&window));
    assert_eq!(link(&window).id, own);
    assert_eq!(focused(&window).as_ref(), names.get(1));
    assert_eq!(bar_rings(&window), 1);
    // Le même bouton le rouvre, et un port se choisit.
    key(&mut window, Key::Enter);
    key(&mut window, Key::ArrowRight);
    key(&mut window, Key::Enter);
    settle(&mut window);
    assert_eq!(focused(&window).as_deref(), Some("Port de SW-Etage2 : 1/26"));
    assert_eq!(bar_rings(&window), 1);
    let bar = area(&window, BAR).expand(4.0);
    assert!(plan_rings(&window).iter().all(|ring| bar.contains_rect(*ring)));
}

/// Combien de cadres du clavier se dessinent dans la barre.
fn bar_rings(window: &Window) -> usize {
    let (bar, focus) = (area(window, BAR).expand(4.0), Palette::now(&window.ctx).focus);
    let shapes = window.output().shapes.iter();
    let rings = shapes.filter(|clipped| match &clipped.shape {
        Shape::Rect(rect) => rect.stroke.color == focus && bar.contains_rect(rect.rect),
        _ => false,
    });
    rings.count()
}

/// À la souris, aucun cadre du clavier ne reste, sauf si une touche l'a montré.
#[test]
fn a_la_souris_aucun_cadre_ne_reste() {
    let mut window = chosen(Theme::Light, [900.0, 700.0]);
    open_ports(&mut window, "SW-Etage2");
    key(&mut window, Key::Escape);
    assert_eq!(focused(&window).as_deref(), Some("Port de SW-Etage2 : 1/25"));
    assert_eq!(bar_rings(&window), 0);
    key(&mut window, Key::ArrowLeft);
    assert_eq!(bar_rings(&window), 1);
}

/// Le même bouton ferme le menu, l'autre bouton passe à l'autre bout, le type prend sa place.
#[test]
fn les_boutons_de_la_barre_s_entendent() {
    let mut window = chosen(Theme::Light, [1280.0, 800.0]);
    let press = |window: &mut Window, name: &str| {
        window.get_by_label(name).click_accesskit();
        window.run();
    };
    press(&mut window, "Port de SW-Core : 1/5");
    assert_eq!(plugged(&window), ["SW-Core"]);
    press(&mut window, "Port de SW-Etage2 : 1/25");
    assert_eq!(plugged(&window), ["SW-Etage2"]);
    press(&mut window, "Port de SW-Etage2 : 1/25");
    assert!(!is_open(&window));
    press(&mut window, "Port de SW-Etage2 : 1/25");
    press(&mut window, "Type de câble : Fibre multimode");
    assert!(!is_open(&window));
    assert!(window.query_by_label("Fibre monomode").is_some());
    key(&mut window, Key::Escape);
    press(&mut window, "Port de SW-Etage2 : 1/25");
    press(&mut window, "Câble coudé à angle droit");
    assert!(!is_open(&window));
}

/// Un port d'agrégat se montre et ne s'active pas : son nom lu et sa bulle disent pourquoi.
#[test]
fn un_bout_dans_un_agregat_ne_change_pas_de_port() {
    let mut window = chosen(Theme::Light, [1280.0, 800.0]);
    bundle(&mut window, ["1/5", "1/6"], "Po1");
    let start = window.state().session().document().clone();
    let why = "1/5 fait partie de l'agrégat Po1.";
    let node = window.get_by_label(why);
    assert!(node.accesskit_node().is_disabled());
    let place = node.rect().center();
    assert!(area(&window, BAR).contains(place));
    window.hover_at(place);
    window.run_steps(40);
    // Le bouton, puis sa bulle.
    assert_eq!(window.query_all_by_label(why).count(), 2);
    click(&mut window, place, Modifiers::NONE);
    window.run();
    assert!(!is_open(&window) && *window.state().session().document() == start);
    // L'autre bout en change toujours.
    window.event(Event::PointerGone);
    open_ports(&mut window, "SW-Etage2");
    assert_eq!(plugged(&window), ["SW-Etage2"]);
}

/// Dans le menu, un port d'agrégat et l'autre bout d'une boucle se montrent pris, et la phrase est celle de la bulle.
#[test]
fn le_menu_refuse_un_agregat_et_l_autre_bout() {
    for is_loop in [false, true] {
        let mut window = chosen(Theme::Light, [1280.0, 800.0]);
        let (name, why, first) = if is_loop {
            replace(&mut window, |devices, links| loops(devices, links));
            let name = "Port 1/8, ce câble, autre bout";
            (name, "1/8 est l'autre bout de ce câble.", "Port de SW-Core : 1/5")
        } else {
            bundle(&mut window, ["1/6", "1/7"], "Po1");
            let name = "Port 1/6, fait partie de l'agrégat Po1";
            (name, "1/6 fait partie de l'agrégat Po1.", "Port de SW-Core : 1/5")
        };
        let start = window.state().session().document().clone();
        window.get_by_label(first).click_accesskit();
        window.run();
        assert!(window.get_by_label(name).accesskit_node().is_disabled());
        let place = window.get_by_label(name).rect().center();
        window.hover_at(place);
        window.run_steps(40);
        assert!(window.query_by_label(why).is_some());
        click(&mut window, place, Modifiers::NONE);
        window.run();
        assert_eq!(told(&window), why);
        assert!(is_open(&window) && *window.state().session().document() == start);
        // Un port libre se prend.
        window.get_by_label("Port 1/9, libre, fibre").click_accesskit();
        settle(&mut window);
        assert_eq!(told(&window), "SW-Core : port 1/9 au lieu de 1/5.");
        assert!(!is_open(&window));
    }
}

/// Le lecteur d'écran sait ce qui est développé : le menu des ports de chaque bout, et la liste des types.
#[test]
fn un_bouton_dit_s_il_est_developpe() {
    let mut window = chosen(Theme::Light, [1280.0, 800.0]);
    let names = [
        "Port de SW-Core : 1/5",
        "Port de SW-Etage2 : 1/25",
        "Type de câble : Fibre multimode",
    ];
    let open =
        |window: &Window| names.map(|name| window.get_by_label(name).accesskit_node().data().is_expanded());
    assert_eq!(open(&window), [Some(false); 3]);
    for rank in 0..3 {
        window.get_by_label(names[rank]).click_accesskit();
        settle(&mut window);
        let mut expected = [Some(false); 3];
        expected[rank] = Some(true);
        assert_eq!(open(&window), expected);
    }
    key(&mut window, Key::Escape);
    settle(&mut window);
    assert_eq!(open(&window), [Some(false); 3]);
}

/// La liste de « Connecter » prend la place du menu, comme celle des types. Le câble reste choisi et branché.
#[test]
fn ouvrir_connecter_ferme_le_menu_des_ports() {
    for by_mouse in [false, true] {
        let mut window = chosen(Theme::Light, [1280.0, 800.0]);
        let start = link(&window);
        open_ports(&mut window, "SW-Etage2");
        let place = window.get_by_label("Connecter").rect().center();
        if by_mouse {
            click(&mut window, place, Modifiers::NONE);
        } else {
            window.get_by_label("Connecter").click_accesskit();
        }
        settle(&mut window);
        assert!(!is_open(&window) && !is_shown(&window, "Ports"));
        assert!(window.query_by_label("Fibre monomode").is_some());
        assert_eq!(link(&window), start);
        window.get_by_label("Fibre monomode").click_accesskit();
        settle(&mut window);
        assert!(window.state().tools().cable().is_some() && !is_open(&window));
    }
}

/// Un clic ailleurs ne fait que fermer le menu : rien ne se choisit, rien ne bouge.
#[test]
fn un_clic_ailleurs_ferme_le_menu_et_garde_le_cable() {
    let mut window = chosen(Theme::Light, [1280.0, 800.0]);
    let start = window.state().session().document().clone();
    let own = link(&window).id;
    for name in ["SW-Serveurs", "SW-Etage1"] {
        let before = view(&window);
        open_ports(&mut window, "SW-Etage2");
        let place = at(&window, name);
        click(&mut window, place, Modifiers::NONE);
        settle(&mut window);
        assert!(!is_open(&window), "{name}");
        assert_eq!(link(&window).id, own);
        assert_eq!(*window.state().session().document(), start);
        assert_eq!(view(&window), before);
    }
}

/// Le plan glisse pour montrer l'équipement et son menu, puis revient, animations réduites ou non, par tous les chemins.
#[test]
fn la_vue_revient() {
    type Way = fn(&mut Window);
    let ways: [Way; 4] = [
        |window| key(window, Key::Escape),
        |window| key(window, Key::Enter),
        close,
        |window| {
            key(window, Key::ArrowRight);
            key(window, Key::Enter);
        },
    ];
    for moves in [false, true] {
        for way in ways {
            let mut window = chosen(Theme::Dark, [900.0, 700.0]);
            if moves {
                animate(&mut window);
            }
            window
                .state_mut()
                .session_mut()
                .zoom_to(2.2, Point::new(450.0, 350.0));
            // SW-Etage2 est hors de l'écran, à droite.
            put(&mut window, "SW-Core", pos2(200.0, 330.0));
            assert!(at(&window, "SW-Etage2").x > 900.0);
            let before = view(&window);
            window.get_by_label("Port de SW-Etage2 : 1/25").click();
            settle(&mut window);
            assert_ne!(view(&window), before);
            let (icon, _) = places(&window, "SW-Etage2");
            assert!(window.ctx.content_rect().contains_rect(icon));
            assert!(!menu(&window).intersects(icon));
            way(&mut window);
            settle(&mut window);
            assert!(!is_open(&window));
            let (now, before) = (view(&window), before);
            let gap = (now.origin.x - before.origin.x).hypot(now.origin.y - before.origin.y);
            assert!(gap < 1.0, "{moves} {now:?} {before:?}");
        }
    }
}

/// Pour chaque bout de chaque câble : le menu ne cache pas l'équipement, ne change pas de place une fois ouvert, et la vue revient. En
/// grand, il laisse presque toujours voir la barre.
#[test]
fn le_menu_reste_en_place_pour_chaque_bout() {
    let mut hidden = Vec::new();
    let samples = [Sample::Siege, Sample::Template(Template::DataCenter)];
    for (sample, size) in samples.into_iter().flat_map(|sample| {
        let sizes = [[470.0, 540.0], [900.0, 700.0], [1280.0, 800.0], [1920.0, 1080.0]];
        sizes.map(|size| (sample, size))
    }) {
        let mut window = build(builder(Theme::Light, size, 1.0), sample);
        let links = window.state().session().document().links();
        let links: Vec<_> = links.iter().take(14).map(|link| link.id.clone()).collect();
        for id in links {
            window.state_mut().session_mut().select_only([id.clone()]);
            settle(&mut window);
            if !is_shown(&window, BAR) {
                continue;
            }
            for rank in 0..2 {
                let before = view(&window);
                let name = buttons(&window)[rank].clone();
                window.get_by_label(&name).click_accesskit();
                window.run();
                settle(&mut window);
                assert!(is_open(&window), "{sample:?} {size:?} {name}");
                let place = menu(&window);
                let device = window.state().tools().asks().unwrap().0.clone();
                let icon = window.state().session().place(&device).unwrap().center();
                assert!(!place.contains(pos2(icon.x as f32, icon.y as f32)));
                if place.intersects(area(&window, BAR)) {
                    hidden.push((size[0], name.clone()));
                }
                for _ in 0..4 {
                    window.step();
                    assert_eq!(menu(&window), place, "{sample:?} {size:?} {name}");
                }
                key(&mut window, Key::Escape);
                settle(&mut window);
                let now = view(&window);
                let gap = (now.origin.x - before.origin.x).hypot(now.origin.y - before.origin.y);
                assert!(gap < 1.0, "{sample:?} {size:?} {name} {gap}");
                assert_eq!(focused(&window), Some(name));
            }
        }
    }
    // Sur cinquante-six bouts, deux ou trois n'ont pas d'autre place.
    assert!(
        hidden.iter().filter(|(width, _)| *width == 1920.0).count() <= 3,
        "{hidden:?}"
    );
}

/// À toutes les tailles, avec des noms ordinaires ou très longs : la barre est entière, ses boutons aussi, et rien ne s'y chevauche.
#[test]
fn la_barre_tient_a_toutes_les_tailles() {
    for size in [
        [470.0, 540.0],
        [620.0, 540.0],
        [900.0, 700.0],
        [1280.0, 800.0],
        [3440.0, 1440.0],
    ] {
        for (theme, high) in [(Theme::Light, false), (Theme::Dark, true)] {
            for is_long in [false, true] {
                let mut window = chosen(theme, size);
                theme::set_contrast(&window.ctx, high);
                if is_long {
                    replace(&mut window, long_names);
                }
                settle(&mut window);
                let (bar, screen) = (area(&window, BAR), window.ctx.content_rect());
                assert!(screen.shrink(11.0).contains_rect(bar), "{size:?} {bar:?}");
                let names = buttons(&window);
                assert_eq!(names.len(), 5, "{size:?} {names:?}");
                // Le nom entier se lit, même quand il ne s'écrit pas en entier.
                let port = if is_long { "TenGigabitEthernet1/25" } else { "1/25" };
                assert!(names[1].ends_with(port) && names[1].starts_with("Port de SW-Etage2"));
                let rects = names.iter().map(|name| window.get_by_label(name).rect());
                let rects: Vec<_> = rects.collect();
                for (rank, rect) in rects.iter().enumerate() {
                    assert!(rect.width() >= 30.0 && rect.height() >= 32.0, "{size:?} {rect:?}");
                    let others = &rects[rank + 1..];
                    assert!(!others.iter().any(|other| other.shrink(0.5).intersects(*rect)));
                }
                // Étroite, elle passe sur deux rangées.
                let is_double = bar.height() > 60.0;
                assert!(!is_double || rects[4].top() > rects[0].bottom());
                if size[0] >= 1280.0 && !is_long {
                    assert!(!is_double);
                }
                if size[0] < 500.0 {
                    assert!(is_double);
                }
            }
        }
    }
}

/// Plusieurs câbles choisis : leur barre reste celle d'avant.
#[test]
fn un_faisceau_ne_montre_pas_ses_ports() {
    let mut window = chosen(Theme::Light, [1280.0, 800.0]);
    let own = link(&window);
    let document = window.state().session().document().clone();
    let free = |device: &ObjectId| {
        let mut ends = document.links().iter().flat_map(|link| [&link.a, &link.b]);
        let ports = document.device(device).unwrap().interfaces.iter();
        let mut ports = ports.rev().map(|port| port.id.clone());
        ports.find(|port| !ends.any(|end| end.device == *device && end.interface.as_ref() == Some(port)))
    };
    let mut twin = Link {
        id: ObjectId::new("jumeau"),
        ..own.clone()
    };
    twin.a.interface = free(&own.a.device);
    twin.b.interface = free(&own.b.device);
    let both = [("po1", &own.a, &twin.a), ("po2", &own.b, &twin.b)];
    let groups = both.map(|(id, one, two)| {
        let ports = [one, two].map(|end| end.interface.clone().unwrap());
        Aggregate::new(ObjectId::new(id), one.device.clone(), "Po1", ports.to_vec())
    });
    let made = remade(&document, |_, links| links.push(twin));
    let before = view(&window);
    *window.state_mut().session_mut() = Session::new(made.with_aggregates(groups.to_vec()).unwrap());
    settle(&mut window);
    window.state_mut().session_mut().set_view(before);
    let session = window.state_mut().session_mut();
    session.select_only([own.id.clone(), ObjectId::new("jumeau")]);
    settle(&mut window);
    assert!(is_shown(&window, BAR));
    assert_eq!(buttons(&window), REST);
}

#[cfg(windows)]
mod images {
    use super::*;
    use std::path::PathBuf;
    use std::sync::PoisonError;

    /// Le VLAN 40, en accès.
    fn core_access() -> Option<kyf_app::model::PortVlans> {
        use kyf_app::model::{PortMode, PortVlans, VlanId};
        Some(PortVlans {
            mode: PortMode::Access,
            untagged: VlanId::new(40),
            tagged: None,
        })
    }

    #[test]
    #[ignore = "ne contrôle rien : à lancer avec --ignored pour regarder les images"]
    fn ecrire_changer_de_port() {
        let folder = std::env::var_os("KYFTOPO_CAPTURES").map(PathBuf::from).unwrap();
        let _turn = crate::images::TURN.lock().unwrap_or_else(PoisonError::into_inner);
        std::fs::create_dir_all(&folder).unwrap();
        type Act = fn(&mut Window);
        let scenes: [(&str, Act); 14] = [
            ("c1-barre", |_| ()),
            ("c2-menu", |window| open_ports(window, "SW-Etage2")),
            ("c3-menu-source", |window| open_ports(window, "SW-Core")),
            ("c4-change", |window| {
                open_ports(window, "SW-Etage2");
                key(window, Key::ArrowRight);
                key(window, Key::Enter);
            }),
            ("c5-pris", |window| {
                open_ports(window, "SW-Core");
                let place = window.get_by_label_contains("Port 1/3, occupé").rect().center();
                window.hover_at(place);
                window.run_steps(40);
            }),
            ("c6-refus", |window| {
                open_ports(window, "SW-Core");
                let place = window.get_by_label_contains("Port 1/3, occupé").rect().center();
                click(window, place, Modifiers::NONE);
                window.event(Event::PointerGone);
            }),
            ("c7-clavier", |window| {
                open_ports(window, "SW-Etage2");
                key(window, Key::ArrowRight);
                key(window, Key::Escape);
            }),
            ("c8-noms-longs", |window| replace(window, long_names)),
            ("d1-agregat", |window| bundle(window, ["1/5", "1/6"], "Po1")),
            ("d2-agregat-menu", |window| {
                bundle(window, ["1/6", "1/7"], "Po1");
                open_ports(window, "SW-Core");
                let place = window.get_by_label_contains("Port 1/6, ").rect().center();
                window.hover_at(place);
                window.run_steps(40);
            }),
            ("d3-boucle", |window| {
                replace(window, |devices, links| loops(devices, links))
            }),
            ("d4-boucle-menu", |window| {
                replace(window, |devices, links| loops(devices, links));
                window.get_by_label("Port de SW-Core : 1/5").click_accesskit();
                window.run();
                let place = window.get_by_label_contains("Port 1/8, ").rect().center();
                click(window, place, Modifiers::NONE);
                window.event(Event::PointerGone);
            }),
            ("d5-vlan", |window| {
                replace(window, |devices, _| {
                    let core = devices.iter_mut().find(|one| one.name == "SW-Core").unwrap();
                    let port = core.interfaces.iter_mut().find(|port| port.name == "1/9");
                    port.unwrap().vlans = core_access();
                });
                open_ports(window, "SW-Core");
                window.get_by_label("Port 1/9, libre, fibre").click_accesskit();
            }),
            ("c9-loin", |window| {
                window.state_mut().session_mut().zoom_reset();
                settle(window);
                let place = window.ctx.content_rect();
                put(window, "SW-Core", pos2(place.center().x, place.top() + 130.0));
                open_ports(window, "SW-Etage2");
            }),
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
                    let mut window = build(builder(theme, size, 1.0).wgpu(), Sample::Siege);
                    window.state_mut().draw_window(true);
                    if tone == "contraste" {
                        theme::set_contrast(&window.ctx, true);
                    }
                    settle(&mut window);
                    choose(&mut window, "SW-Core", "SW-Etage2");
                    act(&mut window);
                    settle(&mut window);
                    window.render().unwrap().save(folder.join(file)).unwrap();
                }
            }
        }
    }
}
