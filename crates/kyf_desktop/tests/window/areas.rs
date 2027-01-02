//! Les zones : les tracer, les prendre en main, les régler (planche 2L).

use super::add::{letters, message};
use super::cable::{document, find, press, put};
use super::modify::{at, click, drag, names_chosen, release};
use super::ports::{id, key};
use super::properties::undo;
use super::*;
use kyf_app::AreaSetting;
use kyf_app::model::{Area, AreaKind, AreaShape};

const SIZES: [[f32; 2]; 4] = [[470.0, 540.0], [900.0, 700.0], [1280.0, 800.0], [3440.0, 1440.0]];
const BAR: &str = "Zone choisie";

const FLOOR: [&str; 3] = ["SW-Etage1", "PC-101", "Borne-Etage1"];

fn sized(theme: Theme, size: [f32; 2]) -> Window {
    let app = App::with(Sample::Siege, "Carte d'essai".to_owned());
    let mut window = mount(builder(theme, size, 1.0), app);
    settle(&mut window);
    window
}

fn areas(window: &Window) -> Vec<Area> {
    window.state().session().document().areas().to_vec()
}

/// Clique à la souris au milieu de ce nœud.
#[track_caller]
fn point_at(window: &mut Window, role: Role, name: &str) {
    let place = find(window, role, name).unwrap().rect().center();
    click(window, place, Modifiers::NONE);
    settle(window);
}

/// Ouvre le menu « Zone » et y choisit cette ligne.
#[track_caller]
fn pick(window: &mut Window, name: &str) {
    point_at(window, Role::Button, "Zone");
    point_at(window, Role::MenuItem, name);
}

/// Écrit le nom de la zone qui vient d'arriver.
fn name_it(window: &mut Window, name: &str) {
    letters(window, name);
    key(window, Key::Enter);
    settle(window);
}

/// Une zone autour du premier étage.
pub(crate) fn around(window: &mut Window, name: &str) -> Area {
    let ids = FLOOR.map(|name| id(window, name));
    window.state_mut().session_mut().select_only(ids);
    settle(window);
    window.key_press(Key::Z);
    typed(window, "z");
    settle(window);
    name_it(window, name);
    let own = areas(window);
    own.iter().find(|area| area.name == name).unwrap().clone()
}

/// Le coin de cette zone dans la fenêtre.
fn place(window: &Window, name: &str) -> egui::Rect {
    let session = window.state().session();
    let mut areas = session.sheet().areas().iter();
    let area = areas.find(|area| area.name == name).unwrap();
    let place = session.place_of_area(area);
    let pos = |point: Point| pos2(point.x as f32, point.y as f32);
    egui::Rect::from_min_max(pos(place.min), pos(place.max))
}

/// Où prendre cette zone : sur son bord gauche, entre deux poignées.
pub(crate) fn grip(window: &Window, name: &str) -> egui::Pos2 {
    let place = place(window, name);
    pos2(place.left(), place.top() + 0.7 * place.height())
}

#[test]
fn le_menu_trace_une_zone_puis_son_nom_s_ecrit() {
    let mut window = sized(Theme::Light, [1280.0, 800.0]);
    pick(&mut window, "Salle");
    assert!(message(&window).contains("Salle : tracez le cadre, ou cliquez. Échap pour renoncer."));
    let from = at(&window, "SRV-Web") + vec2(-80.0, -40.0);
    drag(&mut window, from, from + vec2(160.0, 100.0));
    release(&mut window, from + vec2(160.0, 100.0));
    settle(&mut window);
    let [area] = &areas(&window)[..] else {
        panic!("une seule zone")
    };
    assert_eq!((area.kind, &*area.name), (AreaKind::Room, "Salle"));
    assert!(is_shown(&window, BAR));
    name_it(&mut window, "Baie 2");
    assert_eq!(areas(&window)[0].name, "Baie 2");
    assert!(names(&window).iter().any(|(text, ..)| text == "Baie 2"));
    undo(&mut window);
    undo(&mut window);
    assert!(areas(&window).is_empty());
}

#[test]
fn les_lettres_du_nom_n_agissent_pas_sur_le_plan() {
    let mut window = sized(Theme::Light, [1280.0, 800.0]);
    let before = document(&window).devices().len();
    let area = around(&mut window, "zvhpdlmc");
    assert_eq!(area.name, "zvhpdlmc");
    assert_eq!(areas(&window).len(), 1);
    assert_eq!(document(&window).devices().len(), before);
}

#[test]
fn entourer_puis_deplacer_emporte_tout_et_se_defait_en_un_pas() {
    let mut window = sized(Theme::Light, [1280.0, 800.0]);
    let ids = FLOOR.map(|name| id(&window, name));
    window.state_mut().session_mut().select_only(ids.clone());
    settle(&mut window);
    point_at(&mut window, Role::Button, "Zone");
    point_at(&mut window, Role::MenuItem, "Entourer les 3 équipements");
    name_it(&mut window, "Étage 1");
    let before = document(&window);
    let grip = grip(&window, "Étage 1");
    drag(&mut window, grip, grip + vec2(60.0, 40.0));
    let said = window.output().shapes.iter().any(|own| {
        matches!(&own.shape, Shape::Text(text) if text.galley.text() == "3 équipements suivent. Alt : la zone seule.")
    });
    assert!(said);
    release(&mut window, grip + vec2(60.0, 40.0));
    settle(&mut window);
    let after = document(&window);
    for own in &ids {
        let moved = |document: &kyf_app::model::Document| document.device(own).unwrap().position;
        assert_ne!(moved(&before), moved(&after));
    }
    undo(&mut window);
    assert_eq!(document(&window), before);
}

#[test]
fn la_petite_barre_regle_la_sorte_la_couleur_la_forme_et_le_cadenas() {
    for size in SIZES {
        let mut window = sized(Theme::Light, size);
        around(&mut window, "Étage 1");
        press(&mut window, Role::Button, "Sorte : zone");

        press(&mut window, Role::MenuItemRadio, "Bâtiment");
        let own = |window: &Window| areas(window).remove(0);
        assert_eq!(own(&window).kind, AreaKind::Building, "{size:?}");
        assert_eq!(own(&window).name, "Étage 1");
        press(&mut window, Role::Button, "Couleur : bleu");
        press(&mut window, Role::MenuItemRadio, "Rouge");
        press(&mut window, Role::RadioButton, "Arrondi");
        assert!(own(&window).color.is_some());
        assert_eq!(own(&window).shape, AreaShape::Rounded, "le menu reste ouvert");
        key(&mut window, Key::Escape);
        press(&mut window, Role::Button, "Verrouiller sa place");
        assert!(own(&window).locked);
        press(&mut window, Role::Button, "Déverrouiller sa place");
        press(&mut window, Role::Button, "Retirer la zone");
        assert!(areas(&window).is_empty(), "{size:?}");
        assert!(message(&window).contains("Étage 1 retirée. Ce qu'elle contenait reste."));
        assert_eq!(names_chosen(&window), <[String; 0]>::default());
    }
}

#[test]
fn la_petite_barre_tient_dans_la_fenetre_sous_les_autres() {
    for size in SIZES {
        let mut window = sized(Theme::Light, size);
        around(&mut window, "Étage 1");
        let bar = area(&window, BAR);
        assert!(is_shown(&window, BAR), "{size:?}");
        let all = egui::Rect::from_min_size(egui::Pos2::ZERO, size.into());
        assert!(all.contains_rect(bar), "{size:?} {bar:?}");
        for other in bars(&window) {
            assert!(!other.intersects(bar), "{size:?} {other:?} {bar:?}");
        }
        assert_eq!(bar.height() > 60.0, size[0] < 620.0, "{size:?} {bar:?}");
    }
}

/// Dans la plus petite fenêtre, elle se serre sous la zone plutôt que de cacher ce qui est au-dessus.
#[test]
fn la_petite_barre_se_pose_d_abord_dessous() {
    let mut window = sized(Theme::Light, [470.0, 540.0]);
    around(&mut window, "Étage 1");
    let (bar, own) = (area(&window, BAR), place(&window, "Étage 1"));
    assert!(bar.top() > own.bottom() + 3.0, "{bar:?} {own:?}");
}

/// La bulle qui dit ce qui suit ne cache aucun nom, même ceux qui bougent avec la zone.
#[test]
fn la_bulle_du_deplacement_ne_cache_aucun_nom() {
    for size in SIZES {
        let mut window = sized(Theme::Light, size);
        board(&mut window);
        for by in [vec2(24.0, 24.0), vec2(-30.0, 10.0), vec2(0.0, -40.0)] {
            let grip = grip(&window, "Salle serveurs");
            drag(&mut window, grip, grip + by);
            let all = names(&window);
            let rect = |(_, size, at, width): &(String, f32, egui::Pos2, f32)| {
                egui::Rect::from_min_size(*at, vec2(*width, *size * 1.2))
            };
            let said = window.output().shapes.iter().find_map(|own| match &own.shape {
                Shape::Text(text) if text.galley.text().contains("suivent. Alt") => {
                    Some(egui::Rect::from_min_size(text.pos, text.galley.size()))
                }
                _ => None,
            });
            let bubble = said.unwrap().expand2(vec2(8.0, 6.0));
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, size.into());
            assert!(screen.contains_rect(bubble), "{size:?} {bubble:?}");
            let on_plan = |name: &str| {
                let sheet = window.state().session().sheet();
                sheet.devices().iter().any(|own| own.name == name)
                    || sheet.areas().iter().any(|own| own.name == name)
            };
            for own in all.iter().filter(|own| on_plan(&own.0)) {
                assert!(
                    !rect(own).shrink(1.0).intersects(bubble),
                    "{size:?} {by:?} {own:?} {bubble:?}"
                );
            }
            release(&mut window, grip + by);
            settle(&mut window);
        }
    }
}

#[test]
fn un_message_ne_couvre_pas_la_petite_barre() {
    for size in SIZES {
        let mut window = sized(Theme::Light, size);
        around(&mut window, "Étage 1");
        let lock = |locked| {
            kyf_app::Command::Areas(kyf_app::AreaCommand::Set {
                objects: Vec::new(),
                setting: AreaSetting::Locked(locked),
            })
        };
        assert!(window.state_mut().session_mut().play(&lock(true)).is_ok());
        window.key_press_modifiers(Modifiers::COMMAND, Key::C);
        settle(&mut window);
        assert!(message(&window).contains("Copié"), "{}", message(&window));
        let (said, bar) = (area(&window, "Message"), area(&window, BAR));
        assert!(!said.intersects(bar), "{size:?} {said:?} {bar:?}");
    }
}

#[test]
fn un_nom_vide_enleve_le_titre_et_echap_rend_l_ancien() {
    let mut window = sized(Theme::Light, [1280.0, 800.0]);
    around(&mut window, "Étage 1");
    key(&mut window, Key::F2);
    letters(&mut window, "Autre");
    key(&mut window, Key::Escape);
    assert_eq!(areas(&window)[0].name, "Étage 1");
    key(&mut window, Key::F2);
    key(&mut window, Key::Delete);
    key(&mut window, Key::Enter);
    settle(&mut window);
    assert_eq!(areas(&window)[0].name, "");
}

#[test]
fn cliquer_ailleurs_ou_changer_de_page_garde_le_nom() {
    let mut window = sized(Theme::Light, [1280.0, 800.0]);
    around(&mut window, "Étage 1");
    key(&mut window, Key::F2);
    letters(&mut window, "Bureaux");
    let core = at(&window, "SW-Core");
    click(&mut window, core, Modifiers::NONE);
    settle(&mut window);
    assert_eq!(areas(&window)[0].name, "Bureaux");
}

#[test]
fn au_clavier_entree_pose_la_zone_au_milieu() {
    let mut window = sized(Theme::Light, [1280.0, 800.0]);
    find(&window, Role::Button, "Zone").unwrap().focus();
    key(&mut window, Key::Enter);
    find(&window, Role::MenuItem, "Site").unwrap().focus();
    key(&mut window, Key::Enter);
    settle(&mut window);
    let [area] = &areas(&window)[..] else {
        panic!("une seule zone : {}", message(&window))
    };
    assert_eq!(area.kind, AreaKind::Site);
    assert_eq!((area.size.width, area.size.height), (288.0, 192.0));
    assert!(is_shown(&window, BAR));
}

#[test]
fn le_clic_droit_choisit_le_contenu_et_verrouille() {
    let mut window = sized(Theme::Light, [1280.0, 800.0]);
    around(&mut window, "Étage 1");
    window.key_press_modifiers(Modifiers::SHIFT, Key::F10);
    settle(&mut window);
    press(&mut window, Role::MenuItem, "Verrouiller sa place");
    assert!(areas(&window)[0].locked);
    window.key_press_modifiers(Modifiers::SHIFT, Key::F10);
    settle(&mut window);
    press(&mut window, Role::MenuItem, "Choisir ce qu'elle contient");
    let mut chosen = names_chosen(&window);
    chosen.sort();
    assert_eq!(chosen, ["Borne-Etage1", "PC-101", "SW-Etage1"]);
}

#[test]
fn en_lecture_seule_la_zone_se_voit_et_rien_ne_change() {
    let mut window = sized(Theme::Light, [1280.0, 800.0]);
    around(&mut window, "Étage 1");
    window.state_mut().session_mut().freeze(true);
    settle(&mut window);
    let before = document(&window);
    assert!(!is_shown(&window, BAR));
    assert!(
        find(&window, Role::Button, "Zone")
            .unwrap()
            .accesskit_node()
            .is_disabled()
    );
    let grip = grip(&window, "Étage 1");
    drag(&mut window, grip, grip + vec2(60.0, 40.0));
    release(&mut window, grip + vec2(60.0, 40.0));
    window.key_press(Key::Z);
    typed(&window, "z");
    key(&mut window, Key::Delete);
    key(&mut window, Key::F2);
    settle(&mut window);
    assert_eq!(document(&window), before);
}

#[test]
fn la_recherche_trouve_une_zone_et_y_mene() {
    let mut window = sized(Theme::Light, [900.0, 700.0]);
    let own = around(&mut window, "Salle serveurs");
    window.state_mut().session_mut().select(None);
    seek(&mut window);
    letters(&mut window, "salle");
    settle(&mut window);
    key(&mut window, Key::Enter);
    settle(&mut window);
    assert_eq!(window.state().session().selection(), [own.id]);
}

#[test]
fn une_zone_est_dessinee_avant_les_cables_et_les_icones() {
    let mut window = sized(Theme::Light, [1280.0, 800.0]);
    around(&mut window, "Étage 1");
    window.state_mut().session_mut().select(None);
    settle(&mut window);
    let wanted = place(&window, "Étage 1");
    let shapes = &window.output().shapes;
    let rank = shapes.iter().position(|own| {
        matches!(&own.shape, Shape::Rect(rect) if (rect.rect.width() - wanted.width()).abs() < 2.0 && (rect.rect.height() - wanted.height()).abs() < 2.0)
    });
    let title = shapes
        .iter()
        .position(|own| matches!(&own.shape, Shape::Text(text) if text.galley.text() == "SW-Etage1"));
    assert!(rank.unwrap() < title.unwrap());
}

#[test]
fn glisser_l_ecran_au_milieu_d_un_deplacement_ne_perd_aucune_zone() {
    let mut window = sized(Theme::Light, [1280.0, 800.0]);
    around(&mut window, "Étage 1");
    let core = at(&window, "SW-Core");
    drag(&mut window, core, core + vec2(60.0, 0.0));
    let shown = window
        .output()
        .shapes
        .iter()
        .any(|own| matches!(&own.shape, Shape::Text(text) if text.galley.text() == "Étage 1"));
    assert!(shown);
    release(&mut window, core + vec2(60.0, 0.0));
}

/// Deux zones, comme sur la planche : la salle et l'étage.
fn board(window: &mut Window) {
    around(window, "Étage 1");
    let blue = AreaSetting::Kind(AreaKind::Building);
    let chosen = window.state().session().selection().to_vec();
    let set = kyf_app::AreaCommand::Set {
        objects: chosen,
        setting: blue,
    };
    let command = kyf_app::Command::Areas(set);
    window.state_mut().session_mut().play(&command).unwrap();
    let servers = ["SW-Serveurs", "SRV-Web", "SRV-Fichiers"].map(|name| id(window, name));
    window.state_mut().session_mut().select_only(servers);
    settle(window);
    window.key_press(Key::Z);
    typed(window, "z");
    settle(window);
    name_it(window, "Salle serveurs");
    let chosen = window.state().session().selection().to_vec();
    let set = kyf_app::AreaCommand::Set {
        objects: chosen,
        setting: AreaSetting::Kind(AreaKind::Room),
    };
    let command = kyf_app::Command::Areas(set);
    window.state_mut().session_mut().play(&command).unwrap();
    settle(window);
}

#[test]
fn les_deux_zones_de_la_planche_ne_cachent_aucun_nom() {
    for size in SIZES {
        let mut window = sized(Theme::Dark, size);
        board(&mut window);
        put_back(&mut window);
        let all = names(&window);
        let titles = all
            .iter()
            .filter(|(text, ..)| text == "Étage 1" || text.starts_with("Salle"));
        for (text, size_, at, width) in titles {
            let own = egui::Rect::from_min_size(*at, vec2(*width, *size_ * 1.2));
            for (other, other_size, place, wide) in &all {
                let other_place = egui::Rect::from_min_size(*place, vec2(*wide, *other_size * 1.2));
                assert!(
                    other == text || !own.intersects(other_place),
                    "{size:?} {text} {other}"
                );
            }
        }
    }
}

fn put_back(window: &mut Window) {
    let own = document(window);
    put(window, own);
}

#[cfg(windows)]
mod images {
    use super::*;
    use std::path::PathBuf;
    use std::sync::PoisonError;

    type Act = fn(&mut Window);

    fn hover(window: &mut Window, role: Role, name: &str) {
        let place = find(window, role, name).unwrap().rect().center();
        window.event(Event::PointerMoved(place));
    }

    #[test]
    #[ignore = "ne contrôle rien : à lancer avec --ignored pour regarder les images"]
    fn ecrire_les_zones() {
        let folder = std::env::var_os("KYFTOPO_CAPTURES").map(PathBuf::from).unwrap();
        let _turn = crate::images::TURN.lock().unwrap_or_else(PoisonError::into_inner);
        std::fs::create_dir_all(&folder).unwrap();
        let scenes: [(&str, Act); 9] = [
            ("01-choisie", board),
            ("02-menu", |window| {
                point_at(window, Role::Button, "Zone");
                hover(window, Role::MenuItem, "Salle");
            }),
            ("03-entourer", |window| {
                let ids = FLOOR.map(|name| id(window, name));
                window.state_mut().session_mut().select_only(ids);
                settle(window);
                point_at(window, Role::Button, "Zone");
            }),
            ("04-tracer", |window| {
                pick(window, "Bâtiment");
                let from = at(window, "SW-Etage1") + vec2(-90.0, -40.0);
                drag(window, from, at(window, "Borne-Etage1") + vec2(60.0, 50.0));
            }),
            ("05-deplacer", |window| {
                board(window);
                let grip = grip(window, "Salle serveurs");
                drag(window, grip, grip + vec2(24.0, 24.0));
            }),
            ("06-couleur", |window| {
                board(window);
                press(window, Role::Button, "Couleur : violet");
                press(window, Role::RadioButton, "Arrondi");
            }),
            ("07-verrouillee", |window| {
                board(window);
                press(window, Role::Button, "Verrouiller sa place");
                window.key_press_modifiers(Modifiers::SHIFT, Key::F10);
            }),
            ("08-nom", |window| {
                board(window);
                key(window, Key::F2);
            }),
            ("09-lecture-seule", |window| {
                board(window);
                window.state_mut().session_mut().freeze(true);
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
                    let mut window = mount(builder(theme, size, 1.0).wgpu(), app);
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

/// Presse ce qui a le clavier comme le fait Windows, où Espace écrit aussi sa lettre, puis tape `then` dans la même image.
fn push_key(window: &mut Window, pressed: Key, then: &str) {
    let letters = (pressed == Key::Space).then_some(" ").into_iter();
    let letters = letters.chain((!then.is_empty()).then_some(then));
    let letters: Vec<Event> = letters.map(|text| Event::Text(text.to_owned())).collect();
    let events = &mut window.input_mut().events;
    events.push(Event::Key {
        key: pressed,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    });
    events.extend(letters);
    settle(window);
}

/// Donne le clavier à ce bouton, ou à cette ligne de menu.
#[track_caller]
fn give(window: &mut Window, role: Role, name: &str) {
    find(window, role, name).unwrap().focus();
    window.step();
}

/// Le champ qui a le clavier : son nom, et ce qu'il contient.
fn writing(window: &Window) -> Option<(String, String)> {
    let mut all = window.root().children_recursive();
    let field = all.find(|node| node.accesskit_node().is_focused())?;
    let node = field.accesskit_node();
    let is_field = node.role() == Role::TextInput;
    is_field.then(|| (node.label().unwrap_or_default(), node.value().unwrap_or_default()))
}

/// La touche qui presse un bouton n'est pas pour le champ qu'il ouvre : elle ne le ferme pas et n'y écrit rien. Les lettres qui suivent,
/// même dans la même image, sont pour lui.
#[test]
fn la_touche_qui_ouvre_un_champ_ne_le_referme_pas_et_n_y_ecrit_rien() {
    type Open = (fn(&mut Window), Role, &'static str, &'static str, &'static str);
    let menu: fn(&mut Window) = |window| {
        around(window, "Étage 1");
        window.key_press_modifiers(Modifiers::SHIFT, Key::F10);
        settle(window);
    };
    let pages: fn(&mut Window) = |window| {
        window
            .get_by_role_and_label(Role::Tab, "Page 1, page 1 sur 1")
            .focus();
        window.step();
        push_key(window, Key::ArrowDown, "");
        settle(window);
        point_at(window, Role::Button, "Actions de la page, Page 1");
    };
    let core: fn(&mut Window) = |window| {
        let core = id(window, "SW-Core");
        window.state_mut().session_mut().select_only([core]);
        settle(window);
    };
    let zone: fn(&mut Window) = |window| point_at(window, Role::Button, "Zone");
    let all: [Open; 6] = [
        (zone, Role::MenuItem, "Salle", "Nom de la zone", "Salle"),
        (menu, Role::MenuItem, "Renommer", "Nom de la zone", "Étage 1"),
        (pages, Role::MenuItem, "Renommer", "Nom de la page", "Page 1"),
        (|_| {}, Role::Button, "Ajouter", CATALOG_SEARCH, ""),
        // La loupe, là où l'en-tête n'a pas la place du champ.
        (|_| {}, Role::Button, SEARCH, SEARCH, ""),
        (core, Role::Button, "Propriétés", "Nom", "SW-Core"),
    ];
    for (open, role, name, field, before) in all {
        for pressed in [Key::Enter, Key::Space] {
            let wide = if name == SEARCH { 620.0 } else { 1280.0 };
            let mut window = sized(Theme::Light, [wide, 800.0]);
            open(&mut window);
            give(&mut window, role, name);
            push_key(&mut window, pressed, "");
            let found = writing(&window);
            assert_eq!(
                found,
                Some((field.to_owned(), before.to_owned())),
                "{name} {pressed:?}"
            );
            letters(&mut window, "Quai");
            settle(&mut window);
            let found = writing(&window);
            assert_eq!(
                found,
                Some((field.to_owned(), "Quai".to_owned())),
                "{name} {pressed:?}"
            );
        }
    }
    for pressed in [Key::Enter, Key::Space] {
        let mut window = sized(Theme::Light, [1280.0, 800.0]);
        zone(&mut window);
        give(&mut window, Role::MenuItem, "Salle");
        push_key(&mut window, pressed, "Quai");
        assert_eq!(
            writing(&window),
            Some(("Nom de la zone".to_owned(), "Quai".to_owned()))
        );
        window.key_press(Key::Enter);
        settle(&mut window);
        assert!(writing(&window).is_none());
        let areas = window.state().session().document().areas();
        assert_eq!(areas.last().unwrap().name, "Quai");
    }
}
