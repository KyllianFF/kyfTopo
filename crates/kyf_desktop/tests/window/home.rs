//! L'accueil : commencer, retrouver un schéma récent, et le voir sans l'ouvrir. Tous les fichiers sont inventés.

use super::*;
use kyf_app::files::{Drawing, Past, Recent, ShelfJob, ShelfReply, VersionId, Whereabouts};
use kyf_app::samples::Template;

const DAY: u64 = 86_400;

/// Tant de jours avant aujourd'hui, à cette heure de Greenwich.
fn ago(days: u64, hour: u64, minute: u64) -> Duration {
    let today = TODAY.as_secs() / DAY;
    Duration::from_secs((today - days) * DAY + hour * 3600 + minute * 60)
}

/// Une ligne, et le modèle que son aperçu montre.
type Line = (Recent, Option<Sample>);

fn recent(folder: &str, name: &str, time: Duration, sample: Option<Sample>) -> Line {
    let path = PathBuf::from(format!(r"{folder}\{name}.kyftopo"));
    let recent = Recent {
        path,
        devices: sample.map(|sample| sample.document().devices().len()),
        modified: Some(time),
        seen: time,
        is_pinned: false,
        is_protected: false,
        whereabouts: if folder.starts_with(r"\\") {
            Whereabouts::Shared
        } else {
            Whereabouts::Here
        },
    };
    (recent, sample)
}

/// La liste de la planche 3A.
fn lines() -> Vec<Line> {
    const OWN: &str = r"C:\Users\camille\Documents\Schémas";
    let model = |template| Some(Sample::Template(template));
    let under = |folder: &str| format!(r"{OWN}\{folder}");
    let mut all = vec![
        recent(OWN, "Réseau du siège", ago(0, 9, 32), Some(Sample::Siege)),
        recent(OWN, "Plan salle B", ago(1, 17, 5), model(Template::DataCenter)),
        recent(
            &under("Modèles"),
            "Étage type",
            ago(7, 9, 0),
            model(Template::Floor),
        ),
        recent(
            &under("Agences"),
            "Atelier",
            ago(9, 9, 0),
            model(Template::SmallOffice),
        ),
        recent(
            &under("Agences"),
            "Site distant",
            ago(13, 9, 40),
            model(Template::RemoteSite),
        ),
        recent(
            r"\\serveur\plans",
            "Wi-Fi du bâtiment B",
            ago(16, 9, 0),
            model(Template::SmallOffice),
        ),
        recent(
            &under("Cours"),
            "Cours réseau",
            ago(19, 9, 0),
            model(Template::Lab),
        ),
        recent(&under("Agences"), "Agence sud", ago(20, 9, 0), None),
        recent(OWN, "Ancien réseau", ago(28, 9, 0), model(Template::Lab)),
    ];
    (all[0].0.is_pinned, all[1].0.is_pinned) = (true, true);
    all[7].0.whereabouts = Whereabouts::Online;
    all[8].0.whereabouts = Whereabouts::Missing(false);
    all
}

/// Le vrai disque, avec des récents inventés.
struct Shelved {
    disks: Disks,
    lines: Arc<Mutex<Vec<Line>>>,
    asked: Arc<Mutex<Vec<&'static str>>>,
    replies: VecDeque<Reply>,
}

impl Store for Shelved {
    fn send(&mut self, demand: Demand) {
        let mut asked = self.asked.lock().unwrap();
        let Demand::Shelf(job) = demand else {
            if let Demand::File(_, FileJob::Open(_)) = &demand {
                asked.push("ouvrir");
            }
            Disks::send(&self.disks, demand);
            return;
        };
        let mut lines = self.lines.lock().unwrap();
        let is_changed = matches!(job, ShelfJob::Pin(..));
        match job {
            ShelfJob::Pin(id, is_pinned) => {
                asked.push("épingler");
                for (line, _) in lines.iter_mut().filter(|(line, _)| line.id() == id) {
                    line.is_pinned = is_pinned;
                }
            }
            ShelfJob::Forget(id) => {
                asked.push("retirer");
                lines.retain(|(line, _)| line.id() != id);
            }
            ShelfJob::Follow(id, _) => {
                asked.push("suivre");
                lines.retain(|(line, _)| line.id() != id);
            }
            ShelfJob::Preview(id) => {
                asked.push("aperçu");
                let line = lines.iter().find(|(line, _)| line.id() == id).unwrap();
                let drawing = line.1.map(|sample| {
                    let (session, taken) = (Session::new(sample.document()), line.0.modified.unwrap());
                    Box::new(Drawing { session, taken })
                });
                self.replies
                    .push_back(Reply::Shelf(ShelfReply::Preview(id, drawing)));
            }
            ShelfJob::Recents => {
                asked.push("récents");
                self.replies.push_back(answer(&mut lines));
            }
            ShelfJob::Versions(work, _) => {
                asked.push("versions");
                self.replies
                    .push_back(Reply::Shelf(ShelfReply::Versions(work, versions())));
            }
            job => self.replies.extend(job.nowhere().map(Reply::Shelf)),
        }
        if is_changed {
            self.replies.push_back(answer(&mut lines));
        }
    }

    fn receive(&mut self) -> Option<Reply> {
        self.replies.pop_front().or_else(|| Disks::receive(&self.disks))
    }

    fn finish(self: Box<Self>, limit: Duration, late: &mut dyn FnMut(Reply) -> Vec<Demand>) {
        assert!(self.disks.finish(limit * 10, late));
    }
}

/// La liste, les épinglés d'abord.
fn answer(lines: &mut [Line]) -> Reply {
    lines.sort_by_key(|(line, _)| (!line.is_pinned, std::cmp::Reverse(line.seen)));
    Reply::Shelf(ShelfReply::Recents(
        lines.iter().map(|(line, _)| line.clone()).collect(),
    ))
}

/// La fenêtre, et ce que l'accueil a demandé.
struct Hall {
    bench: Bench,
    lines: Arc<Mutex<Vec<Line>>>,
}

impl Hall {
    /// kyfTopo vient d'être lancé, avec ces récents.
    fn new(size: [f32; 2], lines: Vec<Line>) -> Self {
        Self::with(builder(Theme::Light, size, 1.0), lines)
    }

    fn with(builder: HarnessBuilder<App>, lines: Vec<Line>) -> Self {
        let mut bench = Bench::with(builder, Sample::Empty);
        let folder = Folder::new();
        let lines = Arc::new(Mutex::new(lines));
        bench.asked = Arc::default();
        let store = Shelved {
            disks: Disks::start(folder.folders(), || {}).unwrap(),
            lines: Arc::clone(&lines),
            asked: Arc::clone(&bench.asked),
            replies: VecDeque::new(),
        };
        let app = App::bare("Carte d'essai".to_owned());
        let mut app = app.with_outside(Box::new(store), Box::new(bench.planned.clone()));
        app.set_today(TODAY);
        app.see_versions();
        app.launch(Vec::new());
        *bench.window.state_mut() = app;
        bench.folder = folder;
        bench.window.run();
        Self { bench, lines }
    }
}

impl Bench {
    fn click(&mut self, at: egui::Pos2) {
        self.window.event(Event::PointerMoved(at));
        self.window.step();
        for pressed in [true, false] {
            self.window.event(Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            });
        }
        self.window.step();
    }

    /// Va sur cette ligne au clavier.
    fn go_to(&mut self, name: &str) {
        self.key(CONTROL, Key::F);
        self.key(Modifiers::NONE, Key::ArrowDown);
        for _ in 0..names(&self.window).len() {
            if focused(&self.window).is_some_and(|label| label.starts_with(name)) {
                return;
            }
            self.key(Modifiers::NONE, Key::ArrowDown);
        }
        let last = focused(&self.window).unwrap_or_default();
        assert!(last.starts_with(name), "pas de ligne {name}");
    }

    /// Laisse la souris sur cette ligne, ce temps-là.
    fn rest_on(&mut self, name: &str, seconds: f32) {
        let at = row(&self.window, name).center();
        self.window.event(Event::PointerMoved(at));
        wait(&mut self.window, seconds);
    }
}

/// La place d'une ligne de la liste.
#[track_caller]
fn row(window: &Window, name: &str) -> egui::Rect {
    let nodes = window.root().children_recursive();
    let mut rows = nodes.filter(|node| node.accesskit_node().role() == Role::ListBoxOption);
    let row = rows.find(|node| {
        node.accesskit_node()
            .label()
            .is_some_and(|label| label.starts_with(name))
    });
    row.unwrap().rect()
}

/// Le nom de la ligne dont l'aperçu se voit.
fn peeked(window: &Window) -> Option<String> {
    let nodes = window.root().children_recursive();
    let labels = nodes.filter_map(|node| node.accesskit_node().label());
    let mut names = labels.filter_map(|label| {
        let name = label.strip_prefix("Aperçu de «\u{a0}")?;
        Some(name.strip_suffix("\u{a0}»")?.to_owned())
    });
    names.next()
}

/// Ce que l'accueil a demandé au disque depuis la dernière fois.
fn asked(bench: &Bench) -> Vec<&'static str> {
    std::mem::take(&mut bench.asked.lock().unwrap())
}

/// Où sont les noms des lignes, dans l'ordre.
fn names(window: &Window) -> Vec<String> {
    let nodes = window.root().children_recursive();
    let rows = nodes.filter(|node| node.accesskit_node().role() == Role::ListBoxOption);
    let labels = rows.filter_map(|node| node.accesskit_node().label());
    labels
        .map(|label| label.split(", ").next().unwrap().to_owned())
        .collect()
}

fn hall() -> Hall {
    Hall::new([960.0, 640.0], lines())
}

/// Lancé sans fichier, kyfTopo montre l'accueil, le clavier sur « Nouveau schéma ». Aucun fichier n'est ouvert, aucun aperçu n'est lu.
#[test]
fn le_lancement_montre_l_accueil() {
    let hall = hall();
    let bench = &hall.bench;
    assert!(bench.window.state().is_home());
    assert_eq!(focused(&bench.window).as_deref(), Some("Nouveau schéma"));
    assert_eq!(asked(bench), ["récents"]);
    let all = names(&bench.window);
    assert_eq!(all[..3], ["Réseau du siège", "Plan salle B", "Étage type"]);
    assert!(shows(&bench.window, r"Documents\Schémas\Modèles"));
    assert!(!shows(&bench.window, "camille"));
}

/// Le tour au clavier : commencer, les modèles, chercher, puis la liste, où Tab ne s'arrête qu'une fois et son bouton une autre.
#[test]
fn le_tour_au_clavier() {
    let Hall { mut bench, .. } = hall();
    let mut seen = Vec::new();
    for _ in 0..13 {
        seen.extend(focused(&bench.window));
        bench.key(Modifiers::NONE, Key::Tab);
    }
    let start = ["Nouveau schéma", "Ouvrir un fichier…", "Importer draw.io…"];
    assert_eq!(seen[..3], start);
    assert_eq!(
        seen[3],
        "Partir du modèle «\u{a0}Petit bureau\u{a0}»".replace('\u{a0}', " ")
    );
    assert_eq!(seen[9], "Chercher un schéma");
    assert!(seen[10].starts_with("Réseau du siège, épinglé"), "{seen:?}");
    assert_eq!(seen[11], "Autres actions sur «\u{a0}Réseau du siège\u{a0}»");
    assert_eq!(seen[12], start[0], "{seen:?}");
}

/// Une demi-seconde sur une ligne ouvre l'aperçu ; de l'une à l'autre, il suit sans attendre. Il est lu sur ce poste, une fois.
#[test]
fn l_apercu_suit_la_souris() {
    let Hall { mut bench, .. } = hall();
    asked(&bench);
    bench.rest_on("Plan salle B", 0.3);
    assert_eq!(peeked(&bench.window), None);
    assert!(asked(&bench).is_empty());
    wait(&mut bench.window, 0.3);
    assert_eq!(peeked(&bench.window).as_deref(), Some("Plan salle B"));
    assert!(shows(&bench.window, "10 équipements · modifié hier à"));
    bench.rest_on("Étage type", 0.1);
    assert_eq!(peeked(&bench.window).as_deref(), Some("Étage type"));
    bench.rest_on("Plan salle B", 0.1);
    assert_eq!(asked(&bench), ["aperçu", "aperçu"]);
    // On peut aller dessus : il reste.
    let place = bench.window.get_by_label_contains("Aperçu de «").rect();
    bench.window.event(Event::PointerMoved(place.center()));
    wait(&mut bench.window, 1.0);
    assert_eq!(peeked(&bench.window).as_deref(), Some("Plan salle B"));
    // Ailleurs, il s'en va.
    bench.window.event(Event::PointerMoved(pos2(700.0, 630.0)));
    wait(&mut bench.window, 1.0);
    assert_eq!(peeked(&bench.window), None);
    // Et plus rien ne se redessine.
    bench.window.run();
}

/// Un clic sur l'aperçu ouvre le schéma. Un partage n'est jamais lu avant.
#[test]
fn un_clic_sur_l_apercu_ouvre() {
    let Hall { mut bench, .. } = hall();
    asked(&bench);
    bench.rest_on("Wi-Fi", 0.7);
    assert!(shows(&bench.window, "Le fichier a pu changer."));
    assert_eq!(asked(&bench), ["aperçu"]);
    let place = bench.window.get_by_label_contains("Aperçu de «").rect();
    bench.click(place.center());
    bench.window.step();
    assert_eq!(asked(&bench), ["ouvrir"]);
}

/// Au clavier : les flèches mènent d'une ligne à l'autre, l'aperçu suit, Échap le ferme et la recherche se garde.
#[test]
fn l_apercu_au_clavier() {
    let Hall { mut bench, .. } = hall();
    bench.key(CONTROL, Key::F);
    assert_eq!(focused(&bench.window).as_deref(), Some("Chercher un schéma"));
    letters(&mut bench.window, "etage");
    bench.window.run();
    assert_eq!(names(&bench.window), ["Étage type"]);
    bench.key(Modifiers::NONE, Key::ArrowDown);
    wait(&mut bench.window, 0.7);
    assert_eq!(peeked(&bench.window).as_deref(), Some("Étage type"));
    bench.key(Modifiers::NONE, Key::Escape);
    wait(&mut bench.window, 1.0);
    assert_eq!(peeked(&bench.window), None);
    assert_eq!(names(&bench.window).len(), 1);
    // Sans aperçu, Échap vide la recherche ; ensuite, il ne fait rien.
    for _ in 0..2 {
        bench.key(Modifiers::NONE, Key::Escape);
        bench.window.run();
        assert_eq!(names(&bench.window).len(), 9);
        assert!(bench.window.state().is_home());
        assert!(focused(&bench.window).unwrap().starts_with("Étage type"));
    }
    bench.key(Modifiers::NONE, Key::ArrowUp);
    wait(&mut bench.window, 0.7);
    assert_eq!(peeked(&bench.window).as_deref(), Some("Plan salle B"));
    bench.key(Modifiers::NONE, Key::End);
    wait(&mut bench.window, 0.2);
    assert_eq!(peeked(&bench.window).as_deref(), Some("Ancien réseau"));
    // Tab va au bouton de la ligne, puis dans l'aperçu.
    let mut seen = Vec::new();
    for _ in 0..3 {
        bench.key(Modifiers::NONE, Key::Tab);
        seen.extend(focused(&bench.window));
    }
    assert!(seen.iter().any(|name| name == "Chercher le fichier…"), "{seen:?}");
    assert_eq!(peeked(&bench.window).as_deref(), Some("Ancien réseau"));
}

/// Rien ne correspond : c'est dit, et un bouton efface la recherche.
#[test]
fn une_recherche_vide_se_dit() {
    for size in [[470.0, 540.0], [960.0, 640.0]] {
        let Hall { mut bench, .. } = Hall::new(size, lines());
        bench.key(CONTROL, Key::F);
        letters(&mut bench.window, "zzz");
        bench.window.run();
        assert!(names(&bench.window).is_empty());
        assert!(shows(&bench.window, "Aucun schéma trouvé."));
        let buttons = bench.window.query_all_by_label("Effacer la recherche");
        let button = buttons.last().unwrap();
        button.click();
        bench.window.run();
        assert_eq!(names(&bench.window).len(), 9);
        assert_eq!(focused(&bench.window).as_deref(), Some("Chercher un schéma"));
    }
}

/// Le menu d'une ligne : le bouton, le clic droit et Maj+F10 donnent le même. Il ferme l'aperçu.
#[test]
fn le_menu_d_une_ligne() {
    let Hall { mut bench, .. } = hall();
    let menu = |bench: &Bench| -> Vec<String> {
        let nodes = bench.window.root().children_recursive();
        let lines = nodes.filter(|node| node.accesskit_node().role() == Role::MenuItem);
        lines.filter_map(|node| node.accesskit_node().label()).collect()
    };
    let wanted = [
        "Ouvrir",
        "Ne plus épingler",
        "Copier le chemin",
        "Ouvrir son dossier",
        "Retirer de la liste",
        "Mettre à la Corbeille",
        "Supprimer pour de bon…",
    ];
    bench.rest_on("Plan salle B", 0.8);
    let name = "Autres actions sur «\u{a0}Plan salle B\u{a0}»";
    bench.window.get_by_label(name).click();
    bench.window.run();
    assert_eq!(menu(&bench), wanted);
    assert_eq!(peeked(&bench.window), None);
    bench.key(Modifiers::NONE, Key::Escape);
    bench.window.run();
    assert!(menu(&bench).is_empty());
    assert!(focused(&bench.window).unwrap().starts_with("Plan salle B"));
    bench.key(Modifiers::SHIFT, Key::F10);
    bench.window.run();
    assert_eq!(menu(&bench), wanted);
    bench.key(Modifiers::NONE, Key::Escape);
    bench.window.run();
    let at = row(&bench.window, "Ancien réseau").center();
    bench.window.event(Event::PointerMoved(at));
    for pressed in [true, false] {
        bench.window.event(Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Secondary,
            pressed,
            modifiers: Modifiers::NONE,
        });
    }
    bench.window.run();
    let gone = [
        "Chercher le fichier…",
        "Épingler en haut",
        "Copier le chemin",
        "Ouvrir son dossier",
        "Retirer de la liste",
    ];
    assert_eq!(menu(&bench), gone);
    bench.window.get_by_label("Épingler en haut").click();
    bench.window.run();
    assert_eq!(names(&bench.window)[2], "Ancien réseau");
}

/// Suppr retire la ligne, pas le fichier. Le clavier passe à la suivante, et « Annuler » la rend avec le clavier.
#[test]
fn retirer_de_la_liste() {
    let Hall { mut bench, lines } = hall();
    asked(&bench);
    bench.go_to("Plan salle B");
    bench.key(Modifiers::NONE, Key::Delete);
    bench.window.run();
    assert_eq!(names(&bench.window).len(), 8);
    assert!(focused(&bench.window).unwrap().starts_with("Étage type"));
    assert!(message(&bench.window).contains("retiré de la liste. Le fichier n'a pas changé."));
    bench.window.get_by_label("Annuler").click();
    bench.window.run();
    assert_eq!(names(&bench.window).len(), 9);
    assert!(focused(&bench.window).unwrap().starts_with("Plan salle B"));
    assert!(!asked(&bench).contains(&"retirer"));
    // Le dernier : le clavier va au précédent. Le message parti, la ligne l'est pour de bon.
    bench.key(Modifiers::NONE, Key::End);
    bench.key(Modifiers::NONE, Key::Delete);
    bench.window.run();
    assert!(focused(&bench.window).unwrap().starts_with("Agence sud"));
    assert_eq!(lines.lock().unwrap().len(), 9);
    // La souris est restée sur le message d'avant : il l'attend.
    bench.window.event(Event::PointerMoved(pos2(20.0, 620.0)));
    wait(&mut bench.window, 8.0);
    bench.window.run();
    assert_eq!(lines.lock().unwrap().len(), 8);
    // La croix aussi le décide.
    bench.key(Modifiers::NONE, Key::Delete);
    bench.window.run();
    close(&mut bench.window);
    bench.window.run_steps(5);
    assert_eq!(lines.lock().unwrap().len(), 7);
}

/// Un fichier parti se cherche : la fenêtre de Windows s'ouvre où il était, et la ligne suit celui que l'on montre.
#[test]
fn un_fichier_introuvable_se_cherche() {
    let Hall { mut bench, lines } = hall();
    let path = bench.file("Retrouve.kyftopo", template(1));
    bench.plan(&[&path]);
    let at = row(&bench.window, "Ancien réseau").center();
    bench.click(at);
    bench.until("l'ouvrir", |window| !window.state().is_home());
    let folder = PathBuf::from(r"C:\Users\camille\Documents\Schémas");
    assert_eq!(*bench.planned.wanted.lock().unwrap(), [Wanted::One(Some(folder))]);
    assert_eq!(bench.names(), ["Retrouve"]);
    assert_eq!(lines.lock().unwrap().len(), 8);
}

/// Avec le vrai disque : un fichier ouvert arrive en tête des récents, son aperçu se lit sans lui, et tout est là au lancement suivant.
#[test]
fn les_recents_du_vrai_disque() {
    let mut bench = Bench::new();
    let path = bench.file("Siege.kyftopo", template(1));
    bench.open(&[&path]);
    let line = |window: &Window| names(window) == ["Siege"];
    bench.window.get_by_label("Accueil").click();
    bench.until("sa ligne", line);
    bench.window.run();
    // Le clavier est sur la ligne du schéma d'où l'on vient. Son onglet est ouvert : Entrée y retourne.
    assert!(focused(&bench.window).unwrap().starts_with("Siege, ouvert"));
    bench.key(Modifiers::NONE, Key::Enter);
    bench.window.run();
    assert!(!bench.window.state().is_home());
    assert_eq!(bench.names(), ["Siege"]);
    bench.crash(Vec::new());
    bench.until("sa ligne", line);
    bench.window.run();
    bench.rest_on("Siege", 0.7);
    bench.until("l'aperçu", |window| shows(window, "10 équipements · modifié"));
    assert!(!shows(&bench.window, "Pas d'aperçu sur ce poste"));
    // Parti sans que l'on sache où : la ligne le dit, et garde son dernier dessin.
    std::fs::remove_file(&path).unwrap();
    bench.crash(Vec::new());
    bench.until("introuvable", |window| shows(window, "Fichier introuvable"));
    bench.window.run();
    bench.rest_on("Siege", 0.7);
    bench.until("l'aperçu", |window| {
        shows(window, "Voici son dernier dessin connu.")
    });
    // Retiré, il ne revient pas au lancement suivant.
    bench.window.get_by_label("Retirer de la liste").click();
    bench.window.run();
    assert!(shows(&bench.window, "Aucun schéma pour l'instant"));
    bench.window.event(Event::PointerMoved(pos2(5.0, 5.0)));
    wait(&mut bench.window, 8.0);
    bench.crash(Vec::new());
    bench.until("la liste lue", |window| {
        window.state().tabs().recents().is_known()
    });
    bench.window.run();
    assert!(shows(&bench.window, "Aucun schéma pour l'instant"));
}

/// Un modèle, un schéma vide, un fichier : chacun quitte l'accueil. « ← » y ramène, et le schéma reste ouvert.
#[test]
fn quitter_l_accueil_et_y_revenir() {
    let Hall { mut bench, .. } = hall();
    bench.window.get_by_label("Partir du modèle « Étage »").click();
    bench.window.run();
    assert!(!bench.window.state().is_home());
    assert_eq!(*bench.window.state().session().document(), template(1));
    bench.window.get_by_label("Accueil").click();
    bench.window.run();
    assert!(bench.window.state().is_home());
    assert_eq!(bench.names().len(), 1);
    // Aucun onglet n'est marqué. Un clic sur le sien y revient ; Ctrl+Tab aussi.
    let marked = |window: &Window| {
        let mut nodes = window.root().children_recursive();
        nodes.any(|node| {
            let node = node.accesskit_node();
            node.role() == Role::Tab && node.is_selected() == Some(true)
        })
    };
    assert!(!marked(&bench.window));
    // Ce qui enregistre, ferme ou défait n'a pas cours ici.
    for (modifiers, key) in [
        (CONTROL, Key::S),
        (CONTROL, Key::W),
        (CONTROL, Key::Z),
        (Modifiers::NONE, Key::Delete),
    ] {
        bench.key(modifiers, key);
    }
    bench.window.run();
    assert!(bench.window.state().is_home());
    assert_eq!(bench.names().len(), 1);
    assert!(bench.planned.wanted.lock().unwrap().is_empty());
    bench.key(CONTROL, Key::Tab);
    assert!(!bench.window.state().is_home());
    assert!(marked(&bench.window));
    bench.window.get_by_label("Accueil").click();
    bench.window.run();
    bench.key(CONTROL, Key::N);
    assert!(!bench.window.state().is_home());
    assert_eq!(bench.names().len(), 2);
}

/// Le premier lancement, et tant que la liste n'est pas lue.
#[test]
fn le_premier_lancement() {
    let Hall { mut bench, .. } = Hall::new([470.0, 540.0], Vec::new());
    assert!(shows(&bench.window, "Aucun schéma pour l'instant"));
    assert_eq!(focused(&bench.window).as_deref(), Some("Nouveau schéma"));
    let screen = bench.window.ctx.content_rect();
    for name in [
        "Nouveau schéma",
        "Depuis un modèle…",
        "Importer draw.io…",
        "Ouvrir un fichier…",
    ] {
        let place = bench.window.get_by_role_and_label(Role::Button, name).rect();
        assert!(screen.contains_rect(place), "{name}");
    }
    bench.window.get_by_label("Depuis un modèle…").click();
    bench.window.run();
    bench
        .window
        .get_by_role_and_label(Role::MenuItem, "Étage")
        .click();
    bench.window.run();
    assert_eq!(*bench.window.state().session().document(), template(1));
    // Sans réponse du disque, rien ne dit que la liste est vide.
    let app = App::bare("Carte d'essai".to_owned());
    let mut app = app.with_outside(Box::new(Silence), Box::new(Planned::default()));
    app.launch(Vec::new());
    let window = open(builder(Theme::Light, [960.0, 640.0], 1.0), app);
    assert!(window.state().is_home());
    assert!(!shows(&window, "Aucun schéma"));
}

/// Un disque qui ne répond pas.
struct Silence;

impl Store for Silence {
    fn send(&mut self, _: Demand) {}

    fn receive(&mut self) -> Option<Reply> {
        None
    }

    fn finish(self: Box<Self>, _: Duration, _: &mut dyn FnMut(Reply) -> Vec<Demand>) {}
}

/// À toutes les tailles, rien ne sort de l'écran, et l'aperçu ne couvre ni sa ligne, ni la recherche, ni les trois boutons.
#[test]
fn l_apercu_ne_couvre_rien_d_utile() {
    for size in [
        [470.0, 540.0],
        [619.0, 540.0],
        [620.0, 540.0],
        [879.0, 600.0],
        [960.0, 540.0],
        [1363.0, 700.0],
        [1440.0, 640.0],
        [3440.0, 1440.0],
    ] {
        let Hall { mut bench, .. } = Hall::new(size, lines());
        let screen = bench.window.ctx.content_rect();
        for name in names(&bench.window) {
            bench.go_to(&name);
            wait(&mut bench.window, 0.7);
            assert_eq!(peeked(&bench.window).as_deref(), Some(&*name), "{size:?}");
            let label = format!("Aperçu de «\u{a0}{name}\u{a0}»");
            let place = bench.window.get_by_label(&label).rect();
            assert!(screen.contains_rect(place), "{size:?} {name} {place:?}");
            let place = place.shrink(1.0);
            assert!(!place.intersects(row(&bench.window, &name)), "{size:?} {name}");
            let field = bench.window.get_by_label("Chercher un schéma").rect();
            assert!(!place.intersects(field), "{size:?} {name}");
            let new = bench
                .window
                .get_by_role_and_label(Role::Button, "Nouveau schéma")
                .rect();
            assert!(!place.intersects(new), "{size:?} {name}");
        }
    }
}

/// Les versions de la planche 3D.
fn versions() -> Vec<Past> {
    let past = |rank: u8, taken: Duration, devices: usize| Past {
        id: VersionId::of(&[rank]),
        taken,
        reason: None,
        devices: Some(devices),
    };
    vec![
        past(0, ago(0, 9, 20), 13),
        past(1, ago(0, 8, 5), 13),
        past(2, ago(0, 7, 12), 13),
        past(3, ago(1, 17, 40), 12),
        past(4, ago(7, 9, 0), 12),
    ]
}

impl Bench {
    /// Ouvre ce fichier, puis ses versions, par le menu.
    fn history(&mut self) {
        let path = self.file("Siege.kyftopo", template(4));
        self.open(&[&path]);
        self.window.get_by_label("Autres commandes").click();
        self.window.run();
        self.window.get_by_label("Versions précédentes…").click();
        self.window.run();
    }
}

/// Un schéma sans fichier que l'on ferme se retrouve en tête, avec le clavier ; trois au plus, puis une ligne montre les autres.
#[test]
fn les_schemas_sans_fichier_en_tete() {
    let Hall { mut bench, .. } = hall();
    for rank in 0..5 {
        bench.key(CONTROL, Key::N);
        bench.start_from(template(rank));
        bench.change();
        bench.key(CONTROL, Key::W);
        bench.until("fermer", |window| window.state().is_home());
        bench.window.run();
        assert!(
            focused(&bench.window)
                .unwrap()
                .contains(", Pas encore de fichier, ")
        );
    }
    assert_eq!(names(&bench.window).len(), 3 + 9);
    assert_eq!(names(&bench.window)[0], "Nouveau schéma 5");
    bench.window.get_by_label("2 autres sans fichier").click();
    bench.window.run();
    assert_eq!(names(&bench.window).len(), 5 + 9);
    assert!(bench.window.query_by_label("2 autres sans fichier").is_none());
    // Le menu n'a que ce qui a un sens sans fichier.
    bench.go_to("Nouveau schéma 5");
    bench.key(Modifiers::SHIFT, Key::F10);
    bench.window.run();
    assert!(bench.window.query_by_label("Écarter").is_some());
    assert!(bench.window.query_by_label("Copier le chemin").is_none());
    bench.window.get_by_label("Ouvrir").click();
    bench.window.run();
    assert!(!bench.window.state().is_home());
    assert_eq!(*bench.window.state().session().document(), {
        let mut session = Session::new(template(4));
        let objects = vec![session.document().devices()[0].id.clone()];
        let by = Position { x: 20.0, y: 0.0 };
        session.play(&Command::Move { objects, by }).unwrap().unwrap();
        session.document().clone()
    });
}

/// L'écran des versions : le clavier sur « Maintenant », les barres parties. Échap rend le schéma, à la même place de son plan.
#[test]
fn l_ecran_des_versions() {
    for size in [[470.0, 540.0], [759.0, 600.0], [760.0, 600.0], [1440.0, 900.0]] {
        let Hall { mut bench, .. } = Hall::new(size, lines());
        bench.window.run();
        let path = bench.file("Siege.kyftopo", template(4));
        bench.open(&[&path]);
        let view = bench.window.state().session().view();
        let before = bench.window.state().session().document().clone();
        bench.window.get_by_label("Autres commandes").click();
        bench.window.run();
        bench.window.get_by_label("Versions précédentes…").click();
        bench.window.run();
        assert!(focused(&bench.window).unwrap().ends_with("Maintenant"));
        assert_eq!(names(&bench.window).len(), 6);
        assert!(bench.window.query_by_label("Ajouter").is_none());
        for name in ["Aujourd'hui", "Plus tôt", "12 équipements"] {
            assert!(shows(&bench.window, name), "{name}");
        }
        // Rien ne modifie le schéma d'ici.
        for key in [Key::Delete, Key::A] {
            bench.key(Modifiers::NONE, key);
        }
        bench.key(CONTROL, Key::A);
        bench.key(Modifiers::NONE, Key::Escape);
        bench.window.run();
        assert!(names(&bench.window).is_empty());
        assert!(bench.window.query_by_label("Ajouter").is_some());
        assert_eq!(*bench.window.state().session().document(), before);
        assert_eq!(bench.window.state().session().view(), view, "{size:?}");
    }
}

/// Aller à l'accueil ou changer d'onglet ferme l'écran, et rend aussi sa vue au schéma.
#[test]
fn quitter_les_versions_autrement() {
    let Hall { mut bench, .. } = hall();
    bench.history();
    assert_eq!(names(&bench.window).len(), 6);
    bench.key(CONTROL, Key::N);
    bench.window.run();
    assert!(names(&bench.window).is_empty());
    bench.key(CONTROL, Key::Tab);
    bench.window.run();
    assert!(names(&bench.window).is_empty());
    assert!(bench.window.query_by_label("Ajouter").is_some());
}

mod images {
    use super::*;
    use std::sync::PoisonError;

    #[test]
    #[ignore = "ne contrôle rien : à lancer avec --ignored pour regarder les images"]
    fn ecrire_l_accueil() {
        let folder = std::env::var_os("KYFTOPO_CAPTURES").map(PathBuf::from).unwrap();
        let _turn = crate::images::TURN.lock().unwrap_or_else(PoisonError::into_inner);
        std::fs::create_dir_all(&folder).unwrap();
        let wanted = std::env::var("KYFTOPO_SCENE").unwrap_or_default();
        type Act = fn(&mut Bench);
        let scenes: [(&str, Act); 9] = [
            ("h1-liste", |_| {}),
            ("h2-apercu", |bench| bench.rest_on("Plan salle B", 0.8)),
            ("h3-introuvable", |bench| bench.rest_on("Ancien réseau", 0.8)),
            ("h4-partage", |bench| bench.rest_on("Wi-Fi", 0.8)),
            ("h5-sans-dessin", |bench| bench.rest_on("Agence sud", 0.8)),
            ("h8-brouillons", |bench| {
                for rank in 0..5 {
                    bench.key(CONTROL, Key::N);
                    bench.start_from(template(rank));
                    bench.change();
                    bench.key(CONTROL, Key::W);
                    bench.until("fermer", |window| window.state().is_home());
                }
                bench.window.run();
                bench.rest_on("Nouveau schéma", 0.8);
            }),
            ("v1-versions", Bench::history),
            ("v2-regarder", |bench| {
                bench.history();
                bench.window.event(Event::PointerMoved(pos2(5.0, 200.0)));
                for _ in 0..2 {
                    bench.key(Modifiers::NONE, Key::ArrowDown);
                    bench.window.run();
                }
            }),
            ("h6-menu", |bench| {
                let name = "Autres actions sur «\u{a0}Plan salle B\u{a0}»";
                bench.window.get_by_label(name).click();
            }),
        ];
        let sizes = [[470.0, 640.0], [960.0, 640.0], [1440.0, 640.0], [3440.0, 1440.0]];
        let looks = [
            ("clair", Theme::Light, false),
            ("fonce", Theme::Dark, false),
            ("contraste", Theme::Dark, true),
        ];
        for (name, act) in scenes {
            for size in sizes {
                for (look, theme, high) in looks {
                    let file = format!("{name}-{}-{look}", size[0]);
                    if !file.contains(&wanted) {
                        continue;
                    }
                    let mut bench = Hall::with(builder(theme, size, 1.0).wgpu(), lines()).bench;
                    theme::set_contrast(&bench.window.ctx, high);
                    settle(&mut bench.window);
                    act(&mut bench);
                    bench.window.run();
                    wait(&mut bench.window, 0.3);
                    let image = bench.window.render().unwrap();
                    image.save(folder.join(format!("{file}.png"))).unwrap();
                }
            }
        }
        for size in [[470.0, 640.0], [1280.0, 800.0]] {
            let file = format!("h7-premier-{}", size[0]);
            if file.contains(&wanted) {
                let mut bench = Hall::with(builder(Theme::Light, size, 1.0).wgpu(), Vec::new()).bench;
                settle(&mut bench.window);
                let image = bench.window.render().unwrap();
                image.save(folder.join(format!("{file}.png"))).unwrap();
            }
        }
    }
}
