//! Essais de l'application entière, sans fenêtre ni carte graphique : événements en entrée, formes en sortie.

use eframe::egui::accesskit::Role;
use eframe::egui::{
    self, Event, Key, Modifiers, MouseWheelUnit, PointerButton, Shape, Theme, TouchPhase, pos2, vec2,
};
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::{Harness, HarnessBuilder};
use kyf_app::model::ObjectId;
use kyf_desktop::app::{App, Sample};
use kyf_desktop::theme;
use kyf_scene::path::{Pen, Step};
use kyf_scene::{Point, Rect, View};
use skrifa::instance::{LocationRef, Size};
use skrifa::{FontRef, MetadataProvider};
use std::time::Duration;

type Window = Harness<'static, App>;

fn builder(theme: Theme, size: [f32; 2], density: f32) -> HarnessBuilder<App> {
    Harness::builder()
        .with_size(size)
        .with_pixels_per_point(density)
        .with_theme(theme)
        .with_step_dt(1.0 / 60.0)
        .with_max_steps(200)
        .with_render_cursor(false)
        .with_context_setup(theme::install)
}

fn build(builder: HarnessBuilder<App>, sample: Sample) -> Window {
    let mut window = builder.build_ui_state(
        |ui, app| {
            // Comme dans la vraie fenêtre : sans marge, sur la couleur dont elle s'efface.
            let all = ui.ctx().content_rect();
            ui.set_clip_rect(all);
            ui.painter()
                .rect_filled(all, 0, theme::background(ui.ctx().theme()));
            let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(all));
            app.show(&mut ui, Some(0.004));
        },
        App::with(sample, "Carte d'essai".to_owned()),
    );
    window.run();
    window
}

/// Laisse passer le délai du rendu exact, puis attend le repos.
fn settle(window: &mut Window) {
    window.run_steps(12);
    window.run();
}

fn window(sample: Sample) -> Window {
    build(builder(Theme::Light, [900.0, 700.0], 1.0), sample)
}

fn wheel(window: &Window, unit: MouseWheelUnit, x: f32, y: f32) {
    window.event(Event::MouseWheel {
        unit,
        delta: vec2(x, y),
        phase: TouchPhase::Move,
        source: egui::MouseWheelSource::Unknown,
        modifiers: Modifiers::NONE,
    });
}

/// Un texte frappé, tel que Windows l'envoie après la touche.
fn typed(window: &Window, text: &str) {
    window.event(Event::Text(text.to_owned()));
}

/// Les noms écrits sur le plan : le texte, sa taille, son coin et sa largeur.
fn names(window: &Window) -> Vec<(String, f32, egui::Pos2, f32)> {
    window
        .output()
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            Shape::Text(text) => {
                let font = &text.galley.job.sections.first()?.format.font_id;
                (font.family == theme::strong(1.0).family).then(|| {
                    let galley = &text.galley;
                    (galley.text().to_owned(), font.size, text.pos, galley.size().x)
                })
            }
            _ => None,
        })
        .collect()
}

#[test]
fn la_molette_zoome_autour_du_pointeur() {
    let mut window = window(Sample::Siege);
    window.hover_at(pos2(300.0, 420.0));
    window.run();
    let before = window.state().session().view();
    let fixed = before.to_plan(Point::new(300.0, 420.0));
    wheel(&window, MouseWheelUnit::Line, 0.0, 3.0);
    window.run();
    let after = window.state().session().view();
    assert!(after.zoom > before.zoom * 1.3);
    let now = after.to_plan(Point::new(300.0, 420.0));
    assert!((now.x - fixed.x).abs() < 1e-6 && (now.y - fixed.y).abs() < 1e-6);
}

#[test]
fn le_pave_tactile_deplace_et_pince() {
    let mut window = window(Sample::Siege);
    window.hover_at(pos2(300.0, 420.0));
    window.run();
    let before = window.state().session().view();
    wheel(&window, MouseWheelUnit::Point, 30.0, -50.0);
    window.run();
    let after = window.state().session().view();
    assert_eq!(after.zoom, before.zoom);
    assert!(after.origin.x < before.origin.x && after.origin.y > before.origin.y);
    window.event(Event::Zoom(1.5));
    window.run();
    assert!((window.state().session().view().zoom / before.zoom - 1.5).abs() < 0.01);
}

#[test]
fn glisser_deplace_au_bouton_gauche_comme_au_milieu() {
    for button in [PointerButton::Primary, PointerButton::Middle] {
        let mut window = window(Sample::Siege);
        let press = |pos, pressed| Event::PointerButton {
            pos,
            button,
            pressed,
            modifiers: Modifiers::NONE,
        };
        let before = window.state().session().view();
        window.event(Event::PointerMoved(pos2(200.0, 300.0)));
        window.event(press(pos2(200.0, 300.0), true));
        window.step();
        window.event(Event::PointerMoved(pos2(240.0, 330.0)));
        window.step();
        window.event(press(pos2(240.0, 330.0), false));
        window.run();
        let after = window.state().session().view();
        let moved = (before.origin.x - after.origin.x) * after.zoom;
        assert!((moved - 40.0).abs() < 1.0, "{button:?} : {moved}");
        assert!(window.state().session().selected().is_none());
    }
}

#[test]
fn le_clavier_regle_le_zoom_meme_en_azerty() {
    let mut window = window(Sample::Generated(500));
    let fitted = window.state().session().view().zoom;
    typed(&window, "+");
    window.run();
    assert!(window.state().session().view().zoom > fitted);
    typed(&window, "-");
    typed(&window, "-");
    window.run();
    assert!(window.state().session().view().zoom < fitted);

    // En AZERTY, la touche « 0 » porte « à » et la touche « 1 » porte « & » : egui ne donne que leur place.
    let place = |key| Event::Key {
        key,
        physical_key: Some(key),
        pressed: true,
        repeat: false,
        modifiers: Modifiers::COMMAND,
    };
    window.event_modifiers(place(Key::Num0), Modifiers::COMMAND);
    window.run();
    assert_eq!(window.state().session().view().zoom, 1.0);
    window.event_modifiers(place(Key::Num1), Modifiers::COMMAND);
    window.run();
    assert!((window.state().session().view().zoom - fitted).abs() < 1e-9);
}

#[test]
fn les_accents_arrivent_justes_dans_le_champ() {
    let mut window = window(Sample::Siege);
    window.get_by_label("Chercher un équipement").focus();
    window.run();
    let letters = "éèêïÊçà@€";
    for letter in letters.chars() {
        typed(&window, &letter.to_string());
        window.step();
    }
    assert_eq!(window.state().searched(), letters);
    // Un signe écrit dans le champ ne touche pas au plan.
    let zoom = window.state().session().view().zoom;
    typed(&window, "+");
    window.step();
    assert_eq!(window.state().session().view().zoom, zoom);
}

#[test]
fn chercher_puis_entree_centre_et_annonce_l_equipement() {
    let mut window = window(Sample::Siege);
    assert!(window.query_by_label("Aucun équipement choisi").is_some());
    window.get_by_label("Chercher un équipement").focus();
    window.run();
    typed(&window, "ETAGE");
    window.run();
    assert_eq!(window.query_all_by_label("SW-Etage2").count(), 1);
    window.key_press(Key::ArrowDown);
    window.key_press(Key::Enter);
    window.run();
    let session = window.state().session();
    let chosen = session.selected().unwrap().clone();
    let place = session
        .view()
        .to_screen(Point::new(chosen.position.x, chosen.position.y));
    assert!((place.x - 450.0).abs() < 1e-6 && (place.y - 350.0).abs() < 1e-6);
    assert_eq!(window.state().searched(), "");
    let label = format!("Équipement choisi : {}", chosen.name);
    let node = window.get_by_label(&label);
    assert_eq!(node.accesskit_node().live(), egui::accesskit::Live::Polite);
}

#[test]
fn echap_ferme_la_recherche_puis_deselectionne() {
    let mut window = window(Sample::Siege);
    let id = window.state().session().document().devices()[0].id.clone();
    window.state_mut().session_mut().select(Some(id));
    window.get_by_label("Chercher un équipement").focus();
    window.run();
    typed(&window, "sw");
    window.run();
    window.key_press(Key::Escape);
    window.run();
    assert_eq!(window.state().searched(), "");
    assert!(window.state().session().selected().is_some());
    window.key_press(Key::Escape);
    window.run();
    assert!(window.state().session().selected().is_none());
}

#[test]
fn chaque_bouton_a_un_nom_et_les_equipements_restent_muets() {
    let mut window = window(Sample::Generated(2000));
    window.key_press(Key::F12);
    window.run();
    let nodes: Vec<_> = window.root().children_recursive().collect();
    assert!(nodes.len() < 80, "{} nœuds", nodes.len());
    for node in &nodes {
        let node = node.accesskit_node();
        if matches!(
            node.role(),
            egui::accesskit::Role::Button | egui::accesskit::Role::TextInput
        ) {
            assert!(node.label().is_some_and(|label| !label.is_empty()));
        }
    }
    for name in [
        "Zoom arrière",
        "Zoom avant",
        "Tout voir (Ctrl+1)",
        "Passer au thème foncé",
        "Lancer l'essai",
        "Copier les mesures",
    ] {
        assert!(window.query_by_label(name).is_some(), "{name}");
    }
}

#[test]
fn rien_ne_se_redessine_au_repos() {
    for sample in [Sample::Siege, Sample::Generated(500)] {
        let mut window = window(sample);
        for closer in [true, true, false] {
            window.state_mut().session_mut().zoom_step(closer);
            settle(&mut window);
        }
        let delay = window.output().viewport_output[&egui::ViewportId::ROOT].repaint_delay;
        assert_eq!(delay, Duration::MAX);
    }
}

#[test]
fn chaque_nom_a_la_largeur_de_la_police() {
    // La référence : le même texte mis en page à 1 000 pixels, où l'arrondi ne compte plus, puis ramené à la taille.
    const BIG: f32 = 1000.0;
    let bytes = include_bytes!("../../../assets/fonts/AtkinsonHyperlegibleNext-SemiBold.ttf");
    let font = FontRef::new(bytes).unwrap();
    let metrics = font.glyph_metrics(Size::new(BIG), LocationRef::default());
    let reference = |window: &Window, text: &str| {
        window.ctx.fonts_mut(|fonts| {
            fonts
                .layout_no_wrap(text.to_owned(), theme::strong(BIG), egui::Color32::WHITE)
                .size()
                .x
        })
    };
    for density in [1.0, 1.25, 1.5, 2.0] {
        for zoom in [0.37, 1.0, 2.5] {
            let mut window = build(builder(Theme::Light, [2560.0, 1440.0], density), Sample::Siege);
            // La référence elle-même, contre les chasses lues dans le fichier : « PC-101 » n'a pas de crénage.
            let read: f32 = "PC-101"
                .chars()
                .map(|letter| {
                    let glyph = font.charmap().map(letter).unwrap();
                    metrics.advance_width(glyph).unwrap()
                })
                .sum();
            assert!((reference(&window, "PC-101") - read).abs() < 2.0);

            let middle = window.state().session().scene().bounds().unwrap().center();
            window.state_mut().session_mut().set_view(View {
                zoom,
                origin: Point::new(middle.x - 1280.0 / zoom, middle.y - 720.0 / zoom),
            });
            settle(&mut window);
            let found = names(&window);
            assert!(found.len() >= 5);
            let mut worst = 0.0_f32;
            for (text, size, corner, width) in &found {
                assert!((f64::from(*size) - (14.0 * zoom).max(12.0)).abs() < 1e-4);
                // Le coin tombe sur un pixel : aucun flou ne vient de la place du texte.
                for edge in [corner.x * density, corner.y * density] {
                    assert!((edge - edge.round()).abs() < 1e-2, "{text} : {edge}");
                }
                let expected = reference(&window, text) * size / BIG;
                worst = worst.max((width - expected).abs() * density);
            }
            println!(
                "échelle {density}, zoom {zoom} : {} noms, écart {worst:.2} px",
                found.len()
            );
            assert!(worst <= 1.0, "échelle {density}, zoom {zoom} : {worst}");
        }
    }
}

#[test]
fn a_l_arret_chaque_dessin_est_pose_pixel_pour_pixel() {
    for density in [1.0, 1.25, 1.5] {
        for zoom in [0.37, 1.0, 2.5] {
            let mut window = build(builder(Theme::Dark, [900.0, 700.0], density), Sample::Siege);
            let session = window.state_mut().session_mut();
            session.zoom_to(zoom, Point::new(450.0, 350.0));
            settle(&mut window);
            let mut count = 0;
            for clipped in &window.output().shapes {
                let Shape::Mesh(mesh) = &clipped.shape else {
                    continue;
                };
                if mesh.texture_id == egui::TextureId::default() {
                    continue;
                }
                let manager = window.ctx.tex_manager();
                let sheet = manager.read().meta(mesh.texture_id).unwrap().resolution;
                let sheet = vec2(sheet[0] as f32, sheet[1] as f32);
                for quad in mesh.vertices.chunks(4) {
                    let shown = (quad[3].pos - quad[0].pos) * density;
                    let stored = (quad[3].uv - quad[0].uv) * sheet;
                    assert!((shown - stored).length() < 0.01, "{shown:?} pour {stored:?}");
                    let corner = quad[0].pos.to_vec2() * density;
                    assert!((corner - corner.round()).length() < 0.01);
                    count += 1;
                }
            }
            assert!(count > 0);
        }
    }
}

#[test]
fn l_essai_va_au_bout_et_rend_la_vue() {
    let mut window = window(Sample::Generated(50));
    let before = window.state().session().view();
    window.key_press(Key::F12);
    window.run();
    window.get_by_label("Lancer l'essai").click();
    window.run_steps(60);
    assert_ne!(window.state().session().view(), before);
    window.run_steps(560);
    assert_eq!(window.state().session().view(), before);
    let verdict = "Essai tenu : le plan suit à 60 images par seconde";
    assert!(window.query_by_label(verdict).is_some());
    window.get_by_label("Copier les mesures").click();
    window.step();
    let commands = &window.output().platform_output.commands;
    let copied = commands.iter().find_map(|command| match command {
        egui::OutputCommand::CopyText(text) => Some(text),
        _ => None,
    });
    assert!(copied.is_some_and(|text| text.contains("Carte d'essai") && text.contains(verdict)));
}

#[test]
fn deux_doigts_deplacent_aussi_quand_windows_compte_en_crans() {
    let mut window = window(Sample::Siege);
    window.hover_at(pos2(300.0, 420.0));
    window.run();
    let before = window.state().session().view();
    // Un geste de pavé : des fractions de cran, dont une tombe juste sur un cran entier.
    for y in [-0.05, -0.4, -1.0, -0.3] {
        wheel(&window, MouseWheelUnit::Line, 0.0, y);
        window.run_steps(3);
    }
    wheel(&window, MouseWheelUnit::Line, 0.25, 0.0);
    window.run();
    let after = window.state().session().view();
    assert_eq!(after.zoom, before.zoom);
    assert!(after.origin.x < before.origin.x && after.origin.y > before.origin.y);

    // Le geste fini, la molette d'une souris zoome de nouveau.
    window.run_steps(60);
    wheel(&window, MouseWheelUnit::Line, 0.0, 1.0);
    window.run();
    assert!(window.state().session().view().zoom > before.zoom * 1.1);
}

#[test]
fn pincer_le_pave_zoome() {
    let mut window = window(Sample::Siege);
    window.hover_at(pos2(300.0, 420.0));
    window.run();
    let before = window.state().session().view();
    // Windows rend le pincement comme Ctrl et la molette.
    let pinch = Event::MouseWheel {
        unit: MouseWheelUnit::Line,
        delta: vec2(0.0, 0.4),
        phase: TouchPhase::Move,
        source: egui::MouseWheelSource::Unknown,
        modifiers: Modifiers::COMMAND,
    };
    window.event_modifiers(pinch, Modifiers::COMMAND);
    window.run();
    assert!(window.state().session().view().zoom > before.zoom);
}

/// Les carrés de couleur posés sur le plan, sans le quadrillage.
fn squares(window: &Window) -> Vec<egui::Rect> {
    window
        .output()
        .shapes
        .iter()
        .skip_while(|clipped| !matches!(clipped.shape, Shape::Mesh(_)))
        .skip(1)
        .filter_map(|clipped| match &clipped.shape {
            Shape::Mesh(mesh) if mesh.texture_id == egui::TextureId::default() => Some(mesh),
            _ => None,
        })
        .flat_map(|mesh| mesh.vertices.chunks(4))
        .map(|quad| egui::Rect::from_two_pos(quad[0].pos, quad[3].pos))
        .collect()
}

#[test]
fn tout_voir_montre_les_2000_equipements_entre_les_barres() {
    for (size, density) in [
        ([470.0, 540.0], 1.0),
        ([1280.0, 800.0], 1.0),
        ([470.0, 540.0], 1.5),
    ] {
        let window = build(builder(Theme::Light, size, density), Sample::Generated(2000));
        let squares = squares(&window);
        assert_eq!(squares.len(), 2000);
        let between = egui::Rect::from_min_max(pos2(12.0, 60.0), pos2(size[0] - 12.0, size[1] - 60.0));
        for square in squares {
            assert!(between.contains_rect(square), "{square:?} hors de {between:?}");
            assert!(square.width() * density >= 1.99, "{square:?}");
        }
    }
}

#[test]
fn la_recherche_se_dit_au_lecteur_d_ecran() {
    let mut window = window(Sample::Siege);
    window.get_by_label("Chercher un équipement").focus();
    window.run();
    typed(&window, "sw");
    window.run();
    let found = window.state().session().search("sw", usize::MAX);
    let names: Vec<_> = found.iter().map(|device| device.name.clone()).collect();
    assert!(names.len() > 1 && names.len() <= 8);
    let said = format!("{} équipements, {}", names.len(), names[0]);
    let status = window.get_by_label(&said);
    assert_eq!(status.accesskit_node().live(), egui::accesskit::Live::Polite);

    for name in &names[..2] {
        let row = window.get_by_role_and_label(egui::accesskit::Role::ListBoxOption, name);
        assert_eq!(row.accesskit_node().is_selected(), Some(true));
        let node = window.get_by_label("Chercher un équipement");
        let active = node.accesskit_node().data().active_descendant();
        assert_eq!(active, Some(row.accesskit_node().locate().0));
        window.key_press(Key::ArrowDown);
        window.run();
    }

    typed(&window, "zzz");
    window.run();
    let nobody = window.get_all_by_label("Aucun équipement de ce nom");
    assert!(
        nobody
            .into_iter()
            .any(|node| node.accesskit_node().live() == egui::accesskit::Live::Polite)
    );
    let node = window.get_by_label("Chercher un équipement");
    assert_eq!(node.accesskit_node().data().active_descendant(), None);
}

#[test]
fn un_bouton_qui_a_le_focus_ne_prend_pas_les_signes() {
    let mut window = window(Sample::Siege);
    window.get_by_label("Tout voir (Ctrl+1)").focus();
    window.run();
    let before = window.state().session().view().zoom;
    typed(&window, "+");
    window.run();
    assert!(window.state().session().view().zoom > before);
}

#[test]
fn ctrl_et_un_signe_zooment_le_plan_pas_l_interface() {
    let mut window = window(Sample::Siege);
    let key = |key| Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::COMMAND,
    };
    // « = » : la touche du signe + sur un clavier français, sans Maj.
    for (more, factor) in [(Key::Plus, 1.0), (Key::Equals, 1.0), (Key::Minus, -1.0)] {
        let before = window.state().session().view().zoom;
        window.event_modifiers(key(more), Modifiers::COMMAND);
        window.run();
        let after = window.state().session().view().zoom;
        assert!(
            (after - before) * factor > 0.0,
            "{more:?} : {before} puis {after}"
        );
        assert_eq!(window.ctx.zoom_factor(), 1.0);
    }
}

#[test]
fn mille_types_inconnus_n_arretent_pas_l_application() {
    use kyf_app::model::{Device, Document, ObjectId, Position};
    let devices = (0..1000)
        .map(|rank| {
            let position = Position {
                x: f64::from(rank % 40) * 100.0,
                y: f64::from(rank / 40) * 100.0,
            };
            let id = ObjectId::new(format!("d{rank}"));
            Device::new(id, format!("inconnu-{rank}"), "", position)
        })
        .collect();
    let document = Document::new("Types inconnus", devices, Vec::new()).unwrap();
    let mut window = builder(Theme::Light, [900.0, 700.0], 1.0)
        .build_ui_state(|ui, app| app.show(ui, None), App::open(document, String::new()));
    for zoom in [0.3, 1.0, 2.5, 4.0] {
        window.state_mut().session_mut().set_view(View {
            zoom,
            origin: Point::default(),
        });
        settle(&mut window);
    }
    assert!(window.state().painted() > 0);
}

#[test]
fn le_fond_et_la_ligne_d_un_nom_suivent_la_regle_des_images() {
    for (density, zoom) in [(1.0, 0.37), (1.25, 1.0), (1.5, 2.5)] {
        let mut window = build(builder(Theme::Light, [900.0, 700.0], density), Sample::Siege);
        let session = window.state_mut().session_mut();
        let device = session.document().devices()[0].id.clone();
        session.reveal(&device);
        session.zoom_to(zoom, Point::new(450.0, 350.0));
        settle(&mut window);
        let shapes = &window.output().shapes;
        let mut count = 0;
        for pair in shapes.windows(2) {
            let (Shape::Rect(back), Shape::Text(text)) = (&pair[0].shape, &pair[1].shape) else {
                continue;
            };
            let font = &text.galley.job.sections[0].format.font_id;
            if font.family != theme::strong(1.0).family || back.rect.height() > 200.0 {
                continue;
            }
            let size = font.size;
            let row = &text.galley.rows[0];
            let line = text.pos.y + row.pos.y + row.glyphs[0].pos.y;
            // Un pixel d'écran d'écart au plus : les deux se calent sur la grille.
            let close = |a: f32, b: f32| (a - b).abs() * density <= 1.01;
            assert!(
                close(back.rect.height(), size * 1.4),
                "{:?} pour {size}",
                back.rect
            );
            assert!(
                close(line - back.rect.top(), size * 1.05),
                "{line} dans {:?}",
                back.rect
            );
            let margin = (back.rect.width() - text.galley.size().x) / 2.0;
            assert!((margin / size - 0.25).abs() < 0.12, "marge {margin} pour {size}");
            count += 1;
        }
        assert!(count > 0, "échelle {density}, zoom {zoom}");
    }
}

/// Sans carte graphique : seules les places comptent. Les images à regarder sont dans `images`.
#[test]
fn a_toutes_les_tailles_rien_ne_deborde_ni_ne_se_recouvre() {
    for size in [[470.0, 540.0], [1440.0, 900.0], [3440.0, 1440.0]] {
        let mut window = build(builder(Theme::Light, size, 1.0), Sample::Siege);
        window.key_press(Key::F12);
        window.run();
        window.get_by_label("Lancer l'essai").click();
        window.run_steps(620);
        let screen = egui::Rect::from_min_size(pos2(0.0, 0.0), size.into());
        let islands = ["Schéma", "Outils", "Zoom", "Mesures"].map(|name| {
            let place = window
                .ctx
                .memory(|memory| memory.area_rect(egui::Id::unique(name)));
            (name, place.unwrap())
        });
        for (rank, (name, place)) in islands.iter().enumerate() {
            assert!(
                place.is_positive() && screen.contains_rect(*place),
                "{size:?} {name} {place:?}"
            );
            for (other, taken) in &islands[rank + 1..] {
                assert!(!place.intersects(*taken), "{size:?} : {name} sur {other}");
            }
        }
        // Rien de ce qui se touche ne sort de la fenêtre, la liste de recherche comprise.
        window.get_by_label("Chercher un équipement").focus();
        window.run();
        typed(&window, "s");
        window.run();
        for node in window.root().children_recursive() {
            let node = node.accesskit_node();
            // Certains nœuds ne font que grouper : ils n'ont pas de place.
            let Some(place) = node.bounding_box() else {
                continue;
            };
            let corner = |x: f64, y: f64| pos2(x as f32, y as f32);
            let place = egui::Rect::from_min_max(corner(place.x0, place.y0), corner(place.x1, place.y1));
            let role = node.role();
            assert!(
                screen.expand(0.5).contains_rect(place),
                "{size:?} {role:?} {place:?}"
            );
        }
    }
}

/// Les traits du plan : le nombre de points de chacun.
fn strokes(window: &Window) -> Vec<usize> {
    window
        .output()
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            Shape::Path(path) => Some(path.points.len()),
            Shape::LineSegment { .. } => Some(2),
            _ => None,
        })
        .collect()
}

/// Montre l'équipement qui porte ce nom, à ce zoom.
fn look_at(window: &mut Window, name: &str, zoom: f64) {
    let session = window.state_mut().session_mut();
    let named = session
        .document()
        .devices()
        .iter()
        .find(|device| device.name == name);
    let device = named.map(|device| device.id.clone());
    assert!(device.is_some(), "{name} n'est pas dans ce schéma");
    session.reveal(&device.unwrap_or_else(|| ObjectId::new(name)));
    session.zoom_to(zoom, Point::new(450.0, 350.0));
    settle(window);
}

#[test]
fn les_coins_et_les_ponts_se_dessinent_de_pres_seulement() {
    let mut window = window(Sample::Generated(50));
    let mut rounded = |zoom| {
        look_at(&mut window, "COEUR-2", zoom);
        strokes(&window).into_iter().filter(|points| *points > 4).count()
    };
    assert!(rounded(1.0) > 10);
    // Il ne reste que les deux ronds de la loupe et de son bouton.
    assert_eq!(rounded(0.1), 2);
}

#[test]
fn seuls_les_tirets_visibles_sont_dessines() {
    // Des tirets de quelques pixels sur des câbles bien plus longs que la fenêtre.
    let mut window = window(Sample::Generated(500));
    look_at(&mut window, "Internet-1", 4.0);
    let count = window.output().shapes.len();
    assert!((20..3_000).contains(&count), "{count}");
}

/// Chaque tiret peint est un morceau que rend `Path::dashes`, comme dans le SVG et le PNG.
#[test]
fn les_tirets_de_l_ecran_sont_ceux_de_la_scene() {
    for (density, zoom) in [(1.0, 1.0), (1.5, 2.0), (1.0, 4.0)] {
        let builder = builder(Theme::Light, [900.0, 700.0], density);
        let mut window = build(builder, Sample::Generated(2000));
        look_at(&mut window, "DIST-20", zoom);
        let session = window.state_mut().session_mut();
        session.pan_by(0.0, -192.0 * zoom);
        settle(&mut window);
        let place = window.output().shapes.iter().map(|clipped| match &clipped.shape {
            Shape::Path(path) if !path.closed => path.points.clone(),
            _ => Vec::new(),
        });
        let painted: Vec<Vec<egui::Pos2>> = place.filter(|points| !points.is_empty()).collect();
        let session = window.state_mut().session_mut();
        let view = session.view();
        let scale = zoom * f64::from(density);
        let zone = Rect::from_points(
            Point::default(),
            Point::new(900.0 * f64::from(density), 700.0 * f64::from(density)),
        );
        let mut bridges = 0;
        let mut count = 0;
        for item in session.visible(0.0) {
            let kyf_scene::Shape::Path { path, stroke } = &item.shape else {
                continue;
            };
            let Some(dash) = view.dash(stroke) else { continue };
            let pen = Pen {
                scale,
                offset: Point::new((view.origin.x * scale).round(), (view.origin.y * scale).round()),
                width: view.stroke_width(stroke.width) * f64::from(density),
            };
            path.dashes(&pen, &dash.scaled(f64::from(density)), &zone, |start, steps| {
                // Un bout peut être raccourci d'un demi-pixel : egui l'adoucit d'autant.
                let near = |point: &egui::Pos2, wanted: Point| {
                    let gap = Point::new(
                        f64::from(point.x * density) - wanted.x,
                        f64::from(point.y * density) - wanted.y,
                    );
                    gap.x.hypot(gap.y) < 0.6
                };
                let end = steps[steps.len() - 1].end();
                assert!(painted.iter().any(|points| near(&points[0], start)), "{start:?}");
                assert!(
                    painted.iter().any(|points| near(&points[points.len() - 1], end)),
                    "{end:?}"
                );
                count += 1;
                bridges += steps.iter().filter(|step| matches!(step, Step::Arc(_))).count();
            });
        }
        assert!(
            count > 20 && bridges >= 3,
            "{count} morceaux, {bridges} ponts à {zoom}"
        );
    }
}

#[test]
fn le_menu_propose_les_modeles_et_les_ouvre() {
    let size = [470.0, 540.0];
    let screen = egui::Rect::from_min_size(pos2(0.0, 0.0), size.into());
    let mut window = build(builder(Theme::Light, size, 1.0), Sample::Siege);
    let mut open = Sample::Siege.name();
    for sample in Sample::ALL {
        window.get_by_label(&format!("Schéma ouvert : {open}")).click();
        window.run();
        for one in Sample::ALL {
            let row = window
                .get_by_role_and_label(Role::MenuItemRadio, one.name())
                .rect();
            assert!(screen.contains_rect(row), "{} : {row:?}", one.name());
        }
        window
            .get_by_role_and_label(Role::MenuItemRadio, sample.name())
            .click();
        window.run();
        open = sample.name();
        assert!(
            window
                .query_by_label(&format!("Schéma ouvert : {open}"))
                .is_some(),
            "{open}"
        );
        assert!(!strokes(&window).is_empty(), "{open}");
    }
}

/// Windows seulement : il y a toujours un rendu logiciel (WARP), alors que les machines Linux de la CI n'ont rien.
#[cfg(windows)]
mod images {
    use super::*;
    use std::path::PathBuf;
    use std::sync::{Mutex, PoisonError};

    /// Un rendu à la fois : WARP s’arrête net quand deux essais dessinent ensemble.
    static TURN: Mutex<()> = Mutex::new(());

    #[test]
    fn la_fenetre_se_dessine() {
        let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
        for theme in [Theme::Light, Theme::Dark] {
            let mut window = build(builder(theme, [470.0, 540.0], 1.0).wgpu(), Sample::Siege);
            let image = window.render().unwrap();
            let ground = theme::background(theme).to_array();
            assert_eq!(image.get_pixel(2, 2).0, ground);
            assert!(image.pixels().filter(|pixel| pixel.0 != ground).count() > 5_000);
        }
    }

    /// Les croisements de câbles en tirets, sous DIST-20. Écrit dans le dossier que nomme `KYFTOPO_CAPTURES`.
    #[test]
    #[ignore = "ne contrôle rien : à lancer avec --ignored pour regarder les images"]
    fn ecrire_les_croisements() {
        let folder = std::env::var_os("KYFTOPO_CAPTURES").map(PathBuf::from).unwrap();
        let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
        std::fs::create_dir_all(&folder).unwrap();
        for (theme, tone) in [(Theme::Light, "clair"), (Theme::Dark, "fonce")] {
            for zoom in [1.0, 4.0] {
                let mut window = build(
                    builder(theme, [900.0, 700.0], 1.0).wgpu(),
                    Sample::Generated(2000),
                );
                look_at(&mut window, "DIST-20", zoom);
                let session = window.state_mut().session_mut();
                session.pan_by(0.0, -192.0 * zoom);
                session.select(None);
                settle(&mut window);
                let image = window.render().unwrap();
                let name = format!("fenetre-croisements-{:.0}-{tone}.png", zoom * 100.0);
                image.save(folder.join(name)).unwrap();
            }
        }
    }

    /// Écrit des images à regarder dans le dossier que nomme `KYFTOPO_CAPTURES`.
    #[test]
    #[ignore = "ne contrôle rien : à lancer avec --ignored pour regarder les images"]
    fn ecrire_les_captures() {
        let folder = std::env::var_os("KYFTOPO_CAPTURES").map(PathBuf::from).unwrap();
        let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
        std::fs::create_dir_all(&folder).unwrap();
        let save = |window: &mut Window, name: String| {
            let image = window.render().unwrap();
            image.save(folder.join(format!("{name}.png"))).unwrap();
        };
        let sizes = [[470.0, 540.0], [1440.0, 900.0], [3440.0, 1440.0]];
        for (theme, tone) in [(Theme::Light, "clair"), (Theme::Dark, "fonce")] {
            for (sample, file) in [
                (Sample::Siege, "siege"),
                (Sample::Generated(500), "500"),
                (Sample::Generated(2000), "2000"),
            ] {
                for size in sizes {
                    let mut window = build(builder(theme, size, 1.0).wgpu(), sample);
                    save(&mut window, format!("{file}-{tone}-{}x{}", size[0], size[1]));
                }
            }
            for size in sizes {
                let name = |what: &str| format!("{what}-{tone}-{}x{}", size[0], size[1]);
                let mut window = build(builder(theme, size, 1.0).wgpu(), Sample::Siege);
                window.key_press(Key::F12);
                window.run();
                window.get_by_label("Lancer l'essai").click();
                window.run_steps(620);
                save(&mut window, name("mesures"));
                window.key_press(Key::F12);
                window.get_by_label("Chercher un équipement").focus();
                window.run();
                typed(&window, "sw");
                window.run();
                save(&mut window, name("recherche"));
                window.key_press(Key::Enter);
                window.run();
                window.get_by_label("Schéma ouvert : Réseau du siège").click();
                window.run();
                save(&mut window, name("choisi"));
            }
            for sample in Sample::ALL {
                if let Sample::Template(_) = sample {
                    let mut window = build(builder(theme, [1280.0, 800.0], 1.0).wgpu(), sample);
                    save(&mut window, format!("modele-{tone}-{}", sample.name()));
                }
            }
            let mut window = build(builder(theme, [470.0, 540.0], 1.0).wgpu(), Sample::Siege);
            window.get_by_label("Schéma ouvert : Réseau du siège").click();
            window.run();
            save(&mut window, format!("menu-{tone}"));
            for (name, zoom) in [("COEUR-2", 1.0), ("COEUR-2", 4.0), ("FW-2", 1.5), ("FW-1", 4.0)] {
                let builder = builder(theme, [900.0, 700.0], 1.0);
                let mut window = build(builder.wgpu(), Sample::Generated(50));
                look_at(&mut window, name, zoom);
                save(&mut window, format!("cables-{tone}-{name}-{:.0}", zoom * 100.0));
            }
            for zoom in [0.2, 0.37, 1.0, 2.5] {
                for density in [1.0, 1.5] {
                    let sample = Sample::Generated(500);
                    let mut window = build(builder(theme, [900.0, 700.0], density).wgpu(), sample);
                    let session = window.state_mut().session_mut();
                    let device = session.document().devices()[30].id.clone();
                    session.reveal(&device);
                    session.zoom_to(zoom, Point::new(450.0, 350.0));
                    settle(&mut window);
                    let percent = zoom * 100.0;
                    save(&mut window, format!("zoom-{tone}-{percent:.0}-echelle-{density}"));
                }
            }
        }
    }
}
