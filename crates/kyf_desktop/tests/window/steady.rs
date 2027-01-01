//! Tant que l'on peut viser une ligne de l'accueil, aucune ne change de place.

use super::*;

const SIZES: [[f32; 2]; 3] = [[470.0, 540.0], [1280.0, 800.0], [3440.0, 1440.0]];

/// Hors de la liste.
const AWAY: egui::Pos2 = pos2(3.0, 45.0);

impl Hall {
    /// Une autre fenêtre de kyfTopo change la liste, qui se relit ici.
    fn relist(&mut self, change: impl FnOnce(&mut Vec<Line>)) {
        change(&mut self.lines.lock().unwrap());
        self.is_fresh.store(true, Ordering::Relaxed);
        self.bench.window.run();
        assert!(!self.is_fresh.load(Ordering::Relaxed));
    }

    /// Tout ce qui peut arriver à la fois : une ligne neuve et une ancienne passent en tête, une part, et un fichier disparaît.
    fn upset(&mut self) {
        self.relist(|lines| {
            let find = |lines: &[Line], name: &str| {
                let found = lines.iter().position(|(line, _)| line.name() == name);
                found.unwrap()
            };
            lines.push(recent(r"C:\Neuf", "Neuf", ago(0, 23, 0), None));
            let at = find(lines, "Site distant");
            lines[at].0.seen = ago(0, 22, 0);
            let at = find(lines, "Atelier");
            lines[at].0.whereabouts = Whereabouts::Missing(false);
            let at = find(lines, "Plan salle B");
            lines.remove(at);
        });
    }

    fn at(&self, name: &str) -> egui::Rect {
        row(&self.bench.window, name)
    }

    fn point(&mut self, at: egui::Pos2) {
        self.bench.window.event(Event::PointerMoved(at));
        self.bench.window.step();
    }

    fn press(&mut self, at: egui::Pos2, pressed: bool) {
        self.bench.window.event(Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
        self.bench.window.step();
    }
}

/// L'ordre de `upset`, une fois que tout peut bouger.
const AFTER: [&str; 5] = ["Réseau du siège", "Neuf", "Site distant", "Étage type", "Atelier"];

/// La souris est sur la liste : rien ne bouge. Une ligne neuve va en bas, une ligne partie garde sa place sans rien faire, un fichier
/// disparu se marque là où il est. La souris sortie, tout se range.
#[test]
fn la_ligne_visee_ne_bouge_pas() {
    // Avec les 36 px de la barre de titre : l'essai demande que chaque ligne se voie en entier.
    for size in [[470.0, 576.0], SIZES[1], SIZES[2]] {
        let mut hall = Hall::new(size, lines());
        let before = names(&hall.bench.window);
        let places: Vec<egui::Rect> = before.iter().map(|name| hall.at(name)).collect();
        let aim = hall.at("Étage type").center();
        hall.point(aim);
        hall.upset();
        let mut wanted = before.clone();
        wanted.remove(1);
        wanted.push("Neuf".to_owned());
        assert_eq!(names(&hall.bench.window), wanted, "{size:?}");
        for (name, place) in before
            .iter()
            .zip(&places)
            .filter(|(name, _)| *name != "Plan salle B")
        {
            assert_eq!(hall.at(name), *place, "{size:?} {name}");
        }
        let window = &hall.bench.window;
        assert!(
            spoken(window, "Atelier").contains("Fichier introuvable"),
            "{size:?}"
        );
        let left = window.get_by_label("Plan salle B, N'est plus dans la liste");
        assert_eq!(left.rect(), places[1], "{size:?}");
        // Un clic sur la ligne partie n'ouvre rien, et l'autre ouvre la bonne.
        asked(&hall.bench);
        hall.bench.click(places[1].center());
        hall.bench.click(places[1].center());
        assert!(asked(&hall.bench).is_empty(), "{size:?}");
        hall.bench.click(aim);
        hall.bench
            .until("la bonne ligne", |window| was_opened(window, "Étage type"));
        // Sous un refus, on ne vise plus la liste : elle peut se ranger.
        if refused(&hall.bench.window).is_none() {
            assert_eq!(hall.at("Étage type"), places[2], "{size:?}");
        }
        hall.point(AWAY);
        hall.bench.window.run();
        assert_eq!(names(&hall.bench.window)[..5], AFTER, "{size:?}");
        assert!(!shows(&hall.bench.window, "N'est plus dans la liste"), "{size:?}");
    }
}

/// Un bouton est appuyé, même ailleurs : rien ne bouge avant qu'il se relâche.
#[test]
fn rien_ne_bouge_sous_un_appui() {
    for size in SIZES {
        let mut hall = Hall::new(size, lines());
        let before = hall.at("Étage type");
        hall.point(AWAY);
        hall.press(AWAY, true);
        hall.upset();
        assert_eq!(hall.at("Étage type"), before, "{size:?}");
        hall.press(AWAY, false);
        hall.bench.window.run();
        assert_eq!(names(&hall.bench.window)[..5], AFTER, "{size:?}");
    }
}

/// Un appui sur une ligne et un relâcher sur une autre n'ouvrent rien, que la souris ait bougé ou que la liste ait défilé.
#[test]
fn un_relacher_ailleurs_n_ouvre_rien() {
    for size in SIZES {
        for scrolls in [false, true] {
            let what = format!("{size:?} {scrolls}");
            let mut all = lines();
            all.extend((0..40).map(|rank| {
                let name = format!("Site {rank}");
                recent(r"C:\Sites", &name, ago(30 + rank, 9, 0), None)
            }));
            let mut hall = Hall::new(size, all);
            asked(&hall.bench);
            let from = hall.at("Étage type");
            let at = from.center_bottom() - egui::vec2(0.0, 2.0);
            hall.point(at);
            hall.press(at, true);
            let mut to = at;
            if scrolls {
                hall.bench.window.event(Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0.0, -96.0),
                    source: egui::MouseWheelSource::Unknown,
                    phase: egui::TouchPhase::Move,
                    modifiers: Modifiers::NONE,
                });
                hall.bench.window.run();
                assert!(hall.at("Étage type").bottom() < at.y, "{what}");
            } else {
                to.y += 4.0;
                hall.point(to);
            }
            hall.press(to, false);
            hall.bench.window.run();
            assert!(asked(&hall.bench).iter().all(|job| *job != "ouvrir"), "{what}");
            // Au même endroit, sans défiler, il ouvre.
            hall.press(to, true);
            hall.press(to, false);
            assert!(asked(&hall.bench).contains(&"ouvrir"), "{what}");
        }
    }
}

/// Le menu d'une ligne garde sa place et ses choix pendant que la liste change dessous. Il agit sur la ligne où il s'est ouvert ; partie,
/// il ne fait plus rien.
#[test]
fn le_menu_reste_celui_de_sa_ligne() {
    for size in SIZES {
        for name in ["Atelier", "Plan salle B"] {
            let what = format!("{size:?} {name}");
            let mut hall = Hall::new(size, lines());
            hall.point(AWAY);
            hall.bench.go_to(name);
            hall.bench.key(Modifiers::SHIFT, Key::F10);
            hall.bench.window.run();
            let wanted = menu(&hall.bench);
            let place = |hall: &Hall| {
                let nodes = hall.bench.window.root().children_recursive();
                let mut lines = nodes.filter(|node| node.accesskit_node().role() == Role::MenuItem);
                let line = lines.find(|node| node.accesskit_node().label().unwrap() == "Retirer de la liste");
                line.unwrap().rect()
            };
            let before = place(&hall);
            hall.upset();
            assert_eq!(menu(&hall.bench), wanted, "{what}");
            assert_eq!(place(&hall), before, "{what}");
            asked(&hall.bench);
            hall.bench.click(before.center());
            hall.bench.window.run();
            let is_there = name == "Atelier";
            let said = message(&hall.bench.window);
            assert_eq!(said.contains(name), is_there, "{what} {said}");
            assert!(!asked(&hall.bench).contains(&"ouvrir"), "{what}");
            assert!(!names(&hall.bench.window).contains(&name.to_owned()), "{what}");
            assert!(
                names(&hall.bench.window).contains(&"Site distant".to_owned()),
                "{what}"
            );
        }
    }
}

/// Le clavier garde sa ligne, même quand la liste se range, et elle reste en vue.
#[test]
fn le_clavier_garde_sa_ligne() {
    for size in SIZES {
        for is_over in [true, false] {
            let what = format!("{size:?} {is_over}");
            let mut hall = Hall::new(size, lines());
            hall.bench.go_to("Agence sud");
            let at = if is_over {
                hall.at("Étage type").center()
            } else {
                AWAY
            };
            hall.point(at);
            hall.upset();
            let on = |hall: &Hall| focused(&hall.bench.window).unwrap();
            assert!(on(&hall).starts_with("Agence sud"), "{what}");
            hall.point(AWAY);
            hall.relist(|lines| {
                lines.extend((0..40).map(|rank| {
                    let name = format!("Site {rank}");
                    recent(r"C:\Sites", &name, ago(0, 23, 1), None)
                }));
            });
            assert!(on(&hall).starts_with("Agence sud"), "{what}");
            let place = hall.at("Agence sud");
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, size.into());
            assert!(screen.contains_rect(place), "{what} {place:?}");
            hall.bench.key(Modifiers::NONE, Key::ArrowUp);
            assert!(on(&hall).starts_with("Cours réseau"), "{what}");
        }
    }
}

/// « Retirer de la liste » se voit tout de suite, même la souris sur la liste, et « Annuler » rend la ligne à la même place.
#[test]
fn ce_que_l_on_retire_part_tout_de_suite() {
    for size in SIZES {
        let mut hall = Hall::new(size, lines());
        let before = names(&hall.bench.window);
        hall.bench.go_to("Plan salle B");
        let at = hall.at("Étage type").center();
        hall.point(at);
        hall.bench.key(Modifiers::NONE, Key::Delete);
        hall.bench.window.run();
        assert_eq!(
            names(&hall.bench.window),
            [&before[..1], &before[2..]].concat(),
            "{size:?}"
        );
        assert!(!shows(&hall.bench.window, "N'est plus dans la liste"), "{size:?}");
        hall.bench.window.get_by_label("Annuler").click();
        hall.bench.window.run();
        assert_eq!(names(&hall.bench.window), before, "{size:?}");
    }
}

/// Un travail gardé, un fichier dans les récents. Les deux listes se montrent ensemble si elles arrivent vite ; sinon la première
/// n'attend pas plus de 150 ms, et l'autre ne pousse pas la ligne que l'on vise.
#[test]
fn les_deux_listes_arrivent_ensemble() {
    for size in SIZES {
        for lag in [Lag::Recents, Lag::Drafts] {
            for is_long in [false, true] {
                let what = format!("{size:?} {lag:?} {is_long}");
                let mut bench = Bench::with(builder(Theme::Light, size, 1.0), Sample::Empty);
                let path = bench.file("Siege.kyftopo", template(1));
                bench.open(&[&path]);
                bench.key(CONTROL, Key::W);
                bench.until("l'accueil", |window| window.state().is_home());
                bench.key(CONTROL, Key::N);
                bench.until("un schéma neuf", |window| !window.state().is_home());
                bench.start_from(template(0));
                bench.change();
                bench.until("le brouillon", |window| {
                    window.state().tabs().shown().unwrap().keeping().has_copy()
                });
                let title = bench.shown();
                bench.key(CONTROL, Key::W);
                bench.until("les lignes", |window| names(window).len() == 2);
                let is_here = |window: &Window| {
                    let tabs = window.state().tabs();
                    let lists = (tabs.recents().is_known(), tabs.knows_leftovers());
                    lists == (lag == Lag::Drafts, lag == Lag::Recents)
                };
                // Le vrai disque répond quand il veut : on lui laisse le temps, sans que l'heure de l'essai passe.
                let mut patience = Duration::from_millis(100);
                loop {
                    *bench.lags.lock().unwrap() = lag;
                    let app = bench.relaunch(Vec::new());
                    bench.window = mount(builder(Theme::Light, size, 1.0).with_max_steps(1), app);
                    std::thread::sleep(patience);
                    bench.window.step();
                    let has_one = is_here(&bench.window);
                    if has_one {
                        assert!(names(&bench.window).is_empty(), "{what}");
                        assert!(!shows(&bench.window, "Aucun schéma pour l'instant"), "{what}");
                    }
                    if has_one && !is_long {
                        *bench.lags.lock().unwrap() = Lag::None;
                        std::thread::sleep(patience);
                        bench.window.step();
                    }
                    let tabs = bench.window.state().tabs();
                    if has_one && (is_long || tabs.recents().is_known() && tabs.knows_leftovers()) {
                        break;
                    }
                    patience *= 2;
                    assert!(patience < Duration::from_secs(20), "{what}");
                }
                if is_long {
                    wait(&mut bench.window, 0.2);
                    let first = names(&bench.window);
                    assert_eq!(first.len(), 1, "{what}");
                    let place = row(&bench.window, &first[0]);
                    bench.window.event(Event::PointerMoved(place.center()));
                    bench.window.step();
                    *bench.lags.lock().unwrap() = Lag::None;
                    bench.until("l'autre liste", |window| names(window).len() == 2);
                    assert_eq!(names(&bench.window)[0], first[0], "{what}");
                    assert_eq!(row(&bench.window, &first[0]), place, "{what}");
                    bench.window.event(Event::PointerMoved(AWAY));
                    wait(&mut bench.window, 0.5);
                } else {
                    assert_eq!(names(&bench.window).len(), 2, "{what}");
                    let places = names(&bench.window);
                    wait(&mut bench.window, 0.5);
                    assert_eq!(names(&bench.window), places, "{what}");
                }

                assert_eq!(names(&bench.window), [title, "Siege".to_owned()], "{what}");
            }
        }
    }
}

/// Un fichier se retrouve depuis son onglet, ses versions restent, et sa ligne était sortie de la liste : recréée, elle est des plus
/// récentes, mais ne pousse pas celle que l'on vise.
#[test]
fn une_ligne_recreee_ne_pousse_pas_celle_que_l_on_vise() {
    for size in SIZES {
        let mut bench = Bench::with(builder(Theme::Light, size, 1.0), Sample::Empty);
        let all = ["Autre", "Copie", "Plan"];
        let paths = all.map(|name| bench.file(&format!("{name}.kyftopo"), template(1)));
        for path in &paths {
            bench.open(&[path]);
            bench.change();
            bench.key(CONTROL, Key::S);
            bench.until("enregistrer", |window| message(window).contains("est enregistré"));
            if path != &paths[2] {
                bench.key(CONTROL, Key::W);
            }
        }
        let [_, copy, lost] = &paths;
        bench.go_home();
        bench.until("les lignes", |window| names(window).len() == 3);
        bench.go_to("Plan");
        hold(&mut bench, Key::Delete, 0);
        assert_eq!(names(&bench.window), ["Copie", "Autre"]);
        // « Annuler » passé, elle est oubliée pour de bon.
        wait(&mut bench.window, 30.0);
        bench.key(CONTROL, Key::Tab);
        bench.until("son onglet", |window| {
            shown(window) == "Plan" && !window.state().is_home()
        });
        once_free(|| std::fs::copy(lost, copy));
        once_free(|| std::fs::remove_file(lost));
        bench.change();
        bench.key(CONTROL, Key::S);
        bench.until("introuvable", |window| {
            window.query_by_label("Chercher le fichier…").is_some()
        });
        bench.window.run();
        *bench.lags.lock().unwrap() = Lag::Recents;
        bench.plan(&[copy]);
        bench.window.get_by_label("Chercher le fichier…").click();
        bench.until("retrouver", |window| shown(window) == "Copie");
        bench.go_home();
        bench.window.run();
        assert_eq!(names(&bench.window), ["Copie", "Autre"], "{size:?}");
        let places = ["Copie", "Autre"].map(|name| row(&bench.window, name));
        bench.window.event(Event::PointerMoved(places[0].center()));
        bench.window.step();
        *bench.lags.lock().unwrap() = Lag::None;
        bench.until("sa ligne", |window| names(window).len() == 3);
        bench.window.run();
        assert_eq!(names(&bench.window), ["Copie", "Autre", "Plan"], "{size:?}");
        let after = ["Copie", "Autre"].map(|name| row(&bench.window, name));
        assert_eq!(after, places, "{size:?}");
        assert!(spoken(&bench.window, "Plan").contains("Fichier introuvable"));
        bench.window.event(Event::PointerMoved(AWAY));
        bench.window.run();
        // « Copie », ouverte au même instant, peut rester devant elle.
        assert_eq!(names(&bench.window)[2], "Autre", "{size:?}");
    }
}

/// Vingt lignes de plus que ce qui tient : la liste défile.
fn many() -> Vec<Line> {
    let mut all = lines();
    all.extend((0..60).map(|rank| {
        let name = format!("Site {rank:02}.");
        recent(r"C:\Sites", &name, ago(30 + rank, 9, 0), None)
    }));
    all
}

/// Celle qui est sous ce point.
fn under(window: &Window, at: egui::Pos2) -> Option<String> {
    let nodes = window.root().children_recursive();
    let rows = nodes.filter(|node| node.accesskit_node().role() == Role::ListBoxOption);
    let mut seen = rows.filter(|node| node.accesskit_node().raw_bounds().is_some());
    let label = seen
        .find(|node| node.rect().contains(at))?
        .accesskit_node()
        .label()?;
    Some(label.split(", ").next()?.to_owned())
}

/// Le schéma que kyfTopo dit ne pas pouvoir ouvrir. Un chemin de Windows y mène partout ailleurs : il n'a pas de racine.
fn refused(window: &Window) -> Option<String> {
    let mut nodes = window.root().children_recursive();
    let panel = nodes.find(|node| node.accesskit_node().role() == Role::AlertDialog)?;
    let title = panel.accesskit_node().label()?;
    let name = title.strip_suffix("\u{a0}» ne s'ouvre pas")?;
    Some(name.trim_start_matches("«\u{a0}").to_owned())
}

/// Vrai si un clic a ouvert cette ligne : son fichier inventé a été cherché en vain.
fn was_opened(window: &Window, name: &str) -> bool {
    let line = spoken(window, name);
    line.contains("introuvable")
        || line.contains("Ne répond pas")
        || refused(window).is_some_and(|refused| refused == name)
}

/// Le oui de la question a répondu. Ailleurs que sous Windows, kyfTopo n'efface rien, et le dit.
fn has_answered(window: &Window, paths: &[PathBuf]) -> bool {
    if cfg!(windows) {
        paths.iter().any(|path| !path.exists())
    } else {
        message(window).contains("n'a pas été supprimé")
    }
}

/// Les lignes dont le fichier a été cherché en vain : le clic les a ouvertes.
fn tried(bench: &mut Bench) -> Vec<String> {
    for _ in 0..40 {
        std::thread::sleep(Duration::from_millis(2));
        bench.window.step();
    }
    let nodes = bench.window.root().children_recursive();
    let rows = nodes.filter(|node| node.accesskit_node().role() == Role::ListBoxOption);
    let labels = rows.filter_map(|node| node.accesskit_node().label());
    let lost = labels.filter(|label| label.contains("introuvable"));
    lost.map(|label| label.split(", ").next().unwrap().to_owned())
        .chain(refused(&bench.window))
        .collect()
}

fn leaves(name: &str) -> impl FnOnce(&mut Vec<Line>) + '_ {
    move |lines| lines.retain(|(line, _)| line.name() != name)
}

impl Bench {
    /// Un clic en deux images, là où est déjà la souris.
    fn press_at(&mut self, at: egui::Pos2) {
        for pressed in [true, false] {
            self.window.event(Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            });
            self.window.step();
        }
    }
}

/// Le clavier est sur une ligne sortie de l'écran, et la souris en vise une autre : ce qui arrive ou part ne fait pas défiler la liste. Une
/// touche, elle, y ramène.
#[test]
fn la_liste_ne_defile_pas_sous_la_souris() {
    for size in SIZES {
        for is_leaving in [false, true] {
            let what = format!("{size:?} {is_leaving}");
            let mut hall = Hall::new(size, many());
            hall.bench.go_to("Plan salle B");
            let at = hall.at("Étage type").center();
            hall.point(at);
            hall.bench.window.event(Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, -900.0),
                source: egui::MouseWheelSource::Unknown,
                phase: egui::TouchPhase::Move,
                modifiers: Modifiers::NONE,
            });
            hall.bench.window.run();
            let aim = under(&hall.bench.window, at).unwrap();
            assert!(aim.starts_with("Site "), "{what} {aim}");
            let before = hall.at(&aim);
            if is_leaving {
                hall.relist(leaves("Plan salle B"));
            } else {
                hall.relist(|lines| lines.push(recent(r"C:\Neuf", "Neuf", ago(0, 23, 0), None)));
            }
            assert_eq!(hall.at(&aim), before, "{what}");
            hall.bench.key(Modifiers::NONE, Key::ArrowDown);
            hall.bench.window.run();
            let on = focused(&hall.bench.window).unwrap();
            assert!(on.starts_with("Étage type"), "{what} {on}");
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, size.into());
            assert!(screen.contains_rect(hall.at("Étage type")), "{what}");
        }
    }
}

/// La ligne du clavier part d'elle-même : sa place reste, inerte, et ni Suppr, ni Entrée, ni le menu ne touchent la voisine. Une flèche va à
/// celle d'après, ou d'avant.
#[test]
fn le_clavier_reste_sur_la_place_d_une_ligne_partie() {
    for size in SIZES {
        for (is_over, is_same) in [(false, false), (true, false), (false, true)] {
            for (modifiers, key) in [
                (Modifiers::NONE, Key::Delete),
                (Modifiers::NONE, Key::Enter),
                (Modifiers::NONE, Key::Space),
                (Modifiers::SHIFT, Key::F10),
            ] {
                let what = format!("{size:?} {is_over} {is_same} {key:?}");
                let mut hall = Hall::new(size, lines());
                hall.point(AWAY);
                hall.bench.go_to("Plan salle B");
                if is_over {
                    let at = hall.at("Atelier").center();
                    hall.point(at);
                }
                if is_same {
                    leaves("Plan salle B")(&mut hall.lines.lock().unwrap());
                    hall.is_fresh.store(true, Ordering::Relaxed);
                } else {
                    hall.relist(leaves("Plan salle B"));
                }
                let left = ["Réseau du siège", "Étage type", "Atelier"];
                for _ in 0..2 {
                    hall.bench.key(modifiers, key);
                    assert_eq!(names(&hall.bench.window)[..3], left, "{what}");
                    assert!(menu(&hall.bench).is_empty(), "{what}");
                }
                assert_eq!(tried(&mut hall.bench), ["Ancien réseau"], "{what}");
                let on = focused(&hall.bench.window);
                assert_eq!(
                    on.as_deref(),
                    Some("Plan salle B, N'est plus dans la liste"),
                    "{what}"
                );
                let (arrow, next) = match key {
                    Key::Delete | Key::Space => (Key::ArrowDown, "Étage type"),
                    _ => (Key::ArrowUp, "Réseau du siège"),
                };
                hall.bench.key(Modifiers::NONE, arrow);
                assert!(focused(&hall.bench.window).unwrap().starts_with(next), "{what}");
                // La place s'en va avec le clavier, si la souris n'est pas là.
                hall.bench.window.run();
                assert_eq!(
                    shows(&hall.bench.window, "N'est plus dans la liste"),
                    is_over,
                    "{what}"
                );
            }
        }
    }
}

/// La souris est sur l'aperçu, et sa ligne part : il reste le sien, et rien n'y répond. Un appui commencé avant n'y fait rien non plus.
#[test]
fn l_apercu_reste_celui_de_sa_ligne() {
    for size in SIZES {
        for is_pressed in [false, true] {
            for button in ["Retirer de la liste", "Chercher le fichier…", "Aperçu de"] {
                let what = format!("{size:?} {is_pressed} {button}");
                let mut all = many();
                for (line, _) in &mut all {
                    if ["Plan salle B", "Étage type"].contains(&&*line.name()) {
                        line.whereabouts = Whereabouts::Missing(false);
                    }
                }
                let mut hall = Hall::new(size, all);
                hall.bench.go_to("Étage type");
                hall.point(AWAY);
                hall.bench.rest_on("Plan salle B", 0.8);
                assert_eq!(
                    peeked(&hall.bench.window).as_deref(),
                    Some("Plan salle B"),
                    "{what}"
                );
                let at = hall.bench.window.get_by_label_contains(button).rect().center();
                hall.point(at);
                hall.bench.window.run();
                if is_pressed {
                    hall.press(at, true);
                }
                hall.relist(leaves("Plan salle B"));
                assert_eq!(
                    peeked(&hall.bench.window).as_deref(),
                    Some("Plan salle B"),
                    "{what}"
                );
                if !is_pressed {
                    hall.press(at, true);
                }
                hall.press(at, false);
                hall.bench.window.run();
                assert!(hall.bench.planned.wanted.lock().unwrap().is_empty(), "{what}");
                assert!(hall.bench.window.state().is_home(), "{what}");
                assert_eq!(message(&hall.bench.window), "", "{what}");
                assert!(
                    names(&hall.bench.window).contains(&"Étage type".to_owned()),
                    "{what}"
                );
                assert_eq!(tried(&mut hall.bench), ["Étage type", "Ancien réseau"], "{what}");
                hall.point(AWAY);
                wait(&mut hall.bench.window, 0.6);
                assert_ne!(
                    peeked(&hall.bench.window).as_deref(),
                    Some("Plan salle B"),
                    "{what}"
                );
            }
        }
    }
}

/// Le seul onglet part avec son fichier : sa rangée disparaît, mais rien ne monte tant que la souris vise une ligne.
#[test]
fn la_rangee_des_onglets_part_sans_que_rien_ne_monte() {
    for size in SIZES {
        let bench = Bench::with(builder(Theme::Light, size, 1.0), Sample::Empty);
        let (mut bench, paths) = removing::listed_in(bench, &["Un", "Deux", "Trois", "Quatre"]);
        bench.open(&[&paths[0]]);
        bench.go_home();
        bench.until("les lignes", |window| names(window).len() == 4);
        bench.window.run();
        let before = row(&bench.window, "Trois");
        bench.window.event(Event::PointerMoved(before.center()));
        bench.window.step();
        bench.choose("Un", "Mettre à la Corbeille");
        bench.until("parti", |window| {
            window.state().tabs().all().is_empty() && names(window).len() == 3
        });
        bench.window.run();
        assert_eq!(row(&bench.window, "Trois"), before, "{size:?}");
        bench.window.event(Event::PointerMoved(AWAY));
        bench.window.run();
        assert!(row(&bench.window, "Trois").top() < before.top(), "{size:?}");
    }
}

/// Un double clic sur le menu, sur l'aperçu ou sur la question : le second ne tombe pas sur ce qu'ils cachaient. Plus tard, un clic au même
/// endroit compte.
#[test]
fn un_double_clic_ne_traverse_pas() {
    for size in SIZES {
        for item in ["Retirer de la liste", "Copier le chemin", "Épingler en haut"] {
            let what = format!("{size:?} {item}");
            let mut hall = Hall::new(size, many());
            hall.bench.go_to("Étage type");
            let at = hall.at("Étage type").center();
            hall.point(at);
            hall.bench.key(Modifiers::SHIFT, Key::F10);
            hall.bench.window.run();
            let to = hall.bench.window.get_by_label(item).rect().center();
            hall.point(to);
            for _ in 0..2 {
                hall.bench.press_at(to);
                for _ in 0..4 {
                    hall.bench.window.step();
                }
            }
            assert!(menu(&hall.bench).is_empty(), "{what}");
            assert_eq!(tried(&mut hall.bench), ["Ancien réseau"], "{what}");
            // Le second clic n'a rien commencé non plus.
            wait(&mut hall.bench.window, 0.6);
            let aim = under(&hall.bench.window, to).unwrap();
            hall.bench.press_at(to);
            hall.bench
                .until("la ligne visée", |window| was_opened(window, &aim));
        }
        let bench = Bench::with(builder(Theme::Light, size, 1.0), Sample::Empty);
        let all = ["A1", "A2", "A3", "A4", "A9"];
        let (mut bench, paths) = removing::listed_in(bench, &all);
        bench.choose("A9", "Supprimer pour de bon…");
        bench.until("la question", |window| {
            let mut nodes = window.root().children_recursive();
            nodes.any(|node| node.accesskit_node().role() == Role::AlertDialog)
        });
        bench.window.run();
        let to = bench.window.get_by_label("Supprimer pour de bon").rect().center();
        bench.reads();
        bench.window.event(Event::PointerMoved(to));
        bench.window.step();
        for _ in 0..2 {
            bench.press_at(to);
            for _ in 0..4 {
                bench.window.step();
            }
        }
        bench.until("le oui", |window| has_answered(window, &paths[4..]));
        tried(&mut bench);
        assert!(bench.window.state().is_home(), "{size:?}");
    }
}

/// « Retirer de la liste » sous l'aperçu, en double clic : la suivante a le même bouton au même endroit, et reste.
#[test]
fn un_double_clic_sur_l_apercu_ne_retire_qu_une_ligne() {
    for size in SIZES {
        let mut all = lines();
        for (line, _) in &mut all {
            line.whereabouts = Whereabouts::Missing(false);
        }
        let mut hall = Hall::new(size, all);
        hall.bench.rest_on("Plan salle B", 0.8);
        let button = hall
            .bench
            .window
            .get_by_role_and_label(Role::Button, "Retirer de la liste");
        let to = button.rect().center();
        hall.point(to);
        let before = names(&hall.bench.window).len();
        for _ in 0..2 {
            hall.bench.press_at(to);
            hall.bench.window.step();
        }
        hall.bench.window.run();
        let left = names(&hall.bench.window);
        assert_eq!(left.len(), before - 1, "{size:?} {left:?}");
        assert!(!left.contains(&"Plan salle B".to_owned()), "{size:?}");
        assert!(hall.bench.window.state().is_home(), "{size:?}");
    }
}

/// La liste est défilée jusqu'en bas, au-dessus d'un message. Il s'en va : elle ne redescend pas sous la souris.
#[test]
fn le_message_part_sans_que_la_liste_descende() {
    for size in SIZES {
        let mut hall = Hall::new(size, many());
        hall.bench.go_to("Étage type");
        hall.bench.key(Modifiers::NONE, Key::Delete);
        hall.bench.window.run();
        assert!(message(&hall.bench.window).contains("retiré"), "{size:?}");
        let at = pos2(hall.at("Atelier").center().x, size[1] * 0.4);
        hall.point(at);
        hall.bench.window.event(Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, -9000.0),
            source: egui::MouseWheelSource::Unknown,
            phase: egui::TouchPhase::Move,
            modifiers: Modifiers::NONE,
        });
        hall.bench.window.run();
        let aim = under(&hall.bench.window, at).unwrap();
        let before = hall.at(&aim);
        wait(&mut hall.bench.window, 12.0);
        assert_eq!(message(&hall.bench.window), "", "{size:?}");
        assert_eq!(hall.at(&aim), before, "{size:?} {aim}");
    }
}

/// La liste devient trop longue pour la fenêtre : le bouton d'une ligne ne se décale pas.
#[test]
fn la_barre_de_defilement_a_toujours_sa_place() {
    for size in SIZES {
        let mut hall = Hall::new(size, lines()[..3].to_vec());
        let name = format!("Autres actions sur «\u{a0}{}", names(&hall.bench.window)[1]);
        let dots = |hall: &Hall| hall.bench.window.get_by_label_contains(&name).rect();
        let before = dots(&hall);
        hall.point(before.center());
        hall.relist(|lines| *lines = many());
        assert_eq!(dots(&hall), before, "{size:?}");
    }
}

/// La liste retenue sous la souris : « Plan salle B » est partie, « Atelier » a perdu son fichier, « Neuf » attend en bas.
#[cfg(windows)]
#[test]
#[ignore = "ne contrôle rien : à lancer avec --ignored pour regarder les images"]
fn ecrire_la_liste_retenue() {
    let folder = std::env::var_os("KYFTOPO_CAPTURES").map(PathBuf::from).unwrap();
    let turn = crate::images::TURN.lock();
    let _turn = turn.unwrap_or_else(std::sync::PoisonError::into_inner);
    std::fs::create_dir_all(&folder).unwrap();
    for size in SIZES {
        for (look, theme, high) in [
            ("clair", Theme::Light, false),
            ("fonce", Theme::Dark, false),
            ("contraste", Theme::Dark, true),
        ] {
            for what in ["clavier", "apercu"] {
                let mut all = lines();
                for (line, _) in all.iter_mut().filter(|(line, _)| line.name() == "Plan salle B") {
                    line.whereabouts = Whereabouts::Missing(false);
                }
                let mut hall = Hall::with(builder(theme, size, 1.0).wgpu(), all);
                theme::set_contrast(&hall.bench.window.ctx, high);
                if what == "clavier" {
                    hall.bench.go_to("Plan salle B");
                } else {
                    hall.bench.rest_on("Plan salle B", 0.8);
                    let button = "Retirer de la liste";
                    let at = hall.bench.window.get_by_label(button).rect().center();
                    hall.point(at);
                }
                hall.relist(leaves("Plan salle B"));
                let file = format!("retenue-{what}-{}-{look}.png", size[0]);
                hall.bench
                    .window
                    .render()
                    .unwrap()
                    .save(folder.join(file))
                    .unwrap();
            }
            for has_menu in [false, true] {
                let mut hall = Hall::with(builder(theme, size, 1.0).wgpu(), lines());
                theme::set_contrast(&hall.bench.window.ctx, high);
                let at = hall.at("Étage type").center();
                hall.point(at);
                if has_menu {
                    hall.bench.go_to("Plan salle B");
                    hall.bench.key(Modifiers::SHIFT, Key::F10);
                }
                hall.upset();
                let what = if has_menu { "menu" } else { "liste" };
                let file = format!("retenue-{what}-{}-{look}.png", size[0]);
                hall.bench
                    .window
                    .render()
                    .unwrap()
                    .save(folder.join(file))
                    .unwrap();
            }
        }
    }
}

fn asks(window: &Window) -> bool {
    let mut nodes = window.root().children_recursive();
    nodes.any(|node| node.accesskit_node().role() == Role::AlertDialog)
}

impl Bench {
    /// Un clic, à l'image qui vient tant de secondes après l'autre.
    fn press_after(&mut self, seconds: f64, at: egui::Pos2) {
        let now = self.window.ctx.input(|input| input.time);
        self.window.input_mut().time = Some(now + seconds);
        self.press_at(at);
    }

    /// Un clic droit, puis le menu de la ligne qui est là.
    fn menu_at(&mut self, at: egui::Pos2) {
        self.window.event(Event::PointerMoved(at));
        for pressed in [true, false] {
            self.window.event(Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Secondary,
                pressed,
                modifiers: Modifiers::NONE,
            });
            self.window.step();
        }
        self.window.run();
    }

    fn close_menu(&mut self) {
        self.key(Modifiers::NONE, Key::Escape);
        self.window.event(Event::PointerMoved(AWAY));
        self.window.run();
    }
}

const FOR_GOOD: &str = "Supprimer pour de bon";

/// Douze fichiers, et les places du clic droit dont le menu pose « Supprimer pour de bon… » sur le oui de la question.
struct Trap {
    bench: Bench,
    paths: Vec<PathBuf>,
    yes: egui::Rect,
    /// D'où ouvrir le menu, et où cliquer.
    places: Vec<(egui::Pos2, egui::Pos2)>,
}

impl Trap {
    fn new(size: [f32; 2]) -> Self {
        let item = format!("{FOR_GOOD}…");
        let bench = Bench::with(builder(Theme::Light, size, 1.0), Sample::Empty);
        let all: Vec<String> = (10..22).map(|rank| format!("A{rank}")).collect();
        let all: Vec<&str> = all.iter().map(String::as_str).collect();
        let (mut bench, paths) = removing::listed_in(bench, &all);
        bench.choose("A15", &item);
        bench.until("la question", asks);
        bench.window.run();
        let yes = bench.window.get_by_label(FOR_GOOD).rect();
        bench.key(Modifiers::NONE, Key::Escape);
        bench.window.run();
        let mut places = Vec::new();
        let left = row(&bench.window, &names(&bench.window)[0]).left() + 10.0;
        for step in 0..(size[1] / 8.0) as usize {
            for x in [yes.left() - 60.0, yes.left() - 20.0, yes.center().x] {
                let from = pos2(x.max(left), step as f32 * 8.0 + 4.0);
                if under(&bench.window, from).is_none() {
                    continue;
                }
                bench.menu_at(from);
                let place = bench.window.query_by_label(&item).map(|node| node.rect());
                let both = place.map(|place| place.intersect(yes));
                bench.close_menu();
                if let Some(both) = both.filter(|both| both.width() > 10.0 && both.height() > 2.0) {
                    places.push((from, both.center()));
                }
            }
        }
        Self {
            bench,
            paths,
            yes,
            places,
        }
    }

    /// Ouvre le menu de là, et vise sa ligne. Faux si la liste a défilé depuis : elle n'y est plus.
    fn aims(&mut self, (from, at): (egui::Pos2, egui::Pos2)) -> bool {
        let bench = &mut self.bench;
        wait(&mut bench.window, 0.7);
        bench.menu_at(from);
        let item = format!("{FOR_GOOD}…");
        let place = bench.window.query_by_label(&item).map(|node| node.rect());
        if place.is_none_or(|place| !place.shrink(1.0).contains(at)) {
            bench.close_menu();
            return false;
        }
        bench.window.event(Event::PointerMoved(at));
        bench.window.step();
        true
    }

    /// Demande d'effacer, puis va là sur la liste. La question ne vient qu'après une seconde et demie.
    fn asks_late(&mut self, at: egui::Pos2) {
        let bench = &mut self.bench;
        bench.held.store(true, Ordering::Relaxed);
        bench.choose("A15", &format!("{FOR_GOOD}…"));
        wait(&mut bench.window, 1.5);
        bench.window.event(Event::PointerMoved(at));
        bench.window.step();
        assert!(!asks(&bench.window));
        bench.held.store(false, Ordering::Relaxed);
        bench.until("la question", asks);
    }

    /// La question est toujours là, et tous les fichiers. Puis on y renonce.
    #[track_caller]
    fn holds(&mut self, what: &str) {
        self.bench.window.run();
        assert!(asks(&self.bench.window), "{what}");
        assert!(self.paths.iter().all(|path| path.exists()), "{what}");
        self.bench.key(Modifiers::NONE, Key::Escape);
        self.bench.window.run();
        assert!(!asks(&self.bench.window), "{what}");
    }
}

/// Double clic sur « Supprimer pour de bon… » du menu, partout où le oui de la question se pose dessous : le second clic n'y répond pas. Une
/// demi-seconde après, un clic répond.
#[test]
fn un_double_clic_du_menu_n_efface_rien() {
    let item = format!("{FOR_GOOD}…");
    let mut hits = 0;
    for size in SIZES {
        let mut trap = Trap::new(size);
        let few = trap.places.len().div_ceil(6).max(1);
        let tried: Vec<_> = trap.places.iter().copied().step_by(few).collect();
        let mut last = None;
        for (from, at) in tried {
            for wait_more in [1, 8] {
                if !trap.aims((from, at)) {
                    continue;
                }
                last = Some(at);
                let bench = &mut trap.bench;
                bench.press_at(at);
                bench.until("la question", asks);
                for _ in 0..wait_more {
                    bench.window.step();
                }
                bench.press_at(at);
                trap.holds(&format!("{size:?} {from:?} {at:?}"));
            }
        }
        hits += usize::from(last.is_some());
        if let Some(at) = last {
            // Voulu, il répond.
            let Trap { bench, paths, .. } = &mut trap;
            bench.choose("A15", &item);
            bench.until("la question", asks);
            wait(&mut bench.window, 0.6);
            bench.press_at(at);
            bench.until("le oui", |window| has_answered(window, paths));
        }
    }
    assert!(hits > 0, "aucune place essayée");
}

/// La question tarde, ou l'image d'après elle : le second clic, qui tombe quand personne n'a pu la lire, n'y répond pas. Un clic voulu répond
/// du premier coup, même si aucune image ne s'est dessinée entre-temps.
#[test]
fn une_question_tardive_ne_prend_pas_le_second_clic() {
    for size in &SIZES[..2] {
        let mut trap = Trap::new(*size);
        let places = trap.places.clone();
        // Tant de secondes avant qu'elle arrive, tant d'images après elle, et l'écart entre les deux clics.
        let late = [
            (0.55, 2, 0.0),
            (0.9, 6, 0.0),
            (1.6, 12, 0.0),
            (0.0, 2, 15.0),
            (0.9, 6, 15.0),
        ];
        for (late, images, aside) in late {
            let what = format!("{size:?} {late} {images} {aside}");
            let found = places.iter().find(|place| trap.aims(**place));
            let at = found.expect(&what).1;
            let bench = &mut trap.bench;
            bench.held.store(true, Ordering::Relaxed);
            bench.press_at(at);
            wait(&mut bench.window, late);
            assert!(!asks(&bench.window), "{what}");
            bench.held.store(false, Ordering::Relaxed);
            bench.until("la question", asks);
            for _ in 0..images {
                bench.window.step();
            }
            let to = [aside, -aside].map(|aside| at + egui::vec2(aside, 0.0));
            let to = to.into_iter().find(|to| trap.yes.contains(*to));
            trap.bench.press_at(to.expect(&what));
            trap.holds(&what);
        }
        // L'image d'après vient 0,8 s plus tard, avec le second clic.
        let found = places.iter().find(|place| trap.aims(**place));
        let at = found.unwrap().1;
        trap.bench.press_at(at);
        trap.bench.until("la question", asks);
        trap.bench.press_after(0.8, at);
        trap.holds(&format!("{size:?} image lente"));
        // Voulu : elle a eu ses deux images, puis plus rien ne s'est dessiné.
        let found = places.iter().find(|place| trap.aims(**place));
        let at = found.unwrap().1;
        trap.bench.press_at(at);
        trap.bench.until("la question", asks);
        assert!(trap.bench.window.ctx.has_requested_repaint(), "{size:?}");
        trap.bench.window.step();
        trap.bench.press_after(0.55, at);
        let paths = &trap.paths;
        trap.bench.until("le oui", |window| has_answered(window, paths));
    }
}

/// Un clic fait ailleurs, sur la liste, quand le oui vient se poser dessous : personne n'a pu lire la question, il n'y répond pas. Un clic
/// voulu, si.
#[test]
fn un_clic_fait_ailleurs_ne_repond_pas_a_une_question() {
    for size in &SIZES[..2] {
        let mut trap = Trap::new(*size);
        let yes = trap.yes.center();
        for images in [0, 1, 6, 12, 24] {
            wait(&mut trap.bench.window, 0.7);
            // Par le menu, au clavier : aucun appui près du oui.
            trap.asks_late(yes);
            for _ in 0..images {
                trap.bench.window.step();
            }
            trap.bench.press_at(yes);
            trap.holds(&format!("{size:?} {images}"));
        }
        trap.asks_late(yes);
        trap.bench.window.step();
        trap.bench.press_after(0.6, yes);
        let paths = &trap.paths;
        trap.bench.until("le oui", |window| has_answered(window, paths));
    }
}

/// Chaque question dont une réponse fait perdre quelque chose, ou l'expose : un clic sur ce bouton, dès qu'elle arrive, ne fait rien.
/// Une fois lue, il répond.
#[test]
fn une_question_qui_fait_perdre_ne_repond_pas_trop_tot() {
    for (size, button) in [SIZES[0], SIZES[1]].into_iter().flat_map(|size| {
        [
            "Fermer sans garder",
            "Remplacer",
            "Garder la mienne. Elle remplace celle du disque",
            "Prendre celle du disque. Elle remplace la vôtre dans cette fenêtre",
            "Effacer le fichier",
            "Écarter",
            "Enregistrer sans protection",
        ]
        .map(|button| (size, button))
    }) {
        let what = format!("{size:?} {button}");
        let build = move || builder(Theme::Light, size, 1.0);
        let mut bench = Bench::with(build(), Sample::Empty);
        bench.remake = Box::new(build);
        let path = bench.file("Un.kyftopo", template(0));
        match button {
            "Fermer sans garder" => {
                bench.open(&[&path]);
                bench.cut.store(true, Ordering::Relaxed);
                bench.change();
                close(&mut bench.window);
            }
            "Remplacer" => {
                bench.start_from(template(1));
                bench.plan(&[&bench.folder.at("Un")]);
                bench.key(SHIFTED, Key::S);
            }
            "Effacer le fichier" => {
                bench = removing::listed_in(bench, &["Un"]).0;
                bench.lacks_bin.store(true, Ordering::Relaxed);
                bench.choose("Un", "Mettre à la Corbeille");
            }
            "Enregistrer sans protection" => {
                bench.open(&[&path]);
                bench.bare.store(true, Ordering::Relaxed);
                bench.plan(&[&bench.folder.at("Copie.kyftopo")]);
                bench.key(SHIFTED, Key::S);
            }
            "Écarter" => {
                bench.stopped(std::slice::from_ref(&path));
            }
            _ => {
                let other = bench.file("Autre.kyftopo", template(1));
                bench.open(&[&path]);
                once_free(|| std::fs::copy(&other, &path));
                bench.change();
                bench.key(CONTROL, Key::S);
            }
        }
        bench.until(button, |window| window.query_by_label(button).is_some());
        // egui la place à sa deuxième image.
        bench.window.step();
        let at = bench.window.get_by_label(button).rect().center();
        bench.press_at(at);
        bench.window.run_steps(10);
        assert!(asks(&bench.window), "{what}");
        bench.reads();
        let at = bench.window.get_by_label(button).rect().center();
        bench.press_at(at);
        bench.window.run_steps(10);
        assert!(!asks(&bench.window), "{what}");
    }
}

/// Un refus en remplace un autre, avec le même bouton au même endroit : un double clic n'en lit qu'un.
#[test]
fn un_double_clic_ne_lit_qu_un_refus() {
    for size in SIZES {
        let bench = Bench::with(builder(Theme::Light, size, 1.0), Sample::Empty);
        let (mut bench, _) = removing::listed_in(bench, &["Bon"]);
        let bad = ["Abime.kyftopo", "Autre.kyftopo"].map(|name| bench.folder.at(name));
        for path in &bad {
            std::fs::write(path, b"rien d'un schema").unwrap();
            bench.window.state_mut().launch(vec![path.clone()]);
        }
        // Les deux : lu après le premier clic, le second refus ne serait pas encore là.
        bench.until("les deux refus", |window| {
            asks(window) && window.state().tabs().is_opening() == 0
        });
        bench.window.run();
        let at = bench.window.get_by_label("Fermer").rect().center();
        wait(&mut bench.window, 0.7);
        bench.press_at(at);
        bench.window.step();
        bench.press_at(at);
        bench.window.run();
        assert!(asks(&bench.window), "{size:?}");
        wait(&mut bench.window, 0.6);
        let at = bench.window.get_by_label("Fermer").rect().center();
        bench.press_at(at);
        bench.window.run();
        assert!(!asks(&bench.window), "{size:?}");
    }
}

/// Entrée ou Espace choisit « Supprimer pour de bon… » et reste enfoncée : la répétition ne répond pas à la question. Relâchée puis
/// enfoncée de nouveau, elle répond.
#[test]
fn une_touche_restee_enfoncee_ne_repond_pas() {
    for size in SIZES {
        for key in [Key::Enter, Key::Space] {
            let bench = Bench::with(builder(Theme::Light, size, 1.0), Sample::Empty);
            let (mut bench, paths) = removing::listed_in(bench, &["A1", "A2", "A3"]);
            bench.go_to("A2");
            bench.key(Modifiers::SHIFT, Key::F10);
            bench.window.run();
            let item = format!("{FOR_GOOD}…");
            while focused(&bench.window).as_deref() != Some(&*item) {
                bench.key(Modifiers::NONE, Key::ArrowDown);
            }
            let pushed = |pressed| Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: Modifiers::NONE,
            };
            let hold = |bench: &mut Bench, images: usize| {
                for _ in 0..images {
                    bench.window.event(pushed(true));
                    bench.window.step();
                    std::thread::sleep(Duration::from_millis(1));
                }
            };
            // Le disque tarde : la ligne qui reprend le clavier ne s'ouvre pas.
            bench.held.store(true, Ordering::Relaxed);
            hold(&mut bench, 60);
            bench.held.store(false, Ordering::Relaxed);
            let start = Instant::now();
            while !asks(&bench.window) {
                assert!(start.elapsed() < Duration::from_secs(30), "{size:?} {key:?}");
                hold(&mut bench, 1);
            }
            hold(&mut bench, 200);
            assert!(asks(&bench.window), "{size:?} {key:?}");
            assert!(
                bench.window.state().is_home() && bench.names().is_empty(),
                "{size:?} {key:?}"
            );
            assert!(paths.iter().all(|path| path.exists()), "{size:?} {key:?}");
            bench.window.event(pushed(false));
            bench.window.event(pushed(true));
            bench.window.event(pushed(false));
            bench.window.run();
            assert!(!asks(&bench.window), "{size:?} {key:?}");
        }
    }
}

/// Une flèche et une autre touche dans la même image : la seconde vise la ligne d'arrivée, même en partant de la place d'une ligne partie.
#[test]
fn une_fleche_puis_une_touche_visent_l_arrivee() {
    for size in SIZES {
        let keys = [
            (Key::Delete, Modifiers::NONE),
            (Key::F10, Modifiers::SHIFT),
            (Key::Menu, Modifiers::NONE),
        ];
        for (key, modifiers) in keys {
            for is_gone in [false, true] {
                let what = format!("{size:?} {key:?} {is_gone}");
                let mut hall = Hall::new(size, lines());
                hall.point(AWAY);
                hall.bench.go_to("Plan salle B");
                if is_gone {
                    hall.relist(leaves("Plan salle B"));
                }
                let before = names(&hall.bench.window);
                let strokes = [(Key::ArrowDown, Modifiers::NONE), (key, modifiers)];
                let events = strokes.into_iter().flat_map(|(key, modifiers)| {
                    [true, false].map(|pressed| Event::Key {
                        key,
                        physical_key: None,
                        pressed,
                        repeat: false,
                        modifiers,
                    })
                });
                hall.bench.window.input_mut().events.extend(events);
                hall.bench.window.run();
                if key == Key::Delete {
                    let after = names(&hall.bench.window);
                    let lost: Vec<_> = before.iter().filter(|name| !after.contains(name)).collect();
                    assert_eq!(lost, ["Étage type"], "{what}");
                } else {
                    let mut nodes = hall.bench.window.root().children_recursive();
                    let menu = nodes.find(|node| node.accesskit_node().role() == Role::Menu);
                    let name = menu.and_then(|menu| menu.accesskit_node().label());
                    assert!(name.is_some_and(|name| name.contains("Étage type")), "{what}");
                }
            }
        }
    }
}
