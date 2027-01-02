//! Poser et relier avec « / » (planche 2F, repères 1 à 9), dans l'application entière.

use super::add::{all_names, letters, message};
use super::modify::{at, click, focused, names_chosen, written};
use super::ports::{id, key, places, plan_rings, put, view};
use super::*;
use kyf_app::model::{Aggregate, Device, Document, Link};
use kyf_desktop::theme::Palette;

const LINE: &str = "Insérer un équipement";
const TO_CORE: &str = "Poser et relier à SW-Core";

/// Le siège, « SW-Core » choisi et mis à `core` ; le pointeur est à `pointer`.
fn chosen(theme: Theme, size: [f32; 2], core: egui::Pos2, pointer: egui::Pos2) -> Window {
    let mut window = build(builder(theme, size, 1.0), Sample::Siege);
    prepare(&mut window, core, pointer);
    window
}

fn prepare(window: &mut Window, core: egui::Pos2, pointer: egui::Pos2) {
    put(window, "SW-Core", core);
    let core = id(window, "SW-Core");
    window.state_mut().session_mut().select_only([core]);
    settle(window);
    window.hover_at(pointer);
    window.run();
}

fn usual() -> Window {
    chosen(
        Theme::Light,
        [1280.0, 800.0],
        pos2(800.0, 330.0),
        pos2(450.0, 240.0),
    )
}

fn open_line(window: &mut Window, text: &str) {
    letters(window, "/");
    letters(window, text);
    window.run();
}

fn both(window: &mut Window) {
    window.key_press_modifiers(Modifiers::COMMAND, Key::Enter);
    window.run();
}

fn line(window: &Window) -> egui::Rect {
    area(window, "Insérer")
}

/// La ligne qui relie : ce qu'elle dit, sa place, et si elle se presse.
fn offered(window: &Window) -> Option<(String, egui::Rect, bool)> {
    let mut nodes = window.root().children_recursive();
    let node = nodes.find(|node| {
        let node = node.accesskit_node();
        let label = node.label().unwrap_or_default();
        node.role() == Role::Button
            && (label.starts_with("Poser et relier") || label.contains("se pose sans"))
    })?;
    let own = node.accesskit_node();
    Some((own.label().unwrap(), node.rect(), !own.is_disabled()))
}

fn described(window: &Window) -> String {
    let field = window.get_by_role_and_label(Role::TextInput, LINE);
    field.accesskit_node().description().unwrap_or_default()
}

/// Les tirets de l'aperçu, dans l'ordre où ils se suivent.
fn dashes(window: &Window) -> Vec<[egui::Pos2; 2]> {
    let second = Palette::now(&window.ctx).second;
    let shapes = window.output().shapes.iter();
    let dashes = shapes.filter_map(|clipped| match &clipped.shape {
        Shape::LineSegment { points, stroke } => {
            ((stroke.width - 2.2).abs() < 0.01 && stroke.color == second).then_some(*points)
        }
        _ => None,
    });
    dashes.collect()
}

/// Les dessins à moitié pâles : celui de l'aperçu.
fn pale(window: &Window) -> Vec<egui::Rect> {
    let half = pictures(window).into_iter();
    let half = half.filter(|(_, color)| (120..=135).contains(&color.a()));
    half.map(|(place, _)| place).collect()
}

fn undo(window: &mut Window) {
    window.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    settle(window);
}

fn remade(document: &Document, change: impl FnOnce(&mut Vec<Device>, &mut Vec<Link>)) -> Document {
    let (mut devices, mut links) = (document.devices().to_vec(), document.links().to_vec());
    change(&mut devices, &mut links);
    let made = Document::new(document.title(), devices, links).unwrap();
    let made = made.with_vlans(document.vlans().to_vec()).unwrap();
    made.with_aggregates(document.aggregates().to_vec()).unwrap()
}

/// « SW-Core » n'a plus que ses ports câblés.
fn fill_core(window: &mut Window) {
    let core = id(window, "SW-Core");
    let made = remade(window.state().session().document(), |devices, links| {
        let mut devices = devices.iter_mut();
        let device = devices.find(|device| device.id == core).unwrap();
        let ends = links.iter().flat_map(|link| [&link.a, &link.b]);
        let ends = ends.filter(|end| end.device == core);
        let used: Vec<_> = ends.filter_map(|end| end.interface.clone()).collect();
        device.interfaces.retain(|port| used.contains(&port.id));
    });
    let before = view(window);
    *window.state_mut().session_mut() = Session::new(made);
    settle(window);
    let session = window.state_mut().session_mut();
    session.set_view(before);
    session.select_only([core]);
    settle(window);
}

/// Où tombe l'aperçu, dans la fenêtre : au point de la grille le plus proche du pointeur.
fn landing(window: &Window, pointer: egui::Pos2) -> egui::Pos2 {
    let view = view(window);
    let plan = view.to_plan(Point::new(pointer.x.into(), pointer.y.into()));
    let grid = |value: f64| (value / 20.0).round() * 20.0;
    let at = view.to_screen(Point::new(grid(plan.x), grid(plan.y)));
    pos2(at.x as f32, at.y as f32)
}

/// Repères 1 et 2 : au clavier, à la souris, ou par un lecteur d'écran.
#[test]
fn ctrl_entree_ou_un_clic_pose_et_relie_d_un_seul_pas() {
    type Act = fn(&mut Window);
    let acts: [Act; 3] = [
        both,
        |window| {
            let place = offered(window).unwrap().1.center();
            click(window, place, Modifiers::NONE);
        },
        |window| window.get_by_label_contains(TO_CORE).click(),
    ];
    for act in acts {
        let mut window = usual();
        let before = window.state().session().document().clone();
        open_line(&mut window, "sw");
        let (said, _, is_open) = offered(&window).unwrap();
        assert_eq!(said, format!("{TO_CORE}. Port 1/6, vers le port 1/25"));
        assert!(is_open);
        act(&mut window);
        settle(&mut window);
        assert!(window.query_by_label(LINE).is_none());
        let after = window.state().session().document().clone();
        assert_eq!(after.devices().len(), before.devices().len() + 1);
        assert_eq!(after.links().len(), before.links().len() + 1);
        let link = after.links().last().unwrap();
        assert_eq!(link.a.device, id(&window, "SW-Core"));
        assert_eq!(link.b.device, id(&window, "SW 1"));
        // C'est l'équipement qui est choisi, et qui a le clavier.
        assert_eq!(names_chosen(&window), ["SW 1"]);
        assert_eq!(
            focused(&window).as_deref(),
            Some("SW 1, Switch administrable, choisi")
        );
        assert!(message(&window).contains("SW 1 posé et relié à SW-Core, port 1/6."));

        undo(&mut window);
        assert_eq!(*window.state().session().document(), before);
        assert_eq!(names_chosen(&window), ["SW-Core"]);
        assert!(!window.state().session().can_undo());
        assert_eq!(
            focused(&window).as_deref(),
            Some("SW-Core, Switch de cœur (core), 10.0.99.1/24, choisi")
        );
    }
}

#[test]
fn le_bouton_annuler_du_message_rend_aussi_le_depart() {
    let mut window = usual();
    let before = window.state().session().document().clone();
    open_line(&mut window, "pc");
    both(&mut window);
    settle(&mut window);
    let notice = area(&window, "Message");
    let undo = window
        .get_all_by_label("Annuler")
        .find(|node| notice.contains_rect(node.rect()));
    undo.unwrap().click();
    settle(&mut window);
    assert_eq!(*window.state().session().document(), before);
    assert_eq!(names_chosen(&window), ["SW-Core"]);
}

/// Entrée ne change pas de rôle.
#[test]
fn entree_pose_seul_comme_avant() {
    let mut window = usual();
    let links = window.state().session().document().links().len();
    open_line(&mut window, "sw");
    assert!(
        written(&window)
            .iter()
            .any(|(text, _)| text == "Entrée : poser seul")
    );
    key(&mut window, Key::Enter);
    settle(&mut window);
    assert_eq!(names_chosen(&window), ["SW 1"]);
    assert_eq!(window.state().session().document().links().len(), links);
    // Le prochain câble partirait donc de lui.
    open_line(&mut window, "pc");
    assert!(offered(&window).unwrap().0.starts_with("Poser et relier à SW 1."));
}

/// L'aperçu : l'équipement pâle là où il tombera, et son câble en tirets d'un bord à l'autre.
fn check_preview(window: &Window, spot: egui::Pos2, name: &str) {
    let pale = pale(window);
    assert_eq!(pale.len(), 1, "{name}");
    assert!(
        (pale[0].center() - spot).length() < 1.5,
        "{name} {pale:?} {spot:?}"
    );
    let dashes = dashes(window);
    assert!(dashes.len() > 4, "{name} {dashes:?}");
    let mut core = places(window, "SW-Core").0;
    if Palette::now(&window.ctx).scene == kyf_scene::theme::Theme::Contrast {
        core = core.expand(6.0);
    }
    let ends = [dashes[0][0], dashes[dashes.len() - 1][1]];
    assert!(
        core.expand(6.0).contains(ends[0]) && !core.contains(ends[0]),
        "{name}"
    );
    assert!(pale[0].expand(13.0).contains(ends[1]), "{name} {ends:?} {pale:?}");
    let texts = written(window);
    let far = ["1/6", "1/25"].map(|port| texts.iter().filter(|(text, _)| text == port).count());
    assert_eq!(far, [1, 1], "{name}");
}

#[test]
fn l_apercu_se_montre_au_survol_ou_tant_que_ctrl_est_tenu() {
    let mut window = usual();
    let pointer = pos2(450.0, 240.0);
    let spot = landing(&window, pointer);
    open_line(&mut window, "sw");
    let nothing = |window: &Window| pale(window).is_empty() && dashes(window).is_empty();
    assert!(nothing(&window));

    let row = offered(&window).unwrap().1;
    window.hover_at(row.center());
    window.run();
    check_preview(&window, spot, "survol");
    // Sur un résultat, plus rien.
    window.hover_at(
        window
            .get_by_role_and_label(Role::ListBoxOption, "Switch administrable")
            .rect()
            .center(),
    );
    window.run();
    assert!(nothing(&window));

    window.event(Event::ModifiersChanged(Modifiers::COMMAND));
    window.run();
    check_preview(&window, spot, "Ctrl");
    window.event(Event::ModifiersChanged(Modifiers::NONE));
    window.run();
    assert!(nothing(&window));
    // AltGr est Ctrl et Alt : il sert à écrire.
    window.event(Event::ModifiersChanged(Modifiers::COMMAND | Modifiers::ALT));
    window.run();
    assert!(nothing(&window));
    window.event(Event::ModifiersChanged(Modifiers::NONE));

    // Il tombe là où l'aperçu le montrait.
    both(&mut window);
    settle(&mut window);
    assert!((at(&window, "SW 1") - spot).length() < 0.5);
    assert!(nothing(&window));
}

/// Ce que l'on vient de poser ne touche aucun autre équipement, ni son nom.
pub(crate) fn check_alone(window: &Window, name: &str, case: &str) {
    let icon = places(window, name).0;
    for other in all_names(window).iter().filter(|other| *other != name) {
        let (own, text) = places(window, other);
        assert!(!icon.intersects(own), "{case} : {name} sur {other}");
        let on_text = text.is_some_and(|text| icon.intersects(text));
        assert!(!on_text, "{case} : {name} sur le nom de {other}");
    }
}

/// Le pointeur reste sur l'équipement que l'on vient de choisir d'un clic : le neuf va à côté, là où l'aperçu le montre.
#[test]
fn le_pointeur_reste_sur_le_depart_et_rien_ne_se_recouvre() {
    for (links, size) in [
        (true, [1280.0, 800.0]),
        (false, [1280.0, 800.0]),
        (true, [900.0, 700.0]),
        (false, [900.0, 700.0]),
    ] {
        let mut window = build(builder(Theme::Light, size, 1.0), Sample::Siege);
        if size[0] > 1000.0 {
            // Le zoom où le défaut a été vu, tout le plan à l'écran.
            let session = window.state_mut().session_mut();
            session.zoom_by(1.02 / session.view().zoom, Point::new(640.0, 400.0));
            settle(&mut window);
        }
        let place = at(&window, "SW-Etage1");
        click(&mut window, place, Modifiers::NONE);
        settle(&mut window);
        assert!(size[0] < 1000.0 || (view(&window).zoom - 1.02).abs() < 1e-9);
        assert_eq!(names_chosen(&window), ["SW-Etage1"]);
        let before = window.state().session().document().clone();
        open_line(&mut window, "imprimante");
        window.event(Event::ModifiersChanged(Modifiers::COMMAND));
        window.run();
        let spot = pale(&window)[0].center();
        window.event(Event::ModifiersChanged(Modifiers::NONE));
        window.run();
        if links {
            both(&mut window);
        } else {
            key(&mut window, Key::Enter);
        }
        settle(&mut window);
        let case = if links { "Ctrl+Entrée" } else { "Entrée" };
        assert_eq!(names_chosen(&window), ["IMP 1"]);
        check_alone(&window, "IMP 1", case);
        let posed = at(&window, "IMP 1");
        if links {
            assert!((posed - spot).length() < 1.5, "{posed:?} {spot:?}");
        }
        assert!((posed - place).length() < 260.0, "{case} {posed:?} {place:?}");
        if links {
            assert!(message(&window).contains("IMP 1 posé et relié à SW-Etage1, port 1/3."));
        }
        undo(&mut window);
        assert_eq!(*window.state().session().document(), before);
    }
}

/// Échap ferme la ligne, et l'aperçu avec elle.
#[test]
fn echap_ne_laisse_rien() {
    let mut window = usual();
    open_line(&mut window, "sw");
    window.event(Event::ModifiersChanged(Modifiers::COMMAND));
    window.run();
    assert_eq!(pale(&window).len(), 1);
    window.event(Event::ModifiersChanged(Modifiers::NONE));
    let place = offered(&window).unwrap().1.center();
    window.hover_at(place);
    window.run();
    assert_eq!(pale(&window).len(), 1);
    key(&mut window, Key::Escape);
    assert!(pale(&window).is_empty() && dashes(&window).is_empty());
    assert_eq!(names_chosen(&window), ["SW-Core"]);
    assert!(!window.state().session().can_undo());
}

/// Repère 4 : la ligne est celle d'avant, au pixel près, et Ctrl+Entrée ne fait rien.
#[test]
fn sans_un_seul_equipement_choisi_la_ligne_ne_change_pas() {
    let link = |window: &Window| window.state().session().document().links()[0].id.clone();
    type Choice<'a> = &'a dyn Fn(&Window) -> Vec<ObjectId>;
    let choices: [(&str, Choice); 3] = [
        ("rien", &|_| Vec::new()),
        ("deux", &|window| vec![id(window, "SW-Core"), id(window, "FW-1")]),
        ("un câble", &|window| vec![link(window)]),
    ];
    for (name, choice) in choices {
        let mut window = usual();
        let chosen = choice(&window);
        window.state_mut().session_mut().select_only(chosen);
        settle(&mut window);
        let count = window.state().session().document().devices().len();
        open_line(&mut window, "");
        assert_eq!(offered(&window), None, "{name}");
        assert_eq!(
            described(&window),
            "Flèches haut et bas : choisir. Entrée : poser sous le pointeur",
            "{name}"
        );
        // Sous le pointeur, à sa droite, et à la même taille qu'avant.
        let line = line(&window);
        assert_eq!(line.min, pos2(460.0, 262.0), "{name}");
        assert_eq!(line.width(), 340.0, "{name}");
        assert!(line.height() == 276.0, "{name} {line:?}");
        window.event(Event::ModifiersChanged(Modifiers::COMMAND));
        both(&mut window);
        assert!(pale(&window).is_empty() && dashes(&window).is_empty(), "{name}");
        assert!(window.query_by_label(LINE).is_some(), "{name}");
        assert_eq!(window.state().session().document().devices().len(), count);
    }
}

/// Repère 3 : on remplit un switch sans y revenir ; cliquer sur l'équipement posé repart de lui.
#[test]
fn le_suivant_se_relie_au_meme_equipement() {
    let mut window = usual();
    for (rank, port) in ["1/6", "1/7", "1/8"].into_iter().enumerate() {
        let from = at(&window, "SW-Core");
        window.hover_at(from + vec2(-440.0 + 110.0 * rank as f32, -120.0));
        window.run();
        open_line(&mut window, "pc");
        let said = offered(&window).unwrap().0;
        assert_eq!(said, format!("{TO_CORE}. Port {port}, vers le port Ethernet"));
        both(&mut window);
        settle(&mut window);
        assert_eq!(names_chosen(&window), [format!("PC {}", rank + 1)]);
    }
    let place = at(&window, "PC 3");
    click(&mut window, place, Modifiers::NONE);
    settle(&mut window);
    assert_eq!(names_chosen(&window), ["PC 3"]);
    window.hover_at(place + vec2(-20.0, -100.0));
    window.run();
    open_line(&mut window, "sw");
    assert!(offered(&window).unwrap().0.starts_with("Poser et relier à PC 3."));
}

/// Un appui de trop ne retire pas du choix ce qui vient d'être posé : « / » repart du bon équipement. Après autre chose, Ctrl+Entrée
/// choisit comme avant.
#[test]
fn un_second_ctrl_entree_ne_fait_rien() {
    let mut window = usual();
    open_line(&mut window, "pc");
    both(&mut window);
    settle(&mut window);
    let before = window.state().session().document().clone();
    for _ in 0..2 {
        both(&mut window);
        settle(&mut window);
        assert_eq!(names_chosen(&window), ["PC 1"]);
    }
    assert_eq!(*window.state().session().document(), before);
    open_line(&mut window, "pc");
    assert!(offered(&window).unwrap().0.starts_with(TO_CORE));
    window.key_press(Key::Escape);
    window.run();
    both(&mut window);
    assert!(names_chosen(&window).is_empty());
}

/// Dans la fenêtre : la ligne ne propose pas un port d'agrégat, et le câble posé n'en prend pas les VLAN.
#[test]
fn la_ligne_evite_un_agregat_sans_cable() {
    let mut window = usual();
    let core = id(&window, "SW-Core");
    let session = window.state_mut().session_mut();
    let (view, document) = (session.view(), session.document().clone());
    let ports = &document.device(&core).unwrap().interfaces;
    let port = |name: &str| ports.iter().find(|port| port.name == name).unwrap().id.clone();
    let group = Aggregate::new(
        ObjectId::new("po9"),
        core.clone(),
        "Po9",
        vec![port("1/6"), port("1/7")],
    );
    let mut all = document.aggregates().to_vec();
    all.push(group);
    *session = Session::new(document.with_aggregates(all).unwrap());
    settle(&mut window);
    let session = window.state_mut().session_mut();
    session.set_view(view);
    session.select_only([core]);
    settle(&mut window);
    window.hover_at(pos2(450.0, 240.0));
    window.run();
    open_line(&mut window, "pc");
    let said = offered(&window).unwrap().0;
    assert_eq!(said, format!("{TO_CORE}. Port 1/8, vers le port Ethernet"));
    both(&mut window);
    settle(&mut window);
    assert!(message(&window).contains("PC 1 posé et relié à SW-Core, port 1/8."));
}

/// Repère 5.
#[test]
fn sans_port_libre_la_ligne_dit_celui_qui_s_ajoute() {
    let mut window = usual();
    fill_core(&mut window);
    window.hover_at(pos2(450.0, 240.0));
    window.run();
    let before = window.state().session().document().clone();
    open_line(&mut window, "pc");
    let said = offered(&window).unwrap().0;
    assert_eq!(said, format!("{TO_CORE}. Plus de port libre : if1 sera ajouté"));
    both(&mut window);
    settle(&mut window);
    assert!(message(&window).contains("PC 1 posé et relié à SW-Core, port if1 ajouté."));
    let core = id(&window, "SW-Core");
    let ports = |document: &Document| document.device(&core).unwrap().interfaces.len();
    assert_eq!(ports(window.state().session().document()), ports(&before) + 1);
    undo(&mut window);
    assert_eq!(*window.state().session().document(), before);
    assert_eq!(names_chosen(&window), ["SW-Core"]);
}

/// Repère 6 : grisée, elle dit pourquoi, et rien ne la presse. Entrée pose toujours.
#[test]
fn un_type_sans_port_grise_la_ligne() {
    let mut window = usual();
    let before = window.state().session().document().clone();
    open_line(&mut window, "baie");
    key(&mut window, Key::ArrowDown);
    let (said, place, is_open) = offered(&window).unwrap();
    assert_eq!(said, "Baie ou rack. Aucun port : se pose sans câble");
    assert!(!is_open);
    window.event(Event::ModifiersChanged(Modifiers::COMMAND));
    both(&mut window);
    window.event(Event::ModifiersChanged(Modifiers::NONE));
    click(&mut window, place.center(), Modifiers::NONE);
    window.run();
    assert!(pale(&window).is_empty() && dashes(&window).is_empty());
    assert!(window.query_by_label(LINE).is_some());
    assert_eq!(*window.state().session().document(), before);
    // Une baie de stockage a des ports : la ligne se rallume.
    key(&mut window, Key::ArrowUp);
    let (said, _, is_open) = offered(&window).unwrap();
    assert!(is_open && said.starts_with(TO_CORE), "{said}");
    key(&mut window, Key::ArrowDown);
    key(&mut window, Key::Enter);
    settle(&mut window);
    assert_eq!(names_chosen(&window), ["Baie 1"]);
    assert_eq!(
        window.state().session().document().links().len(),
        before.links().len()
    );
}

/// Repère 9 : Tab, « / », Ctrl+Entrée. Il se pose au milieu, là où l'aperçu le montrait.
#[test]
fn tout_se_fait_au_clavier_seul() {
    let mut window = window(Sample::Siege);
    for _ in 0..60 {
        if focused(&window).is_some_and(|name| name.starts_with("SW-Core,")) {
            break;
        }
        key(&mut window, Key::Tab);
    }
    assert_eq!(names_chosen(&window), [""; 0]);
    assert_eq!(plan_rings(&window).len(), 1);
    open_line(&mut window, "sw");
    assert_eq!(
        described(&window),
        "Flèches haut et bas : choisir. Entrée : poser sur le plan. Ctrl+Entrée : poser et relier à \
         SW-Core. Port 1/6, vers le port 1/25"
    );
    window.event(Event::ModifiersChanged(Modifiers::COMMAND));
    window.run();
    let spot = pale(&window)[0].center();
    both(&mut window);
    window.event(Event::ModifiersChanged(Modifiers::NONE));
    settle(&mut window);
    assert_eq!(names_chosen(&window), ["SW 1"]);
    assert!((at(&window, "SW 1") - spot).length() < 1.5);
    assert_eq!(
        focused(&window).as_deref(),
        Some("SW 1, Switch administrable, choisi")
    );
    // Et l'on recommence sans quitter le clavier.
    open_line(&mut window, "pc");
    assert!(offered(&window).unwrap().0.starts_with(TO_CORE));
    key(&mut window, Key::Escape);
    undo(&mut window);
    assert_eq!(names_chosen(&window), ["SW-Core"]);
}

/// Un lecteur d'écran entend les ports quand le type change.
#[test]
fn les_ports_se_disent_avec_le_type() {
    let mut window = usual();
    open_line(&mut window, "sw");
    assert!(message(&window).contains("5 équipements, Switch administrable. Port 1/6, vers le port 1/25"));
    key(&mut window, Key::ArrowDown);
    key(&mut window, Key::ArrowDown);
    let said = message(&window);
    assert!(
        said.contains("Switch non administrable. Port 1/6, vers le port 1"),
        "{said}"
    );
    letters(&mut window, "zz");
    window.run();
    assert_eq!(offered(&window), None);
    assert!(message(&window).contains("Aucun équipement ne correspond."));
}

/// Un schéma que l'on ne peut que regarder : rien ne change, et on dit pourquoi.
#[test]
fn en_lecture_seule_rien_ne_se_pose() {
    let mut window = usual();
    window.state_mut().session_mut().freeze(true);
    let before = window.state().session().document().clone();
    open_line(&mut window, "sw");
    if window.query_by_label(LINE).is_some() {
        both(&mut window);
        settle(&mut window);
    }
    assert_eq!(*window.state().session().document(), before);
    assert_eq!(names_chosen(&window), ["SW-Core"]);
    assert!(message(&window).contains("Lecture seule"));
}

/// La ligne reste dans la fenêtre, à toutes les tailles. Elle ne cache ni l'équipement de départ, ni l'aperçu.
#[test]
fn la_ligne_ne_cache_ni_le_depart_ni_l_apercu() {
    let mut hidden = 0;
    let mut seen = 0;
    for size in [
        [470.0, 540.0],
        [619.0, 700.0],
        [620.0, 540.0],
        [900.0, 700.0],
        [1280.0, 800.0],
        [3440.0, 1440.0],
    ] {
        let mut window = build(builder(Theme::Light, size, 1.0), Sample::Siege);
        let screen = egui::Rect::from_min_size(pos2(0.0, 0.0), size.into());
        let shares = [0.2, 0.5, 0.8];
        let cores = [(0.2, 0.2), (0.8, 0.2), (0.5, 0.5), (0.2, 0.8), (0.8, 0.8)];
        for core in cores.map(|(x, y)| vec2(x, y)) {
            for pointer in shares.into_iter().flat_map(|x| shares.map(|y| vec2(x, y))) {
                let place = |share: egui::Vec2| screen.lerp_inside(share);
                if core == pointer {
                    continue;
                }
                prepare(&mut window, place(core), place(pointer));
                let from = places(&window, "SW-Core");
                let from = from.1.map_or(from.0, |text| from.0.union(text));
                open_line(&mut window, "");
                let line = line(&window);
                let name = format!("{size:?} {core:?} {pointer:?} {line:?}");
                assert!(screen.contains_rect(line), "{name}");
                assert!(!line.intersects(from), "{name} {from:?}");
                if size[0] < 620.0 {
                    assert_eq!((line.left(), line.right()), (12.0, size[0] - 12.0), "{name}");
                } else {
                    assert_eq!(line.width(), 340.0, "{name}");
                }
                // Entre l'en-tête et le pied.
                for bar in [TITLE_BAR, FOOT] {
                    assert!(!line.intersects(area(&window, bar)), "{name} {bar}");
                }
                if size[0] >= 1280.0 {
                    // Il y a toujours la place de tous les résultats, sauf un parfois à 800 de haut.
                    let least = if size[0] > 1280.0 { 326.0 } else { 292.0 };
                    assert!((least..=326.0).contains(&line.height()), "{name}");
                }
                window.event(Event::ModifiersChanged(Modifiers::COMMAND));
                window.run();
                let pale = pale(&window);
                let covered = pale.iter().any(|ghost| line.intersects(ghost.shrink(1.0)));
                seen += 1;
                hidden += usize::from(covered);
                // Seule une petite fenêtre n'a pas la place de tout montrer.
                assert!(!covered || size[0] <= 620.0, "{name} {pale:?}");
                window.event(Event::ModifiersChanged(Modifiers::NONE));
                key(&mut window, Key::Escape);
            }
        }
    }
    println!("aperçu caché {hidden} fois sur {seen}");
    assert!(hidden * 4 < seen);
}

/// Repère 1 : elle s'ouvre du côté opposé à l'équipement de départ.
#[test]
fn la_ligne_s_ouvre_du_cote_oppose() {
    let scenes = [
        (pos2(950.0, 330.0), 240.0, true),
        (pos2(150.0, 330.0), 240.0, false),
        // Le départ est au-dessus : rien ne gêne, ni d'un côté ni de l'autre.
        (pos2(950.0, 200.0), 400.0, true),
        (pos2(150.0, 200.0), 400.0, false),
    ];
    for (core, pointer, is_left) in scenes {
        let mut window = chosen(Theme::Light, [1280.0, 800.0], core, pos2(600.0, pointer));
        open_line(&mut window, "sw");
        let line = line(&window);
        assert!(line.top() > pointer + 20.0, "{line:?}");
        if is_left {
            assert!(line.right() < 600.0 && line.right() > 570.0, "{line:?}");
        } else {
            assert!(line.left() > 600.0 && line.left() < 630.0, "{line:?}");
        }
    }
}

/// Repère 8 : l'aperçu est à l'encre, et le départ garde le cadre de ce qui est choisi.
#[test]
fn en_contraste_eleve_le_depart_garde_son_cadre() {
    let mut window = usual();
    theme::set_contrast(&window.ctx, true);
    settle(&mut window);
    window.hover_at(pos2(450.0, 240.0));
    window.run();
    let ink = theme::color(kyf_scene::theme::Theme::Contrast, kyf_scene::Token::Selection);
    let frames = |window: &Window| {
        let core = places(window, "SW-Core").0.expand(12.0);
        let shapes = window.output().shapes.iter();
        let frames = shapes.filter(|clipped| match &clipped.shape {
            Shape::Rect(rect) => {
                (rect.fill == ink || rect.stroke.color == ink) && core.contains_rect(rect.rect)
            }
            _ => false,
        });
        frames.count()
    };
    let before = frames(&window);
    assert!(before >= 5, "{before}");
    open_line(&mut window, "sw");
    window.event(Event::ModifiersChanged(Modifiers::COMMAND));
    window.run();
    assert_eq!(frames(&window), before);
    check_preview(&window, landing(&window, pos2(450.0, 240.0)), "contraste");
}

#[cfg(windows)]
mod images {
    use super::*;

    /// Une pose alors que le pointeur est resté sur l'équipement choisi, et dix poses de suite avec le catalogue ouvert.
    #[test]
    #[ignore = "ne contrôle rien : à lancer avec --ignored pour regarder les images"]
    fn ecrire_poser_sans_recouvrir() {
        let folder = std::env::var_os("KYFTOPO_CAPTURES").map(PathBuf::from).unwrap();
        let _turn = crate::images::TURN.lock().unwrap_or_else(PoisonError::into_inner);
        std::fs::create_dir_all(&folder).unwrap();
        let save = |window: &mut Window, name: &str| {
            window.run();
            let image = window.render().unwrap();
            image.save(folder.join(format!("{name}.png"))).unwrap();
        };
        for (size, theme) in [
            ([1280.0, 800.0], Theme::Light),
            ([1280.0, 800.0], Theme::Dark),
            ([470.0, 540.0], Theme::Light),
        ] {
            let look = format!("{}-{theme:?}", size[0]);
            for name in ["SW-Etage1", "SW-Core"] {
                let mut window = build(builder(theme, size, 1.0), Sample::Siege);
                let place = at(&window, name);
                click(&mut window, place, Modifiers::NONE);
                settle(&mut window);
                open_line(&mut window, "imprimante");
                save(&mut window, &format!("{look}-{name}-1-ligne"));
                window.event(Event::ModifiersChanged(Modifiers::COMMAND));
                save(&mut window, &format!("{look}-{name}-2-apercu"));
                window.event(Event::ModifiersChanged(Modifiers::NONE));
                both(&mut window);
                settle(&mut window);
                save(&mut window, &format!("{look}-{name}-3-pose"));
            }
            for sample in [Sample::Empty, Sample::Siege] {
                let mut window = build(builder(theme, size, 1.0), sample);
                letters(&mut window, "a");
                window.run();
                for _ in 0..10 {
                    let tile = window.get_by_label("Ajouter : Switch administrable").rect();
                    click(&mut window, tile.center(), Modifiers::SHIFT);
                    settle(&mut window);
                }
                save(&mut window, &format!("{look}-dix-{sample:?}"));
            }
        }
    }
    use std::path::PathBuf;
    use std::sync::PoisonError;

    /// Pose la souris sur la ligne qui relie.
    fn aim(window: &mut Window) {
        let place = offered(window).unwrap().1.center();
        window.hover_at(place);
    }

    #[test]
    #[ignore = "ne contrôle rien : à lancer avec --ignored pour regarder les images"]
    fn ecrire_poser_et_relier() {
        let folder = std::env::var_os("KYFTOPO_CAPTURES").map(PathBuf::from).unwrap();
        let _turn = crate::images::TURN.lock().unwrap_or_else(PoisonError::into_inner);
        std::fs::create_dir_all(&folder).unwrap();
        type Act = fn(&mut Window);
        let scenes: [(&str, Act); 12] = [
            ("r1-ouverte", |window| open_line(window, "sw")),
            ("r1-survol", |window| {
                open_line(window, "sw");
                aim(window);
            }),
            ("r2-apres", |window| {
                open_line(window, "sw");
                both(window);
            }),
            ("r3-suivant", |window| {
                open_line(window, "sw");
                both(window);
                settle(window);
                let place = at(window, "SW-Core") + vec2(-120.0, 90.0);
                window.hover_at(place);
                window.run();
                open_line(window, "pc");
                aim(window);
            }),
            ("r4-rien", |window| {
                window.state_mut().session_mut().select(None);
                open_line(window, "sw");
            }),
            ("r5-plein", |window| {
                fill_core(window);
                open_line(window, "sw");
                aim(window);
            }),
            ("r6-sans-port", |window| {
                open_line(window, "baie");
                key(window, Key::ArrowDown);
            }),
            ("r7-sans-lettre", |window| {
                open_line(window, "");
                aim(window);
            }),
            ("r8-de-pres", |window| {
                let core = at(window, "SW-Core");
                window
                    .state_mut()
                    .session_mut()
                    .zoom_by(2.0, Point::new(core.x.into(), core.y.into()));
                settle(window);
                open_line(window, "sw");
                aim(window);
            }),
            ("r9-clavier", |window| {
                window.state_mut().session_mut().select(None);
                window.event(Event::PointerGone);
                window.run();
                for _ in 0..40 {
                    if focused(window).is_some_and(|name| name.starts_with("SW-Core")) {
                        break;
                    }
                    key(window, Key::Tab);
                }
                open_line(window, "sw");
                window.event(Event::ModifiersChanged(Modifiers::COMMAND));
            }),
            ("r10-a-droite", |window| {
                let core = at(window, "SW-Core");
                window.hover_at(core + vec2(150.0, 110.0));
                window.run();
                open_line(window, "serv");
                aim(window);
            }),
            ("r11-de-loin", |window| {
                let core = at(window, "SW-Core");
                window
                    .state_mut()
                    .session_mut()
                    .zoom_by(0.3, Point::new(core.x.into(), core.y.into()));
                settle(window);
                open_line(window, "sw");
                aim(window);
            }),
        ];
        let only = std::env::var("KYFTOPO_SCENE").unwrap_or_default();
        for (theme, tone) in [
            (Theme::Light, "clair"),
            (Theme::Dark, "sombre"),
            (Theme::Dark, "contraste"),
        ] {
            for size in [[470.0, 540.0], [900.0, 700.0], [1280.0, 800.0], [3440.0, 1440.0]] {
                for (name, act) in scenes {
                    let file = format!("{name}-{tone}-{}x{}.png", size[0], size[1]);
                    if !only.split(',').all(|part| file.contains(part)) {
                        continue;
                    }
                    let mut window = build(builder(theme, size, 1.0).wgpu(), Sample::Siege);
                    window.state_mut().draw_window(true);
                    if tone == "contraste" {
                        theme::set_contrast(&window.ctx, true);
                    }
                    settle(&mut window);
                    let core = pos2(size[0] * 0.63, size[1] * 0.37);
                    let away = vec2((size[0] * 0.3).min(420.0), (size[1] * 0.13).min(110.0));
                    prepare(&mut window, core, core - away);
                    act(&mut window);
                    settle(&mut window);
                    window.render().unwrap().save(folder.join(file)).unwrap();
                }
            }
        }
    }
}
