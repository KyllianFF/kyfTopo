//! Tant que l'on peut viser une ligne de l'accueil, aucune ne change de place.

use super::*;

const SIZES: [[f32; 2]; 3] = [[470.0, 540.0], [1280.0, 800.0], [3440.0, 1440.0]];

/// Hors de la liste.
const AWAY: egui::Pos2 = pos2(3.0, 3.0);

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
    for size in SIZES {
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
        let line = |window: &Window| spoken(window, "Étage type");
        hall.bench.until("la bonne ligne", |window| {
            line(window).contains("introuvable") || line(window).contains("Ne répond pas")
        });
        assert_eq!(hall.at("Étage type"), places[2], "{size:?}");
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
        bench.window.get_by_label("Accueil").click();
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
        bench.window.get_by_label("Accueil").click();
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
