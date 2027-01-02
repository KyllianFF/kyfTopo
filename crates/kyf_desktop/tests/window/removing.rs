//! Mettre à la Corbeille, supprimer pour de bon, effacer ce que ce poste garde : de l'accueil, au clavier. La Corbeille est un dossier de
//! l'essai.

use super::*;

const TRASH: &str = "Mettre à la Corbeille";
const DESTROY: &str = "Supprimer pour de bon…";
const CLEAR: &str = "Effacer ce que ce poste garde…";
const ERASE: &str = "Supprimer pour de bon";
/// Le bouton de la question d'un fichier déjà parti.
const EMPTY: &str = "Effacer";

/// Le temps entre deux images. kyfTopo n'attend le disque que cinq secondes avant de renoncer : plus court, l'heure de l'essai irait plus
/// vite que la vraie, et un poste chargé passerait pour un disque muet.
const PACE: Duration = Duration::from_millis(17);

/// Ces fichiers ont été ouverts, puis fermés. L'accueil les liste, le dernier en tête.
fn listed(all: &[&str]) -> (Bench, Vec<PathBuf>) {
    listed_in(Bench::new(), all)
}

pub(super) fn listed_in(mut bench: Bench, all: &[&str]) -> (Bench, Vec<PathBuf>) {
    let mut paths = Vec::new();
    for (rank, name) in all.iter().enumerate() {
        let path = bench.file(&format!("{name}.kyftopo"), template(rank % 5));
        bench.open(&[&path]);
        bench.change();
        bench.until("enregistrer", |window| state(window) == State::Saved);
        bench.key(CONTROL, Key::W);
        bench.until("fermer", |window| window.state().tabs().all().is_empty());
        paths.push(path);
    }
    bench.until("les lignes", |window| names(window).len() == all.len());
    bench.window.run();
    (bench, paths)
}

impl Bench {
    /// Ouvre le menu de cette ligne au clavier, y choisit cette action, et la fait.
    #[track_caller]
    pub(super) fn choose(&mut self, row: &str, action: &str) {
        self.go_to(row);
        self.key(Modifiers::SHIFT, Key::F10);
        self.window.run();
        let rank = menu(self).iter().position(|line| line == action);
        let rank = rank.unwrap_or_else(|| unreachable!("pas de « {action} » : {:?}", menu(self)));
        for _ in 0..rank {
            self.key(Modifiers::NONE, Key::ArrowDown);
        }
        assert_eq!(focused(&self.window).as_deref(), Some(action));
        self.key(Modifiers::NONE, Key::Enter);
    }

    /// Attend cette phrase.
    #[track_caller]
    fn says(&mut self, text: &str) {
        self.until_at(PACE, text, |window| message(window).contains(text));
        self.window.run();
    }

    /// Attend la question, et rend son titre.
    #[track_caller]
    fn question(&mut self) -> String {
        self.until_at(PACE, "la question", |window| asked_title(window).is_some());
        self.window.run();
        asked_title(&self.window).unwrap()
    }

    /// Laisse au disque le temps de tout faire.
    fn rest(&mut self) {
        for _ in 0..40 {
            std::thread::sleep(Duration::from_millis(2));
            self.window.step();
        }
        self.window.run();
    }
}

fn asked_title(window: &Window) -> Option<String> {
    let nodes = window.root().children_recursive();
    let mut all = nodes.filter(|node| node.accesskit_node().role() == Role::AlertDialog);
    all.next().and_then(|node| node.accesskit_node().label())
}

/// Le fichier part sans question, et l'on reste sur l'accueil, à la ligne suivante. « Annuler » le rend.
#[test]
fn a_la_corbeille_puis_annuler() {
    let (mut bench, paths) = listed(&["Un", "Deux", "Trois"]);
    assert_eq!(names(&bench.window), ["Trois", "Deux", "Un"]);
    bench.choose("Deux", TRASH);
    bench.says("mis à la Corbeille de Windows.");
    assert!(!paths[1].exists() && bench.window.state().is_home());
    assert_eq!(names(&bench.window), ["Trois", "Un"]);
    assert!(focused(&bench.window).unwrap().starts_with("Un,"));
    bench.window.get_by_label("Annuler").click();
    bench.says("est revenu à sa place.");
    bench.until("sa ligne", |window| names(window).len() == 3);
    assert!(paths[1].exists());
    assert_eq!(names(&bench.window), ["Trois", "Deux", "Un"]);
    // La dernière : le clavier va à celle d'avant.
    bench.choose("Un", TRASH);
    bench.says("mis à la Corbeille de Windows.");
    assert!(focused(&bench.window).unwrap().starts_with("Deux,"));
}

/// Le temps de lire, puis d'aller au bouton : dix secondes, pas cinq.
#[test]
fn annuler_apres_la_corbeille_reste_dix_secondes() {
    let (mut bench, _) = listed(&["Un", "Deux"]);
    for undoes in [false, true] {
        let name = if undoes { "Deux" } else { "Un" };
        bench.choose(name, TRASH);
        bench.window.hover_at(pos2(1.0, 1.0));
        bench.until_at(PACE, "la Corbeille", |window| {
            message(window).contains("mis à la Corbeille de Windows.")
        });
        bench.window.run_steps(60 * 9);
        assert!(message(&bench.window).contains(name), "{name} : neuf secondes");
        if undoes {
            bench.window.get_by_label("Annuler").click();
            bench.says("est revenu à sa place.");
        } else {
            bench.window.run_steps(90);
            assert_eq!(message(&bench.window), "");
        }
    }
}

/// Ouvert dans un onglet : il se ferme, et cela se dit.
#[test]
fn a_la_corbeille_avec_son_onglet() {
    let (mut bench, paths) = listed(&["Un"]);
    bench.open(&[&paths[0]]);
    bench.go_home();
    bench.window.run();
    bench.choose("Un", TRASH);
    bench.says("mis à la Corbeille de Windows. Son onglet est fermé.");
    assert!(bench.window.state().tabs().all().is_empty() && !paths[0].exists());
}

/// Son dernier travail ne s'écrit pas : il reste, et « Voir l'onglet » y mène.
#[test]
fn voir_l_onglet_qui_retient_le_fichier() {
    let (mut bench, paths) = listed(&["Un", "Deux"]);
    bench.open(&[&paths[0]]);
    bench.open(&[&paths[1]]);
    bench.key(CONTROL, Key::Tab);
    bench.window.run();
    assert_eq!(bench.window.state().tabs().shown().unwrap().name(), "Un");
    bench.stuck.store(true, Ordering::Relaxed);
    bench.change();
    bench.key(CONTROL, Key::Tab);
    bench.go_home();
    bench.window.run();
    bench.choose("Un", TRASH);
    bench.says("n'est pas à la Corbeille. Son dernier travail n'est pas enregistré.");
    assert!(paths[0].exists());
    bench.window.get_by_label("Voir l'onglet").click();
    bench.window.run();
    assert!(!bench.window.state().is_home());
    assert_eq!(bench.window.state().tabs().shown().unwrap().name(), "Un");
    bench.stuck.store(false, Ordering::Relaxed);
}

/// Ni Entrée, ni l'espace, ni Échap, ni un clic à côté n'effacent : il faut aller chercher le bouton.
#[test]
fn supprimer_pour_de_bon_se_choisit() {
    let (mut bench, paths) = listed(&["Un", "Deux"]);
    let title = "Supprimer «\u{a0}Un\u{a0}» pour de bon\u{a0}?";
    for key in [Some(Key::Enter), Some(Key::Space), Some(Key::Escape), None] {
        bench.choose("Un", DESTROY);
        assert_eq!(bench.question(), title);
        assert_eq!(focused(&bench.window).as_deref(), Some("Annuler"));
        match key {
            Some(key) => bench.key(Modifiers::NONE, key),
            None => {
                bench.reads();
                bench.click(pos2(4.0, 400.0));
            }
        }
        bench.rest();
        assert_eq!(asked_title(&bench.window), None, "{key:?}");
        assert!(paths[0].exists(), "{key:?}");
        assert_eq!(names(&bench.window).len(), 2);
        assert!(
            focused(&bench.window).is_some_and(|label| label.starts_with("Un,")),
            "{key:?} {:?}",
            focused(&bench.window)
        );
    }
    bench.choose("Un", DESTROY);
    bench.question();
    bench.key(Modifiers::NONE, Key::Tab);
    assert_eq!(focused(&bench.window).as_deref(), Some(ERASE));
}

/// Le bouton, choisi au clavier : le fichier part, et l'on reste sur l'accueil. Ailleurs que sous Windows, kyfTopo n'efface rien.
#[cfg(windows)]
#[test]
fn supprimer_pour_de_bon_efface() {
    let (mut bench, paths) = listed(&["Un", "Deux"]);
    bench.choose("Un", DESTROY);
    bench.question();
    bench.key(Modifiers::NONE, Key::Tab);
    bench.key(Modifiers::NONE, Key::Enter);
    bench.says("est effacé.");
    assert!(!paths[0].exists() && paths[1].exists());
    assert_eq!(names(&bench.window), ["Deux"]);
    assert!(focused(&bench.window).unwrap().starts_with("Deux,"));
}

/// Sans Corbeille à cet endroit, Windows effacerait : on le dit d'abord, et Entrée garde le fichier.
#[test]
fn sans_corbeille_entree_garde_le_fichier() {
    let (mut bench, paths) = listed(&["Un"]);
    bench.lacks_bin.store(true, Ordering::Relaxed);
    for key in [Key::Enter, Key::Escape] {
        bench.choose("Un", TRASH);
        assert_eq!(bench.question(), "Pas de Corbeille à cet endroit");
        assert_eq!(focused(&bench.window).as_deref(), Some("Garder le fichier"));
        bench.key(Modifiers::NONE, key);
        bench.rest();
        assert!(paths[0].exists() && asked_title(&bench.window).is_none());
    }
}

/// Le bouton n'efface que le fichier : ses versions restent. Ailleurs que sous Windows, kyfTopo n'efface rien.
#[cfg(windows)]
#[test]
fn sans_corbeille_le_bouton_n_efface_que_le_fichier() {
    let (mut bench, paths) = listed(&["Un"]);
    bench.lacks_bin.store(true, Ordering::Relaxed);
    bench.choose("Un", TRASH);
    bench.question();
    let kept = bench.folder.kept().1;
    bench.reads();
    bench.window.get_by_label("Effacer le fichier").click();
    bench.says("est effacé.");
    assert!(!paths[0].exists() && kept > 0);
    assert_eq!(bench.folder.kept().1, kept, "ses versions restent");
}

/// Le fichier n'existe plus : la ligne du menu dit ce qui s'efface vraiment, et la question aussi.
#[test]
fn un_fichier_parti_ne_laisse_que_ce_que_ce_poste_garde() {
    let (mut bench, paths) = listed(&["Un"]);
    assert!(bench.folder.kept().1 > 0);
    once_free(|| std::fs::remove_file(&paths[0]));
    bench.crash(Vec::new());
    bench.until("introuvable", |window| shows(window, "Fichier introuvable"));
    bench.window.run();
    bench.choose("Un", CLEAR);
    assert_eq!(
        bench.question(),
        "Effacer ce que ce poste garde de «\u{a0}Un\u{a0}»\u{a0}?"
    );
    assert_eq!(focused(&bench.window).as_deref(), Some("Annuler"));
    bench.key(Modifiers::NONE, Key::Enter);
    bench.rest();
    assert!(bench.folder.kept().1 > 0);
    bench.choose("Un", CLEAR);
    bench.question();
    bench.reads();
    bench.window.get_by_label(EMPTY).click();
    bench.says("ce poste n'en garde plus rien.");
    assert_eq!(bench.folder.kept(), (0, 0));
    assert!(shows(&bench.window, "Aucun schéma pour l'instant"));
}

/// Un clic n'a rien trouvé, mais ce disque ne dit pas pourquoi : la clé est peut-être débranchée. Rien ne propose d'effacer.
#[test]
fn une_absence_douteuse_ne_propose_pas_d_effacer() {
    // Un vrai dossier, sans ce fichier : « C: » ne commence pas un chemin entier ailleurs que sous Windows.
    let place = Folder::new();
    let mut line = recent(place.path.to_str().unwrap(), "Plan salle B", ago(1, 17, 5), None);
    line.0.whereabouts = Whereabouts::Here;
    let Hall { mut bench, .. } = Hall::new([960.0, 640.0], vec![line]);
    bench.go_to("Plan salle B");
    bench.key(Modifiers::NONE, Key::Enter);
    bench.until("introuvable", |window| {
        spoken(window, "Plan salle B").contains("Fichier introuvable")
    });
    bench.window.run();
    bench.go_to("Plan salle B");
    bench.key(Modifiers::SHIFT, Key::F10);
    bench.window.run();
    let lines = menu(&bench);
    assert_eq!(lines.last().map(String::as_str), Some("Retirer de la liste"));
}

/// À la Corbeille, la ligne ne part qu'un instant après : la souris vise déjà la suivante, qui ne bouge pas. « Annuler » rend la sienne.
#[test]
fn a_la_corbeille_les_autres_lignes_ne_bougent_pas() {
    let (mut bench, _) = listed(&["Un", "Deux", "Trois"]);
    let places = ["Trois", "Deux", "Un"].map(|name| row(&bench.window, name));
    bench.window.event(Event::PointerMoved(places[1].center()));
    bench.window.step();
    bench.choose("Trois", TRASH);
    bench.until_at(PACE, "elle part", |window| names(window) == ["Deux", "Un"]);
    bench.window.run();
    assert_eq!(
        [row(&bench.window, "Deux"), row(&bench.window, "Un")],
        places[1..]
    );
    assert!(shows(&bench.window, "N'est plus dans la liste"));
    bench.window.get_by_label("Annuler").click();
    bench.until("elle revient", |window| names(window).len() == 3);
    bench.window.run();
    let after = ["Trois", "Deux", "Un"].map(|name| row(&bench.window, name));
    assert_eq!(after, places);
}

/// Un fichier retrouvé n'a pas pris ses versions : son ancienne ligne est toujours là, introuvable, et c'est elle qui les efface. La
/// phrase qui les disait restées ne revient pas après.
#[test]
fn l_ancienne_place_efface_ses_versions_restees() {
    // Retrouvé depuis l'accueil, puis depuis son onglet.
    for by_home in [true, false] {
        let mut bench = Bench::new();
        seek_moved(&mut bench, by_home, false);
        let copy = bench.folder.at("Copie.kyftopo");
        let (content, before) = (read(&copy), bench.folder.kept().1);
        bench.go_home();
        bench.until("ses lignes", |window| {
            window.state().is_home() && names(window) == ["Copie", "Plan"]
        });
        bench.window.run();
        assert!(spoken(&bench.window, "Plan").contains("Fichier introuvable"));
        bench.choose("Plan", CLEAR);
        assert_eq!(
            bench.question(),
            "Effacer ce que ce poste garde de «\u{a0}Plan\u{a0}»\u{a0}?"
        );
        bench.reads();
        bench.window.get_by_label(EMPTY).click();
        let cleared = "«\u{a0}Plan\u{a0}»\u{a0}: ce poste n'en garde plus rien.".to_owned();
        let said = std::cell::RefCell::new(Vec::new());
        bench.until("la fin des messages", |window| {
            let now = message(window);
            let is_over = now.is_empty() && said.borrow().contains(&cleared);
            said.borrow_mut().push(now);
            is_over
        });
        let said = said.into_inner();
        let first = said.iter().position(|said| *said == cleared).unwrap();
        let is_stale = |said: &String| said.contains("ancienne place");
        assert!(!said[first..].iter().any(is_stale), "{said:?}");
        assert_eq!(names(&bench.window), ["Copie"]);
        // Celles de la nouvelle place restent, et son fichier n'a pas bougé.
        let after = bench.folder.kept().1;
        assert!(0 < after && after < before, "{before} {after}");
        assert_eq!(read(&copy), content);
    }
}

/// Un arrêt a coupé « Supprimer pour de bon » avant que kyfTopo note que ce fichier est parti. Au lancement, cela se dit, et sa ligne mène à
/// ce qui reste à effacer.
#[test]
fn un_effacement_interrompu_se_dit_et_se_finit() {
    let (mut bench, paths) = listed(&["Un", "Deux"]);
    interrupt(&bench);
    for path in &paths {
        once_free(|| std::fs::remove_file(path));
    }
    let kept = bench.folder.kept().1 - 2;
    bench.crash(Vec::new());
    // Deux d'un coup : chacun se dit, l'un après l'autre.
    let mut left = vec!["Un", "Deux"];
    while !left.is_empty() {
        bench.until("ce qui a été interrompu", |window| {
            let said = message(window);
            said.contains("l'effacement a été interrompu. Ce que ce poste en garde est toujours là.")
                && left.iter().any(|name| said.contains(name))
        });
        let said = message(&bench.window);
        left.retain(|name| !said.contains(name));
    }
    assert!(bench.window.state().is_home());
    assert_eq!(bench.folder.kept().1, kept, "rien ne s'est effacé");
    for name in ["Un", "Deux"] {
        assert!(spoken(&bench.window, name).contains("Fichier introuvable"));
        bench.choose(name, CLEAR);
        bench.question();
        bench.reads();
        bench.window.get_by_label(EMPTY).click();
        bench.says(&format!(
            "«\u{a0}{name}\u{a0}»\u{a0}: ce poste n'en garde plus rien."
        ));
    }
    assert_eq!(bench.folder.kept(), (0, 0));
    // Dit une seule fois.
    bench.crash(Vec::new());
    bench.rest();
    assert!(!message(&bench.window).contains("interrompu"));
}

/// Un schéma s'ouvre au lancement : ce qui a été interrompu se dit quand même. Fini depuis, cela ne se redit pas ; l'autre, si.
#[test]
fn un_effacement_fini_ne_se_dit_plus_interrompu() {
    let (mut bench, paths) = listed(&["Un", "Deux", "Trois"]);
    interrupt(&bench);
    for path in &paths[..2] {
        once_free(|| std::fs::remove_file(path));
    }
    bench.crash(vec![paths[2].clone()]);
    // Ce qui s'est déjà dit, dès la première image : sur un poste lent, le premier a le temps de passer avant l'accueil.
    let heard = std::cell::RefCell::new(Vec::new());
    bench.until("ce qui a été interrompu", |window| {
        let now = message(window);
        let is_cut = now.contains("l'effacement a été interrompu");
        if is_cut && !heard.borrow().contains(&now) {
            heard.borrow_mut().push(now);
        }
        is_cut && shown(window) == "Trois"
    });
    bench.go_home();
    bench.window.run();
    // Le pointeur dessus : elle attend, et tout se fait au clavier.
    let place = area(&bench.window, "Message");
    bench.window.hover_at(place.center());
    bench.window.run();
    let cut = message(&bench.window);
    assert!(cut.contains("interrompu"), "{cut}");
    let (first, second) = if cut.contains("Un") {
        ("Un", "Deux")
    } else {
        ("Deux", "Un")
    };
    bench.choose(first, CLEAR);
    bench.question();
    bench.reads();
    bench.window.get_by_label(EMPTY).click();
    bench.window.hover_at(pos2(1.0, 1.0));
    // L'autre se dit dès le clic : si le disque est lent, avant que l'effacement soit fini.
    let cleared = format!("«\u{a0}{first}\u{a0}»\u{a0}: ce poste n'en garde plus rien.");
    let said = std::cell::RefCell::new(Vec::new());
    bench.until("la fin des messages", |window| {
        let now = message(window);
        let is_over = now.is_empty() && said.borrow().contains(&cleared);
        said.borrow_mut().push(now);
        is_over
    });
    let said = said.into_inner();
    assert!(!said.contains(&cut), "{said:?}");
    let other = cut.replace(first, second);
    // L'autre se dit une fois : maintenant, ou avant que l'on arrive à l'accueil.
    // Sur le plan, le message suit une autre phrase.
    let heard = heard.into_inner();
    let has_told = |all: &[String]| all.iter().any(|one| one.ends_with(&other));
    assert_ne!(has_told(&said), has_told(&heard), "{heard:?} {said:?}");
}

const LONG: &str =
    "Un schema dont le nom est vraiment tres long pour le batiment B - deuxieme etage - aile nord";

type Scene = (&'static str, fn(Bench) -> Bench);

/// Tout ce qui se lit quand on retire un schéma, jusqu'à l'écran où cela se lit.
const SCENES: [Scene; 11] = [
    ("menu", |bench| {
        let (mut bench, _) = listed_in(bench, &["Un", "Deux"]);
        bench.go_to("Deux");
        bench.key(Modifiers::SHIFT, Key::F10);
        bench.key(Modifiers::NONE, Key::End);
        bench
    }),
    ("menu-parti", |bench| {
        let mut bench = gone(bench);
        bench.go_to("Un");
        bench.key(Modifiers::SHIFT, Key::F10);
        bench.key(Modifiers::NONE, Key::End);
        bench
    }),
    ("supprimer", |bench| {
        let mut bench = unsaved(bench);
        once_free(|| std::fs::hard_link(bench.folder.at("Deux.kyftopo"), bench.folder.at("second.kyftopo")));
        bench.choose("Deux", DESTROY);
        bench.question();
        bench
    }),
    ("supprimer-long", |bench| {
        let (mut bench, _) = listed_in(bench, &[LONG]);
        bench.choose(LONG, DESTROY);
        bench.question();
        bench
    }),
    ("sans-corbeille", |bench| {
        let (mut bench, _) = listed_in(bench, &[LONG]);
        bench.lacks_bin.store(true, Ordering::Relaxed);
        bench.choose(LONG, TRASH);
        bench.question();
        bench
    }),
    ("effacer-parti", |bench| {
        let mut bench = gone(bench);
        bench.choose("Un", CLEAR);
        bench.question();
        bench
    }),
    ("corbeille", |bench| {
        let (mut bench, paths) = listed_in(bench, &["Un", LONG]);
        bench.open(&[&paths[1]]);
        bench.go_home();
        bench.window.run();
        bench.choose(LONG, TRASH);
        bench.says("Son onglet est fermé.");
        bench
    }),
    ("voir-onglet", |bench| {
        let mut bench = unsaved(bench);
        bench.choose("Deux", TRASH);
        bench.says("n'est pas à la Corbeille.");
        bench
    }),
    ("autre-chemin", |bench| {
        let (mut bench, paths) = listed_in(bench, &["Un"]);
        let other = bench.folder.at("Autre nom.kyftopo");
        once_free(|| std::fs::hard_link(&paths[0], &other));
        bench.open(&[&other]);
        bench.go_home();
        bench.window.run();
        bench.choose("Un", DESTROY);
        bench.says("Un onglet l'a ouvert par un autre chemin.");
        bench
    }),
    ("interrompu", |bench| {
        let (mut bench, paths) = listed_in(bench, &["Un"]);
        interrupt(&bench);
        once_free(|| std::fs::remove_file(&paths[0]));
        bench.crash(Vec::new());
        bench.says("l'effacement a été interrompu.");
        bench
    }),
    ("versions", |mut bench| {
        bench.history();
        bench
    }),
];

/// Le fichier de cette ligne n'est plus là.
fn gone(bench: Bench) -> Bench {
    let (mut bench, paths) = listed_in(bench, &["Deux", "Un"]);
    once_free(|| std::fs::remove_file(&paths[1]));
    bench.crash(Vec::new());
    bench.until("introuvable", |window| shows(window, "Fichier introuvable"));
    bench.window.run();
    bench
}

/// « Deux » est ouvert, et son dernier travail ne s'écrit pas. L'accueil se voit.
fn unsaved(bench: Bench) -> Bench {
    let (mut bench, paths) = listed_in(bench, &["Un", "Deux"]);
    bench.open(&[&paths[1]]);
    bench.stuck.store(true, Ordering::Relaxed);
    bench.change();
    bench.go_home();
    bench.window.run();
    bench
}

/// « Supprimer pour de bon » s'est coupé juste après avoir écrit sa marque, pour chaque fichier de la liste.
fn interrupt(bench: &Bench) {
    let marks = bench.folder.folders().versions;
    for line in bench.window.state().tabs().recents().all() {
        let path = line.path.to_str().unwrap().replace('\\', r"\\");
        let mark = format!(r#"{{"format":1,"path":"{path}","file":[7,{:?}]}}"#, [7_u8; 16]);
        std::fs::write(marks.join(format!("efface-{}.json", line.id())), mark).unwrap();
    }
}

/// Une fenêtre de cette taille, dans ce thème, et relancée pareille.
fn bench_of(size: [f32; 2], theme: Theme, high: bool, draws: bool) -> Bench {
    let build = move || {
        let builder = builder(theme, size, 1.0);
        #[cfg(windows)]
        let builder = if draws { builder.wgpu() } else { builder };
        #[cfg(not(windows))]
        let _ = draws;
        builder
    };
    let mut bench = Bench::with(build(), Sample::Empty);
    theme::set_contrast(&bench.window.ctx, high);
    (bench.remake, bench.high) = (Box::new(build), high);
    bench
}

/// Aux deux bouts, étroit et très large : une question tient dans la fenêtre avec ses boutons, le clavier est sur celui qui ne perd rien, et un message ne
/// sort pas.
#[test]
fn tout_tient_etroit_ou_tres_large() {
    for size in [[470.0, 540.0], [3440.0, 1440.0]] {
        for (name, act) in SCENES {
            let bench = act(bench_of(size, Theme::Light, false, false));
            let mut window = bench.window;
            window.run();
            let what = format!("{name} {size:?}");
            let whole = egui::Rect::from_min_size(egui::Pos2::ZERO, size.into());
            let nodes = window.root().children_recursive();
            let lines = nodes.filter(|node| node.accesskit_node().role() == Role::MenuItem);
            for node in lines {
                assert!(whole.contains_rect(node.rect()), "{what} {:?}", node.rect());
            }
            if asked_title(&window).is_some() {
                let safe = if name == "sans-corbeille" {
                    "Garder le fichier"
                } else {
                    "Annuler"
                };
                assert_eq!(focused(&window).as_deref(), Some(safe), "{what}");
                let danger = match name {
                    "sans-corbeille" => "Effacer le fichier",
                    "effacer-parti" => EMPTY,
                    _ => ERASE,
                };
                for button in [safe, danger] {
                    let rect = window.get_by_label(button).rect();
                    assert!(
                        whole.contains_rect(rect) && rect.height() > 20.0,
                        "{what} {button} {rect:?}"
                    );
                }
            }
        }
    }
}

#[cfg(windows)]
#[test]
#[ignore = "ne contrôle rien : à lancer avec --ignored pour regarder les images"]
fn ecrire_les_retraits() {
    let folder = std::env::var_os("KYFTOPO_CAPTURES").map(PathBuf::from).unwrap();
    let wanted = std::env::var("KYFTOPO_SCENE").unwrap_or_default();
    let turn = crate::images::TURN.lock();
    let _turn = turn.unwrap_or_else(std::sync::PoisonError::into_inner);
    std::fs::create_dir_all(&folder).unwrap();
    for (name, act) in SCENES {
        for size in [[470.0, 540.0], [1280.0, 800.0], [3440.0, 1440.0]] {
            for (look, theme, high) in [
                ("clair", Theme::Light, false),
                ("fonce", Theme::Dark, false),
                ("contraste", Theme::Dark, true),
            ] {
                let file = format!("retrait-{name}-{}-{look}", size[0]);
                if !file.contains(&wanted) {
                    continue;
                }
                let mut bench = act(bench_of(size, theme, high, true));
                bench.window.run();
                let image = bench.window.render().unwrap();
                image.save(folder.join(format!("{file}.png"))).unwrap();
            }
        }
    }
}
