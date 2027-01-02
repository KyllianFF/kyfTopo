//! Plusieurs ports dépliés à la fois (planche 2V) : la liste n'en replie aucun, la façade n'en montre qu'un, et chacun garde sa saisie.

use super::add::letters;
use super::modify::focused;
use super::port_list::{
    bring, cell, cell_with, check, large, ports, press, press_at, press_row, row, show, to_top, unfold, vlans,
};
use super::ports::key;
use super::properties::{DRAWER, device, enter, retype, sized, tab, tab_at_once, undo, wide};
use super::vlan_filter::{count, give, only_30, rows};
use super::*;
use kyf_app::model::{MAX_INTERFACES, ObjectId, PortMode, VlanId};
use kyf_app::{Command, PortSetting, VlanSetting};

type Act = fn(&mut Window);

const SIZES: [[f32; 2]; 3] = [[470.0, 540.0], [1280.0, 800.0], [3440.0, 1440.0]];
const FILTER: &str = "Filtrer les ports";
const TAGGED: &str = "VLAN tagués";
const REMOVE: &str = "Retirer le port";

fn at(window: &Window) -> String {
    focused(window).unwrap_or_default()
}

/// Les ports dépliés que dit la liste, puis la façade.
pub(crate) fn open(window: &Window) -> [Vec<String>; 2] {
    ["Ports", "Façade"].map(|name| {
        let Some(list) = window.query_by_role_and_label(Role::ListBox, name) else {
            return Vec::new();
        };
        let all = list.query_all_by_role(Role::ListBoxOption);
        let own = all.filter(|one| one.accesskit_node().data().is_expanded() == Some(true));
        let names = own.filter_map(|one| one.accesskit_node().label());
        let names = names.filter_map(|name| Some(name.strip_prefix("Port ")?.split(',').next()?.to_owned()));
        names.collect()
    })
}

#[track_caller]
fn only_open(window: &Window, names: &[&str], what: &str) {
    assert_eq!(open(window), [names, names], "{what}");
}

/// Les réglages de ce port déplié.
#[track_caller]
fn settings<'a>(window: &'a Window, port: &str) -> egui_kittest::Node<'a> {
    let name = format!("Port {port}");
    window.get_by(move |node| node.role() == Role::Group && node.label().as_deref() == Some(&*name))
}

/// Le milieu de ce bouton, de ce champ ou de ce lien, dans les réglages de ce port.
#[track_caller]
fn inside(window: &Window, port: &str, role: Role, name: &str) -> egui::Rect {
    let own = settings(window, port);
    own.get_by_role_and_label(role, name).rect()
}

/// Presse ce bouton dans les réglages de ce port, après l'avoir amené sous les yeux.
pub(crate) fn press_in(window: &mut Window, port: &str, role: Role, name: &str) {
    let title = format!("Port {port}");
    if window.query_by_role_and_label(Role::Group, &title).is_none() {
        bring(window, port);
    }
    for _ in 0..2 {
        let own = settings(window, port);
        own.get_by_role_and_label(role, name).scroll_to_me();
        window.run();
        settle(window);
    }
    let place = inside(window, port, role, name);
    press_at(window, place.center());
}

/// Le texte de ce champ, dans les réglages de ce port.
fn text(window: &Window, port: &str, name: &str) -> String {
    let own = settings(window, port);
    let field = own.get_by_role_and_label(Role::TextInput, name);
    field.accesskit_node().value().unwrap_or_default()
}

fn port(window: &Window, name: &str) -> kyf_app::model::Interface {
    let own = device(window, "SW-Core").interfaces;
    own.into_iter().find(|port| port.name == name).unwrap()
}

/// SW-Core, l'onglet Ports, et ces ports dépliés depuis la liste.
fn with_open(size: [f32; 2], names: &[&str]) -> Window {
    let mut window = sized(size, Sample::Siege);
    ports(&mut window, "SW-Core");
    for name in names {
        unfold(&mut window, name);
    }
    window
}

pub(crate) fn wheel(window: &mut Window, by: f32) {
    let drawer = area(window, DRAWER);
    window.event(Event::PointerMoved(pos2(
        drawer.left() + 60.0,
        drawer.bottom() - 30.0,
    )));
    window.event(Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: vec2(0.0, by),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Unknown,
        modifiers: Modifiers::NONE,
    });
    window.run();
    settle(window);
}

/// Un clic déplie, un clic replie, sans toucher aux autres ; ce qui est au-dessus de la ligne cliquée ne bouge pas.
#[test]
fn la_liste_deplie_un_port_sans_replier_les_autres() {
    let mut window = with_open([1280.0, 1600.0], &["1/3"]);
    bring(&mut window, "1/6");
    wheel(&mut window, -100.0);
    let before = ["1/3", "1/5", "1/6"].map(|name| row(&window, name).top());
    press_row(&mut window, "1/6");
    only_open(&window, &["1/3", "1/6"], "deux dépliés");
    assert_eq!(
        ["1/3", "1/5", "1/6"].map(|name| row(&window, name).top()),
        before,
        "la ligne cliquée reste sous la souris"
    );
    unfold(&mut window, "1/3");
    only_open(&window, &["1/6"], "l'autre reste");
    for size in SIZES {
        let window = with_open(size, &["1/6", "1/3", "1/12"]);
        assert_eq!(open(&window)[1], ["1/3", "1/6", "1/12"], "{size:?}");
    }
}

/// Tout en bas, la ligne cliquée monte juste assez pour montrer ses premiers champs : sous la souris, jamais de bouton.
#[test]
fn un_clic_en_bas_ne_met_pas_de_bouton_sous_la_souris() {
    for size in SIZES {
        let mut window = with_open(size, &["1/3"]);
        for name in ["1/10", "1/11", "1/14", "1/20", "1/28"] {
            bring(&mut window, name);
            let mouse = row(&window, name).left_top() + vec2(110.0, 14.0);
            press_at(&mut window, mouse);
            let drawer = area(&window, DRAWER);
            let field = inside(&window, name, Role::TextInput, "Nom du port");
            assert!(drawer.contains_rect(field), "{size:?} {name} {field:?}");
            let buttons = window.query_all_by_role(Role::Button);
            let mut buttons = buttons.filter(|own| own.accesskit_node().raw_bounds().is_some());
            assert!(buttons.all(|own| !own.rect().contains(mouse)), "{size:?} {name}");
        }
    }
}

/// Depuis la façade, ce port seul : les autres se replient, même s'il l'était déjà. Le clavier va à sa ligne.
#[test]
fn la_facade_ne_montre_qu_un_port_a_la_fois() {
    for size in SIZES {
        for name in ["1/9", "1/6"] {
            let mut window = with_open(size, &["1/3", "1/6", "1/12"]);
            cell_with(&mut window, name, Modifiers::NONE);
            only_open(&window, &[name], &format!("{size:?}"));
            assert!(
                at(&window).starts_with(&format!("Port {name},")),
                "{}",
                at(&window)
            );
            assert!(
                area(&window, DRAWER).contains_rect(row(&window, name)),
                "{size:?}"
            );
        }
    }
}

/// Un autre filtre, un autre VLAN ou un autre équipement : tout se replie. Revenir à l'onglet, non.
#[test]
fn une_autre_liste_replie_tout() {
    let changes: [(&str, Act); 4] = [
        ("Libres", |window| show(window, "Libres")),
        ("texte", |window| {
            enter(window, FILTER);
            letters(window, "1/");
        }),
        ("un VLAN", |window| {
            only_30(window, "SW-Core");
        }),
        ("équipement", |window| {
            ports(window, "FW");
            ports(window, "SW-Core");
        }),
    ];
    for (name, change) in changes {
        let mut window = sized([1280.0, 800.0], Sample::Siege);
        give(&mut window, 24);
        ports(&mut window, "SW-Core");
        unfold(&mut window, "1/1");
        unfold(&mut window, "1/7");
        tab(&mut window, "Général");
        tab_at_once(&mut window, "Ports");
        settle(&mut window);
        only_open(&window, &["1/1", "1/7"], "l'onglet seul ne replie rien");
        change(&mut window);
        settle(&mut window);
        assert_eq!(open(&window), [Vec::<String>::new(), Vec::new()], "{name}");
    }
    // Le même VLAN, cliqué de nouveau.
    let mut window = sized([1280.0, 800.0], Sample::Siege);
    give(&mut window, 24);
    only_30(&mut window, "SW-Core");
    unfold(&mut window, "1/1");
    only_30(&mut window, "SW-Core");
    assert_eq!(open(&window), [Vec::<String>::new(), Vec::new()]);
    // Le VLAN enlevé, de même.
    let mut window = sized([1280.0, 800.0], Sample::Siege);
    give(&mut window, 24);
    only_30(&mut window, "SW-Core");
    unfold(&mut window, "1/1");
    unfold(&mut window, "1/2");
    press(&mut window, "Retirer le filtre VLAN 30");
    assert_eq!(open(&window), [Vec::<String>::new(), Vec::new()]);
}

/// Chacun a ses boutons et ses champs : ce que l'on presse ne vaut que pour lui.
#[test]
fn chaque_port_deplie_se_regle_a_part() {
    for size in [[470.0, 540.0], [1280.0, 1600.0]] {
        let mut window = with_open(size, &["1/6", "1/8", "1/9"]);
        press_in(&mut window, "1/8", Role::Button, "Désactiver");
        press_in(&mut window, "1/9", Role::RadioButton, "Trunk");
        let is_off = ["1/6", "1/8", "1/9"].map(|name| port(&window, name).disabled);
        assert_eq!(is_off, [false, true, false], "{size:?}");
        let modes = ["1/6", "1/8", "1/9"].map(|name| vlans(&window, name).0);
        assert_eq!(modes, [None, None, Some(PortMode::Trunk)], "{size:?}");
        press_in(&mut window, "1/8", Role::Button, REMOVE);
        assert!(
            device(&window, "SW-Core")
                .interfaces
                .iter()
                .all(|port| port.name != "1/8")
        );
        only_open(&window, &["1/6", "1/9"], "les autres restent");
        assert!(at(&window).starts_with("Port "), "{}", at(&window));
        undo(&mut window);
        assert_eq!(open(&window)[1], ["1/6", "1/9"], "rendu, il est replié");
        undo(&mut window);
        assert_eq!(vlans(&window, "1/9").0, None);
        only_open(&window, &["1/6", "1/9"], "annuler ne replie rien");
    }
}

/// Une saisie se garde quand on va au champ d'un autre port déplié, qu'on en déplie un ou que la façade les replie tous.
#[test]
fn la_saisie_d_un_port_se_garde_en_allant_a_un_autre() {
    let leaves: [(&str, Act); 4] = [
        ("champ", |window| {
            press_in(window, "1/6", Role::TextInput, "Description");
        }),
        ("ligne", |window| unfold(window, "1/12")),
        ("repli", |window| unfold(window, "1/7")),
        ("façade", |window| cell_with(window, "1/3", Modifiers::NONE)),
    ];
    for (name, leave) in leaves {
        let mut window = with_open([1280.0, 800.0], &["1/6", "1/7"]);
        press_in(&mut window, "1/7", Role::TextInput, "Description");
        letters(&mut window, "Baie B");
        leave(&mut window);
        let said = |name: &str| {
            let own = port(&window, name).details;
            own.map(|own| own.description.clone()).unwrap_or_default()
        };
        assert_eq!([said("1/6"), said("1/7")], ["", "Baie B"], "{name}");
    }
}

/// Hors de la vue, le champ où l'on tape reste là : les lettres, puis Ctrl+Z, y vont.
#[test]
fn la_saisie_survit_au_defilement() {
    for size in [[470.0, 540.0], [1280.0, 800.0]] {
        let mut window = with_open(size, &["1/3", "1/4", "1/5", "1/6"]);
        press_in(&mut window, "1/3", Role::TextInput, "Description");
        letters(&mut window, "Baie");
        for _ in 0..3 {
            wheel(&mut window, -400.0);
        }
        let drawer = area(&window, DRAWER);
        let own = window.get_by(|node| node.is_focused());
        let is_away = own.accesskit_node().raw_bounds().is_none() || !drawer.intersects(own.rect());
        assert!(is_away, "{size:?}");
        letters(&mut window, " B");
        assert_eq!(text(&window, "1/3", "Description"), "Baie B", "{size:?}");
        key(&mut window, Key::Enter);
        settle(&mut window);
        let own = port(&window, "1/3").details.unwrap();
        assert_eq!(own.description, "Baie B", "{size:?}");
    }
}

/// Tab va d'un port déplié au suivant, et Maj+Tab au précédent, même quand ils sont loin sous le bord.
#[test]
fn tab_passe_d_un_port_deplie_au_suivant() {
    for size in [[470.0, 540.0], [1280.0, 800.0]] {
        let mut window = with_open(size, &["1/6", "1/24"]);
        to_top(&mut window);
        bring(&mut window, "1/6");
        press_in(&mut window, "1/6", Role::TextInput, "Nom du port");
        let last = |window: &Window| at(window) == REMOVE;
        for _ in 0..12 {
            if last(&window) {
                break;
            }
            key(&mut window, Key::Tab);
            settle(&mut window);
        }
        assert!(last(&window), "{size:?} {}", at(&window));
        let own = |window: &Window, name: &str| {
            let place = window.get_by(|node| node.is_focused()).rect();
            let group = settings(window, name);
            group.rect().expand(1.0).contains_rect(place) && area(window, DRAWER).contains_rect(place)
        };
        key(&mut window, Key::Tab);
        settle(&mut window);
        assert!(
            at(&window) == "Nom du port" && own(&window, "1/24"),
            "{size:?} {}",
            at(&window)
        );
        // En arrière : sa ligne, puis le dernier bouton de celui d'avant.
        let back = |window: &mut Window| {
            window.key_press_modifiers(Modifiers::SHIFT, Key::Tab);
            window.run();
            settle(window);
        };
        back(&mut window);
        assert!(at(&window).starts_with("Port 1/24,"), "{size:?} {}", at(&window));
        back(&mut window);
        assert!(last(&window) && own(&window, "1/6"), "{size:?} {}", at(&window));
    }
}

/// Les flèches vont de ligne en ligne par-dessus les réglages de chacun, et amènent la leur sous les yeux.
#[test]
fn les_fleches_passent_par_dessus_les_ports_deplies() {
    for size in [[470.0, 540.0], [1280.0, 800.0]] {
        let mut window = with_open(size, &["1/3", "1/4", "1/12", "1/27"]);
        to_top(&mut window);
        enter(&mut window, FILTER);
        for (press, name) in [
            (Key::ArrowDown, "1/1"),
            (Key::PageDown, "1/11"),
            (Key::End, "1/28"),
            (Key::ArrowUp, "1/27"),
            (Key::PageUp, "1/17"),
            (Key::Home, "1/1"),
        ] {
            key(&mut window, press);
            settle(&mut window);
            let place = window.get_by(|node| node.is_focused()).rect();
            assert!(
                at(&window).starts_with(&format!("Port {name},")),
                "{size:?} {}",
                at(&window)
            );
            assert!(
                area(&window, DRAWER).contains_rect(place) && place.height() >= 29.0,
                "{size:?} {name} {place:?}"
            );
        }
        assert_eq!(open(&window)[1], ["1/3", "1/4", "1/12", "1/27"]);
    }
}

/// Deux ports dépliés au même VLAN inconnu : sa déclaration s'ouvre chez celui que l'on a pressé, et Échap rend le clavier à son bouton.
#[test]
fn un_vlan_inconnu_se_declare_chez_le_port_presse() {
    let unknown = || {
        let mut window = with_open([1280.0, 1600.0], &["1/6", "1/8"]);
        for name in ["1/6", "1/8"] {
            press_in(&mut window, name, Role::TextInput, TAGGED);
            retype(&mut window, "42");
            key(&mut window, Key::Enter);
            settle(&mut window);
        }
        press_in(&mut window, "1/8", Role::Button, "Déclarer le VLAN 42…");
        window
    };
    let has_form = |window: &Window, port: &str| {
        let own = settings(window, port);
        own.query_by_role_and_label(Role::TextInput, "Nom du VLAN 42")
            .is_some()
    };
    let mut window = unknown();
    assert_eq!(["1/6", "1/8"].map(|name| has_form(&window, name)), [false, true]);
    key(&mut window, Key::Escape);
    settle(&mut window);
    assert_eq!(["1/6", "1/8"].map(|name| has_form(&window, name)), [false, false]);
    let place = window.get_by(|node| node.is_focused()).rect();
    assert_eq!(
        place,
        inside(&window, "1/8", Role::Button, "Déclarer le VLAN 42…")
    );
    // Aller ailleurs garde le nom tapé, même si la façade replie ce port.
    let leaves: [(&str, Act); 3] = [
        ("façade", |window| cell_with(window, "1/3", Modifiers::NONE)),
        ("repli", |window| unfold(window, "1/8")),
        ("l'autre", |window| {
            press_in(window, "1/6", Role::Button, "Déclarer le VLAN 42…");
        }),
    ];
    for (name, leave) in leaves {
        let mut window = unknown();
        letters(&mut window, "Invités");
        leave(&mut window);
        let document = window.state().session().document().clone();
        let own = document.vlans().iter().find(|vlan| vlan.number.number() == 42);
        assert_eq!(own.map(|vlan| &*vlan.name), Some("Invités"), "{name}");
    }
}

/// « VLAN du schéma… » ouvert depuis un port : le clavier revient au lien de ce port-là.
#[test]
fn les_vlan_du_schema_rendent_le_clavier_au_bon_port() {
    for name in ["1/3", "1/9"] {
        let mut window = with_open([1280.0, 1600.0], &["1/3", "1/9"]);
        press_in(&mut window, name, Role::Link, "VLAN du schéma…");
        key(&mut window, Key::Escape);
        settle(&mut window);
        let place = window.get_by(|node| node.is_focused()).rect();
        assert_eq!(place, inside(&window, name, Role::Link, "VLAN du schéma…"));
    }
}

/// Un port ajouté se déplie sans replier les autres ; Ctrl+Z l'enlève, et eux restent.
#[test]
fn un_port_ajoute_ne_replie_pas_les_autres() {
    let mut window = with_open([1280.0, 800.0], &["1/3", "1/6"]);
    press(&mut window, "Ajouter un port");
    assert_eq!(open(&window)[1], ["1/3", "1/6", "1/29"]);
    assert_eq!(at(&window), "Nom du port");
    undo(&mut window);
    assert_eq!(open(&window)[1], ["1/3", "1/6"]);
}

/// Renommé, un port déplié change de place, et on le suit : les autres que cela décale n'attirent pas le regard.
#[test]
fn un_port_renomme_se_suit() {
    let mut window = with_open([1280.0, 800.0], &["1/3", "1/6", "1/20"]);
    press_in(&mut window, "1/3", Role::TextInput, "Nom du port");
    retype(&mut window, "9/9");
    key(&mut window, Key::Enter);
    settle(&mut window);
    assert_eq!(open(&window)[0].last().map(String::as_str), Some("9/9"));
    assert!(area(&window, DRAWER).contains_rect(row(&window, "9/9")));
}

/// Régler plusieurs ports ensemble laisse dépliés ceux qui l'étaient, et chacun montre ce qu'il vient de recevoir.
#[test]
fn un_reglage_a_plusieurs_se_lit_dans_chaque_port_deplie() {
    let mut window = with_open([1280.0, 1600.0], &["1/6", "1/8"]);
    for name in ["1/6", "1/8"] {
        check(&mut window, name);
    }
    press(&mut window, "Trunk…");
    letters(&mut window, "10,20");
    key(&mut window, Key::Enter);
    settle(&mut window);
    for name in ["1/6", "1/8"] {
        assert_eq!(text(&window, name, TAGGED), "10,20");
    }
    only_open(&window, &["1/6", "1/8"], "après");
}

/// Un port que le VLAN ne montre plus reste tant qu'il est déplié, et chacun s'en va à son tour.
#[test]
fn plusieurs_ports_caches_restent_tant_qu_ils_sont_deplies() {
    let mut window = sized([1280.0, 1600.0], Sample::Siege);
    give(&mut window, 24);
    only_30(&mut window, "SW-Core");
    for name in ["1/1", "1/2"] {
        unfold(&mut window, name);
    }
    let own = device(&window, "SW-Core");
    let command = Command::SetPorts {
        device: own.id.clone(),
        ports: own.interfaces[..2].iter().map(|port| port.id.clone()).collect(),
        setting: PortSetting::Vlans(VlanSetting::Access(VlanId::new(10))),
    };
    window.state_mut().session_mut().play(&command).unwrap();
    settle(&mut window);
    assert_eq!((count(&window), &rows(&window)[0]), (4, &"1/1".to_owned()));
    unfold(&mut window, "1/1");
    assert_eq!((count(&window), &rows(&window)[0]), (3, &"1/2".to_owned()));
    assert!(at(&window).starts_with("Port 1/2,"), "{}", at(&window));
    unfold(&mut window, "1/2");
    assert_eq!(rows(&window), ["1/3", "1/4"]);
    assert!(at(&window).starts_with("Port 1/3,"), "{}", at(&window));
}

/// Un port déplié change de hauteur pendant qu'on ne le voit pas : remonter jusqu'à lui ne fait rien sauter.
#[test]
fn remonter_vers_un_port_qui_a_change_ne_fait_rien_sauter() {
    let mut window = with_open([1280.0, 800.0], &["1/3", "1/5", "1/7", "1/9", "1/11"]);
    bring(&mut window, "1/24");
    let own = device(&window, "SW-Core");
    let command = Command::SetPorts {
        device: own.id.clone(),
        ports: vec![own.interfaces[4].id.clone(), own.interfaces[6].id.clone()],
        setting: PortSetting::Vlans(VlanSetting::Access(VlanId::new(77))),
    };
    window.state_mut().session_mut().play(&command).unwrap();
    settle(&mut window);
    let drawer = area(&window, DRAWER);
    let tops = |window: &Window| -> Vec<(String, f32)> {
        let list = window.get_by_role_and_label(Role::ListBox, "Ports");
        let seen = list.query_all_by_role(Role::ListBoxOption);
        let seen = seen.filter(|own| own.accesskit_node().raw_bounds().is_some());
        let tops = seen.map(|own| (own.accesskit_node().label().unwrap(), own.rect()));
        let tops = tops.filter(|(_, row)| row.height() >= 29.0 && row.bottom() < drawer.bottom() - 1.0);
        tops.map(|(name, row)| (name, row.bottom())).collect()
    };
    for _ in 0..60 {
        let before = tops(&window);
        wheel(&mut window, 30.0);
        let after = tops(&window);
        let both = after.iter().filter_map(|(name, top)| {
            let (_, was) = before.iter().find(|(own, _)| own == name)?;
            Some(top - was)
        });
        let moves: Vec<f32> = both.collect();
        // Tout en haut, le tiroir s'arrête avant.
        let is_even = moves.iter().all(|by| (by - moves[0]).abs() <= 1.0);
        assert!(
            is_even && moves.iter().all(|by| (-1.0..=31.0).contains(by)),
            "{moves:?}"
        );
    }
}

/// 4 096 ports, tous dépliés : seuls se dessinent ceux que l'on voit et leurs voisins, et une image reste courte.
#[test]
fn quatre_mille_ports_deplies_restent_fluides() {
    let mut window = wide();
    large(&mut window, MAX_INTERFACES);
    enter(&mut window, FILTER);
    key(&mut window, Key::ArrowDown);
    settle(&mut window);
    // Entrée déplie, Bas va au suivant.
    for _ in 0..MAX_INTERFACES {
        for own in [Key::Enter, Key::ArrowDown] {
            window.event(Event::Key {
                key: own,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            });
        }
        window.step();
    }
    settle(&mut window);
    let taken = |window: &mut Window| {
        let start = Instant::now();
        (0..10).for_each(|_| window.step());
        start.elapsed().as_secs_f64()
    };
    let [mut general, mut image] = [f64::INFINITY; 2];
    for _ in 0..6 {
        tab(&mut window, "Général");
        settle(&mut window);
        general = general.min(taken(&mut window));
        tab(&mut window, "Ports");
        settle(&mut window);
        image = image.min(taken(&mut window));
    }
    eprintln!("général {general:.6} s, ports {image:.6} s");
    let groups = window.query_all_by_role(Role::Group);
    let groups = groups.filter(|own| {
        let name = own.accesskit_node().label().unwrap_or_default();
        name.starts_with("Port 1/")
    });
    let groups = groups.count();
    assert!((3..12).contains(&groups), "{groups}");
    assert!(image / general < 5.0, "{}", image / general);
    // Tous le sont : la dernière ligne et ses réglages se trouvent, sans blanc.
    enter(&mut window, FILTER);
    for own in [Key::ArrowDown, Key::End] {
        key(&mut window, own);
        settle(&mut window);
    }
    assert!(at(&window).starts_with("Port 1/4095,"), "{}", at(&window));
    let last = row(&window, "1/4095");
    assert!(area(&window, DRAWER).contains_rect(last), "{last:?}");
    let [list, _] = open(&window);
    assert!(list.len() > 3 && list.contains(&"1/4094".to_owned()), "{list:?}");
}

/// Ce qui se dessine autour de cette case : le fond, et les traits pleins d'au moins 2 dehors.
fn drawn(window: &Window, place: egui::Rect) -> (Vec<egui::Color32>, Vec<egui::Rect>) {
    let shapes = window.output().shapes.iter();
    let filled = shapes.filter_map(|shape| match &shape.shape {
        egui::Shape::Rect(own) if own.fill != egui::Color32::TRANSPARENT => Some((own.rect, own.fill)),
        _ => None,
    });
    let filled: Vec<_> = filled.collect();
    let inner = filled
        .iter()
        .filter(|(own, _)| place.expand(0.5).contains_rect(*own) && own.height() > 10.0);
    let lines = filled
        .iter()
        .filter(|(own, _)| own.height() == 2.0 && own.x_range() == place.x_range())
        .filter(|(own, _)| own.distance_to_pos(place.center()) < 20.0);
    (
        inner.map(|(_, fill)| *fill).collect(),
        lines.map(|(own, _)| *own).collect(),
    )
}

/// La case d'un port déplié : un trait dehors, large comme elle, au-dessus dans la rangée du haut et dessous dans celle du bas. Libre, elle
/// se grise ; reliée, elle reste pleine.
#[test]
fn la_facade_souligne_les_ports_deplies() {
    for (theme, contrast) in [(Theme::Light, false), (Theme::Dark, false), (Theme::Dark, true)] {
        let app = App::with(Sample::Siege, "Carte d'essai".to_owned());
        let mut window = fresh(builder(theme, [1280.0, 1600.0], 1.0), app);
        theme::set_contrast(&window.ctx, contrast);
        settle(&mut window);
        ports(&mut window, "SW-Core");
        let fill = |window: &Window, name: &str| drawn(window, cell(window, name)).0.pop();
        let before = ["1/2", "1/6", "1/7"].map(|name| fill(&window, name));
        for name in ["1/2", "1/6", "1/7"] {
            unfold(&mut window, name);
        }
        cell_with(&mut window, "1/6", Modifiers::COMMAND);
        window.event(Event::PointerMoved(pos2(5.0, 5.0)));
        settle(&mut window);
        for (name, top) in [("1/2", 23.0), ("1/6", 23.0), ("1/7", -3.0)] {
            let place = cell(&window, name);
            let lines = drawn(&window, place).1;
            assert!(
                lines.iter().any(|own| own.top() == place.top() + top),
                "{name} {lines:?}"
            );
        }
        assert!(drawn(&window, cell(&window, "1/8")).1.is_empty());
        let after = ["1/2", "1/6", "1/7"].map(|name| fill(&window, name));
        assert_eq!(after[0], before[0], "relié, il reste plein");
        // En contraste élevé, le gris est blanc : il dirait « relié ».
        assert_eq!(after[2] == before[2], contrast);
    }
}

/// Une case pleine répond à la souris : le même fond, son numéro en demi-gras.
#[test]
fn une_case_pleine_repond_a_la_souris() {
    let mut window = wide();
    ports(&mut window, "SW-Core");
    let place = cell(&window, "1/2");
    let strong = |window: &Window| {
        let shapes = window.output().shapes.iter();
        let mut own = shapes.filter_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if place.contains(text.pos) => Some(text.galley.job.sections[0].clone()),
            _ => None,
        });
        own.next().unwrap().format.font_id == theme::strong(theme::SMALL)
    };
    assert!(!strong(&window));
    let before = drawn(&window, place).0;
    window.event(Event::PointerMoved(place.center()));
    window.run();
    assert!(strong(&window));
    assert_eq!(drawn(&window, place).0[..1], before[..1]);
}

/// Le VLAN montré a la pastille de l'onglet « Réseau » : la même hauteur, le même numéro dans sa couleur, et sa croix.
#[test]
fn le_vlan_montre_a_la_couleur_de_reseau() {
    for size in SIZES {
        let mut window = sized(size, Sample::Siege);
        give(&mut window, 24);
        let vlan = kyf_app::model::Vlan {
            id: ObjectId::new("v30"),
            number: VlanId::new(30).unwrap(),
            name: "Téléphones".to_owned(),
            color: Some(kyf_app::details::COLORS[2].0),
            details: None,
        };
        let document = window.state().session().document().clone();
        let document = document.with_vlans(vec![vlan]).unwrap();
        *window.state_mut().session_mut() = kyf_app::session::Session::new(document);
        settle(&mut window);
        ports(&mut window, "SW-Core");
        tab(&mut window, "Réseau");
        let mark = |window: &Window, start: &str| {
            let all = window.query_all_by_role(Role::Button);
            let mut all = all.filter(|own| {
                let name = own.accesskit_node().label().unwrap_or_default();
                name.starts_with(start)
            });
            let own = all.next().unwrap();
            let place = own.rect();
            let shapes = window.output().shapes.iter();
            let marks = shapes.filter_map(|shape| match &shape.shape {
                egui::Shape::Rect(own) if own.rect.height() == 18.0 && place.contains_rect(own.rect) => {
                    Some((own.fill, own.stroke.color, own.rect.min - place.min))
                }
                _ => None,
            });
            (place.height(), marks.collect::<Vec<_>>())
        };
        window.get_by_label_contains("VLAN 30,").scroll_to_me();
        window.run();
        settle(&mut window);
        let there = mark(&window, "VLAN 30,");
        only_30(&mut window, "SW-Core");
        let here = mark(&window, "Retirer le filtre VLAN 30");
        assert_eq!((there.0, there.1.len()), (26.0, 1), "{size:?}");
        assert_eq!(here, there, "{size:?}");
    }
}

/// Sept ports dépliés : celui du milieu n'est ni le premier, ni le dernier, ni le voisin de celui que l'on touche.
const MANY: [&str; 7] = ["1/3", "1/6", "1/9", "1/12", "1/15", "1/18", "1/20"];

#[track_caller]
fn is_seen(window: &Window, place: egui::Rect, what: &str) {
    assert!(area(window, DRAWER).contains_rect(place), "{what} : {place:?}");
}

/// Une saisie refusée ramène à son champ, même si l'on a défilé loin de lui avant d'appuyer sur Entrée.
#[test]
fn une_saisie_refusee_ramene_au_port_du_milieu() {
    for size in [[470.0, 540.0], [1280.0, 800.0]] {
        let mut window = with_open(size, &MANY);
        press_in(&mut window, "1/9", Role::TextInput, TAGGED);
        retype(&mut window, "abc");
        for _ in 0..8 {
            wheel(&mut window, -400.0);
        }
        key(&mut window, Key::Enter);
        settle(&mut window);
        let own = inside(&window, "1/9", Role::TextInput, TAGGED);
        assert_eq!(window.get_by(|node| node.is_focused()).rect(), own, "{size:?}");
        is_seen(&window, own, "le champ refusé");
        assert_eq!(text(&window, "1/9", TAGGED), "abc");
    }
}

/// Le lien d'un port du milieu reprend le clavier au retour, et se voit.
#[test]
fn le_lien_du_port_du_milieu_reprend_le_clavier() {
    for size in [[470.0, 540.0], [1280.0, 800.0]] {
        let mut window = with_open(size, &MANY);
        press_in(&mut window, "1/9", Role::Link, "VLAN du schéma…");
        key(&mut window, Key::Escape);
        settle(&mut window);
        let own = inside(&window, "1/9", Role::Link, "VLAN du schéma…");
        assert_eq!(window.get_by(|node| node.is_focused()).rect(), own, "{size:?}");
        is_seen(&window, own, "le lien");
    }
}

/// Renommer un port en cliquant dans le champ d'un autre laisse sous les yeux le champ cliqué.
#[test]
fn renommer_ne_quitte_pas_le_champ_que_l_on_vient_de_cliquer() {
    for (name, other) in [("1/3", "1/12"), ("1/20", "1/12")] {
        let mut window = with_open([1280.0, 800.0], &MANY);
        press_in(&mut window, name, Role::TextInput, "Nom du port");
        retype(&mut window, if name == "1/3" { "9/9" } else { "0/1" });
        press_in(&mut window, other, Role::TextInput, "Description");
        settle(&mut window);
        let own = inside(&window, other, Role::TextInput, "Description");
        assert_eq!(window.get_by(|node| node.is_focused()).rect(), own, "{name}");
        is_seen(&window, own, name);
    }
}

#[cfg(windows)]
mod images {
    use super::super::port_list::bundle;
    use super::*;
    use std::path::PathBuf;
    use std::sync::PoisonError;

    /// Ces ports, coupés ou non.
    fn cut(window: &mut Window, names: &[&str]) {
        let own = device(window, "SW-Core");
        let ports = own.interfaces.iter().filter(|port| names.contains(&&*port.name));
        let command = Command::SetPorts {
            device: own.id.clone(),
            ports: ports.map(|port| port.id.clone()).collect(),
            setting: PortSetting::Disabled(true),
        };
        window.state_mut().session_mut().play(&command).unwrap();
        settle(window);
    }

    #[test]
    #[ignore = "ne contrôle rien : à lancer avec --ignored pour regarder les images"]
    fn ecrire_les_ports_deplies() {
        let folder = std::env::var_os("KYFTOPO_CAPTURES").map(PathBuf::from).unwrap();
        let _turn = crate::images::TURN.lock().unwrap_or_else(PoisonError::into_inner);
        std::fs::create_dir_all(&folder).unwrap();
        let scenes: [(&str, Act); 7] = [
            // Libre, relié, trunk, coupé, en haut et en bas ; 1/9 et 1/12 sont aussi choisis.
            ("1-facade", |window| {
                ports(window, "SW-Core");
                cut(window, &["1/10", "1/11"]);
                for name in ["1/2", "1/3", "1/6", "1/7", "1/9", "1/10", "1/11", "1/12"] {
                    unfold(window, name);
                }
                to_top(window);
                cell_with(window, "1/9", Modifiers::COMMAND);
                cell_with(window, "1/12", Modifiers::COMMAND);
            }),
            ("2-deux-dans-la-liste", |window| {
                ports(window, "SW-Core");
                unfold(window, "1/6");
                bring(window, "1/8");
                press_row(window, "1/8");
            }),
            ("3-depuis-la-facade", |window| {
                ports(window, "SW-Core");
                unfold(window, "1/6");
                cell_with(window, "1/2", Modifiers::NONE);
            }),
            ("4-survol-d-une-pleine", |window| {
                ports(window, "SW-Core");
                let place = cell(window, "1/2").center();
                window.event(Event::PointerMoved(place));
            }),
            ("6-agregats", |window| {
                bundle(window, "Po1", &["1/6", "1/7"], None);
                ports(window, "SW-Core");
                press(window, "Agrégats 1");
                let place = cell(window, "1/20").center();
                press_at(window, place);
            }),
            ("7-sous-la-bande", |window| {
                ports(window, "SW-Core");
                check(window, "1/27");
                check(window, "1/28");
                to_top(window);
                let place = cell(window, "1/12").center();
                press_at(window, place);
            }),
            ("5-vlan", |window| {
                give(window, 24);
                let vlan = kyf_app::model::Vlan {
                    id: ObjectId::new("v30"),
                    number: VlanId::new(30).unwrap(),
                    name: "Téléphones".to_owned(),
                    color: Some(kyf_app::details::COLORS[2].0),
                    details: None,
                };
                let document = window.state().session().document().clone();
                let document = document.with_vlans(vec![vlan]).unwrap();
                *window.state_mut().session_mut() = kyf_app::session::Session::new(document);
                only_30(window, "SW-Core");
                window.event(Event::PointerMoved(pos2(5.0, 5.0)));
            }),
        ];
        let only = std::env::var("KYFTOPO_SCENE").unwrap_or_default();
        for (theme, tone) in [
            (Theme::Light, "clair"),
            (Theme::Dark, "fonce"),
            (Theme::Dark, "contraste"),
        ] {
            for size in SIZES {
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
                    window.run();
                    settle(&mut window);
                    window.render().unwrap().save(folder.join(file)).unwrap();
                }
            }
        }
    }
}
