//! L'écran « Revue » : ce qu'il montre, ce qu'il choisit sur le plan, et tout ce qu'il ne change pas.

use super::modify::{at, click, focused, names_chosen};
use super::ports::{click_on, id, key};
use super::properties::{DRAWER, alt_enter, calm, show};
use super::*;
use kyf_app::Command;
use kyf_app::model::{Device, Document, Link, Medium, Position, VlanList};
use kyf_app::review::{Review, review};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

const REVIEW: &str = "Revue";
const CLOSE: &str = "Fermer la revue";

/// Le même document, un équipement changé.
fn changed(document: &Document, name: &str, change: impl Fn(&mut Device)) -> Document {
    let mut devices = document.devices().to_vec();
    change(devices.iter_mut().find(|device| device.name == name).unwrap());
    Document::new(document.title(), devices, document.links().to_vec()).unwrap()
}

/// Les deux erreurs de la planche 2D.
fn planche() -> Document {
    let document = changed(&kyf_app::samples::siege().unwrap(), "PC-201", |device| {
        device.interfaces[0].address = Some("10.0.10.101/24".to_owned());
    });
    changed(&document, "SW-Etage2", |device| {
        let port = device.interfaces.iter_mut().find(|port| port.name == "1/25");
        port.unwrap().vlans.as_mut().unwrap().tagged = VlanList::parse("10,99");
    })
}

fn put(window: &mut Window, document: Document) {
    *window.state_mut().session_mut() = Session::new(document);
    settle(window);
}

fn with(builder: HarnessBuilder<App>, document: Document) -> Window {
    let app = App::open(document, "Carte d'essai".to_owned());
    let mut window = fresh(builder, app);
    settle(&mut window);
    window
}

fn sized(size: [f32; 2], document: Document) -> Window {
    with(builder(Theme::Light, size, 1.0), document)
}

/// Attend que la revue montre bien ce document.
#[track_caller]
fn wait(window: &mut Window) {
    window.run_steps(30);
    let start = Instant::now();
    while !window.state().review().is_settled(window.state().session()) {
        assert!(start.elapsed() < Duration::from_secs(60), "la revue n'arrive pas");
        std::thread::sleep(Duration::from_millis(1));
        window.step();
    }
    settle(window);
}

/// Le bouton, à la souris.
fn press(window: &mut Window) {
    let place = window.get_by_role_and_label(Role::Button, REVIEW).rect();
    click(window, place.center(), Modifiers::NONE);
    window.run();
}

/// L'ouvre au clavier, même sous « ··· ».
#[track_caller]
fn enter(window: &mut Window) {
    if window.query_by_role_and_label(Role::Button, REVIEW).is_some() {
        window.get_by_role_and_label(Role::Button, REVIEW).focus();
        window.run();
        key(window, Key::Enter);
    } else {
        window.get_by_label("Autres commandes").focus();
        window.run();
        key(window, Key::Enter);
        window.get_by_role_and_label(Role::MenuItem, REVIEW).focus();
        window.run();
        key(window, Key::Enter);
    }
    wait(window);
    assert!(is_shown(window, REVIEW));
}

/// Ce que dit chaque point, dans l'ordre.
fn said(window: &Window) -> Vec<String> {
    let points = window.query_all_by_role(Role::ListBoxOption);
    points
        .filter_map(|point| point.accesskit_node().label())
        .collect()
}

/// Le point choisi, s'il y en a un.
fn chosen(window: &Window) -> Option<String> {
    let mut points = window.query_all_by_role(Role::ListBoxOption);
    let point = points.find(|point| point.accesskit_node().is_selected() == Some(true))?;
    point.accesskit_node().label()
}

/// Tous ses paragraphes.
fn read(window: &Window) -> String {
    let labels = window.query_all_by_role(Role::Label);
    let labels: Vec<String> = labels.filter_map(|node| node.accesskit_node().value()).collect();
    labels.join(" ")
}

fn document(window: &Window) -> Arc<Document> {
    Arc::clone(window.state().session().shared())
}

/// Le clavier est à la liste. Un lecteur d'écran, lui, lit son point courant.
#[track_caller]
fn on_list(window: &Window) {
    let focused = window.ctx.memory(|memory| memory.focused());
    assert_eq!(focused, Some(egui::Id::unique("Points de la revue")));
}

/// La revue du siège, avec ses deux erreurs : trois points, dans l'ordre du moteur. L'ouvrir ne choisit rien et ne change rien.
#[test]
fn la_planche_a_trois_points() {
    let mut window = sized([1280.0, 800.0], planche());
    let (before, view) = (document(&window), window.state().session().view());
    press(&mut window);
    wait(&mut window);
    assert!(is_shown(&window, REVIEW));
    let said = said(&window);
    let all: Vec<&str> = said.iter().map(String::as_str).collect();
    assert_eq!(all.len(), 3, "{all:?}");
    let found = review(&before);
    for (said, finding) in all.iter().zip(&found.findings) {
        assert!(said.contains(&finding.title), "{said}");
        assert!(said.contains(&finding.reason), "{said}");
    }
    assert_eq!(chosen(&window), None);
    assert!(window.state().session().selection().is_empty());
    assert_eq!(window.state().session().view(), view);
    on_list(&window);
    // Tout parcourir, puis fermer : le schéma est le même, et rien n'est à annuler.
    for to in [
        Key::ArrowDown,
        Key::ArrowDown,
        Key::ArrowDown,
        Key::Home,
        Key::End,
    ] {
        key(&mut window, to);
        settle(&mut window);
    }
    assert!(chosen(&window).unwrap().contains(&found.findings[2].title));
    press(&mut window);
    assert!(!is_shown(&window, REVIEW));
    assert!(Arc::ptr_eq(&before, &document(&window)));
    assert!(!window.state().session().is_changed());
}

/// Ce qu'un point met en cause est choisi sur le plan et s'y voit, à toutes les tailles, d'où que l'on soit parti.
#[test]
fn ce_que_dit_un_point_se_voit() {
    for size in [
        [470.0, 540.0],
        [620.0, 540.0],
        [900.0, 700.0],
        [1280.0, 800.0],
        [3440.0, 1440.0],
    ] {
        let mut window = sized(size, planche());
        let found = review(&document(&window));
        enter(&mut window);
        for (rank, finding) in found.findings.iter().enumerate() {
            // De très loin du schéma.
            let mut away = window.state().session().view();
            (away.zoom, away.origin) = (2.5, Point::new(-9000.0, 9000.0));
            window.state_mut().session_mut().set_view(away);
            if rank == 0 {
                key(&mut window, Key::Space);
            } else {
                key(&mut window, Key::ArrowDown);
            }
            settle(&mut window);
            assert!(chosen(&window).unwrap().contains(&finding.title));
            let session = window.state().session();
            let wanted = if finding.links.is_empty() {
                &finding.devices
            } else {
                &finding.links
            };
            let selection: Vec<&ObjectId> = session.selection().iter().collect();
            assert_eq!(selection.len(), wanted.len(), "{}", finding.title);
            assert!(wanted.iter().all(|id| selection.contains(&id)));
            let (all, panel) = (window.ctx.content_rect(), area(&window, REVIEW));
            assert!(all.contains_rect(panel), "{size:?} {panel:?}");
            for device in &finding.devices {
                let place = session.document().device(device).unwrap();
                let place = at(&window, &place.name);
                assert!(all.contains(place), "{size:?} {} {place:?}", finding.title);
                assert!(!panel.contains(place), "{size:?} {} {place:?}", finding.title);
            }
        }
    }
}

/// Avec les animations, la vue y va peu à peu, même si le tiroir bouge encore, et s'arrête dès que l'utilisateur la prend en main.
#[test]
fn la_vue_y_va_peu_a_peu() {
    for size in [[470.0, 540.0], [1280.0, 800.0]] {
        for takes_over in [false, true] {
            let mut window = sized(size, planche());
            enter(&mut window);
            animate(&mut window);
            let mut away = window.state().session().view();
            away.origin.x -= 3000.0;
            window.state_mut().session_mut().set_view(away);
            window.key_press(Key::End);
            window.step();
            window.step();
            window.step();
            let view = window.state().session().view();
            assert_ne!(view, away, "{size:?}");
            let on_screen = |window: &Window| {
                let all = window.ctx.content_rect();
                ["PC-101", "PC-201"].iter().all(|name| {
                    let place = at(window, name);
                    all.contains(place) && !area(window, REVIEW).contains(place)
                })
            };
            assert!(!on_screen(&window), "{size:?} : d'un coup");
            if takes_over {
                window.state_mut().session_mut().pan_by(0.0, 40.0);
                let taken = window.state().session().view();
                window.run_steps(60);
                let moved = window.state().session().view().origin.x - taken.origin.x;
                assert!(moved.abs() < 1.0, "{size:?} {moved}");
            } else {
                window.run_steps(60);
                assert!(on_screen(&window), "{size:?}");
            }
        }
    }
}

/// Un clic sur un point le choisit aussi. Le clavier reste à la liste, et la vue ne bouge pas si tout se voit déjà.
#[test]
fn un_clic_choisit_un_point() {
    let mut window = sized([1280.0, 800.0], planche());
    press(&mut window);
    wait(&mut window);
    let second = said(&window)[1].clone();
    let press = |window: &mut Window| {
        let place = window.get_by_role_and_label(Role::ListBoxOption, &second).rect();
        click(window, place.center(), Modifiers::NONE);
        settle(window);
        assert_eq!(chosen(window).as_ref(), Some(&second));
        assert!(!window.state().session().selection().is_empty());
        window.state().session().view()
    };
    let view = press(&mut window);
    assert_eq!(press(&mut window), view);
}

/// Dans la liste, rien de ce qui se tape ne change le schéma : ni Suppr, ni une lettre, ni une flèche.
#[test]
fn rien_de_ce_qui_se_tape_ne_change_le_schema() {
    for size in [[470.0, 540.0], [1280.0, 800.0]] {
        let mut window = sized(size, planche());
        let before = document(&window);
        enter(&mut window);
        key(&mut window, Key::Space);
        for to in [
            Key::Delete,
            Key::Backspace,
            Key::ArrowDown,
            Key::ArrowLeft,
            Key::ArrowRight,
        ] {
            key(&mut window, to);
            settle(&mut window);
        }
        for (key, text) in [(Key::A, "a"), (Key::S, "s"), (Key::F, "f"), (Key::Slash, "/")] {
            window.key_press(key);
            typed(&window, text);
            window.run();
            settle(&mut window);
        }
        assert!(Arc::ptr_eq(&before, &document(&window)), "{size:?}");
        assert!(is_shown(&window, REVIEW), "{size:?}");
        on_list(&window);
    }
}

/// Un câble choisi par la revue ne part pas avec Suppr tapé sur ses autres boutons non plus.
#[test]
fn suppr_sur_la_croix_ne_supprime_rien() {
    let mut window = sized([1280.0, 800.0], planche());
    let before = document(&window);
    enter(&mut window);
    key(&mut window, Key::End);
    window.get_by_label(CLOSE).focus();
    window.run();
    key(&mut window, Key::Delete);
    settle(&mut window);
    assert!(Arc::ptr_eq(&before, &document(&window)));
}

/// Échap la ferme et rend le clavier au bouton qui l'ouvre, ou à « ··· » quand il y est rangé.
#[test]
fn echap_rend_le_clavier_au_bouton() {
    for (size, opener) in [
        ([470.0, 540.0], "Autres commandes"),
        ([900.0, 700.0], REVIEW),
        ([1280.0, 800.0], REVIEW),
    ] {
        let mut window = sized(size, planche());
        enter(&mut window);
        on_list(&window);
        key(&mut window, Key::ArrowDown);
        let selection = window.state().session().selection().iter().count();
        assert!(selection > 0);
        key(&mut window, Key::Escape);
        settle(&mut window);
        assert!(!is_shown(&window, REVIEW), "{size:?}");
        assert_eq!(focused(&window).as_deref(), Some(opener), "{size:?}");
        // Ce qui est choisi le reste : Échap n'a fait qu'une chose.
        assert_eq!(window.state().session().selection().iter().count(), selection);
    }
}

/// Étroite, un point à la fois, et deux flèches qui s'arrêtent aux bouts.
#[test]
fn etroite_un_point_a_la_fois() {
    let mut window = sized([470.0, 540.0], planche());
    enter(&mut window);
    assert_eq!(said(&window).len(), 1);
    let heading = |window: &Window| {
        let all = window.query_all_by_role(Role::Heading);
        let all: Vec<String> = all.filter_map(|node| node.accesskit_node().label()).collect();
        all.join(" ")
    };
    assert!(heading(&window).contains("1 sur 3"), "{}", heading(&window));
    let is_off = |window: &Window, name: &str| {
        let node = window.get_by_label(name);
        node.accesskit_node().is_disabled()
    };
    assert!(is_off(&window, "Point précédent") && !is_off(&window, "Point suivant"));
    for _ in 0..2 {
        window.get_by_label("Point suivant").click();
        settle(&mut window);
    }
    assert!(heading(&window).contains("3 sur 3"), "{}", heading(&window));
    assert!(!is_off(&window, "Point précédent") && is_off(&window, "Point suivant"));
    let panel = area(&window, REVIEW);
    let all = window.ctx.content_rect();
    assert_eq!((panel.width(), panel.bottom()), (all.width(), all.bottom()));
}

fn plain(name: &str) -> Device {
    Device::new(ObjectId::new(name), "pc", name, Position { x: 0.0, y: 0.0 })
}

/// Sans « Internet » sur le schéma, les pannes ne sont pas vérifiées : la phrase paraît, liste vide ou non. Sans équipement, elle invite.
#[test]
fn ce_qui_n_est_pas_verifie_se_dit() {
    let unchecked = |window: &Window| {
        let all = window.query_all_by_role(Role::Label);
        let mut all = all.filter_map(|node| node.accesskit_node().value());
        all.find(|text| text.starts_with("Pannes : pas vérifiées."))
    };
    for size in [[470.0, 540.0], [1280.0, 800.0]] {
        let alone = Document::new("Seul", vec![plain("SW-1")], Vec::new()).unwrap();
        let mut window = sized(size, alone);
        enter(&mut window);
        assert!(said(&window).is_empty());
        assert!(read(&window).contains("Rien trouvé."), "{size:?}");
        assert!(unchecked(&window).is_some(), "{size:?}");
        assert_eq!(focused(&window).as_deref(), Some(CLOSE), "{size:?}");

        let mut window = sized(size, planche());
        enter(&mut window);
        assert_eq!(unchecked(&window), None, "{size:?}");

        let empty = Document::new("Vide", Vec::new(), Vec::new()).unwrap();
        put(&mut window, empty);
        wait(&mut window);
        assert!(said(&window).is_empty() && unchecked(&window).is_none());
        assert_eq!(window.state().review().runs(), 1, "aucun calcul sans équipement");
    }
}

/// Un changement du schéma, comme un autre.
fn nudge(window: &mut Window) {
    let core = id(window, "SW-Core");
    let by = Position { x: 0.0, y: 10.0 };
    let objects = vec![core];
    let session = window.state_mut().session_mut();
    session.play(&Command::Move { objects, by }).unwrap();
}

/// Fermée, elle ne calcule rien. Ouverte, une rafale de changements ne lance qu'un calcul, et le point choisi le reste.
#[test]
fn une_rafale_ne_lance_qu_un_calcul() {
    let mut window = sized([1280.0, 800.0], planche());
    window.run_steps(60);
    assert_eq!(window.state().review().runs(), 0);
    enter(&mut window);
    assert_eq!(window.state().review().runs(), 1);
    key(&mut window, Key::End);
    settle(&mut window);
    let last = chosen(&window).unwrap();
    for _ in 0..8 {
        nudge(&mut window);
        window.step();
    }
    wait(&mut window);
    assert_eq!(window.state().review().runs(), 2);
    assert_eq!(chosen(&window).map(|point| point.len()), Some(last.len()));
    press(&mut window);
    nudge(&mut window);
    window.run_steps(90);
    assert_eq!(window.state().review().runs(), 2);
}

/// Le calcul d'un essai attend qu'on le lâche.
static GATE: AtomicUsize = AtomicUsize::new(0);

fn slow(document: &Arc<Document>) -> Review {
    let start = Instant::now();
    while GATE.load(Ordering::SeqCst) == 0 && start.elapsed() < Duration::from_secs(30) {
        std::thread::sleep(Duration::from_millis(1));
    }
    review(document)
}

/// Changer de schéma pendant un calcul : rien de l'autre ne se montre, ni avant ni après.
#[test]
fn un_autre_schema_n_a_pas_les_points_du_premier() {
    let mut window = sized([1280.0, 800.0], planche());
    window.state_mut().review_with(slow);
    press(&mut window);
    window.run_steps(5);
    assert!(is_shown(&window, REVIEW) && said(&window).is_empty());
    start_model(&mut window, Sample::Siege);
    window.run_steps(5);
    assert!(said(&window).is_empty());
    GATE.store(1, Ordering::SeqCst);
    wait(&mut window);
    let own = review(&document(&window));
    assert_eq!(said(&window).len(), own.findings.len());
}

fn broken(_: &Arc<Document>) -> Review {
    std::panic::resume_unwind(Box::new("essai"))
}

/// Un calcul qui échoue le dit, sans liste ni « Rien trouvé », et ne recommence pas en boucle.
#[test]
fn un_calcul_qui_echoue_le_dit() {
    let mut window = sized([1280.0, 800.0], planche());
    window.state_mut().review_with(broken);
    enter(&mut window);
    window.run_steps(60);
    assert!(said(&window).is_empty());
    assert_eq!(window.state().review().runs(), 1);
    let all = read(&window);
    assert!(all.contains(kyf_app::review::texts::FAILED), "{all}");
    assert!(!all.contains("Rien trouvé"), "{all}");
}

/// Elle prend la place des propriétés sans que le plan bouge, et la leur rend.
#[test]
fn elle_prend_la_place_des_proprietes_et_la_rend() {
    let mut window = sized([1280.0, 800.0], planche());
    show(&mut window, "SW-Core");
    let view = window.state().session().view();
    let place = area(&window, DRAWER);
    press(&mut window);
    wait(&mut window);
    assert!(is_shown(&window, REVIEW) && !is_shown(&window, DRAWER));
    assert_eq!(
        (area(&window, REVIEW), window.state().session().view()),
        (place, view)
    );
    // Un clic sur le plan choisit, sans rouvrir les propriétés.
    click_on(&mut window, "PC-101");
    calm(&mut window);
    assert_eq!(names_chosen(&window), ["PC-101"]);
    assert!(is_shown(&window, REVIEW) && !is_shown(&window, DRAWER));
    press(&mut window);
    settle(&mut window);
    assert!(!is_shown(&window, REVIEW) && is_shown(&window, DRAWER));
    assert_eq!(window.state().session().view(), view);
    // Alt+Entrée prend la place.
    press(&mut window);
    wait(&mut window);
    alt_enter(&mut window);
    assert!(!is_shown(&window, REVIEW) && is_shown(&window, DRAWER));
}

/// Ce qui se tapait dans les propriétés se garde quand la revue prend leur place.
#[test]
fn ouvrir_la_revue_garde_la_saisie() {
    let mut window = sized([1280.0, 800.0], planche());
    show(&mut window, "SW-Core");
    super::properties::enter(&mut window, "Nom");
    super::add::letters(&mut window, "X");
    press(&mut window);
    wait(&mut window);
    let session = window.state().session();
    let mut names = session.document().devices().iter().map(|device| &device.name);
    assert!(names.any(|name| name != "SW-Core" && name.contains("SW-Core")));
}

/// Un schéma en lecture seule se relit comme un autre.
#[test]
fn en_lecture_seule_aussi() {
    let mut window = sized([1280.0, 800.0], planche());
    window.state_mut().session_mut().freeze(true);
    let before = document(&window);
    enter(&mut window);
    assert_eq!(said(&window).len(), 3);
    key(&mut window, Key::End);
    settle(&mut window);
    assert!(!window.state().session().selection().is_empty());
    assert!(Arc::ptr_eq(&before, &document(&window)));
}

/// Deux mille postes qui ont la même adresse deux par deux : la fenêtre répond, et seuls les points qui se voient se dessinent.
#[test]
fn des_milliers_de_points_ne_ralentissent_pas() {
    let devices = (0..2000).map(|rank| {
        let mut device = plain(&format!("PC-{rank}"));
        device.address = Some(format!("10.0.{}.{}/16", rank / 2 / 250, rank / 2 % 250 + 1));
        device
    });
    let links = (1..2000).map(|rank| {
        let end = |rank: usize| ObjectId::new(format!("PC-{rank}"));
        let id = ObjectId::new(format!("l{rank}"));
        Link::new(id, end(rank - 1), end(rank), Medium::Copper)
    });
    let document = Document::new("Grand", devices.collect(), links.collect()).unwrap();
    let mut window = sized([1280.0, 800.0], document);
    press(&mut window);
    wait(&mut window);
    let shown = said(&window).len();
    assert!((3..40).contains(&shown), "{shown}");
    let start = Instant::now();
    key(&mut window, Key::End);
    settle(&mut window);
    assert!(start.elapsed() < Duration::from_secs(20), "{:?}", start.elapsed());
    let last = chosen(&window).unwrap();
    let total = review(window.state().session().shared()).findings.len();
    let rank = last.split(',').next().unwrap().chars();
    let rank: String = rank.filter(char::is_ascii_digit).collect();
    assert!(total >= 1000 && rank == total.to_string(), "{total} {last}");
    let panel = area(&window, REVIEW);
    let place = window.get_by_role_and_label(Role::ListBoxOption, &last).rect();
    assert!(panel.contains_rect(place), "{panel:?} {place:?}");
}

/// Ce que l'on exporte ne dépend pas de la revue.
#[test]
fn elle_n_entre_pas_dans_l_export() {
    let mut window = sized([1280.0, 800.0], planche());
    let scene = |window: &Window| format!("{:?}", window.state().session().plan().scene());
    let before = scene(&window);
    enter(&mut window);
    key(&mut window, Key::End);
    settle(&mut window);
    assert_eq!(before, scene(&window));
}

/// Sur un schéma vide, l'invite se range à côté d'elle.
#[test]
fn l_invite_d_un_schema_vide_reste_a_cote() {
    for size in [[620.0, 540.0], [900.0, 700.0], [1280.0, 800.0], [3440.0, 1440.0]] {
        let mut window = sized(size, Document::new("Vide", Vec::new(), Vec::new()).unwrap());
        press(&mut window);
        wait(&mut window);
        let panel = area(&window, REVIEW);
        for sample in Sample::MODELS {
            let name = format!("Partir du modèle « {} »", sample.name());
            let card = window.get_by_label(&name);
            assert!(card.rect().right() <= panel.left(), "{size:?} {}", sample.name());
        }
    }
}

/// Annuler un changement ne la ferme pas : elle se remet à jour.
#[test]
fn annuler_la_remet_a_jour() {
    let mut window = sized([1280.0, 800.0], planche());
    enter(&mut window);
    assert_eq!(said(&window).len(), 3);
    let pc = id(&window, "PC-201");
    window.state_mut().session_mut().select(Some(pc));
    window.state_mut().session_mut().delete_selection().unwrap();
    wait(&mut window);
    assert!(said(&window).len() < 3);
    window.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    window.run();
    wait(&mut window);
    assert_eq!(said(&window).len(), 3);
}

#[cfg(windows)]
mod images {
    use super::*;
    use std::path::PathBuf;
    use std::sync::PoisonError;

    #[test]
    #[ignore = "ne contrôle rien : à lancer avec --ignored pour regarder les images"]
    fn ecrire_la_revue() {
        let folder = std::env::var_os("KYFTOPO_CAPTURES").map(PathBuf::from).unwrap();
        let _turn = crate::images::TURN.lock().unwrap_or_else(PoisonError::into_inner);
        std::fs::create_dir_all(&folder).unwrap();
        type Act = fn(&mut Window);
        let scenes: [(&str, Act); 5] = [
            ("1-ouverte", enter),
            ("2-choisie", |window| {
                enter(window);
                key(window, Key::ArrowDown);
            }),
            ("3-rien", |window| {
                let alone = Document::new("Seul", vec![plain("SW-1")], Vec::new()).unwrap();
                put(window, alone);
                enter(window);
            }),
            ("4-vide", |window| {
                put(window, Document::new("Vide", Vec::new(), Vec::new()).unwrap());
                enter(window);
            }),
            ("5-sans-internet", |window| {
                let all = document(window);
                let (mut devices, links) = (all.devices().to_vec(), all.links().to_vec());
                let source = devices
                    .iter()
                    .position(|device| device.name == "Internet")
                    .unwrap();
                let gone = devices.remove(source).id;
                let links = links
                    .into_iter()
                    .filter(|link| link.a.device != gone && link.b.device != gone);
                put(window, Document::new("Essai", devices, links.collect()).unwrap());
                enter(window);
                key(window, Key::End);
            }),
        ];
        let only = std::env::var("KYFTOPO_SCENE").unwrap_or_default();
        for (theme, tone) in [
            (Theme::Light, "clair"),
            (Theme::Dark, "fonce"),
            (Theme::Dark, "contraste"),
        ] {
            for size in [
                [470.0, 540.0],
                [620.0, 540.0],
                [900.0, 700.0],
                [1280.0, 800.0],
                [3440.0, 1440.0],
            ] {
                for (name, act) in scenes {
                    let file = format!("{name}-{tone}-{}x{}.png", size[0], size[1]);
                    if !only.split(',').all(|part| file.contains(part)) {
                        continue;
                    }
                    let mut window = with(builder(theme, size, 1.0).wgpu(), planche());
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
