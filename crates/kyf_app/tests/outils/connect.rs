//! L'outil Relier : un câble en main, d'un port à l'autre (critères 1 à 8 de la partie 4).

use crate::{Bench, document};
use kyf_app::samples;
use kyf_app::shortcuts::{Action, Key, Mods};
use kyf_app::tools::{Button, Cursor, Effect, Grip, Input, Tip, Tool};
use kyf_app::{PlugPort, catalog, texts};
use kyf_edit::Side;
use kyf_model::{
    Aggregate, Device, Document, End, Interface, Link, Medium, ObjectId, PortKind, PortMode, PortVlans,
    Position, VlanId,
};
use kyf_scene::Point;

const SAME_DEVICE: &str = "Un câble relie deux équipements différents.";

/// Un équipement du catalogue, avec les ports de son type.
fn equipment(id: &str, kind: &str, x: f64, y: f64) -> Device {
    let kind = catalog::find_or_generic(kind);
    let mut rank = 0;
    let mut device = Device::new(ObjectId::new(id), kind.key, id.to_uppercase(), Position { x, y });
    device.interfaces = kind.interfaces(|| {
        rank += 1;
        ObjectId::new(format!("p{}", rank - 1))
    });
    device
}

/// Un switch, un portable et une box, loin les uns des autres, sans câble.
fn house() -> Document {
    let devices = vec![
        equipment("sw", "switch-non-administrable", 0.0, 0.0),
        equipment("pc", "pc", 400.0, 130.0),
        equipment("tv", "pc", 210.0, 400.0),
    ];
    document(devices, Vec::new())
}

fn said(effect: Effect) -> String {
    match effect {
        Effect::Say(notice) => notice.to_string(),
        other => panic!("{other:?}"),
    }
}

impl Bench {
    /// Choisit un port par son nom.
    fn plug(&mut self, name: &str) -> Effect {
        let port = self.port(name);
        self.tools.plug(PlugPort::Existing(port), &mut self.session)
    }

    fn port(&self, name: &str) -> ObjectId {
        let (_, menu) = self.tools.cable().unwrap().asks().expect("un menu de ports");
        let mut ports = menu.ports.iter();
        ports.find(|port| port.name == name).unwrap().id.clone()
    }

    /// Branche le port proposé.
    fn accept(&mut self) -> (String, Effect) {
        let (_, menu) = self.tools.cable().unwrap().asks().unwrap();
        let port = menu.proposed.clone().unwrap();
        let name = menu.ports.iter().find(|choice| choice.id == port).unwrap();
        let name = name.name.clone();
        (name, self.tools.plug(PlugPort::Existing(port), &mut self.session))
    }

    fn asks(&self) -> Option<&str> {
        Some(self.tools.cable()?.asks()?.0.as_str())
    }

    fn hint(&self) -> String {
        self.tools.cable_hint(&self.session).unwrap().to_string()
    }

    /// Les câbles : leurs deux ports.
    fn links(&self) -> Vec<(String, String)> {
        let document = self.session.document();
        let end = |end: &kyf_model::End| {
            let device = document.device(&end.device).unwrap();
            let mut ports = device.interfaces.iter();
            let port = ports.find(|port| Some(&port.id) == end.interface.as_ref());
            format!("{} {}", device.id, port.map_or("-", |port| &port.name))
        };
        let links = document.links().iter();
        links.map(|link| (end(&link.a), end(&link.b))).collect()
    }

    /// Clique un point du plan. Rend ce que donne le relâchement.
    fn click_on(&mut self, x: f64, y: f64) -> Effect {
        let at = self.screen(x, y);
        self.press_at(at, Button::Primary);
        self.release_at(at, Button::Primary)
    }

    /// Survole un point, puis remet les poignées d'accord, comme à la fin d'une image.
    fn hover(&mut self, at: Point) {
        self.move_at(at);
        self.session.hover_at(Some(at));
        self.tools.look(&self.session);
    }
}

#[test]
fn deux_clics_et_deux_ports_font_un_cable_choisi() {
    let mut bench = Bench::new(house(), 1.0);
    let start = bench.session.document().clone();
    assert_eq!(bench.tap(Mods::NONE, Key::Char('c')), Effect::None);
    assert_eq!(
        bench.hint(),
        "Câble automatique en main : cliquez le premier équipement."
    );
    assert_eq!(bench.tools.cursor(&bench.session), Cursor::Plug);
    bench.click(0.0, 0.0);
    assert_eq!(bench.asks(), Some("sw"));
    assert_eq!(bench.accept(), ("1".to_owned(), Effect::None));
    assert_eq!(
        bench.hint(),
        "Câble automatique branché sur SW : cliquez le second équipement."
    );
    // Le trait suit le pointeur, puis va à l'équipement qui est dessous.
    bench.move_to(100.0, 300.0);
    let (from, tip) = bench.tools.cable_line(&bench.session).unwrap();
    assert!(from.is_some() && tip == Tip::At(bench.screen(100.0, 300.0)));
    bench.move_to(400.0, 130.0);
    let (_, tip) = bench.tools.cable_line(&bench.session).unwrap();
    assert_eq!(tip, Tip::On(ObjectId::new("pc")));
    bench.click(400.0, 130.0);
    assert_eq!(*bench.session.document(), start);
    let (name, effect) = bench.accept();
    assert_eq!((&*name, &*said(effect)), ("Ethernet", "Câble branché."));
    // Un seul pas, et l'outil est reposé.
    assert!(bench.tools.cable().is_none());
    assert_eq!(bench.links(), [("sw 1".to_owned(), "pc Ethernet".to_owned())]);
    let link = bench.session.document().links()[0].clone();
    assert_eq!(link.medium, Medium::Copper);
    assert_eq!(bench.chosen(), [link.id.as_str()]);
    assert_eq!(bench.steps(), 1);
    bench.act(Action::Undo);
    assert_eq!(*bench.session.document(), start);
}

/// Critère 1, sur le schéma du siège.
#[test]
fn le_support_choisit_le_port_propose() {
    let mut bench = Bench::new(samples::siege().unwrap(), 1.0);
    let devices = bench.session.document().devices();
    let floor = devices.iter().find(|device| device.name == "SW-Etage2").unwrap();
    let (x, y) = (floor.position.x, floor.position.y);
    bench.session.set_view(kyf_scene::View {
        zoom: 1.0,
        origin: Point::new(x - 600.0, y - 500.0),
    });
    let mut proposed = |medium| {
        bench.tools.take_cable(Some(medium), &mut bench.session);
        bench.click(x, y);
        let (_, menu) = bench.tools.cable().unwrap().asks().unwrap();
        let id = menu.proposed.clone().unwrap();
        menu.ports.iter().find(|port| port.id == id).unwrap().clone()
    };
    // Sa première fibre, 1/25, va déjà au cœur du réseau.
    assert_eq!(proposed(Medium::MultiModeFiber).name, "1/26");
    let copper = proposed(Medium::Copper);
    assert!(copper.kind == PortKind::Copper && copper.block.is_none());
}

/// Critère 5 : le port ajouté n'arrive qu'avec le câble.
#[test]
fn un_port_ajoute_arrive_avec_le_cable_en_un_pas() {
    let mut bench = Bench::new(house(), 1.0);
    let start = bench.session.document().clone();
    let new = PlugPort::New(PortKind::Copper);
    bench.key(Mods::NONE, Key::Char('c'));
    bench.click(0.0, 0.0);
    assert_eq!(bench.tools.plug(new.clone(), &mut bench.session), Effect::None);
    assert_eq!(*bench.session.document(), start);
    assert_eq!(bench.act(Action::Cancel), Effect::Taken);
    assert_eq!(*bench.session.document(), start);
    assert!(!bench.session.can_undo() && bench.tools.cable().is_none());

    bench.key(Mods::NONE, Key::Char('c'));
    bench.click(0.0, 0.0);
    bench.tools.plug(new, &mut bench.session);
    bench.click(400.0, 130.0);
    bench.accept();
    assert_eq!(bench.links(), [("sw if1".to_owned(), "pc Ethernet".to_owned())]);
    bench.act(Action::Undo);
    assert_eq!(*bench.session.document(), start);
}

/// Critère 6 : chaque refus a sa phrase, le document reste égal et le câble en main.
#[test]
fn chaque_refus_se_dit_et_laisse_le_cable_en_main() {
    let mut start = house();
    let mut devices = start.devices().to_vec();
    let port = |rank: usize| ObjectId::new(format!("p{rank}"));
    // Les ports du switch : 1 câblé, 2 et 3 dans un agrégat dont 2 est câblé, 4 sur une autre page, 5 logique, 6 radio.
    let ports: &mut Vec<Interface> = &mut devices[0].interfaces;
    ports[3].wired_elsewhere = true;
    ports[4].nature = kyf_model::PortNature::Vlan;
    ports[5].kind = PortKind::Radio;
    let wire = |id: &str, rank: usize, other: &str| {
        let mut link = Link::new(
            ObjectId::new(id),
            ObjectId::new("sw"),
            ObjectId::new(other),
            Medium::Copper,
        );
        link.a.interface = Some(port(rank));
        link.b.interface = Some(port(0));
        link
    };
    let links = vec![wire("l1", 0, "pc"), wire("l2", 1, "tv")];
    devices.push(equipment("nas", "pc", -300.0, 300.0));
    let group = Aggregate::new(
        ObjectId::new("g"),
        ObjectId::new("sw"),
        "Po12",
        vec![port(1), port(2)],
    );
    start = document(devices, links).with_aggregates(vec![group]).unwrap();

    for (name, why) in [
        // Un port pris dit la phrase de sa bulle : elle ne parle pas du bout.
        ("1", ""),
        ("3", "membre de l'agrégat « Po12 », déjà câblé."),
        ("4", "déjà occupé par un câble, sur une autre page."),
        ("5", "port logique : pas de câble."),
        (
            "6",
            "un port radio se relie par une association, pas par un câble.",
        ),
    ] {
        let mut bench = Bench::new(start.clone(), 1.0);
        bench.key(Mods::NONE, Key::Char('c'));
        bench.click(0.0, 0.0);
        let refusal = |end: &str| {
            if why.is_empty() {
                format!("{name} est pris par le câble vers PC. Déplacez d'abord ce câble.")
            } else {
                format!("Port {end} « {name} » : {why}")
            }
        };
        assert_eq!(said(bench.plug(name)), refusal("source"));
        assert_eq!(bench.asks(), Some("sw"));
        // Au second bout.
        bench.tools.close_ports();
        bench.click(-300.0, 300.0);
        bench.accept();
        bench.click(0.0, 0.0);
        assert_eq!(said(bench.plug(name)), refusal("destination"));
        assert_eq!(*bench.session.document(), start);
        assert!(bench.tools.cable().is_some() && !bench.session.can_undo());
        // Le même équipement se refuse dès le clic, sans montrer ses ports.
        let at = bench.screen(-300.0, 300.0);
        bench.press_at(at, Button::Primary);
        assert_eq!(said(bench.release_at(at, Button::Primary)), SAME_DEVICE);
        assert!(bench.tools.cable().is_some() && bench.asks().is_none());
    }
}

/// Critère 7.
#[test]
fn un_port_partage_prend_plusieurs_cables() {
    let devices = vec![
        equipment("net", "internet", 0.0, 0.0),
        equipment("b1", "modem", 400.0, 130.0),
        equipment("b2", "modem", 210.0, 400.0),
    ];
    let mut bench = Bench::new(document(devices, Vec::new()), 1.0);
    for (x, y) in [(400.0, 130.0), (210.0, 400.0)] {
        bench.key(Mods::NONE, Key::Char('c'));
        // Le câble d'avant est choisi : C en prend un autre.
        assert!(bench.asks().is_none() && bench.tools.cable().is_some());
        bench.click(0.0, 0.0);
        bench.accept();
        bench.click(x, y);
        assert_eq!(bench.accept().0, "PON");
        bench.settle();
    }
    let document = bench.session.document();
    assert_eq!(document.links().len(), 2);
    assert!(
        document
            .links()
            .iter()
            .all(|link| link.medium == Medium::MultiModeFiber)
    );
}

/// Critère 8.
#[test]
fn un_bout_se_detache_puis_se_rebranche_ailleurs() {
    let mut bench = Bench::new(house(), 1.0);
    bench.key(Mods::NONE, Key::Char('c'));
    bench.click(0.0, 0.0);
    bench.accept();
    bench.click(400.0, 130.0);
    bench.accept();
    bench.settle();
    let start = bench.session.document().clone();
    let id = start.links()[0].id.clone();

    // Choisi, il montre ses deux bouts.
    bench.tools.look(&bench.session);
    let ends: Vec<_> = bench.tools.grips().to_vec();
    assert_eq!(ends.len(), 2);
    let (grip, at) = ends[1].clone();
    assert_eq!(grip, Grip::End(id.clone(), Side::Destination));
    bench.press_at(at, Button::Primary);
    bench.release_at(at, Button::Primary);
    assert_eq!(
        bench.hint(),
        "Bout de câble en main (l'autre reste sur SW) : cliquez l'équipement où le brancher."
    );
    // Le plan ne le montre plus à son ancienne place.
    assert!(!bench.session.aside().is_empty());
    bench.act(Action::Cancel);
    bench.tick(0.0);
    assert!(bench.session.aside().is_empty());
    assert_eq!(*bench.session.document(), start);

    bench.session.select_only([id.clone()]);
    bench.tools.look(&bench.session);
    bench.press_at(at, Button::Primary);
    bench.release_at(at, Button::Primary);
    // L'autre bout est là.
    let here = bench.screen(0.0, 0.0);
    bench.press_at(here, Button::Primary);
    assert_eq!(said(bench.release_at(here, Button::Primary)), SAME_DEVICE);
    assert!(bench.asks().is_none());
    bench.click(210.0, 400.0);
    assert_eq!(said(bench.accept().1), "Câble rebranché.");
    assert_eq!(bench.links(), [("sw 1".to_owned(), "tv Ethernet".to_owned())]);
    assert_eq!(bench.chosen(), [id.as_str()]);
    assert_eq!(bench.steps(), 2);
    // Rebranché où il était : aucun pas.
    bench.settle();
    bench.session.select_only([id]);
    bench.tools.look(&bench.session);
    let at = bench.tools.grips()[0].1;
    bench.press_at(at, Button::Primary);
    bench.release_at(at, Button::Primary);
    bench.click(0.0, 0.0);
    assert_eq!(bench.plug("1"), Effect::None);
    assert!(bench.tools.cable().is_none());
    assert_eq!(bench.steps(), 2);
}

#[test]
fn tirer_la_poignee_demande_les_deux_ports_l_un_apres_l_autre() {
    let mut bench = Bench::new(house(), 1.0);
    let over = bench.screen(0.0, 0.0);
    bench.hover(over);
    let [(grip, at)] = bench.tools.grips() else {
        panic!("{:?}", bench.tools.grips());
    };
    let (grip, at) = (grip.clone(), *at);
    assert_eq!(grip, Grip::Device(ObjectId::new("sw")));
    // En chemin vers elle, elle reste.
    for share in [0.6, 0.8, 1.0] {
        bench.hover(Point::new(over.x + (at.x - over.x) * share, over.y));
        assert_eq!(bench.tools.grips().len(), 1, "{share}");
    }
    assert_eq!(bench.tools.cursor(&bench.session), Cursor::Plug);
    bench.press_at(at, Button::Primary);
    bench.move_to(300.0, 100.0);
    let (from, _) = bench.tools.cable_line(&bench.session).unwrap();
    assert!(from.is_some());
    bench.move_to(400.0, 130.0);
    bench.release(400.0, 130.0);
    assert_eq!(bench.asks(), Some("sw"));
    bench.accept();
    assert_eq!(bench.asks(), Some("pc"));
    bench.accept();
    assert_eq!(bench.links(), [("sw 1".to_owned(), "pc Ethernet".to_owned())]);

    // Un clic sur elle ouvre les ports de son équipement ; tirée dans le vide, elle ne laisse rien.
    bench.settle();
    bench.session.select(None);
    for is_pulled in [false, true] {
        bench.hover(over);
        // Le câble a pu faire changer le nom de côté, et la poignée avec lui.
        let at = bench.tools.grips()[0].1;
        bench.press_at(at, Button::Primary);
        if is_pulled {
            bench.move_to(100.0, 300.0);
        }
        let to = if is_pulled { bench.screen(100.0, 300.0) } else { at };
        assert_eq!(bench.release_at(to, Button::Primary), Effect::None);
        assert_eq!(bench.asks(), (!is_pulled).then_some("sw"));
        assert_eq!(bench.tools.cable().is_some(), !is_pulled);
        bench.act(Action::Cancel);
    }
    assert_eq!(bench.steps(), 1);
}

#[test]
fn le_cable_en_main_ne_gene_pas_le_plan() {
    let mut bench = Bench::new(house(), 1.0);
    bench.key(Mods::NONE, Key::Char('h'));
    bench.key(Mods::NONE, Key::Char('c'));
    // La main ne brancherait rien.
    assert_eq!(bench.tools.tool(), Tool::Select);
    // Un clic dans le vide ne fait rien ; glisser déplace le plan, même depuis un équipement.
    bench.click(100.0, 300.0);
    assert!(bench.tools.cable().is_some() && bench.asks().is_none());
    let before = bench.session.view();
    let (from, to) = (bench.screen(0.0, 0.0), Point::new(700.0, 560.0));
    bench.press_at(from, Button::Primary);
    bench.move_at(to);
    assert_eq!(bench.tools.cursor(&bench.session), Cursor::Closed);
    // Échap n'abandonne que le glissement.
    assert_eq!(bench.act(Action::Cancel), Effect::Taken);
    bench.release_at(to, Button::Primary);
    assert!(bench.tools.cable().is_some() && bench.asks().is_none());
    assert_eq!(bench.session.view().origin.x, before.origin.x - 100.0);
    // Le bouton droit n'ouvre rien ; une autre fenêtre ne le repose pas.
    let at = bench.screen(0.0, 0.0);
    bench.press_at(at, Button::Secondary);
    assert_eq!(bench.release_at(at, Button::Secondary), Effect::None);
    bench.click(0.0, 0.0);
    assert_eq!(bench.give(Input::FocusLost), Effect::None);
    assert_eq!(bench.asks(), Some("sw"));
    // La croix garde le câble ; Échap repose tout, même menu ouvert.
    bench.tools.close_ports();
    assert!(bench.tools.cable().is_some());
    bench.click(0.0, 0.0);
    assert_eq!(bench.act(Action::Cancel), Effect::Taken);
    assert!(bench.tools.cable().is_none());
    assert_eq!(bench.act(Action::Cancel), Effect::Window(Action::Cancel));
}

#[test]
fn une_autre_action_repose_d_abord_le_cable() {
    let mut bench = Bench::new(house(), 1.0);
    bench.drag((0.0, 0.0), (0.0, 200.0));
    bench.settle();
    let moved = bench.places()[0];
    // Un équipement choisi : le câble en part aussitôt.
    assert_eq!(bench.act(Action::Connect), Effect::None);
    assert_eq!(bench.asks(), Some("sw"));
    assert!(bench.chosen().is_empty());
    bench.accept();
    bench.act(Action::Undo);
    assert!(bench.tools.cable().is_none());
    assert_ne!(bench.places()[0], moved);
    for action in [Action::PickHand, Action::Insert, Action::Add, Action::SelectAll] {
        bench.tools.take_cable(None, &mut bench.session);
        bench.act(action);
        assert!(bench.tools.cable().is_none(), "{action:?}");
    }
    // Une tuile et un câble ne se tiennent pas ensemble.
    bench.tools.take_cable(None, &mut bench.session);
    bench
        .tools
        .arm(catalog::find_or_generic("nas"), &mut bench.session);
    assert!(bench.tools.cable().is_none() && bench.tools.placing().is_some());
    bench.tools.take_cable(None, &mut bench.session);
    assert!(bench.tools.cable().is_some() && bench.tools.placing().is_none());
}

/// Au clavier, Tab ne s'arrête que sur les équipements tant qu'un câble est en main.
#[test]
fn entree_branche_l_equipement_qui_a_le_clavier() {
    let mut bench = Bench::new(house(), 1.0);
    for key in [Key::Enter, Key::Space] {
        // Le clavier hors du plan : Entrée n'y branche rien.
        bench.session.go_to(None, Default::default());
        bench.key(Mods::NONE, Key::Char('c'));
        assert_eq!(bench.tap(Mods::NONE, key), Effect::None);
        assert!(bench.asks().is_none());
        for (name, port) in [("sw", None), ("pc", Some(PortKind::Copper))] {
            let spot = ObjectId::new(name);
            bench.session.go_to(Some(&spot), Default::default());
            bench.tap(Mods::NONE, key);
            assert_eq!(bench.asks(), Some(name));
            match port {
                None => _ = bench.accept(),
                Some(kind) => _ = bench.tools.plug(PlugPort::New(kind), &mut bench.session),
            }
        }
        // Le clavier est à l'arrivée, pour enchaîner ; le câble est choisi.
        let link = bench.session.document().links().last().unwrap().id.clone();
        for _ in 0..2 {
            assert_eq!(bench.session.spots().current.unwrap().id.as_str(), "pc");
            assert_eq!(bench.chosen(), [link.as_str()]);
            bench.settle();
        }
        let near = bench.session.stops(true);
        for spot in [near.previous, near.next].into_iter().flatten() {
            assert!(bench.session.document().rank(&spot.id).is_some());
        }
    }
    assert_eq!(bench.steps(), 2);
}

#[test]
fn chaque_port_se_dit_et_se_compte() {
    let mut bench = Bench::new(house(), 1.0);
    bench.key(Mods::NONE, Key::Char('c'));
    bench.click(0.0, 0.0);
    bench.accept();
    bench.click(400.0, 130.0);
    bench.accept();
    bench.key(Mods::NONE, Key::Char('c'));
    bench.click(0.0, 0.0);
    let (_, menu) = bench.tools.cable().unwrap().asks().unwrap();
    assert_eq!(texts::port_state(&menu.ports[0]), "PC");
    assert_eq!(texts::spoken_port(&menu.ports[0]), "Port 1, occupé, va vers PC");
    assert_eq!(texts::port_state(&menu.ports[1]), "libre");
    assert_eq!(texts::spoken_port(&menu.ports[1]), "Port 2, libre");
    assert_eq!(
        texts::free_ports(menu.free, menu.ports.len()),
        "7 ports libres sur 8"
    );
    assert_eq!(texts::free_ports(1, 2), "1 port libre sur 2");
    assert_eq!(texts::free_ports(0, 2), "Aucun port libre sur 2");
}

/// Le commutateur et le portable reliés, le câble choisi, à ce zoom. Rend le câble.
fn wired(zoom: f64) -> (Bench, ObjectId) {
    let mut bench = Bench::new(house(), zoom);
    bench.key(Mods::NONE, Key::Char('c'));
    bench.click(0.0, 0.0);
    bench.accept();
    bench.click(400.0, 130.0);
    bench.accept();
    bench.settle();
    let id = bench.session.document().links()[0].id.clone();
    bench.tools.look(&bench.session);
    (bench, id)
}

/// Un câble choisi ne prend pas les clics de ses équipements, à aucun zoom. Trop petit, il n'a pas de poignée.
#[test]
fn l_icone_passe_avant_les_bouts_du_cable() {
    for zoom in [0.2, 0.3, 0.4, 0.6, 1.0, 2.0] {
        let (mut bench, id) = wired(zoom);
        for name in ["sw", "pc"] {
            let device = ObjectId::new(name);
            let place = bench.session.place(&device).unwrap();
            for step in 0..=10 {
                let share = f64::from(step) / 10.0;
                for at in [
                    Point::new(place.min.x + place.width() * share, place.center().y),
                    Point::new(place.center().x, place.min.y + place.height() * share),
                ] {
                    bench.session.select_only([id.clone()]);
                    bench.hover(at);
                    bench.press_at(at, Button::Primary);
                    bench.release_at(at, Button::Primary);
                    assert!(bench.tools.cable().is_none(), "{zoom} {name} {share}");
                    assert_eq!(bench.chosen(), [name], "{zoom} {share}");
                }
            }
        }
        // Rebrancher reste possible dès qu'un équipement se voit assez.
        bench.session.select_only([id.clone()]);
        bench.hover(Point::new(-1.0, -1.0));
        let ends = bench.tools.grips().to_vec();
        assert_eq!(ends.len(), if zoom < 0.4 { 0 } else { 2 }, "{zoom}");
        for (grip, at) in ends {
            assert!(bench.session.device_at(at).is_none(), "{zoom} {grip:?}");
            bench.session.select_only([id.clone()]);
            bench.hover(at);
            bench.press_at(at, Button::Primary);
            bench.release_at(at, Button::Primary);
            assert!(bench.tools.cable().is_some(), "{zoom} {grip:?}");
            bench.act(Action::Cancel);
        }
    }
}

/// À 100 %, chaque câble des modèles se rebranche par ses deux bouts.
#[test]
fn chaque_cable_des_modeles_se_rebranche() {
    use samples::Template;
    for template in [
        Template::SmallOffice,
        Template::Floor,
        Template::RemoteSite,
        Template::Lab,
        Template::DataCenter,
    ] {
        let mut bench = Bench::new(samples::template(template).unwrap(), 1.0);
        for link in bench.session.document().links().to_vec() {
            bench.session.select_only([link.id.clone()]);
            bench.tools.look(&bench.session);
            let ends = bench.tools.grips().to_vec();
            assert_eq!(ends.len(), 2, "{template:?} {:?}", link.id);
            for (grip, at) in ends {
                bench.session.select_only([link.id.clone()]);
                bench.tools.look(&bench.session);
                bench.press_at(at, Button::Primary);
                bench.release_at(at, Button::Primary);
                assert!(bench.tools.cable().is_some(), "{template:?} {grip:?}");
                bench.act(Action::Cancel);
            }
        }
    }
}

/// La pastille montrée le reste jusqu'à ce que l'on y arrive, même si un câble part du même côté.
#[test]
fn la_pastille_reste_sous_le_pointeur() {
    use samples::Template;
    let mut crossed = 0;
    for template in [Template::RemoteSite, Template::Lab, Template::DataCenter] {
        let mut bench = Bench::new(samples::template(template).unwrap(), 1.0);
        for device in bench.session.document().devices().to_vec() {
            bench.session.select(None);
            bench.hover(Point::new(-1.0, -1.0));
            let center = bench.session.place(&device.id).unwrap().center();
            bench.hover(center);
            let own = Grip::Device(device.id.clone());
            let find = |bench: &Bench| {
                let mut all = bench.tools.grips().iter();
                all.find(|(grip, _)| *grip == own).map(|(_, at)| *at)
            };
            let Some(at) = find(&bench) else {
                panic!("{template:?} {}", device.name)
            };
            for step in 0..=20 {
                let share = f64::from(step) / 20.0;
                bench.hover(Point::new(center.x + (at.x - center.x) * share, center.y));
                assert_eq!(find(&bench), Some(at), "{template:?} {} {share}", device.name);
            }
            crossed += usize::from(bench.session.target_at(at).is_some());
            bench.press_at(at, Button::Primary);
            assert!(bench.tools.cable().is_some(), "{template:?} {}", device.name);
            bench.release_at(at, Button::Primary);
            bench.act(Action::Cancel);
        }
    }
    assert!(
        crossed > 0,
        "aucun câble ne passe sous une pastille : l'essai ne dit rien"
    );
}

/// Une tuile et un câble ne se tiennent jamais ensemble, tuile glissée comprise.
#[test]
fn une_tuile_glissee_repose_le_cable() {
    let mut bench = Bench::new(house(), 1.0);
    bench.key(Mods::NONE, Key::Char('c'));
    bench.click(0.0, 0.0);
    bench.accept();
    bench
        .tools
        .carry(catalog::find_or_generic("nas"), &mut bench.session);
    assert!(bench.tools.cable().is_none() && bench.tools.placing().is_some());
    bench.tools.take_cable(None, &mut bench.session);
    assert!(bench.tools.cable().is_some() && bench.tools.placing().is_none());
}

/// Un bout détaché puis reposé, d'une façon ou d'une autre, laisse le choix d'avant.
#[test]
fn un_bout_repose_rend_le_choix_d_avant() {
    for way in ["échap", "vide", "fenêtre", "annuler"] {
        for is_chosen in [true, false] {
            let (mut bench, id) = wired(1.0);
            let start = bench.session.document().clone();
            if !is_chosen {
                bench.session.select_only([ObjectId::new("tv")]);
                let [one, two] = [(0.0, 0.0), (400.0, 130.0)].map(|(x, y)| bench.screen(x, y));
                let links = kyf_app::focus::Target::Cable(0);
                let middle = Point::new((one.x + two.x) / 2.0, (one.y + two.y) / 2.0);
                let near = (-80..80).map(|down| Point::new(middle.x, middle.y + f64::from(down)));
                let on = near
                    .into_iter()
                    .find(|at| bench.session.target_at(*at) == Some(links));
                bench.hover(on.unwrap());
            }
            let before = bench.chosen().join(" ");
            let mut ends = bench.tools.grips().iter();
            let at = ends.find(|(grip, _)| *grip == Grip::End(id.clone(), Side::Destination));
            let at = at.unwrap().1;
            bench.press_at(at, Button::Primary);
            if matches!(way, "échap" | "annuler") {
                bench.release_at(at, Button::Primary);
            } else {
                bench.move_to(100.0, 300.0);
            }
            match way {
                "échap" => _ = bench.act(Action::Cancel),
                "vide" => bench.release(100.0, 300.0),
                "fenêtre" => _ = bench.give(Input::FocusLost),
                _ => _ = bench.key(Mods::CTRL, Key::Char('z')),
            }
            assert!(bench.tools.cable().is_none(), "{way}");
            if way == "annuler" {
                // Le câble est reposé, puis le dernier pas s'annule : c'est celui qui l'avait posé.
                assert!(bench.session.document().links().is_empty());
                assert_eq!(bench.chosen().join(" "), if is_chosen { "" } else { "tv" });
            } else {
                assert_eq!(*bench.session.document(), start, "{way}");
                assert_eq!(bench.chosen().join(" "), before, "{way} {is_chosen}");
            }
        }
    }
}

/// Du port de l'équipement choisi au second équipement, la consigne dit chaque fois quoi faire.
#[test]
fn la_consigne_suit_le_cable() {
    let mut bench = Bench::new(house(), 1.0);
    bench.session.select(Some(ObjectId::new("sw")));
    bench.key(Mods::NONE, Key::Char('c'));
    assert_eq!(
        bench.hint(),
        "Câble automatique en main : choisissez le port de SW."
    );
    bench.accept();
    assert_eq!(
        bench.hint(),
        "Câble automatique branché sur SW : cliquez le second équipement."
    );
    bench.click(400.0, 130.0);
    assert_eq!(
        bench.hint(),
        "Câble automatique branché sur SW : choisissez le port de PC."
    );
    bench.accept();
    bench.settle();
    bench.tools.look(&bench.session);
    let at = bench.tools.grips()[1].1;
    bench.press_at(at, Button::Primary);
    bench.release_at(at, Button::Primary);
    bench.click(210.0, 400.0);
    assert_eq!(
        bench.hint(),
        "Bout de câble en main (l'autre reste sur SW) : choisissez le port de TV."
    );
}

/// Le clavier au câble, C puis Entrée partent de son équipement d'arrivée.
#[test]
fn c_sur_un_cable_part_de_son_arrivee() {
    let (mut bench, id) = wired(1.0);
    bench.session.go_to(Some(&id), Default::default());
    bench.key(Mods::NONE, Key::Char('c'));
    assert_eq!(bench.session.current(), Some(&ObjectId::new("pc")));
    bench.tap(Mods::NONE, Key::Enter);
    assert_eq!(bench.asks(), Some("pc"));
}

/// La barre d'un câble se montre pour un câble, ou pour tous ceux d'un agrégat, et pour rien d'autre.
#[test]
fn les_cables_d_un_seul_trait() {
    let port = |rank: usize| ObjectId::new(format!("p{rank}"));
    let mut devices = vec![
        equipment("sw", "switch-non-administrable", 0.0, 0.0),
        equipment("pc", "switch-non-administrable", 400.0, 130.0),
    ];
    devices.push(equipment("tv", "pc", 210.0, 400.0));
    let wire = |name: &str, rank: usize, other: &str, end: usize| {
        let mut link = Link::new(
            ObjectId::new(name),
            ObjectId::new("sw"),
            ObjectId::new(other),
            Medium::Copper,
        );
        link.a.interface = Some(port(rank));
        link.b.interface = Some(port(end));
        link
    };
    let links = vec![
        wire("l1", 0, "pc", 0),
        wire("l2", 1, "pc", 1),
        wire("l3", 2, "tv", 0),
    ];
    let groups = ["sw", "pc"].map(|device| {
        let id = ObjectId::new(format!("g-{device}"));
        Aggregate::new(id, ObjectId::new(device), "Po1", vec![port(0), port(1)])
    });
    let document = document(devices, links).with_aggregates(groups.to_vec()).unwrap();
    let mut bench = Bench::new(document, 1.0);
    for (names, count) in [
        ("l1", Some(1)),
        ("l3", Some(1)),
        ("l1 l2", Some(2)),
        ("l2 l1", Some(2)),
        ("l1 l3", None),
        ("l1 l2 l3", None),
        ("l1 sw", None),
        ("sw", None),
        ("sw pc", None),
        ("", None),
    ] {
        bench
            .session
            .select_only(names.split_whitespace().map(ObjectId::new));
        let found = bench.session.chosen_cables().map(|links| links.len());
        assert_eq!(found, count, "{names}");
    }
}

/// Le menu du départ ouvert, un clic sur un autre équipement prend le port en évidence et montre les siens.
#[test]
fn un_clic_sur_l_arrivee_prend_le_port_en_evidence() {
    let mut bench = Bench::new(house(), 1.0);
    let start = bench.session.document().clone();
    bench.select("sw");
    bench.act(Action::Connect);
    assert_eq!(bench.asks(), Some("sw"));
    // Le même équipement : le menu reste.
    assert_eq!(bench.click_on(0.0, 0.0), Effect::None);
    assert_eq!(bench.asks(), Some("sw"));
    assert_eq!(bench.click_on(400.0, 130.0), Effect::None);
    assert_eq!(bench.asks(), Some("pc"));
    // Un troisième équipement devient l'arrivée.
    bench.click(210.0, 400.0);
    assert_eq!(bench.asks(), Some("tv"));
    let (_, effect) = bench.accept();
    assert_eq!(said(effect), "Câble branché.");
    assert_eq!(bench.links(), [("sw 1".to_owned(), "tv Ethernet".to_owned())]);
    assert_eq!(bench.steps(), 1);
    bench.act(Action::Undo);
    assert_eq!(*bench.session.document(), start);

    // Le port où les flèches sont allées.
    bench.select("sw");
    bench.act(Action::Connect);
    let port = bench.port("3");
    bench.tools.light(Some(&port));
    bench.click(400.0, 130.0);
    bench.accept();
    assert_eq!(bench.links(), [("sw 3".to_owned(), "pc Ethernet".to_owned())]);

    // Ailleurs sur le plan, le menu se ferme et le câble reste.
    bench.act(Action::Undo);
    bench.select("sw");
    bench.act(Action::Connect);
    bench.click(-150.0, 200.0);
    assert_eq!(bench.asks(), None);
    assert!(bench.tools.cable().is_some());
}

/// Sans port libre au départ, rien n'est pris ni ajouté en silence : l'arrivée attend.
#[test]
fn sans_port_au_depart_l_arrivee_attend() {
    let mut bench = Bench::new(house(), 1.0);
    // Le seul port du portable est pris.
    bench.select("pc");
    bench.act(Action::Connect);
    bench.accept();
    bench.click(0.0, 0.0);
    bench.accept();
    let start = bench.session.document().clone();
    let ports = |bench: &Bench| {
        let devices = bench.session.document().devices().iter();
        devices.map(|device| device.interfaces.len()).sum::<usize>()
    };
    let before = ports(&bench);
    for gives_up in [true, false] {
        bench.select("pc");
        bench.act(Action::Connect);
        let effect = bench.click_on(210.0, 400.0);
        assert_eq!(said(effect), "Choisissez d'abord un port sur PC.");
        assert_eq!(bench.asks(), Some("pc"));
        // Le port pris non plus, même en évidence.
        let taken = bench.port("Ethernet");
        bench.tools.light(Some(&taken));
        let effect = bench.click_on(210.0, 400.0);
        assert_eq!(said(effect), "Choisissez d'abord un port sur PC.");
        assert_eq!(*bench.session.document(), start);
        // Un port ajouté : l'arrivée s'ouvre seule.
        let new = bench.tools.cable().unwrap().asks().unwrap().1.new_kind;
        bench.tools.plug(PlugPort::New(new), &mut bench.session);
        assert_eq!(bench.asks(), Some("tv"));
        assert_eq!(ports(&bench), before);
        if gives_up {
            // Un seul Échap repose le câble : rien n'a été ajouté.
            bench.key(Mods::NONE, Key::Escape);
            assert!(bench.tools.cable().is_none());
            assert_eq!(*bench.session.document(), start);
        }
    }
    bench.accept();
    assert_eq!((bench.links().len(), ports(&bench)), (2, before + 1));
    bench.act(Action::Undo);
    assert_eq!(*bench.session.document(), start);
}

/// Rebrancher un bout ne change pas : un clic sur un autre équipement montre ses ports.
#[test]
fn rebrancher_va_d_un_equipement_a_l_autre() {
    let (mut bench, link) = wired(1.0);
    let before = bench.links();
    let end = bench.tools.grips().iter().find_map(|(grip, place)| match grip {
        Grip::End(id, Side::Destination) if *id == link => Some(*place),
        _ => None,
    });
    let end = end.expect("la poignée du bout");
    bench.press_at(end, Button::Primary);
    bench.release_at(end, Button::Primary);
    bench.click(210.0, 400.0);
    assert_eq!(bench.asks(), Some("tv"));
    bench.click(400.0, 130.0);
    assert_eq!(bench.asks(), Some("pc"));
    assert_eq!(bench.links(), before);
}

/// Changer un port depuis la barre : le câble n'est jamais en main, il reste branché et choisi tant qu'aucun port n'est pris.
#[test]
fn chaque_bout_change_de_port_sans_quitter_la_main() {
    let (mut bench, link) = wired(1.0);
    bench.session.select_only([link.clone()]);
    let start = bench.session.document().clone();
    let own = |bench: &Bench| {
        let (_, menu) = bench.tools.asks().unwrap();
        let own = menu.ports.iter().find(|port| port.is_own).unwrap();
        assert_eq!(menu.proposed.as_ref(), Some(&own.id));
        own.id.clone()
    };
    for (side, device, other) in [(Side::Source, "sw", "pc"), (Side::Destination, "pc", "sw")] {
        assert_eq!(
            bench.tools.swap_port(&link, side, &mut bench.session),
            Effect::None
        );
        assert_eq!(bench.tools.asks().unwrap().0.as_str(), device);
        assert_eq!(bench.tools.facing(&bench.session).unwrap().as_str(), other);
        assert_eq!(bench.tools.swaps(), Some((&link, side)));
        assert!(bench.tools.cable().is_none() && bench.tools.grips().iter().next().is_none());
        // Le même bouton le ferme.
        assert_eq!(
            bench.tools.swap_port(&link, side, &mut bench.session),
            Effect::None
        );
        assert!(bench.tools.asks().is_none());
        // Le même port ne fait aucun pas, et ne dit rien.
        bench.tools.swap_port(&link, side, &mut bench.session);
        let same = PlugPort::Existing(own(&bench));
        assert_eq!(bench.tools.plug(same, &mut bench.session), Effect::None);
        assert!(bench.tools.asks().is_none());
        assert_eq!(*bench.session.document(), start);
        // Un port ajouté : un seul pas.
        bench.tools.swap_port(&link, side, &mut bench.session);
        let before = bench.tools.asks().unwrap().1.clone();
        let effect = bench
            .tools
            .plug(PlugPort::New(before.new_kind), &mut bench.session);
        let Effect::Say(notice) = effect else {
            panic!("{effect:?}")
        };
        assert!(notice.text.starts_with(" : port ") && notice.text.contains(" au lieu de "));
        assert_eq!(notice.name.as_deref(), Some(&*device.to_uppercase()));
        assert_eq!(notice.undoes, Some(bench.session.version()));
        assert!(!notice.removes);
        assert_eq!(bench.chosen(), [link.as_str()]);
        bench.act(Action::Undo);
        assert_eq!(*bench.session.document(), start);
    }
}

/// Un port pris se refuse et laisse le menu ouvert ; un autre geste le ferme, sauf déplacer le plan.
#[test]
fn le_menu_d_un_bout_se_ferme_avec_le_geste_suivant() {
    let (mut bench, link) = wired(1.0);
    bench.key(Mods::NONE, Key::Char('c'));
    bench.click(0.0, 0.0);
    bench.accept();
    bench.click(210.0, 400.0);
    bench.accept();
    bench.settle();
    bench.session.select_only([link.clone()]);
    let start = bench.session.document().clone();
    let opened = |bench: &mut Bench| {
        bench.tools.swap_port(&link, Side::Source, &mut bench.session);
        assert!(bench.tools.asks().is_some());
    };
    opened(&mut bench);
    let (_, menu) = bench.tools.asks().unwrap();
    let taken = menu
        .ports
        .iter()
        .find(|port| port.block.is_some())
        .unwrap()
        .id
        .clone();
    let effect = bench.tools.plug(PlugPort::Existing(taken), &mut bench.session);
    let taken = said(effect);
    assert!(
        taken.ends_with(" est pris par le câble vers TV. Déplacez d'abord ce câble."),
        "{taken}"
    );
    assert!(bench.tools.asks().is_some());
    // Le plan se déplace sous le menu.
    let middle = bench.screen(200.0, 200.0);
    bench.press_at(middle, Button::Middle);
    bench.release_at(middle, Button::Middle);
    assert!(bench.tools.asks().is_some());
    // Copier aussi le laisse.
    bench.act(Action::Copy);
    assert!(bench.tools.asks().is_some());
    // Un clic sur un autre équipement ne fait que le fermer.
    bench.click(210.0, 400.0);
    assert!(bench.tools.asks().is_none());
    assert_eq!(bench.chosen(), [link.as_str()]);
    opened(&mut bench);
    bench.act(Action::Cancel);
    assert!(bench.tools.asks().is_none());
    assert_eq!(bench.chosen(), [link.as_str()]);
    opened(&mut bench);
    bench.act(Action::Connect);
    assert!(bench.tools.swaps().is_none());
    bench.act(Action::Cancel);
    // Le même bout, pris à la souris : la même phrase.
    bench.session.select_only([link.clone()]);
    bench.tools.look(&bench.session);
    let end = bench.tools.grips().iter().find_map(|(grip, place)| match grip {
        Grip::End(id, Side::Source) if *id == link => Some(*place),
        _ => None,
    });
    let end = end.expect("la poignée du bout");
    bench.press_at(end, Button::Primary);
    bench.release_at(end, Button::Primary);
    bench.click(0.0, 0.0);
    assert!(bench.tools.cable().is_some() && bench.asks() == Some("sw"));
    let (_, menu) = bench.tools.asks().unwrap();
    let port = menu
        .ports
        .iter()
        .find(|port| port.block.is_some())
        .unwrap()
        .id
        .clone();
    let effect = bench.tools.plug(PlugPort::Existing(port), &mut bench.session);
    assert_eq!(said(effect), taken);
    bench.act(Action::Cancel);
    assert_eq!(*bench.session.document(), start);
}

/// Le switch relié au portable par ses ports 1, et à la box par son port 2, partagé.
fn wires(change: impl FnOnce(&mut Vec<Device>, &mut Vec<Link>)) -> Document {
    let mut devices = house().devices().to_vec();
    devices[0].interfaces[1].shared = true;
    let end = |device: &str, rank: usize| End {
        device: ObjectId::new(device),
        interface: Some(ObjectId::new(format!("p{rank}"))),
    };
    let link = |id: &str, a, b| Link::new(ObjectId::new(id), a, b, Medium::Copper);
    let mut links = vec![
        link("own", end("sw", 0), end("pc", 0)),
        link("other", end("sw", 1), end("tv", 0)),
    ];
    change(&mut devices, &mut links);
    document(devices, links)
}

fn access(vlan: u16) -> Option<PortVlans> {
    Some(PortVlans {
        mode: PortMode::Access,
        untagged: VlanId::new(vlan),
        tagged: None,
        voice: None,
    })
}

/// Change le port du bout de « own » qui est sur le switch, par la barre ou en le glissant. Rend ce qui se dit.
fn moved(bench: &mut Bench, rank: usize, by_hand: bool) -> String {
    let own = ObjectId::new("own");
    bench.settle();
    bench.session.select_only([own.clone()]);
    if by_hand {
        bench.tools.look(&bench.session);
        let end = bench.tools.grips().iter().find_map(|(grip, place)| match grip {
            Grip::End(id, Side::Source) if *id == own => Some(*place),
            _ => None,
        });
        let end = end.expect("la poignée du bout");
        bench.press_at(end, Button::Primary);
        bench.release_at(end, Button::Primary);
        bench.click(0.0, 0.0);
    } else {
        let effect = bench.tools.swap_port(&own, Side::Source, &mut bench.session);
        assert_eq!(effect, Effect::None);
    }
    let port = PlugPort::Existing(ObjectId::new(format!("p{rank}")));
    said(bench.tools.plug(port, &mut bench.session))
}

/// Le message dit que les VLAN du câble ont changé, et d'où ils viennent. Ceux d'un autre câble ne changent jamais.
#[test]
fn le_message_dit_que_les_vlan_ont_change() {
    let of_this = " Ses VLAN sont maintenant ceux de ce port.";
    let of_other = " Ses VLAN sont maintenant ceux de l'autre bout.";
    let none = " Il n'a plus de VLAN.";
    // Les VLAN des ports 1, 2 et 3 du switch, puis du portable ; le nouveau port ; ce qui s'ajoute.
    for (vlans, rank, added) in [
        ([Some(10), None, None, None], 2, ""),
        ([Some(10), None, Some(20), None], 2, of_this),
        ([Some(10), None, Some(10), None], 2, ""),
        ([None, None, Some(20), None], 2, of_this),
        ([Some(10), None, None, None], 1, none),
        ([Some(10), Some(30), None, None], 1, of_this),
        ([Some(10), None, None, Some(40)], 1, of_other),
        ([None, None, None, None], 1, ""),
    ] {
        for by_hand in [false, true] {
            let start = wires(|devices, _| {
                for (rank, vlan) in vlans[..3].iter().enumerate() {
                    devices[0].interfaces[rank].vlans = vlan.and_then(access);
                }
                devices[1].interfaces[0].vlans = vlans[3].and_then(access);
            });
            let other = |document: &Document| kyf_layout::cable_vlans(document, &document.links()[1]);
            let before = other(&start);
            let mut bench = Bench::new(start.clone(), 1.0);
            let said = moved(&mut bench, rank, by_hand);
            let plain = if by_hand {
                "Câble rebranché.".to_owned()
            } else {
                format!("SW : port {} au lieu de 1.", rank + 1)
            };
            assert_eq!(said, plain + added, "{vlans:?} {rank}");
            assert_eq!(other(bench.session.document()), before);
            assert_eq!(bench.session.document().links()[1], start.links()[1]);
            bench.act(Action::Undo);
            assert_eq!(*bench.session.document(), start);
        }
    }
}

/// Un port sans nom n'est pas dit : « au lieu de Sans nom » n'apprend rien.
#[test]
fn un_port_quitte_sans_nom_ne_se_dit_pas() {
    for name in ["", "  "] {
        let start = wires(|devices, _| name.clone_into(&mut devices[0].interfaces[0].name));
        let mut bench = Bench::new(start, 1.0);
        assert_eq!(moved(&mut bench, 2, false), "SW : port 3.");
        let mut bench = Bench::new(
            wires(|devices, _| name.clone_into(&mut devices[0].interfaces[0].name)),
            1.0,
        );
        let own = ObjectId::new("own");
        bench.tools.swap_port(&own, Side::Source, &mut bench.session);
        let port = &bench.tools.asks().unwrap().1.ports[0];
        assert_eq!(texts::spoken_port(port), "Port sans nom, ce câble");
    }
}

fn group(ports: &[usize], name: &str) -> Aggregate {
    let ports = ports.iter().map(|rank| ObjectId::new(format!("p{rank}")));
    Aggregate::new(ObjectId::new("g"), ObjectId::new("sw"), name, ports.collect())
}

/// Un câble seul n'entre pas dans un agrégat, et la phrase dit pourquoi. En le glissant, il y entre toujours.
#[test]
fn un_cable_seul_n_entre_pas_dans_un_agregat() {
    for (name, why) in [
        ("Po1", "fait partie de l'agrégat Po1."),
        (" ", "fait partie d'un agrégat."),
    ] {
        let start = wires(|_, _| ());
        let start = start.with_aggregates(vec![group(&[2, 3], name)]).unwrap();
        let mut bench = Bench::new(start.clone(), 1.0);
        assert_eq!(moved(&mut bench, 2, false), format!("3 {why}"));
        let (_, menu) = bench.tools.asks().expect("le menu reste ouvert");
        let port = &menu.ports[2];
        assert_eq!(
            texts::spoken_port(port),
            format!("Port 3, {}", why.trim_end_matches('.'))
        );
        let state = if name == "Po1" { name } else { "agrégat" };
        assert_eq!(texts::port_state(port), state);
        assert_eq!(texts::port_taken(port).unwrap().to_string(), format!("3 {why}"));
        assert_eq!(*bench.session.document(), start);
    }
}

/// Glisser un bout dit l'agrégat que le câble rejoint, celui qu'il quitte, ou les deux ; et rien s'il reste dans le même.
#[test]
fn glisser_un_bout_dit_l_agregat_rejoint_ou_quitte() {
    let named = |id: &str, ports: &[usize], name: &str| {
        let mut group = group(ports, name);
        group.id = ObjectId::new(id);
        group
    };
    for (own, other, rank, way) in [
        (&[2][..], &[3][..], 4, ""),
        (&[2], &[3], 2, " : il entre dans l'agrégat Po1"),
        (&[2], &[3], 3, " : il entre dans un agrégat"),
        (&[0, 2], &[3], 2, ""),
        (&[0, 2], &[3], 4, " : il sort de l'agrégat Po1"),
        (&[2], &[0, 3], 4, " : il sort d'un agrégat"),
        (&[0], &[3], 3, " : il passe de l'agrégat Po1 à un agrégat"),
        (&[2], &[0], 2, " : il passe d'un agrégat à l'agrégat Po1"),
    ] {
        let groups = vec![named("g1", own, "Po1"), named("g2", other, " ")];
        let start = wires(|_, _| ()).with_aggregates(groups).unwrap();
        let mut bench = Bench::new(start, 1.0);
        let said = moved(&mut bench, rank, true);
        assert_eq!(said, format!("Câble rebranché{way}."), "{own:?} {other:?} {rank}");
    }
    // Deux agrégats du même nom restent deux agrégats.
    let groups = vec![named("g1", &[0], "Po1"), named("g2", &[3], "Po1")];
    let start = wires(|_, _| ()).with_aggregates(groups).unwrap();
    let mut bench = Bench::new(start, 1.0);
    assert_eq!(
        moved(&mut bench, 3, true),
        "Câble rebranché : il passe de l'agrégat Po1 à l'agrégat Po1."
    );
}

/// Le nouveau port entre dans l'agrégat, l'ancien en sort : le message le dit, et un seul Ctrl+Z défait tout. Les VLAN du câble sont
/// ceux de l'agrégat, avant comme après : rien ne s'en dit.
#[test]
fn le_nouveau_port_entre_dans_l_agregat() {
    for (name, end, vlan) in [
        ("Po1", " dans l'agrégat Po1.", Some(10)),
        (" ", " dans l'agrégat.", None),
    ] {
        for (members, after) in [(&[0][..], &[4][..]), (&[3, 0], &[3, 4])] {
            let start = wires(|devices, _| {
                devices[0].interfaces[0].vlans = access(20);
                devices[0].interfaces[4].vlans = access(30);
            });
            let mut own = group(members, name);
            own.vlans = vlan.and_then(access);
            let start = start.with_aggregates(vec![own.clone()]).unwrap();
            let mut bench = Bench::new(start.clone(), 1.0);
            let said = moved(&mut bench, 4, false);
            assert_eq!(said, format!("SW : port 5 au lieu de 1{end}"));
            own.members = group(after, name).members;
            assert_eq!(bench.session.document().aggregates(), [own]);
            assert_eq!(bench.session.document().devices(), start.devices());
            bench.act(Action::Undo);
            assert_eq!(*bench.session.document(), start);
        }
    }
}

/// Un câble qui boucle change de port ; celui de son autre bout se montre pris.
#[test]
fn une_boucle_change_de_port() {
    let start = wires(|_, links| {
        links[0].b = End {
            device: ObjectId::new("sw"),
            interface: Some(ObjectId::new("p4")),
        };
    });
    let mut bench = Bench::new(start.clone(), 1.0);
    assert_eq!(moved(&mut bench, 4, false), "5 est l'autre bout de ce câble.");
    let port = &bench.tools.asks().unwrap().1.ports[4];
    assert_eq!(texts::spoken_port(port), "Port 5, ce câble, autre bout");
    assert_eq!(texts::port_state(port), "autre bout");
    assert_eq!(*bench.session.document(), start);
    bench.act(Action::Cancel);
    assert_eq!(moved(&mut bench, 2, false), "SW : port 3 au lieu de 1.");
}

/// En lecture seule, aucun port ne se montre.
#[test]
fn en_lecture_seule_un_port_ne_se_change_pas() {
    use kyf_app::session::Refused;
    let mut bench = Bench::new(wires(|_, _| ()), 1.0);
    bench.session.freeze(true);
    for side in [Side::Source, Side::Destination] {
        let effect = bench
            .tools
            .swap_port(&ObjectId::new("own"), side, &mut bench.session);
        assert_eq!(effect, Effect::Failed(Refused::ReadOnly));
        assert!(bench.tools.asks().is_none() && bench.tools.swaps().is_none());
    }
}

/// « Connecter » propose un port d'un agrégat sans câble : le menu écrit l'agrégat sous ce port, et le message dit que le câble y entre.
#[test]
fn connecter_dit_l_agregat_ou_le_cable_entre() {
    let named = |id: &str, device: &str, ports: &[usize], name: &str| {
        let mut group = group(ports, name);
        (group.id, group.device) = (ObjectId::new(id), ObjectId::new(device));
        group
    };
    for (groups, state, spoken, way) in [
        (vec![], "libre", "Port 1, libre", ""),
        (
            vec![named("g1", "sw", &[0, 1], "Po1")],
            "Po1",
            "Port 1, libre, fait partie de l'agrégat Po1",
            " : il entre dans l'agrégat Po1",
        ),
        (
            vec![named("g1", "sw", &[0, 1], " ")],
            "agrégat",
            "Port 1, libre, fait partie d'un agrégat",
            " : il entre dans un agrégat",
        ),
        (
            vec![named("g2", "pc", &[0], "bond0")],
            "libre",
            "Port 1, libre",
            " : il entre dans l'agrégat bond0",
        ),
        (
            vec![
                named("g1", "sw", &[0, 1], "Po1"),
                named("g2", "pc", &[0], "bond0"),
            ],
            "Po1",
            "Port 1, libre, fait partie de l'agrégat Po1",
            " : il entre dans l'agrégat Po1 et dans l'agrégat bond0",
        ),
        (
            vec![named("g1", "sw", &[0, 1], "Po1"), named("g2", "pc", &[0], "Po1")],
            "Po1",
            "Port 1, libre, fait partie de l'agrégat Po1",
            " : il entre dans l'agrégat Po1 aux deux bouts",
        ),
    ] {
        let start = house().with_aggregates(groups).unwrap();
        let mut bench = Bench::new(start.clone(), 1.0);
        bench.tap(Mods::NONE, Key::Char('c'));
        bench.click(0.0, 0.0);
        let port = bench.tools.asks().unwrap().1.ports[0].clone();
        assert_eq!(texts::port_state(&port), state, "{way}");
        assert_eq!(texts::spoken_port(&port), spoken, "{way}");
        assert_eq!(bench.accept().0, "1");
        bench.click(400.0, 130.0);
        assert_eq!(said(bench.accept().1), format!("Câble branché{way}."));
        bench.act(Action::Undo);
        assert_eq!(*bench.session.document(), start);
    }
}
