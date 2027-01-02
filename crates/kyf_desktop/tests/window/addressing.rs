//! « Adressage » : le tableau des plages, la plage ouverte, la recherche, et ce qu'ils font au plan.

use super::add::message;
use super::display::press;
use super::modify::{at, click, focused, names_chosen};
use super::ports::{click_on, id, key};
use super::properties::{alt_enter, calm, is_open as has_drawer, retype, show, tab, undo};
use super::*;
use kyf_app::addressing::{Addressing, texts};
use kyf_app::model::{
    Device, DeviceDetails, Document, End, Interface, Link, Medium, Page, PortMode, PortNature, PortVlans,
    Position, Vlan, VlanDetails, VlanId,
};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};

const PANEL: &str = "Adressage";
/// Ce qui l'ouvre.
const ADDRESSES: &str = "Adresses";
const CLOSE: &str = texts::CLOSE;
const BACK: &str = texts::BACK;
const TABLE: &str = "Plages de l'adressage";
const DETAIL: &str = "Adresses d'une plage";

fn object(text: &str) -> ObjectId {
    ObjectId::new(text)
}

fn device<'a>(all: &'a mut [Device], name: &str) -> &'a mut Device {
    all.iter_mut().find(|own| own.name == name).unwrap()
}

/// Une interface virtuelle de ce VLAN.
fn virtual_port(vlan: u16, address: &str) -> Interface {
    let name = format!("Vlan{vlan}");
    Interface {
        nature: PortNature::Vlan,
        address: Some(address.to_owned()),
        ..Interface::new(object(&name), name.as_str())
    }
}

/// Le schéma de la planche 2R : le siège, et un deuxième étage sur une autre page.
pub(crate) fn planche() -> Document {
    let siege = kyf_app::samples::siege().unwrap();
    let mut devices = siege.devices().to_vec();
    device(&mut devices, "PC-201").interfaces[0].address = Some("10.0.10.101/24".to_owned());
    let core = device(&mut devices, "SW-Core");
    for vlan in [10, 20, 30] {
        core.interfaces
            .push(virtual_port(vlan, &format!("10.0.{vlan}.1/24")));
    }
    // Un poste du VLAN 10 qui a une adresse du 20.
    let mut own = device(&mut devices, "PC-101").clone();
    (own.id, own.name) = (object("pc-104"), "PC-104".to_owned());
    own.position.x += 60.0;
    own.position.y += 110.0;
    own.interfaces[0].address = Some("10.0.20.77/24".to_owned());
    own.interfaces[0].vlans = Some(PortVlans {
        mode: PortMode::Access,
        untagged: VlanId::new(10),
        ..own.interfaces[0].vlans.clone().unwrap()
    });
    devices.push(own);
    let switch = device(&mut devices, "SW-Etage1");
    let access = switch.interfaces[0].vlans.clone();
    switch.interfaces[2].vlans = access;
    let plugged = |own: &Device, port: usize| End {
        device: own.id.clone(),
        interface: Some(own.interfaces[port].id.clone()),
    };
    let ends = (plugged(switch, 2), plugged(device(&mut devices, "PC-104"), 0));
    let mut links = siege.links().to_vec();
    links.push(Link::new(object("cable-104"), ends.0, ends.1, Medium::Copper));
    let floor = [
        ("PC-102", "pc", "10.0.10.102/24"),
        ("PC-103", "pc", "10.0.10.103/24"),
        ("Tel-202", "telephone-ip", "DHCP"),
        ("Imprimante-2", "imprimante", "10.0.60.5"),
        ("FW-3", "pare-feu", "192.168.50.1/30"),
        ("RT-3", "routeur", "192.168.50.2/30"),
    ];
    for (rank, (name, kind, address)) in floor.into_iter().enumerate() {
        let place = Position {
            x: 200.0 * rank as f64,
            y: 0.0,
        };
        let mut own = Device::new(object(name), kind, name, place);
        own.address = Some(address.to_owned());
        own.page = Some(object("etage-3"));
        devices.push(own);
    }
    let pages = [("page-1", "Page 1"), ("etage-3", "Étage 3")].map(|(id, name)| Page {
        id: object(id),
        name: name.to_owned(),
    });
    let vlans = siege.vlans().iter().map(|own| {
        let size = if own.number.number() == 40 { 23 } else { 24 };
        Vlan {
            details: Some(Arc::new(VlanDetails {
                subnets: vec![format!("10.0.{}.0/{size}", own.number)],
                ..VlanDetails::default()
            })),
            ..own.clone()
        }
    });
    Document::paged("Siège", pages.to_vec(), devices, links)
        .unwrap()
        .with_vlans(vlans.collect())
        .unwrap()
}

/// De très grands réseaux, de l'IPv6, des chevauchements, et trente VLAN.
#[cfg(windows)]
fn grand() -> Document {
    let mut devices = Vec::new();
    let mut put = |name: String, kind: &str, address: &str| {
        let rank = devices.len();
        let place = Position {
            x: 120.0 * (rank % 12) as f64,
            y: 120.0 * (rank / 12) as f64,
        };
        let mut own = Device::new(object(&name), kind, name.as_str(), place);
        own.address = Some(address.to_owned());
        devices.push(own);
    };
    put("RT-1".to_owned(), "routeur", "10.0.0.1/8");
    put("RT-2".to_owned(), "routeur", "172.16.4.0/31");
    put("RT-3".to_owned(), "routeur", "172.16.4.1/31");
    for rank in 1..40 {
        put(format!("PC-{rank}"), "pc", &format!("10.0.10.{rank}/23"));
        put(
            format!("SRV-{rank}"),
            "serveur",
            &format!("fd12:3456:10::{rank:x}/64"),
        );
    }
    let mut vlans = vec![
        (12, "Ateliers", "10.0.10.0/23".to_owned()),
        (10, "Bureaux", "10.0.10.0/24".to_owned()),
        (11, "Bureaux en IPv6", "fd12:3456:10::/64".to_owned()),
        (60, "Opérateur", "172.16.4.0/31".to_owned()),
    ];
    vlans.extend((100..130).map(|number| (number, "Étage", format!("10.1.{number}.0/24"))));
    let vlans = vlans.into_iter().map(|(number, name, subnet)| Vlan {
        id: object(&format!("v{number}")),
        number: VlanId::new(number).unwrap(),
        name: name.to_owned(),
        color: None,
        details: Some(Arc::new(VlanDetails {
            subnets: vec![subnet],
            ..VlanDetails::default()
        })),
    });
    let document = Document::new("Grand", devices, Vec::new()).unwrap();
    document.with_vlans(vlans.collect()).unwrap()
}

fn with(builder: HarnessBuilder<App>, document: Document) -> Window {
    let app = App::open(document, "Carte d'essai".to_owned());
    let mut window = fresh(builder, app);
    settle(&mut window);
    window
}

fn sized(size: [f32; 2], document: Document) -> Window {
    with(builder(Theme::Light, size, 1.0), document)
}

/// Attend que le panneau, ou l'onglet Réseau, montre bien ce document.
#[track_caller]
pub(crate) fn wait(window: &mut Window) {
    window.run_steps(25);
    let start = Instant::now();
    while !window.state().addressing().is_settled(window.state().session()) {
        assert!(
            start.elapsed() < Duration::from_secs(60),
            "l'adressage n'arrive pas"
        );
        std::thread::sleep(Duration::from_millis(1));
        window.step();
    }
    settle(window);
}

/// « Adresses », dans l'en-tête ou dans le menu de kyfTopo.
#[track_caller]
fn addresses(window: &mut Window) -> egui_kittest::Node<'_> {
    let name = in_header(window, ADDRESSES, ADDRESSES);
    let all = window.query_all_by_label(name);
    let mut all = all.filter(|node| matches!(node.accesskit_node().role(), Role::Button | Role::MenuItem));
    all.next().unwrap()
}

/// L'ouvre par l'en-tête, au clavier.
#[track_caller]
fn enter(window: &mut Window) {
    addresses(window).focus();
    window.run();
    key(window, Key::Enter);
    wait(window);
    assert!(is_shown(window, PANEL));
}

/// Le panneau ouvert sur la planche, dans une fenêtre de cette taille.
fn opened(size: [f32; 2]) -> Window {
    let mut window = sized(size, planche());
    enter(&mut window);
    window
}

/// Ce que dit chaque ligne d'une liste, dans l'ordre.
fn lines(window: &Window, list: &str) -> Vec<String> {
    let lists = window.query_all_by_role(Role::ListBox).filter(|own| {
        let label = own.accesskit_node().label().unwrap_or_default();
        label.starts_with("Adressage,") == (list == TABLE)
    });
    let rows = lists.flat_map(|list| {
        let rows: Vec<String> = list
            .query_all_by_role(Role::ListBoxOption)
            .filter_map(|row| row.accesskit_node().label())
            .collect();
        rows
    });
    rows.collect()
}

/// La ligne choisie d'une liste.
fn held(window: &Window) -> Option<String> {
    let mut all = window.query_all_by_role(Role::ListBoxOption);
    let row = all.find(|row| row.accesskit_node().is_selected() == Some(true))?;
    row.accesskit_node().label()
}

/// Tout ce qui se lit hors des listes.
fn read(window: &Window) -> String {
    let labels = window.query_all_by_role(Role::Label);
    let labels: Vec<String> = labels.filter_map(|node| node.accesskit_node().value()).collect();
    labels.join(" ")
}

fn page(window: &Window) -> usize {
    window.state().session().page()
}

fn has_focus(window: &Window, name: &str) -> bool {
    window.ctx.memory(|memory| memory.focused()) == Some(egui::Id::unique(name))
}

/// Le texte donné au presse-papiers à cette image.
fn copied(window: &Window) -> Option<String> {
    let commands = &window.output().platform_output.commands;
    commands.iter().find_map(|command| match command {
        egui::OutputCommand::CopyText(text) => Some(text.clone()),
        _ => None,
    })
}

/// Cherche ce texte, depuis le panneau.
#[track_caller]
fn search(window: &mut Window, text: &str) {
    let name = if window
        .query_by_role_and_label(Role::TextInput, texts::SEARCH)
        .is_some()
    {
        texts::SEARCH
    } else {
        press(window, texts::SEARCH);
        texts::SEARCH
    };
    window.get_by_role_and_label(Role::TextInput, name).focus();
    window.run();
    retype(window, text);
    window.run();
}

#[test]
fn l_en_tete_l_ouvre_et_le_tableau_dit_la_planche() {
    for size in [[470.0, 540.0], [900.0, 700.0], [1280.0, 800.0], [3440.0, 1440.0]] {
        let mut window = sized(size, planche());
        let before = Arc::clone(window.state().session().shared());
        enter(&mut window);
        let rows = lines(&window, TABLE);
        assert_eq!(
            rows[0],
            "VLAN 10, Bureaux, 10.0.10.0/24, passerelle 10.0.10.1, 4 prises, 250 libres, prochaine libre 10.0.10.2, 1 en double",
            "{size:?}"
        );
        assert!(
            window.query_by_label_contains(texts::RESERVE).is_some(),
            "{size:?}"
        );
        assert!(has_focus(&window, TABLE));
        // L'ouvrir ne change rien et ne choisit rien.
        assert!(Arc::ptr_eq(&before, window.state().session().shared()));
        assert!(names_chosen(&window).is_empty());
    }
}

/// Entrée ouvre la plage ; une flèche choisit l'équipement, et y va, page comprise.
#[test]
fn les_fleches_vont_aux_equipements_page_comprise() {
    let mut window = opened([900.0, 700.0]);
    key(&mut window, Key::Enter);
    settle(&mut window);
    assert!(lines(&window, TABLE).is_empty());
    assert!(has_focus(&window, DETAIL));
    // L'ouvrir ne fait pas bouger le plan.
    assert!(names_chosen(&window).is_empty());
    let mut seen = Vec::new();
    for pressed in [Key::Enter].into_iter().chain([Key::ArrowDown; 6]) {
        key(&mut window, pressed);
        settle(&mut window);
        seen.extend(names_chosen(&window));
    }
    seen.dedup();
    assert_eq!(seen, ["SW-Core", "PC-101", "PC-201", "PC-102", "PC-103"]);
    assert_eq!(page(&window), 1);
    assert!(is_shown(&window, PANEL));
    assert!(has_focus(&window, DETAIL));
    // « ← » revient au tableau, sur la même plage.
    key(&mut window, Key::ArrowLeft);
    assert!(has_focus(&window, TABLE));
    assert!(held(&window).unwrap().starts_with("VLAN 10"));
}

#[test]
fn un_clic_ouvre_la_plage_puis_va_a_l_equipement() {
    let mut window = opened([1280.0, 800.0]);
    let row = |window: &Window, text: &str| {
        let mut rows = window.query_all_by_role(Role::ListBoxOption);
        let row = rows.find(|row| {
            let label = row.accesskit_node().label().unwrap_or_default();
            label.contains(text)
        });
        row.unwrap().rect().center()
    };
    let place = row(&window, "Téléphonie");
    click(&mut window, place, Modifiers::NONE);
    window.run();
    // À côté du tableau, il reste là.
    assert!(!lines(&window, TABLE).is_empty());
    let place = row(&window, "Tel-201");
    click(&mut window, place, Modifiers::NONE);
    settle(&mut window);
    assert_eq!(names_chosen(&window), ["Tel-201"]);
    assert!(is_shown(&window, PANEL));
    assert!(!has_drawer(&window));
}

/// Un équipement que cache un voisinage : y aller remontre toute la page.
#[test]
fn aller_a_un_equipement_cache_remontre_la_page() {
    let mut window = sized([1280.0, 800.0], planche());
    let floor = super::ports::id(&window, "SW-Etage1");
    window.state_mut().session_mut().select(Some(floor));
    super::typed(&window, "n");
    settle(&mut window);
    assert!(window.state().session().neighbours().is_some());
    enter(&mut window);
    assert!(window.state().session().neighbours().is_some());
    for text in ["Téléphonie", "Tel-201"] {
        let mut rows = window.query_all_by_role(Role::ListBoxOption);
        let row = rows.find(|row| {
            let label = row.accesskit_node().label().unwrap_or_default();
            label.contains(text)
        });
        let place = row.unwrap().rect().center();
        drop(rows);
        click(&mut window, place, Modifiers::NONE);
        settle(&mut window);
    }
    assert_eq!(names_chosen(&window), ["Tel-201"]);
    assert!(window.state().session().neighbours().is_none());
}

/// Étroit : « ← » revient au tableau, la croix ferme, et « Toute la hauteur » se reprend.
#[test]
fn les_boutons_de_sa_tete() {
    for size in [[470.0, 540.0], [900.0, 700.0]] {
        let mut window = opened(size);
        let half = area(&window, PANEL);
        key(&mut window, Key::Enter);
        press(&mut window, texts::EXPAND);
        settle(&mut window);
        let full = area(&window, PANEL);
        assert!(full.height() > half.height() + 100.0, "{size:?}");
        press(&mut window, texts::SHRINK);
        settle(&mut window);
        assert_eq!(area(&window, PANEL), half);
        press(&mut window, BACK);
        settle(&mut window);
        assert_eq!(lines(&window, TABLE).len(), lines(&opened(size), TABLE).len());
        press(&mut window, CLOSE);
        settle(&mut window);
        assert!(!is_shown(&window, PANEL));
    }
}

/// « Hors de leur plage » dit pourquoi, et ce qui n'est pas compté le dit aussi.
#[test]
fn hors_de_leur_plage_dit_pourquoi() {
    let mut window = opened([900.0, 700.0]);
    key(&mut window, Key::End);
    key(&mut window, Key::Enter);
    let all = lines(&window, DETAIL).join("\n");
    assert!(all.contains("10.0.20.77") && all.contains("PC-104"), "{all}");
    assert!(all.contains("DHCP") && all.contains("sans masque"), "{all}");
    let said = read(&window);
    assert!(
        said.contains("Branché sur le VLAN 10, dont la plage est 10.0.10.0/24."),
        "{said}"
    );
}

/// Échap : la recherche, la plage ouverte, la hauteur, puis le panneau. Le clavier ne se perd jamais.
#[test]
fn echap_remonte_d_un_pas_a_la_fois() {
    let mut window = opened([900.0, 700.0]);
    press(&mut window, texts::EXPAND);
    settle(&mut window);
    let full = area(&window, PANEL).height();
    window.get_by_role(Role::ListBox).focus();
    window.run();
    key(&mut window, Key::Enter);
    search(&mut window, "PC-201");
    // Son adresse est en double : les deux équipements se montrent.
    assert_eq!(lines(&window, DETAIL).len(), 2);
    key(&mut window, Key::Escape);
    assert!(lines(&window, DETAIL).len() > 4);
    key(&mut window, Key::Escape);
    assert!(!lines(&window, TABLE).is_empty());
    key(&mut window, Key::Escape);
    settle(&mut window);
    assert!(area(&window, PANEL).height() < full - 100.0);
    assert!(is_shown(&window, PANEL));
    key(&mut window, Key::Escape);
    settle(&mut window);
    assert!(!is_shown(&window, PANEL));
}

#[test]
fn chercher_une_adresse_libre_le_dit() {
    for size in [[470.0, 540.0], [1280.0, 800.0]] {
        let mut window = opened(size);
        search(&mut window, "10.0.10.50");
        let said = lines(&window, DETAIL).join(" ") + &read(&window);
        assert!(said.contains("Libre sur ce schéma"), "{said}");
        search(&mut window, "10.0.10.101");
        let found = lines(&window, DETAIL).join("\n");
        assert!(found.contains("PC-101") && found.contains("PC-201"), "{found}");
        // Entrée, du champ : le premier, choisi sur le plan.
        key(&mut window, Key::Enter);
        settle(&mut window);
        assert_eq!(names_chosen(&window).len(), 1, "{size:?}");
    }
}

/// Ctrl+C : la prochaine libre d'une plage, l'adresse d'une ligne. Le bouton : tout le tableau.
#[test]
fn copier_une_adresse_ou_le_tableau() {
    let mut window = opened([1280.0, 800.0]);
    window.event(Event::Copy);
    window.step();
    assert_eq!(copied(&window).as_deref(), Some("10.0.10.2"));
    window.run();
    assert!(message(&window).contains("10.0.10.2 copiée."));
    key(&mut window, Key::Enter);
    key(&mut window, Key::End);
    key(&mut window, Key::ArrowUp);
    window.event(Event::Copy);
    window.step();
    assert!(copied(&window).unwrap().starts_with("10.0.10.10"));
    window.run();
    window
        .get_by_role_and_label(Role::Button, texts::COPY_TABLE)
        .focus();
    window.run();
    window.key_press(Key::Enter);
    window.step();
    window.step();
    let table = copied(&window);
    window.run();
    assert!(message(&window).contains("6 plages copiées, à coller dans un tableur."));
    if let Some(table) = table {
        assert!(table.starts_with("VLAN\t"), "{table}");
    }
}

/// Dans le panneau, aucune touche n'efface ni ne déplace ce qui est choisi sur le plan.
#[test]
fn ses_touches_ne_modifient_rien() {
    let mut window = opened([1280.0, 800.0]);
    key(&mut window, Key::Enter);
    key(&mut window, Key::ArrowDown);
    settle(&mut window);
    let before = Arc::clone(window.state().session().shared());
    for (modifiers, pressed) in [
        (Modifiers::NONE, Key::Delete),
        (Modifiers::NONE, Key::Backspace),
        (Modifiers::COMMAND, Key::D),
        (Modifiers::NONE, Key::F2),
        (Modifiers::SHIFT, Key::ArrowUp),
    ] {
        window.key_press_modifiers(modifiers, pressed);
        window.run();
    }
    window.event(Event::Cut);
    window.event(Event::Paste("PC-9".to_owned()));
    window.run();
    settle(&mut window);
    assert!(Arc::ptr_eq(&before, window.state().session().shared()));
}

/// Le calcul se garde tant que le schéma ne change pas, et se refait quand il change, sans perdre la plage.
#[test]
fn le_calcul_se_garde_et_suit_le_schema() {
    let mut window = opened([1280.0, 800.0]);
    key(&mut window, Key::ArrowDown);
    let runs = window.state().addressing().runs();
    for _ in 0..5 {
        wheel(&window, MouseWheelUnit::Line, 0.0, -1.0);
        window.run_steps(20);
    }
    wait(&mut window);
    assert_eq!(window.state().addressing().runs(), runs);
    let device = id(&window, "SRV-Web");
    let command = kyf_app::Command::SetAddress {
        device,
        port: None,
        address: "10.0.20.2/24".to_owned(),
    };
    window.state_mut().session_mut().play(&command).unwrap();
    wait(&mut window);
    assert_eq!(window.state().addressing().runs(), runs + 1);
    let row = held(&window).unwrap();
    assert!(
        row.starts_with("VLAN 20") && row.contains("prochaine libre 10.0.20.3"),
        "{row}"
    );
}

/// Dans « Réseau » : un doublon propose la prochaine libre, un clic la donne, un seul Ctrl+Z la reprend.
#[test]
fn le_reseau_donne_la_prochaine_libre() {
    let mut window = sized([1280.0, 800.0], planche());
    show(&mut window, "PC-201");
    tab(&mut window, "Réseau");
    wait(&mut window);
    let said = read(&window);
    assert!(said.contains("Prochaine libre dans Bureaux"), "{said}");
    assert!(said.contains("10.0.10.2"), "{said}");
    press(&mut window, "La donner à PC-201");
    calm(&mut window);
    let port = |window: &Window| {
        super::properties::device(window, "PC-201").interfaces[0]
            .address
            .clone()
    };
    assert_eq!(port(&window).as_deref(), Some("10.0.10.2/24"));
    // Ce qu'elle remplace se dit : rien ne se perd en silence.
    let said = message(&window);
    assert!(
        said.contains("10.0.10.2 est à PC-201, à la place de 10.0.10.101/24."),
        "{said}"
    );
    wait(&mut window);
    assert!(window.query_by_label("La donner à PC-201").is_none());
    undo(&mut window);
    assert_eq!(port(&window).as_deref(), Some("10.0.10.101/24"));
}

/// PC-201, avec un second port qui a son adresse, et l'onglet Réseau ouvert.
fn two_ports() -> Window {
    let mut window = two_ports_closed();
    tab(&mut window, "Réseau");
    wait(&mut window);
    window
}

/// Le même, avant que l'onglet ne s'ouvre.
fn two_ports_closed() -> Window {
    let document = planche();
    let mut devices = document.devices().to_vec();
    let mut second = Interface::new(object("eth1"), "eth1");
    second.address = Some("10.0.10.50/24".to_owned());
    device(&mut devices, "PC-201").interfaces.push(second);
    let pages = document.pages().to_vec();
    let links = document.links().to_vec();
    let vlans = document.vlans().to_vec();
    let document = Document::paged("Siège", pages, devices, links).unwrap();
    let mut window = sized([1280.0, 800.0], document.with_vlans(vlans).unwrap());
    show(&mut window, "PC-201");
    window
}

/// Les calculs qui partent maintenant attendent que l'essai les laisse finir.
fn hold_back(window: &mut Window) -> Arc<(Mutex<bool>, Condvar)> {
    let gate = Arc::new((Mutex::new(false), Condvar::new()));
    let own = Arc::clone(&gate);
    window.state_mut().set_addressing(Arc::new(move |document| {
        let mut open = own.0.lock().unwrap();
        while !*open {
            open = own.1.wait(open).unwrap();
        }
        Addressing::new(document)
    }));
    gate
}

fn let_through(gate: &(Mutex<bool>, Condvar)) {
    *gate.0.lock().unwrap() = true;
    gate.1.notify_all();
}

/// Une fenêtre où « Adresses » est dans le menu de kyfTopo, et « Revue » encore dans l'en-tête.
const FOLDED: [f32; 2] = [520.0, 700.0];

/// Ouvre le menu de kyfTopo, et met le clavier sur « Adresses ».
fn point_at_it(window: &mut Window) {
    window
        .get_by_role_and_label(Role::Button, "Menu de kyfTopo")
        .click();
    window.run_steps(3);
    window.get_by_role_and_label(Role::MenuItem, ADDRESSES).focus();
    window.run_steps(3);
}

/// La revue calcule à part. Un menu ouvert entre-temps garde le clavier : Entrée y choisit toujours la ligne que l'on voit.
#[test]
fn la_revue_qui_arrive_laisse_le_clavier_au_menu() {
    static IS_FREE: AtomicBool = AtomicBool::new(false);
    fn late(document: &Arc<Document>) -> kyf_app::review::Review {
        let start = Instant::now();
        while !IS_FREE.load(Ordering::SeqCst) && start.elapsed() < Duration::from_secs(30) {
            std::thread::sleep(Duration::from_millis(1));
        }
        kyf_app::review::review(document)
    }
    let mut window = sized(FOLDED, planche());
    window.state_mut().review_with(late);
    press(&mut window, "Revue");
    window.run_steps(5);
    point_at_it(&mut window);
    IS_FREE.store(true, Ordering::SeqCst);
    super::review::wait(&mut window);
    assert_eq!(focused(&window).as_deref(), Some(ADDRESSES));
    key(&mut window, Key::Enter);
    wait(&mut window);
    assert!(is_shown(&window, PANEL) && !is_shown(&window, "Revue"));
}

/// Lui non plus ne le prend pas à un menu. Fermé, le menu le lui laisse.
#[test]
fn l_adressage_qui_arrive_laisse_le_clavier_au_menu() {
    let mut window = sized(FOLDED, planche());
    let gate = hold_back(&mut window);
    point_at_it(&mut window);
    key(&mut window, Key::Enter);
    window.run_steps(5);
    point_at_it(&mut window);
    let_through(&gate);
    wait(&mut window);
    assert_eq!(focused(&window).as_deref(), Some(ADDRESSES));
    key(&mut window, Key::Escape);
    settle(&mut window);
    assert!(is_shown(&window, PANEL));
    let own = focused(&window);
    assert!(
        own.as_ref().is_some_and(|line| line.starts_with("VLAN 10, ")),
        "{own:?}"
    );
}

/// Ouvre « Relation » pendant que la liste se calcule, et met le clavier sur « Utilise ».
fn point_at_uses(window: &mut Window) {
    window.get_by_role_and_label(Role::Button, "Relation").click();
    window.run_steps(3);
    window.get_by_role_and_label(Role::MenuItem, "Utilise").focus();
    window.run_steps(3);
}

/// « Utilise », pris au clavier, mène au plan : la liste qui attendait la fin du menu n'y prend plus rien.
#[track_caller]
fn uses(window: &mut Window) {
    assert_eq!(focused(window).as_deref(), Some("Utilise"));
    key(window, Key::Enter);
    settle(window);
    // Le premier équipement du plan.
    assert_eq!(focused(window).as_deref(), Some("Internet, Internet"));
    assert!(window.state().tools().relating().is_some());
}

#[test]
fn la_revue_qui_attend_un_menu_ne_reprend_pas_le_clavier_au_plan() {
    static IS_FREE: AtomicBool = AtomicBool::new(false);
    fn late(document: &Arc<Document>) -> kyf_app::review::Review {
        let start = Instant::now();
        while !IS_FREE.load(Ordering::SeqCst) && start.elapsed() < Duration::from_secs(30) {
            std::thread::sleep(Duration::from_millis(1));
        }
        kyf_app::review::review(document)
    }
    let mut window = sized([1280.0, 800.0], planche());
    window.state_mut().review_with(late);
    press(&mut window, "Revue");
    window.run_steps(5);
    point_at_uses(&mut window);
    IS_FREE.store(true, Ordering::SeqCst);
    super::review::wait(&mut window);
    uses(&mut window);
    assert!(is_shown(&window, "Revue"));
}

#[test]
fn l_adressage_qui_attend_un_menu_ne_reprend_pas_le_clavier_au_plan() {
    let mut window = sized([1280.0, 800.0], planche());
    let gate = hold_back(&mut window);
    addresses(&mut window).focus();
    window.run();
    key(&mut window, Key::Enter);
    window.run_steps(5);
    point_at_uses(&mut window);
    let_through(&gate);
    wait(&mut window);
    uses(&mut window);
    assert!(is_shown(&window, PANEL));
}

/// F6 mène à l'en-tête ou au pied pendant le calcul : la liste qui arrive n'y prend pas le clavier.
#[test]
fn l_adressage_qui_arrive_laisse_le_clavier_ou_f6_l_a_mene() {
    let mut reached = [0; 2];
    for (held, count) in [(Modifiers::NONE, 3), (Modifiers::NONE, 4), (Modifiers::SHIFT, 1)] {
        let mut window = sized([1280.0, 800.0], planche());
        let gate = hold_back(&mut window);
        addresses(&mut window).focus();
        window.run();
        key(&mut window, Key::Enter);
        window.run_steps(5);
        for _ in 0..count {
            window.key_press_modifiers(held, Key::F6);
            window.run_steps(3);
        }
        let name = focused(&window).unwrap_or_default();
        let bars = ["Menu de kyfTopo", "Page 1"].map(|bar| name.starts_with(bar));
        assert!(bars.contains(&true), "{held:?} {count} : {name}");
        let_through(&gate);
        wait(&mut window);
        assert_eq!(
            focused(&window).as_deref(),
            Some(name.as_str()),
            "{held:?} {count}"
        );
        for (count, is_here) in reached.iter_mut().zip(bars) {
            *count += usize::from(is_here);
        }
    }
    assert!(reached.iter().all(|count| *count > 0), "{reached:?}");
}

const GIVE: &str = "La donner à PC-201";

/// Le premier calcul peut être long : l'onglet s'ouvre sans rien proposer, et la proposition arrive avec lui.
#[test]
fn le_reseau_s_ouvre_avant_le_premier_calcul() {
    let mut window = two_ports_closed();
    let gate = hold_back(&mut window);
    super::properties::tab_at_once(&mut window, "Réseau");
    for _ in 0..120 {
        window.step();
        assert!(window.query_by_label(GIVE).is_none());
    }
    let own = window.state();
    assert!(
        !own.addressing().is_settled(own.session()),
        "le calcul est retenu"
    );
    let_through(&gate);
    wait(&mut window);
    assert!(window.query_by_label(GIVE).is_some());
}

/// Un champ s'écrit, et l'adressage se relit, aussi lentement qu'il veut : le bouton reste à chaque image, et il sert.
#[test]
fn le_bouton_tient_pendant_que_l_adressage_se_relit() {
    let mut window = two_ports();
    let gate = hold_back(&mut window);
    super::properties::enter(&mut window, "Adresse du port eth1");
    retype(&mut window, "10.0.10.60/24");
    key(&mut window, Key::Tab);
    for image in 0..120 {
        window.step();
        assert!(window.query_by_label(GIVE).is_some(), "image {image}");
    }
    let own = window.state();
    assert!(
        !own.addressing().is_settled(own.session()),
        "le calcul est retenu"
    );
    press(&mut window, GIVE);
    calm(&mut window);
    let own = super::properties::device(&window, "PC-201");
    let all = own.interfaces.iter().filter_map(|port| port.address.clone());
    assert_eq!(all.collect::<Vec<_>>(), ["10.0.10.2/24", "10.0.10.60/24"]);
    // Donnée, elle ne se propose plus, sans attendre.
    assert!(window.query_by_label(GIVE).is_none());
    let_through(&gate);
    wait(&mut window);
    assert!(window.query_by_label(GIVE).is_none());
}

/// La proposition d'un autre moment ne revient pas avec son équipement : il faut un calcul à jour.
#[test]
fn une_proposition_perimee_ne_revient_pas() {
    let mut window = two_ports();
    assert!(window.query_by_label(GIVE).is_some());
    show(&mut window, "PC-101");
    let command = kyf_app::Command::SetAddress {
        device: id(&window, "PC-201"),
        port: Some(
            super::properties::device(&window, "PC-201").interfaces[0]
                .id
                .clone(),
        ),
        address: "10.0.10.70/24".to_owned(),
    };
    window.state_mut().session_mut().play(&command).unwrap();
    let gate = hold_back(&mut window);
    window.step();
    click_on(&mut window, "PC-201");
    for image in 0..60 {
        assert!(window.query_by_label(GIVE).is_none(), "image {image}");
        window.step();
    }
    let_through(&gate);
    wait(&mut window);
    assert!(window.query_by_label(GIVE).is_none());
}

/// Une adresse se tape dans un champ, puis « La donner » se clique : le clic garde la saisie et donne l'adresse, du premier coup.
#[test]
fn taper_puis_donner_se_fait_en_un_clic() {
    for typed in ["10.0.10.40/24", "10.0.10.2/24", "DHCP"] {
        let mut window = two_ports();
        super::properties::enter(&mut window, "Adresse de gestion");
        retype(&mut window, typed);
        let place = window.get_by_label(GIVE).rect().center();
        click(&mut window, place, Modifiers::NONE);
        window.run_steps(30);
        calm(&mut window);
        let own = super::properties::device(&window, "PC-201");
        assert_eq!(own.address.as_deref(), Some(typed));
        // L'adresse de gestion est souvent celle d'un port : les deux vont ensemble.
        assert_eq!(
            own.interfaces[0].address.as_deref(),
            Some("10.0.10.2/24"),
            "{typed}"
        );
    }
}

/// Le bouton tient encore pendant que l'adressage se relit, et une adresse prise entre-temps ne se donne pas.
#[test]
fn une_adresse_prise_entre_temps_ne_se_donne_pas() {
    let mut window = two_ports();
    super::properties::enter(&mut window, "Adresse du port eth1");
    retype(&mut window, "10.0.10.2/24");
    let place = window.get_by_label(GIVE).rect().center();
    click(&mut window, place, Modifiers::NONE);
    let said = message(&window);
    assert!(said.contains("10.0.10.2 n'est plus libre."), "{said}");
    wait(&mut window);
    let own = super::properties::device(&window, "PC-201");
    let all = own.interfaces.iter().filter_map(|port| port.address.clone());
    assert_eq!(all.collect::<Vec<_>>(), ["10.0.10.101/24", "10.0.10.2/24"]);
    // La suivante se propose, et se donne.
    assert!(read(&window).contains("10.0.10.3"), "{}", read(&window));
    press(&mut window, GIVE);
    calm(&mut window);
    let own = super::properties::device(&window, "PC-201");
    assert_eq!(own.interfaces[0].address.as_deref(), Some("10.0.10.3/24"));
}

/// Le schéma change pendant que l'adressage se relit, et le bouton d'avant se clique : ce que dit alors le message, et l'adresse du port.
fn changed_then_given(name: &str, command: impl FnOnce(&Window) -> kyf_app::Command) -> (String, String) {
    let mut window = two_ports();
    show(&mut window, name);
    wait(&mut window);
    let give = format!("La donner à {name}");
    assert!(window.query_by_label(&give).is_some());
    let gate = hold_back(&mut window);
    let command = command(&window);
    window.state_mut().session_mut().play(&command).unwrap();
    window.step();
    let version = window.state().session().version();
    press(&mut window, &give);
    let said = message(&window);
    assert_eq!(window.state().session().version(), version, "{said}");
    let_through(&gate);
    wait(&mut window);
    assert!(window.query_by_label(&give).is_none());
    let own = super::properties::device(&window, name);
    (said, own.interfaces[0].address.clone().unwrap())
}

/// L'adresse du premier port de cet équipement, tapée à la main.
fn by_hand(window: &Window, name: &str, address: &str) -> kyf_app::Command {
    let own = super::properties::device(window, name);
    kyf_app::Command::SetAddress {
        device: own.id.clone(),
        port: Some(own.interfaces[0].id.clone()),
        address: address.to_owned(),
    }
}

/// Le port passe au VLAN 20 : son adresse y est à sa place, et la proposition du VLAN 10 ne vaut plus.
#[test]
fn une_adresse_devenue_juste_ne_se_remplace_pas() {
    let (said, kept) = changed_then_given("PC-104", |window| {
        let own = super::properties::device(window, "PC-104");
        kyf_app::Command::SetPorts {
            device: own.id.clone(),
            ports: vec![own.interfaces[0].id.clone()],
            setting: kyf_app::PortSetting::Vlans(kyf_app::VlanSetting::Access(VlanId::new(20))),
        }
    });
    assert!(
        said.contains("10.0.10.2 ne convient plus : elle n'est pas donnée à PC-104."),
        "{said}"
    );
    assert_eq!(kept, "10.0.20.77/24");
}

/// Le doublon se corrige à la main : l'adresse tapée reste.
#[test]
fn un_doublon_corrige_a_la_main_ne_se_remplace_pas() {
    let (said, kept) = changed_then_given("PC-201", |window| by_hand(window, "PC-201", "10.0.10.70/24"));
    assert!(
        said.contains("10.0.10.2 ne convient plus : elle n'est pas donnée à PC-201."),
        "{said}"
    );
    assert_eq!(kept, "10.0.10.70/24");
}

/// Tapée à la main, l'adresse est déjà là : le clic le dit.
#[test]
fn une_adresse_deja_tapee_se_dit() {
    for address in ["10.0.10.2/24", "10.0.10.2"] {
        let (said, kept) = changed_then_given("PC-201", |window| by_hand(window, "PC-201", address));
        assert!(said.contains("10.0.10.2 est déjà à PC-201."), "{said}");
        assert_eq!(kept, address);
    }
}

/// Les mêmes, tapées dans le champ du port, que le clic quitte.
#[test]
fn corriger_le_champ_puis_donner_garde_la_correction() {
    for (address, expected) in [
        (
            "10.0.10.70/24",
            "10.0.10.2 ne convient plus : elle n'est pas donnée à PC-201.",
        ),
        ("10.0.10.2/24", "10.0.10.2 est déjà à PC-201."),
    ] {
        let mut window = two_ports();
        super::properties::enter(&mut window, "Adresse du port Ethernet");
        retype(&mut window, address);
        let place = window.get_by_label(GIVE).rect().center();
        click(&mut window, place, Modifiers::NONE);
        let said = message(&window);
        assert!(said.contains(expected), "{said}");
        calm(&mut window);
        let own = super::properties::device(&window, "PC-201");
        assert_eq!(own.interfaces[0].address.as_deref(), Some(address));
    }
}

/// Mal écrite sur un équipement, ou dans une note, une adresse ne se propose plus et la recherche ne la dit pas libre.
#[test]
fn une_adresse_mal_ecrite_ne_se_dit_pas_libre() {
    for size in [[470.0, 540.0], [1280.0, 800.0]] {
        let mut window = opened(size);
        let device = id(&window, "PC-102");
        let command = kyf_app::Command::SetAddress {
            device,
            port: None,
            address: "10.0.10.2 (VIP)".to_owned(),
        };
        window.state_mut().session_mut().play(&command).unwrap();
        wait(&mut window);
        let row = lines(&window, TABLE).remove(0);
        assert!(row.contains("prochaine libre 10.0.10.3"), "{size:?} {row}");
        search(&mut window, "10.0.10.2");
        let found = lines(&window, DETAIL).join(" | ");
        assert!(
            found.contains("PC-102") && !found.contains("Libre"),
            "{size:?} {found}"
        );
        let command = kyf_app::Command::Rename {
            device: id(&window, "PC-103"),
            name: "Ancien 10.0.10.3".to_owned(),
        };
        window.state_mut().session_mut().play(&command).unwrap();
        wait(&mut window);
        search(&mut window, "10.0.10.3");
        let found = lines(&window, DETAIL);
        assert_eq!(
            found,
            ["10.0.10.3, À vérifier, Écrite sur Ancien 10.0.10.3"],
            "{size:?}"
        );
    }
}

/// Un autre onglet, panneau ouvert : il montre l'autre schéma, et jamais, même une image, les adresses de celui d'avant.
#[test]
fn changer_d_onglet_panneau_ouvert_suit_le_schema() {
    for size in [[470.0, 540.0], [1280.0, 800.0]] {
        let mut window = opened(size);
        key(&mut window, Key::ArrowDown);
        key(&mut window, Key::Enter);
        settle(&mut window);
        let first = lines(&window, DETAIL);
        assert!(first.iter().any(|row| row.contains("PC-104")), "{first:?}");
        window.key_press_modifiers(Modifiers::COMMAND, Key::N);
        for _ in 0..40 {
            window.step();
            assert!(lines(&window, TABLE).is_empty() && lines(&window, DETAIL).is_empty());
        }
        wait(&mut window);
        assert!(is_shown(&window, PANEL), "{size:?}");
        assert!(read(&window).contains(texts::EMPTY), "{size:?}");
        window.key_press_modifiers(Modifiers::COMMAND, Key::Tab);
        for _ in 0..40 {
            window.step();
            // Rien de l'autre : il disait « Aucune adresse ».
            let rows = lines(&window, DETAIL);
            assert!(rows.is_empty() || rows == first || rows.iter().all(|row| row.starts_with("10.0.")));
        }
        wait(&mut window);
        assert!(!read(&window).contains(texts::EMPTY), "{size:?}");
        // Et le clavier y mène encore à un équipement.
        search(&mut window, "PC-104");
        key(&mut window, Key::Enter);
        settle(&mut window);
        assert_eq!(names_chosen(&window), ["PC-104"], "{size:?}");
    }
}

/// « Adressage… », de l'onglet Réseau : le tiroir laisse la place, et revient avec le clavier sur le lien.
#[test]
fn le_lien_du_reseau_l_ouvre_et_rend_le_clavier() {
    let mut window = sized([1280.0, 800.0], planche());
    show(&mut window, "PC-101");
    tab(&mut window, "Réseau");
    window.get_by_label(texts::OPEN).focus();
    window.run();
    key(&mut window, Key::Enter);
    wait(&mut window);
    assert!(is_shown(&window, PANEL) && !has_drawer(&window));
    key(&mut window, Key::Escape);
    settle(&mut window);
    assert!(!is_shown(&window, PANEL) && has_drawer(&window));
    assert_eq!(focused(&window).as_deref(), Some(texts::OPEN));
}

/// Depuis Réseau, il s'ouvre sur la plage de l'adresse de gestion, sa ligne choisie et sous les yeux. Sans adresse : la première plage.
#[test]
fn depuis_reseau_il_s_ouvre_sur_l_adresse_de_gestion() {
    for (size, name, address) in [
        ([470.0, 540.0], "FW-2", Some("10.0.99.3")),
        ([1280.0, 800.0], "FW-2", Some("10.0.99.3")),
        ([1280.0, 800.0], "SW-Serveurs", Some("10.0.99.")),
        ([3440.0, 1440.0], "FW-2", Some("10.0.99.3")),
        ([1280.0, 800.0], "Internet", None),
    ] {
        let mut window = super::properties::sized(size, Sample::Siege);
        let own = super::ports::id(&window, name);
        window.state_mut().session_mut().select(Some(own));
        super::properties::alt_enter(&mut window);
        tab(&mut window, "Réseau");
        window.get_by_label(texts::OPEN).focus();
        window.run();
        key(&mut window, Key::Enter);
        wait(&mut window);
        let panel = area(&window, PANEL);
        let all = window.query_all_by_role(Role::ListBoxOption);
        let all = all.filter(|row| row.accesskit_node().is_selected() == Some(true));
        let all: Vec<_> = all
            .map(|row| (row.accesskit_node().label().unwrap_or_default(), row.rect()))
            .collect();
        let Some(address) = address else {
            assert_eq!(all.len(), 1, "{all:?}");
            assert!(lines(&window, TABLE)[0] == all[0].0, "{all:?}");
            continue;
        };
        if size[0] > 1000.0 {
            assert!(all[0].0.contains("10.0.99.0/24"), "{size:?} {all:?}");
        }
        let (text, place) = all.last().unwrap();
        assert!(text.contains(address) && text.contains(name), "{size:?} {text}");
        assert!(
            panel.contains_rect(*place) && place.height() > 20.0,
            "{size:?} {place:?}"
        );
        assert_eq!(names_chosen(&window), [name]);
    }
}

/// En lecture seule, tout se lit et rien ne se donne.
#[test]
fn en_lecture_seule_rien_ne_se_donne() {
    let mut window = sized([1280.0, 800.0], planche());
    window.state_mut().session_mut().freeze(true);
    show(&mut window, "PC-201");
    tab(&mut window, "Réseau");
    wait(&mut window);
    assert!(read(&window).contains("Prochaine libre dans Bureaux"));
    assert!(window.query_by_label("La donner à PC-201").is_none());
    enter(&mut window);
    assert_eq!(lines(&window, TABLE).len(), 7);
    window.event(Event::Copy);
    window.step();
    assert_eq!(copied(&window).as_deref(), Some("10.0.10.2"));
}

/// Présenter ferme le panneau ; la revue et lui ne se montrent pas ensemble.
#[test]
fn presenter_et_la_revue_le_ferment() {
    let mut window = opened([1280.0, 800.0]);
    let review = review_name(&window, Role::Button).unwrap();
    press(&mut window, &review);
    settle(&mut window);
    assert!(!is_shown(&window, PANEL) && is_shown(&window, "Revue"));
    enter(&mut window);
    assert!(!is_shown(&window, "Revue"));
    press(&mut window, "Présenter");
    settle(&mut window);
    assert!(window.state().presenting().is_some());
    assert!(!is_shown(&window, PANEL) && !window.state().addressing().is_open());
}

/// Un schéma qui a tout : deux pages, une zone, une note, des relations, et deux adresses écrites dans la zone et dans la note.
fn together() -> Document {
    let base = super::relating::everything();
    let (mut areas, mut notes) = (base.areas().to_vec(), base.notes().to_vec());
    areas[0].name = "Salle 10.0.20.1".to_owned();
    notes[0].text = "Réservée : 10.0.20.2".to_owned();
    let vlan = Vlan {
        id: object("v20"),
        number: VlanId::new(20).unwrap(),
        name: "Serveurs".to_owned(),
        color: None,
        details: Some(Arc::new(VlanDetails {
            subnets: vec!["10.0.20.0/24".to_owned()],
            ..VlanDetails::default()
        })),
    };
    let made = base.with_areas(areas).and_then(|made| made.with_notes(notes));
    made.and_then(|made| made.with_vlans(vec![vlan])).unwrap()
}

/// L'adressage et les relations du schéma ne sont jamais ouverts ensemble, à toutes les tailles, et Échap ferme celui qui reste.
#[test]
fn les_relations_du_schema_et_lui_se_remplacent() {
    const RELATIONS: &str = "Relations du schéma";
    for size in [[470.0, 540.0], [900.0, 700.0], [1280.0, 800.0], [3440.0, 1440.0]] {
        let mut window = sized(size, together());
        let relations = |window: &mut Window| {
            if size[0] < 620.0 && is_shown(window, PANEL) {
                // Il couvre la barre du bas, comme les autres panneaux.
                key(window, Key::Escape);
            }
            super::relating::open(window);
            super::relating::open_all(window);
            settle(window);
        };
        for _ in 0..2 {
            enter(&mut window);
            assert!(!is_shown(&window, RELATIONS), "{size:?}");
            relations(&mut window);
            assert!(is_shown(&window, RELATIONS), "{size:?}");
            assert!(
                !is_shown(&window, PANEL) && !window.state().addressing().is_open(),
                "{size:?}"
            );
        }
        enter(&mut window);
        key(&mut window, Key::Escape);
        assert!(
            !is_shown(&window, PANEL) && !is_shown(&window, RELATIONS),
            "{size:?}"
        );
    }
}

/// Une adresse écrite dans une zone ou une note ne se propose pas : la recherche dit où elle est.
#[test]
fn une_adresse_d_une_zone_ou_d_une_note_ne_se_propose_pas() {
    let mut window = sized([1280.0, 800.0], together());
    enter(&mut window);
    let known = window.state().addressing().known(window.state().session());
    let next = known.and_then(|own| own.ranges[0].content.next()).unwrap();
    assert_eq!(next.to_string(), "10.0.20.3");
    for (address, place) in [("10.0.20.1", "dans une zone"), ("10.0.20.2", "dans une note")] {
        search(&mut window, address);
        let found = lines(&window, DETAIL);
        assert!(found.iter().any(|line| line.contains(place)), "{found:?}");
        key(&mut window, Key::Escape);
    }
}

/// Ses places : le plan et la barre du bas restent au-dessus de lui, et il ne dépasse pas 1 600 de large.
#[test]
fn le_plan_reste_au_dessus() {
    for size in [
        [470.0, 540.0],
        [620.0, 540.0],
        [900.0, 700.0],
        [1280.0, 800.0],
        [3440.0, 1440.0],
    ] {
        let window = opened(size);
        let panel = area(&window, PANEL);
        assert!(panel.bottom() <= size[1] + 0.5, "{size:?} {panel:?}");
        assert!(panel.top() > size[1] * 0.4, "{size:?} {panel:?}");
        assert!(panel.width() <= 1600.5, "{size:?} {panel:?}");
        if size[0] >= 900.0 {
            let tools = area(&window, "Outils");
            assert!(tools.bottom() <= panel.top(), "{size:?} {tools:?} {panel:?}");
        }
        if size[0] > 3000.0 {
            assert!((panel.center().x - size[0] / 2.0).abs() < 1.0);
        }
        // Tout le schéma se voit encore, au-dessus.
        for name in ["PC-104", "Internet", "SRV-Web"] {
            assert!(at(&window, name).y < panel.top(), "{size:?} {name}");
        }
    }
}

/// Sans adresse ni plage, il dit quoi faire, et mène aux VLAN.
#[test]
fn un_schema_sans_adresse_dit_quoi_faire() {
    let near = Device::new(object("a"), "pc", "PC-1", Position::default());
    let document = Document::new("Vide", vec![near], Vec::new()).unwrap();
    for size in [[470.0, 540.0], [1280.0, 800.0]] {
        let mut window = sized(size, document.clone());
        enter(&mut window);
        assert!(read(&window).contains(texts::EMPTY), "{size:?}");
        assert!(read(&window).contains(texts::RESERVE));
        key(&mut window, Key::Escape);
        settle(&mut window);
        assert!(!is_shown(&window, PANEL));
    }
}

/// Son bouton mène au champ où une plage s'écrit ; l'adressage la montre dès qu'on y revient.
#[test]
fn sans_plage_le_bouton_mene_ou_l_on_ecrit() {
    let near = Device::new(object("a"), "pc", "PC-1", Position::default());
    let empty = Document::new("Vide", vec![near], Vec::new()).unwrap();
    let vlans = [30, 10].map(|own| Vlan {
        id: object(&format!("v{own}")),
        number: VlanId::new(own).unwrap(),
        name: String::new(),
        color: None,
        details: None,
    });
    let known = empty.clone().with_vlans(vlans.to_vec()).unwrap();
    for size in [[470.0, 540.0], [1280.0, 800.0]] {
        let mut window = sized(size, known.clone());
        enter(&mut window);
        press(&mut window, "VLAN du schéma…");
        settle(&mut window);
        assert!(!is_shown(&window, PANEL), "{size:?}");
        assert_eq!(
            focused(&window).as_deref(),
            Some("Sous-réseaux du VLAN 10"),
            "{size:?}"
        );
        retype(&mut window, "10.0.10.0/24");
        key(&mut window, Key::Enter);
        // À 470, la barre du bas est sous le panneau.
        for _ in 0..2 {
            key(&mut window, Key::Escape);
            settle(&mut window);
        }
        enter(&mut window);
        let all = lines(&window, TABLE);
        assert!(
            all.len() == 1 && all[0].contains("10.0.10.0/24"),
            "{size:?} {all:?}"
        );
        // Annulée, la plage s'en va aussitôt du tableau ouvert.
        window.state_mut().session_mut().undo().unwrap();
        wait(&mut window);
        assert!(read(&window).contains(texts::EMPTY), "{size:?}");

        // Sans aucun VLAN, il faut d'abord en déclarer un.
        let mut window = sized(size, empty.clone());
        enter(&mut window);
        press(&mut window, "VLAN du schéma…");
        settle(&mut window);
        assert_eq!(focused(&window).as_deref(), Some("Numéro"), "{size:?}");
        // En lecture seule, rien ne s'écrit : on n'ouvre que la liste.
        let mut window = sized(size, empty.clone());
        window.state_mut().session_mut().freeze(true);
        enter(&mut window);
        press(&mut window, "VLAN du schéma…");
        settle(&mut window);
        assert!(window.query_by_label("Numéro").is_none(), "{size:?}");
        assert_eq!(
            focused(&window).as_deref(),
            Some("Fermer les VLAN du schéma"),
            "{size:?}"
        );
    }
}

/// Le texte à 150 % : la réserve et le champ tiennent, à toutes les tailles.
#[test]
fn a_150_pour_cent_tout_tient() {
    // À ce réglage, la fenêtre a moins d'unités : 1 280 par 800 en font 853 par 533.
    for size in [[470.0, 540.0], [600.0, 540.0], [853.0, 540.0]] {
        let mut window = with(builder(Theme::Light, size, 1.5), planche());
        enter(&mut window);
        let panel = area(&window, PANEL);
        for name in [texts::RESERVE, texts::CLOSE, texts::EXPAND] {
            let own = window.query_all_by_label(name).next();
            let own = own.or_else(|| window.query_by_value(name));
            let own = own.map(|node| node.rect());
            assert!(
                own.is_some_and(|own| panel.expand(0.5).contains_rect(own)),
                "{size:?} {name} {own:?} {panel:?}"
            );
        }
        assert!(!lines(&window, TABLE).is_empty());
    }
}

/// 2 000 équipements et 400 plages : ce que prend chaque image, du premier calcul à une recherche. À lancer en version finale.
#[test]
#[ignore = "une mesure : à lancer avec --release et --ignored"]
fn mesurer_les_images() {
    let base = kyf_app::samples::generated(2000).unwrap();
    let mut devices = base.devices().to_vec();
    for (rank, own) in devices.iter_mut().enumerate() {
        let zone = rank % 400;
        own.address = Some(format!("10.{}.{}.{}/24", zone / 250, zone % 250, rank / 400 + 10));
        // Et de quoi lire partout : une passerelle mal écrite, deux DNS, et une longue note.
        own.details = kyf_app::model::noted(DeviceDetails {
            gateway: format!("10.{}.{}.1 (HSRP)", zone / 250, zone % 250),
            dns: "10.0.0.53, 10.0.1.53".to_owned(),
            notes: format!(
                "{}Ancienne adresse : 10.0.{}.{}.",
                "Vu en salle 2, baie 14, rien à signaler.\n".repeat(20),
                zone % 250,
                rank / 400 + 100
            ),
            ..DeviceDetails::default()
        });
    }
    let vlans = (0..400_usize).map(|rank| Vlan {
        id: object(&format!("v{rank}")),
        number: VlanId::new(rank as u16 + 1).unwrap(),
        name: format!("Zone {rank}"),
        color: None,
        details: Some(Arc::new(VlanDetails {
            subnets: vec![format!("10.{}.{}.0/24", rank / 250, rank % 250)],
            ..VlanDetails::default()
        })),
    });
    let document = Document::new("Grand", devices, base.links().to_vec()).unwrap();
    let document = document.with_vlans(vlans.collect()).unwrap();
    let builder = builder(Theme::Light, [1920.0, 1080.0], 1.0).with_step_dt(1.0 / 60.0);
    let (shared, start) = (Arc::new(document.clone()), Instant::now());
    let own = kyf_app::addressing::Addressing::new(&shared);
    let took = start.elapsed().as_secs_f64() * 1000.0;
    println!("le calcul entier, sur un autre fil : {took:.1} ms");
    assert!(own.ranges.iter().any(|range| !range.content.doubts.is_empty()));
    let mut window = with(builder, document);
    let image = |window: &mut Window| {
        let start = Instant::now();
        window.step();
        let shapes = window.output().shapes.clone();
        let _ = window.ctx.tessellate(shapes, 1.0);
        start.elapsed().as_secs_f64() * 1000.0
    };
    let report = |name: &str, mut times: Vec<f64>| {
        times.sort_by(f64::total_cmp);
        let at = |share: f64| times[((times.len() - 1) as f64 * share) as usize];
        println!("{name:<24} {:>7.2} {:>7.2} {:>7.2}", at(0.5), at(0.95), at(1.0));
    };
    println!("{:<24} {:>7} {:>7} {:>7}", "ms", "médiane", "95 %", "pire");
    report("sans panneau", (0..120).map(|_| image(&mut window)).collect());
    addresses(&mut window).focus();
    window.run();
    window.key_press(Key::Enter);
    let mut opening = Vec::new();
    while !window.state().addressing().is_settled(window.state().session()) || opening.len() < 60 {
        opening.push(image(&mut window));
    }
    report("ouverture et calcul", opening);
    settle(&mut window);
    let mut keys = |name: &str, pressed: Key| {
        let times = (0..120).map(|_| {
            window.key_press(pressed);
            image(&mut window)
        });
        report(name, times.collect());
        settle(&mut window);
    };
    keys("flèche, plages", Key::ArrowDown);
    keys("page, plages", Key::PageDown);
    keys("entrée", Key::Enter);
    keys("flèche, adresses", Key::ArrowDown);
    let at = area(&window, PANEL).left_center() + vec2(200.0, 0.0);
    window.hover_at(at);
    let times = (0..120).map(|rank| {
        wheel(
            &window,
            MouseWheelUnit::Line,
            0.0,
            if rank % 60 < 30 { -5.0 } else { 5.0 },
        );
        image(&mut window)
    });
    report("molette", times.collect());
    window
        .get_by_role_and_label(Role::TextInput, texts::SEARCH)
        .focus();
    window.run();
    let times = "10.0.1".chars().chain("zone 12".chars()).flat_map(|sign| {
        typed(&window, &sign.to_string());
        (0..4).map(|_| image(&mut window)).collect::<Vec<_>>()
    });
    report("recherche", times.collect());
    // Taper une adresse dans le tiroir, puis donner la prochaine libre : là, le calcul se fait sur le champ.
    key(&mut window, Key::Escape);
    key(&mut window, Key::Escape);
    key(&mut window, Key::Escape);
    settle(&mut window);
    let chosen = window.state().session().document().devices()[3].id.clone();
    window.state_mut().session_mut().select(Some(chosen));
    window.run();
    alt_enter(&mut window);
    tab(&mut window, "Réseau");
    settle(&mut window);
    super::properties::enter(&mut window, "Adresse de gestion");
    let times = "10.0.9.9/24".chars().flat_map(|sign| {
        typed(&window, &sign.to_string());
        (0..4).map(|_| image(&mut window)).collect::<Vec<_>>()
    });
    report("frappe, tiroir", times.collect());
}

#[cfg(windows)]
mod images {
    use super::super::follow::show as show_views;
    use super::super::ports::click_on;
    use super::super::review::put;
    use super::*;
    use std::path::PathBuf;
    use std::sync::PoisonError;

    /// La planche, avec des adresses mal écrites, et d'autres écrites dans des noms et des détails. Ouvre le panneau.
    fn doubtful(window: &mut Window) {
        let base = planche();
        let mut devices = base.devices().to_vec();
        device(&mut devices, "PC-102").address = Some("10.0.10.2 (VIP)".to_owned());
        device(&mut devices, "PC-103").address = Some("10.0.10.20-29".to_owned());
        device(&mut devices, "Imprimante-2").name = "Ancien 10.0.10.4".to_owned();
        for name in ["PC-102", "PC-103", "PC-104"] {
            device(&mut devices, name).details = kyf_app::model::noted(DeviceDetails {
                gateway: "10.0.10.1 (HSRP)".to_owned(),
                dns: "10.0.10.53".to_owned(),
                ..DeviceDetails::default()
            });
        }
        let links = base.links().to_vec();
        let document = Document::paged("Siège", base.pages().to_vec(), devices, links).unwrap();
        put(window, document.with_vlans(base.vlans().to_vec()).unwrap());
        enter(window);
    }

    /// « Exporter », le tableau, l'adressage.
    fn export(window: &mut Window) {
        let tap = |window: &mut Window, start: &str| {
            let mut all = window.query_all_by(|node| {
                let label = node.label().unwrap_or_default();
                label.starts_with(start) && !node.is_disabled()
            });
            let found = all.next().map(|node| node.click_accesskit());
            drop(all);
            window.run();
            found.is_some()
        };
        if !tap(window, "Exporter") {
            tap(window, "Menu de kyfTopo");
            tap(window, "Exporter");
        }
        if !tap(window, "Tableau (.csv)") {
            tap(window, "Format\u{a0}:");
            tap(window, "Tableau (.csv)");
        }
        for _ in 0..200 {
            std::thread::sleep(Duration::from_millis(5));
            window.step();
            if tap(window, "Contenu\u{a0}: Adressage") {
                break;
            }
        }
        for _ in 0..40 {
            std::thread::sleep(Duration::from_millis(5));
            window.step();
        }
    }

    /// La planche 2R. Écrit dans le dossier que nomme `KYFTOPO_CAPTURES`.
    #[test]
    #[ignore = "ne contrôle rien : à lancer avec --ignored pour regarder les images"]
    fn ecrire_l_adressage() {
        let folder = std::env::var_os("KYFTOPO_CAPTURES").map(PathBuf::from).unwrap();
        let _turn = crate::images::TURN.lock().unwrap_or_else(PoisonError::into_inner);
        std::fs::create_dir_all(&folder).unwrap();
        type Act = fn(&mut Window);
        let scenes: [(&str, Act); 25] = [
            ("1-tableau", |window| {
                enter(window);
            }),
            ("2-plage", |window| {
                enter(window);
                key(window, Key::Enter);
                for _ in 0..3 {
                    key(window, Key::ArrowDown);
                }
            }),
            ("3-hors-plage", |window| {
                enter(window);
                key(window, Key::End);
                key(window, Key::Enter);
            }),
            ("4-libre", |window| {
                enter(window);
                search(window, "10.0.10.57");
            }),
            ("5-nom", |window| {
                enter(window);
                search(window, "srv");
            }),
            ("6-menu", |window| {
                let place = addresses(window).rect();
                window.hover_at(place.center());
            }),
            ("7-reseau", |window| {
                click_on(window, "PC-201");
                calm(window);
                if !has_drawer(window) {
                    alt_enter(window);
                }
                tab(window, "Réseau");
                window.run_steps(30);
                wait(window);
                window.run_steps(30);
                window.get_by_label("La donner à PC-201").scroll_to_me();
            }),
            ("8-export", export),
            ("9-grand", |window| {
                put(window, grand());
                enter(window);
            }),
            ("10-vide", |window| {
                let near = Device::new(object("a"), "pc", "PC-1", Position::default());
                put(window, Document::new("Vide", vec![near], Vec::new()).unwrap());
                enter(window);
            }),
            ("11-hauteur", |window| {
                enter(window);
                key(window, Key::Enter);
                press(window, texts::EXPAND);
            }),
            ("12-copiee", |window| {
                enter(window);
                window.event(Event::Copy);
                window.step();
            }),
            ("14-texte-150", enter),
            ("15-doute-plage", |window| {
                doubtful(window);
                key(window, Key::Enter);
                key(window, Key::ArrowDown);
                key(window, Key::ArrowDown);
            }),
            ("16-doute-hors-plage", |window| {
                doubtful(window);
                key(window, Key::End);
                key(window, Key::Enter);
                press(window, texts::EXPAND);
            }),
            ("17-doute-cherche", |window| {
                doubtful(window);
                search(window, "10.0.10.4");
            }),
            ("18-donnee", |window| {
                click_on(window, "PC-201");
                calm(window);
                if !has_drawer(window) {
                    alt_enter(window);
                }
                tab(window, "Réseau");
                window.run_steps(30);
                wait(window);
                window.run_steps(30);
                window.get_by_label(GIVE).click_accesskit();
                window.run();
            }),
            ("u1-ensemble", |window| {
                put(window, together());
                enter(window);
            }),
            ("u2-ensemble-zone", |window| {
                put(window, together());
                enter(window);
                search(window, "10.0.20.1");
            }),
            ("u3-ensemble-relations", |window| {
                put(window, together());
                enter(window);
                // Étroite, la barre du bas est dessous.
                key(window, Key::Escape);
                super::super::relating::open(window);
                super::super::relating::open_all(window);
            }),
            ("u4-ensemble-relation-choisie", |window| {
                put(window, together());
                enter(window);
                window.state_mut().session_mut().select(Some(object("copie")));
            }),
            ("u5-ensemble-autres", |window| {
                put(window, together());
                super::super::relating::open(window);
            }),
            ("u7-ensemble-vues", |window| {
                put(window, together());
                show_views(window);
            }),
            ("u6-ensemble-export", |window| {
                put(window, together());
                export(window);
            }),
            ("13-lecture-seule", |window| {
                window.state_mut().session_mut().freeze(true);
                enter(window);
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
                    // Le texte à 150 % : autant d'unités, plus de pixels.
                    let density = if name.starts_with("14") { 1.5 } else { 1.0 };
                    let mut window = with(builder(theme, size, density).wgpu(), planche());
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
