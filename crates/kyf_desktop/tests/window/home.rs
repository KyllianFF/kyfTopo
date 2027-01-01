//! L'accueil : commencer, retrouver un schéma récent, et le voir sans l'ouvrir. Tous les fichiers sont inventés.

use super::*;
use kyf_app::files::{Drawing, Past, Recent, RecentId, ShelfJob, ShelfReply, VersionId, Whereabouts};
use kyf_app::samples::Template;

#[path = "past.rs"]
mod past;
#[path = "removing.rs"]
mod removing;
#[path = "steady.rs"]
mod steady;

const DAY: u64 = 86_400;

/// Tant de jours avant aujourd'hui, à cette heure de Greenwich.
fn ago(days: u64, hour: u64, minute: u64) -> Duration {
    let today = TODAY.as_secs() / DAY;
    Duration::from_secs((today - days) * DAY + hour * 3600 + minute * 60)
}

/// Une ligne, et le modèle que son aperçu montre.
type Line = (Recent, Option<Sample>);

fn recent(folder: &str, name: &str, time: Duration, sample: Option<Sample>) -> Line {
    let path = Path::new(folder).join(format!("{name}.kyftopo"));
    let recent = Recent {
        id: RecentId::of(&path),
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
    disks: Binned,
    lines: Arc<Mutex<Vec<Line>>>,
    asked: Arc<Mutex<Vec<&'static str>>>,
    replies: VecDeque<Reply>,
    /// Les versions ne sont pas encore comptées.
    counts_late: Arc<AtomicBool>,
    /// Une autre fenêtre de kyfTopo a changé la liste : elle se relit.
    is_fresh: Arc<AtomicBool>,
}

impl Store for Shelved {
    fn send(&mut self, demand: Demand) {
        let mut asked = self.asked.lock().unwrap();
        let Demand::Shelf(job) = demand else {
            if let Demand::File(_, FileJob::Open(_)) = &demand {
                asked.push("ouvrir");
            }
            self.disks.send(demand);
            return;
        };
        let mut lines = self.lines.lock().unwrap();
        let mut is_changed = matches!(job, ShelfJob::Pin(..));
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
            ShelfJob::Move { ref old, .. } => {
                asked.push("suivre");
                lines.retain(|(line, _)| line.id() != RecentId::of(old));
                self.replies.extend(job.nowhere().map(Reply::Shelf));
                is_changed = true;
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
                let mut all = versions();
                all.iter_mut().for_each(|line| line.devices = None);
                self.replies
                    .push_back(Reply::Shelf(ShelfReply::Versions(work, Ok(all))));
            }
            // Comme pour de vrai, les équipements arrivent après la liste.
            ShelfJob::Count(work, _, ids) => {
                let counts = ids.iter().map(|id| (*id, past(*id).devices().len())).collect();
                self.replies
                    .push_back(Reply::Shelf(ShelfReply::Counted(work, counts)));
            }
            ShelfJob::Look(work, _, id) => {
                asked.push("regarder");
                let seen = Box::new((Session::new(past(id)), Default::default()));
                self.replies
                    .push_back(Reply::Shelf(ShelfReply::Looked(work, id, Ok(seen))));
            }
            job => self.replies.extend(job.nowhere().map(Reply::Shelf)),
        }
        if is_changed {
            self.replies.push_back(answer(&mut lines));
        }
    }

    fn receive(&mut self) -> Option<Reply> {
        if self.is_fresh.swap(false, Ordering::Relaxed) {
            return Some(answer(&mut self.lines.lock().unwrap()));
        }
        let is_late = self.counts_late.load(Ordering::Relaxed);
        let is_there = |reply: &Reply| !is_late || !matches!(reply, Reply::Shelf(ShelfReply::Counted(..)));
        let rank = self.replies.iter().position(is_there);
        let reply = rank.and_then(|rank| self.replies.remove(rank));
        reply.or_else(|| self.disks.receive())
    }

    fn finish(self: Box<Self>, limit: Duration, late: &mut dyn FnMut(Reply) -> Vec<Demand>) {
        Box::new(self.disks).finish(limit, late);
    }
}

/// Ce que contient cette version.
fn past(id: VersionId) -> Document {
    let line = versions().into_iter().find(|line| line.id == id).unwrap();
    let document = Sample::Siege.document();
    let excess = document.devices().len() - line.devices.unwrap();
    let objects = document.devices().iter().rev().take(excess);
    let objects = objects.map(|device| device.id.clone()).collect();
    let mut session = Session::new(document);
    session.play(&Command::Delete { objects }).unwrap();
    session.document().clone()
}

/// La liste, les épinglés d'abord.
fn answer(lines: &mut [Line]) -> Reply {
    lines.sort_by_key(|(line, _)| (!line.is_pinned, std::cmp::Reverse(line.seen)));
    Reply::Shelf(ShelfReply::Recents(
        lines.iter().map(|(line, _)| line.clone()).collect(),
    ))
}

/// La fenêtre, et ce que l'accueil a demandé.
pub(super) struct Hall {
    pub(super) bench: Bench,
    pub(super) lines: Arc<Mutex<Vec<Line>>>,
    pub(super) counts_late: Arc<AtomicBool>,
    is_fresh: Arc<AtomicBool>,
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
            disks: folder.disks(&bench.lacks_bin),
            lines: Arc::clone(&lines),
            asked: Arc::clone(&bench.asked),
            replies: VecDeque::new(),
            counts_late: Arc::default(),
            is_fresh: Arc::default(),
        };
        let counts_late = Arc::clone(&store.counts_late);
        let is_fresh = Arc::clone(&store.is_fresh);
        let app = App::bare("Carte d'essai".to_owned());
        let mut app = app.with_outside(Box::new(store), Box::new(bench.planned.clone()));
        app.set_today(TODAY);
        app.launch(Vec::new());
        *bench.window.state_mut() = app;
        bench.folder = folder;
        // Les lignes attendent aussi les travaux gardés, qui viennent du vrai disque.
        bench.until("les travaux gardés", |window| {
            window.state().tabs().knows_leftovers()
        });
        bench.window.run();
        Self {
            bench,
            lines,
            counts_late,
            is_fresh,
        }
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
    pub(super) fn go_to(&mut self, name: &str) {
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
pub(super) fn names(window: &Window) -> Vec<String> {
    let nodes = window.root().children_recursive();
    let rows = nodes.filter(|node| node.accesskit_node().role() == Role::ListBoxOption);
    let labels = rows.filter_map(|node| node.accesskit_node().label());
    labels
        .map(|label| label.split(", ").next().unwrap().to_owned())
        .collect()
}

pub(super) fn hall() -> Hall {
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
    for _ in 0..17 {
        seen.extend(focused(&bench.window));
        bench.key(Modifiers::NONE, Key::Tab);
    }
    let start = ["Nouveau schéma", "Ouvrir un fichier…", "Importer un schéma…"];
    assert_eq!(seen[..3], start);
    assert_eq!(
        seen[3],
        "Partir du modèle «\u{a0}Petit bureau\u{a0}»".replace('\u{a0}', " ")
    );
    assert_eq!(seen[9], "Chercher un schéma");
    assert!(seen[10].starts_with("Réseau du siège, épinglé"), "{seen:?}");
    assert_eq!(seen[11], "Autres actions sur «\u{a0}Réseau du siège\u{a0}»");
    // Puis la barre de titre, et l'on recommence.
    let bar = ["Accueil", "Nouveau schéma", "Paramètres", "Autres commandes"];
    assert_eq!(seen[12..16], bar, "{seen:?}");
    assert_eq!(seen[16], start[0], "{seen:?}");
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

/// Les lignes du menu ouvert.
fn menu(bench: &Bench) -> Vec<String> {
    let nodes = bench.window.root().children_recursive();
    let lines = nodes.filter(|node| node.accesskit_node().role() == Role::MenuItem);
    lines.filter_map(|node| node.accesskit_node().label()).collect()
}

/// Le menu d'une ligne : le bouton, le clic droit et Maj+F10 donnent le même. Il ferme l'aperçu.
#[test]
fn le_menu_d_une_ligne() {
    let Hall { mut bench, .. } = hall();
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
        "Effacer ce que ce poste garde…",
    ];
    assert_eq!(menu(&bench), gone);
    bench.window.get_by_label("Épingler en haut").click();
    bench.window.run();
    // La souris est sur la liste : la ligne monte quand elle en sort.
    assert_eq!(names(&bench.window)[8], "Ancien réseau");
    assert!(spoken(&bench.window, "Ancien réseau").contains("épinglé"));
    bench.window.event(Event::PointerMoved(pos2(1.0, 1.0)));
    bench.window.run();
    assert_eq!(names(&bench.window)[2], "Ancien réseau");
}

/// Suppr retire la ligne, pas le fichier. Le clavier passe à la suivante, et « Annuler » la rend avec le clavier.
#[test]
fn retirer_de_la_liste() {
    let Hall { mut bench, lines, .. } = hall();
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
    let Hall { mut bench, lines, .. } = hall();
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

/// « Plan » est parti, et « Copie », au même contenu, a déjà des versions. On la choisit dans « Chercher le fichier… », depuis l'onglet ou
/// depuis l'accueil ; `is_open` : elle est déjà ouverte.
fn seek_moved(bench: &mut Bench, by_home: bool, is_open: bool) {
    let paths = ["Copie.kyftopo", "Plan.kyftopo"].map(|name| bench.file(name, template(1)));
    for path in &paths {
        bench.open(&[path]);
        bench.change();
        bench.key(CONTROL, Key::S);
        bench.until("enregistrer", |window| message(window).contains("est enregistré"));
        if path == &paths[0] || by_home {
            bench.key(CONTROL, Key::W);
        }
    }
    let [copy, lost] = &paths;
    once_free(|| std::fs::copy(lost, copy));
    if by_home {
        // Relancé : la liste se lit une fois le fichier parti.
        once_free(|| std::fs::remove_file(lost));
        bench.crash(Vec::new());
        if is_open {
            bench.open(&[copy]);
            bench.go_home();
        }
        bench.until("introuvable", |window| shows(window, "Fichier introuvable"));
        if is_open {
            // Celui que l'on vient d'ouvrir passe en tête : avant, un clic tomberait sur l'autre ligne.
            bench.until("en tête", |window| names(window) == ["Copie", "Plan"]);
        }
        bench.window.run();
        bench.plan(&[copy]);
        let at = row(&bench.window, "Plan").center();
        bench.click(at);
    } else {
        once_free(|| std::fs::remove_file(lost));
        bench.change();
        bench.key(CONTROL, Key::S);
        bench.until("introuvable", |window| {
            window.query_by_label("Chercher le fichier…").is_some()
        });
        bench.window.run();
        bench.plan(&[copy]);
        *bench.lags.lock().unwrap() = Lag::Saves;
        bench.window.get_by_label("Chercher le fichier…").click();
        bench.window.step();
        // Ctrl+S attendait : « est enregistré », arrivé après, n'efface pas cette phrase. Retenu avant le clic : il vient parfois aussitôt.
        bench.until("retrouver", |window| shown(window) == "Copie");
        // Cette phrase ne reste que cinq secondes : l'heure de l'essai ne doit pas aller plus vite que le disque.
        let pace = Duration::from_millis(17);
        bench.until_at(pace, "le dire", |window| {
            message(window).contains("ancienne place")
        });
        *bench.lags.lock().unwrap() = Lag::None;
        bench.until_at(pace, "enregistrer", |window| state(window) == State::Saved);
    }
    bench.until("retrouver", |window| message(window).contains("ancienne place"));
    bench.window.run();
}

/// Vrai une fois la liste des récents et les travaux gardés lus : l'accueil attend les deux, un court moment. Passé ce moment, l'une peut
/// encore changer la place des lignes de l'autre : un clic tomberait à côté.
fn is_listed(window: &Window) -> bool {
    let tabs = window.state().tabs();
    tabs.recents().is_known() && tabs.knows_leftovers()
}

/// Ses versions n'ont pas suivi : une seule phrase dit qu'il est retrouvé et où elles sont. Elle tient dans la fenêtre, en entier.
#[test]
fn des_versions_restees_se_disent() {
    for size in [[470.0, 540.0], [1280.0, 800.0]] {
        for (by_home, is_open) in [(false, false), (true, false), (true, true)] {
            let what = format!("{size:?} {by_home} {is_open}");
            let mut bench = Bench::with(builder(Theme::Light, size, 1.0), Sample::Empty);
            bench.remake = Box::new(move || builder(Theme::Light, size, 1.0));
            seek_moved(&mut bench, by_home, is_open);
            assert_eq!(bench.shown(), "Copie", "{what}");
            assert_eq!(bench.names(), ["Copie"], "{what}");
            let screen = bench.window.ctx.content_rect().size();
            assert_eq!(screen, egui::Vec2::from(size), "{what}");
            let found = if is_open {
                "était déjà ouvert. Voici son onglet."
            } else {
                "est retrouvé."
            };
            let said = format!(
                "«\u{a0}Copie\u{a0}» {found} Ses versions précédentes sont restées à l'ancienne place."
            );
            // Le reste de la zone d'annonce parle du choix sur le plan.
            assert_eq!(message(&bench.window).split(" | ").last(), Some(&*said), "{what}");
            assert!(shows(&bench.window, &said), "{what}");
            let place = bench.window.get_by_role_and_label(Role::Group, "Message").rect();
            let room = egui::Rect::from_min_size(egui::Pos2::ZERO, size.into());
            assert!(room.shrink(8.0).contains_rect(place), "{what} {place:?}");
            if !by_home {
                wait(&mut bench.window, 5.5);
                bench.until(&what, |window| message(window).contains("est enregistré"));
            }
        }
    }
}

/// Avec le vrai disque : un fichier ouvert arrive en tête des récents, son aperçu se lit sans lui, et tout est là au lancement suivant.
#[test]
fn les_recents_du_vrai_disque() {
    let mut bench = Bench::new();
    let path = bench.file("Siege.kyftopo", template(1));
    bench.open(&[&path]);
    let line = |window: &Window| names(window) == ["Siege"];
    bench.go_home();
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
    once_free(|| std::fs::remove_file(&path));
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
    bench.until("la liste lue", is_listed);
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
    bench.go_home();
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
    bench.go_home();
    bench.window.run();
    bench.key(CONTROL, Key::N);
    assert!(!bench.window.state().is_home());
    assert_eq!(bench.names().len(), 2);
}

/// Où est ce bouton de la page. La barre de titre a aussi son « Nouveau schéma ».
#[track_caller]
fn on_page(window: &Window, name: &str) -> egui::Rect {
    let all = window.query_all_by_role_and_label(Role::Button, name);
    let mut all = all.map(|node| node.rect()).filter(|place| place.top() >= 36.0);
    all.next().unwrap()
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
        "Importer un schéma…",
        "Ouvrir un fichier…",
    ] {
        let place = on_page(&bench.window, name);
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
            let new = on_page(&bench.window, "Nouveau schéma");
            assert!(!place.intersects(new), "{size:?} {name}");
        }
    }
}

/// Le fond de cette ligne, et son contour s'il y en a un.
fn ground(window: &Window, name: &str) -> (Option<egui::Color32>, bool) {
    let place = row(window, name);
    let (mut fill, mut has_line) = (None, false);
    for clipped in &window.output().shapes {
        let egui::Shape::Rect(shape) = &clipped.shape else {
            continue;
        };
        if shape.rect.height() > place.height() + 1.0 || !shape.rect.contains_rect(place.shrink(3.0)) {
            continue;
        }
        if shape.fill.is_opaque() {
            fill = Some(shape.fill);
        }
        has_line |= shape.stroke.width > 0.0 && shape.stroke.color.is_opaque();
    }
    (fill, has_line)
}

/// Assez large, l'aperçu montre d'avance la première ligne, puis reste sur la dernière montrée. Le clavier ne bouge pas.
#[test]
fn l_apercu_a_cote_ne_reste_pas_vide() {
    let hall = Hall::new([1363.0, 700.0], lines());
    assert_eq!(peeked(&hall.bench.window), None);
    assert_eq!(asked(&hall.bench), ["récents"]);
    let Hall { mut bench, .. } = Hall::new([1364.0, 700.0], lines());
    assert_eq!(peeked(&bench.window).as_deref(), Some("Réseau du siège"));
    assert_eq!(focused(&bench.window).as_deref(), Some("Nouveau schéma"));
    // L'image gardée, et rien d'autre.
    assert_eq!(asked(&bench), ["récents", "aperçu"]);
    let marked = ground(&bench.window, "Réseau du siège").0;
    assert!(marked.is_some());
    assert_eq!(ground(&bench.window, "Atelier").0, None);
    bench.rest_on("Plan salle B", 0.2);
    assert_eq!(peeked(&bench.window).as_deref(), Some("Réseau du siège"));
    let soft = ground(&bench.window, "Plan salle B").0;
    assert!(soft.is_some() && soft != marked, "une seule ligne est marquée");
    wait(&mut bench.window, 0.5);
    assert_eq!(peeked(&bench.window).as_deref(), Some("Plan salle B"));
    bench.window.event(Event::PointerMoved(pos2(200.0, 690.0)));
    wait(&mut bench.window, 2.0);
    bench.window.run();
    assert_eq!(peeked(&bench.window).as_deref(), Some("Plan salle B"));
    assert_eq!(ground(&bench.window, "Plan salle B").0, marked);
    assert_eq!(ground(&bench.window, "Réseau du siège").0, None);
    // Il ne couvre rien : Échap vide tout de suite la recherche.
    bench.key(CONTROL, Key::F);
    letters(&mut bench.window, "atelier");
    bench.window.run();
    assert_eq!(peeked(&bench.window).as_deref(), Some("Atelier"));
    bench.key(Modifiers::NONE, Key::ArrowDown);
    wait(&mut bench.window, 0.7);
    bench.key(Modifiers::NONE, Key::Escape);
    bench.window.run();
    assert_eq!(names(&bench.window).len(), 9);
    assert_eq!(peeked(&bench.window).as_deref(), Some("Atelier"));
}

/// Au retour, la souris est déjà sur une ligne et le clavier sur une autre : l'aperçu attend un geste.
#[test]
fn l_apercu_ne_s_ouvre_pas_seul_au_retour() {
    for size in [[470.0, 640.0], [960.0, 640.0]] {
        let Hall { mut bench, .. } = Hall::new(size, lines());
        bench.go_to("Plan salle B");
        let at = row(&bench.window, "Atelier").center();
        bench.key(CONTROL, Key::N);
        assert!(!bench.window.state().is_home());
        bench.window.event(Event::PointerMoved(at));
        bench.window.run();
        bench.key(CONTROL, Key::W);
        bench.until("l'accueil", |window| window.state().is_home());
        wait(&mut bench.window, 2.0);
        assert_eq!(peeked(&bench.window), None, "{size:?}");
        bench.window.event(Event::PointerMoved(at + egui::vec2(6.0, 0.0)));
        wait(&mut bench.window, 0.7);
        assert!(peeked(&bench.window).is_some(), "{size:?}");
    }
}

/// Ouvert pendant un message, il se pose huit pixels au-dessus, et ne bouge plus quand le message part.
#[test]
fn l_apercu_se_pose_au_dessus_du_message() {
    for size in [[470.0, 640.0], [960.0, 640.0]] {
        let Hall { mut bench, .. } = Hall::new(size, lines());
        bench.go_to("Atelier");
        bench.key(Modifiers::NONE, Key::Delete);
        bench.window.run();
        let place = |bench: &Bench, name: &str| bench.window.get_by_label_contains(name).rect();
        bench.rest_on("Plan salle B", 0.8);
        let notice = bench.window.get_by_role_and_label(Role::Group, "Message").rect();
        let before = place(&bench, "Aperçu de «");
        assert!(before.bottom() <= notice.top() - 8.0, "{before:?} {notice:?}");
        if size[0] < 620.0 {
            assert!(
                (before.bottom() - notice.top() + 8.0).abs() < 1.0,
                "{before:?} {notice:?}"
            );
        }
        wait(&mut bench.window, 8.0);
        bench.window.run();
        assert!(
            bench
                .window
                .query_by_role_and_label(Role::Group, "Message")
                .is_none()
        );
        assert_eq!(place(&bench, "Aperçu de «"), before, "{size:?}");
        // Le suivant a toute la place.
        bench.rest_on("Étage type", 0.8);
        if size[0] < 620.0 {
            assert!(place(&bench, "Aperçu de «").bottom() > notice.top());
        }
    }
}

/// Un schéma parti d'un modèle porte son nom : dans son onglet, dans la liste, et au moment d'enregistrer.
#[test]
fn un_modele_donne_son_nom() {
    let Hall { mut bench, .. } = hall();
    for _ in 0..2 {
        bench.window.get_by_label("Partir du modèle « Étage »").click();
        bench.window.run();
        bench.go_home();
        bench.window.run();
    }
    bench.key(CONTROL, Key::N);
    assert_eq!(bench.names(), ["Étage", "Étage 2", "Nouveau schéma"]);
    let tabs = bench.window.state().tabs();
    let work = tabs.all()[1].work();
    assert_eq!(tabs.suggested(work).1, "Étage 2.kyftopo");
    // Fermé sans fichier, il garde ce nom dans la liste.
    bench.key(CONTROL, Key::W);
    bench.window.run();
    bench.key(CONTROL, Key::W);
    bench.window.run();
    if !bench.window.state().is_home() {
        bench.go_home();
    }
    bench.window.run();
    assert!(
        names(&bench.window)[0].starts_with("Étage"),
        "{:?}",
        names(&bench.window)
    );
}

/// L'aperçu posé sur la liste, ou sur les modèles, s'arrête entre deux noms.
#[test]
fn l_apercu_ne_coupe_aucun_nom() {
    for size in [
        [470.0, 540.0],
        [470.0, 640.0],
        [700.0, 640.0],
        [960.0, 640.0],
        [1200.0, 720.0],
    ] {
        let Hall { mut bench, .. } = Hall::new(size, lines());
        for name in names(&bench.window) {
            bench.go_to(&name);
            wait(&mut bench.window, 0.7);
            let place = bench.window.get_by_label_contains("Aperçu de «").rect();
            let edge = if size[0] < 620.0 {
                place.top()
            } else {
                place.bottom()
            };
            let rows = names(&bench.window);
            // Ce qui a défilé hors de la page n'a pas de place : rien ne le coupe.
            let nodes = bench.window.root().children_recursive();
            let all = nodes.filter(|node| {
                let label = node.accesskit_node().label().unwrap_or_default();
                let is_row = node.accesskit_node().role() == Role::ListBoxOption
                    && rows.iter().any(|name| label.starts_with(&**name));
                is_row || label.starts_with("Partir du modèle")
            });
            let all = all.filter(|node| node.accesskit_node().bounding_box().is_some());
            let mut all = all.map(|node| node.rect()).peekable();
            assert!(all.peek().is_some());
            let is_cut = |own: egui::Rect| {
                own.intersects(place) && own.top() + 1.0 < edge && edge < own.bottom() - 1.0
            };
            assert!(!all.any(is_cut), "{size:?} {name} {place:?}");
        }
    }
}

/// Les deux boutons sous l'aperçu d'un fichier parti restent dans son cadre, sans se toucher.
#[test]
fn les_boutons_de_l_apercu_restent_dedans() {
    for width in [470.0, 760.0, 830.0, 960.0, 1440.0] {
        let Hall { mut bench, .. } = Hall::new([width, 900.0], lines());
        bench.go_to("Ancien réseau");
        wait(&mut bench.window, 0.7);
        let place = bench.window.get_by_label_contains("Aperçu de «").rect();
        let place = place.expand(0.5);
        let one = |name| bench.window.get_by_label(name).rect();
        let [find, forget] = [one("Chercher le fichier…"), one("Retirer de la liste")];
        assert!(place.contains_rect(find), "{width} {find:?} {place:?}");
        assert!(place.contains_rect(forget), "{width} {forget:?} {place:?}");
        assert!(!find.intersects(forget), "{width}");
    }
}

/// Le bord droit du menu et celui de son bouton s'alignent, et tout le menu tient dans la fenêtre.
#[test]
fn le_menu_s_aligne_sur_son_bouton() {
    for size in [[470.0, 540.0], [960.0, 640.0], [1440.0, 900.0]] {
        let Hall { mut bench, .. } = Hall::new(size, lines());
        let screen = bench.window.ctx.content_rect();
        for name in ["Réseau du siège", "Wi-Fi du bâtiment B"] {
            let label = format!("Autres actions sur «\u{a0}{name}\u{a0}»");
            let button = bench.window.get_by_role_and_label(Role::Button, &label);
            let place = button.rect();
            button.click();
            bench.window.run();
            let line = bench
                .window
                .query_all_by_role(Role::MenuItem)
                .next()
                .unwrap()
                .rect();
            // Son cadre est peint derrière ses lignes.
            let shapes = bench.window.output().shapes.iter();
            let shapes = shapes.flat_map(|clipped| match &clipped.shape {
                egui::Shape::Vec(inner) => inner.as_slice(),
                shape => std::slice::from_ref(shape),
            });
            let frames = shapes.filter_map(|shape| match shape {
                egui::Shape::Rect(own) if own.stroke.width > 0.0 => Some(own.rect),
                _ => None,
            });
            let mut frames = frames.filter(|own| own.contains_rect(line) && own.width() < 300.0);
            let menu = frames.next().unwrap();
            assert!(
                (menu.right() - place.right()).abs() < 1.5,
                "{size:?} {menu:?} {place:?}"
            );
            assert!(screen.contains_rect(menu), "{size:?} {menu:?}");
            assert!(!menu.shrink(0.5).intersects(place), "{size:?} {menu:?} {place:?}");
            bench.key(Modifiers::NONE, Key::Escape);
            bench.window.run();
        }
    }
}

/// Un message ne cache pas la dernière ligne : elle monte au-dessus, à la molette comme au clavier.
#[test]
fn la_derniere_ligne_passe_au_dessus_du_message() {
    for size in [[470.0, 540.0], [470.0, 640.0], [960.0, 540.0]] {
        let Hall { mut bench, .. } = Hall::new(size, lines());
        bench.go_to("Agence sud");
        bench.key(Modifiers::NONE, Key::Delete);
        bench.window.run();
        // Le clavier y est déjà quand le message arrive.
        assert!(focused(&bench.window).unwrap().starts_with("Ancien réseau"));
        let notice = bench.window.get_by_role_and_label(Role::Group, "Message").rect();
        let last = row(&bench.window, "Ancien réseau");
        assert!(
            last.bottom() <= notice.top() - 7.0,
            "{size:?} {last:?} {notice:?}"
        );
        bench.key(Modifiers::NONE, Key::Home);
        bench.window.run();
        bench.key(Modifiers::NONE, Key::End);
        bench.window.run();
        assert_eq!(row(&bench.window, "Ancien réseau"), last, "{size:?}");
    }
}

/// Sans aperçu, l'en-tête dit pourquoi.
#[test]
fn sans_apercu_l_en_tete_dit_pourquoi() {
    let mut lines = lines();
    lines[2].0.whereabouts = Whereabouts::Silent;
    lines[2].1 = None;
    let Hall { mut bench, .. } = Hall::new([960.0, 640.0], lines);
    bench.rest_on("Agence sud", 0.8);
    assert!(shows(&bench.window, "Dossier en ligne · modifié le "));
    assert!(shows(&bench.window, "Pas d'aperçu sur ce poste"));
    bench.rest_on("Étage type", 0.8);
    assert!(shows(&bench.window, "Ne répond pas · modifié le "));
}

/// Un schéma sans fichier est ouvert : ce n'est plus un premier lancement.
#[test]
fn sans_recent_mais_avec_un_onglet() {
    for size in [[470.0, 540.0], [960.0, 640.0], [1440.0, 900.0]] {
        let Hall { mut bench, .. } = Hall::new(size, Vec::new());
        assert!(shows(&bench.window, "Aucun schéma pour l'instant"));
        bench.key(CONTROL, Key::N);
        bench.go_home();
        bench.window.run();
        assert!(!shows(&bench.window, "Aucun schéma pour l'instant"));
        assert!(shows(&bench.window, "Aucun fichier récent."));
        assert!(bench.window.query_by_label("Effacer la recherche").is_none());
        assert_eq!(focused(&bench.window).as_deref(), Some("Nouveau schéma"));
    }
}

/// Personne n'a le clavier : la flèche bas le donne à la première ligne.
#[test]
fn la_fleche_bas_va_a_la_premiere_ligne() {
    let Hall { mut bench, .. } = hall();
    bench.go_to("Atelier");
    bench.click(pos2(600.0, 625.0));
    assert_eq!(focused(&bench.window), None);
    bench.key(Modifiers::NONE, Key::ArrowDown);
    assert!(focused(&bench.window).unwrap().starts_with("Réseau du siège"));
}

/// Dans les versions, la souris ne se confond pas avec le choix : son fond est plus léger, un simple contour en contraste élevé.
#[test]
fn le_survol_d_une_version_n_est_pas_son_choix() {
    for (theme, high) in [(Theme::Light, false), (Theme::Dark, false), (Theme::Dark, true)] {
        let Hall { mut bench, .. } = Hall::with(builder(theme, [1280.0, 800.0], 1.0), lines());
        theme::set_contrast(&bench.window.ctx, high);
        bench.history();
        let all = names(&bench.window);
        bench.window.event(Event::PointerMoved(pos2(5.0, 200.0)));
        bench.window.run();
        let chosen = ground(&bench.window, &all[0]);
        assert!(chosen.0.is_some());
        assert_eq!(ground(&bench.window, &all[2]), (None, false));
        bench.rest_on(&all[2], 0.1);
        let under = ground(&bench.window, &all[2]);
        assert!(under.0.is_some() && under.0 != chosen.0, "{under:?} {chosen:?}");
        assert_eq!(under.1, high);
        assert_eq!(ground(&bench.window, &all[0]), chosen);
    }
}

/// Une touche tenue : la première, puis ses répétitions.
pub(super) fn hold(bench: &mut Bench, key: Key, repeats: usize) {
    for rank in 0..=repeats {
        bench.window.event(Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: rank > 0,
            modifiers: Modifiers::NONE,
        });
        bench.window.step();
    }
    bench.window.event(Event::Key {
        key,
        physical_key: None,
        pressed: false,
        repeat: false,
        modifiers: Modifiers::NONE,
    });
    bench.window.run();
}

/// Tant de schémas sans fichier, fermés l'un après l'autre.
pub(super) fn drafts(bench: &mut Bench, count: usize) {
    for rank in 0..count {
        bench.key(CONTROL, Key::N);
        bench.start_from(template(rank));
        bench.change();
        bench.key(CONTROL, Key::W);
        bench.until("fermer", |window| {
            window.state().tabs().closed_drafts().count() == rank + 1
        });
        bench.window.run();
        if !bench.window.state().is_home() {
            bench.go_home();
            bench.window.run();
        }
    }
    // Au lancement, rien ne se montre avant la liste des récents.
    bench.until("la liste", is_listed);
    bench.window.run();
}

fn document(bench: &Bench) -> Document {
    bench.window.state().session().document().clone()
}

/// Ce que dit la ligne de ce nom.
fn spoken(window: &Window, name: &str) -> String {
    let nodes = window.root().children_recursive();
    let rows = nodes.filter(|node| node.accesskit_node().role() == Role::ListBoxOption);
    let mut labels = rows.filter_map(|node| node.accesskit_node().label());
    labels.find(|label| label.starts_with(name)).unwrap_or_default()
}

/// Suppr tenue ne retire qu'une ligne. Retirées une à une, « Annuler » les rend toutes, à leur place.
#[test]
fn annuler_rend_toutes_les_lignes_retirees() {
    let Hall { mut bench, lines, .. } = hall();
    drafts(&mut bench, 5);
    let before = names(&bench.window);
    hold(&mut bench, Key::Delete, 12);
    assert_eq!(bench.window.state().tabs().closed_drafts().count(), 5);
    assert!(message(&bench.window).contains("écarté"));
    bench.window.get_by_label("Annuler").click();
    bench.window.run();
    assert_eq!(names(&bench.window), before);
    // Deux brouillons, puis deux fichiers, dont un épinglé.
    for _ in 0..2 {
        hold(&mut bench, Key::Delete, 3);
    }
    for name in ["Réseau du siège", "Atelier"] {
        bench.go_to(name);
        hold(&mut bench, Key::Delete, 3);
    }
    assert!(
        message(&bench.window).contains("4 schémas retirés"),
        "{}",
        message(&bench.window)
    );
    assert!(!asked(&bench).contains(&"retirer"));
    bench.window.get_by_label("Annuler").click();
    bench.window.run();
    assert_eq!(names(&bench.window), before);
    assert_eq!(lines.lock().unwrap().len(), 9);
    // Sans « Annuler », tout part, et rien d'autre.
    for name in ["Réseau du siège", "Atelier"] {
        bench.go_to(name);
        hold(&mut bench, Key::Delete, 0);
    }
    bench.window.event(Event::PointerMoved(pos2(20.0, 620.0)));
    wait(&mut bench.window, 12.0);
    bench.window.run();
    assert_eq!(lines.lock().unwrap().len(), 7);
    assert_eq!(bench.window.state().tabs().closed_drafts().count(), 5);
}

/// Fermé sans avoir pu s'enregistrer, son fichier parti ou non : la ligne dit qu'un brouillon est gardé, et c'est lui qui s'ouvre.
#[test]
fn un_brouillon_absent_de_son_fichier_se_voit() {
    for is_gone in [true, false] {
        let mut bench = Bench::new();
        let path = bench.file("Cle USB.kyftopo", template(0));
        bench.open(&[&path]);
        bench.window.run();
        bench.stuck.store(true, Ordering::Relaxed);
        bench.change();
        let work = bench.window.state().session().document().clone();
        bench.until("le brouillon", |window| {
            window.state().tabs().shown().unwrap().keeping().has_copy()
        });
        wait(&mut bench.window, 12.0);
        bench.key(CONTROL, Key::W);
        bench.until("fermer", |window| window.state().is_home());
        bench.until("sa ligne", |window| {
            spoken(window, "Cle USB").contains("Changements non enregistrés")
        });
        if is_gone {
            once_free(|| std::fs::remove_file(&path));
        }
        bench.stuck.store(false, Ordering::Relaxed);
        bench.crash(Vec::new());
        let wanted = if is_gone {
            "Fichier introuvable · un brouillon est gardé"
        } else {
            "Changements non enregistrés"
        };
        bench.until("sa ligne", |window| {
            is_listed(window) && spoken(window, "Cle USB").contains(wanted)
        });
        bench.window.run();
        assert_eq!(names(&bench.window), ["Cle USB"], "une ligne, pas deux");
        assert!(!shows(&bench.window, "Reprendre"));
        bench.rest_on("Cle USB", 0.7);
        bench.until("l'aperçu", |window| shows(window, "Voici le brouillon gardé"));
        assert_eq!(shows(&bench.window, "Fichier introuvable. Voici"), is_gone);
        let asked = bench.planned.wanted.lock().unwrap().len();
        let at = row(&bench.window, "Cle USB").center();
        bench.click(at);
        bench.until("ouvrir", |window| !window.state().is_home());
        assert_eq!(*bench.window.state().session().document(), work);
        assert_eq!(bench.planned.wanted.lock().unwrap().len(), asked);
    }
}

/// Retiré, rouvert par Ctrl+Maj+T, modifié puis refermé pendant « Annuler » : le travail garde sa ligne, et la garde après le message.
#[test]
fn un_travail_rouvert_n_est_plus_a_ecarter() {
    let mut bench = Bench::new();
    drafts(&mut bench, 1);
    let name = names(&bench.window)[0].clone();
    bench.go_to(&name);
    hold(&mut bench, Key::Delete, 0);
    assert!(names(&bench.window).is_empty());
    bench.key(SHIFTED, Key::T);
    bench.until("rouvrir", |window| !window.state().is_home());
    bench.window.run();
    assert!(!shows(&bench.window, "Annuler"), "rien n'est plus à rendre");
    bench.change();
    let work = bench.window.state().session().document().clone();
    bench.key(CONTROL, Key::W);
    bench.until("fermer", |window| window.state().is_home());
    for _ in 0..8 {
        bench.window.event(Event::PointerMoved(pos2(20.0, 620.0)));
        wait(&mut bench.window, 5.0);
        bench.window.event(Event::PointerMoved(pos2(25.0, 620.0)));
        assert_eq!(names(&bench.window).len(), 1);
    }
    bench.crash(Vec::new());
    bench.until("sa ligne", |window| is_listed(window) && names(window).len() == 1);
    let at = row(&bench.window, &name).center();
    bench.click(at);
    bench.until("ouvrir", |window| !window.state().is_home());
    assert_eq!(*bench.window.state().session().document(), work);
}

/// Trois schémas écartés, et deux rouverts pendant « Annuler » : le message compte ceux qui restent à rendre, puis nomme le dernier.
#[test]
fn le_compte_des_lignes_retirees_reste_juste() {
    let mut bench = Bench::new();
    drafts(&mut bench, 3);
    let all = names(&bench.window);
    for _ in 0..3 {
        hold(&mut bench, Key::Delete, 0);
    }
    assert!(message(&bench.window).contains("3 schémas retirés"));
    bench.key(SHIFTED, Key::T);
    bench.until("rouvrir", |window| !window.state().is_home());
    bench.window.run();
    let said = message(&bench.window);
    assert!(said.contains("2 schémas retirés"), "{said}");
    bench.key(SHIFTED, Key::T);
    bench.window.run();
    let said = message(&bench.window);
    assert!(
        said.contains(&format!("«\u{a0}{}\u{a0}» écarté.", all[2])),
        "{said}"
    );
    bench.go_home();
    bench.window.run();
    assert!(names(&bench.window).is_empty());
    bench.window.get_by_label("Annuler").click();
    bench.window.run();
    assert_eq!(names(&bench.window), [all[2].clone()]);
}

/// Deux travaux gardés pour un même fichier, de ce lancement ou d'avant : le plus récent est sur sa ligne, l'autre s'ouvre à côté, même
/// en premier. Il ne va jamais dans le fichier.
#[test]
fn deux_travaux_pour_un_fichier_ne_se_melangent_pas() {
    for crashes in [[false, false], [true, false], [true, true]] {
        let mut bench = Bench::new();
        let path = bench.file("Cle USB.kyftopo", template(0));
        let old = template(0);
        bench.stuck.store(true, Ordering::Relaxed);
        let mut works = Vec::new();
        for (rank, is_new_launch) in crashes.into_iter().enumerate() {
            bench.open(&[&path]);
            if rank > 0 && crashes[0] {
                bench.until("la question", |window| shows(window, "Reprendre votre travail"));
                bench.key(Modifiers::NONE, Key::Escape);
                bench.window.run();
            }
            for _ in 0..=rank {
                bench.change();
            }
            works.push(document(&bench));
            bench.until("le brouillon", |window| {
                window.state().tabs().shown().unwrap().keeping().has_copy()
            });
            wait(&mut bench.window, 12.0);
            bench.key(CONTROL, Key::W);
            bench.until("fermer", |window| window.state().is_home());
            if is_new_launch {
                bench.crash(Vec::new());
            }
            bench.until("ses lignes", |window| {
                is_listed(window) && names(window).len() == rank + 1
            });
            bench.window.run();
        }
        bench.stuck.store(false, Ordering::Relaxed);
        let mut all = names(&bench.window);
        all.sort();
        assert_eq!(all, ["Cle USB", "Cle USB (reprise)"], "{crashes:?}");
        for (name, work, kept) in [("Cle USB (reprise),", 0, &old), ("Cle USB,", 1, &works[1])] {
            let at = row(&bench.window, name).center();
            bench.click(at);
            bench.until("ouvrir", |window| !window.state().is_home());
            wait(&mut bench.window, 5.0);
            bench.window.run();
            assert_eq!(document(&bench), works[work], "{name} {crashes:?}");
            assert_eq!(format!("{},", bench.shown()), name);
            if work == 1 {
                bench.until("enregistrer", |window| state(window) == State::Saved);
            }
            assert_eq!(read(&path), *kept, "{name} {crashes:?}");
            bench.go_home();
            bench.window.run();
        }
    }
}

/// « Écarter » un travail, de ce lancement ou d'avant : sa ligne ne revient pas le temps que le disque réponde. S'il refuse, elle revient, et
/// un message le dit.
#[test]
fn un_travail_ecarte_ne_reparait_que_si_le_disque_refuse() {
    for (refuses, is_new_launch) in [(false, false), (true, false), (false, true), (true, true)] {
        let mut bench = Bench::new();
        drafts(&mut bench, 1);
        if is_new_launch {
            bench.crash(Vec::new());
        }
        bench.until("sa ligne", |window| is_listed(window) && names(window).len() == 1);
        bench.window.run();
        let name = names(&bench.window)[0].clone();
        let versions = bench.folder.kept().1;
        bench.go_to(&name);
        hold(&mut bench, Key::Delete, 0);
        wait(&mut bench.window, 12.0);
        bench.held.store(true, Ordering::Relaxed);
        bench.cut.store(refuses, Ordering::Relaxed);
        asked(&bench);
        // Le message attend un geste après son temps.
        bench.key(Modifiers::NONE, Key::A);
        bench.until("écarter", |window| !shows(window, "Annuler"));
        for _ in 0..30 {
            bench.window.step();
            assert!(names(&bench.window).is_empty(), "elle est revenue");
        }
        assert!(asked(&bench).contains(&"écarter"));
        bench.held.store(false, Ordering::Relaxed);
        if refuses {
            bench.until("son retour", |window| names(window) == [name.clone()]);
            bench.window.run();
            let said = message(&bench.window);
            assert!(said.contains("n'a pas pu être écarté"), "{said}");
            assert_eq!(bench.folder.kept().1, versions);
        } else {
            let folder = bench.folder.folders().versions;
            bench.until("la version", |_| count(&folder) == versions + 1);
            bench.window.run();
            assert!(names(&bench.window).is_empty());
        }
    }
}

/// Le fichier est ouvert, et un travail qu'il n'a pas est gardé : deux lignes, et chacune mène à ce qu'elle montre.
#[test]
fn un_brouillon_dont_le_fichier_est_ouvert_a_sa_ligne() {
    for is_new_launch in [false, true] {
        let mut bench = Bench::new();
        let path = bench.file("Cle USB.kyftopo", template(0));
        bench.open(&[&path]);
        let old = bench.window.state().session().document().clone();
        bench.stuck.store(true, Ordering::Relaxed);
        bench.change();
        let work = bench.window.state().session().document().clone();
        bench.until("le brouillon", |window| {
            window.state().tabs().shown().unwrap().keeping().has_copy()
        });
        wait(&mut bench.window, 12.0);
        bench.key(CONTROL, Key::W);
        bench.until("fermer", |window| window.state().is_home());
        bench.stuck.store(false, Ordering::Relaxed);
        if is_new_launch {
            bench.crash(Vec::new());
            bench.until("sa ligne", |window| {
                is_listed(window) && spoken(window, "Cle USB").contains("non enregistrés")
            });
        }
        bench.open(&[&path]);
        if is_new_launch {
            // La question vient d'abord ; y renoncer laisse le travail en place.
            bench.until("la question", |window| shows(window, "Reprendre votre travail"));
            bench.key(Modifiers::NONE, Key::Escape);
            bench.window.run();
        }
        assert_eq!(*bench.window.state().session().document(), old);
        bench.go_home();
        bench.until("la ligne du fichier", |window| names(window).len() == 2);
        bench.window.run();
        let nodes = bench.window.root().children_recursive();
        let lines = nodes.filter(|node| node.accesskit_node().role() == Role::ListBoxOption);
        let lines: Vec<(String, egui::Rect)> = lines
            .map(|node| (node.accesskit_node().label().unwrap(), node.rect()))
            .collect();
        assert_eq!(lines.len(), 2, "{lines:?}");
        let (kept, file): (Vec<_>, Vec<_>) = lines
            .into_iter()
            .partition(|(line, _)| line.contains("non enregistrés"));
        assert_eq!((kept.len(), file.len()), (1, 1));
        assert!(file[0].0.contains("ouvert"));
        bench.click(kept[0].1.center());
        bench.until("ouvrir", |window| !window.state().is_home());
        assert_eq!(*bench.window.state().session().document(), work);
        assert_eq!(bench.window.state().tabs().all().len(), 2);
        // Les deux ne se disputent pas le même fichier.
        wait(&mut bench.window, 5.0);
        bench.window.run();
        assert_eq!(read(&path), old, "{is_new_launch}");
    }
}

/// Un travail gardé dont le fichier n'est plus dans la liste a sa propre ligne : la retirer ne le perd pas.
#[test]
fn un_brouillon_sans_ligne_de_fichier_a_la_sienne() {
    let mut bench = Bench::new();
    let path = bench.file("Cle USB.kyftopo", template(0));
    bench.open(&[&path]);
    bench.stuck.store(true, Ordering::Relaxed);
    bench.change();
    bench.until("le brouillon", |window| {
        window.state().tabs().shown().unwrap().keeping().has_copy()
    });
    wait(&mut bench.window, 12.0);
    bench.key(CONTROL, Key::W);
    bench.until("fermer", |window| window.state().is_home());
    once_free(|| std::fs::remove_file(&path));
    bench.crash(Vec::new());
    bench.until("sa ligne", |window| {
        spoken(window, "Cle USB").contains("introuvable")
    });
    bench.window.run();
    bench.go_to("Cle USB");
    hold(&mut bench, Key::Delete, 0);
    bench.window.event(Event::PointerMoved(pos2(20.0, 620.0)));
    wait(&mut bench.window, 12.0);
    bench.window.run();
    assert_eq!(names(&bench.window), ["Cle USB"]);
    assert!(spoken(&bench.window, "Cle USB").contains("Changements non enregistrés"));
    bench.crash(Vec::new());
    bench.until("sa ligne", |window| names(window) == ["Cle USB"]);
}

/// « Annuler » rend les lignes même sur le plan, et le dit.
#[test]
fn annuler_vaut_aussi_sur_le_plan() {
    let Hall { mut bench, lines, .. } = hall();
    bench.key(CONTROL, Key::N);
    bench.start_from(template(0));
    bench.go_home();
    bench.window.run();
    drafts(&mut bench, 1);
    let before = names(&bench.window);
    let draft = before[0].clone();
    for name in [&*draft, "Atelier"] {
        bench.go_to(name);
        hold(&mut bench, Key::Delete, 0);
    }
    bench.key(CONTROL, Key::Tab);
    bench.window.run();
    assert!(!bench.window.state().is_home());
    assert_eq!(bench.window.state().tabs().closed_drafts().count(), 1);
    let document = bench.window.state().session().document().clone();
    let undo = bench.window.query_all_by_label("Annuler").map(|node| node.rect());
    let undo = undo
        .max_by(|one, other| one.top().total_cmp(&other.top()))
        .unwrap();
    bench.click(undo.center());
    bench.window.run();
    assert_eq!(*bench.window.state().session().document(), document);
    assert!(!message(&bench.window).contains("retirés"));
    bench.go_home();
    bench.window.run();
    assert_eq!(names(&bench.window), before);
    // Sur le plan, le délai court aussi.
    bench.go_to("Atelier");
    hold(&mut bench, Key::Delete, 0);
    bench.key(CONTROL, Key::Tab);
    assert_eq!(lines.lock().unwrap().len(), 9);
    wait(&mut bench.window, 12.0);
    bench.window.run();
    assert_eq!(lines.lock().unwrap().len(), 8);
}

/// Un message sans bouton ne chasse pas « Annuler », et un autre bouton ne le fait taire qu'un moment : le délai reste le même.
#[test]
fn un_autre_message_n_abrege_pas_le_delai() {
    let Hall { mut bench, .. } = hall();
    drafts(&mut bench, 1);
    hold(&mut bench, Key::Delete, 0);
    let left = |bench: &Bench| bench.window.state().tabs().closed_drafts().count();
    bench.go_to("Plan salle B");
    bench.key(Modifiers::SHIFT, Key::F10);
    bench.window.run();
    bench.window.get_by_label("Copier le chemin").click();
    bench.window.run();
    assert!(message(&bench.window).contains("écarté"));
    assert_eq!(left(&bench), 1);
    wait(&mut bench.window, 8.0);
    assert_eq!(left(&bench), 1);
    bench.window.get_by_label("Annuler").click();
    bench.window.run();
    assert!(names(&bench.window)[0].starts_with("Nouveau schéma"));
    // Sur le plan, un geste qui s'annule passe devant ; le message revient ensuite.
    bench.go_to("Nouveau schéma");
    hold(&mut bench, Key::Delete, 0);
    bench.key(CONTROL, Key::N);
    bench.start_from(template(1));
    bench.key(CONTROL, Key::A);
    bench.key(Modifiers::NONE, Key::Delete);
    bench.window.run();
    assert!(
        !message(&bench.window).contains("écarté"),
        "{}",
        message(&bench.window)
    );
    assert_eq!(left(&bench), 1);
    wait(&mut bench.window, 6.0);
    assert!(
        message(&bench.window).contains("écarté"),
        "{}",
        message(&bench.window)
    );
    assert_eq!(left(&bench), 1);
    wait(&mut bench.window, 6.0);
    bench.key(Modifiers::NONE, Key::Escape);
    wait(&mut bench.window, 0.5);
    assert_eq!(left(&bench), 0);
}

/// La recherche regarde le dossier, même quand la ligne dit autre chose ; jamais le nom de la personne.
#[test]
fn chercher_par_le_dossier() {
    for (text, wanted) in [
        ("serveur", &["Wi-Fi du bâtiment B"][..]),
        ("agences", &["Atelier", "Site distant", "Agence sud"]),
        ("camille", &[]),
    ] {
        let Hall { mut bench, .. } = hall();
        bench.key(CONTROL, Key::F);
        letters(&mut bench.window, text);
        bench.window.run();
        assert_eq!(names(&bench.window), wanted, "{text}");
    }
}

/// Un double clic n'ouvre qu'une fois. Un fichier lent le dit sur sa ligne, au bout d'une demi-seconde.
#[test]
fn un_double_clic_n_ouvre_qu_une_fois() {
    let mut bench = Bench::new();
    let path = bench.file("Deux.kyftopo", template(0));
    bench.open(&[&path]);
    bench.window.run();
    bench.crash(Vec::new());
    bench.until("la ligne", |window| names(window).len() == 1);
    asked(&bench);
    let at = row(&bench.window, "Deux").center();
    bench.held.store(true, Ordering::Relaxed);
    bench.click(at);
    bench.click(at);
    assert!(!spoken(&bench.window, "Deux").contains("Ouverture…"));
    wait(&mut bench.window, 0.7);
    assert!(spoken(&bench.window, "Deux").contains("Ouverture…"));
    bench.held.store(false, Ordering::Relaxed);
    bench.until("ouvrir", |window| !window.state().is_home());
    wait(&mut bench.window, 1.0);
    let opened = asked(&bench).iter().filter(|name| **name == "ouvrir").count();
    assert_eq!(opened, 1);
    assert_eq!(bench.names(), ["Deux"]);
    assert!(
        !message(&bench.window).contains("Deux"),
        "{}",
        message(&bench.window)
    );
}

/// Les versions de la planche 3D.
fn versions() -> Vec<Past> {
    let past = |rank: u8, taken: Duration, devices: usize| Past {
        id: VersionId::named(&rank.to_string()),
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
        let path = self.file("Siege.kyftopo", Sample::Siege.document());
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

/// Fermé avant que son plan n'arrive, un schéma le reçoit derrière l'accueil : son aperçu a ses câbles à leur place.
#[test]
fn un_schema_ferme_trop_vite_recoit_son_plan() {
    static IS_HELD: AtomicBool = AtomicBool::new(true);
    let mut bench = Hall::new([960.0, 640.0], Vec::new()).bench;
    bench.window.state_mut().compute_with(|draft| {
        while IS_HELD.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(1));
        }
        draft.compute()
    });
    // Deux à la suite, pour un seul calcul à la fois.
    for _ in 0..2 {
        bench.key(CONTROL, Key::N);
        bench.start_from(kyf_app::samples::template(Template::DataCenter).unwrap());
        bench.change();
        bench.key(CONTROL, Key::W);
        bench.until("fermer", |window| window.state().is_home());
    }
    let late = |window: &Window| {
        let closed = window.state().tabs().closed_drafts();
        closed.filter(|tab| tab.session().draft().is_some()).count()
    };
    assert_eq!(late(&bench.window), 2);
    let closed = bench.window.state().tabs().closed_drafts();
    let old: Vec<_> = closed
        .filter(|tab| tab.session().draft().is_some())
        .map(|tab| Arc::downgrade(tab.session().plan()))
        .collect();
    IS_HELD.store(false, Ordering::Relaxed);
    bench.until("leurs plans", |window| late(window) == 0);
    bench.until("rendre les anciens", |_| {
        old.iter().all(|plan| plan.strong_count() == 0)
    });
    for tab in bench.window.state().tabs().closed_drafts() {
        let session = tab.session();
        assert_eq!(**session.plan().document(), *session.document());
    }
}

/// Un calcul qui échoue ne prive que son schéma : ceux fermés avant lui reçoivent leur plan, et rien ne se recalcule sans fin.
#[test]
fn un_calcul_qui_echoue_laisse_leur_plan_aux_autres() {
    static RUNS: AtomicU32 = AtomicU32::new(0);
    let mut bench = Hall::new([960.0, 640.0], Vec::new()).bench;
    // Trop lent pour arriver pendant l'essai : les trois sont fermés sans leur plan.
    bench.window.state_mut().compute_with(|draft| {
        std::thread::sleep(Duration::from_secs(60));
        draft.compute()
    });
    for _ in 0..3 {
        bench.key(CONTROL, Key::N);
        bench.start_from(kyf_app::samples::template(Template::DataCenter).unwrap());
        bench.change();
        bench.key(CONTROL, Key::W);
        bench.until("fermer", |window| window.state().is_home());
    }
    let late = |window: &Window| {
        let closed = window.state().tabs().closed_drafts();
        closed
            .map(|tab| tab.session().draft().is_some())
            .collect::<Vec<_>>()
    };
    assert_eq!(late(&bench.window), [true; 3]);
    // Le dernier fermé se calcule d'abord : lui et le suivant échouent.
    bench.window.state_mut().compute_with(|draft| {
        assert!(RUNS.fetch_add(1, Ordering::Relaxed) >= 2, "panne voulue");
        draft.compute()
    });
    bench.until("le plan du premier", |window| !late(window)[2]);
    for _ in 0..50 {
        bench.window.step();
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(late(&bench.window), [true, true, false]);
    assert_eq!(RUNS.load(Ordering::Relaxed), 3);
}

#[cfg(windows)]
mod images {
    use super::*;
    use std::sync::PoisonError;

    /// Le temps par image, avec beaucoup de lignes et d'onglets.
    #[test]
    #[ignore = "ne contrôle rien : à lancer avec --ignored pour lire les temps"]
    fn mesurer_l_accueil() {
        for (count, tabs) in [(30_usize, 0_usize), (200, 0), (200, 20)] {
            let line = |rank: usize| {
                let folder = format!(r"C:\Users\camille\Documents\Schémas\Dossier {rank}");
                let time = ago(1 + rank as u64 / 10, 9, 0);
                let sample = Some(Sample::Template(Template::SmallOffice));
                let mut line = recent(&folder, &format!("Schéma {rank}"), time, sample);
                line.0.is_pinned = true;
                line
            };
            let Hall { mut bench, .. } = Hall::new([1440.0, 900.0], (0..count).map(line).collect());
            for rank in 0..tabs {
                let path = bench.file(&format!("Ouvert {rank}.kyftopo"), template(0));
                bench.open(&[&path]);
            }
            if tabs > 0 {
                bench.go_home();
                bench.window.run();
            }
            let mut times = Vec::new();
            for rank in 0..90_u8 {
                let at = pos2(700.0 + f32::from(rank), 300.0 + f32::from(rank % 7) * 40.0);
                bench.window.event(Event::PointerMoved(at));
                let start = Instant::now();
                bench.window.step();
                times.push(start.elapsed());
            }
            times.sort();
            println!(
                "{count} lignes, {tabs} onglets : {:?}, au plus {:?}",
                times[45], times[89]
            );
        }
    }

    #[test]
    #[ignore = "ne contrôle rien : à lancer avec --ignored pour regarder les images"]
    fn ecrire_les_versions_restees() {
        let folder = std::env::var_os("KYFTOPO_CAPTURES").map(PathBuf::from).unwrap();
        let _turn = crate::images::TURN.lock().unwrap_or_else(PoisonError::into_inner);
        std::fs::create_dir_all(&folder).unwrap();
        for size in [[470.0, 540.0], [1280.0, 800.0], [3440.0, 1440.0]] {
            for (look, theme, high) in [
                ("clair", Theme::Light, false),
                ("fonce", Theme::Dark, false),
                ("contraste", Theme::Dark, true),
            ] {
                for (name, by_home, is_open) in [("onglet", false, false), ("deja-ouvert", true, true)] {
                    let mut bench = Bench::with(builder(theme, size, 1.0).wgpu(), Sample::Empty);
                    theme::set_contrast(&bench.window.ctx, high);
                    (bench.remake, bench.high) = (Box::new(move || builder(theme, size, 1.0).wgpu()), high);
                    seek_moved(&mut bench, by_home, is_open);
                    let file = format!("restees-{name}-{}-{look}.png", size[0]);
                    bench.window.render().unwrap().save(folder.join(file)).unwrap();
                }
            }
        }
    }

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

/// Le cadre du clavier se montre après une touche, et s'en va au premier clic. Un menu refermé laisse le clavier où il était.
#[test]
fn un_clic_efface_le_cadre_du_clavier() {
    let rings = |window: &Window| {
        let magenta = kyf_desktop::theme::Palette::now(&window.ctx).focus;
        let shapes = window.output().shapes.iter();
        let rings = shapes.filter(|clipped| match &clipped.shape {
            egui::Shape::Rect(rect) => rect.stroke.color == magenta && rect.stroke.width == 2.0,
            _ => false,
        });
        rings.count()
    };
    for size in [[470.0, 540.0], [900.0, 700.0]] {
        for with_menu in [false, true] {
            let mut hall = Hall::new(size, lines());
            let bench = &mut hall.bench;
            bench.go_to("Étage type");
            bench.window.run();
            assert_eq!(rings(&bench.window), 1, "{size:?}");
            let own = row(&bench.window, "Étage type");
            // La souris qui bouge n'efface rien.
            bench.window.event(Event::PointerMoved(own.center()));
            bench.window.run();
            assert_eq!(rings(&bench.window), 1, "{size:?}");
            if with_menu {
                let dots = "Autres actions sur «\u{a0}Étage type\u{a0}»";
                let dots = bench.window.get_by_role_and_label(Role::Button, dots).rect();
                bench.click(dots.center());
                bench.window.run();
                assert_eq!(menu(bench).len(), 7, "{size:?}");
            }
            // À côté des lignes : en cliquer une l'ouvrirait, et la réponse du disque viendrait quand elle veut.
            bench.click(pos2(size[0] / 2.0, size[1] - 3.0));
            bench.window.run();
            assert!(!asked(bench).contains(&"ouvrir"), "{size:?} {with_menu}");
            let keeps = focused(&bench.window).is_some_and(|name| name.starts_with("Étage type"));
            assert_eq!(keeps, with_menu, "{size:?}");
            assert_eq!(rings(&bench.window), 0, "{size:?} {with_menu}");
            if !with_menu {
                continue;
            }
            // Une flèche repart de là, et le cadre revient.
            bench.key(Modifiers::NONE, Key::ArrowDown);
            bench.window.run();
            assert!(focused(&bench.window).is_some_and(|name| name.starts_with("Atelier")));
            assert_eq!(rings(&bench.window), 1, "{size:?}");
        }
    }
}
