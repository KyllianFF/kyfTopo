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
fn pick(window: &mut Window, button: &str, line: &str) {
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
    assert!(place.height() >= 64.0, "{place:?}");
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
    assert!(field.rect().height() < 200.0, "{:?}", field.rect());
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

    const SCENES: [(&str, Act); 9] = [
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
            enter(window, "Fabricant");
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
