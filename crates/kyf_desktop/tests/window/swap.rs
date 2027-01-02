//! Changer le port d'un bout de câble depuis sa barre (planche 2F), dans l'application entière.

use super::add::{letters, message};
use super::modify::{at, click, focused};
use super::ports::{close, id, key, menu, places, plan_rings, plugged, put, thick, view};
use super::*;
use egui_kittest::Node;
use kyf_app::model::{Aggregate, Device, Document, Interface, Link, Position};
use kyf_app::samples::Template;
use kyf_app::texts;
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
pub(crate) fn replace(window: &mut Window, change: impl FnOnce(&mut Vec<Device>, &mut Vec<Link>)) {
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
pub(crate) fn long_names(devices: &mut Vec<Device>, _: &mut Vec<Link>) {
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
        node.role() == Role::Button
            && (own.iter().any(|own| name.starts_with(own)) || name.ends_with(" câbles"))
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
    // Assez grand pour que le menu laisse voir la barre.
    let mut window = chosen(Theme::Light, [1920.0, 1080.0]);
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

/// Seul dans son agrégat, un câble garde sa barre : son nouveau port entre dans l'agrégat, et un seul Ctrl+Z défait.
#[test]
fn un_cable_seul_change_de_port_dans_son_agregat() {
    let mut window = chosen(Theme::Light, [1280.0, 800.0]);
    bundle(&mut window, ["1/5", "1/6"], "Po1");
    let start = window.state().session().document().clone();
    open_ports(&mut window, "SW-Core");
    window.get_by_label("Port 1/9, libre, fibre").click_accesskit();
    settle(&mut window);
    assert_eq!(
        told(&window),
        "SW-Core : port 1/9 au lieu de 1/5 dans l'agrégat Po1."
    );
    assert_eq!(members(&window, "SW-Core"), ["1/9", "1/6"]);
    window.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    settle(&mut window);
    assert_eq!(*window.state().session().document(), start);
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
    let mut window = chosen(Theme::Light, [1920.0, 1080.0]);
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
    let (mut hidden, mut both) = (Vec::new(), 0);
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
                // Entière ou cachée : jamais coupée en deux.
                if is_shown(&window, BAR) {
                    assert!(
                        !place.intersects(area(&window, BAR)),
                        "{sample:?} {size:?} {name}"
                    );
                    both += 1;
                } else {
                    hidden.push((size[0], name.clone()));
                }
                for _ in 0..4 {
                    window.step();
                    assert_eq!(menu(&window), place, "{sample:?} {size:?} {name}");
                    assert_eq!(
                        hidden.last() == Some(&(size[0], name.clone())),
                        !is_shown(&window, BAR)
                    );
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
    assert!(both > 50 && hidden.len() > 5, "{both} {}", hidden.len());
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

/// Cran de zoom après cran de zoom, la barre ne change pas de forme pour un gain minime.
#[test]
fn zoomer_ne_change_pas_la_forme_de_la_barre_pour_rien() {
    let (mut changes, mut steps) = (0, 0);

    let samples = [Sample::Siege, Sample::Template(Template::DataCenter)];
    // De plusieurs départs : d'un seul, le compte change du simple au triple selon la place des barres.
    for (sample, start) in samples
        .into_iter()
        .flat_map(|own| [0.9, 1.0, 1.1].map(|start| (own, start)))
    {
        let mut window = build(builder(Theme::Light, [470.0, 540.0], 1.0), sample);
        let links = window.state().session().document().links();
        let links: Vec<_> = links.iter().map(|link| link.id.clone()).collect();
        let session = window.state_mut().session_mut();
        session.zoom_to(session.view().zoom * start, Point::new(235.0, 246.0));
        let view = view(&window);
        for id in links {
            let session = window.state_mut().session_mut();
            session.set_view(view);
            session.select_only([id]);
            settle(&mut window);
            let mut before = None;
            for way in [1.1, 1.0 / 1.1] {
                for _ in 0..10 {
                    let session = window.state_mut().session_mut();
                    let zoom = session.view().zoom * way;
                    session.zoom_to(zoom, Point::new(235.0, 270.0));
                    settle(&mut window);
                    let size = is_shown(&window, BAR).then(|| area(&window, BAR).size());
                    steps += usize::from(size.is_some());
                    changes +=
                        usize::from(size.is_some() && before.is_some_and(|before| Some(before) != size));
                    before = size.or(before);
                }
            }
        }
    }
    // Sans cette retenue, plus d'un cran sur dix.
    assert!(
        steps > 1200 && changes * 30 <= steps,
        "{changes} changements en {steps} crans"
    );
}

/// Met d'autres câbles à côté du câble choisi, en agrégat aux deux bouts, et les choisit tous. Le deuxième va dans l'autre sens.
pub(crate) fn bundled(window: &mut Window, cables: usize) {
    let own = link(window);
    let document = window.state().session().document().clone();
    let free = |device: &ObjectId| {
        let ends = document.links().iter().flat_map(|link| [&link.a, &link.b]);
        let taken: Vec<_> = ends.filter(|end| end.device == *device).collect();
        let ports = document.device(device).unwrap().interfaces.iter().rev();
        let ports = ports.filter(|port| !taken.iter().any(|end| end.interface.as_ref() == Some(&port.id)));
        ports
            .map(|port| port.id.clone())
            .take(cables - 1)
            .collect::<Vec<_>>()
    };
    let (a, b) = (free(&own.a.device), free(&own.b.device));
    assert_eq!((a.len(), b.len()), (cables - 1, cables - 1));
    let twins: Vec<_> = (a.iter().zip(&b).enumerate())
        .map(|(rank, (a, b))| {
            let mut twin = Link {
                id: ObjectId::new(format!("jumeau{rank}")),
                ..own.clone()
            };
            twin.a.interface = Some(a.clone());
            twin.b.interface = Some(b.clone());
            if rank == 0 {
                std::mem::swap(&mut twin.a, &mut twin.b);
            }
            twin
        })
        .collect();
    let groups = [("po1", &own.a, a), ("po2", &own.b, b)].map(|(id, end, more)| {
        let members = end.interface.iter().cloned().chain(more).collect();
        Aggregate::new(ObjectId::new(id), end.device.clone(), "Po1", members)
    });
    let mut chosen = vec![own.id];
    chosen.extend(twins.iter().map(|twin| twin.id.clone()));
    let made = remade(&document, |_, links| links.extend(twins));
    let before = view(window);
    *window.state_mut().session_mut() = Session::new(made.with_aggregates(groups.to_vec()).unwrap());
    settle(window);
    let session = window.state_mut().session_mut();
    session.set_view(before);
    session.select_only(chosen);
    settle(window);
}

/// Les ports de l'agrégat de cet équipement.
fn members(window: &Window, name: &str) -> Vec<String> {
    let document = window.state().session().document();
    let device = document.device(&id(window, name)).unwrap();
    let mut groups = document.aggregates().iter();
    let group = groups.find(|group| group.device == device.id).unwrap();
    let port = |id: &ObjectId| device.interfaces.iter().find(|port| port.id == *id).unwrap();
    group.members.iter().map(|id| port(id).name.clone()).collect()
}

/// Les boutons de la liste, ligne par ligne.
fn rows(window: &Window) -> Vec<(String, egui::Rect)> {
    let list = window.get_by_role_and_label(Role::Dialog, LIST);
    let nodes = list.children_recursive();
    let nodes = nodes.filter(|node| node.accesskit_node().role() == Role::Button);
    nodes
        .map(|node| {
            (
                node.accesskit_node().label().unwrap(),
                seen(&node).unwrap_or(egui::Rect::NOTHING),
            )
        })
        .collect()
}

/// La place de ce qui se voit. Ce qui a défilé hors de son panneau n'en a pas.
fn seen(node: &Node<'_>) -> Option<egui::Rect> {
    node.accesskit_node().raw_bounds().map(|_| node.rect())
}

fn list_is_open(window: &Window) -> bool {
    window.query_by_role_and_label(Role::Dialog, LIST).is_some()
}

fn press(window: &mut Window, name: &str) {
    window.get_by_role_and_label(Role::Button, name).click_accesskit();
    settle(window);
}

const LIST: &str = "Les ports du faisceau";

/// « 2 câbles » montre une ligne par câble, les bouts d'un même équipement du même côté, même si un câble va dans l'autre sens.
#[test]
fn un_faisceau_ouvre_la_liste_de_ses_ports() {
    let mut window = chosen(Theme::Light, [1280.0, 800.0]);
    bundled(&mut window, 2);
    let mut expected = vec!["2 câbles"];
    expected.extend(REST);
    assert_eq!(buttons(&window), expected);
    let is_expanded = |window: &Window| {
        window
            .get_by_label("2 câbles")
            .accesskit_node()
            .data()
            .is_expanded()
    };
    assert_eq!(is_expanded(&window), Some(false));
    let place = window.get_by_label("2 câbles").rect().center();
    click(&mut window, place, Modifiers::NONE);
    settle(&mut window);
    assert_eq!(is_expanded(&window), Some(true));
    let own = link(&window);
    let twin = window.state().session().link(&ObjectId::new("jumeau0")).unwrap();
    assert_eq!((&own.a.device, &own.b.device), (&twin.b.device, &twin.a.device));
    let rows = rows(&window);
    let names: Vec<_> = rows.iter().map(|(name, _)| &**name).collect();
    let left = if own.a.device == id(&window, "SW-Core") {
        0
    } else {
        1
    };
    assert_eq!(names.len(), 4);
    for line in names.chunks(2) {
        assert!(line[left].starts_with("Port de SW-Core : "), "{names:?}");
        assert!(line[1 - left].starts_with("Port de SW-Etage2 : "), "{names:?}");
    }
    assert_eq!(
        [names[left], names[1 - left]],
        ["Port de SW-Core : 1/5", "Port de SW-Etage2 : 1/25"]
    );
    assert_eq!(rows[0].1.left(), rows[2].1.left());
    assert_eq!(rows[1].1.left(), rows[3].1.left());
    // Le même bouton la ferme.
    click(&mut window, place, Modifiers::NONE);
    settle(&mut window);
    assert!(!list_is_open(&window));
    assert_eq!(is_expanded(&window), Some(false));
}

/// Chaque bout de chaque câble change de port : le nouveau entre dans l'agrégat, l'ancien en sort, les autres câbles restent, et un
/// seul Ctrl+Z défait.
#[test]
fn chaque_bout_d_un_faisceau_change_de_port() {
    let mut window = chosen(Theme::Light, [1280.0, 800.0]);
    bundled(&mut window, 2);
    let start = window.state().session().document().clone();
    press(&mut window, "2 câbles");
    let names: Vec<_> = rows(&window).into_iter().map(|(name, _)| name).collect();
    for (rank, name) in names.iter().enumerate() {
        press(&mut window, name);
        assert!(is_open(&window));
        assert!(!list_is_open(&window), "le menu prend sa place");
        let (_, menu) = window.state().tools().asks().unwrap();
        let old = menu.ports.iter().find(|port| port.is_own).unwrap().name.clone();
        let new = menu
            .ports
            .iter()
            .find(|port| port.block.is_none() && !port.is_own);
        let (new, label) = new
            .map(|port| (port.name.clone(), texts::spoken_port(port)))
            .unwrap();
        let device = name.trim_start_matches("Port de ").split(" : ").next().unwrap();
        let before = members(&window, device);
        window.get_by_label(&label).click_accesskit();
        settle(&mut window);
        let said = format!("{device} : port {new} au lieu de {old} dans l'agrégat Po1.");
        assert_eq!(told(&window), said);
        let moved = |port: &String| if *port == old { new.clone() } else { port.clone() };
        assert_eq!(
            members(&window, device),
            before.iter().map(moved).collect::<Vec<_>>()
        );
        // Un seul bouton a changé, et le clavier y est.
        let now: Vec<_> = rows(&window).into_iter().map(|(name, _)| name).collect();
        let own = format!("Port de {device} : {new}");
        let expected = names.iter().enumerate();
        let expected = expected.map(|(other, name)| if other == rank { own.clone() } else { name.clone() });
        assert_eq!(now, expected.collect::<Vec<_>>());
        assert_eq!(focused(&window), Some(own));
        assert_eq!(buttons(&window)[0], "2 câbles");
        window.key_press_modifiers(Modifiers::COMMAND, Key::Z);
        settle(&mut window);
        assert_eq!(*window.state().session().document(), start);
        assert!(list_is_open(&window));
    }
}

/// Un port pris par un autre câble du faisceau se refuse, avec la phrase de la barre d'un câble.
#[test]
fn dans_un_faisceau_un_port_pris_se_refuse() {
    let mut window = chosen(Theme::Light, [1280.0, 800.0]);
    bundled(&mut window, 2);
    let start = window.state().session().document().clone();
    let twin = members(&window, "SW-Core")[1].clone();
    press(&mut window, "2 câbles");
    press(&mut window, "Port de SW-Core : 1/5");
    let why = format!("{twin} est pris par le câble vers SW-Etage2. Déplacez d'abord ce câble.");
    assert!(is_open(&window) && *window.state().session().document() == start);
    // Le dernier port n'est pas encore à l'écran.
    let taken = format!("Port {twin}, occupé");
    window.hover_at(menu(&window).center());
    wheel(&window, MouseWheelUnit::Point, 0.0, -4000.0);
    settle(&mut window);
    let place = window.get_by_label_contains(&taken).rect().center();
    click(&mut window, place, Modifiers::NONE);
    window.run();
    assert_eq!(told(&window), why);
    key(&mut window, Key::Escape);
    settle(&mut window);
    assert_eq!(focused(&window).as_deref(), Some("Port de SW-Core : 1/5"));
}

/// Tout se fait au clavier : ouvrir, aller d'une ligne à l'autre, changer, puis fermer. Échap ferme le menu, puis la liste, puis lâche
/// les câbles.
#[test]
fn la_liste_se_fait_au_clavier() {
    let mut window = chosen(Theme::Light, [1280.0, 800.0]);
    bundled(&mut window, 3);
    tab_to(&mut window, "3 câbles");
    key(&mut window, Key::Enter);
    settle(&mut window);
    let names: Vec<_> = rows(&window).into_iter().map(|(name, _)| name).collect();
    assert_eq!(names.len(), 6);
    for (press, rank) in [
        (None, 0),
        (Some(Key::ArrowRight), 1),
        (Some(Key::ArrowDown), 3),
        (Some(Key::ArrowLeft), 2),
        (Some(Key::ArrowDown), 4),
        (Some(Key::ArrowDown), 4),
        (Some(Key::ArrowUp), 2),
        (Some(Key::ArrowUp), 0),
        (Some(Key::ArrowUp), 0),
        (Some(Key::ArrowLeft), 0),
        (Some(Key::Tab), 1),
    ] {
        if let Some(press) = press {
            key(&mut window, press);
        }
        assert_eq!(focused(&window).as_ref(), Some(&names[rank]), "{press:?}");
    }
    key(&mut window, Key::Enter);
    settle(&mut window);
    assert!(is_open(&window));
    key(&mut window, Key::Escape);
    settle(&mut window);
    assert!(!is_open(&window) && list_is_open(&window));
    assert_eq!(focused(&window).as_ref(), Some(&names[1]));
    key(&mut window, Key::Escape);
    settle(&mut window);
    assert!(!list_is_open(&window));
    assert_eq!(focused(&window).as_deref(), Some("3 câbles"));
    assert_eq!(window.state().session().selection().len(), 3);
}

/// La liste s'en va avec ses câbles, et quand un autre menu s'ouvre. La refaire paraître demande de la rouvrir.
#[test]
fn la_liste_s_en_va_avec_son_faisceau() {
    let ways: [fn(&mut Window); 4] = [
        |window| press(window, "Type de câble : Fibre multimode"),
        |window| window.state_mut().session_mut().select_only([]),
        |window| choose(window, "SW-Core", "SW-Etage1"),
        |window| key(window, Key::Escape),
    ];
    for (rank, way) in ways.into_iter().enumerate() {
        let mut window = chosen(Theme::Light, [1280.0, 800.0]);
        bundled(&mut window, 2);
        let own = window.state().session().selection().to_vec();
        press(&mut window, "2 câbles");
        assert!(list_is_open(&window));
        way(&mut window);
        settle(&mut window);
        assert!(!list_is_open(&window), "{rank}");
        key(&mut window, Key::Escape);
        window.state_mut().session_mut().select_only(own);
        settle(&mut window);
        assert!(is_shown(&window, BAR) && !list_is_open(&window), "{rank}");
    }
}

/// En lecture seule, la liste ouverte le reste : ses ports se lisent, et rien ne s'y presse. Le clavier qui y était va au bouton.
#[test]
fn en_lecture_seule_la_liste_se_lit() {
    let mut window = chosen(Theme::Light, [1280.0, 800.0]);
    bundled(&mut window, 2);
    let start = window.state().session().document().clone();
    window.get_by_label("2 câbles").focus();
    window.run();
    key(&mut window, Key::Enter);
    assert!(list_is_open(&window) && focused(&window).unwrap().starts_with("Port de SW-Core"));
    let ports: Vec<String> = rows(&window).into_iter().map(|(name, _)| name).collect();
    window.state_mut().session_mut().freeze(true);
    settle(&mut window);
    assert!(list_is_open(&window) && rows(&window).is_empty());
    assert_eq!(focused(&window).as_deref(), Some("2 câbles"));
    for port in &ports {
        let place = window.get_by_role_and_label(Role::Label, port).rect();
        click(&mut window, place.center(), Modifiers::NONE);
        settle(&mut window);
        assert!(list_is_open(&window) && !is_open(&window), "{port}");
    }
    assert_eq!(*window.state().session().document(), start);
}

/// Au clavier : un seul arrêt de Tab, « 2 câbles ». Entrée ouvre et ferme la liste, Échap aussi, et le clavier reste au bouton.
#[test]
fn en_lecture_seule_un_seul_bouton_dans_la_barre_d_un_faisceau() {
    let mut window = chosen(Theme::Light, [1280.0, 800.0]);
    bundled(&mut window, 2);
    window.state_mut().session_mut().freeze(true);
    settle(&mut window);
    assert_eq!(super::locked::buttons_in(&window, BAR), ["2 câbles"]);
    window.get_by_label("2 câbles").focus();
    window.run();
    for closes in [Key::Enter, Key::Escape] {
        key(&mut window, Key::Enter);
        assert!(list_is_open(&window), "{closes:?}");
        assert_eq!(focused(&window).as_deref(), Some("2 câbles"));
        key(&mut window, closes);
        assert!(!list_is_open(&window), "{closes:?}");
        assert_eq!(focused(&window).as_deref(), Some("2 câbles"));
    }
}

/// Trop longue pour la fenêtre, la liste défile aux flèches depuis son bouton : le dernier port se lit.
#[test]
fn en_lecture_seule_une_longue_liste_defile_au_clavier() {
    let mut window = chosen(Theme::Light, [470.0, 540.0]);
    bundled(&mut window, 16);
    press(&mut window, "16 câbles");
    let (port, _) = rows(&window).pop().unwrap();
    window.state_mut().session_mut().freeze(true);
    settle(&mut window);
    let is_read = |window: &Window| seen(&window.get_by_role_and_label(Role::Label, &port)).is_some();
    assert!(!is_read(&window), "{port}");
    window.get_by_label("16 câbles").focus();
    window.run();
    for _ in 0..16 {
        key(&mut window, Key::ArrowDown);
    }
    settle(&mut window);
    assert!(is_read(&window), "{port}");
    assert_eq!(focused(&window).as_deref(), Some("16 câbles"));
}

/// En lecture, la barre est entière entre les bords à toutes les tailles, avec des noms ordinaires ou très longs.
#[test]
fn en_lecture_seule_la_barre_tient_a_toutes_les_tailles() {
    for size in [
        [470.0, 540.0],
        [620.0, 540.0],
        [900.0, 700.0],
        [1280.0, 800.0],
        [3440.0, 1440.0],
    ] {
        for is_long in [false, true] {
            let mut window = chosen(Theme::Light, size);
            if is_long {
                replace(&mut window, long_names);
            }
            window.state_mut().session_mut().freeze(true);
            settle(&mut window);
            let bar = area(&window, BAR);
            assert!(
                window.ctx.content_rect().shrink(8.0).contains_rect(bar),
                "{size:?} {bar:?}"
            );
            let mut labels = 0;
            for node in window.query_all_by_role(Role::Label) {
                if bar.intersects(node.rect()) {
                    assert!(bar.contains_rect(node.rect()), "{size:?} {:?}", node.rect());
                    labels += 1;
                }
            }
            assert_eq!(labels, 2, "{size:?} {is_long}");
        }
    }
}

/// À toutes les tailles, avec peu ou beaucoup de câbles et des noms ordinaires ou très longs : la liste est entière à l'écran, ne
/// touche pas la barre, et ses boutons ne se chevauchent pas.
#[test]
fn la_liste_tient_a_toutes_les_tailles() {
    for size in [[470.0, 540.0], [900.0, 700.0], [1280.0, 800.0], [3440.0, 1440.0]] {
        for (cables, is_long) in [(2, false), (2, true), (16, false), (16, true)] {
            let mut window = chosen(Theme::Light, size);
            bundled(&mut window, cables);
            if is_long {
                replace(&mut window, long_names);
            }
            press(&mut window, &format!("{cables} câbles"));
            let case = format!("{size:?} {cables} {is_long}");
            let list = area(&window, LIST);
            let screen = window.ctx.content_rect();
            assert!(screen.contains_rect(list), "{case} {list:?}");
            assert!(!list.intersects(area(&window, BAR)), "{case}");
            let rows = rows(&window);
            assert_eq!(rows.len(), 2 * cables, "{case}");
            let seen: Vec<_> = rows
                .iter()
                .filter(|(_, rect)| list.contains_rect(*rect) && rect.height() > 29.0)
                .collect();
            assert!(seen.len() >= 2, "{case}");
            // Elle n'est pas plus large que ses boutons, et le cadre du clavier tient autour d'eux.
            let right = rows.iter().map(|(_, rect)| rect.right()).fold(0.0, f32::max);
            assert!(list.right() - right < 26.0, "{case} {list:?} {right}");
            assert!(seen[0].1.left() - list.left() >= 8.0, "{case}");
            assert!(cables > 2 || seen.len() == 4, "{case}");
            for (rank, (_, rect)) in seen.iter().enumerate() {
                assert!(rect.width() >= 70.0 && rect.height() >= 30.0, "{case} {rect:?}");
                let others = &seen[rank + 1..];
                assert!(
                    !others
                        .iter()
                        .any(|(_, other)| other.shrink(0.5).intersects(*rect))
                );
            }
            // Le dernier se montre quand le clavier y va.
            let last = rows.last().unwrap().0.clone();
            tab_to(&mut window, &rows[1].0);
            for _ in 1..cables {
                key(&mut window, Key::ArrowDown);
            }
            assert_eq!(focused(&window).as_ref(), Some(&last), "{case}");
            settle(&mut window);
            let place = window.get_by_role_and_label(Role::Button, &last).rect();
            assert!(area(&window, LIST).contains_rect(place), "{case}");
        }
    }
}

/// La bulle d'un port pris se pose au-dessus de sa case : sous elle, « Ajouter un port et y brancher » reste entier.
#[test]
fn la_bulle_d_un_port_ne_couvre_pas_l_ajout() {
    for size in [[470.0, 540.0], [900.0, 700.0], [1280.0, 800.0]] {
        let mut all = 0;
        for name in ["SW-Core", "SW-Etage2"] {
            let mut window = chosen(Theme::Light, size);
            open_ports(&mut window, name);
            let (_, asked) = window.state().tools().asks().unwrap();
            let taken: Vec<_> = (asked.ports.iter())
                .filter(|port| port.block.is_some())
                .map(|port| {
                    (
                        texts::spoken_port(port),
                        texts::port_taken(port).unwrap().to_string(),
                    )
                })
                .collect();
            let mut count = 0;
            for (label, why) in taken {
                let port = seen(&window.get_by_label(&label));
                let Some(port) = port.filter(|port| menu(&window).contains_rect(*port)) else {
                    continue;
                };
                window.hover_at(port.center());
                window.run_steps(40);
                let tip = window.get_by_label(&why).rect();
                let add = window.get_by_label("Ajouter un port et y brancher").rect();
                assert!(!tip.intersects(add), "{size:?} {label} {tip:?} {add:?}");
                assert!(!tip.intersects(port), "{size:?} {label}");
                window.event(Event::PointerGone);
                window.run_steps(4);
                count += 1;
            }
            all += count;
        }
        assert!(all > 3, "{size:?}");
    }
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
            voice: None,
        })
    }

    #[test]
    #[ignore = "ne contrôle rien : à lancer avec --ignored pour regarder les images"]
    fn ecrire_changer_de_port() {
        let folder = std::env::var_os("KYFTOPO_CAPTURES").map(PathBuf::from).unwrap();
        let _turn = crate::images::TURN.lock().unwrap_or_else(PoisonError::into_inner);
        std::fs::create_dir_all(&folder).unwrap();
        type Act = fn(&mut Window);
        let scenes: [(&str, Act); 21] = [
            ("f1-faisceau", |window| bundled(window, 2)),
            ("f2-liste", |window| {
                bundled(window, 2);
                press(window, "2 câbles");
            }),
            ("f3-liste-menu", |window| {
                bundled(window, 2);
                press(window, "2 câbles");
                press(window, "Port de SW-Core : 1/5");
            }),
            ("f4-change", |window| {
                bundled(window, 2);
                tab_to(window, "2 câbles");
                key(window, Key::Enter);
                key(window, Key::Enter);
                settle(window);
                key(window, Key::ArrowRight);
                key(window, Key::Enter);
            }),
            ("f5-seize", |window| {
                bundled(window, 16);
                press(window, "16 câbles");
            }),
            ("f6-noms-longs", |window| {
                bundled(window, 3);
                replace(window, long_names);
                press(window, "3 câbles");
            }),
            ("f7-bulle", |window| {
                open_ports(window, "SW-Core");
                let (_, asked) = window.state().tools().asks().unwrap();
                let last = asked.ports.iter().rfind(|port| port.block.is_some()).unwrap();
                let place = window.get_by_label(&texts::spoken_port(last)).rect().center();
                window.hover_at(place);
                window.run_steps(40);
            }),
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
