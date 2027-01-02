//! Ce qui est sous la souris : le second clic d'un double n'atteint pas ce qu'un menu, une liste ou une question cachait, et les lignes
//! des ports ne bougent pas tant que l'on y coche.

use super::add::letters;
use super::modify::{ask_to_close, at, focused, names_chosen};
use super::port_list::{bring, off_rows, ports, row, to_top, unfold};
use super::port_open::{open, press_in, wheel};
use super::ports::id;
use super::properties::{DRAWER, calm, device, sized, tab, value, wide};
use super::*;
use kyf_app::model::{Document, ObjectId};

const CROSS: &str = "Ne plus choisir ces ports";

/// Appuie et relâche, puis laisse passer ce nombre d'images : l'heure n'avance de rien d'autre.
fn quick(window: &mut Window, at: egui::Pos2, steps: usize) {
    window.event(Event::PointerMoved(at));
    window.event(button(PointerButton::Primary, at, true));
    window.event(button(PointerButton::Primary, at, false));
    window.run_steps(steps);
}

fn named(window: &Window, role: Role, name: &str) -> Option<egui::Rect> {
    let mut all = window.query_all_by_role(role);
    let own = all.find(|one| {
        let node = one.accesskit_node();
        node.label().as_deref() == Some(name) && node.raw_bounds().is_some()
    });
    own.map(|one| one.rect())
}

/// Le schéma, ce qui est choisi, et les ports dépliés.
fn state(window: &Window) -> (Document, Vec<ObjectId>, Vec<String>) {
    let session = window.state().session();
    let [_, open] = open(window);
    (session.document().clone(), session.selection().to_vec(), open)
}

/// « Copier » ferme le menu, et le tiroir est dessous : « Retirer le port » à cette hauteur, le mode « Trunk » à une autre.
#[test]
fn le_second_clic_ne_traverse_pas_un_menu_sur_le_tiroir() {
    for size in [[1280.0, 640.0], [470.0, 540.0]] {
        let mut answers = 0;
        for step in 20..40 {
            let scroll = -20.0 * step as f32;
            let mut window = sized(size, Sample::Siege);
            ports(&mut window, "SW-Core");
            unfold(&mut window, "1/6");
            to_top(&mut window);
            wheel(&mut window, scroll);
            let menu = named(&window, Role::Button, "Actions sur l'équipement").unwrap();
            quick(&mut window, menu.center(), 40);
            let item = named(&window, Role::MenuItem, "Copier").unwrap();
            let before = state(&window);
            for _ in 0..2 {
                quick(&mut window, item.center(), 8);
                assert!(named(&window, Role::MenuItem, "Copier").is_none());
            }
            calm(&mut window);
            assert!(state(&window) == before, "{size:?} {scroll}");
            // Une demi-seconde plus tard, ce qui est là répond.
            quick(&mut window, item.center(), 8);
            calm(&mut window);
            answers += usize::from(state(&window) != before);
        }
        assert!(answers > 0, "{size:?}");
    }
}

/// Dans une petite fenêtre, la liste des pages prend la place du menu : le second clic n'en ajoute pas une.
#[test]
fn le_second_clic_n_atteint_pas_la_liste_venue_a_la_place_du_menu() {
    let mut window = sized([470.0, 540.0], Sample::Siege);
    ports(&mut window, "SW-Core");
    let menu = named(&window, Role::Button, "Actions sur l'équipement").unwrap();
    quick(&mut window, menu.center(), 40);
    let item = named(&window, Role::MenuItem, "Montrer aussi sur…")
        .unwrap()
        .center();
    let before = state(&window);
    for _ in 0..2 {
        quick(&mut window, item, 8);
    }
    calm(&mut window);
    assert!(state(&window) == before);
    quick(&mut window, item, 8);
    calm(&mut window);
    assert!(
        state(&window) != before,
        "une demi-seconde plus tard, elle répond"
    );
}

/// Le plan non plus : le menu du clic droit, puis une question.
#[test]
fn le_second_clic_ne_traverse_ni_menu_ni_question_sur_le_plan() {
    for size in [[470.0, 540.0], [1280.0, 800.0], [3440.0, 1440.0]] {
        let mut window = sized(size, Sample::Siege);
        let core = at(&window, "SW-Core");
        window.event(Event::PointerMoved(core));
        for pressed in [true, false] {
            window.event(button(PointerButton::Secondary, core, pressed));
            window.step();
        }
        window.run_steps(40);
        let item = named(&window, Role::MenuItem, "Copier").unwrap().center();
        for _ in 0..2 {
            quick(&mut window, item, 8);
        }
        calm(&mut window);
        assert_eq!(names_chosen(&window), ["SW-Core"], "{size:?}");
        quick(&mut window, item, 8);
        calm(&mut window);
        assert_ne!(
            names_chosen(&window),
            ["SW-Core"],
            "{size:?} : le plan est dessous"
        );

        // Dès maintenant : sinon, le travail serait gardé, et kyfTopo se fermerait sans rien demander.
        let nowhere = kyf_desktop::store::Nowhere::new(false);
        window.state_mut().set_store(Box::new(nowhere));
        let own = id(&window, "SW-Core");
        window.state_mut().session_mut().select(Some(own));
        window.key_press(Key::Delete);
        settle(&mut window);
        let own = id(&window, "PC-101");
        window.state_mut().session_mut().select(Some(own));
        calm(&mut window);
        ask_to_close(&mut window);
        window.run_steps(60);
        let no = named(&window, Role::Button, "Rester").unwrap().center();
        for _ in 0..2 {
            quick(&mut window, no, 8);
            assert!(named(&window, Role::Button, "Rester").is_none(), "{size:?}");
        }
        calm(&mut window);
        assert_eq!(names_chosen(&window), ["PC-101"], "{size:?}");
    }
}

/// Le second clic, perdu, n'ôte pas le clavier au champ que le premier vient d'ouvrir : une lettre s'y écrit, elle n'ouvre pas le catalogue.
#[test]
fn un_clic_perdu_laisse_le_clavier_au_champ() {
    const ADDS: &str = "Ajouter une relation";
    for size in [[470.0, 540.0], [1280.0, 640.0], [1280.0, 800.0]] {
        let after = |clicks: usize| {
            let mut window = sized(size, Sample::Siege);
            ports(&mut window, "SW-Core");
            tab(&mut window, "Général");
            window.get_by_role_and_label(Role::Button, ADDS).scroll_to_me();
            calm(&mut window);
            let place = named(&window, Role::Button, ADDS).unwrap();
            for _ in 0..clicks {
                quick(&mut window, place.center(), 6);
            }
            calm(&mut window);
            // Le tiroir a défilé jusqu'au champ : le bouton n'est plus sous la souris.
            assert_ne!(named(&window, Role::Button, ADDS), Some(place), "{size:?}");
            let keyboard = focused(&window);
            letters(&mut window, "a");
            settle(&mut window);
            let catalog = window.query_all_by_label_contains("Ajouter : ").count();
            (keyboard, catalog, value(&window, "Équipement"))
        };
        let (one, two) = (after(1), after(2));
        assert_eq!(one.0.as_deref(), Some("Équipement"), "{size:?}");
        assert_eq!((one.1, one.2.as_str()), (0, "a"), "{size:?}");
        assert_eq!(one, two, "{size:?}");
    }
}

/// Un bouton des réglages ne prend pas le clavier à la souris : il revient à la ligne de ce port, pas à celle du dernier déplié.
#[test]
fn un_bouton_d_un_port_rend_le_clavier_a_sa_ligne() {
    for size in [[470.0, 540.0], [1280.0, 800.0], [3440.0, 1440.0]] {
        let mut window = sized(size, Sample::Siege);
        ports(&mut window, "SW-Core");
        unfold(&mut window, "1/8");
        unfold(&mut window, "1/6");
        press_in(&mut window, "1/8", Role::Button, "Désactiver");
        calm(&mut window);
        assert!(device(&window, "SW-Core").interfaces[7].disabled, "{size:?}");
        let keyboard = focused(&window).unwrap_or_default();
        assert!(keyboard.starts_with("Port 1/8,"), "{size:?} {keyboard}");
    }
}

/// Cochées vite, là où on les voit avant le premier clic, les premières lignes sont toutes choisies : aucune ne bouge ni n'est couverte
/// tant que la souris y est. Le second rang de la bande vient quand elle s'en va, et la première ligne se voit encore.
#[test]
fn les_premieres_lignes_se_cochent_la_ou_on_les_voit() {
    for size in [[470.0, 540.0], [620.0, 700.0], [1280.0, 800.0], [3440.0, 1440.0]] {
        for steps in [4, 24, 60] {
            let what = format!("{size:?} {steps}");
            let mut window = sized(size, Sample::Siege);
            ports(&mut window, "SW-Core");
            to_top(&mut window);
            if size[1] < 600.0 {
                bring(&mut window, "1/3");
            }
            let names = ["1/1", "1/2", "1/3"];
            let places = names.map(|name| row(&window, name));
            let stays = |window: &Window| {
                assert_eq!(
                    names.map(|name| row(window, name).top()),
                    places.map(|own| own.top()),
                    "{what}"
                );
                if let Some(cross) = named(window, Role::Button, CROSS) {
                    assert!(
                        cross.bottom() <= places[0].top(),
                        "{what} {cross:?} {places:?} {:?}",
                        area(window, DRAWER)
                    );
                }
            };
            let check = |window: &mut Window| {
                for place in places {
                    quick(window, place.left_top() + vec2(8.0, 15.0), steps);
                    stays(window);
                }
            };
            check(&mut window);
            settle(&mut window);
            assert!(
                window.query_by_label("3 ports choisis, dont 3 reliés").is_some(),
                "{what}"
            );
            assert!(named(&window, Role::Button, "Trunk…").is_none(), "{what}");
            // Sa place était à des lignes, au plus bas : elle attend.
            let cross = named(&window, Role::Button, CROSS);
            assert!(cross.is_some() || size[1] < 600.0, "{what}");

            off_rows(&mut window);
            let band = named(&window, Role::Button, "Trunk…").unwrap();
            let first = row(&window, "1/1");
            assert!(first.top() >= band.bottom(), "{what} {first:?} {band:?}");
            assert!(area(&window, DRAWER).contains_rect(first), "{what}");
            assert!(
                cross.is_none() || named(&window, Role::Button, CROSS) == cross,
                "{what}"
            );

            if size[1] < 600.0 {
                // Les deux autres sont descendues sous le bord.
                continue;
            }
            // Laissées l'une après l'autre : la bande s'en va, et rien ne remonte sous la souris.
            let places = names.map(|name| row(&window, name));
            for place in places {
                quick(&mut window, place.left_top() + vec2(8.0, 15.0), steps.max(32));
                assert_eq!(
                    names.map(|name| row(&window, name).top()),
                    places.map(|own| own.top()),
                    "{what}"
                );
            }
            assert!(named(&window, Role::Button, CROSS).is_none(), "{what}");
            // Une autre, sans être parti : de même.
            quick(&mut window, places[1].left_top() + vec2(8.0, 15.0), 32);
            assert_eq!(row(&window, "1/2"), places[1], "{what}");
            quick(&mut window, places[1].left_top() + vec2(8.0, 15.0), 32);
            off_rows(&mut window);
            let gap = row(&window, "1/1").top()
                - named(&window, Role::CheckBox, "Tous les ports").unwrap().bottom();
            assert!((0.0..8.0).contains(&gap), "{what} {gap}");
        }
    }
}

/// Défilée, la liste a des lignes là où la bande vient : tant que la souris y est, aucune ne bouge ni ne se couvre, et la bande attend.
#[test]
fn la_bande_attend_de_ne_couvrir_aucune_ligne() {
    for size in [[470.0, 540.0], [1280.0, 800.0], [3440.0, 1440.0]] {
        let mut window = sized(size, Sample::Siege);
        ports(&mut window, "SW-Core");
        let tall = area(&window, DRAWER).height();
        if size[1] > 1000.0 {
            unfold(&mut window, "1/3");
        }
        bring(&mut window, "1/28");
        let all: Vec<_> = (1..=28).map(|rank| format!("1/{rank}")).collect();
        let places: Vec<_> = all.iter().map(|name| (name, named_row(&window, name))).collect();
        let whole: Vec<_> = places
            .iter()
            .filter_map(|(name, own)| Some((name, (*own)?)))
            .collect();
        let whole: Vec<_> = whole
            .into_iter()
            .filter(|(_, own)| own.height() >= 29.0)
            .collect();
        assert!(whole.len() > 3, "{size:?} {tall}");
        // De bas en haut, jusqu'à la première que l'on voit entière.
        for (count, (name, place)) in whole.iter().rev().enumerate() {
            quick(&mut window, place.left_top() + vec2(8.0, 15.0), 32);
            assert_eq!(named_row(&window, name), Some(*place), "{size:?} {name}");
            assert!(named(&window, Role::Button, CROSS).is_none(), "{size:?} {name}");
            let text = if count == 0 {
                "1 port choisi".to_owned()
            } else {
                format!("{} ports choisis", count + 1)
            };
            assert!(
                window.query_all_by_label_contains(&text).next().is_some(),
                "{size:?} {text}"
            );
        }
        off_rows(&mut window);
        let band = named(&window, Role::Button, "Trunk…").unwrap();
        assert!(area(&window, DRAWER).contains_rect(band), "{size:?}");
        // La dernière cochée se voit encore.
        let last = named_row(&window, whole[0].0).unwrap();
        assert!(last.top() >= band.bottom(), "{size:?} {last:?} {band:?}");
    }
}

fn named_row(window: &Window, name: &str) -> Option<egui::Rect> {
    let start = format!("Port {name},");
    let all = window.query_all_by_role(Role::ListBoxOption);
    let mut own = all.filter(|one| {
        let node = one.accesskit_node();
        node.raw_bounds().is_some() && node.label().unwrap_or_default().starts_with(&start)
    });
    own.find(|one| one.rect().width() > 200.0).map(|one| one.rect())
}

/// Le doigt levé n'est plus sur rien : la bande a tout de suite ses deux rangs, et la ligne touchée descend juste assez.
#[test]
fn au_doigt_la_bande_vient_entiere() {
    let mut window = wide();
    ports(&mut window, "SW-Core");
    to_top(&mut window);
    let place = row(&window, "1/1");
    let at = place.left_top() + vec2(8.0, 15.0);
    window.event(Event::PointerMoved(at));
    window.event(button(PointerButton::Primary, at, true));
    window.step();
    window.event(button(PointerButton::Primary, at, false));
    window.event(Event::PointerGone);
    window.run_steps(10);
    let band = named(&window, Role::Button, "Trunk…").unwrap();
    let first = row(&window, "1/1");
    assert!(
        (0.0..16.0).contains(&(first.top() - band.bottom())),
        "{first:?} {band:?}"
    );
}

#[cfg(windows)]
mod images {
    use super::*;
    use std::path::PathBuf;
    use std::sync::PoisonError;

    #[test]
    #[ignore = "ne contrôle rien : à lancer avec --ignored pour regarder les images"]
    fn ecrire_la_bande() {
        let folder = std::env::var_os("KYFTOPO_CAPTURES").map(PathBuf::from).unwrap();
        let _turn = crate::images::TURN.lock().unwrap_or_else(PoisonError::into_inner);
        std::fs::create_dir_all(&folder).unwrap();
        // Une liste en haut, puis défilée ; la souris sur les lignes, puis partie.
        let scenes: [(&str, &[&str]); 2] = [
            ("en-haut", &["1/1", "1/2", "1/3"]),
            ("defilee", &["1/15", "1/16"]),
        ];
        for (tone, theme) in [
            ("clair", Theme::Light),
            ("fonce", Theme::Dark),
            ("contraste", Theme::Dark),
        ] {
            for size in [[470.0, 540.0], [1280.0, 800.0], [3440.0, 1440.0]] {
                for (name, all) in scenes {
                    let app = App::with(Sample::Siege, "Carte d'essai".to_owned());
                    let mut window = fresh(builder(theme, size, 1.0).wgpu(), app);
                    window.state_mut().draw_window(true);
                    if tone == "contraste" {
                        theme::set_contrast(&window.ctx, true);
                    }
                    settle(&mut window);
                    ports(&mut window, "SW-Core");
                    to_top(&mut window);
                    // Sans bouger la liste entre deux : la souris ne quitte pas les lignes.
                    bring(&mut window, all[0]);
                    for one in all {
                        let place = named_row(&window, one).filter(|own| own.height() >= 29.0);
                        if let Some(place) = place {
                            quick(&mut window, place.left_top() + vec2(8.0, 15.0), 32);
                        }
                    }
                    for (rank, state) in ["souris-dessus", "souris-partie"].into_iter().enumerate() {
                        if rank > 0 {
                            off_rows(&mut window);
                        }
                        let file = format!("{name}-{state}-{tone}-{}x{}.png", size[0], size[1]);
                        window.render().unwrap().save(folder.join(file)).unwrap();
                    }
                }
            }
        }
    }
}
