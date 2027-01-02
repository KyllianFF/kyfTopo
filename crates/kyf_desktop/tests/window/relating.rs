//! Les relations à la souris et au clavier (planche 2Q) : les prendre, les régler, les retrouver.

use super::add::{letters, message};
use super::display::{bar_button, press, show};
use super::modify::{at, click, focused};
use super::relations::{id, many, mixed, pages, put, put_at, with, words};
use super::*;
use kyf_app::model::{RelationKind, Status};
use kyf_app::session::relations::Relations;

const NAME: &str = "Relation";
const MORE: &str = "Autres commandes du plan";
const CHOSEN: &str = "Relation choisie";
const PANEL: &str = "Relations du schéma";
/// Ce qui dit, une seule fois, que toutes ne se montrent pas.
const MANY: &str = "64 relations sur cette page : celles de l'équipement choisi se montrent.";

fn plain(size: [f32; 2]) -> Window {
    build(builder(Theme::Light, size, 1.0), Sample::Siege)
}

fn empty(size: [f32; 2]) -> Window {
    let mut window = plain(size);
    put(&mut window, with(&[]));
    window
}

/// Ce que disent les relations du schéma.
fn all(window: &Window) -> Vec<String> {
    let session = window.state().session();
    let all = session.document().relations().iter();
    all.map(|own| kyf_app::relations::spoken(session, &own.id).unwrap())
        .collect()
}

fn select(window: &mut Window, names: &[&str]) {
    let all: Vec<ObjectId> = names.iter().map(|name| id(name)).collect();
    window.state_mut().session_mut().select_only(all);
    settle(window);
}

pub(crate) fn open(window: &mut Window) {
    if bar_button(window, NAME).is_none() {
        press(window, MORE);
    }
    press(window, NAME);
}

fn tap(window: &mut Window, name: &str) {
    let pos = at(window, name);
    click(window, pos, Modifiers::NONE);
    settle(window);
}

fn key(window: &mut Window, key: Key) {
    window.key_press(key);
    window.run();
    settle(window);
}

/// « ··· » de la barre du bas, ou le menu « Relation » quand elle a la place.
#[cfg(windows)]
pub(crate) fn open_more(window: &mut Window) {
    press(
        window,
        if bar_button(window, NAME).is_none() {
            MORE
        } else {
            NAME
        },
    );
}

/// « Relations du schéma… », et combien il y en a.
pub(crate) fn open_all(window: &mut Window) {
    let count = window.state().session().document().relations().len();
    line(window, &format!("Relations du schéma…, {count}"));
}

/// Prend cette ligne du menu.
fn line(window: &mut Window, name: &str) {
    window.get_by_role_and_label(Role::MenuItem, name).click();
    settle(window);
}

/// Au milieu d'un arc dont on voit le mot.
fn word(window: &Window, text: &str) -> egui::Pos2 {
    let mut shapes = window.output().shapes.iter();
    let found = shapes.find_map(|own| match &own.shape {
        Shape::Text(own) if own.galley.text() == text => Some(own.visual_bounding_rect().center()),
        _ => None,
    });
    assert!(
        found.is_some(),
        "« {text} » n'est pas sur le plan : {:?}",
        words(window)
    );
    found.unwrap()
}

/// Deux équipements choisis : un clic suffit, et le premier choisi commence la phrase, sauf si on l'inverse.
#[test]
fn deux_equipements_choisis_se_relient_d_un_clic() {
    for (turns, said) in [
        (false, "Relation : SRV-Web utilise SRV-Base. En service."),
        (true, "Relation : SRV-Base utilise SRV-Web. En service."),
    ] {
        let mut window = empty([1280.0, 800.0]);
        select(&mut window, &["SRV-Web", "SRV-Base"]);
        open(&mut window);
        if turns {
            press(&mut window, "Inverser le sens");
        }
        line(&mut window, "Utilise");
        assert_eq!(all(&window), [said]);
        let steps = window.state().session().can_undo();
        assert!(steps);
        window.key_press_modifiers(Modifiers::COMMAND, Key::Z);
        window.run();
        assert!(all(&window).is_empty());
    }
}

/// Sans rien de choisi : la sorte reste en main, d'un équipement à l'autre, même sur une autre page. Échap renonce.
#[test]
fn une_sorte_en_main_va_du_premier_au_second() {
    let mut window = empty([1280.0, 800.0]);
    open(&mut window);
    line(&mut window, "Sauvegarde vers");
    assert!(
        message(&window).contains("cliquez le premier équipement"),
        "{}",
        message(&window)
    );
    tap(&mut window, "SRV-Base");
    tap(&mut window, "SRV-Base");
    assert!(
        message(&window).contains("d'un équipement à un autre"),
        "{}",
        message(&window)
    );
    tap(&mut window, "NAS-Sauvegarde");
    assert_eq!(
        all(&window),
        ["Relation : SRV-Base se sauvegarde vers NAS-Sauvegarde. En service."]
    );
    // Échap renonce, et rien ne se note.
    open(&mut window);
    line(&mut window, "Utilise");
    tap(&mut window, "SRV-Web");
    key(&mut window, Key::Escape);
    tap(&mut window, "SRV-Annuaire");
    assert_eq!(all(&window).len(), 1);

    let mut window = plain([1280.0, 800.0]);
    put(&mut window, pages());
    let before = all(&window).len();
    open(&mut window);
    line(&mut window, "Administre");
    tap(&mut window, "SRV-Annuaire");
    window.key_press_modifiers(Modifiers::COMMAND, Key::PageDown);
    window.run();
    settle(&mut window);
    tap(&mut window, "SRV-Paie");
    assert_eq!(all(&window).len(), before + 1);
    assert_eq!(
        all(&window)[before],
        "Relation : SRV-Annuaire administre SRV-Paie. En service."
    );
}

/// Tout au clavier : la touche, Tab et Entrée deux fois.
#[test]
fn une_relation_se_note_au_clavier() {
    let mut window = empty([1280.0, 800.0]);
    select(&mut window, &["SRV-Web"]);
    window.state_mut().session_mut().select(None);
    settle(&mut window);
    letters(&mut window, "r");
    settle(&mut window);
    for _ in 0..2 {
        key(&mut window, Key::Tab);
        key(&mut window, Key::Enter);
    }
    assert_eq!(all(&window).len(), 1, "{}", message(&window));
}

/// Le menu : ses sortes, les autres, puis la liste. Aucune ligne grise.
#[test]
fn le_menu_a_toutes_les_sortes() {
    let mut window = empty([1280.0, 800.0]);
    open(&mut window);
    for own in kyf_app::relations::WORDS {
        let line = window.get_by_role_and_label(Role::MenuItem, own.text);
        assert!(!line.accesskit_node().is_disabled());
    }
    line(&mut window, "Autres sortes");
    for own in kyf_app::relations::OTHERS {
        window.get_by_role_and_label(Role::MenuItem, own.text);
    }
    line(&mut window, "Autres sortes");
    open_all(&mut window);
    assert!(is_shown(&window, PANEL));
}

/// Un clic sur son mot la choisit ; sa petite barre la règle et la retire, et l'annonce la nomme.
#[test]
fn une_relation_choisie_se_regle_dans_sa_petite_barre() {
    let mut window = empty([1280.0, 800.0]);
    put(
        &mut window,
        with(&[(
            "SRV-Web",
            "SRV-Base",
            RelationKind::Dependency,
            "SQL",
            Status::Active,
        )]),
    );
    let place = word(&window, "SQL");
    click(&mut window, place, Modifiers::NONE);
    settle(&mut window);
    assert!(is_shown(&window, CHOSEN));
    press(&mut window, "Inverser le sens");
    assert_eq!(
        all(&window),
        ["Relation : SRV-Base utilise SRV-Web, SQL. En service."]
    );
    press(&mut window, "Sorte de relation : Utilise");
    window
        .get_by_role_and_label(Role::MenuItemRadio, "Administre")
        .click();
    settle(&mut window);
    assert_eq!(
        all(&window),
        ["Relation : SRV-Base administre SRV-Web, SQL. En service."]
    );
    window.get_by_label("Nom de la relation").click();
    settle(&mut window);
    letters(&mut window, "Console");
    key(&mut window, Key::Enter);
    assert_eq!(
        all(&window),
        ["Relation : SRV-Base administre SRV-Web, Console. En service."]
    );
    key(&mut window, Key::Escape);
    assert!(is_shown(&window, CHOSEN), "{:?}", focused(&window));
    press(&mut window, "Retirer la relation");
    assert!(all(&window).is_empty());
    assert!(
        message(&window).contains("SRV-Base administre SRV-Web : relation retirée."),
        "{}",
        message(&window)
    );
    assert!(window.query_all_by_label("Annuler").next().is_some());
}

/// Trois relations entre les deux mêmes : un clic sur leur arc ouvre la liste, et une ligne choisit la sienne.
#[test]
fn trois_relations_d_un_arc_ouvrent_leur_liste() {
    let mut window = empty([1280.0, 800.0]);
    put(&mut window, mixed());
    let place = word(&window, "3 relations");
    click(&mut window, place, Modifiers::NONE);
    settle(&mut window);
    let title = "3 relations entre SRV-Base et NAS-Sauvegarde.";
    assert!(window.query_by_role_and_label(Role::Heading, title).is_some());
    window
        .get_by_role_and_label(
            Role::Button,
            "Relation : NAS-Sauvegarde administre SRV-Base. En service.",
        )
        .click();
    settle(&mut window);
    assert!(is_shown(&window, CHOSEN));
    assert_eq!(window.state().session().only_relations(), [id("r5")]);
}

/// Un renvoi mène à l'autre page, où son équipement est choisi.
#[test]
fn un_renvoi_mene_a_l_autre_page() {
    let mut window = empty([1280.0, 800.0]);
    put(&mut window, pages());
    select(&mut window, &["SRV-Web"]);
    let place = word(&window, "SRV-Comptes");
    let before = window.state().session().page();
    click(&mut window, place, Modifiers::NONE);
    settle(&mut window);
    assert_ne!(window.state().session().page(), before);
    assert_eq!(super::modify::names_chosen(&window), ["SRV-Comptes"]);
}

/// Le tiroir d'un équipement : la relation s'y ajoute par une recherche. Lui-même n'y est pas proposé, et un doublon se refuse en clair.
#[test]
fn un_equipement_ajoute_ses_relations_dans_son_tiroir() {
    let mut window = empty([1280.0, 800.0]);
    select(&mut window, &["SRV-Web"]);
    window.key_press_modifiers(Modifiers::ALT, Key::Enter);
    window.run();
    settle(&mut window);
    for turn in 0..2 {
        window.get_by_label("Ajouter une relation").click();
        settle(&mut window);
        assert_eq!(focused(&window).as_deref(), Some("Équipement"));
        letters(&mut window, "SRV-Web");
        settle(&mut window);
        assert!(
            window
                .query_by_role_and_label(Role::ListBoxOption, "SRV-Web")
                .is_none()
        );
        window.key_press_modifiers(Modifiers::COMMAND, Key::A);
        letters(&mut window, "srv-b");
        key(&mut window, Key::Enter);
        if turn == 0 {
            key(&mut window, Key::Enter);
            assert_eq!(all(&window), ["Relation : SRV-Web utilise SRV-Base. En service."]);
            assert_eq!(super::modify::names_chosen(&window), ["SRV-Web"]);
            continue;
        }
        let why = "SRV-Web utilise déjà SRV-Base. Donnez un nom pour les distinguer.";
        assert!(window.query_all_by_label(why).next().is_some());
        key(&mut window, Key::Enter);
        assert_eq!(all(&window).len(), 1);
        letters(&mut window, "SQL");
        key(&mut window, Key::Enter);
        assert_eq!(all(&window).len(), 2);
    }
}

/// Soixante-quatre relations : le plan n'en montre aucune, et le dit, une seule fois.
#[test]
fn beaucoup_de_relations_se_disent_une_seule_fois() {
    for size in [[1280.0, 800.0], [470.0, 540.0]] {
        let mut window = plain(size);
        put_at(&mut window, many());
        assert_eq!(window.state().session().relations(), Relations::Chosen);
        assert!(message(&window).contains(MANY), "{size:?} {}", message(&window));
        // Il passe, puis ne revient pas quand on choisit, ni quand on lâche.
        window.run_steps(400);
        assert!(
            !message(&window).contains("sur cette page"),
            "{}",
            message(&window)
        );
        tap(&mut window, "SRV-09");
        key(&mut window, Key::Escape);
        assert!(
            !message(&window).contains("sur cette page"),
            "{}",
            message(&window)
        );
    }
    // Peu de relations se montrent toutes : rien à dire.
    let mut window = plain([1280.0, 800.0]);
    put_at(&mut window, mixed());
    assert!(!message(&window).contains("sur cette page"));
}

/// « Affichage » : ses trois choix, qui marchent aussi en lecture seule, et ne changent pas le fichier.
#[test]
fn affichage_choisit_les_relations_que_l_on_voit() {
    for frozen in [false, true] {
        let mut window = plain([1280.0, 800.0]);
        put(&mut window, mixed());
        window.state_mut().session_mut().freeze(frozen);
        settle(&mut window);
        let before = window.state().session().document().clone();
        show(&mut window);
        for (name, how) in [
            ("Aucune", Relations::Hidden),
            ("Du choisi", Relations::Chosen),
            ("Toutes", Relations::All),
        ] {
            window.get_by_role_and_label(Role::MenuItemRadio, name).click();
            settle(&mut window);
            assert_eq!(window.state().session().relations(), how);
            let has = words(&window).iter().any(|text| text == "SQL");
            assert_eq!(has, how == Relations::All, "{name}");
        }
        assert_eq!(*window.state().session().document(), before);
    }
}

/// Le panneau : chercher, filtrer, aller à une relation d'une autre page, au clavier aussi.
#[test]
fn le_panneau_trouve_une_relation_et_va_a_elle() {
    for size in [[1280.0, 800.0], [470.0, 540.0]] {
        let mut window = plain(size);
        put(&mut window, pages());
        let paie = window.state().session().page();
        open(&mut window);
        open_all(&mut window);
        assert!(is_shown(&window, PANEL), "{size:?}");
        assert!(window.query_by_label("3 relations · 2 pages").is_some());
        window.get_by_label("Chercher un équipement, un nom").click();
        settle(&mut window);
        letters(&mut window, "comptes");
        settle(&mut window);
        let rows = window.query_all_by_role(Role::ListBoxOption).count();
        assert_eq!(rows, 1);
        key(&mut window, Key::ArrowDown);
        key(&mut window, Key::Enter);
        assert_eq!(window.state().session().only_relations(), [id("r0")]);
        assert_eq!(window.state().session().page(), paie);
        assert!(is_shown(&window, PANEL));
        key(&mut window, Key::Escape);
        assert!(!is_shown(&window, PANEL));
    }
    let mut window = plain([1280.0, 800.0]);
    put(&mut window, mixed());
    open(&mut window);
    open_all(&mut window);
    press(&mut window, "Sorte : Toutes les sortes");
    window
        .get_by_role_and_label(Role::MenuItemRadio, "Administre, 1")
        .click();
    settle(&mut window);
    assert_eq!(window.query_all_by_role(Role::ListBoxOption).count(), 1);
}

/// « Relation » est dans la barre s'il y tient, sinon sous « ··· », jamais aux deux. En lecture seule, nulle part.
#[test]
fn relation_est_dans_la_barre_ou_sous_ses_points() {
    for (width, drawer, is_in_bar) in [
        (1280.0, false, true),
        (1280.0, true, true),
        (900.0, false, true),
        (900.0, true, false),
        (470.0, false, false),
        (3440.0, false, true),
    ] {
        let mut window = empty([width, 800.0]);
        if drawer {
            select(&mut window, &["SRV-Web"]);
            window.key_press_modifiers(Modifiers::ALT, Key::Enter);
            window.run();
            settle(&mut window);
        }
        assert_eq!(bar_button(&window, NAME).is_some(), is_in_bar, "{width} {drawer}");
        if !is_in_bar {
            press(&mut window, MORE);
            window.get_by_role_and_label(Role::MenuItem, NAME);
        }
        let mut window = empty([width, 800.0]);
        window.state_mut().session_mut().freeze(true);
        settle(&mut window);
        assert!(bar_button(&window, NAME).is_none());
        if bar_button(&window, MORE).is_some() {
            press(&mut window, MORE);
            assert!(window.query_by_role_and_label(Role::MenuItem, NAME).is_none());
        }
    }
}

/// En lecture seule, une relation se choisit et se lit ; rien ne la change.
#[test]
fn en_lecture_seule_une_relation_se_lit() {
    let mut window = plain([1280.0, 800.0]);
    put(&mut window, mixed());
    window.state_mut().session_mut().freeze(true);
    settle(&mut window);
    let before = window.state().session().document().clone();
    let place = word(&window, "SQL");
    click(&mut window, place, Modifiers::NONE);
    settle(&mut window);
    assert!(!is_shown(&window, CHOSEN));
    window.key_press_modifiers(Modifiers::ALT, Key::Enter);
    window.run();
    settle(&mut window);
    assert!(
        window
            .query_all_by_label("Lecture seule : rien ne se change ici.")
            .next()
            .is_some()
    );
    let kind = window.get_by_role_and_label(Role::TextInput, "Sorte de relation");
    assert_eq!(kind.accesskit_node().value().as_deref(), Some("Utilise"));
    for name in ["Inverser le sens", "Retirer la relation", "Ajouter une relation"] {
        assert!(window.query_by_label(name).is_none(), "{name}");
    }
    key(&mut window, Key::Delete);
    letters(&mut window, "r");
    settle(&mut window);
    assert_eq!(*window.state().session().document(), before);
}

/// Le mot d'une relation pâlie se lit encore : 4,5 au moins, comme les noms pâlis.
#[test]
fn les_mots_palis_se_lisent_dans_les_trois_themes() {
    for (theme, is_high) in [(Theme::Light, false), (Theme::Dark, false), (Theme::Dark, true)] {
        let mut window = build(builder(theme, [1280.0, 800.0], 1.0), Sample::Siege);
        if is_high {
            theme::set_contrast(&window.ctx, true);
        }
        put(&mut window, mixed());
        select(&mut window, &["SRV-Annuaire"]);
        let plan = theme::color(theme::Palette::now(&window.ctx).scene, kyf_scene::Token::Plan);
        let mut shapes = window.output().shapes.iter();
        let color = shapes.find_map(|own| match &own.shape {
            Shape::Text(own) if own.galley.text() == "SQL" => {
                let color = own.galley.job.sections[0].format.color;
                let is_open = color == egui::Color32::PLACEHOLDER;
                let color = if is_open { own.fallback_color } else { color };
                Some(color.gamma_multiply(own.opacity_factor))
            }
            _ => None,
        });
        let color = plan.blend(color.unwrap());
        let seen = contrast(color, plan);
        assert!(seen >= 4.5, "{theme:?} {is_high} : {seen}");
    }
}

/// Le clic droit la nomme par sa phrase, et ne propose rien qui soit pour un câble.
#[test]
fn le_clic_droit_nomme_la_relation() {
    let mut window = plain([1280.0, 800.0]);
    put(&mut window, mixed());
    for (text, title) in [
        ("SQL", "SRV-Web utilise SRV-Base"),
        ("3 relations", "3 relations"),
    ] {
        let place = word(&window, text);
        window.event(Event::PointerMoved(place));
        for pressed in [true, false] {
            window.event(button(PointerButton::Secondary, place, pressed));
        }
        settle(&mut window);
        assert!(window.query_all_by_label(title).next().is_some(), "{title}");
        window.get_by_role_and_label(Role::MenuItem, "Retirer");
        assert!(window.query_by_label("Réunir en agrégat…").is_none());
        key(&mut window, Key::Escape);
        key(&mut window, Key::Escape);
    }
}

/// « Présenter » montre les relations du plan, et n'en règle aucune.
#[test]
fn presenter_montre_les_relations_sans_les_regler() {
    let mut window = plain([1280.0, 800.0]);
    put(&mut window, mixed());
    let before = window.state().session().document().clone();
    press(&mut window, "Présenter");
    assert!(words(&window).iter().any(|text| text == "SQL"));
    assert!(bar_button(&window, NAME).is_none());
    let place = word(&window, "SQL");
    click(&mut window, place, Modifiers::NONE);
    settle(&mut window);
    assert!(!is_shown(&window, CHOSEN) && !is_shown(&window, PANEL));
    letters(&mut window, "r");
    key(&mut window, Key::Delete);
    assert_eq!(*window.state().session().document(), before);
}

/// Le contraste de deux couleurs, comme le compte WCAG.
fn contrast(one: egui::Color32, two: egui::Color32) -> f32 {
    let light = |color: egui::Color32| {
        let [red, green, blue, _] = egui::Rgba::from(color).to_array();
        0.2126 * red + 0.7152 * green + 0.0722 * blue + 0.05
    };
    let (one, two) = (light(one), light(two));
    one.max(two) / one.min(two)
}

/// Un renvoi se pose toujours dans la fenêtre, même près d'un bord.
#[test]
fn un_renvoi_reste_dans_la_fenetre() {
    for size in [[1280.0, 800.0], [900.0, 700.0], [470.0, 540.0]] {
        let mut window = plain(size);
        put(&mut window, pages());
        select(&mut window, &["SRV-Web"]);
        let whole = egui::Rect::from_min_size(egui::Pos2::ZERO, size.into());
        // L'équipement près de chaque bord du plan, tout en se voyant.
        let from = at(&window, "SRV-Web");
        for to in [
            [0.08, 0.5],
            [0.92, 0.5],
            [0.5, 0.2],
            [0.5, 0.8],
            [0.08, 0.2],
            [0.92, 0.8],
        ] {
            let to = egui::pos2(size[0] * to[0], size[1] * to[1]);
            let session = window.state_mut().session_mut();
            let mut view = session.view();
            let before = view;
            view.origin.x -= f64::from(to.x - from.x) / view.zoom;
            view.origin.y -= f64::from(to.y - from.y) / view.zoom;
            session.set_view(view);
            settle(&mut window);
            for name in ["SRV-Comptes", "SRV-Paie"] {
                let found = window.output().shapes.iter().find_map(|own| match &own.shape {
                    Shape::Text(own) if own.galley.text() == name => Some(own.visual_bounding_rect()),
                    _ => None,
                });
                let found = found.unwrap_or_else(|| panic!("{size:?} {to:?} : {name} absent"));
                assert!(whole.contains_rect(found), "{size:?} {to:?} : {name} {found:?}");
            }
            window.state_mut().session_mut().set_view(before);
        }
    }
}

/// Le nom et la sorte sont deux choses, dans la petite barre comme dans le tiroir : « Surveille » nommé « ICMP » surveille toujours.
#[test]
fn donner_un_nom_ne_change_pas_la_sorte() {
    for own in kyf_app::relations::WORDS {
        let mut window = empty([1280.0, 800.0]);
        put(
            &mut window,
            with(&[("SRV-Web", "SRV-Base", own.kind, "", Status::Active)]),
        );
        select(&mut window, &["r0"]);
        window.get_by_label("Nom de la relation").click();
        settle(&mut window);
        letters(&mut window, "ICMP");
        key(&mut window, Key::Enter);
        let now = window.state().session().relation(&id("r0")).cloned().unwrap();
        assert_eq!((now.kind, &*now.name), (own.kind, "ICMP"), "{}", own.text);
        let button = format!("Sorte de relation : {}", own.text);
        assert!(window.query_by_role_and_label(Role::Button, &button).is_some());
    }
    let mut window = empty([1280.0, 800.0]);
    select(&mut window, &["SRV-Web"]);
    window.key_press_modifiers(Modifiers::ALT, Key::Enter);
    window.run();
    settle(&mut window);
    window.get_by_label("Ajouter une relation").click();
    settle(&mut window);
    letters(&mut window, "srv-b");
    key(&mut window, Key::Enter);
    letters(&mut window, "ICMP");
    press(&mut window, "Sorte de relation : Utilise");
    window
        .get_by_role_and_label(Role::MenuItemRadio, "Surveille")
        .click();
    settle(&mut window);
    press(&mut window, "Ajouter cette relation");
    assert_eq!(
        all(&window),
        ["Relation : SRV-Web surveille SRV-Base, ICMP. En service."]
    );
}

/// Un fichier fait pour cela : cinq mille relations sur un seul arc. Une image reste courte, avec leur liste, puis avec le tiroir.
#[test]
fn cinq_mille_relations_d_un_arc_ne_figent_pas_la_fenetre() {
    let names: Vec<String> = (0..5_000).map(|rank| format!("n{rank}")).collect();
    let all: Vec<_> = names
        .iter()
        .map(|name| {
            (
                "SRV-Web",
                "SRV-Base",
                RelationKind::DataFlow,
                &**name,
                Status::Active,
            )
        })
        .collect();
    let mut window = empty([1280.0, 800.0]);
    put(&mut window, with(&all));
    let ids: Vec<String> = (0..all.len()).map(|rank| format!("r{rank}")).collect();
    let ids: Vec<&str> = ids.iter().map(|own| &**own).collect();
    for (chosen, opens) in [(&*ids, false), (&*ids, true), (&["SRV-Web"][..], false)] {
        select(&mut window, chosen);
        if opens {
            window.key_press_modifiers(Modifiers::ALT, Key::Enter);
            window.run();
            settle(&mut window);
        }
        // La plus courte : un poste chargé ralentit les autres.
        let images = (0..10).map(|_| {
            let start = std::time::Instant::now();
            window.step();
            start.elapsed()
        });
        let spent = images.min().unwrap();
        println!("une image, {} choisis, tiroir {opens} : {spent:?}", chosen.len());
        assert!(spent < std::time::Duration::from_millis(100), "{spent:?}");
    }
}

/// Un plan sur deux pages avec une zone autour des serveurs, une note et les relations.
pub(crate) fn everything() -> kyf_app::model::Document {
    use kyf_app::model::{Area, AreaKind, AreaShape, Extent, Note, NoteKind, Position, Relation};
    let base = pages();
    let mut all = base.relations().to_vec();
    for (own, kind, [a, b], name) in [
        ("copie", RelationKind::Backup, ["SRV-Base", "NAS-Sauvegarde"], ""),
        (
            "ping",
            RelationKind::Monitoring,
            ["SRV-Annuaire", "SRV-Base"],
            "ICMP",
        ),
    ] {
        all.push(Relation {
            name: name.to_owned(),
            ..Relation::new(id(own), kind, id(a), id(b))
        });
    }
    let base = base.with_relations(all).unwrap();
    let page = base.pages().first().map(|page| page.id.clone());
    let area = Area {
        name: "Salle serveurs".to_owned(),
        kind: AreaKind::Room,
        shape: AreaShape::Rounded,
        page: page.clone(),
        ..Area::new(
            id("salle"),
            Position { x: 480.0, y: 560.0 },
            Extent {
                width: 860.0,
                height: 380.0,
            },
        )
    };
    let note = Note {
        page,
        size: Some(Extent {
            width: 220.0,
            height: 60.0,
        }),
        ..Note::new(
            id("note"),
            NoteKind::Warning,
            "Sauvegarde à 2 h",
            Position { x: 620.0, y: 560.0 },
        )
    };
    let made = base.with_areas(vec![area]);
    made.and_then(|made| made.with_notes(vec![note])).unwrap()
}

#[cfg(windows)]
mod images {
    use super::*;
    use std::path::PathBuf;
    use std::sync::PoisonError;

    fn drawer(window: &mut Window, name: &str) {
        select(window, &[name]);
        window.key_press_modifiers(Modifiers::ALT, Key::Enter);
        window.run();
        settle(window);
    }

    fn one(window: &mut Window, name: &str) {
        put(window, mixed());
        window.state_mut().session_mut().select(Some(id(name)));
        settle(window);
    }

    #[test]
    #[ignore = "ne contrôle rien : à lancer avec --ignored pour regarder les images"]
    fn ecrire_les_relations_reglees() {
        let folder = std::env::var_os("KYFTOPO_CAPTURES").map(PathBuf::from).unwrap();
        let only = std::env::var("KYFTOPO_SCENE").unwrap_or_default();
        let _turn = crate::images::TURN.lock().unwrap_or_else(PoisonError::into_inner);
        std::fs::create_dir_all(&folder).unwrap();
        type Act = fn(&mut Window);
        let scenes: [(&str, Act); 19] = [
            ("s01-menu", |window| {
                put(window, mixed());
                open(window);
            }),
            ("s02-menu-deux", |window| {
                put(window, mixed());
                select(window, &["SRV-Web", "SRV-Base"]);
                open(window);
            }),
            ("s03-autres-sortes", |window| {
                put(window, mixed());
                open(window);
                line(window, "Autres sortes");
            }),
            ("s04-en-main", |window| {
                put(window, mixed());
                open(window);
                line(window, "Utilise");
                tap(window, "SRV-Web");
                let to = at(window, "SRV-Base");
                window.event(Event::PointerMoved(to));
                window.run();
            }),
            ("s05-petite-barre", |window| one(window, "r0")),
            ("s06-tiroir-relation", |window| {
                one(window, "r0");
                window.key_press_modifiers(Modifiers::ALT, Key::Enter);
                window.run();
            }),
            ("s07-liste-de-l-arc", |window| {
                put(window, mixed());
                let all = ["r3", "r4", "r5"].map(id).to_vec();
                window.state_mut().session_mut().select_only(all);
            }),
            ("s08-tiroir-equipement", |window| {
                put(window, pages());
                drawer(window, "SRV-Web");
                let list = window.query_by_label("Ajouter une relation");
                list.unwrap().scroll_to_me();
                window.run();
            }),
            ("s09-ajout-doublon", |window| {
                put(window, pages());
                drawer(window, "SRV-Web");
                window.get_by_label("Ajouter une relation").click_accesskit();
                settle(window);
                letters(window, "srv-b");
                key(window, Key::Enter);
            }),
            ("s10-affichage", |window| {
                put(window, mixed());
                show(window);
                window
                    .get_by_role_and_label(Role::MenuItemRadio, "Toutes")
                    .scroll_to_me();
                window.run();
            }),
            ("s11-panneau", |window| {
                put(window, many());
                open(window);
                open_all(window);
            }),
            ("s12-panneau-lecture-seule", |window| {
                put(window, pages());
                window.state_mut().session_mut().freeze(true);
                settle(window);
                show(window);
                press(window, "Relations du schéma…");
            }),
            ("s13-lecture-seule", |window| {
                one(window, "r0");
                window.state_mut().session_mut().freeze(true);
                settle(window);
                window.key_press_modifiers(Modifiers::ALT, Key::Enter);
                window.run();
            }),
            ("s14-beaucoup", |window| put_at(window, many())),
            ("s15-renvois", |window| {
                put(window, pages());
                select(window, &["SRV-Web"]);
            }),
            ("t01-ensemble", |window| put(window, everything())),
            ("t02-ensemble-relation", |window| {
                put(window, everything());
                select(window, &["copie"]);
            }),
            ("t03-ensemble-zone", |window| {
                put(window, everything());
                select(window, &["salle"]);
            }),
            ("t04-ensemble-choix", |window| {
                put(window, everything());
                window.state_mut().session_mut().select_all();
            }),
        ];
        for (tone, theme, is_high, size, density) in [
            ("clair", Theme::Light, false, [1280.0, 800.0], 1.0),
            ("fonce", Theme::Dark, false, [1280.0, 800.0], 1.0),
            ("contraste", Theme::Dark, true, [1280.0, 800.0], 1.0),
            ("clair", Theme::Light, false, [470.0, 540.0], 1.0),
            ("contraste", Theme::Dark, true, [470.0, 540.0], 1.0),
            ("fonce", Theme::Dark, false, [900.0, 700.0], 1.0),
            ("clair", Theme::Light, false, [3440.0, 1440.0], 1.0),
            ("texte150", Theme::Light, false, [853.0, 533.0], 1.5),
        ] {
            for (name, act) in scenes {
                if !name.starts_with(&only) {
                    continue;
                }
                let mut window = build(builder(theme, size, density).wgpu(), Sample::Siege);
                window.state_mut().draw_window(true);
                if is_high {
                    theme::set_contrast(&window.ctx, true);
                }
                settle(&mut window);
                act(&mut window);
                settle(&mut window);
                window.event(Event::PointerGone);
                settle(&mut window);
                let image = window.render().unwrap();
                let file = format!("{name}-{:.0}-{tone}.png", size[0]);
                image.save(folder.join(file)).unwrap();
            }
        }
    }
}
