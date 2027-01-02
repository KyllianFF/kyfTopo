//! Un clic sur un VLAN, dans « Réseau », ne montre que ses ports dans « Ports » (planche 2T).

use super::add::letters;
use super::modify::focused;
use super::port_list::{cell_with, check, press, row, show, to_top, unfold};
use super::ports::{id, key};
use super::properties::{DRAWER, alt_enter, device, enter, retype, sized, tab};
use super::*;
use kyf_app::model::{
    Document, End, Interface, Link, Medium, ObjectId, PortMode, PortVlans, VlanId, VlanList,
};
use kyf_app::session::Session;
use kyf_app::{Command, PortSetting, VlanSetting};

const SIZES: [[f32; 2]; 3] = [[470.0, 540.0], [1280.0, 800.0], [3440.0, 1440.0]];
const DROP: &str = "Retirer le filtre VLAN 30";
const FILTER: &str = "Filtrer les ports";

/// SW-Core et FW seuls. Portent le VLAN 30 : 1/1 en accès, 1/2 sans étiquette, 1/3 dans 30-40 et 1/4 en voix. 1/5 est un trunk sans
/// liste. 1/3 et 1/6 ont un câble.
pub(crate) fn give(window: &mut Window, count: usize) {
    let mut core = device(window, "SW-Core");
    let port = |rank: usize| ObjectId::new(format!("p{rank}"));
    core.interfaces = (1..=count)
        .map(|rank| {
            let mut own = Interface::new(port(rank), format!("1/{rank}"));
            let vlans = |mode, untagged, tagged, voice| {
                Some(PortVlans {
                    mode,
                    untagged: VlanId::new(untagged),
                    tagged: VlanList::parse(tagged),
                    voice: VlanId::new(voice),
                })
            };
            own.vlans = match rank {
                1 => vlans(PortMode::Access, 30, "", 0),
                2 => vlans(PortMode::Trunk, 30, "10", 0),
                3 => vlans(PortMode::Trunk, 99, "10,30-40", 0),
                4 => vlans(PortMode::Access, 10, "", 30),
                5 => vlans(PortMode::Trunk, 99, "", 0),
                6 => vlans(PortMode::Access, 10, "", 0),
                _ => None,
            };
            own
        })
        .collect();
    let mut other = core.clone();
    (other.id, other.name) = (ObjectId::new("fw"), "FW".to_owned());
    other.position.x += 400.0;
    other.interfaces.truncate(6);
    let link = |rank: usize| {
        let end = |device: &ObjectId| End {
            device: device.clone(),
            interface: Some(port(rank)),
        };
        let id = ObjectId::new(format!("l{rank}"));
        Link::new(id, end(&core.id), end(&other.id), Medium::default())
    };
    let links = vec![link(3), link(6)];
    let document = Document::new("Un VLAN", vec![core, other], links).unwrap();
    *window.state_mut().session_mut() = Session::new(document);
    settle(window);
}

/// L'onglet « Réseau » de cet équipement, puis un clic sur le VLAN 30.
pub(crate) fn only_30(window: &mut Window, name: &str) {
    let own = id(window, name);
    window.state_mut().session_mut().select(Some(own));
    alt_enter(window);
    tab(window, "Réseau");
    settle(window);
    let chip = chip(window);
    press(window, &chip);
    settle(window);
}

fn chip(window: &Window) -> String {
    let all = window.query_all_by_role(Role::Button);
    let mut names = all.filter_map(|own| own.accesskit_node().label());
    names.find(|name| name.starts_with("VLAN 30,")).unwrap()
}

/// Les ports de la liste, sans la façade.
pub(crate) fn rows(window: &Window) -> Vec<String> {
    let Some(list) = window.query_by_role_and_label(Role::ListBox, "Ports") else {
        return Vec::new();
    };
    let all = list.query_all_by_role(Role::ListBoxOption);
    let names = all.filter_map(|own| own.accesskit_node().label());
    let names = names.filter_map(|name| Some(name.strip_prefix("Port ")?.split(',').next()?.to_owned()));
    names.collect()
}

/// Combien la liste en a, même sous le bord du tiroir.
pub(crate) fn count(window: &Window) -> usize {
    let list = window.query_by_role_and_label(Role::ListBox, "Ports");
    let first = list.and_then(|list| list.query_all_by_role(Role::ListBoxOption).next());
    first
        .and_then(|own| own.accesskit_node().size_of_set())
        .unwrap_or_default()
}

/// Ces ports et eux seuls ; les derniers peuvent être sous le bord.
#[track_caller]
fn only(window: &Window, names: &[&str], what: &str) {
    let all = rows(window);
    assert_eq!(count(window), names.len(), "{what}");
    assert!(!all.is_empty() && names[..all.len()] == all, "{what} {all:?}");
}

fn has(window: &Window, text: &str) -> bool {
    window.query_all_by_label_contains(text).next().is_some()
}

fn at(window: &Window) -> String {
    focused(window).unwrap_or_default()
}

/// Donne un réglage de VLAN à ce port, sans passer par le tiroir.
fn set(window: &mut Window, name: &str, setting: VlanSetting) {
    let own = device(window, "SW-Core");
    let port = own.interfaces.iter().find(|port| port.name == name).unwrap();
    let command = Command::SetPorts {
        device: own.id.clone(),
        ports: vec![port.id.clone()],
        setting: PortSetting::Vlans(setting),
    };
    window.state_mut().session_mut().play(&command).unwrap();
    settle(window);
}

/// Accès, sans étiquette, plage et voix : eux seuls. Le clavier arrive sur le premier, qui se voit, sous le VLAN montré.
#[test]
fn un_clic_ou_entree_ne_montre_que_les_ports_du_vlan() {
    for size in SIZES {
        for by_key in [false, true] {
            let mut window = sized(size, Sample::Siege);
            give(&mut window, 24);
            if by_key {
                let own = id(&window, "SW-Core");
                window.state_mut().session_mut().select(Some(own));
                alt_enter(&mut window);
                tab(&mut window, "Réseau");
                settle(&mut window);
                // Un seul arrêt du clavier pour tous les VLAN ; les flèches vont de l'un à l'autre.
                let all = window.query_all_by_role(Role::Button);
                let is_first = |own: &egui_kittest::Node<'_>| {
                    let name = own.accesskit_node().label().unwrap_or_default();
                    name.starts_with("VLAN 10,")
                };
                all.into_iter().find(is_first).unwrap().focus();
                window.run();
                key(&mut window, Key::ArrowRight);
                assert_eq!(at(&window), chip(&window));
                key(&mut window, Key::Enter);
                settle(&mut window);
            } else {
                only_30(&mut window, "SW-Core");
            }
            only(
                &window,
                &["1/1", "1/2", "1/3", "1/4"],
                &format!("{size:?} {by_key}"),
            );
            assert!(at(&window).starts_with("Port 1/1,"), "{size:?} {}", at(&window));
            let drawer = area(&window, DRAWER);
            let (drop, first) = (
                window.get_by_role_and_label(Role::Button, DROP).rect(),
                row(&window, "1/1"),
            );
            assert!(
                drawer.contains_rect(drop) && drawer.contains_rect(first),
                "{size:?} {drop:?} {first:?}"
            );
            assert!(drop.bottom() < first.top() && drop.height() >= 24.0, "{size:?}");
        }
    }
}

/// Un clic, Entrée ou Échap sur lui l'enlève : tous les ports reviennent, et le clavier reste dans la liste.
#[test]
fn le_vlan_montre_s_enleve_d_un_geste() {
    for how in [None, Some(Key::Enter), Some(Key::Escape)] {
        let mut window = sized([1280.0, 1600.0], Sample::Siege);
        give(&mut window, 24);
        only_30(&mut window, "SW-Core");
        key(&mut window, Key::ArrowDown);
        match how {
            None => press(&mut window, DROP),
            Some(how) => {
                window.get_by_role_and_label(Role::Button, DROP).focus();
                window.run();
                key(&mut window, how);
                settle(&mut window);
            }
        }
        assert_eq!(count(&window), 24, "{how:?}");
        assert!(!has(&window, DROP) && !has(&window, "trunk n'a pas de liste"));
        assert!(at(&window).starts_with("Port 1/2,"), "{how:?} {}", at(&window));
    }
}

#[test]
fn le_vlan_se_combine_avec_le_choix_et_le_texte() {
    let mut window = sized([1280.0, 1600.0], Sample::Siege);
    give(&mut window, 24);
    only_30(&mut window, "SW-Core");
    show(&mut window, "Reliés");
    assert_eq!(rows(&window), ["1/3"]);
    show(&mut window, "Libres");
    assert_eq!(rows(&window), ["1/1", "1/2", "1/4"]);
    enter(&mut window, FILTER);
    letters(&mut window, "trunk");
    settle(&mut window);
    assert_eq!(rows(&window), ["1/2"]);
    show(&mut window, "Reliés");
    enter(&mut window, FILTER);
    retype(&mut window, "1/1");
    settle(&mut window);
    assert!(has(&window, "Aucun port ne correspond.") && !has(&window, "Ajouter un câble"));
    // Échap vide le texte, puis enlève le VLAN.
    key(&mut window, Key::Escape);
    settle(&mut window);
    assert_eq!(rows(&window), ["1/3"]);
    key(&mut window, Key::Escape);
    settle(&mut window);
    assert_eq!(rows(&window), ["1/3", "1/6"]);
}

/// Ce qui cachait des ports avant le clic n'en cache plus, et le port déplié se replie : la liste dit bien tout le VLAN, et lui seul.
#[test]
fn le_vlan_arrive_sans_les_filtres_d_avant() {
    let mut window = sized([1280.0, 1600.0], Sample::Siege);
    give(&mut window, 24);
    only_30(&mut window, "SW-Core");
    press(&mut window, DROP);
    unfold(&mut window, "1/6");
    show(&mut window, "Reliés");
    enter(&mut window, FILTER);
    letters(&mut window, "fw");
    settle(&mut window);
    only_30_again(&mut window);
    assert_eq!(rows(&window), ["1/1", "1/2", "1/3", "1/4"]);
}

fn only_30_again(window: &mut Window) {
    tab(window, "Réseau");
    settle(window);
    let chip = chip(window);
    press(window, &chip);
}

/// Un trunk sans liste n'est pas montré : une phrase le dit. Sans lui, rien.
#[test]
fn un_trunk_sans_liste_se_dit_et_ne_se_montre_pas() {
    let mut window = sized([1280.0, 1600.0], Sample::Siege);
    give(&mut window, 24);
    only_30(&mut window, "SW-Core");
    assert!(has(
        &window,
        "1 trunk n'a pas de liste de VLAN : rien ne dit s'il le porte."
    ));
    set(&mut window, "1/5", VlanSetting::Tagged(VlanList::parse("50")));
    assert!(!has(&window, "liste de VLAN"));
    set(&mut window, "1/5", VlanSetting::Tagged(VlanList::parse("20-35")));
    assert_eq!(rows(&window), ["1/1", "1/2", "1/3", "1/4", "1/5"]);
}

/// Un trunk qui porte tous les VLAN se montre aussi. Le nombre dit dans « Réseau » n'est donc pas celui des lignes : une phrase, dans chaque
/// onglet, explique l'écart.
#[test]
fn le_compte_de_reseau_et_les_lignes_s_expliquent() {
    let mut window = sized([1280.0, 1600.0], Sample::Siege);
    give(&mut window, 24);
    only_30(&mut window, "SW-Core");
    assert!(!has(&window, "nomment ce VLAN"));
    set(&mut window, "1/5", VlanSetting::Tagged(VlanList::parse("1-4094")));
    assert_eq!(rows(&window), ["1/1", "1/2", "1/3", "1/4", "1/5"]);
    assert!(has(
        &window,
        "4 ports nomment ce VLAN, 1 autre porte tous les VLAN."
    ));
    tab(&mut window, "Réseau");
    settle(&mut window);
    assert!(chip(&window).ends_with(", 4 ports"), "{}", chip(&window));
    assert!(has(&window, "Tous les VLAN passent par 1 port."));
}

/// Même si « Ports » ne s'est pas montré pour l'autre équipement.
#[test]
fn un_autre_equipement_oublie_le_vlan_montre() {
    let mut window = sized([1280.0, 1600.0], Sample::Siege);
    give(&mut window, 24);
    only_30(&mut window, "SW-Core");
    tab(&mut window, "Réseau");
    settle(&mut window);
    for name in ["FW", "SW-Core"] {
        let own = id(&window, name);
        window.state_mut().session_mut().select(Some(own));
        settle(&mut window);
    }
    tab(&mut window, "Ports");
    settle(&mut window);
    assert_eq!(count(&window), 24);
    assert!(!has(&window, DROP));
}

/// « Tous les ports » et Maj ne prennent que les ports du VLAN. Les autres ports choisis le restent, et la bande les compte.
#[test]
fn un_choix_de_plusieurs_ne_prend_que_les_ports_du_vlan() {
    for size in SIZES {
        let mut window = sized(size, Sample::Siege);
        give(&mut window, 24);
        only_30(&mut window, "SW-Core");
        cell_with(&mut window, "1/6", Modifiers::COMMAND);
        assert!(has(&window, "1 port choisi"), "{size:?}");
        cell_with(&mut window, "1/2", Modifiers::SHIFT);
        // De 1/6 à 1/2 : 1/5 et les autres ne sont pas pris.
        assert!(
            has(&window, "4 ports choisis, dont 2 reliés, 1 hors du filtre"),
            "{size:?}"
        );
        to_top(&mut window);
        let all = window.get_by_role_and_label(Role::CheckBox, "Tous les ports");
        all.click();
        settle(&mut window);
        assert!(
            has(&window, "5 ports choisis, dont 2 reliés, 1 hors du filtre"),
            "{size:?}"
        );
    }
}

/// Le VLAN ôté au port qui a le clavier : sa ligne s'en va, et le clavier passe à la voisine, puis à ce qui enlève le filtre.
#[test]
fn le_clavier_ne_part_pas_avec_le_port_qui_perd_le_vlan() {
    for count in [8, 24] {
        let mut window = sized([470.0, 540.0], Sample::Siege);
        give(&mut window, count);
        only_30(&mut window, "SW-Core");
        key(&mut window, Key::End);
        settle(&mut window);
        for (gone, next) in [
            ("1/4", "Port 1/3,"),
            ("1/2", "Port 1/3,"),
            ("1/3", "Port 1/1,"),
            ("1/1", DROP),
        ] {
            set(&mut window, gone, VlanSetting::Unset);
            assert!(at(&window).starts_with(next), "{count} {gone} : {}", at(&window));
            let place = window.get_by(|node| node.is_focused()).rect();
            assert!(
                area(&window, DRAWER).contains_rect(place),
                "{count} {gone} {place:?}"
            );
        }
        key(&mut window, Key::Enter);
        settle(&mut window);
        assert!(at(&window).starts_with("Port 1/1,"), "{}", at(&window));
    }
}

/// Le VLAN ôté dans le port déplié : il reste là tant qu'on y travaille. Replié, il s'en va, et le clavier passe au suivant.
#[test]
fn le_port_deplie_reste_tant_qu_on_y_travaille() {
    let mut window = sized([1280.0, 1600.0], Sample::Siege);
    give(&mut window, 24);
    only_30(&mut window, "SW-Core");
    key(&mut window, Key::Enter);
    settle(&mut window);
    set(&mut window, "1/1", VlanSetting::Access(VlanId::new(10)));
    assert!(rows(&window).contains(&"1/1".to_owned()));
    assert!(at(&window).starts_with("Port 1/1,"), "{}", at(&window));
    key(&mut window, Key::Enter);
    settle(&mut window);
    assert_eq!(rows(&window), ["1/2", "1/3", "1/4"]);
    assert!(at(&window).starts_with("Port 1/2,"), "{}", at(&window));
}

/// Avec peu de ports, ou en lecture seule, il n'y a pas de champ de recherche : le VLAN montré se voit et s'enlève quand même.
#[test]
fn le_vlan_montre_se_voit_sans_le_champ_de_recherche() {
    for reads in [false, true] {
        let mut window = sized([470.0, 540.0], Sample::Siege);
        give(&mut window, 8);
        window.state_mut().session_mut().freeze(reads);
        only_30(&mut window, "SW-Core");
        only(&window, &["1/1", "1/2", "1/3", "1/4"], &format!("{reads}"));
        if !reads {
            check(&mut window, "1/2");
            assert!(has(&window, "1 port choisi"));
        }
        press(&mut window, DROP);
        assert!(
            !has(&window, DROP) && at(&window).starts_with("Port 1/"),
            "{reads}"
        );
    }
}

/// Le texte à 150 % : le VLAN, son nom très long et sa croix tiennent dans le tiroir.
#[test]
fn a_150_pour_cent_un_nom_long_tient() {
    for size in [[470.0, 540.0], [853.0, 540.0]] {
        let app = App::with(Sample::Siege, "Carte d'essai".to_owned());
        let mut window = fresh(builder(Theme::Light, size, 1.5), app);
        settle(&mut window);
        give(&mut window, 24);
        name_30(&mut window);
        only_30(&mut window, "SW-Core");
        let drop = window.get_by_role_and_label(Role::Button, DROP).rect();
        let drawer = area(&window, DRAWER);
        assert!(
            drawer.shrink(8.0).contains_rect(drop),
            "{size:?} {drop:?} {drawer:?}"
        );
    }
}

fn name_30(window: &mut Window) {
    let vlan = kyf_app::model::Vlan {
        id: ObjectId::new("v30"),
        number: VlanId::new(30).unwrap(),
        name: "Téléphonie des salles de réunion du bâtiment nord, étages 1 à 4".to_owned(),
        color: None,
        details: None,
    };
    let document = window.state().session().document().clone();
    let document = document.with_vlans(vec![vlan]).unwrap();
    *window.state_mut().session_mut() = Session::new(document);
    settle(window);
}

#[cfg(windows)]
mod images {
    use super::*;
    use std::path::PathBuf;
    use std::sync::PoisonError;

    #[test]
    #[ignore = "ne contrôle rien : à lancer avec --ignored pour regarder les images"]
    fn ecrire_le_vlan_montre() {
        let folder = std::env::var_os("KYFTOPO_CAPTURES").map(PathBuf::from).unwrap();
        let _turn = crate::images::TURN.lock().unwrap_or_else(PoisonError::into_inner);
        std::fs::create_dir_all(&folder).unwrap();
        let only = std::env::var("KYFTOPO_SCENE").unwrap_or_default();
        for (theme, tone) in [
            (Theme::Light, "clair"),
            (Theme::Dark, "fonce"),
            (Theme::Dark, "contraste"),
        ] {
            for (size, density) in [
                ([470.0, 540.0], 1.0),
                ([1280.0, 800.0], 1.0),
                ([3440.0, 1440.0], 1.0),
                ([470.0, 540.0], 1.5),
                ([853.0, 533.0], 1.5),
            ] {
                for scene in ["arrivee", "nom-long", "choisis", "vide", "huit-ports", "tous"] {
                    let file = format!("{scene}-{tone}-{}x{}-{density}.png", size[0], size[1]);
                    if !only.split(',').all(|part| file.contains(part)) {
                        continue;
                    }
                    let app = App::with(Sample::Siege, "Carte d'essai".to_owned());
                    let mut window = fresh(builder(theme, size, density).wgpu(), app);
                    window.state_mut().draw_window(true);
                    if tone == "contraste" {
                        theme::set_contrast(&window.ctx, true);
                    }
                    settle(&mut window);
                    give(&mut window, if scene == "huit-ports" { 8 } else { 24 });
                    if scene == "nom-long" {
                        name_30(&mut window);
                    }
                    only_30(&mut window, "SW-Core");
                    match scene {
                        "choisis" => {
                            cell_with(&mut window, "1/6", Modifiers::COMMAND);
                            cell_with(&mut window, "1/2", Modifiers::SHIFT);
                        }
                        "tous" => set(&mut window, "1/5", VlanSetting::Tagged(VlanList::parse("1-4094"))),
                        "vide" => {
                            show(&mut window, "Reliés");
                            enter(&mut window, FILTER);
                            letters(&mut window, "1/1");
                        }
                        _ => {}
                    }
                    settle(&mut window);
                    window.render().unwrap().save(folder.join(file)).unwrap();
                }
            }
        }
    }
}
