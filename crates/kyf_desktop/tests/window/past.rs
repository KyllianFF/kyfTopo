//! Les versions précédentes : les regarder, y revenir, en ouvrir une à côté. Avec le vrai disque, sauf quand l'essai retient une réponse.

use super::*;

/// La hauteur des onglets : l'écran des versions commence dessous, le plan passe aussi derrière.
const STRIP: f64 = 36.0;

const BACK: &str = "Revenir à cette version";

/// Tant de secondes plus tard.
fn later(bench: &mut Bench, seconds: f64) {
    let now = bench.window.ctx.input(|input| input.time);
    bench.window.input_mut().time = Some(now + seconds);
    bench.window.step();
    bench.window.input_mut().time = None;
}

fn save(bench: &mut Bench) {
    bench.key(CONTROL, Key::S);
    bench.until("enregistrer", |window| state(window) == State::Saved);
}

/// Où se voit le premier équipement, dans la fenêtre.
fn seen_at(bench: &Bench, top: f64) -> (f64, f64) {
    let session = bench.window.state().session();
    let position = session.document().devices()[0].position;
    let at = session
        .view()
        .to_screen(kyf_scene::Point::new(position.x, position.y));
    (at.x, at.y + top)
}

fn is_near(one: (f64, f64), other: (f64, f64)) -> bool {
    (one.0 - other.0).abs() < 0.01 && (one.1 - other.1).abs() < 0.01
}

fn history(window: &Window) -> Option<&kyf_app::tabs::History> {
    window.state().tabs().history()
}

/// Vrai si ce bouton est grisé.
fn is_grey(window: &Window, name: &str) -> bool {
    window.get_by_label(name).accesskit_node().is_disabled()
}

/// Ouvre l'écran par le menu, et attend toutes ses lignes, comptées.
fn open_history(bench: &mut Bench, count: usize) {
    bench.window.get_by_label("Autres commandes").click();
    bench.window.run();
    bench.window.get_by_label("Versions précédentes…").click();
    bench.until("les versions", |window| {
        history(window).is_some_and(|history| {
            let lines = history.lines();
            history.is_known() && lines.len() == count && lines.iter().all(|line| line.devices.is_some())
        })
    });
    bench.window.run();
}

/// Descend jusqu'à la version de ce rang, qui s'ouvre. 0 : la plus récente.
fn look(bench: &mut Bench, rank: usize) {
    bench.key(Modifiers::NONE, Key::Home);
    for _ in 0..=rank {
        bench.key(Modifiers::NONE, Key::ArrowDown);
    }
    bench.until("la version", |window| {
        history(window).is_some_and(|history| history.chosen().is_some() && !history.is_opening())
    });
    bench.window.run();
}

/// Un schéma à deux versions : son ouverture, et l'état après dix minutes de travail. Rend son fichier, son premier état et le dernier.
fn worked(bench: &mut Bench) -> (PathBuf, Document, Document) {
    let first = Sample::Siege.document();
    let path = bench.file("Siege.kyftopo", first.clone());
    bench.open(&[&path]);
    bench.change();
    save(bench);
    later(bench, 601.0);
    bench.change();
    save(bench);
    let last = document(bench);
    assert_eq!(read(&path), last);
    (path, first, last)
}

/// Tout le trajet : enregistrer, travailler dix minutes, enregistrer, regarder, revenir, annuler, rétablir.
#[test]
fn du_travail_a_l_ancienne_version_et_retour() {
    let mut bench = Bench::new();
    let (path, first, last) = worked(&mut bench);
    bench.window.state_mut().session_mut().pan_by(35.0, -20.0);
    open_history(&mut bench, 2);
    assert!(shows(&bench.window, "À l'ouverture"));
    // Sur « Maintenant », c'est encore le schéma : il peut s'enregistrer ailleurs.
    let asked = bench.planned.wanted.lock().unwrap().len();
    bench.key(SHIFTED, Key::S);
    assert_eq!(bench.planned.wanted.lock().unwrap().len(), asked + 1);
    look(&mut bench, 1);
    assert_eq!(document(&bench), first);
    assert!(shows(&bench.window, "Vous regardez, rien n'est changé."));
    // Rien ne se modifie, rien ne s'enregistre, rien n'est demandé à Windows.
    let wanted = bench.planned.wanted.lock().unwrap().len();
    for (modifiers, key) in [
        (Modifiers::NONE, Key::Delete),
        (CONTROL, Key::A),
        (Modifiers::NONE, Key::Delete),
        (CONTROL, Key::Z),
        (CONTROL, Key::V),
        (CONTROL, Key::S),
        (SHIFTED, Key::S),
    ] {
        bench.key(modifiers, key);
    }
    bench.window.run();
    assert_eq!(document(&bench), first);
    assert_eq!(bench.planned.wanted.lock().unwrap().len(), wanted);
    assert_eq!(read(&path), last);
    assert!(!is_grey(&bench.window, BACK));
    let before = seen_at(&bench, STRIP);
    bench.window.get_by_label(BACK).click();
    bench.until("le retour", |window| history(window).is_none());
    bench.window.run();
    assert_eq!(document(&bench), first);
    assert!(is_near(seen_at(&bench, 0.0), before), "le plan a bougé");
    bench.until("enregistrer", |window| state(window) == State::Saved);
    assert_eq!(read(&path), first);
    bench.key(CONTROL, Key::Z);
    assert_eq!(document(&bench), last);
    save(&mut bench);
    assert_eq!(read(&path), last);
    bench.key(CONTROL, Key::Y);
    assert_eq!(document(&bench), first);
    save(&mut bench);
    assert_eq!(read(&path), first);
    // L'état d'avant le retour est gardé à son tour.
    open_history(&mut bench, 3);
    assert!(shows(&bench.window, "Avant un retour à une version"));
}

/// Une version se regarde en entier, même depuis un voisinage, que l'on retrouve ensuite.
#[test]
fn une_version_se_regarde_en_entier() {
    let mut bench = Bench::with(builder(Theme::Light, [960.0, 640.0], 1.0), Sample::Empty);
    worked(&mut bench);
    let session = bench.window.state_mut().session_mut();
    let core = session
        .document()
        .devices()
        .iter()
        .find(|own| own.name == "SW-Core");
    session.select(core.map(|own| own.id.clone()));
    session.turn_near(kyf_app::session::Insets::default()).unwrap();
    bench.window.run();
    open_history(&mut bench, 2);
    look(&mut bench, 1);
    assert!(bench.window.state().session().neighbours().is_none());
    bench.key(Modifiers::NONE, Key::Escape);
    bench.window.run();
    assert!(bench.window.state().session().neighbours().is_some());
}

/// Regarder une version, puis « Maintenant » ou Échap : le schéma revient, avec son dernier travail et à sa place.
#[test]
fn regarder_puis_revenir_a_maintenant() {
    for size in [[470.0, 640.0], [960.0, 640.0]] {
        let mut bench = Bench::with(builder(Theme::Light, size, 1.0), Sample::Empty);
        let (_, first, last) = worked(&mut bench);
        bench.window.state_mut().session_mut().pan_by(35.0, -20.0);
        let before = seen_at(&bench, 0.0);
        open_history(&mut bench, 2);
        for closes in [false, true] {
            look(&mut bench, 1);
            assert_eq!(document(&bench), first);
            assert!(bench.window.query_by_label(BACK).is_some());
            if closes {
                bench.key(Modifiers::NONE, Key::Escape);
                bench.window.run();
                assert!(history(&bench.window).is_none());
                assert!(is_near(seen_at(&bench, 0.0), before), "{size:?}");
            } else {
                bench.key(Modifiers::NONE, Key::Home);
                bench.window.run();
                assert!(bench.window.query_by_label(BACK).is_none());
            }
            assert_eq!(document(&bench), last);
        }
    }
}

/// Va à cet onglet, sans passer par un autre.
fn go_to_tab(bench: &mut Bench, name: &str) {
    let nodes = bench.window.root().children_recursive();
    let mut tabs = nodes.filter(|node| node.accesskit_node().role() == Role::Tab);
    let place = tabs.find_map(|tab| {
        let label = tab.accesskit_node().label().unwrap_or_default();
        (label.split(", ").next() == Some(name)).then(|| tab.rect())
    });
    drop(tabs);
    bench.click(place.unwrap().center());
    bench.window.run();
    assert_eq!(bench.shown(), name);
}

/// « Ouvrir à côté » : un onglet de plus, sans fichier et modifiable. Le schéma, lui, n'a pas bougé, même après un détour ailleurs.
#[test]
fn ouvrir_une_version_a_cote() {
    let mut bench = Bench::new();
    let (path, first, last) = worked(&mut bench);
    let other = bench.file("Autre.kyftopo", template(1));
    bench.open(&[&other]);
    go_to_tab(&mut bench, "Siege");
    bench.window.state_mut().session_mut().pan_by(35.0, -20.0);
    let before = seen_at(&bench, 0.0);
    open_history(&mut bench, 2);
    look(&mut bench, 1);
    bench.window.get_by_label("Ouvrir à côté").click();
    bench.window.run();
    assert!(history(&bench.window).is_none());
    assert_eq!(bench.names().len(), 3);
    assert_eq!(document(&bench), first);
    assert_eq!(state(&bench.window), State::NoFile);
    bench.change();
    assert_ne!(document(&bench), first);
    // Un autre écran des versions, entre-temps, ne fait pas oublier sa place.
    go_to_tab(&mut bench, "Autre");
    open_history(&mut bench, 0);
    bench.key(Modifiers::NONE, Key::Escape);
    go_to_tab(&mut bench, "Siege");
    assert!(history(&bench.window).is_none());
    assert_eq!(document(&bench), last);
    assert!(is_near(seen_at(&bench, 0.0), before));
    assert_eq!(read(&path), last);
}

/// Un fichier en lecture seule : on regarde ses versions, on en ouvre une à côté, mais on n'y revient pas.
#[test]
fn en_lecture_seule_on_ne_revient_pas() {
    let mut bench = Bench::new();
    let (path, ..) = worked(&mut bench);
    bench.key(CONTROL, Key::W);
    bench.until("fermer", |window| window.state().tabs().all().is_empty());
    bench.folder.lock("Siege.kyftopo", true);
    bench.open(&[&path]);
    open_history(&mut bench, 2);
    look(&mut bench, 1);
    assert!(is_grey(&bench.window, BACK));
    assert!(!is_grey(&bench.window, "Ouvrir à côté"));
    bench.window.get_by_label(BACK).hover();
    wait(&mut bench.window, 1.0);
    assert!(shows(&bench.window, "Lecture seule : rien ne se change ici."));
    bench.folder.lock("Siege.kyftopo", false);
}

/// Une version abîmée ne s'ouvre pas : c'est dit au-dessus de la liste, sans la couvrir, et rien ne change.
#[test]
fn une_version_abimee_se_dit() {
    for size in [[470.0, 640.0], [960.0, 640.0], [1440.0, 900.0]] {
        let mut bench = Bench::with(builder(Theme::Light, size, 1.0), Sample::Empty);
        let (_, _, last) = worked(&mut bench);
        open_history(&mut bench, 2);
        let folder = bench.folder.folders().versions;
        for own in std::fs::read_dir(&folder).unwrap() {
            for version in std::fs::read_dir(own.unwrap().path()).unwrap() {
                let version = version.unwrap().path();
                once_free(|| std::fs::write(&version, b"abime"));
            }
        }
        bench.key(Modifiers::NONE, Key::ArrowDown);
        let said = "cette version ne s'ouvre pas. Rien n'a changé.";
        bench.until("le refus", |window| message(window).contains(said));
        bench.window.run();
        assert!(history(&bench.window).unwrap().chosen().is_none());
        assert_eq!(document(&bench), last);
        let nodes = bench.window.root().children_recursive();
        let mut nodes = nodes.filter(|node| {
            let node = node.accesskit_node();
            let text = node.value().or_else(|| node.label());
            let is_placed = node.raw_bounds().is_some();
            is_placed && node.role() == Role::Label && text.is_some_and(|text| text.contains(said))
        });
        let said = nodes.next().unwrap().rect();
        // La liste est à droite, ou en bas en fenêtre étroite.
        let nodes = bench.window.root().children_recursive();
        let mut rows = nodes.filter(|node| node.accesskit_node().role() == Role::ListBoxOption);
        let list = rows.next().unwrap().rect();
        let is_clear = said.max.x < list.min.x || said.max.y < list.min.y;
        assert!(is_clear, "{size:?} : {said:?} sur {list:?}");
        assert!(said.min.x >= 0.0 && said.max.x <= size[0]);
    }
}

/// La fenêtre se ferme pendant que l'on regarde une version : la question parle du schéma, et « Enregistrer… » l'enregistre, lui.
#[test]
fn enregistrer_ailleurs_depuis_une_version() {
    let mut bench = Bench::new();
    let (_, _, last) = worked(&mut bench);
    bench.change();
    bench.cut.store(true, Ordering::Relaxed);
    bench.key(CONTROL, Key::S);
    bench.until("l'échec", |window| state(window) == State::Unkept);
    let work = document(&bench);
    assert_ne!(work, last);
    open_history(&mut bench, 2);
    look(&mut bench, 1);
    close(&mut bench.window);
    let is_asked = |window: &Window| window.query_by_role(Role::AlertDialog).is_some();
    bench.until("la question", is_asked);
    bench.reads();
    bench.cut.store(false, Ordering::Relaxed);
    let copy = bench.folder.at("Copie.kyftopo");
    bench.plan(&[&copy]);
    bench.window.get_by_label("Enregistrer ailleurs…").click();
    bench.until("la copie", |_| copy.exists());
    assert_eq!(read(&copy), work);
}

/// Où s'écrit le texte qui commence ainsi, dans la fenêtre.
fn written(window: &Window, text: &str) -> Option<egui::Pos2> {
    window
        .output()
        .shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            Shape::Text(own) if own.galley.text().starts_with(text) => Some(own.pos),
            _ => None,
        })
}

/// Les nombres d'équipements arrivent après la liste : leur place les attend.
#[test]
fn rien_ne_bouge_quand_les_equipements_arrivent() {
    let hall = hall();
    let mut bench = hall.bench;
    hall.counts_late.store(true, Ordering::Relaxed);
    bench.history();
    let all = names(&bench.window);
    assert_eq!(all.len(), 6);
    assert!(!shows(&bench.window, "12 équipements"));
    let places = |window: &Window| -> Vec<_> { all.iter().map(|name| written(window, name)).collect() };
    let before = places(&bench.window);
    assert!(before.iter().all(Option::is_some), "{all:?}");
    hall.counts_late.store(false, Ordering::Relaxed);
    bench.until("les équipements", |window| shows(window, "12 équipements"));
    assert_eq!(places(&bench.window), before);
}

/// Un schéma sans fichier n'a pas de versions : la ligne du menu est grisée, et dit pourquoi.
#[test]
fn sans_fichier_pas_de_versions() {
    let Hall { mut bench, .. } = hall();
    bench.key(CONTROL, Key::N);
    bench.window.get_by_label("Autres commandes").click();
    bench.window.run();
    let line = bench.window.get_by_label("Versions précédentes…");
    let node = line.accesskit_node();
    assert!(node.is_disabled());
    assert_eq!(node.description().as_deref(), Some("Pas encore de fichier"));
    line.click();
    bench.window.run();
    assert!(history(&bench.window).is_none());
}

/// Le contenu d'un schéma protégé ne se garde pas : son aperçu le dit, au lieu d'en promettre un.
#[test]
fn un_schema_protege_n_a_pas_d_apercu() {
    let mut lines = lines();
    (lines[2].0.is_protected, lines[2].0.devices, lines[2].1) = (true, None, None);
    let Hall { mut bench, .. } = Hall::new([960.0, 640.0], lines);
    bench.rest_on("Étage type", 0.8);
    assert!(shows(&bench.window, "Pas d'aperçu : ce schéma est protégé."));
    assert!(!shows(&bench.window, "Il sera gardé"));
}

/// « Remplacer ? » se pose alors que l'on regarde une version : Oui ferme les versions, rend sa vue au schéma, et c'est lui qui s'écrit.
#[test]
fn remplacer_un_fichier_depuis_une_version() {
    let mut bench = Bench::new();
    let (_, _, last) = worked(&mut bench);
    let other = bench.file("autre.kyftopo", template(0));
    bench.window.state_mut().session_mut().pan_by(35.0, -20.0);
    bench.window.run();
    let before = seen_at(&bench, 0.0);
    // La question attend sa réponse du disque pendant que l'on va aux versions.
    bench.plan(&[&bench.folder.at("autre")]);
    bench.slow.store(true, Ordering::Relaxed);
    bench.key(SHIFTED, Key::S);
    open_history(&mut bench, 2);
    look(&mut bench, 1);
    bench.slow.store(false, Ordering::Relaxed);
    bench.until("la question", |window| shows(window, "Remplacer"));
    bench.window.run();
    assert_ne!(document(&bench), last);
    bench.reads();
    bench.window.get_by_label("Remplacer").click();
    // Le fichier est écrit avant que la fenêtre ne le sache.
    bench.until("remplacer", |window| {
        let tab = window.state().tabs().shown().unwrap();
        read(&other) == last && tab.name() == "autre"
    });
    bench.window.run();
    assert!(history(&bench.window).is_none());
    assert_eq!((bench.shown(), document(&bench)), ("autre".to_owned(), last));
    assert!(is_near(seen_at(&bench, 0.0), before), "le plan a bougé");
}

/// Leur dossier ne se lit pas : une phrase le dit, et jamais « Pas encore d'autre version. ».
#[test]
fn des_versions_illisibles_se_disent() {
    let mut bench = Bench::new();
    worked(&mut bench);
    let folder = bench.folder.folders().versions;
    // La seconde version s'écrit après l'enregistrement.
    bench.until("les versions", |_| count(&folder) == 2);
    wait(&mut bench.window, 1.0);
    let own = std::fs::read_dir(&folder)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let aside = folder.with_file_name("a-cote");
    once_free(|| std::fs::rename(&own, &aside));
    // Un fichier à la place du dossier : Windows refuse de le lire comme un dossier.
    std::fs::write(&own, b"").unwrap();
    open_history(&mut bench, 0);
    assert!(shows(&bench.window, "Les versions n'ont pas pu être lues."));
    assert!(!shows(&bench.window, "Pas encore d'autre version."));
    once_free(|| std::fs::remove_file(&own));
    once_free(|| std::fs::rename(&aside, &own));
    bench.window.get_by_label("Fermer les versions").click();
    bench.window.run();
    open_history(&mut bench, 2);
    assert!(!shows(&bench.window, "Les versions n'ont pas pu être lues."));
}
