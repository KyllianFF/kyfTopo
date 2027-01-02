//! Ce que les essais filmés ont montré : un clic dans le tiroir ne fait bouger que ce qu'il doit, et le second d'un double ne touche rien
//! d'autre.

use super::addressing::{planche, wait};
use super::modify::{at, focused};
use super::port_list::{
    bring, bundle, cell, check, ports, press, press_at, row, series, to_top, unfold, with_ports,
};
use super::port_open::{open, wheel};
use super::ports::{click_on, id};
use super::properties::{DRAWER, alt_enter, calm, device, is_open, show, sized, tab, wide};
use super::vlan_filter::{give, only_30};
use super::*;
use kyf_app::Command;
use kyf_app::model::Position;
use kyf_app::session::Session;

const DROP: &str = "Retirer le filtre VLAN 30";

/// Appuie et relâche, puis laisse passer ce nombre d'images. L'heure avance, rien d'autre n'attend.
fn click_for(window: &mut Window, at: egui::Pos2, steps: usize) {
    window.event(Event::PointerMoved(at));
    window.event(button(PointerButton::Primary, at, true));
    window.event(button(PointerButton::Primary, at, false));
    window.run_steps(steps);
}

/// Vrai si cette ligne est dépliée.
fn is_unfolded(window: &Window, name: &str) -> bool {
    let start = format!("Port {name},");
    let mut all = window.query_all_by_role(Role::ListBoxOption);
    all.any(|one| {
        let node = one.accesskit_node();
        node.label().unwrap_or_default().starts_with(&start) && node.data().is_expanded() == Some(true)
    })
}

fn margin(size: [f32; 2]) -> f32 {
    if size[0] < 620.0 { 12.0 } else { 16.0 }
}

/// La barre de défilement se pose dans la marge : le contenu garde sa largeur, dans les quatre onglets, qu'elle y soit ou non.
#[test]
fn la_barre_de_defilement_ne_prend_aucune_largeur() {
    for (size, density) in [
        ([470.0, 540.0], 1.0),
        ([1280.0, 540.0], 1.0),
        ([1280.0, 1400.0], 1.0),
        ([3440.0, 1440.0], 1.0),
        ([853.0, 533.0], 1.5),
    ] {
        let app = App::with(Sample::Siege, "Carte d'essai".to_owned());
        let mut window = fresh(builder(Theme::Light, size, density), app);
        settle(&mut window);
        ports(&mut window, "SW-Core");
        let drawer = area(&window, DRAWER);
        let (left, right) = (drawer.left() + margin(size), drawer.right() - margin(size));
        // Dans une petite fenêtre, la façade prend toute la hauteur : la liste est dessous.
        bring(&mut window, "1/1");
        let list = row(&window, "1/1");
        // Un point de l'écran vaut moins qu'un pixel à 150 %.
        let is_near = |a: f32, b: f32| (a - b).abs() < 0.7;
        let fits = is_near(list.left(), left) && is_near(list.right(), right);
        assert!(fits, "{size:?} {list:?} {drawer:?}");
        for (name, label, role) in [
            ("Général", "Nom", Role::TextInput),
            ("Réseau", "Adresse de gestion", Role::TextInput),
            ("Inventaire", "Numéro de série", Role::TextInput),
        ] {
            tab(&mut window, name);
            window.get_by_role_and_label(role, label).focus();
            window.run();
            settle(&mut window);
            let place = window.get_by_role_and_label(role, label).rect();
            // Le texte d'un champ est à 8 de son cadre.
            let inset = place.left() - left;
            let is_known = is_near(inset, 0.0) || is_near(inset, 8.0);
            assert!(is_known, "{size:?} {name} {place:?}");
            assert!(is_near(right - place.right(), inset), "{size:?} {name} {place:?}");
        }
    }
}

/// Elle arrive quand un port se déplie, et s'en va quand il se replie : à aucune image la ligne ne change de largeur, ni la façade de place.
#[test]
fn son_arrivee_ne_bouge_rien() {
    for size in [[1280.0, 800.0], [3440.0, 1440.0]] {
        let mut window = sized(size, Sample::Siege);
        ports(&mut window, "FW-2");
        let (line, front) = (row(&window, "port2"), cell(&window, "port1"));
        let first = row(&window, "port1");
        for _ in 0..2 {
            click_for(&mut window, line.left_top() + vec2(30.0, 14.0), 1);
            for _ in 0..40 {
                let now = row(&window, "port2");
                assert_eq!((now.width(), now.top()), (line.width(), line.top()), "{size:?}");
                assert_eq!(cell(&window, "port1"), front, "{size:?}");
                assert_eq!(row(&window, "port1"), first, "{size:?}");
                window.step();
            }
        }
    }
}

/// Le compte et la façade restent en haut, la liste défile dessous. Dans une fenêtre basse, tout défile.
#[test]
fn le_haut_des_ports_reste_s_il_laisse_la_place() {
    for (size, stays) in [
        ([470.0, 540.0], false),
        ([1280.0, 800.0], true),
        ([3440.0, 1440.0], true),
    ] {
        let mut window = sized(size, Sample::Siege);
        ports(&mut window, "SW-Core");
        let before = cell(&window, "1/2");
        unfold(&mut window, "1/27");
        let drawer = area(&window, DRAWER);
        assert!(drawer.contains_rect(row(&window, "1/27")), "{size:?}");
        to_top(&mut window);
        assert_eq!(cell(&window, "1/2"), before, "{size:?}");
        // Depuis la façade : sa ligne et ses réglages viennent, la case ne part pas.
        let place = cell(&window, "1/28");
        click_for(&mut window, place.center(), 1);
        settle(&mut window);
        let line = row(&window, "1/28");
        let remove = window.query_by_role_and_label(Role::Button, "Retirer le port");
        let remove = remove.filter(|one| one.accesskit_node().raw_bounds().is_some());
        if stays {
            assert_eq!(cell(&window, "1/28"), place, "{size:?}");
            assert!(line.top() > cell(&window, "1/28").bottom(), "{size:?}");
            assert!(drawer.contains_rect(remove.unwrap().rect()), "{size:?}");
        }
        assert!(
            drawer.contains_rect(line) && line.height() > 20.0,
            "{size:?} {line:?}"
        );
        assert!(is_unfolded(&window, "1/28"));
    }
}

/// Déplier les agrégats agrandit le haut : il reste tant qu'il laisse à la liste les deux tiers du tiroir, sinon il défile avec elle. Dans
/// les deux cas, un clic sur la façade montre ce port, et replier les agrégats rend sa place au haut.
#[test]
fn des_agregats_deplies_ne_mangent_pas_la_liste() {
    const BUNDLES: &str = "Agrégats 1";
    for (size, [before, after]) in [
        ([470.0, 540.0], [false, false]),
        ([1280.0, 800.0], [true, false]),
        ([3440.0, 1440.0], [true, true]),
    ] {
        let mut window = sized(size, Sample::Siege);
        bundle(&mut window, "Po1", &["1/6", "1/7"], None);
        ports(&mut window, "SW-Core");
        unfold(&mut window, "1/3");
        to_top(&mut window);
        let stays = |window: &mut Window| {
            to_top(window);
            let place = cell(window, "1/1");
            wheel(window, -60.0);
            let is_same = cell(window, "1/1") == place;
            to_top(window);
            is_same
        };
        assert_eq!(stays(&mut window), before, "{size:?} repliés");
        press(&mut window, BUNDLES);
        assert_eq!(stays(&mut window), after, "{size:?} dépliés");
        assert_eq!(open(&window)[0], ["1/3"], "{size:?}");
        // Depuis la façade, la ligne et ses premiers champs se voient.
        let place = cell(&window, "1/20");
        press_at(&mut window, place.center());
        let drawer = area(&window, DRAWER);
        assert!(drawer.contains_rect(row(&window, "1/20")), "{size:?}");
        let name = window
            .get_by_role_and_label(Role::TextInput, "Nom du port")
            .rect();
        assert!(drawer.contains_rect(name), "{size:?} {name:?}");
        if after {
            assert_eq!(cell(&window, "1/20"), place, "{size:?}");
        }
        to_top(&mut window);
        press(&mut window, BUNDLES);
        assert_eq!(stays(&mut window), before, "{size:?} repliés de nouveau");
        assert_eq!(open(&window)[1], ["1/20"], "{size:?}");
    }
}

/// Des ports sont choisis, et leur bande couvre le haut de la liste : un port ouvert depuis la façade se montre dessous.
#[test]
fn un_port_ouvert_depuis_la_facade_se_montre_sous_la_bande() {
    for size in [[1280.0, 800.0], [3440.0, 1440.0]] {
        let mut window = sized(size, Sample::Siege);
        ports(&mut window, "SW-Core");
        for name in ["1/27", "1/28"] {
            check(&mut window, name);
        }
        for _ in 0..4 {
            wheel(&mut window, -400.0);
        }
        let place = cell(&window, "1/12");
        press_at(&mut window, place.center());
        let band = window.get_by_role_and_label(Role::Button, "Trunk…").rect();
        let line = row(&window, "1/12");
        assert!(line.top() >= band.bottom(), "{size:?} {line:?} {band:?}");
        assert!(line.height() >= 29.0, "{size:?} {line:?}");
        assert_eq!(cell(&window, "1/12"), place, "{size:?}");
    }
}

/// Un port ajouté donne une rangée de plus à la façade, et le haut ne tient plus : il part avec la liste, et le port ajouté se voit.
#[test]
fn un_port_ajoute_se_voit_meme_si_le_haut_se_met_a_defiler() {
    let top = |window: &Window| {
        let front = window.get_by_role_and_label(Role::ListBox, "Façade");
        let is_seen = front.accesskit_node().raw_bounds().is_some();
        is_seen.then(|| front.rect().top())
    };
    let mut turned = 0;
    for tall in (680..920).step_by(40) {
        let size = [1280.0, tall as f32];
        let mut window = with_ports(size, &series("1/0/", 1..=48));
        let place = top(&window);
        wheel(&mut window, -60.0);
        let did_stay = top(&window) == place;
        press(&mut window, "Ajouter un port");
        settle(&mut window);
        let drawer = area(&window, DRAWER);
        let name = window.get_by_role_and_label(Role::TextInput, "Nom du port");
        assert!(name.is_focused(), "{size:?}");
        assert!(name.accesskit_node().raw_bounds().is_some(), "{size:?}");
        assert!(drawer.contains_rect(name.rect()), "{size:?} {:?}", name.rect());
        let remove = window.get_by_role_and_label(Role::Button, "Retirer le port");
        let is_whole = remove.accesskit_node().raw_bounds().is_some() && drawer.contains_rect(remove.rect());
        wheel(&mut window, 60.0);
        let is_same = top(&window) == place;
        if did_stay && !is_same {
            // Ses réglages viennent en entier.
            assert!(is_whole, "{size:?}");
            turned += 1;
        }
    }
    assert!(turned > 0);
}

/// Filmé : port3 est déplié, et un clic sur port6, plus bas, ne déplace rien sous la souris, à aucune image. port3 reste déplié.
#[test]
fn deplier_plus_bas_ne_bouge_rien_sous_la_souris() {
    for size in [[470.0, 540.0], [1280.0, 800.0]] {
        let mut window = sized(size, Sample::Siege);
        ports(&mut window, "FW-2");
        unfold(&mut window, "port3");
        bring(&mut window, "port6");
        // De quoi se déplier dessous, sans cacher port5.
        let high = area(&window, DRAWER).top() + 104.0;
        let room = row(&window, "port5").top() - high;
        wheel(&mut window, -room.clamp(0.0, 120.0));
        let (line, above) = (row(&window, "port6"), row(&window, "port5"));
        let front = window.get_by_role_and_label(Role::ListBox, "Façade").rect();
        let mouse = line.left_top() + vec2(30.0, 14.0);
        click_for(&mut window, mouse, 1);
        for image in 0..40 {
            assert_eq!(row(&window, "port6"), line, "{size:?} {image}");
            assert_eq!(row(&window, "port5"), above, "{size:?} {image}");
            let now = window.get_by_role_and_label(Role::ListBox, "Façade").rect();
            assert_eq!(now, front, "{size:?} {image}");
            window.step();
        }
        settle(&mut window);
        assert_eq!(open(&window), [["port3", "port6"]; 2], "{size:?}");
        // Et de même en le repliant.
        click_for(&mut window, mouse, 1);
        for image in 0..40 {
            assert_eq!(row(&window, "port6"), line, "{size:?} {image}");
            window.step();
        }
        assert_eq!(open(&window), [["port3"]; 2], "{size:?}");
    }
}

/// Tout en bas, la ligne cliquée monte de quoi montrer ses premiers champs : le second clic d'un double n'y va pas.
#[test]
fn le_second_clic_epargne_la_ligne_qui_remonte() {
    for size in [[470.0, 540.0], [1280.0, 800.0], [3440.0, 1440.0]] {
        let mut risen = 0;
        for name in ["1/10", "1/14", "1/20", "1/26"] {
            let mut window = sized(size, Sample::Siege);
            ports(&mut window, "SW-Core");
            unfold(&mut window, "1/3");
            bring(&mut window, name);
            let line = row(&window, name);
            let mouse = line.left_top() + vec2(110.0, line.height() - 4.0);
            click_for(&mut window, mouse, 1);
            let mut images = 1;
            while row(&window, name).contains(mouse) && images < 24 {
                window.step();
                images += 1;
            }
            if row(&window, name).contains(mouse) {
                continue;
            }
            risen += 1;
            let keyboard = focused(&window);
            click_for(&mut window, mouse, 4);
            assert_eq!(open(&window)[1], ["1/3", name], "{size:?}");
            assert_eq!(focused(&window), keyboard, "{size:?} {name}");
        }
        assert!(risen > 0, "{size:?}");
    }
}

/// Le filtre d'un VLAN s'enlève d'un clic et la liste monte : le second clic d'un double n'ouvre pas la ligne arrivée dessous. Une
/// demi-seconde plus tard, ou pour un lecteur d'écran, elle s'ouvre.
#[test]
fn le_second_clic_ne_touche_pas_ce_qui_vient_d_arriver() {
    for size in [[470.0, 540.0], [1280.0, 800.0], [3440.0, 1440.0]] {
        let filtered = || {
            let mut window = sized(size, Sample::Siege);
            give(&mut window, 20);
            only_30(&mut window, "SW-Core");
            let drop = window.get_by_role_and_label(Role::Button, DROP);
            drop.scroll_to_me();
            window.run();
            settle(&mut window);
            calm(&mut window);
            let drop = window.get_by_role_and_label(Role::Button, DROP).rect().center();
            click_for(&mut window, drop, 4);
            assert!(window.query_by_label(DROP).is_none(), "{size:?}");
            (window, drop)
        };
        let opened = |window: &Window| ["1/1", "1/2"].iter().any(|name| is_unfolded(window, name));
        let (mut window, at) = filtered();
        click_for(&mut window, at + vec2(2.0, 1.0), 4);
        assert!(!opened(&window), "{size:?}");
        window.run_steps(40);
        click_for(&mut window, at, 4);
        assert!(opened(&window), "{size:?}");

        // À côté, c'est un autre geste.
        let (mut window, _) = filtered();
        let other = row(&window, "1/2").left_top() + vec2(40.0, 14.0);
        click_for(&mut window, other, 4);
        assert!(opened(&window), "{size:?}");

        let (mut window, _) = filtered();
        let all = window.query_all_by_role(Role::ListBoxOption);
        let mut all = all.filter(|one| {
            let label = one.accesskit_node().label().unwrap_or_default();
            label.starts_with("Port 1/1,")
        });
        all.next_back().unwrap().click_accesskit();
        drop(all);
        window.run_steps(4);
        assert!(opened(&window), "{size:?}");
    }
}

/// Un vrai double clic sur ce qui n'a pas bougé compte deux fois.
#[test]
fn un_double_clic_sur_la_meme_ligne_la_deplie_et_la_replie() {
    let mut window = wide();
    ports(&mut window, "FW-2");
    let at = row(&window, "port2").left_top() + vec2(30.0, 14.0);
    click_for(&mut window, at, 4);
    assert!(is_unfolded(&window, "port2"));
    click_for(&mut window, at, 4);
    assert!(!is_unfolded(&window, "port2"));
}

/// Déplacer un équipement ne change pas son adresse : la phrase dessous ne perd sa fin à aucune image.
#[test]
fn la_phrase_de_l_adresse_reste_entiere_apres_un_deplacement() {
    let mut window = wide();
    *window.state_mut().session_mut() = Session::new(planche());
    settle(&mut window);
    let own = id(&window, "FW-2");
    window.state_mut().session_mut().select(Some(own));
    alt_enter(&mut window);
    tab(&mut window, "Réseau");
    wait(&mut window);
    let said = |window: &Window| {
        let labels = window.query_all_by_role(Role::Label);
        let mut labels = labels.filter_map(|one| one.accesskit_node().value());
        labels.find(|text| text.starts_with("Masque")).unwrap_or_default()
    };
    let before = said(&window);
    assert!(before.contains("VLAN 99"), "{before}");
    let objects = vec![id(&window, "FW-2")];
    let by = Position { x: 20.0, y: 0.0 };
    let session = window.state_mut().session_mut();
    session.play(&Command::Move { objects, by }).unwrap().unwrap();
    for image in 0..40 {
        window.step();
        assert_eq!(said(&window), before, "image {image}");
    }
    // Un autre, choisi pendant que tout se relit, a la sienne dès la première image.
    let other = id(&window, "SW-Core");
    let objects = vec![other.clone()];
    let session = window.state_mut().session_mut();
    session.play(&Command::Move { objects, by }).unwrap().unwrap();
    session.select(Some(other));
    for image in 0..40 {
        window.step();
        assert!(said(&window).contains("VLAN 99"), "{image} {}", said(&window));
    }
}

/// La petite barre garde son bord gauche quand « Propriétés » s'en va : « Connecter » reste où il était.
#[test]
fn la_petite_barre_ne_glisse_pas_quand_le_tiroir_s_ouvre() {
    const SMALL: &str = "Équipement choisi";
    let mut window = wide();
    show(&mut window, "SW-Core");
    window.get_by_label("Fermer les propriétés").click();
    window.run();
    settle(&mut window);
    click_on(&mut window, "SW-Etage1");
    calm(&mut window);
    assert!(!is_open(&window));
    let left = |window: &Window| area(window, SMALL).left() - at(window, "SW-Etage1").x;
    let (before, wide) = (left(&window), area(&window, SMALL).width());
    window.get_by_role_and_label(Role::Button, "Propriétés").click();
    window.run();
    calm(&mut window);
    assert!(is_open(&window));
    assert!(area(&window, SMALL).width() < wide);
    assert!((left(&window) - before).abs() < 0.6, "{before} {}", left(&window));
    // Choisi de nouveau, elle se pose au milieu.
    for name in ["SW-Core", "SW-Etage1"] {
        click_on(&mut window, name);
        calm(&mut window);
    }
    let half = area(&window, SMALL).width() / 2.0;
    assert!((left(&window) + half).abs() < 1.0, "{} {half}", left(&window));
}

/// Douze lignes si la place y est.
#[test]
fn la_liste_des_ports_sans_adresse_montre_douze_lignes() {
    for size in [[1280.0, 1300.0], [3440.0, 1440.0]] {
        let mut window = sized(size, Sample::Siege);
        let bare = device(&window, "SW-Core").interfaces.len();
        assert!(bare > 12);
        let own = id(&window, "SW-Core");
        window.state_mut().session_mut().select(Some(own));
        alt_enter(&mut window);
        tab(&mut window, "Réseau");
        let button = window.get_by_role_and_label(Role::Button, "Donner une adresse à un port…");
        button.click();
        window.run();
        settle(&mut window);
        let list = window
            .get_by_role_and_label(Role::ListBox, "Adresses des ports")
            .rect();
        assert_eq!(list.height(), 360.0, "{size:?}");
    }
}

#[cfg(windows)]
mod images {
    use super::*;
    use std::path::PathBuf;
    use std::sync::PoisonError;

    type Act = fn(&mut Window);

    fn network(window: &mut Window, name: &str) {
        let own = id(window, name);
        window.state_mut().session_mut().select(Some(own));
        alt_enter(window);
        tab(window, "Réseau");
        settle(window);
    }

    #[test]
    #[ignore = "ne contrôle rien : à lancer avec --ignored pour regarder les images"]
    fn ecrire_les_constats() {
        let folder = std::env::var_os("KYFTOPO_CAPTURES").map(PathBuf::from).unwrap();
        let _turn = crate::images::TURN.lock().unwrap_or_else(PoisonError::into_inner);
        std::fs::create_dir_all(&folder).unwrap();
        let scenes: [(&str, Act); 4] = [
            ("31-adressage", |window| {
                network(window, "FW-2");
                window
                    .get_by_role_and_label(Role::Link, "Adressage…")
                    .click_accesskit();
                wait(window);
            }),
            ("32-internet", |window| ports(window, "FW-2")),
            ("33-adresses", |window| {
                network(window, "SW-Core");
                window
                    .get_by_role_and_label(Role::Button, "Donner une adresse à un port…")
                    .click_accesskit();
                window.run();
            }),
            ("34-passerelle", |window| network(window, "SW-Core")),
        ];
        let only = std::env::var("KYFTOPO_SCENE").unwrap_or_default();
        for (theme, tone) in [
            (Theme::Light, "clair"),
            (Theme::Dark, "fonce"),
            (Theme::Dark, "contraste"),
        ] {
            for (size, density) in [
                ([470.0, 540.0], 1.0),
                ([853.0, 533.0], 1.5),
                ([1280.0, 800.0], 1.0),
                ([3440.0, 1440.0], 1.0),
            ] {
                for (name, act) in scenes {
                    let file = format!("{name}-{tone}-{}x{}.png", size[0], size[1]);
                    if !only.split(',').all(|part| file.contains(part)) {
                        continue;
                    }
                    let app = App::with(Sample::Siege, "Carte d'essai".to_owned());
                    let mut window = fresh(builder(theme, size, density).wgpu(), app);
                    window.state_mut().draw_window(true);
                    if tone == "contraste" {
                        kyf_desktop::theme::set_contrast(&window.ctx, true);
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
