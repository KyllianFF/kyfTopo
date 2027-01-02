//! « VLAN du schéma » (planche 2M) : la liste, déclarer, nommer, colorer, retirer, et les VLAN qu'un câble porte sans qu'ils soient
//! déclarés.

use super::add::{letters, message};
use super::cable::{cable, document, find, press, put, says, shown};
use super::modify::{click, focused};
use super::ports::{click_on, key};
use super::properties::{alt_enter, is_open, retype, said, sized, undo, value, wide};
use super::*;
use kyf_app::details::{COLORS, EMPTY_VLANS};
use kyf_app::model::{Color, Document, Vlan, VlanId};
use std::collections::HashSet;

const PANEL: &str = "VLAN du schéma";
const LINK: &str = "VLAN du schéma…";
const ADD: &str = "Ajouter un VLAN";
const NOW: &str = "Déclarer";
const REMOVE: &str = "Retirer";
const SEE: &str = "Voir où il passe";
pub(super) const SIZES: [[f32; 2]; 4] = [[470.0, 540.0], [900.0, 700.0], [1280.0, 800.0], [3440.0, 1440.0]];

/// Ce que fait une main, et comment on l'appelle.
pub(super) type Way = (&'static str, fn(&mut Window));

fn number(number: u16) -> VlanId {
    VlanId::new(number).unwrap()
}

/// Ce que le siège déclare dans ces essais.
const KNOWN: [(u16, &str, usize); 4] = [
    (10, "Bureaux", 0),
    (20, "Serveurs", 1),
    (30, "Téléphonie", 2),
    (77, "Essais", 3),
];

fn declares(document: Document, vlans: impl IntoIterator<Item = (u16, String, Option<Color>)>) -> Document {
    let vlans = vlans
        .into_iter()
        .enumerate()
        .map(|(rank, (own, name, color))| Vlan {
            details: None,
            id: ObjectId::new(format!("vlan{rank}")),
            number: number(own),
            name,
            color,
        });
    document.with_vlans(vlans.collect()).unwrap()
}

pub(super) fn with_known(window: &mut Window) {
    let known = KNOWN.map(|(own, name, rank)| (own, name.to_owned(), Some(COLORS[rank].0)));
    let next = declares(document(window), known);
    put(window, next);
}

/// Le panneau, ouvert depuis le câble du cœur au premier étage.
pub(super) fn open(window: &mut Window) {
    cable(window, "SW-Etage1");
    press(window, Role::Link, LINK);
    assert!(is_shown(window, PANEL) && !is_open(window));
}

pub(super) fn panel(size: [f32; 2]) -> Window {
    let mut window = sized(size, Sample::Siege);
    with_known(&mut window);
    open(&mut window);
    window
}

fn vlans(window: &Window) -> Vec<(u16, String, Option<usize>)> {
    let document = window.state().session().document();
    let all = document.vlans().iter().map(|vlan| {
        let rank = COLORS.iter().position(|(color, _)| Some(*color) == vlan.color);
        (vlan.number.number(), vlan.name.clone(), rank)
    });
    all.collect()
}

fn vlan(window: &Window, own: u16) -> (String, Option<usize>) {
    let all = vlans(window);
    let found = all.into_iter().find(|(number, ..)| *number == own).unwrap();
    (found.1, found.2)
}

/// Les lignes dessinées, et ce qu'elles disent.
fn rows(window: &Window) -> Vec<String> {
    let all = window.query_all_by_role(Role::ListBoxOption);
    let all = all.filter_map(|node| node.accesskit_node().label());
    all.filter(|text| text.starts_with("VLAN ")).collect()
}

pub(super) fn row(window: &Window, own: u16) -> String {
    let start = format!("VLAN {own},");
    let all = rows(window);
    all.into_iter().find(|text| text.starts_with(&start)).unwrap()
}

pub(super) fn unfold(window: &mut Window, own: u16) {
    let name = row(window, own);
    press(window, Role::ListBoxOption, &name);
    assert!(find(window, Role::TextInput, &field(own)).is_some(), "{own}");
}

pub(super) fn field(own: u16) -> String {
    format!("Nom du VLAN {own}")
}

/// Combien d'annulations rendent ce schéma.
#[track_caller]
pub(super) fn one_step(window: &mut Window, before: &Document) {
    assert_ne!(window.state().session().document(), before);
    window.state_mut().session_mut().undo().unwrap();
    assert_eq!(window.state().session().document(), before);
    window.state_mut().session_mut().redo().unwrap();
    settle(window);
}

/// La place du panneau.
pub(super) fn place(window: &Window) -> egui::Rect {
    area(window, PANEL)
}

#[test]
fn il_prend_la_place_du_tiroir_et_la_rend() {
    for size in SIZES {
        let mut window = sized(size, Sample::Siege);
        with_known(&mut window);
        cable(&mut window, "SW-Etage1");
        let drawer = area(&window, "Propriétés");
        press(&mut window, Role::Link, LINK);
        assert!(is_shown(&window, PANEL) && !is_open(&window), "{size:?}");
        assert_eq!(place(&window), drawer, "{size:?}");
        let first = row(&window, 10);
        assert_eq!(focused(&window), Some(first), "{size:?}");
        // Échap le ferme : le tiroir revient, et le clavier va au lien.
        key(&mut window, Key::Escape);
        settle(&mut window);
        assert!(is_open(&window) && !is_shown(&window, PANEL), "{size:?}");
        assert_eq!(focused(&window).as_deref(), Some(LINK), "{size:?}");
        // Au clavier seul, la même chose.
        key(&mut window, Key::Enter);
        settle(&mut window);
        assert!(is_shown(&window, PANEL), "{size:?}");
        press(&mut window, Role::Button, "Fermer les VLAN du schéma");
        assert!(is_open(&window), "{size:?}");
    }
}

#[test]
fn il_s_ouvre_aussi_depuis_un_port() {
    let mut window = wide();
    with_known(&mut window);
    click_on(&mut window, "SW-Core");
    alt_enter(&mut window);
    super::properties::tab(&mut window, "Ports");
    settle(&mut window);
    // La première ligne de la liste, sous la façade.
    let header = window
        .get_by_role_and_label(Role::CheckBox, "Tous les ports")
        .rect();
    click(
        &mut window,
        header.left_bottom() + vec2(60.0, 16.0),
        Modifiers::NONE,
    );
    window.run();
    settle(&mut window);
    press(&mut window, Role::Link, LINK);
    assert!(is_shown(&window, PANEL));
    key(&mut window, Key::Escape);
    settle(&mut window);
    assert_eq!(focused(&window).as_deref(), Some(LINK));
}

#[test]
fn les_lignes_disent_le_numero_le_nom_et_les_cables() {
    let mut window = panel([1280.0, 800.0]);
    let all = rows(&window);
    assert_eq!(all.len(), 4, "{all:?}");
    assert!(
        all[0].starts_with("VLAN 10, Bureaux, ") && all[0].ends_with(" câbles"),
        "{all:?}"
    );
    assert_eq!(all[3], "VLAN 77, Essais, aucun câble");
    assert!(says(&window, "Portés par un câble, pas déclarés"));
    // Un seul arrêt du clavier : les flèches vont d'une ligne à l'autre.
    for (pressed, wanted) in [
        (Key::ArrowDown, 20),
        (Key::End, 77),
        (Key::ArrowDown, 77),
        (Key::ArrowUp, 30),
        (Key::Home, 10),
    ] {
        key(&mut window, pressed);
        assert_eq!(focused(&window), Some(row(&window, wanted)), "{pressed:?}");
    }
    unfold(&mut window, 77);
    for start in ["Câble :", "Câbles :", "Port :", "Ports :"] {
        assert!(!shown(&window, start), "il n'est nulle part");
    }
    unfold(&mut window, 10);
    assert!(shown(&window, "Câbles : "), "on dit où il est");
    assert_eq!(said(&window, &field(10)), "");
}

#[test]
fn un_nom_s_ecrit_en_quittant_son_champ() {
    let mut window = panel([1280.0, 800.0]);
    let ways: [Way; 5] = [
        ("Entrée", |window| key(window, Key::Enter)),
        ("Tab", |window| key(window, Key::Tab)),
        ("une autre ligne", |window| {
            let name = row(window, 30);
            press(window, Role::ListBoxOption, &name);
        }),
        ("le plan", |window| {
            click(window, egui::pos2(300.0, 420.0), Modifiers::NONE);
            window.run();
        }),
        ("la croix", |window| {
            press(window, Role::Button, "Fermer les VLAN du schéma")
        }),
    ];
    for (way, leave) in ways {
        if !is_shown(&window, PANEL) {
            open(&mut window);
        }
        unfold(&mut window, 20);
        press(&mut window, Role::TextInput, &field(20));
        let before = document(&window);
        retype(&mut window, "Machines");
        assert_eq!(document(&window), before, "{way} : rien ne s'écrit en tapant");
        leave(&mut window);
        settle(&mut window);
        assert_eq!(vlan(&window, 20), ("Machines".to_owned(), Some(1)), "{way}");
        one_step(&mut window, &before);
        window.state_mut().session_mut().undo().unwrap();
        settle(&mut window);
        if is_shown(&window, PANEL) && window.query_by_label(&field(20)).is_some() {
            let name = row(&window, 20);
            press(&mut window, Role::ListBoxOption, &name);
        }
    }
}

#[test]
fn echap_defait_une_chose_a_la_fois() {
    let mut window = panel([1280.0, 800.0]);
    let before = document(&window);
    unfold(&mut window, 20);
    press(&mut window, Role::TextInput, &field(20));
    letters(&mut window, " lents");
    assert_eq!(value(&window, &field(20)), "Serveurs lents");
    key(&mut window, Key::Escape);
    assert_eq!(value(&window, &field(20)), "Serveurs");
    assert_eq!(focused(&window), Some(field(20)));
    key(&mut window, Key::Escape);
    assert!(window.query_by_label(&field(20)).is_none(), "la ligne se replie");
    assert_eq!(focused(&window), Some(row(&window, 20)));
    key(&mut window, Key::Escape);
    settle(&mut window);
    assert!(!is_shown(&window, PANEL));
    assert_eq!(document(&window), before);
}

/// Dans un champ où rien n'est tapé, Ctrl+Z est pour le schéma, et le champ suit.
#[test]
fn annuler_rend_le_nom_et_la_couleur() {
    let mut window = panel([1280.0, 800.0]);
    let before = document(&window);
    unfold(&mut window, 20);
    press(&mut window, Role::TextInput, &field(20));
    retype(&mut window, "Machines");
    key(&mut window, Key::Enter);
    press(&mut window, Role::RadioButton, "Rouge");
    assert_eq!(vlan(&window, 20), ("Machines".to_owned(), Some(4)));
    // Les flèches aussi, d'une couleur à la voisine.
    key(&mut window, Key::ArrowLeft);
    assert_eq!(vlan(&window, 20).1, Some(3));
    press(&mut window, Role::TextInput, &field(20));
    for wanted in [4, 1] {
        undo(&mut window);
        assert_eq!(vlan(&window, 20), ("Machines".to_owned(), Some(wanted)));
    }
    undo(&mut window);
    assert_eq!(document(&window), before);
    assert_eq!(value(&window, &field(20)), "Serveurs");
}

#[test]
fn on_declare_un_vlan_au_clavier_seul() {
    for size in [[470.0, 540.0], [1280.0, 800.0]] {
        let mut window = panel(size);
        let before = document(&window);
        // Le bouton est juste avant la liste.
        window.key_press_modifiers(Modifiers::SHIFT, Key::Tab);
        window.run();
        assert_eq!(focused(&window).as_deref(), Some(ADD), "{size:?}");
        key(&mut window, Key::Enter);
        assert_eq!(focused(&window).as_deref(), Some("Numéro"), "{size:?}");
        letters(&mut window, "15");
        key(&mut window, Key::Tab);
        assert_eq!(focused(&window).as_deref(), Some("Nom"), "{size:?}");
        letters(&mut window, "Invités");
        assert_eq!(document(&window), before, "{size:?}");
        key(&mut window, Key::Enter);
        settle(&mut window);
        // La première couleur que personne n'a.
        assert_eq!(vlan(&window, 15), ("Invités".to_owned(), Some(4)), "{size:?}");
        assert!(message(&window).contains("VLAN 15 déclaré."), "{size:?}");
        assert!(window.query_by_label("Numéro").is_none(), "{size:?}");
        // Le clavier attend le suivant.
        assert_eq!(focused(&window).as_deref(), Some(ADD), "{size:?}");
        assert!(
            find(&window, Role::ListBoxOption, &row(&window, 15)).is_some(),
            "{size:?}"
        );
        one_step(&mut window, &before);
    }
}

#[test]
fn un_numero_refuse_reste_sous_les_yeux_avec_sa_raison() {
    let mut window = panel([900.0, 700.0]);
    let before = document(&window);
    press(&mut window, Role::Button, ADD);
    press(&mut window, Role::TextInput, "Nom");
    letters(&mut window, "Voix");
    for (text, why) in [
        ("30", "Le VLAN 30 est déjà déclaré : Téléphonie."),
        ("4095", "4095 : un VLAN va de 1 à 4094."),
        ("0", "0 : un VLAN va de 1 à 4094."),
        ("dix", "« dix » n'est pas un numéro de VLAN."),
        ("", "Un numéro, de 1 à 4094."),
    ] {
        press(&mut window, Role::TextInput, "Numéro");
        retype(&mut window, text);
        assert!(!shown(&window, why), "{text} : il ne se juge pas en tapant");
        if text.len() == 2 {
            key(&mut window, Key::Enter);
        } else {
            press(&mut window, Role::Button, NOW);
        }
        assert!(says(&window, why), "{text}");
        assert_eq!(said(&window, "Numéro"), why);
        assert_eq!(focused(&window).as_deref(), Some("Numéro"), "{text}");
        assert_eq!(
            (value(&window, "Numéro"), value(&window, "Nom")),
            (text.to_owned(), "Voix".to_owned())
        );
        assert_eq!(document(&window), before);
    }
    // Corrigé, il passe, avec la couleur choisie.
    letters(&mut window, "31");
    press(&mut window, Role::RadioButton, "Gris");
    press(&mut window, Role::Button, NOW);
    assert_eq!(vlan(&window, 31), ("Voix".to_owned(), Some(6)));
}

/// Retirer un VLAN encore porté n'ôte rien aux câbles, et le dit.
#[test]
fn retirer_un_vlan_le_laisse_sur_les_cables() {
    let mut window = panel([1280.0, 800.0]);
    let before = document(&window);
    let cables = row(&window, 20).rsplit(", ").next().unwrap().to_owned();
    unfold(&mut window, 20);
    press(&mut window, Role::Button, REMOVE);
    assert_eq!(vlans(&window).len(), 3);
    let after = document(&window);
    assert_eq!(
        (after.devices(), after.links()),
        (before.devices(), before.links())
    );
    let said = format!("VLAN 20 retiré de la liste. {cables} le portent encore.");
    assert!(message(&window).contains(&said), "{} / {said}", message(&window));
    // Il passe chez ceux qu'un câble porte, et le clavier va au voisin.
    assert!(shown(&window, &format!("Déclarer le VLAN 20, {cables}")));
    assert_eq!(focused(&window), Some(row(&window, 30)));
    press(&mut window, Role::Button, "Annuler");
    assert_eq!(document(&window), before);

    let mut window = panel([1280.0, 800.0]);
    unfold(&mut window, 77);
    press(&mut window, Role::Button, REMOVE);
    assert!(message(&window).contains("VLAN 77 retiré de la liste."));
    assert!(!message(&window).contains("encore"));
    assert_eq!(
        focused(&window),
        Some(row(&window, 30)),
        "le dernier : le clavier remonte"
    );
}

#[test]
fn un_vlan_porte_se_declare_d_un_geste() {
    let mut window = sized([1280.0, 800.0], Sample::Siege);
    let bare = declares(document(&window), []);
    put(&mut window, bare.clone());
    open(&mut window);
    assert!(says(&window, "Aucun VLAN") && says(&window, EMPTY_VLANS));
    assert!(rows(&window).is_empty());
    let carried = kyf_app::details::vlans(&bare).carried;
    assert!(carried.len() > 2);
    let first = carried[0].number.number();
    let button = |own: u16| {
        let line = carried.iter().find(|line| line.number.number() == own).unwrap();
        format!("Déclarer le VLAN {own}, {}", line.note())
    };
    // Le clavier est déjà sur le premier.
    assert_eq!(focused(&window), Some(button(first)));
    key(&mut window, Key::Enter);
    settle(&mut window);
    assert_eq!(vlans(&window), [(first, String::new(), Some(0))]);
    // Il se déplie, et son nom attend.
    assert_eq!(focused(&window), Some(field(first)));
    assert!(row(&window, first).contains("sans nom"));
    letters(&mut window, "Premier");
    key(&mut window, Key::Enter);
    assert_eq!(vlan(&window, first).0, "Premier");

    let before = document(&window);
    let all = format!("Déclarer les {}", carried.len() - 1);
    press(&mut window, Role::Button, &all);
    assert_eq!(vlans(&window).len(), carried.len());
    assert!(!shown(&window, "pas déclarés"));
    let colors: HashSet<_> = vlans(&window).into_iter().map(|(.., rank)| rank).collect();
    assert_eq!(
        colors.len(),
        carried.len().min(COLORS.len()),
        "aucune couleur deux fois"
    );
    assert_eq!(focused(&window), Some(row(&window, carried[1].number.number())));
    one_step(&mut window, &before);
}

/// Une déclaration nommée ne se perd pas en silence : gardée si elle est possible, dite perdue sinon.
#[test]
fn une_declaration_en_cours_se_garde_ou_se_dit_perdue() {
    let leave: [Way; 3] = [
        ("la croix", |window| {
            press(window, Role::Button, "Fermer les VLAN du schéma")
        }),
        ("la revue", |window| press(window, Role::Button, "Revue")),
        ("les propriétés", |window| {
            click(window, egui::pos2(300.0, 420.0), Modifiers::NONE);
            click_on(window, "SW-Core");
            alt_enter(window);
        }),
    ];
    for (way, leave) in leave {
        for (text, kept) in [("15", true), ("30", false)] {
            let mut window = panel([1280.0, 800.0]);
            let before = document(&window);
            press(&mut window, Role::Button, ADD);
            letters(&mut window, text);
            press(&mut window, Role::TextInput, "Nom");
            letters(&mut window, "Invités");
            leave(&mut window);
            settle(&mut window);
            assert!(!is_shown(&window, PANEL), "{way}");
            if kept {
                assert_eq!(vlan(&window, 15).0, "Invités", "{way}");
                assert!(
                    message(&window).contains("VLAN 15 déclaré."),
                    "{way} {}",
                    message(&window)
                );
                one_step(&mut window, &before);
            } else {
                assert_eq!(document(&window), before, "{way}");
                assert!(
                    message(&window).contains("« Invités » n'a pas été gardé."),
                    "{way} {}",
                    message(&window)
                );
            }
        }
    }
    // Sans nom, il n'y a rien à perdre.
    let mut window = panel([1280.0, 800.0]);
    let before = document(&window);
    press(&mut window, Role::Button, ADD);
    letters(&mut window, "15");
    press(&mut window, Role::Button, "Fermer les VLAN du schéma");
    assert_eq!(document(&window), before);
}

/// Le clavier au panneau ne retire ni ne change rien sur le plan.
#[test]
fn suppr_ne_retire_pas_le_cable_d_ou_l_on_vient() {
    let mut window = panel([1280.0, 800.0]);
    let before = document(&window);
    for pressed in [Key::Delete, Key::Backspace, Key::ArrowDown, Key::Delete] {
        key(&mut window, pressed);
    }
    // Un clic entre deux lignes garde aussi le clavier ici.
    let place = place(&window);
    click(&mut window, place.left_top() + vec2(60.0, 20.0), Modifiers::NONE);
    window.run();
    key(&mut window, Key::Delete);
    assert_eq!(document(&window), before);
}

#[test]
fn en_lecture_seule_la_liste_se_lit() {
    for size in SIZES {
        let mut window = sized(size, Sample::Siege);
        with_known(&mut window);
        window.state_mut().session_mut().freeze(true);
        settle(&mut window);
        open(&mut window);
        let before = document(&window);
        for name in [ADD, NOW, REMOVE] {
            assert!(!shown(&window, name), "{size:?} {name}");
        }
        assert!(says(&window, "Lecture seule : rien ne se change ici."));
        unfold(&mut window, 20);
        assert!(!shown(&window, REMOVE) && window.query_by_label("Rouge").is_none());
        press(&mut window, Role::TextInput, &field(20));
        letters(&mut window, "x");
        assert_eq!(value(&window, &field(20)), "Serveurs", "{size:?}");
        for pressed in [Key::Enter, Key::Delete, Key::Tab, Key::Enter, Key::Space] {
            key(&mut window, pressed);
        }
        assert_eq!(document(&window), before, "{size:?}");
    }
}

/// Ce que dit le bandeau.
fn band(window: &Window) -> Option<String> {
    let own = window.state().session().followed()?;
    let start = format!("VLAN {own}, ");
    let all = window.query_all_by(|node| node.label().is_some_and(|label| label.starts_with(&start)));
    let mut all = all.filter_map(|node| node.accesskit_node().label());
    is_shown(window, "VLAN suivi").then(|| all.next())?
}

/// « Voir où il passe » ferme le panneau et montre le VLAN. Ce n'est pas modifier : en lecture seule aussi.
#[test]
fn voir_ou_il_passe_suit_le_vlan() {
    for size in SIZES {
        for (is_locked, by_key) in [(false, false), (false, true), (true, false)] {
            let mut window = sized(size, Sample::Siege);
            with_known(&mut window);
            window.state_mut().session_mut().freeze(is_locked);
            settle(&mut window);
            open(&mut window);
            unfold(&mut window, 20);
            let (before, version) = (document(&window), window.state().session().version());
            if by_key {
                press(&mut window, Role::TextInput, &field(20));
                while focused(&window).as_deref() != Some(SEE) {
                    key(&mut window, Key::Tab);
                }
                key(&mut window, Key::Enter);
                settle(&mut window);
            } else {
                press(&mut window, Role::Button, SEE);
            }
            let session = window.state().session();
            assert_eq!(session.followed(), Some(number(20)), "{size:?}");
            assert_eq!((session.document(), session.version()), (&before, version));
            assert!(!is_shown(&window, PANEL) && is_open(&window), "{size:?}");
            assert!(
                band(&window).unwrap().starts_with("VLAN 20, Serveurs"),
                "{size:?}"
            );
        }
    }
}

/// Le nom qui se tapait s'écrit d'abord, et le bandeau le dit.
#[test]
fn voir_ou_il_passe_garde_le_nom_tape() {
    let mut window = panel([1280.0, 800.0]);
    let before = document(&window);
    unfold(&mut window, 20);
    press(&mut window, Role::TextInput, &field(20));
    retype(&mut window, "Machines");
    press(&mut window, Role::Button, SEE);
    assert!(band(&window).unwrap().starts_with("VLAN 20, Machines"));
    one_step(&mut window, &before);
}

/// Sans câble pour le montrer, le bouton est grisé et dit pourquoi.
#[test]
fn voir_un_vlan_sans_cable_est_grise() {
    let mut window = panel([1280.0, 800.0]);
    unfold(&mut window, 77);
    {
        let button = find(&window, Role::Button, SEE).unwrap();
        let node = button.accesskit_node();
        assert!(node.is_disabled());
        assert_eq!(
            node.description().as_deref(),
            Some("Aucun câble de cette page ne le porte.")
        );
    }
    press(&mut window, Role::Button, SEE);
    assert!(is_shown(&window, PANEL));
    assert_eq!(window.state().session().followed(), None);
}

/// Le menu des vues ouvre la liste, à toutes les tailles, sans rien de choisi, à la souris comme au clavier.
#[test]
fn le_menu_des_vues_ouvre_la_liste() {
    for size in SIZES {
        for by_key in [false, true] {
            let mut window = sized(size, Sample::Siege);
            with_known(&mut window);
            super::follow::show(&mut window);
            let menu = area(&window, "Vue du plan");
            let line = find(&window, Role::MenuItem, LINK).unwrap().rect();
            assert!(menu.contains_rect(line), "{size:?}");
            if by_key {
                window.get_by_role_and_label(Role::MenuItem, LINK).focus();
                window.run();
                key(&mut window, Key::Enter);
                settle(&mut window);
            } else {
                press(&mut window, Role::MenuItem, LINK);
            }
            assert!(!is_shown(&window, "Vue du plan"), "{size:?}");
            assert!(is_shown(&window, PANEL) && !is_open(&window), "{size:?}");
            assert_eq!(focused(&window), Some(row(&window, 10)), "{size:?} {by_key}");
            key(&mut window, Key::Escape);
            settle(&mut window);
            assert!(!is_shown(&window, PANEL), "{size:?}");
        }
    }
}

/// Avec deux cents VLAN, la dernière ligne du menu reste dans la fenêtre.
#[test]
fn le_menu_des_vues_garde_sa_derniere_ligne() {
    for size in SIZES {
        let mut window = sized(size, Sample::Siege);
        many(&mut window, 200);
        super::follow::show(&mut window);
        let line = find(&window, Role::MenuItem, LINK).unwrap().rect();
        let all = area(&window, "Vue du plan");
        assert!(all.contains_rect(line), "{size:?} {line:?} {all:?}");
        assert!(all.top() >= 40.0 && all.bottom() <= size[1], "{size:?} {all:?}");
    }
}

/// Renommer, recolorer ou retirer le VLAN que l'on suit : le bandeau reste juste. Plus rien ne le nomme : la vue physique.
#[test]
fn le_vlan_suivi_change_ou_disparait() {
    let mut window = panel([1280.0, 800.0]);
    let start = document(&window);
    window.state_mut().session_mut().follow(Some(number(20)));
    settle(&mut window);
    unfold(&mut window, 20);
    press(&mut window, Role::TextInput, &field(20));
    retype(&mut window, "Machines");
    key(&mut window, Key::Enter);
    assert!(band(&window).unwrap().starts_with("VLAN 20, Machines"));
    press(&mut window, Role::RadioButton, "Rouge");
    let tint = |window: &Window| {
        let session = window.state().session();
        session.following().unwrap().vlan.tint
    };
    let red = tint(&window);
    undo(&mut window);
    assert_ne!(tint(&window), red);
    press(&mut window, Role::Button, REMOVE);
    assert!(band(&window).unwrap().starts_with("VLAN 20, sans nom"));
    for _ in 0..2 {
        window.state_mut().session_mut().undo().unwrap();
    }
    settle(&mut window);
    assert_eq!(document(&window), start);
    assert!(band(&window).unwrap().starts_with("VLAN 20, Serveurs"));

    // Aucun câble ne porte le 77.
    window.state_mut().session_mut().follow(Some(number(77)));
    settle(&mut window);
    unfold(&mut window, 77);
    press(&mut window, Role::Button, REMOVE);
    assert_eq!(window.state().session().followed(), None);
    assert!(!is_shown(&window, "VLAN suivi"));
}

/// Un schéma vide, en lecture seule : la croix garde le clavier, et Échap ferme.
#[test]
fn sans_rien_a_toucher_la_croix_a_le_clavier() {
    let mut window = sized([900.0, 700.0], Sample::Siege);
    let mut ports = document(&window).devices().to_vec();
    for port in ports.iter_mut().flat_map(|device| &mut device.interfaces) {
        port.vlans = None;
    }
    let bare = Document::new("Sans VLAN", ports, document(&window).links().to_vec()).unwrap();
    put(&mut window, bare);
    window.state_mut().session_mut().freeze(true);
    settle(&mut window);
    open(&mut window);
    assert_eq!(focused(&window).as_deref(), Some("Fermer les VLAN du schéma"));
    assert!(!shown(&window, "pas déclarés"));
    key(&mut window, Key::Escape);
    settle(&mut window);
    assert!(is_open(&window));
}

fn many(window: &mut Window, count: u16) {
    let all = (0..count).map(|rank| {
        let color = COLORS[usize::from(rank) % COLORS.len()].0;
        (100 + rank, format!("Réseau {}", rank + 1), Some(color))
    });
    let next = declares(document(window), all);
    put(window, next);
}

#[test]
fn deux_cents_vlan_se_parcourent_et_se_cherchent() {
    for size in SIZES {
        let mut window = sized(size, Sample::Siege);
        many(&mut window, 200);
        open(&mut window);
        let drawn = rows(&window).len();
        assert!((3..40).contains(&drawn), "{size:?} {drawn} lignes dessinées");
        key(&mut window, Key::End);
        settle(&mut window);
        assert_eq!(focused(&window), Some(row(&window, 299)), "{size:?}");
        let last = find(&window, Role::ListBoxOption, &row(&window, 299))
            .unwrap()
            .rect();
        assert!(place(&window).contains_rect(last), "{size:?}");
        // Déplié tout en bas, il se voit en entier, ou du moins son début.
        key(&mut window, Key::Enter);
        settle(&mut window);
        let name = find(&window, Role::TextInput, &field(299)).unwrap().rect();
        assert!(place(&window).contains_rect(name), "{size:?}");
        key(&mut window, Key::Escape);
        // Par le numéro, puis par le nom, sans accent.
        for (text, wanted) in [("299", 299), ("reseau 42", 141)] {
            press(&mut window, Role::TextInput, "Chercher un numéro ou un nom");
            retype(&mut window, text);
            window.run();
            assert_eq!(rows(&window).len(), 1, "{size:?} {text}");
            key(&mut window, Key::ArrowDown);
            assert_eq!(focused(&window), Some(row(&window, wanted)), "{size:?}");
        }
        press(&mut window, Role::TextInput, "Chercher un numéro ou un nom");
        retype(&mut window, "introuvable");
        window.run();
        assert!(says(&window, "Aucun VLAN ne correspond."));
        key(&mut window, Key::Escape);
        assert!(rows(&window).len() > 2, "{size:?}");
        assert!(is_shown(&window, PANEL));
    }
}

/// La recherche ne cache pas ce que l'on vient de déclarer, et n'est là qu'à partir de treize.
#[test]
fn la_recherche_vient_avec_treize_vlan() {
    let mut window = sized([1280.0, 800.0], Sample::Siege);
    let carried = kyf_app::details::vlans(&declares(document(&window), []))
        .carried
        .len();
    let few = u16::try_from(12 - carried).unwrap();
    many(&mut window, few);
    open(&mut window);
    assert!(window.query_by_label("Chercher un numéro ou un nom").is_none());
    press(&mut window, Role::Button, ADD);
    letters(&mut window, "900");
    key(&mut window, Key::Enter);
    press(&mut window, Role::TextInput, "Chercher un numéro ou un nom");
    letters(&mut window, "réseau 1");
    press(&mut window, Role::Button, ADD);
    letters(&mut window, "901");
    key(&mut window, Key::Enter);
    settle(&mut window);
    assert_eq!(value(&window, "Chercher un numéro ou un nom"), "");
    assert!(find(&window, Role::ListBoxOption, &row(&window, 901)).is_some());
}

/// Rien ne dépasse du panneau, et tout s'atteint, à toutes les tailles.
#[test]
fn tout_tient_dans_le_panneau() {
    for size in [
        [470.0, 540.0],
        [480.0, 900.0],
        [620.0, 540.0],
        [900.0, 700.0],
        [1280.0, 800.0],
    ] {
        let mut window = panel(size);
        press(&mut window, Role::Button, ADD);
        letters(&mut window, "30");
        key(&mut window, Key::Enter);
        let place = place(&window).expand(1.0);
        for name in ["Numéro", "Nom"] {
            let own = find(&window, Role::TextInput, name).unwrap().rect();
            assert!(place.contains_rect(own), "{size:?} {name}");
        }
        press(&mut window, Role::RadioButton, "Gris");
        press(&mut window, Role::Button, NOW);
        key(&mut window, Key::Escape);
        unfold(&mut window, 20);
        press(&mut window, Role::RadioButton, "Gris");
        assert_eq!(vlan(&window, 20).1, Some(6), "{size:?}");
        press(&mut window, Role::Button, REMOVE);
        assert_eq!(vlans(&window).len(), 3, "{size:?}");
        for node in window.query_all_by_role(Role::Button) {
            let name = node.accesskit_node().label().unwrap_or_default();
            let bounds = node.accesskit_node().raw_bounds();
            if name.starts_with("Déclarer") && bounds.is_some() {
                assert!(place.contains_rect(node.rect()), "{size:?} {name}");
            }
        }
    }
}

/// Dans une petite fenêtre, la ligne qui reçoit le clavier se voit.
#[test]
fn la_ligne_qui_a_le_clavier_se_voit() {
    let leave: [Way; 2] = [
        ("Retirer", |window| press(window, Role::Button, REMOVE)),
        ("Échap", |window| {
            press(window, Role::RadioButton, "Gris");
            key(window, Key::Escape);
        }),
    ];
    for (way, leave) in leave {
        let mut window = panel([470.0, 540.0]);
        unfold(&mut window, 20);
        leave(&mut window);
        settle(&mut window);
        let wanted = if way == "Retirer" { 30 } else { 20 };
        let name = row(&window, wanted);
        assert_eq!(focused(&window).as_ref(), Some(&name), "{way}");
        let node = find(&window, Role::ListBoxOption, &name).unwrap();
        assert!(node.accesskit_node().raw_bounds().is_some(), "{way}");
        // Sous ce qui ne défile pas.
        let add = find(&window, Role::Button, ADD).unwrap().rect();
        let seen = egui::Rect::everything_below(add.bottom()).intersect(place(&window));
        assert!(
            seen.contains_rect(node.rect()) && node.rect().height() > 30.0,
            "{way}"
        );
    }
}

/// Un nom qui se tapait pour un VLAN que l'on retire ailleurs ne part pas en silence.
#[test]
fn un_nom_sans_vlan_se_dit_perdu() {
    let mut window = panel([1280.0, 800.0]);
    unfold(&mut window, 20);
    press(&mut window, Role::TextInput, &field(20));
    retype(&mut window, "Machines");
    let number = number(20);
    let command = kyf_app::Command::RemoveVlan { number };
    window.state_mut().session_mut().play(&command).unwrap();
    window.run();
    assert!(
        message(&window).contains("« Machines » n'a pas été gardé."),
        "{}",
        message(&window)
    );
}

#[cfg(windows)]
mod images {
    use super::*;
    use std::path::PathBuf;
    use std::sync::PoisonError;

    type Act = fn(&mut Window);

    fn bare(window: &mut Window) {
        let next = declares(document(window), []);
        put(window, next);
        open(window);
    }

    #[test]
    #[ignore = "ne contrôle rien : à lancer avec --ignored pour regarder les images"]
    fn ecrire_les_vlan() {
        let folder = std::env::var_os("KYFTOPO_CAPTURES").map(PathBuf::from).unwrap();
        let _turn = crate::images::TURN.lock().unwrap_or_else(PoisonError::into_inner);
        std::fs::create_dir_all(&folder).unwrap();
        let known: Act = |window| {
            with_known(window);
            open(window);
        };
        let scenes: [(&str, Act); 13] = [
            ("01-liste", known),
            ("02-deplie", |window| {
                with_known(window);
                open(window);
                unfold(window, 30);
            }),
            ("03-refus", |window| {
                with_known(window);
                open(window);
                press(window, Role::Button, ADD);
                letters(window, "30");
                press(window, Role::TextInput, "Nom");
                letters(window, "Voix");
                key(window, Key::Enter);
            }),
            ("04-rien-de-declare", bare),
            ("05-retire", |window| {
                with_known(window);
                open(window);
                unfold(window, 20);
                press(window, Role::Button, REMOVE);
            }),
            ("06-deux-cents", |window| {
                many(window, 200);
                open(window);
                unfold(window, 102);
            }),
            ("07-lecture-seule", |window| {
                with_known(window);
                window.state_mut().session_mut().freeze(true);
                open(window);
                unfold(window, 20);
            }),
            ("10-voir-ou-il-passe", |window| {
                with_known(window);
                open(window);
                unfold(window, 20);
                press(window, Role::Button, SEE);
                window.event(Event::PointerGone);
            }),
            ("11-menu-des-vues", |window| {
                with_known(window);
                super::super::follow::show(window);
                window.event(Event::PointerGone);
            }),
            ("12-menu-deux-cents", |window| {
                many(window, 200);
                super::super::follow::show(window);
                window.event(Event::PointerGone);
            }),
            ("13-sans-cable", |window| {
                with_known(window);
                open(window);
                unfold(window, 77);
            }),
            ("08-cable", |window| {
                with_known(window);
                cable(window, "SW-Etage1");
            }),
            ("09-port", |window| {
                with_known(window);
                click_on(window, "SW-Core");
                alt_enter(window);
                super::super::properties::tab(window, "Ports");
                settle(window);
                let header = window
                    .get_by_role_and_label(Role::CheckBox, "Tous les ports")
                    .rect();
                click(window, header.left_bottom() + vec2(60.0, 16.0), Modifiers::NONE);
                window.run();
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
                    settle(&mut window);
                    window.render().unwrap().save(folder.join(file)).unwrap();
                }
            }
        }
    }
}
