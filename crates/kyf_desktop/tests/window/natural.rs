//! Des gestes naturels : la fenêtre que l'on étire, un câble mené d'un clic à l'autre, une copie qui trouve sa place.

use super::add::{letters, message};
use super::modify::{at, click, drag, focused, release};
use super::*;
use kyf_app::model::{Device, Document, Position};
use kyf_app::{Command, DeviceSetting};

/// Vrai si « Tout voir » vaut encore : tout le plan, textes compris, est entre les barres.
fn shows_all(window: &Window) -> bool {
    let session = window.state().session();
    let size = window.ctx.content_rect();
    let Some(whole) = session.scene().on_screen(&session.view()) else {
        return false;
    };
    let is_inside = whole.min.x >= 0.0
        && whole.min.y >= 0.0
        && whole.max.x <= f64::from(size.width())
        && whole.max.y <= f64::from(size.height());
    let hides = |bar: &egui::Rect| {
        let bar = Rect::from_points(
            Point::new(bar.min.x.into(), bar.min.y.into()),
            Point::new(bar.max.x.into(), bar.max.y.into()),
        );
        session.hidden_by(&bar) != (0.0, 0.0)
    };
    is_inside && !bars(window).iter().any(hides)
}

/// Combien d'équipements se voient au moins en partie.
fn seen(window: &Window) -> usize {
    let session = window.state().session();
    let size = window.ctx.content_rect().size();
    let screen = Rect::from_points(Point::default(), Point::new(size.x.into(), size.y.into()));
    let devices = session.document().devices().iter();
    let places = devices.filter_map(|device| session.place(&device.id));
    places.filter(|place| place.intersects(&screen)).count()
}

/// Le point du plan au centre de la fenêtre.
fn center(window: &Window) -> Point {
    let middle = window.ctx.content_rect().center();
    let view = window.state().session().view();
    view.to_plan(Point::new(middle.x.into(), middle.y.into()))
}

/// Étire la fenêtre à la main : de 2560 à 486 de large, puis retour, par petits pas.
fn stretch(window: &mut Window, mut look: impl FnMut(&mut Window)) {
    let widths = (0..=61_u8).map(|step| 2560.0 - 34.0 * f32::from(step));
    let widths: Vec<f32> = widths.collect();
    for width in widths.iter().chain(widths.iter().rev()) {
        // La hauteur suit un peu : on tire souvent un coin.
        window.set_size(vec2(*width, 560.0 + 880.0 * (width - 486.0) / 2074.0));
        window.step();
        look(window);
    }
}

fn large(sample: Sample) -> Window {
    build(builder(Theme::Light, [2560.0, 1440.0], 1.0), sample)
}

/// Point 1 des décisions : la vue de « Tout voir » le reste, une vue choisie garde son centre, et l'écran n'est jamais vide.
#[test]
fn la_fenetre_change_de_taille_sans_perdre_le_plan() {
    let mut window = large(Sample::Siege);
    let first = window.state().session().view();
    assert!(shows_all(&window));
    stretch(&mut window, |window| {
        let size = window.ctx.content_rect().size();
        assert!(shows_all(window), "tout voir à {size:?}");
    });
    assert_eq!(window.state().session().view(), first);

    // Une vue choisie : le même point au centre, au même zoom.
    window.hover_at(pos2(1500.0, 500.0));
    wheel(&window, MouseWheelUnit::Line, 0.0, 2.0);
    window.run();
    let (own, middle) = (window.state().session().view(), center(&window));
    assert!(own.zoom > first.zoom);
    stretch(&mut window, |window| {
        let (now, view) = (center(window), window.state().session().view());
        let size = window.ctx.content_rect().size();
        assert!(seen(window) > 0, "vide à {size:?}");
        assert_eq!(view.zoom, own.zoom, "{size:?}");
        let away = (now.x - middle.x).hypot(now.y - middle.y) * view.zoom;
        assert!(away < 1.0, "{away} à {size:?}");
    });
    assert_eq!(window.state().session().view(), own);

    // Le dernier équipement au bord : le centre seul le perdrait.
    let session = window.state_mut().session_mut();
    let places = session
        .document()
        .devices()
        .iter()
        .map(|device| device.position.x);
    let left = places.fold(f64::INFINITY, f64::min);
    let x = left - 2400.0 / own.zoom;
    session.set_view(View {
        origin: Point::new(x, own.origin.y),
        ..own
    });
    window.run();
    let edge = window.state().session().view();
    assert!(seen(&window) > 0);
    let mut fell_back = false;
    stretch(&mut window, |window| {
        let size = window.ctx.content_rect().size();
        assert!(seen(window) > 0, "vide à {size:?}");
        fell_back |= window.state().session().view().zoom != edge.zoom;
    });
    assert!(fell_back);
    assert_eq!(window.state().session().view(), edge);
}

/// Ce qui met fin à « Tout voir », et ce qui n'y met pas fin.
#[test]
fn tout_voir_dure_jusqu_au_premier_changement() {
    let small = vec2(700.0, 640.0);
    let zoom = |window: &Window| window.state().session().view().zoom;
    let mut window = large(Sample::Siege);
    // Choisir ne change ni la vue ni le document.
    let place = at(&window, "SW-Core");
    click(&mut window, place, Modifiers::NONE);
    window.set_size(small);
    window.run();
    assert!(shows_all(&window));
    // Un déplacement, même léger.
    window.state_mut().session_mut().pan_by(3.0, 0.0);
    window.run();
    let (own, middle) = (zoom(&window), center(&window));
    window.set_size(vec2(2560.0, 1440.0));
    window.run();
    assert_eq!(zoom(&window), own);
    assert!((center(&window).x - middle.x).abs() < 1e-6);
    // Ctrl+1 y revient ; une modification en sort.
    window.key_press_modifiers(Modifiers::COMMAND, Key::Num1);
    window.run();
    window.set_size(small);
    window.run();
    assert!(shows_all(&window));
    let place = at(&window, "SW-Core");
    click(&mut window, place, Modifiers::NONE);
    window.key_press(Key::Delete);
    settle(&mut window);
    let own = zoom(&window);
    window.set_size(vec2(2560.0, 1440.0));
    window.run();
    assert_eq!(zoom(&window), own);

    // Pendant un geste, seul le centre est gardé ; réduite, la fenêtre ne change rien.
    let mut window = large(Sample::Siege);
    let from = at(&window, "SW-Core");
    drag(&mut window, from, from + vec2(20.0, 0.0));
    let (own, middle) = (zoom(&window), center(&window));
    window.set_size(vec2(1900.0, 1100.0));
    window.step();
    assert_eq!(zoom(&window), own);
    let now = center(&window);
    assert!((now.x - middle.x).abs() < 1e-6 && (now.y - middle.y).abs() < 1e-6);
    window.key_press(Key::Escape);
    window.step();
    release(&mut window, from);
    let before = window.state().session().view();
    window
        .state_mut()
        .session_mut()
        .reframe(0.0, 0.0, kyf_app::session::Insets::default(), false);
    assert_eq!(window.state().session().view(), before);
    // Le geste abandonné, rien n'a changé : « Tout voir » vaut toujours.
    window.set_size(vec2(1100.0, 900.0));
    window.run();
    assert!(shows_all(&window));
}

/// Le bandeau d'un schéma en lecture, puis la fenêtre : le plan descendu reste celui de l'utilisateur.
#[test]
fn un_plan_descendu_par_un_bandeau_suit_la_fenetre() {
    let mut window = large(Sample::Siege);
    let session = window.state_mut().session_mut();
    session.pan_by(-15.0, 0.0);
    let own = session.view();
    session.lower(40.0);
    assert_eq!(session.lowered(), Some(40.0));
    let bars = kyf_app::session::Insets::default();
    session.reframe(1500.0, 1000.0, bars, false);
    assert_eq!(session.lowered(), Some(40.0));
    session.reframe(2560.0, 1440.0, bars, false);
    session.lower(0.0);
    assert_eq!(session.view(), own);
    // Bougée depuis, elle ne doit plus rien au bandeau.
    session.lower(40.0);
    session.pan_by(5.0, 0.0);
    assert_eq!(session.lowered(), None);
}

/// Point 4 : « Tout voir » s'approche jusqu'à 200 %.
#[test]
fn tout_voir_s_approche_sur_un_grand_ecran() {
    let window = large(Sample::Siege);
    let session = window.state().session();
    assert_eq!(session.document().devices().len(), 13);
    let zoom = session.view().zoom;
    assert!((1.5..=2.0).contains(&zoom), "{zoom}");
    assert!(shows_all(&window));
    // Un équipement seul : au plafond, au centre de ce que laissent les barres.
    let mut window = large(Sample::Empty);
    letters(&mut window, "s");
    settle(&mut window);
    window.key_press_modifiers(Modifiers::COMMAND, Key::Num1);
    window.run();
    let session = window.state().session();
    assert_eq!(session.view().zoom, 2.0);
    let place = session.scene().on_screen(&session.view()).unwrap();
    assert!((place.center().x - 1280.0).abs() < 1.0, "{place:?}");
    assert!(shows_all(&window));
    // Ctrl+0 reste à 100 %.
    window.key_press_modifiers(Modifiers::COMMAND, Key::Num0);
    window.run();
    assert_eq!(window.state().session().view().zoom, 1.0);
}

/// Point 2 : A choisi, C, clic sur B, Entrée.
#[test]
fn deux_equipements_un_clic_et_entree_font_un_cable() {
    let mut window = build(builder(Theme::Light, [1440.0, 900.0], 1.0), Sample::Siege);
    let before = window.state().session().document().clone();
    let place = at(&window, "SW-Core");
    click(&mut window, place, Modifiers::NONE);
    letters(&mut window, "c");
    window.run();
    let proposed = |window: &Window| {
        let (_, menu) = window.state().tools().cable().unwrap().asks().unwrap();
        menu.proposed.clone().unwrap()
    };
    let from = proposed(&window);
    assert!(focused(&window).unwrap().starts_with("Port 1/6"));
    let place = at(&window, "SW-Etage2");
    click(&mut window, place, Modifiers::NONE);
    let title = "Brancher sur SW-Etage2";
    assert!(window.query_by_role_and_label(Role::Dialog, title).is_some());
    let to = proposed(&window);
    window.key_press(Key::Enter);
    settle(&mut window);
    let links = window.state().session().document().links();
    assert_eq!(links.len(), before.links().len() + 1);
    let link = links.last().unwrap();
    assert_eq!((&link.a.interface, &link.b.interface), (&Some(from), &Some(to)));
    window.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    window.run();
    assert_eq!(*window.state().session().document(), before);

    // Le port où les flèches sont allées, et non le proposé. Puis un seul Échap repose tout.
    letters(&mut window, "c");
    window.run();
    if window
        .query_by_role_and_label(Role::Dialog, "Brancher sur SW-Core")
        .is_none()
    {
        let place = at(&window, "SW-Core");
        click(&mut window, place, Modifiers::NONE);
    }
    window.key_press(Key::ArrowRight);
    window.run();
    let lit = focused(&window).unwrap();
    assert!(lit.contains(", libre"), "{lit}");
    let place = at(&window, "SW-Etage2");
    click(&mut window, place, Modifiers::NONE);
    assert!(window.query_by_role_and_label(Role::Dialog, title).is_some());
    window.key_press(Key::Enter);
    settle(&mut window);
    let document = window.state().session().document();
    let link = document.links().last().unwrap();
    let core = document.device(&link.a.device).unwrap();
    let port = core
        .interfaces
        .iter()
        .find(|port| Some(&port.id) == link.a.interface.as_ref());
    let name = &port.unwrap().name;
    assert!(lit.starts_with(&format!("Port {name},")), "{lit} {name}");
}

/// Point 2 : un port pris n'est jamais choisi en silence, la croix garde le câble, Échap le repose.
#[test]
fn un_port_occupe_se_choisit_d_abord() {
    let mut window = build(builder(Theme::Light, [1440.0, 900.0], 1.0), Sample::Siege);
    let before = window.state().session().document().clone();
    let place = at(&window, "SW-Core");
    click(&mut window, place, Modifiers::NONE);
    letters(&mut window, "c");
    window.run();
    window.key_press(Key::Home);
    window.run();
    let lit = focused(&window).unwrap();
    assert!(lit.contains("occupé"), "{lit}");
    let place = at(&window, "SW-Etage2");
    click(&mut window, place, Modifiers::NONE);
    assert!(message(&window).contains("Choisissez d'abord un port sur SW-Core."));
    let starts = "Brancher sur SW-Core";
    assert!(window.query_by_role_and_label(Role::Dialog, starts).is_some());
    // La croix : le câble reste en main.
    window.get_by_label("Fermer le menu des ports").click();
    window.run();
    assert!(window.query_by_role_and_label(Role::Dialog, starts).is_none());
    assert!(window.state().tools().cable().is_some());
    let place = at(&window, "SW-Etage2");
    click(&mut window, place, Modifiers::NONE);
    window.key_press(Key::Escape);
    window.run();
    assert!(window.state().tools().cable().is_none());
    assert_eq!(*window.state().session().document(), before);
    assert!(!window.state().session().can_undo());
}

/// Point 3 : une copie hors de l'écran s'y montre, au même zoom.
#[test]
fn la_copie_qui_tombe_hors_de_l_ecran_se_montre() {
    let mut window = window(Sample::Siege);
    let id = {
        let session = window.state_mut().session_mut();
        let device = session
            .document()
            .devices()
            .iter()
            .max_by(|a, b| a.position.x.total_cmp(&b.position.x));
        let (id, place) = device.map(|device| (device.id.clone(), device.position)).unwrap();
        // Contre le bord droit.
        session.set_view(View {
            zoom: 1.0,
            origin: Point::new(place.x - 850.0, place.y - 350.0),
        });
        id
    };
    window.state_mut().session_mut().select(Some(id));
    window.run();
    let zoom = window.state().session().view().zoom;
    window.key_press_modifiers(Modifiers::COMMAND, Key::D);
    settle(&mut window);
    let session = window.state().session();
    let place = session.place(&session.selection()[0]).unwrap();
    assert!(place.min.x >= 0.0 && place.max.x <= 900.0, "{place:?}");
    assert!(place.min.y >= 0.0 && place.max.y <= 700.0, "{place:?}");
    assert_eq!(session.view().zoom, zoom);
}

/// Les cadres magenta peints autour de ce point du plan : celui du clavier.
fn frames(window: &Window, around: egui::Pos2) -> Vec<egui::Rect> {
    let ink = theme::color(
        theme::Palette::now(&window.ctx).scene,
        kyf_scene::Token::Selection,
    );
    // Le menu des ports en a un à lui.
    let menu = area(window, "Ports");
    let shapes = window.output().shapes.iter();
    let frames = shapes.filter_map(|clipped| match &clipped.shape {
        Shape::Rect(shape) if shape.stroke.width == 2.0 && shape.stroke.color == ink => Some(shape.rect),
        _ => None,
    });
    let own = frames.filter(|frame| frame.contains(around) && !menu.contains_rect(*frame));
    own.collect()
}

/// Le cadre du clavier entoure l'équipement et son nom : son trait ne barre jamais le texte. Menu des ports ouvert, il n'y en a plus.
#[test]
fn aucun_cadre_ne_coupe_le_nom() {
    let alone = |kind: &str, name: &str| {
        let device = Device::new(ObjectId::new("a"), kind, name, Position::default());
        Document::new("Essai", vec![device], Vec::new()).unwrap()
    };
    let samples = [
        alone("borne-wifi", "AP 1"),
        alone("serveur", "SRV-Web copie"),
        kyf_app::samples::siege().unwrap(),
    ];
    for document in samples {
        let count = document.devices().len();
        for rank in 0..count {
            for zoom in [0.5, 1.0, 2.0] {
                let mut window = window(Sample::Empty);
                let device = document.devices()[rank].clone();
                *window.state_mut().session_mut() = Session::new(document.clone());
                let session = window.state_mut().session_mut();
                let (x, y) = (device.position.x, device.position.y);
                let origin = Point::new(x - 450.0 / zoom, y - 350.0 / zoom);
                session.set_view(View { zoom, origin });
                session.select(Some(device.id.clone()));
                window.run();
                window.key_press(Key::Tab);
                window.run();
                if window.state().session().name_place(&device.id).is_none() {
                    continue;
                }
                let mut tries = 0;
                while !focused(&window).is_some_and(|text| text.starts_with(&device.name)) && tries < 40 {
                    window.key_press(Key::Tab);
                    window.run();
                    tries += 1;
                }
                let look = |window: &Window, step: &str| {
                    let session = window.state().session();
                    let point = |point: Point| pos2(point.x as f32, point.y as f32);
                    let revealed = session.revealed().map(|(item, _)| item);
                    let own = session.scene().items.iter().chain(revealed).filter(|item| {
                        let is_text = matches!(item.shape, kyf_scene::Shape::Label(_));
                        is_text && *item.object == *device.id.as_str()
                    });
                    let texts = own.filter_map(|item| item.on_screen(&session.view()));
                    let texts: Vec<_> = texts
                        .map(|text| egui::Rect::from_min_max(point(text.min), point(text.max)))
                        .collect();
                    assert!(!texts.is_empty(), "{step} : {} sans nom", device.name);
                    let icon = point(session.place(&device.id).unwrap().center());
                    let frames = frames(window, icon);
                    assert!(!frames.is_empty(), "{step} : {} sans cadre", device.name);
                    for (frame, text) in frames
                        .iter()
                        .flat_map(|frame| texts.iter().map(move |text| (frame, *text)))
                    {
                        let is_clear = frame.contains_rect(text) || !frame.expand(2.0).intersects(text);
                        assert!(is_clear, "{step} : {} à {zoom} : {frame:?} {text:?}", device.name);
                    }
                };
                look(&window, "clavier");
                // Connecter : le menu de ses ports s'ouvre et prend le clavier. L'icône soulevée dit de qui il parle.
                letters(&mut window, "c");
                window.run();
                assert!(window.state().tools().cable().unwrap().asks().is_some());
                let session = window.state().session();
                let icon = session.place(&device.id).unwrap().center();
                let frames = frames(&window, pos2(icon.x as f32, icon.y as f32));
                assert!(frames.is_empty(), "{} : {frames:?}", device.name);
                let marks: Vec<_> = session.focus().devices().collect();
                assert!(
                    marks.contains(&(rank, kyf_app::focus::Mark::Plugged)),
                    "{marks:?}"
                );
            }
        }
    }
}

/// Un grand plan pendant que la fenêtre s'étire : le temps de chaque image. En version finale :
/// `cargo test --release -p kyf_desktop --test window mesurer_l_etirement -- --ignored --nocapture`.
#[test]
#[ignore = "une mesure"]
fn mesurer_l_etirement() {
    let mut window = build(
        builder(Theme::Light, [2560.0, 1440.0], 1.0),
        Sample::Generated(2000),
    );
    for whole in [true, false] {
        if !whole {
            window.state_mut().session_mut().pan_by(1.0, 0.0);
            window.run();
        }
        for chosen in [false, true] {
            let id = window.state().session().document().devices()[1000].id.clone();
            window.state_mut().session_mut().select(chosen.then_some(id));
            settle(&mut window);
            let mut times = Vec::new();
            let mut last = Instant::now();
            stretch(&mut window, |_| {
                times.push(last.elapsed());
                last = Instant::now();
            });
            times.sort();
            let (middle, most) = (times[times.len() / 2], times[times.len() - 1]);
            println!("tout voir {whole}, choisi {chosen} : médiane {middle:?}, au plus {most:?}");
        }
    }
}

/// Un message ne déplace pas le plan quand la fenêtre change : seul celui de l'ouverture a sa place, et il la garde.
#[test]
fn un_message_ne_fait_pas_sauter_le_plan() {
    let mut window = build(builder(Theme::Light, [1440.0, 900.0], 1.0), Sample::Siege);
    let first = window.state().session().view();
    let place = at(&window, "SW-Core");
    click(&mut window, place, Modifiers::NONE);
    window.event(egui::Event::Copy);
    window.run();
    assert!(!message(&window).is_empty());
    window.set_size(vec2(1438.0, 900.0));
    window.step();
    let zoom = window.state().session().view().zoom;
    assert!(
        (zoom / first.zoom - 1.0).abs() < 0.01,
        "{} puis {zoom}",
        first.zoom
    );
    window.set_size(vec2(1440.0, 900.0));
    window.step();
    assert_eq!(window.state().session().view(), first);
}

/// Un câble posé après « Tout voir » : la fenêtre réduite montre encore tout le plan.
#[test]
fn apres_un_cable_la_fenetre_reduite_montre_tout() {
    for size in [[470.0, 540.0], [900.0, 700.0]] {
        let mut window = build(builder(Theme::Light, size, 1.0), Sample::Siege);
        let links = |window: &Window| window.state().session().document().links().len();
        let before = links(&window);
        letters(&mut window, "c");
        for name in ["PC-101", "SW-Etage2"] {
            let place = at(&window, name);
            click(&mut window, place, Modifiers::NONE);
            window.key_press(Key::Enter);
            settle(&mut window);
        }
        assert_eq!(links(&window), before + 1, "{size:?}");
        window.set_size(vec2(size[0] * 0.7, size[1] * 0.8));
        settle(&mut window);
        assert!(shows_all(&window), "{size:?}");
    }
}

/// Un poste entouré de trop près à droite, à gauche et dessous : son nom va au-dessus.
fn crowd() -> Vec<Device> {
    let around = [
        (0.0, 0.0),
        (60.0, 0.0),
        (-60.0, 0.0),
        (0.0, 60.0),
        (60.0, 60.0),
        (-60.0, 60.0),
        (200.0, 0.0),
    ];
    let named = around.into_iter().enumerate().map(|(rank, (x, y))| {
        let id = ObjectId::new(format!("p{rank}"));
        Device::new(id, "pc", format!("POSTE-{rank}"), Position { x, y })
    });
    named.collect()
}

/// En contraste élevé, chaque équipement choisi a son cadre, seul ou non : il ne passe jamais sur son nom, de quelque côté qu'il soit.
#[test]
fn plusieurs_choisis_gardent_leur_nom() {
    use kyf_scene::label::Side;
    let ink = theme::color(kyf_scene::theme::Theme::Contrast, kyf_scene::Token::Selection);
    let mut sides = Vec::new();
    for size in [[470.0, 540.0], [900.0, 700.0]] {
        for document in [
            Sample::Siege.document(),
            Sample::Generated(500).document(),
            Document::new("Serré", crowd(), Vec::new()).unwrap(),
        ] {
            let mut window = build(builder(Theme::Light, size, 1.0), Sample::Empty);
            *window.state_mut().session_mut() = Session::new(document);
            theme::set_contrast(&window.ctx, true);
            settle(&mut window);
            window.key_press_modifiers(Modifiers::COMMAND, Key::Num1);
            window.run();
            let fitted = window.state().session().view().zoom;
            for zoom in [fitted, 0.4, 0.6, 1.0, 2.0] {
                let session = window.state_mut().session_mut();
                session.zoom_to(
                    zoom,
                    Point::new(f64::from(size[0]) / 2.0, f64::from(size[1]) / 2.0),
                );
                // Dans la foule, les cadres des voisins se couvriraient : celui du milieu, et un autre au loin.
                let crowded = ["p0", "p6"].map(ObjectId::new);
                if session
                    .document()
                    .device(&crowded[1])
                    .is_some_and(|device| device.name == "POSTE-6")
                {
                    session.select_only(crowded);
                } else {
                    session.select_all();
                }
                settle(&mut window);
                let session = window.state().session();
                let point = |point: Point| pos2(point.x as f32, point.y as f32);
                let on_window = |place: Rect| egui::Rect::from_min_max(point(place.min), point(place.max));
                let (mut inks, mut texts) = (Vec::new(), Vec::new());
                for clipped in &window.output().shapes {
                    match &clipped.shape {
                        // Les quatre côtés du cadre, puis ses coins pleins.
                        Shape::Rect(own) if own.stroke.color == ink && own.stroke.width == 2.0 => {
                            let (inner, outer) = (own.rect, own.rect.expand(2.0));
                            inks.extend([
                                outer.with_max_x(inner.left()),
                                outer.with_min_x(inner.right()),
                                outer.with_max_y(inner.top()),
                                outer.with_min_y(inner.bottom()),
                            ]);
                        }
                        Shape::Rect(own) if own.fill == ink && own.rect.size() == vec2(7.0, 7.0) => {
                            inks.push(own.rect);
                        }
                        Shape::Text(own) => texts.push(own.visual_bounding_rect()),
                        _ => {}
                    }
                }
                let screen = window.ctx.content_rect();
                for device in session
                    .selection()
                    .iter()
                    .filter_map(|id| session.document().device(id))
                {
                    let icon = on_window(session.place(&device.id).unwrap());
                    let (Some(text), true) = (session.text_place(&device.id), screen.contains_rect(icon))
                    else {
                        continue;
                    };
                    let text = on_window(text);
                    // Son cadre à lui, et non celui d'un voisin.
                    let near = inks.iter().filter(|part| icon.expand(10.0).contains_rect(**part));
                    let near: Vec<_> = near.collect();
                    assert!(near.len() >= 4, "{size:?} {zoom} {} : sans cadre", device.name);
                    for letters in texts.iter().filter(|own| text.contains(own.center())) {
                        let cut = near
                            .iter()
                            .find(|part| part.intersect(letters.shrink(1.0)).is_positive());
                        assert!(
                            cut.is_none(),
                            "{size:?} {zoom} {} : {cut:?} {letters:?}",
                            device.name
                        );
                    }
                    let labels = session.scene().items.iter().filter_map(|item| match &item.shape {
                        kyf_scene::Shape::Label(label) if *item.object == *device.id.as_str() => Some(label),
                        _ => None,
                    });
                    let shown = labels.filter(|label| session.view().label(label).is_some());
                    sides.extend(shown.map(|label| label.side));
                }
            }
        }
    }
    for side in [Side::Right, Side::Left, Side::Below, Side::Above] {
        assert!(sides.contains(&side), "{side:?}");
    }
}

/// Après « Annuler », l'équipement est revenu avant le plan : en attendant, son cadre est déjà celui qu'il aura.
#[test]
fn annuler_ne_coupe_pas_le_cadre_en_attendant_le_plan() {
    use kyf_app::model::DeviceSize;
    use kyf_scene::label::Side;
    let mut window = build(
        builder(Theme::Light, [1280.0, 800.0], 1.0),
        Sample::Generated(500),
    );
    theme::set_contrast(&window.ctx, true);
    settle(&mut window);
    for (side, x, y) in [
        (Side::Below, 0.0, -200.0),
        (Side::Right, -200.0, 0.0),
        (Side::Left, 200.0, 0.0),
    ] {
        for size in [None, Some(DeviceSize::Small), Some(DeviceSize::Large)] {
            let devices = window.state().session().document().devices().to_vec();
            let mut is_tried = false;
            for device in devices {
                let id = &device.id;
                let named = |window: &Window| window.state().session().name_place(id).map(|(side, _)| side);
                let session = window.state_mut().session_mut();
                session.set_view(kyf_scene::View {
                    zoom: 1.0,
                    origin: Point::new(device.position.x - 640.0, device.position.y - 400.0),
                });
                if named(&window) != Some(side) {
                    continue;
                }
                window.state_mut().session_mut().select_only([id.clone()]);
                settle(&mut window);
                let whole = drawn_frame(&window, id);
                let objects = vec![id.clone()];
                let command = match size {
                    None => Command::Move {
                        objects,
                        by: Position { x, y },
                    },
                    Some(size) => Command::SetDevice {
                        objects,
                        setting: DeviceSetting::Size(size),
                    },
                };
                let session = window.state_mut().session_mut();
                session.play(&command).unwrap().unwrap();
                settle(&mut window);
                let is_kept = named(&window) == Some(side);
                assert!(window.state_mut().session_mut().undo().unwrap());
                // Son nom a changé de côté : un autre équipement dira mieux si le cadre tient.
                if !is_kept {
                    settle(&mut window);
                    continue;
                }
                let (mut late, start) = (0, Instant::now());
                while window.state().session().draft().is_some() {
                    window.step();
                    let frame = drawn_frame(&window, id);
                    let gap = (frame.min - whole.min).abs().max((frame.max - whole.max).abs());
                    assert!(
                        gap.max_elem() < 1.5,
                        "{side:?} {size:?} {late} : {frame:?} {whole:?}"
                    );
                    late += 1;
                    assert!(start.elapsed() < Duration::from_secs(60));
                }
                assert!(late > 0);
                settle(&mut window);
                assert_eq!(drawn_frame(&window, id), whole);
                is_tried = true;
                break;
            }
            assert!(is_tried, "{side:?} {size:?} : aucun nom ne garde son côté");
        }
    }
}

/// Le cadre de cet équipement tel qu'il vient d'être peint, compté depuis son milieu.
fn drawn_frame(window: &Window, id: &ObjectId) -> egui::Rect {
    let center = window.state().session().place(id).map(|place| place.center());
    let center = center.map_or(egui::Pos2::ZERO, |at| pos2(at.x as f32, at.y as f32));
    let all = frames(window, center);
    assert_eq!(all.len(), 1, "{all:?}");
    all[0].translate(-center.to_vec2())
}
