//! Les textes et les notes : les poser, les écrire sur place, les régler (planche 2L).

use super::add::{letters, message};
use super::cable::{document, find};
use super::modify::{click, drag, release};
use super::page_list::{open_list, row};
use super::ports::key;
use super::properties::undo;
use super::*;
use kyf_app::model::{Document, Extent, Note, NoteKind, Page, Position};
use kyf_scene::note::NoteFrame;

const SIZES: [[f32; 2]; 3] = [[470.0, 540.0], [900.0, 700.0], [1280.0, 800.0]];
const BAR: &str = "Note choisie";
const FIELD: &str = "Texte de la note. Ctrl+Entrée pour terminer, Échap pour renoncer.";
const ROUTES: &str = "Réseau           Via\n10.20.0.0/16     192.0.2.1\n10.30.0.0/16     192.0.2.9";

pub(crate) fn sized(theme: Theme, size: [f32; 2], document: Document) -> Window {
    let mut app = App::with(Sample::Siege, "Carte d'essai".to_owned());
    *app.session_mut() = Session::new(document);
    let mut window = mount(builder(theme, size, 1.0), app);
    settle(&mut window);
    fit(&mut window);
    window
}

/// Tout le plan, entre les barres.
fn fit(window: &mut Window) {
    window.state_mut().session_mut().fit(kyf_app::session::Insets {
        left: 30.0,
        right: 30.0,
        top: 110.0,
        bottom: 90.0,
    });
    settle(window);
}

fn chosen(window: &Window) -> usize {
    window.state().session().selection().len()
}

fn plain() -> Window {
    sized(Theme::Light, [1280.0, 800.0], Sample::Siege.document())
}

fn note(name: &str, kind: NoteKind, text: &str, (x, y, width): (f64, f64, f64)) -> Note {
    let look = kyf_app::note_texts::look(kind);
    let frame = NoteFrame::new(Point::new(x, y), width, look, text);
    Note {
        size: Some(Extent {
            width,
            height: frame.rect.height(),
        }),
        ..Note::new(ObjectId::new(name), kind, text, Position { x, y })
    }
}

/// Le siège, avec un titre et une note de chaque sorte, à côté des équipements.
pub(crate) fn noted() -> Document {
    let document = Sample::Siege.document();
    let mut left = f64::MAX;
    let mut top = f64::MAX;
    for device in document.devices() {
        left = left.min(device.position.x);
        top = top.min(device.position.y);
    }
    let x = left - 420.0;
    let notes = vec![
        note(
            "titre",
            NoteKind::Text,
            "Site de Lyrane\nRez-de-chaussée et étage",
            (x, top - 20.0, 250.0),
        ),
        note(
            "info",
            NoteKind::Info,
            "Badge requis après 19 h. Demander l'accès à l'accueil.",
            (x, top + 50.0, 250.0),
        ),
        note(
            "attention",
            NoteKind::Warning,
            "Ne pas couper cette baie : elle alimente l'étage.",
            (x, top + 130.0, 250.0),
        ),
        note("routage", NoteKind::Routing, ROUTES, (x, top + 210.0, 270.0)),
    ];
    document.with_notes(notes).unwrap()
}

fn with_notes() -> Window {
    sized(Theme::Light, [1280.0, 800.0], noted())
}

fn notes(window: &Window) -> Vec<Note> {
    document(window).notes().to_vec()
}

fn text_of(window: &Window, name: &str) -> String {
    let notes = notes(window);
    let own = notes.iter().find(|note| note.id.as_str() == name);
    own.unwrap().text.clone()
}

/// La place de cette note dans la fenêtre.
pub(crate) fn place(window: &Window, name: &str) -> egui::Rect {
    let session = window.state().session();
    let note = session.note(&ObjectId::new(name)).unwrap();
    let place = session.place_of_note(note).unwrap();
    let pos = |point: Point| pos2(point.x as f32, point.y as f32);
    egui::Rect::from_min_max(pos(place.min), pos(place.max))
}

/// Clique à la souris au milieu de ce nœud.
#[track_caller]
fn point_at(window: &mut Window, role: Role, name: &str) {
    let place = find(window, role, name).unwrap().rect().center();
    click(window, place, Modifiers::NONE);
    settle(window);
}

#[track_caller]
fn pick(window: &mut Window, name: &str) {
    point_at(window, Role::Button, "Texte");
    point_at(window, Role::MenuItem, name);
}

/// Ce qui est dans le champ. `None` : on n'écrit pas.
fn field(window: &Window) -> Option<String> {
    let field = window.query_by_role_and_label(Role::MultilineTextInput, FIELD)?;
    Some(field.accesskit_node().value().unwrap_or_default())
}

fn choose(window: &mut Window, name: &str) {
    window
        .state_mut()
        .session_mut()
        .select_only([ObjectId::new(name)]);
    settle(window);
}

fn finish(window: &mut Window) {
    window.key_press_modifiers(Modifiers::COMMAND, Key::Enter);
    window.run();
    settle(window);
}

/// Un endroit vide du plan.
fn blank(window: &Window) -> egui::Pos2 {
    let mut places = (0..40).flat_map(|row| (0..60).map(move |column| (row, column)));
    let bars = bars(window);
    let session = window.state().session();
    let found = places.find_map(|(row, column)| {
        let at = pos2(60.0 + 20.0 * column as f32, 90.0 + 15.0 * row as f32);
        let all = [
            vec2(0.0, 0.0),
            vec2(250.0, 60.0),
            vec2(250.0, 0.0),
            vec2(0.0, 60.0),
        ];
        let is_free = |shift: egui::Vec2| {
            let at = at + shift;
            let point = Point::new(f64::from(at.x), f64::from(at.y));
            session.target_at(point).is_none() && !bars.iter().any(|bar| bar.contains(at))
        };
        all.into_iter().all(is_free).then_some(at)
    });
    found.unwrap()
}

#[test]
fn le_menu_pose_un_texte_la_ou_l_on_clique() {
    let mut window = plain();
    pick(&mut window, "Texte");
    assert!(message(&window).contains("Texte : cliquez où écrire. Échap pour renoncer."));
    let at = blank(&window);
    click(&mut window, at, Modifiers::NONE);
    settle(&mut window);
    assert_eq!(field(&window).as_deref(), Some(""));
    assert!(notes(&window).is_empty(), "rien n'est posé avant la fin");
    // Aucune lettre n'agit sur le plan, et Entrée va à la ligne.
    let before = document(&window);
    letters(&mut window, "tzvc");
    key(&mut window, Key::Enter);
    letters(&mut window, "suite");
    assert_eq!(field(&window).as_deref(), Some("tzvc\nsuite"));
    assert_eq!(document(&window), before);
    assert!(!is_shown(&window, BAR), "pas de petite barre pendant la frappe");
    finish(&mut window);
    assert_eq!(field(&window), None);
    let [own] = &notes(&window)[..] else {
        panic!("une seule note")
    };
    assert_eq!((own.kind, own.text.as_str()), (NoteKind::Text, "tzvc\nsuite"));
    assert_eq!(own.size.unwrap().width, 250.0);
    assert!(is_shown(&window, BAR));
    undo(&mut window);
    assert_eq!(document(&window), before, "un seul pas pour toute la frappe");
}

#[test]
fn t_puis_un_clic_ailleurs_garde_le_texte() {
    let mut window = plain();
    window.key_press(Key::T);
    typed(&window, "t");
    settle(&mut window);
    let at = blank(&window);
    click(&mut window, at, Modifiers::NONE);
    settle(&mut window);
    assert_eq!(
        field(&window).as_deref(),
        Some(""),
        "la lettre de l'outil ne s'écrit pas"
    );
    letters(&mut window, "Gardé");
    let away = pos2(at.x + 20.0, at.y + 300.0);
    click(&mut window, away, Modifiers::NONE);
    settle(&mut window);
    assert_eq!(field(&window), None);
    assert_eq!(notes(&window)[0].text, "Gardé");
}

#[test]
fn au_clavier_la_note_s_ecrit_au_milieu_du_plan() {
    let mut window = plain();
    window
        .get_by_role_and_label(Role::Button, "Texte")
        .click_accesskit();
    settle(&mut window);
    window
        .get_by_role_and_label(Role::MenuItem, "Routage")
        .click_accesskit();
    settle(&mut window);
    assert_eq!(field(&window).as_deref(), Some(""));
    letters(&mut window, "10.1.0.0/16  192.0.2.1");
    finish(&mut window);
    assert_eq!(notes(&window)[0].kind, NoteKind::Routing);
    assert_eq!(chosen(&window), 1);
}

#[test]
fn echap_rend_l_ancien_texte_et_une_note_neuve_ne_laisse_rien() {
    let mut window = with_notes();
    let before = document(&window);
    choose(&mut window, "info");
    key(&mut window, Key::F2);
    settle(&mut window);
    letters(&mut window, " Et plus.");
    assert!(field(&window).unwrap().ends_with("l'accueil. Et plus."));
    key(&mut window, Key::Escape);
    settle(&mut window);
    assert_eq!(field(&window), None);
    assert_eq!(document(&window), before);
    assert_eq!(chosen(&window), 1, "la note reste choisie");
    pick(&mut window, "Info");
    let at = blank(&window);
    click(&mut window, at, Modifiers::NONE);
    settle(&mut window);
    letters(&mut window, "Jamais");
    key(&mut window, Key::Escape);
    settle(&mut window);
    assert_eq!(document(&window), before);
}

#[test]
fn un_double_clic_reprend_le_texte_et_la_hauteur_suit() {
    let mut window = with_notes();
    let before = place(&window, "attention");
    for _ in 0..2 {
        click(&mut window, before.center(), Modifiers::NONE);
    }
    settle(&mut window);
    assert!(field(&window).is_some());
    for _ in 0..3 {
        key(&mut window, Key::Enter);
        letters(&mut window, "ligne");
    }
    finish(&mut window);
    let after = place(&window, "attention");
    // Le second clic ouvre le champ, et n'y choisit pas un mot.
    let text = text_of(&window, "attention");
    assert_eq!(
        text,
        "Ne pas couper cette baie : elle alimente l'étage.\nligne\nligne\nligne"
    );
    assert!(after.height() > before.height() + 20.0);
    assert_eq!(after.width(), before.width());
    undo(&mut window);
    assert_eq!(place(&window, "attention"), before);
}

#[test]
fn vider_une_note_la_retire_et_cela_s_annule() {
    let mut window = with_notes();
    choose(&mut window, "info");
    key(&mut window, Key::F2);
    window.key_press_modifiers(Modifiers::COMMAND, Key::A);
    window.run();
    key(&mut window, Key::Delete);
    assert_eq!(field(&window).as_deref(), Some(""));
    finish(&mut window);
    assert_eq!(notes(&window).len(), 3);
    assert!(
        message(&window).contains("1 note retirée."),
        "{}",
        message(&window)
    );
    undo(&mut window);
    assert_eq!(notes(&window).len(), 4);
}

/// Un collage qui ne tient pas ne colle rien, et le dit ; une dictée non plus. Près de la limite, le compte se voit.
#[test]
fn un_collage_trop_long_ne_se_coupe_pas() {
    let mut window = with_notes();
    choose(&mut window, "titre");
    key(&mut window, Key::F2);
    let before = field(&window).unwrap();
    let signs = before.chars().count();
    for event in [Event::Paste("x".repeat(4_000)), Event::Text("x".repeat(4_000))] {
        window.event(event);
        window.run();
        assert_eq!(field(&window).unwrap(), before);
        let wanted = format!(
            "Ce texte a 4\u{202f}{signs:03} signes, une note en garde 4\u{202f}000. Rien n'est collé."
        );
        assert!(message(&window).contains(&wanted), "{}", message(&window));
    }
    // Tout choisi, le même collage tient : il remplace.
    window.key_press_modifiers(Modifiers::COMMAND, Key::A);
    window.run();
    window.event(Event::Paste("y".repeat(3_950)));
    window.run();
    assert_eq!(field(&window).unwrap().len(), 3_950);
    let says = |window: &Window, wanted: &str| {
        let mut shapes = window.output().shapes.iter();
        shapes.any(|own| matches!(&own.shape, Shape::Text(text) if text.galley.text() == wanted))
    };
    assert!(says(&window, "3\u{202f}950 sur 4\u{202f}000"));
    window.event(Event::Paste("z".repeat(50)));
    window.run();
    assert!(says(&window, "4\u{202f}000 signes : la note est pleine."));
    letters(&mut window, "a");
    assert_eq!(field(&window).unwrap().chars().count(), 4_000);
    finish(&mut window);
    assert_eq!(text_of(&window, "titre").chars().count(), 4_000);
}

/// Une note plus haute que la fenêtre laisse sous elle la place du compte ; et pendant la frappe, l'ancien cadre ne dépasse pas du champ.
#[test]
fn le_compte_reste_sous_la_note() {
    for size in SIZES {
        let mut window = sized(Theme::Light, size, noted());
        choose(&mut window, "info");
        let chosen = |window: &Window| {
            let color = theme::color(kyf_scene::theme::Theme::Light, kyf_scene::Token::Selection);
            let shapes = window.output().shapes.iter();
            let shapes = shapes.filter(|own| match &own.shape {
                Shape::Rect(own) => own.stroke.color == color,
                _ => false,
            });
            shapes.count()
        };
        assert!(chosen(&window) > 0);
        key(&mut window, Key::F2);
        settle(&mut window);
        assert_eq!(chosen(&window), 1, "{size:?} : un seul cadre");
        window.event(Event::Paste("un deux ".repeat(485)));
        settle(&mut window);
        let mut shapes = window.output().shapes.iter();
        let count = shapes.find_map(|own| match &own.shape {
            Shape::Text(text) if text.galley.text().ends_with("sur 4\u{202f}000") => {
                Some(text.visual_bounding_rect())
            }
            _ => None,
        });
        let count = count.unwrap();
        let below = window
            .get_by_role_and_label(Role::MultilineTextInput, FIELD)
            .rect();
        assert!(
            count.top() > below.top() + 40.0 && count.bottom() < size[1],
            "{size:?} : {count:?} {below:?}"
        );
        for bar in bars(&window) {
            assert!(!bar.intersects(count), "{size:?} : {bar:?} {count:?}");
        }
    }
}

fn name_of_focus(window: &Window) -> String {
    super::modify::focused(window).unwrap_or_default()
}

/// Entrée ou Espace, dans un menu ou sur un bouton, ouvre le champ : elle n'y écrit rien, et ce qui suit s'y écrit.
#[test]
fn la_touche_qui_ouvre_le_champ_n_y_ecrit_rien() {
    for pressed in [Key::Enter, Key::Space] {
        for way in ["menu", "bouton"] {
            let mut window = with_notes();
            let press = |window: &mut Window| {
                let event = |down| Event::Key {
                    key: pressed,
                    physical_key: None,
                    pressed: down,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                };
                // Une vraie barre d'espace envoie aussi son signe, et ce que l'on tape vite arrive dans la même image.
                let input = window.input_mut();
                input.events.push(event(true));
                if pressed == Key::Space {
                    input.events.push(Event::Text(" ".to_owned()));
                }
                input.events.push(event(false));
                window.step();
                settle(window);
            };
            let before = if way == "menu" {
                find(&window, Role::Button, "Texte").unwrap().focus();
                key(&mut window, Key::Enter);
                settle(&mut window);
                for _ in 0..8 {
                    if name_of_focus(&window) == "Info" {
                        break;
                    }
                    key(&mut window, Key::ArrowDown);
                }
                assert_eq!(name_of_focus(&window), "Info");
                ""
            } else {
                choose(&mut window, "info");
                find(&window, Role::Button, "Écrire").unwrap().focus();
                window.step();
                "Badge requis après 19 h. Demander l'accès à l'accueil."
            };
            press(&mut window);
            assert_eq!(field(&window).as_deref(), Some(before), "{way} {pressed:?}");
            letters(&mut window, "Quai");
            assert_eq!(field(&window), Some(format!("{before}Quai")), "{way} {pressed:?}");
        }
    }
}

/// Le tableau du relecteur : 1 853 signes collés, que ses colonnes menaient à 15 954.
#[test]
fn un_tableau_colle_se_garde_comme_il_se_lit() {
    let table =
        "10.0.0.0/8\tSW-Coeur-Principal-Batiment-A-Etage-2\tGi1\n".to_owned() + &"1\t2\t3\n".repeat(300);
    for by_click in [false, true] {
        let mut window = with_notes();
        choose(&mut window, "info");
        key(&mut window, Key::F2);
        settle(&mut window);
        window.key_press_modifiers(Modifiers::COMMAND, Key::A);
        window.run();
        window.event(Event::Paste(table.clone()));
        window.run();
        let shown = field(&window).unwrap();
        assert!(!shown.contains('\t') && shown.chars().count() <= 4_000);
        if by_click {
            click(&mut window, pos2(1240.0, 400.0), Modifiers::NONE);
            settle(&mut window);
        } else {
            finish(&mut window);
        }
        assert_eq!(text_of(&window, "info"), shown.trim_end());
        assert!(window.query_by_role_and_label(Role::Button, "Copier").is_none());
    }
}

/// Une note écrite sur la deuxième page y est, et s'y voit.
#[test]
fn une_note_ecrite_reste_sur_la_page_regardee() {
    let name = |name: &str| Page {
        id: ObjectId::new(name),
        name: name.to_owned(),
    };
    let own = Sample::Siege.document();
    let pages = vec![name("Une"), name("Deux")];
    let pages = Document::paged("Deux", pages, own.devices().to_vec(), own.links().to_vec()).unwrap();
    let mut window = sized(Theme::Light, [1280.0, 800.0], pages);
    window.state_mut().session_mut().go_to_page(1);
    settle(&mut window);
    pick(&mut window, "Info");
    click(&mut window, pos2(640.0, 300.0), Modifiers::NONE);
    settle(&mut window);
    letters(&mut window, "Ici");
    finish(&mut window);
    assert_eq!(window.state().session().sheet().notes().len(), 1);
}

/// La petite barre ne cache ni une autre note, ni un équipement, tant qu'une place libre est proche.
#[test]
fn la_petite_barre_ne_cache_rien_quand_la_place_existe() {
    for size in SIZES {
        for own in ["titre", "info", "attention", "routage"] {
            let mut window = sized(Theme::Light, size, noted());
            choose(&mut window, own);
            let bar = area(&window, BAR);
            for other in ["titre", "info", "attention", "routage"] {
                assert!(
                    !bar.intersects(place(&window, other)),
                    "{size:?} {own} sur {other} : {bar:?}"
                );
            }
            let session = window.state().session();
            for device in session.sheet().devices() {
                let place = session.place(&device.id).unwrap();
                let pos = |point: Point| pos2(point.x as f32, point.y as f32);
                let place = egui::Rect::from_min_max(pos(place.min), pos(place.max));
                assert!(
                    !bar.intersects(place),
                    "{size:?} {own} sur {} : {bar:?}",
                    device.name
                );
            }
        }
    }
}

/// À 85 %, tout se lit. De loin, le survol et le lecteur d'écran donnent le texte entier, et jamais un bout d'adresse.
#[test]
fn de_loin_le_texte_entier_se_donne_au_survol() {
    for size in SIZES {
        let mut window = sized(Theme::Light, size, noted());
        let session = window.state_mut().session_mut();
        let view = session.view();
        session.set_view(View { zoom: 0.5, ..view });
        settle(&mut window);
        let text = |window: &Window| -> Vec<String> {
            let shapes = window.output().shapes.iter();
            let texts = shapes.filter_map(|own| match &own.shape {
                Shape::Text(text) => Some(text.galley.text().to_owned()),
                _ => None,
            });
            texts.collect()
        };
        assert!(text(&window).iter().any(|own| own == "2 routes"), "{size:?}");
        for (name, whole) in [("routage", ROUTES), ("info", "Demander l'accès à l'accueil.")] {
            // Au milieu de la fenêtre, et non sous l'en-tête.
            let at = place(&window, name).center();
            let session = window.state_mut().session_mut();
            let View { zoom, origin } = session.view();
            let by = (at - pos2(size[0] / 2.0, size[1] / 2.0)) / zoom as f32;
            let origin = Point::new(origin.x + f64::from(by.x), origin.y + f64::from(by.y));
            session.set_view(View { zoom, origin });
            settle(&mut window);
            let at = place(&window, name).center();
            window.event(Event::PointerMoved(at));
            settle(&mut window);
            window.run_steps(40);
            let shown = text(&window)
                .iter()
                .any(|own| own.replace('\n', " ").contains(&whole.replace('\n', " ")));
            assert!(shown, "{size:?} {name} {:?}", text(&window));
        }
        let heard = format!("Note : routage, {ROUTES}");
        assert!(window.query_by_label(&heard).is_some(), "{size:?}");
    }
}

/// La dernière lettre et Ctrl+Entrée dans la même image : rien ne se perd.
#[test]
fn tout_ce_qui_arrive_dans_une_image_s_ecrit() {
    let mut window = with_notes();
    choose(&mut window, "info");
    key(&mut window, Key::F2);
    let press = Event::Key {
        key: Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::COMMAND,
    };
    let events = [Event::Text(" Fin".to_owned()), Event::Text(".".to_owned()), press];
    window.input_mut().events.extend(events);
    window.step();
    settle(&mut window);
    assert!(text_of(&window, "info").ends_with("l'accueil. Fin."));
}

#[test]
fn la_petite_barre_change_la_sorte_reprend_le_texte_et_retire() {
    for size in SIZES {
        let mut window = sized(Theme::Light, size, noted());
        choose(&mut window, "attention");
        window
            .state_mut()
            .session_mut()
            .reveal_note(&ObjectId::new("attention"));
        settle(&mut window);
        assert!(is_shown(&window, BAR), "{size:?}");
        let text = text_of(&window, "attention");
        point_at(&mut window, Role::Button, "Note : attention");
        point_at(&mut window, Role::MenuItemRadio, "Routage");
        let own = notes(&window)[2].clone();
        assert_eq!((own.kind, own.text), (NoteKind::Routing, text.clone()));
        point_at(&mut window, Role::Button, "Écrire");
        assert_eq!(field(&window), Some(text));
        key(&mut window, Key::Escape);
        settle(&mut window);
        point_at(&mut window, Role::Button, "Retirer la note");
        assert_eq!(notes(&window).len(), 3);
    }
}

#[test]
fn une_poignee_regle_la_largeur_et_le_clavier_aussi() {
    let mut window = with_notes();
    choose(&mut window, "info");
    let own = place(&window, "info");
    let from = pos2(own.right(), own.center().y);
    drag(&mut window, from, from + vec2(80.0, 0.0));
    release(&mut window, from + vec2(80.0, 0.0));
    settle(&mut window);
    let wide = notes(&window)[1].size.unwrap().width;
    assert!(wide > 290.0, "{wide}");
    window.key_press_modifiers(Modifiers::COMMAND, Key::ArrowLeft);
    window.run();
    settle(&mut window);
    assert!(notes(&window)[1].size.unwrap().width < wide);
}

/// De très loin, le texte que l'on écrit garde douze pixels ; de très près, le champ tient dans la fenêtre.
#[test]
fn le_champ_se_lit_de_loin_et_tient_de_pres() {
    for zoom in [0.15, 1.0, 4.0] {
        for size in SIZES {
            let mut window = sized(Theme::Light, size, noted());
            choose(&mut window, "routage");
            let session = window.state_mut().session_mut();
            let view = session.view();
            session.set_view(View { zoom, ..view });
            key(&mut window, Key::F2);
            settle(&mut window);
            let place = window
                .get_by_role_and_label(Role::MultilineTextInput, FIELD)
                .rect();
            assert!(place.width() > 150.0, "{zoom} {size:?} : {place:?}");
            assert!(
                place.left() >= 0.0 && place.right() <= size[0],
                "{zoom} {size:?} : {place:?}"
            );
            let mut shapes = window.output().shapes.iter();
            let written = shapes.find_map(|own| match &own.shape {
                Shape::Text(text) if text.galley.text() == ROUTES => Some(text.galley.clone()),
                _ => None,
            });
            let written = written.unwrap();
            assert!(
                written.job.sections[0].format.font_id.size >= 12.0,
                "{zoom} {size:?}"
            );
            assert_eq!(written.rows.len(), 3, "{zoom} {size:?} : les colonnes tiennent");
        }
    }
}

#[test]
fn changer_de_page_pendant_la_frappe_ecrit_sur_la_bonne() {
    let mut pages = Sample::Siege.document();
    let name = |name: &str| Page {
        id: ObjectId::new(name),
        name: name.to_owned(),
    };
    pages = Document::paged(
        "Deux",
        vec![name("Une"), name("Deux")],
        pages.devices().to_vec(),
        pages.links().to_vec(),
    )
    .unwrap();
    let mut window = sized(Theme::Light, [1280.0, 800.0], pages);
    pick(&mut window, "Attention");
    let at = pos2(640.0, 300.0);
    click(&mut window, at, Modifiers::NONE);
    settle(&mut window);
    letters(&mut window, "Ici");
    open_list(&mut window);
    let place = row(&window, "Deux").center();
    click(&mut window, place, Modifiers::NONE);
    settle(&mut window);
    assert_eq!(window.state().session().page(), 1);
    let own = notes(&window);
    assert_eq!(own[0].text, "Ici");
    let pages = document(&window);
    assert_eq!(pages.page_rank(own[0].page.as_ref()), Some(0));
}

#[test]
fn la_recherche_mene_a_une_note() {
    let mut window = with_notes();
    window.key_press_modifiers(Modifiers::COMMAND, Key::F);
    window.run();
    letters(&mut window, "badge");
    window.run();
    assert!(
        message(&window).contains("1 note, Badge requis après 19 h"),
        "{}",
        message(&window)
    );
    key(&mut window, Key::Enter);
    settle(&mut window);
    let chosen = window.state().session().selection();
    assert_eq!(chosen, [ObjectId::new("info")]);
}

#[test]
fn le_clic_droit_et_la_lecture_seule() {
    let mut window = with_notes();
    let own = place(&window, "info").center();
    window.event(Event::PointerMoved(own));
    window.event(button(PointerButton::Secondary, own, true));
    window.event(button(PointerButton::Secondary, own, false));
    settle(&mut window);
    for name in ["Écrire", "Copier", "Dupliquer", "Retirer"] {
        assert!(find(&window, Role::MenuItem, name).is_some(), "{name}");
    }
    point_at(&mut window, Role::MenuItemRadio, "Attention");
    assert_eq!(notes(&window)[1].kind, NoteKind::Warning);
    let before = document(&window);
    window.state_mut().session_mut().freeze(true);
    settle(&mut window);
    assert!(!is_shown(&window, BAR));
    key(&mut window, Key::F2);
    key(&mut window, Key::Delete);
    settle(&mut window);
    assert_eq!(field(&window), None);
    assert_eq!(document(&window), before);
}

/// Un fichier fait pour cela : cinq mille notes pleines, au même endroit. Une image reste courte.
#[test]
fn cinq_mille_notes_pleines_ne_figent_pas_la_fenetre() {
    let text = "mot \u{202e}".repeat(650);
    let first = note("n", NoteKind::Info, &text, (0.0, 0.0, 250.0));
    let notes = (0..5_000).map(|rank| Note {
        id: ObjectId::new(format!("n{rank}")),
        position: Position {
            x: f64::from(rank % 7) * 9.0,
            y: f64::from(rank % 11) * 9.0,
        },
        ..first.clone()
    });
    let document = Document::new("", Vec::new(), Vec::new()).unwrap();
    let document = document.with_notes(notes.collect()).unwrap();
    let mut window = sized(Theme::Light, [1280.0, 800.0], document);
    // La plus courte : un poste chargé ralentit les autres.
    let images = (0..10).map(|_| {
        let start = Instant::now();
        window.step();
        start.elapsed()
    });
    let spent = images.min().unwrap();
    println!("une image de 5 000 notes pleines : {spent:?}");
    assert!(spent < Duration::from_secs(4), "{spent:?}");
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
    fn ecrire_les_notes() {
        let folder = std::env::var_os("KYFTOPO_CAPTURES").map(PathBuf::from).unwrap();
        let _turn = crate::images::TURN.lock().unwrap_or_else(PoisonError::into_inner);
        std::fs::create_dir_all(&folder).unwrap();
        let scenes: [(&str, Act); 9] = [
            ("01-plan", |_| {}),
            ("02-menu", |window| {
                point_at(window, Role::Button, "Texte");
                hover(window, Role::MenuItem, "Attention");
            }),
            ("03-frappe-texte", |window| {
                choose(window, "titre");
                key(window, Key::F2);
                letters(window, "\nAccès");
            }),
            ("04-frappe-routage", |window| {
                choose(window, "routage");
                key(window, Key::F2);
            }),
            ("05-choisie", |window| choose(window, "attention")),
            ("06-sorte", |window| {
                choose(window, "attention");
                point_at(window, Role::Button, "Note : attention");
            }),
            ("07-trop-long", |window| {
                choose(window, "info");
                key(window, Key::F2);
                window.event(Event::Paste("x".repeat(5_200)));
                window.run();
            }),
            ("08-pleine", |window| {
                choose(window, "info");
                key(window, Key::F2);
                window.key_press_modifiers(Modifiers::COMMAND, Key::A);
                window.run();
                window.event(Event::Paste("Un texte long. ".repeat(263)));
                window.run();
            }),
            ("09-clic-droit", |window| {
                choose(window, "routage");
                window.key_press_modifiers(Modifiers::SHIFT, Key::F10);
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
                    let mut app = App::with(Sample::Siege, "Carte d'essai".to_owned());
                    *app.session_mut() = Session::new(noted());
                    let mut window = mount(builder(theme, size, 1.0).wgpu(), app);
                    window.state_mut().draw_window(true);
                    if tone == "contraste" {
                        theme::set_contrast(&window.ctx, true);
                    }
                    settle(&mut window);
                    fit(&mut window);
                    act(&mut window);
                    settle(&mut window);
                    window.render().unwrap().save(folder.join(file)).unwrap();
                }
            }
        }
    }
}
