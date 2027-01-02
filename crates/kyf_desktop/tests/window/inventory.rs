//! Ce que l'on note d'un équipement : « Général », « Inventaire », plusieurs à la fois, et le statut sur le plan.

use super::add::letters;
use super::modify::{click, focused, names_chosen};
use super::ports::{click_on, id, key};
use super::properties::{
    DRAWER, alt_enter, calm, device, enter, retype, said, show, sized, tab, title, undo, value, wide,
};
use super::*;
use kyf_app::Command;
use kyf_app::details::{Detail, DeviceText, text_of};
use kyf_app::model::{DeviceDetails, Status};

const SERIAL: &str = "Numéro de série";
const LIST: &str = "Valeurs déjà écrites";

fn note(window: &mut Window, names: &[&str], detail: Detail) {
    let objects = names.iter().map(|name| id(window, name)).collect();
    let command = Command::SetDetail { objects, detail };
    window.state_mut().session_mut().play(&command).unwrap();
    settle(window);
}

fn write(window: &mut Window, names: &[&str], text: DeviceText, value: &str) {
    note(window, names, Detail::Text(text, value.to_owned()));
}

fn details(window: &Window, name: &str) -> DeviceDetails {
    device(window, name)
        .details
        .as_deref()
        .cloned()
        .unwrap_or_default()
}

fn text(window: &Window, name: &str, text: DeviceText) -> String {
    text_of(&device(window, name), text)
}

/// Le tiroir peut couvrir cet équipement : il est choisi sans clic.
fn inventory(window: &mut Window, name: &str) {
    together(window, &[name]);
    tab(window, "Inventaire");
    assert!(title(window).contains(name));
}

fn together(window: &mut Window, names: &[&str]) {
    let all: Vec<ObjectId> = names.iter().map(|name| id(window, name)).collect();
    window.state_mut().session_mut().select_only(all);
    window.run();
    alt_enter(window);
}

/// Ouvre la liste de ce choix, et en prend une ligne.
#[track_caller]
pub(crate) fn pick(window: &mut Window, button: &str, line: &str) {
    // Il a pu défiler hors de la vue : le clavier l'y ramène.
    window.get_by_role_and_label(Role::Button, button).focus();
    window.run();
    settle(window);
    window.get_by_role_and_label(Role::Button, button).click();
    window.run();
    window.get_by_role_and_label(Role::MenuItemRadio, line).click();
    window.run();
    settle(window);
}

/// Combien de pas s'annulent.
fn steps(window: &mut Window) -> usize {
    let mut count = 0;
    while window.state().session().can_undo() {
        undo(window);
        count += 1;
    }
    count
}

#[track_caller]
fn whole(window: &Window, label: &str) -> egui::Rect {
    window.get_by_label(label).rect()
}

#[test]
fn la_description_garde_ses_lignes_et_s_ecrit_d_un_pas() {
    let mut window = wide();
    show(&mut window, "SW-Core");
    let field = window.get_by_role_and_label(Role::MultilineTextInput, "Description");
    let place = field.rect();
    // Deux lignes au moins (planche 2T).
    assert!(place.height() >= 48.0, "{place:?}");
    click(&mut window, place.center(), Modifiers::NONE);
    window.run();
    letters(&mut window, "Un");
    key(&mut window, Key::Enter);
    letters(&mut window, "Deux");
    assert!(
        details(&window, "SW-Core").description.is_empty(),
        "rien avant de la quitter"
    );
    window.event(Event::Paste("\u{202e}Trois\r\nQuatre".to_owned()));
    window.run();
    key(&mut window, Key::Tab);
    assert_eq!(details(&window, "SW-Core").description, "Un\nDeuxTrois\nQuatre");
    assert_eq!(steps(&mut window), 1);

    // Très longue, elle défile dans son champ : la suite reste sous la main.
    let long = vec!["Une ligne."; 300].join("\n");
    write(&mut window, &["SW-Core"], DeviceText::Description, &long);
    let field = window.get_by_role_and_label(Role::MultilineTextInput, "Description");
    assert!(
        (150.0..=160.0).contains(&field.rect().height()),
        "{:?}",
        field.rect()
    );
    let drawer = area(&window, DRAWER);
    assert!(drawer.contains_rect(whole(&window, "Statut : En service")));
}

#[test]
fn le_statut_et_la_criticite_se_choisissent_et_s_annulent() {
    let mut window = wide();
    show(&mut window, "SW-Core");
    pick(&mut window, "Statut : En service", "En maintenance");
    assert_eq!(details(&window, "SW-Core").status, Status::Maintenance);
    pick(&mut window, "Criticité : Non précisée", "Critique");
    assert!(window.query_by_label("Criticité : Critique").is_some());
    // Le même choix une seconde fois n'est pas un pas.
    pick(&mut window, "Statut : En maintenance", "En maintenance");
    assert_eq!(steps(&mut window), 2);
    assert!(device(&window, "SW-Core").details.is_none());

    // Au clavier aussi.
    enter(&mut window, "Nom");
    for _ in 0..2 {
        key(&mut window, Key::Tab);
    }
    assert_eq!(focused(&window).as_deref(), Some("Statut : En service"));
    for own in [Key::Enter, Key::ArrowDown, Key::ArrowDown, Key::Enter] {
        key(&mut window, own);
    }
    settle(&mut window);
    assert_eq!(details(&window, "SW-Core").status, Status::Planned);
}

#[test]
fn un_champ_quitte_s_ecrit_sur_l_equipement_ou_il_a_commence() {
    let mut window = wide();
    for (leave, name) in [(0, "SW-Etage1"), (1, "SW-Etage2"), (2, "PC-101"), (3, "PC-201")] {
        let before = window.state().session().document().clone();
        inventory(&mut window, name);
        enter(&mut window, SERIAL);
        letters(&mut window, "ZX81-7");
        match leave {
            0 => click_on(&mut window, "SW-Core"),
            1 => tab(&mut window, "Général"),
            2 => {
                window.get_by_label("Fermer les propriétés").click();
                window.run();
            }
            _ => key(&mut window, Key::Tab),
        }
        settle(&mut window);
        assert_eq!(text(&window, name, DeviceText::Serial), "ZX81-7", "{name}");
        let written = window.state().session().document().devices().iter();
        let count = written.filter(|device| !text_of(device, DeviceText::Serial).is_empty());
        assert_eq!(count.count(), 1);
        undo(&mut window);
        assert_eq!(*window.state().session().document(), before);
    }
}

#[test]
fn echap_rend_l_ancienne_valeur() {
    let mut window = wide();
    write(&mut window, &["SW-Core"], DeviceText::Serial, "AB-1");
    inventory(&mut window, "SW-Core");
    enter(&mut window, SERIAL);
    retype(&mut window, "AB-2");
    key(&mut window, Key::Escape);
    assert_eq!(value(&window, SERIAL), "AB-1");
    assert!(is_shown(&window, DRAWER));
    key(&mut window, Key::Tab);
    assert_eq!(text(&window, "SW-Core", DeviceText::Serial), "AB-1");
}

/// Ce qui est déjà écrit se propose, et se prend aux flèches ou d'un clic, d'un seul pas.
#[test]
fn les_valeurs_deja_ecrites_se_proposent() {
    let mut window = wide();
    write(
        &mut window,
        &["SW-Etage1", "SW-Etage2"],
        DeviceText::Vendor,
        "Cisco",
    );
    write(&mut window, &["PC-101"], DeviceText::Vendor, "Citrix");
    let before = window.state().session().document().clone();
    inventory(&mut window, "SW-Core");
    enter(&mut window, "Fabricant");
    assert!(!is_shown(&window, LIST), "rien tant que l'on ne demande rien");
    letters(&mut window, "ci");
    window.run();
    assert!(is_shown(&window, LIST));
    let line = window.get_by_role_and_label(Role::ListBoxOption, "Cisco, 2 fois");
    let (place, field) = (line.rect(), whole(&window, "Fabricant"));
    assert!(place.top() >= field.bottom(), "{place:?} {field:?}");
    // Entrée n'écrit que ce qui se lit dans le champ : rien ne s'y choisit tout seul.
    key(&mut window, Key::ArrowDown);
    assert_eq!(value(&window, "Fabricant"), "Cisco");
    key(&mut window, Key::ArrowDown);
    assert_eq!(value(&window, "Fabricant"), "Citrix");
    key(&mut window, Key::ArrowDown);
    assert_eq!(value(&window, "Fabricant"), "ci");
    key(&mut window, Key::ArrowDown);
    key(&mut window, Key::Enter);
    window.run();
    assert_eq!(text(&window, "SW-Core", DeviceText::Vendor), "Cisco");
    assert!(!is_shown(&window, LIST));
    undo(&mut window);
    assert_eq!(*window.state().session().document(), before);

    enter(&mut window, "Fabricant");
    letters(&mut window, "ci");
    window.run();
    let line = window.get_by_role_and_label(Role::ListBoxOption, "Citrix, 1 fois");
    let at = line.rect().center();
    click(&mut window, at, Modifiers::NONE);
    window.run();
    assert_eq!(text(&window, "SW-Core", DeviceText::Vendor), "Citrix");
    assert_eq!(focused(&window).as_deref(), Some("Fabricant"));
    undo(&mut window);
    assert_eq!(*window.state().session().document(), before, "un seul pas");

    // Échap referme la liste avant de rendre l'ancienne valeur.
    enter(&mut window, "Fabricant");
    letters(&mut window, "ci");
    window.run();
    key(&mut window, Key::Escape);
    assert_eq!(value(&window, "Fabricant"), "ci");
    assert!(!is_shown(&window, LIST));
    key(&mut window, Key::Escape);
    assert_eq!(value(&window, "Fabricant"), "");
    assert!(is_shown(&window, DRAWER));
}

/// Une date impossible reste dans son champ, avec sa raison : les deux se voient, même dans la plus petite fenêtre.
#[test]
fn une_date_impossible_est_refusee_a_sa_place() {
    for size in [[470.0, 540.0], [1280.0, 800.0]] {
        let mut window = sized(size, Sample::Siege);
        click_on(&mut window, "SW-Core");
        alt_enter(&mut window);
        tab(&mut window, "Inventaire");
        let field = window.get_by_role_and_label(Role::TextInput, "Fin de garantie");
        field.focus();
        window.run();
        letters(&mut window, "31/02/2027");
        key(&mut window, Key::Enter);
        settle(&mut window);
        let why = "Le 31/02/2027 n'existe pas.";
        assert_eq!(said(&window, "Fin de garantie"), why);
        let drawer = area(&window, DRAWER);
        let sentence = window.query_all_by_label(why).map(|node| node.rect());
        let seen = sentence.filter(|place| drawer.contains_rect(*place) && place.height() > 10.0);
        assert_eq!(seen.count(), 1, "{size:?}");
        assert!(
            drawer.contains_rect(whole(&window, "Fin de garantie")),
            "{size:?}"
        );
        assert!(!window.state().session().can_undo());
        retype(&mut window, "28/2/2027");
        key(&mut window, Key::Enter);
        assert_eq!(value(&window, "Fin de garantie"), "28/02/2027");
        assert_eq!(text(&window, "SW-Core", DeviceText::Warranty), "28/02/2027");
    }
}

#[test]
fn ce_qui_etonne_se_dit_et_s_ecrit_quand_meme() {
    let mut window = wide();
    write(&mut window, &["SW-Etage1", "SW-Core"], DeviceText::Serial, "AB-1");
    write(&mut window, &["SW-Core"], DeviceText::Warranty, "31/12/2020");
    inventory(&mut window, "SW-Core");
    assert_eq!(said(&window, SERIAL), "Aussi sur SW-Etage1.");
    assert!(said(&window, "Fin de garantie").starts_with("Terminée depuis "));
    window
        .get_by_role_and_label(Role::Link, "Aussi sur SW-Etage1.")
        .click();
    window.run();
    settle(&mut window);
    assert_eq!(names_chosen(&window), ["SW-Etage1"]);
    assert_eq!(said(&window, SERIAL), "Aussi sur SW-Core.");
}

/// Plusieurs à la fois : d'un seul pas, et ce qui diffère ne s'efface que si l'on écrit.
#[test]
fn plusieurs_equipements_se_reglent_ensemble() {
    let names = ["SW-Core", "SW-Etage1", "SW-Etage2"];
    for size in [[470.0, 540.0], [1280.0, 800.0]] {
        let mut window = sized(size, Sample::Siege);
        write(&mut window, &names, DeviceText::Vendor, "Cisco");
        write(&mut window, &["SW-Core"], DeviceText::Room, "Local A");
        write(&mut window, &["SW-Etage1"], DeviceText::Room, "Local B");
        note(&mut window, &["SW-Core"], Detail::Status(Status::Down));
        let before = window.state().session().document().clone();
        together(&mut window, &names);
        assert!(title(&window).starts_with("3 équipements"), "{}", title(&window));
        assert!(
            window
                .query_by_label("Ce qui s'écrit ici vaut pour les 3.")
                .is_some()
        );
        assert!(
            window
                .query_by_label("Salle : Local A, Local B ; vide pour 1.")
                .is_some()
        );
        assert!(window.query_by_label("Nom").is_none());
        let drawer = area(&window, DRAWER);
        assert!(drawer.height() > 150.0, "{size:?} {drawer:?}");
        assert_eq!(focused(&window).as_deref(), Some("Statut : Différents"));
        assert_eq!(value(&window, "Fabricant"), "Cisco");

        // Passer par un champ où ils diffèrent n'écrit rien.
        window.get_by_role_and_label(Role::TextInput, "Salle").focus();
        window.run();
        key(&mut window, Key::Tab);
        assert_eq!(*window.state().session().document(), before);

        pick(&mut window, "Statut : Différents", "Prévu");
        for name in names {
            assert_eq!(details(&window, name).status, Status::Planned);
        }
        undo(&mut window);
        assert_eq!(*window.state().session().document(), before);

        window.get_by_role_and_label(Role::TextInput, "Salle").focus();
        window.run();
        letters(&mut window, "Local C");
        key(&mut window, Key::Tab);
        for name in names {
            assert_eq!(text(&window, name, DeviceText::Room), "Local C");
        }
        undo(&mut window);
        assert_eq!(*window.state().session().document(), before);
    }
}

/// Sur une page : tout ce qu'elle a de choisi se règle ensemble, même ce qui est aussi sur une autre, et la page reste la même.
#[test]
fn plusieurs_equipements_d_une_page_se_reglent_ensemble() {
    let mut window = super::files::presenting::paged([1280.0, 800.0]);
    window.state_mut().session_mut().go_to_page(1);
    settle(&mut window);
    let before = window.state().session().document().clone();
    // Ctrl+A ne prend que cette page.
    let all = window.state().session().sheet().devices().len();
    window.state_mut().session_mut().select_all();
    assert_eq!(names_chosen(&window).len(), all);
    together(&mut window, &["SW-Core", "SW-Etage1"]);
    assert!(title(&window).starts_with("2 équipements"), "{}", title(&window));
    pick(&mut window, "Statut : En service", "Hors service");
    assert_eq!(window.state().session().page(), 1);
    for (page, marked) in [(1, 2), (0, 1)] {
        window.state_mut().session_mut().go_to_page(page);
        settle(&mut window);
        let sheet = window.state().session().sheet();
        let down = sheet.devices().iter();
        let down = down.filter(|own| own.details.as_ref().is_some_and(|own| own.status == Status::Down));
        assert_eq!(down.count(), marked);
    }
    undo(&mut window);
    assert_eq!(*window.state().session().document(), before);
    assert_eq!(window.state().session().page(), 1);
}

/// Le choix change pendant que l'on tape : cela s'écrit sur ceux d'avant, jamais sur le nouveau.
#[test]
fn un_choix_qui_change_n_emmene_pas_la_saisie() {
    let mut window = wide();
    together(&mut window, &["SW-Core", "SW-Etage1"]);
    window.get_by_role_and_label(Role::TextInput, "Site").focus();
    window.run();
    letters(&mut window, "Atelier nord");
    let all: Vec<ObjectId> = ["SW-Core", "SW-Etage1", "SW-Etage2"]
        .map(|name| id(&window, name))
        .to_vec();
    window.state_mut().session_mut().select_only(all);
    window.run();
    settle(&mut window);
    let site = |window: &Window, name: &str| text(window, name, DeviceText::Site);
    assert_eq!(site(&window, "SW-Core"), "Atelier nord");
    assert_eq!(site(&window, "SW-Etage1"), "Atelier nord");
    assert_eq!(site(&window, "SW-Etage2"), "");
    assert_eq!(steps(&mut window), 1);
}

#[test]
fn en_lecture_seule_tout_se_lit_et_rien_ne_change() {
    let mut window = wide();
    write(
        &mut window,
        &["SW-Core", "SW-Etage1"],
        DeviceText::Site,
        "Atelier nord",
    );
    write(&mut window, &["SW-Core"], DeviceText::Serial, "AB-1");
    note(&mut window, &["SW-Core"], Detail::Status(Status::Maintenance));
    let before = window.state().session().document().clone();
    window.state_mut().session_mut().freeze(true);
    show(&mut window, "SW-Core");
    assert_eq!(value(&window, "Statut"), "En maintenance");
    tab(&mut window, "Inventaire");
    enter(&mut window, SERIAL);
    letters(&mut window, "X");
    window.key_press_modifiers(Modifiers::COMMAND, Key::A);
    window.run();
    window.event(Event::Copy);
    window.step();
    let copied = window.output().platform_output.commands.iter();
    let copied =
        copied.filter(|command| matches!(command, egui::OutputCommand::CopyText(text) if text == "AB-1"));
    assert_eq!(copied.count(), 1);
    together(&mut window, &["SW-Core", "SW-Etage1"]);
    assert_eq!(value(&window, "Site"), "Atelier nord");
    assert!(
        window
            .query_by_label("Ce qui s'écrit ici vaut pour les 2.")
            .is_none()
    );
    assert_eq!(*window.state().session().document(), before);
}

#[test]
fn la_legende_dit_les_statuts_du_plan() {
    let mut window = wide();
    window.state_mut().session_mut().select(None);
    note(&mut window, &["PC-101"], Detail::Status(Status::Planned));
    note(&mut window, &["PC-201"], Detail::Status(Status::Down));
    window.get_by_label("Affichage").click();
    window.run();
    window.get_by_label("Légende").click();
    window.run();
    settle(&mut window);
    assert!(window.query_by_label("Prévu").is_some());
    assert!(window.query_by_label("Hors service").is_some());
    assert!(window.query_by_label("En maintenance").is_none());
    assert!(window.query_by_label("En service").is_none());
    calm(&mut window);
}

/// Taper, puis « Vider pour les 2 » : la frappe n'a servi à rien, un seul Ctrl+Z rend tout.
#[test]
fn vider_abandonne_ce_que_l_on_tapait() {
    let mut window = wide();
    write(&mut window, &["SW-Core"], DeviceText::Room, "Local A");
    write(&mut window, &["SW-Etage1"], DeviceText::Room, "Local B");
    let before = window.state().session().document().clone();
    together(&mut window, &["SW-Core", "SW-Etage1"]);
    enter(&mut window, "Salle");
    letters(&mut window, "Local C");
    let place = whole(&window, "Vider pour les 2 : Salle").center();
    for pressed in [true, false] {
        window.event(Event::PointerMoved(place));
        window.event(Event::PointerButton {
            pos: place,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
        window.run();
    }
    settle(&mut window);
    for name in ["SW-Core", "SW-Etage1"] {
        assert_eq!(text(&window, name, DeviceText::Room), "", "{name}");
    }
    assert_eq!(focused(&window).as_deref(), Some("Salle"));
    assert_eq!(value(&window, "Salle"), "");
    undo(&mut window);
    assert_eq!(*window.state().session().document(), before, "un seul pas");
}

/// Tout ce qui se note en texte.
const TEXTS: [DeviceText; 10] = [
    DeviceText::Description,
    DeviceText::Vendor,
    DeviceText::Model,
    DeviceText::Serial,
    DeviceText::AssetTag,
    DeviceText::Site,
    DeviceText::Room,
    DeviceText::Rack,
    DeviceText::RackUnit,
    DeviceText::Warranty,
];

/// Les champs de texte du tiroir, dans l'ordre.
fn fields(window: &Window) -> Vec<String> {
    let nodes = window.root().children_recursive();
    let all = nodes.filter(|node| {
        let role = node.accesskit_node().role();
        matches!(role, Role::TextInput | Role::MultilineTextInput)
    });
    // Sans la recherche de l'en-tête, qui n'est pas du tiroir.
    let all = all.filter_map(|node| node.accesskit_node().label());
    all.filter(|label| label != SEARCH).collect()
}

fn into(window: &mut Window, label: &str) {
    let node = window.query_all_by_label(label).find(|node| {
        let role = node.accesskit_node().role();
        matches!(role, Role::TextInput | Role::MultilineTextInput)
    });
    node.unwrap().focus();
    window.run();
}

/// À plusieurs, un champ laissé vide ou fait d'espaces n'efface rien : ni quand les valeurs diffèrent, ni quand elles sont les mêmes.
#[test]
fn a_plusieurs_un_champ_laisse_vide_n_efface_rien() {
    let names = ["SW-Core", "SW-Etage1", "SW-Etage2"];
    let mut window = wide();
    for text in TEXTS {
        let value = |end: &str| match text {
            DeviceText::Warranty => format!("12/03/203{end}"),
            _ => format!("Essai {end}"),
        };
        write(&mut window, &names, text, &value("1"));
    }
    for is_mixed in [false, true] {
        if is_mixed {
            for text in TEXTS {
                let value = if text == DeviceText::Warranty {
                    "13/03/2032"
                } else {
                    "Autre"
                };
                write(&mut window, &["SW-Core"], text, value);
            }
        }
        let before = window.state().session().document().clone();
        together(&mut window, &names);
        let fields = fields(&window);
        assert_eq!(fields, ["Fabricant", "Site", "Salle", "Baie"]);
        for field in &fields {
            for blank in ["", " ", "\u{a0} "] {
                for leave in [Key::Tab, Key::Enter, Key::F6] {
                    into(&mut window, field);
                    retype(&mut window, "x");
                    key(&mut window, Key::Backspace);
                    letters(&mut window, blank);
                    if leave == Key::F6 {
                        // Un autre choix la quitte aussi.
                        together(&mut window, &["PC-101", "PC-201"]);
                        together(&mut window, &names);
                    } else {
                        key(&mut window, leave);
                        key(&mut window, Key::Tab);
                    }
                    settle(&mut window);
                    let now = window.state().session().document();
                    assert!(
                        *now == before,
                        "{field} {blank:?} {leave:?}, différents : {is_mixed}"
                    );
                }
            }
        }
    }
}

/// Effacer pour tous se demande : un bouton à côté du libellé, d'un seul pas, au clavier aussi.
#[test]
fn vider_pour_tous_se_demande() {
    let names = ["SW-Core", "SW-Etage1", "SW-Etage2"];
    for size in [[470.0, 540.0], [1280.0, 800.0]] {
        let mut window = sized(size, Sample::Siege);
        write(&mut window, &names, DeviceText::Vendor, "Cisco");
        write(&mut window, &["SW-Core"], DeviceText::Room, "Local A");
        let before = window.state().session().document().clone();
        together(&mut window, &names);
        let empty = |window: &Window, field: &str| {
            let name = format!("Vider pour les 3 : {field}");
            window.query_by_role_and_label(Role::Button, &name).is_some()
        };
        assert!(empty(&window, "Fabricant") && empty(&window, "Salle"));
        assert!(!empty(&window, "Site"), "rien à y effacer");
        for (field, text) in [("Fabricant", DeviceText::Vendor), ("Salle", DeviceText::Room)] {
            let name = format!("Vider pour les 3 : {field}");
            window.get_by_role_and_label(Role::Button, &name).focus();
            window.run();
            key(&mut window, Key::Space);
            settle(&mut window);
            for name in names {
                assert_eq!(self::text(&window, name, text), "", "{name} {field}");
            }
            assert!(!empty(&window, field));
            assert_eq!(focused(&window).as_deref(), Some(field), "le clavier va au champ");
            undo(&mut window);
            assert_eq!(*window.state().session().document(), before, "un seul pas");
            settle(&mut window);
        }
        // Un seul équipement : son champ se vide en le vidant.
        inventory(&mut window, "SW-Core");
        let all = window.query_all_by_role(Role::Button);
        let all: Vec<String> = all.filter_map(|node| node.accesskit_node().label()).collect();
        assert!(!all.iter().any(|name| name.starts_with("Vider pour")));
        // Et en lecture seule, rien ne se vide.
        window.state_mut().session_mut().freeze(true);
        together(&mut window, &names);
        assert!(!empty(&window, "Fabricant"));
    }
}

fn names_shown(window: &Window) -> Vec<String> {
    let all = window.root().children_recursive();
    all.filter_map(|node| node.accesskit_node().label()).collect()
}

/// Des ports restés choisis ne cachent rien dans un autre onglet : le clavier y mène aussi à la vue.
#[test]
fn des_ports_choisis_ne_genent_pas_les_autres_onglets() {
    let mut window = sized([470.0, 540.0], Sample::Siege);
    together(&mut window, &["SW-Core"]);
    tab(&mut window, "Ports");
    super::port_list::check(&mut window, "1/28");
    tab(&mut window, "Inventaire");
    for field in ["Fin de garantie", "Fabricant", "Baie"] {
        into(&mut window, field);
        settle(&mut window);
        let place = window.get_by_role_and_label(Role::TextInput, field).rect();
        let drawer = area(&window, DRAWER);
        assert!(
            drawer.with_min_y(drawer.top() + 90.0).contains_rect(place),
            "{field} {place:?}"
        );
    }
}

/// Dans la plus petite fenêtre, ce qui prend le clavier vient à la vue : tous les onglets, plusieurs équipements, un câble.
#[test]
fn ce_qui_prend_le_clavier_se_voit() {
    type Open = fn(&mut Window);
    let open: [(&str, Open); 6] = [
        ("Général", |window| together(window, &["SW-Core"])),
        ("Ports", |window| {
            together(window, &["SW-Core"]);
            tab(window, "Ports");
        }),
        ("Réseau", |window| {
            together(window, &["SW-Core"]);
            tab(window, "Réseau");
        }),
        ("Inventaire", |window| inventory(window, "SW-Core")),
        ("plusieurs", |window| together(window, &["SW-Core", "SW-Etage1"])),
        ("câble", |window| super::cable::cable(window, "SW-Etage1")),
    ];
    let mut wrong = Vec::new();
    for (name, open) in open {
        for mods in [Modifiers::NONE, Modifiers::SHIFT] {
            let mut window = sized([470.0, 540.0], Sample::Siege);
            // Ce qui se trouve déjà dans la fenêtre n'est pas dans le tiroir.
            let around: Vec<String> = names_shown(&window);
            open(&mut window);
            let mut seen = 0;
            for _ in 0..40 {
                window.key_press_modifiers(mods, Key::Tab);
                window.run();
                settle(&mut window);
                let drawer = area(&window, DRAWER);
                let mut nodes = window.root().children_recursive();
                let Some(node) = nodes.find(|node| node.accesskit_node().is_focused()) else {
                    break;
                };
                let own = node.accesskit_node();
                let label = own.label().unwrap_or_default();
                let is_around = ["Câble entre ", "SW-Core, ", "SW-Etage1, ", "Revue, "].iter();
                if around.contains(&label) || is_around.clone().any(|start| label.starts_with(start)) {
                    continue;
                }
                // Entièrement hors de la vue, il n'a même plus de place.
                if own.raw_bounds().is_none() {
                    wrong.push(format!("{name} {mods:?} {label} : nulle part"));
                    continue;
                }
                let place = node.rect();
                seen += 1;
                let whole = place.height() > drawer.height() - 100.0;
                // Sous l'en-tête qui reste en haut, il ne se voit pas non plus.
                let tabs = window.query_all_by_role(Role::Tab).map(|tab| tab.rect());
                let tabs = tabs
                    .filter(|tab| drawer.contains_rect(*tab))
                    .map(|tab| tab.bottom());
                let top = tabs.fold(drawer.top(), f32::max);
                let is_head = own.role() == Role::Tab
                    || [
                        "Fermer les propriétés",
                        "Actions sur l'équipement",
                        "Changer le nom",
                    ]
                    .contains(&&*label)
                    || label.starts_with("Copier 10.");
                let is_hidden = !is_head && place.top() < top - 0.5;
                if !whole && (!drawer.contains_rect(place) || is_hidden) {
                    wrong.push(format!("{name} {mods:?} {label} {place:?}"));
                }
            }
            assert!(seen > 3, "{name}");
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Windows seulement, comme les autres images : le rendu y est logiciel.
#[cfg(windows)]
mod images {
    use super::*;
    use kyf_app::details::Detail::Criticality;
    use kyf_app::model::Criticality::{Important, Normal};
    use std::path::PathBuf;
    use std::sync::PoisonError;

    type Act = fn(&mut Window);

    const TWO: [&str; 2] = ["SW-Etage1", "SW-Etage2"];
    const THREE: [&str; 3] = ["SW-Core", "SW-Etage1", "SW-Etage2"];

    /// Un inventaire inventé, et un équipement de chaque statut.
    fn fill(window: &mut Window) {
        write(window, &THREE, DeviceText::Vendor, "Cisco");
        write(window, &["PC-101", "PC-201"], DeviceText::Vendor, "Citrix");
        write(window, &THREE, DeviceText::Site, "Atelier nord");
        write(window, &["SW-Core"], DeviceText::Room, "Local serveurs");
        write(window, &["SW-Etage1"], DeviceText::Room, "Local du 1er");
        write(window, &["SW-Etage2"], DeviceText::Room, "Local du 2e");
        write(window, &["SW-Etage2"], DeviceText::Model, "C9200L-24P");
        write(window, &["SW-Etage2"], DeviceText::Serial, "FCW0000X1YZ");
        write(window, &["SW-Etage2"], DeviceText::AssetTag, "RES-00218");
        write(window, &["SW-Etage2"], DeviceText::Rack, "B2");
        write(window, &["SW-Etage2"], DeviceText::RackUnit, "U18");
        write(window, &["SW-Etage2"], DeviceText::Warranty, "30/09/2031");
        let text = "Ventilateur bruyant depuis mars. Remplacement demandé.\nLe second switch de la baie prend le relais.";
        write(window, &["SW-Etage2"], DeviceText::Description, text);
        note(window, &THREE, Criticality(Some(Important)));
        note(window, &["PC-101"], Criticality(Some(Normal)));
        for (name, status) in [
            ("SW-Etage2", Status::Maintenance),
            ("Borne-Etage1", Status::Planned),
            ("Tel-201", Status::Down),
        ] {
            note(window, &[name], Detail::Status(status));
        }
    }

    fn doubts(window: &mut Window) {
        write(window, &TWO, DeviceText::Serial, "FCW0000X1YZ");
        write(window, &["SW-Etage2"], DeviceText::Warranty, "30/09/2020");
        inventory(window, "SW-Etage2");
    }

    fn far(window: &mut Window) {
        window.state_mut().session_mut().select(None);
        crate::legend::open_legend(window);
        if window.ctx.content_rect().width() < 620.0 {
            crate::legend::title(window);
        }
        let (size, session) = (window.ctx.content_rect(), window.state_mut().session_mut());
        let middle = Point::new(f64::from(size.center().x), f64::from(size.center().y));
        session.zoom_to(0.5, middle);
    }

    /// « Réseau », avec une passerelle qui étonne.
    fn network(window: &mut Window, name: &str) {
        write(window, &[name], DeviceText::Gateway, "192.0.2.1");
        write(window, &[name], DeviceText::Dns, "10.0.20.10, 10.0.20.11");
        together(window, &[name]);
        tab(window, "Réseau");
        settle(window);
    }

    /// Donner un VLAN à deux ports.
    fn grant(window: &mut Window) {
        network(window, "SW-Core");
        let add = window.get_by_role_and_label(Role::Button, "Ajouter un VLAN à des ports");
        add.click_accesskit();
        window.run();
        settle(window);
        pick(window, "VLAN : Choisir…", "99 Gestion");
        window.event(Event::Text("1/21-1/24".to_owned()));
        window.run();
        window
            .get_by_role_and_label(Role::RadioButton, "Tagué")
            .click_accesskit();
        window.run();
    }

    const SCENES: [(&str, Act); 19] = [
        ("1-general", |window| together(window, &["SW-Etage2"])),
        ("2-statut", |window| {
            together(window, &["SW-Etage1"]);
            window
                .get_by_role_and_label(Role::Button, "Statut : En service")
                .click();
            window.run();
        }),
        ("3-inventaire", |window| inventory(window, "SW-Etage2")),
        ("4-propose", |window| {
            inventory(window, "SW-Serveurs");
            into(window, "Fabricant");
            letters(window, "ci");
            key(window, Key::ArrowDown);
        }),
        ("5-a-verifier", doubts),
        ("6-plusieurs", |window| together(window, &THREE)),
        ("7-lecture-seule", |window| {
            window.state_mut().session_mut().freeze(true);
            together(window, &["SW-Etage2"]);
        }),
        ("8-date-refusee", |window| {
            inventory(window, "SW-Etage2");
            window
                .get_by_role_and_label(Role::TextInput, "Fin de garantie")
                .focus();
            window.run();
            retype(window, "31/02/2031");
            key(window, Key::Enter);
        }),
        ("9-legende-de-loin", far),
        ("a-plusieurs-salle", |window| {
            together(window, &THREE);
            into(window, "Salle");
        }),
        ("b-vider-au-clavier", |window| {
            together(window, &THREE);
            let button = "Vider pour les 3 : Salle";
            window.get_by_role_and_label(Role::Button, button).focus();
            window.run();
        }),
        ("c-garantie-au-clavier", |window| {
            inventory(window, "SW-Etage2");
            into(window, "Fin de garantie");
        }),
        ("d-cables", |window| together(window, &["SW-Core"])),
        ("e-peu-de-cables", |window| together(window, &["PC-101"])),
        ("f-reseau", |window| network(window, "SW-Core")),
        ("g-reseau-etage", |window| network(window, "SW-Etage2")),
        ("h-donner-un-vlan", grant),
        ("i-reseau-lecture", |window| {
            window.state_mut().session_mut().freeze(true);
            together(window, &["SW-Etage2"]);
            tab(window, "Réseau");
        }),
        ("j-notes", |window| {
            let text = "Console à gauche de la baie.
Deux ventilateurs à changer au printemps.";
            write(window, &["SW-Etage2"], DeviceText::Notes, text);
            inventory(window, "SW-Etage2");
            into(window, "Notes techniques");
        }),
    ];

    /// Le tiroir se dessine dans la plus petite fenêtre. Si `KYFTOPO_CAPTURES` nomme un dossier, toutes les scènes s'y écrivent, à quatre
    /// tailles et dans les trois thèmes ; `KYFTOPO_SCENE` en garde quelques-unes.
    #[test]
    fn l_inventaire_se_dessine() {
        let _turn = crate::images::TURN.lock().unwrap_or_else(PoisonError::into_inner);
        let folder = std::env::var_os("KYFTOPO_CAPTURES").map(PathBuf::from);
        let only = std::env::var("KYFTOPO_SCENE").unwrap_or_default();
        let sizes = [[470.0, 540.0], [900.0, 700.0], [1280.0, 800.0], [3440.0, 1440.0]];
        for (theme, tone) in [
            (Theme::Light, "clair"),
            (Theme::Dark, "fonce"),
            (Theme::Dark, "contraste"),
        ] {
            for size in sizes {
                for (name, act) in SCENES {
                    let file = format!("{name}-{tone}-{}x{}.png", size[0], size[1]);
                    let is_wanted = match &folder {
                        Some(_) => only.split(',').all(|part| file.contains(part)),
                        None => file == "3-inventaire-clair-470x540.png",
                    };
                    if !is_wanted {
                        continue;
                    }
                    let app = App::with(Sample::Siege, "Carte d'essai".to_owned());
                    let mut window = fresh(builder(theme, size, 1.0).wgpu(), app);
                    window.state_mut().draw_window(true);
                    if tone == "contraste" {
                        theme::set_contrast(&window.ctx, true);
                    }
                    settle(&mut window);
                    fill(&mut window);
                    act(&mut window);
                    settle(&mut window);
                    let image = window.render().unwrap();
                    let ground = theme::background(&window.ctx).to_array();
                    assert!(image.pixels().filter(|pixel| pixel.0 != ground).count() > 5_000);
                    if let Some(folder) = &folder {
                        std::fs::create_dir_all(folder).unwrap();
                        image.save(folder.join(file)).unwrap();
                    }
                }
            }
        }
    }
}
