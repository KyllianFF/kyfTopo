//! Quand une question se pose, et ce qui y répond : jamais une touche destinée à autre chose, jamais ce qui est derrière elle.

use super::*;

const BESIDE: &str = "Enregistrer la mienne à côté. Les deux fichiers restent";

/// Une frappe comme la vraie fenêtre la donne : la touche, puis son texte. `pause` : les images qui suivent.
fn strike(bench: &mut Bench, letter: char, pause: usize) {
    let key = match letter {
        ' ' => Some(Key::Space),
        '\n' => Some(Key::Enter),
        '\u{8}' => Some(Key::Backspace),
        _ => None,
    };
    let send = |bench: &Bench, pressed| {
        if let Some(key) = key {
            bench.window.event(press(key, pressed));
        }
    };
    send(bench, true);
    if !letter.is_control() {
        bench.window.event(Event::Text(letter.to_string()));
    }
    bench.window.step();
    send(bench, false);
    live(bench, pause);
}

fn press(key: Key, pressed: bool) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}

/// Laisse vivre la fenêtre et son disque pendant ces images.
fn live(bench: &mut Bench, steps: usize) {
    for _ in 0..steps {
        std::thread::sleep(Duration::from_millis(1));
        bench.window.step();
    }
}

fn is_asked(window: &Window) -> bool {
    let mut nodes = window.root().children_recursive();
    nodes.any(|node| node.accesskit_node().role() == Role::AlertDialog)
}

/// Vrai si une question attend, à l'écran ou non.
fn is_due(window: &Window) -> bool {
    let now = Duration::from_secs_f64(window.ctx.input(|input| input.time));
    window.state().tabs().question(now).is_some()
}

/// Le nom du deuxième équipement.
fn second(bench: &Bench) -> String {
    let session = bench.window.state().session();
    session.document().devices()[1].name.clone()
}

/// Un fichier ouvert, changé ailleurs, et ici un changement qui attend son enregistrement.
fn changed(bench: &mut Bench) -> PathBuf {
    let path = opened(bench);
    diverge(bench, &path);
    path
}

fn opened(bench: &mut Bench) -> PathBuf {
    let path = bench.file("Siege.kyftopo", template(0));
    bench.open(&[&path]);
    path
}

/// À faire après avoir pris quelque chose en main : sur un poste chargé, la question viendrait sinon avant.
fn diverge(bench: &mut Bench, path: &Path) {
    let other = bench.file("autre.kyftopo", template(1));
    once_free(|| std::fs::copy(&other, path));
    bench.change();
}

/// Ouvre le nom du deuxième équipement, tout choisi.
fn rename(bench: &mut Bench) {
    let place = at(&bench.window, &second(bench));
    for _ in 0..2 {
        click(&mut bench.window, place, Modifiers::NONE);
    }
    bench.window.step();
    assert!(bench.window.query_by_label("Nom de l'équipement").is_some());
}

/// Un conflit arrivé du disque pendant que l'on écrit un nom : l'espace ne choisit rien, et la question vient ensuite.
#[test]
fn une_question_du_disque_attend_la_fin_de_la_frappe() {
    let mut bench = Bench::new();
    let path = opened(&mut bench);
    rename(&mut bench);
    diverge(&mut bench, &path);
    let mut text = String::new();
    let (mut since, mut struck) = (0, 0);
    while since < 14 {
        // Le disque répond quand il peut : le nom reste sous les 120 caractères permis.
        let letter = if text.len() > 100 {
            text.pop();
            '\u{8}'
        } else {
            let letter = ['B', 'a', 'i', 'e', ' ', '1', '2'][text.len() % 7];
            text.push(letter);
            letter
        };
        strike(&mut bench, letter, 12);
        assert!(!is_asked(&bench.window), "« {text} »");
        since += usize::from(is_due(&bench.window));
        struck += 1;
        assert!(struck < 4000, "aucun conflit");
    }
    strike(&mut bench, '\n', 2);
    assert!(!is_asked(&bench.window));
    assert_eq!(second(&bench), text.trim());
    bench.asks(BESIDE);
    assert_eq!(focused(&bench.window).as_deref(), Some(BESIDE));
    // Rien n'est décidé.
    assert_eq!(read(&path), template(1));
    assert!(!path.with_file_name("Siege (2).kyftopo").exists());
}

/// Ce qui est en main retient la question, mais pas sans fin : quand plus rien ne bouge, elle vient, et garde le nom.
#[test]
fn une_question_attend_la_main_mais_pas_sans_fin() {
    for case in ["nom", "câble", "ajouter", "menu"] {
        let mut bench = Bench::new();
        let path = opened(&mut bench);
        match case {
            "nom" => {
                rename(&mut bench);
                strike(&mut bench, 'Z', 0);
            }
            "câble" => {
                strike(&mut bench, 'c', 1);
                assert!(bench.window.state().tools().cable().is_some());
            }
            "ajouter" => strike(&mut bench, '/', 1),
            _ => {
                let place = at(&bench.window, &second(&bench));
                bench.window.event(Event::PointerMoved(place));
                for pressed in [true, false] {
                    bench
                        .window
                        .event(button(PointerButton::Secondary, place, pressed));
                    bench.window.step();
                }
                bench.window.step();
                assert!(egui::Popup::is_any_open(&bench.window.ctx));
            }
        }
        diverge(&mut bench, &path);
        bench.until(case, is_due);
        wait(&mut bench.window, 5.0);
        assert!(!is_asked(&bench.window), "{case}");
        wait(&mut bench.window, 6.0);
        assert!(is_asked(&bench.window), "{case}");
        assert_eq!(focused(&bench.window).as_deref(), Some(BESIDE), "{case}");
        assert!(!egui::Popup::is_any_open(&bench.window.ctx));
        if case == "nom" {
            assert_eq!(second(&bench), "Z");
        }
    }
}

/// Une question que l'on vient de demander n'attend pas : Ctrl+S en plein nom, la croix en pleine frappe.
#[test]
fn ce_que_l_on_demande_a_sa_question_tout_de_suite() {
    let mut bench = Bench::new();
    let path = opened(&mut bench);
    rename(&mut bench);
    strike(&mut bench, 'Z', 0);
    diverge(&mut bench, &path);
    bench.until("le conflit", |window| {
        window.event(Event::Text("Z".to_owned()));
        is_due(window)
    });
    bench.window.step();
    assert!(!is_asked(&bench.window));
    bench.key(CONTROL, Key::S);
    live(&mut bench, 3);
    assert!(is_asked(&bench.window));
    assert!(second(&bench).starts_with('Z'));

    let mut bench = Bench::new();
    let path = bench.file("Siege.kyftopo", template(0));
    bench.open(&[&path]);
    bench.cut.store(true, Ordering::Relaxed);
    bench.change();
    rename(&mut bench);
    strike(&mut bench, 'Z', 0);
    close(&mut bench.window);
    bench.until("la croix", |window| {
        window.event(Event::Text("Z".to_owned()));
        window.query_by_label("Rester").is_some()
    });
}

/// Un fichier refusé pendant que l'on écrit : le refus attend aussi.
#[test]
fn un_refus_attend_la_fin_de_la_frappe() {
    let mut bench = Bench::new();
    let path = bench.file("Siege.kyftopo", template(0));
    bench.open(&[&path]);
    let odd = bench.folder.at("Abime.kyftopo");
    std::fs::write(&odd, "rien").unwrap();
    bench.held.store(true, Ordering::Relaxed);
    bench.plan(&[&odd]);
    bench.key(CONTROL, Key::O);
    rename(&mut bench);
    strike(&mut bench, 'B', 1);
    bench.held.store(false, Ordering::Relaxed);
    let started = Instant::now();
    while bench.window.state().tabs().is_opening() > 0 {
        assert!(started.elapsed() < Duration::from_secs(30));
        // Un nom a une longueur limite, et le disque prend son temps.
        strike(&mut bench, 'a', 1);
        bench.key(Modifiers::NONE, Key::Backspace);
    }
    for letter in "ie 12".chars() {
        strike(&mut bench, letter, 12);
        assert!(!is_asked(&bench.window));
    }
    strike(&mut bench, '\n', 0);
    assert!(second(&bench).ends_with("ie 12"), "{}", second(&bench));
    bench.asks("Choisir un autre fichier…");
}

/// Le même refus, venu d'un autre lancement : personne ne l'a demandé ici.
#[test]
fn un_refus_confie_attend_la_fin_de_la_frappe() {
    let mut bench = listening();
    let path = bench.file("Siege.kyftopo", template(0));
    bench.open(&[&path]);
    let odd = bench.folder.at("Abime.kyftopo");
    std::fs::write(&odd, "rien").unwrap();
    rename(&mut bench);
    strike(&mut bench, 'B', 1);
    let asked = Arc::clone(&bench.asked);
    let opened = || {
        let asked = asked.lock().unwrap();
        asked.iter().filter(|name| **name == "ouvrir").count()
    };
    let before = opened();
    hand(&bench.folder.folders(), &[&odd]);
    let started = Instant::now();
    while opened() == before || bench.window.state().tabs().is_opening() > 0 {
        assert!(started.elapsed() < Duration::from_secs(30));
        strike(&mut bench, 'a', 1);
        bench.key(Modifiers::NONE, Key::Backspace);
        assert!(!is_asked(&bench.window));
    }
    for letter in "ie 12".chars() {
        strike(&mut bench, letter, 12);
        assert!(!is_asked(&bench.window));
    }
    strike(&mut bench, '\n', 0);
    assert_eq!(second(&bench), "Bie 12");
    bench.asks("Choisir un autre fichier…");
}

/// Un fichier s'ouvre à la fin de l'image où l'on tape : le champ a déjà pris cette touche, elle ne compte pas deux fois.
#[test]
fn un_fichier_qui_s_ouvre_ne_double_pas_la_lettre_tapee() {
    let mut bench = Bench::new();
    let paths = ["A.kyftopo", "B.kyftopo"].map(|name| bench.file(name, template(0)));
    bench.open(&[&paths[0]]);
    bench.held.store(true, Ordering::Relaxed);
    bench.plan(&[&paths[1]]);
    bench.key(CONTROL, Key::O);
    rename(&mut bench);
    bench.held.store(false, Ordering::Relaxed);
    let mut typed = String::new();
    let started = Instant::now();
    while bench.shown() == "A" {
        assert!(started.elapsed() < Duration::from_secs(30));
        // La réponse du disque se lit après le champ, jamais avant.
        bench.late.store(true, Ordering::Relaxed);
        if typed.len() < 9 {
            let letter = char::from(b'a' + typed.len() as u8);
            typed.push(letter);
            bench.window.event(Event::Text(letter.to_string()));
        } else {
            typed.pop();
            bench.window.event(press(Key::Backspace, true));
        }
        bench.window.step();
    }
    let tabs = bench.window.state().tabs().all();
    let first = tabs.iter().find(|tab| tab.name() == "A").unwrap();
    assert_eq!(first.session().document().devices()[1].name, typed);
}

/// Entrée répond à une question ; tenue, elle ne répond pas à la suivante.
#[test]
fn une_touche_tenue_ne_repond_qu_une_fois() {
    let mut bench = Bench::new();
    let odd = ["Un.kyftopo", "Deux.kyftopo"].map(|name| bench.folder.at(name));
    bench.held.store(true, Ordering::Relaxed);
    for path in &odd {
        std::fs::write(path, "rien").unwrap();
        bench.plan(&[path]);
        bench.key(CONTROL, Key::O);
    }
    bench.held.store(false, Ordering::Relaxed);
    bench.until("les deux refus", |window| window.state().tabs().is_opening() == 0);
    bench.asks("Fermer");
    bench.window.get_by_label("Fermer").focus();
    bench.window.step();
    bench.window.event(press(Key::Enter, true));
    bench.window.step();
    for _ in 0..60 {
        bench.window.event(press(Key::Enter, true));
        bench.window.step();
    }
    assert!(is_asked(&bench.window));
    bench.window.event(press(Key::Enter, false));
    bench.key(Modifiers::NONE, Key::Escape);
    bench.window.run();
    assert!(!is_asked(&bench.window));
}

/// Un conflit remis à plus tard, l'onglet fermé, puis le fichier rouvert un autre jour : le travail gardé se propose aussitôt.
#[test]
fn un_travail_ferme_se_propose_quand_son_fichier_revient() {
    let mut bench = Bench::new();
    let path = changed(&mut bench);
    bench.key(CONTROL, Key::S);
    bench.asks(BESIDE);
    bench.key(Modifiers::NONE, Key::Escape);
    let work = bench.window.state().session().document().clone();
    bench.until("le brouillon", |window| {
        window.state().tabs().shown().unwrap().keeping().has_copy()
    });
    bench.key(CONTROL, Key::W);
    bench.until("fermer", |window| shown(window) != "Siege");
    // Sans son fichier, rien ne se demande : il a été fermé exprès.
    bench.crash(Vec::new());
    bench.until("le travail laissé", |window| {
        !window.state().tabs().leftovers().is_empty()
    });
    wait(&mut bench.window, 12.0);
    assert!(!is_asked(&bench.window));
    bench.plan(&[&path]);
    bench.key(CONTROL, Key::O);
    bench.asks("Voir les deux");
    assert_eq!(*bench.window.state().session().document(), template(1));
    bench.key(Modifiers::NONE, Key::Enter);
    bench.until("les deux", |window| window.state().tabs().all().len() == 2);
    let mut all = bench.window.state().tabs().all().iter();
    assert!(all.any(|tab| *tab.session().document() == work));
}

/// Un équipement tenu longtemps : le disque répond pendant ce temps, et ce qui montrerait un autre schéma attend.
#[test]
fn un_geste_tenu_ne_retient_pas_le_disque() {
    let mut bench = Bench::new();
    let path = bench.file("Siege.kyftopo", template(0));
    let other = bench.file("Autre.kyftopo", template(1));
    bench.open(&[&path]);
    bench.held.store(true, Ordering::Relaxed);
    bench.plan(&[&other]);
    bench.key(CONTROL, Key::O);
    bench.change();
    let place = at(&bench.window, &second(&bench));
    drag(&mut bench.window, place, place + vec2(60.0, 40.0));
    assert!(bench.window.state().tools().is_busy());
    bench.held.store(false, Ordering::Relaxed);
    bench.until("enregistrer", |window| {
        !window.state().tabs().shown().unwrap().session().can_undo() || state(window) == State::Saved
    });
    for _ in 0..900 {
        bench.window.step();
        assert_ne!(state(&bench.window), State::Unkept);
    }
    assert!(bench.window.state().tools().is_busy());
    assert_eq!(bench.shown(), "Siege");
    release(&mut bench.window, place + vec2(60.0, 40.0));
    bench.until("ouvrir", |window| shown(window) == "Autre");
    bench.key(CONTROL, Key::Tab);
    bench.until("tout est écrit", |window| state(window) == State::Saved);
    assert_eq!(read(&path), *bench.window.state().session().document());
    let moved = &bench.window.state().session().document().devices()[1];
    assert_ne!(moved.position, template(0).devices()[1].position);
}

/// Un clic sur un choix, ou à côté des boutons, puis Entrée : le bouton de la question répond encore.
#[test]
fn entree_valide_apres_un_clic_dans_la_question() {
    let mut bench = Bench::new();
    let paths = ["A.kyftopo", "B.kyftopo"].map(|name| bench.file(name, template(0)));
    bench.stopped(&paths);
    bench.asks("Continuer");
    let choice = bench.window.get_by_label("Voir les deux, B").rect().center();
    bench.reads();
    click(&mut bench.window, choice, Modifiers::NONE);
    bench.window.run_steps(2);
    assert_eq!(focused(&bench.window).as_deref(), Some("Continuer"));
    let title = {
        let mut titles = bench.window.query_all_by_label("Reprendre votre travail\u{a0}?");
        let title = titles.find(|node| node.accesskit_node().role() == Role::Heading);
        title.unwrap().rect().center()
    };
    click(&mut bench.window, title, Modifiers::NONE);
    bench.window.run_steps(2);
    bench.key(Modifiers::NONE, Key::Enter);
    bench.until("reprendre", |window| window.state().tabs().all().len() == 3);
}

/// Un lecteur d'écran presse ce qu'il veut sans la souris : derrière une question, rien ne répond.
#[test]
fn rien_ne_se_presse_derriere_une_question() {
    let mut bench = Bench::new();
    changed(&mut bench);
    bench.key(CONTROL, Key::S);
    bench.asks(BESIDE);
    let before = bench.window.state().session().document().clone();
    let behind: Vec<_> = {
        let nodes: Vec<_> = bench.window.root().children_recursive().collect();
        let dialog = nodes
            .iter()
            .find(|node| node.accesskit_node().role() == Role::AlertDialog);
        let own: Vec<_> = dialog
            .unwrap()
            .children_recursive()
            .map(|node| node.accesskit_node().id())
            .collect();
        let roles = [Role::Button, Role::Tab, Role::TextInput];
        let nodes = nodes
            .iter()
            .filter(|node| roles.contains(&node.accesskit_node().role()));
        let nodes = nodes.filter(|node| !own.contains(&node.accesskit_node().id()));
        nodes.filter_map(|node| node.accesskit_node().label()).collect()
    };
    assert!(
        behind.iter().any(|label| label.starts_with("Fermer")),
        "{behind:?}"
    );
    for label in behind {
        for one in bench.window.query_all_by_label(&label) {
            one.click_accesskit();
            one.focus();
        }
        bench.window.run_steps(3);
        assert_eq!(bench.names(), ["Siege"], "{label}");
        assert!(is_asked(&bench.window), "{label}");
        assert_eq!(focused(&bench.window).as_deref(), Some(BESIDE), "{label}");
    }
    assert!(*bench.window.state().session().document() == before);
    // Dans la question, il répond.
    bench.window.get_by_label(MINE).click_accesskit();
    bench.until("le choix", |window| state(window) == State::Saved);
}
