//! Exporter le schéma : choisir le format, masquer, dire où. Le schéma ouvert et son fichier ne changent jamais.

use super::home::{Hall, drafts, hall, hold, names};
use super::*;
use crate::modify::click;
use kyf_app::exporting::texts;
use kyf_app::exporting::{Format, Unwritten, Writer, writer};
use std::sync::Condvar;

const EXPORT: &str = "Exporter…";
const CHOOSE: &str = "Choisir le dossier…";
const CANCEL: &str = "Annuler";
const TITLE: &str = "Exporter le schéma";
const DRAWIO: &str = "draw.io. À retoucher dans draw.io.";
const VISIO: &str = "Visio (.vsdx). Expérimental. À retoucher dans Visio.";
const KYFTOPO: &str = "kyfTopo (.kyftopo). Tout, pour le rouvrir ici.";
const REVEAL: &str = "Ouvrir le dossier";

/// Le schéma du siège, dans une fenêtre de cette taille.
fn siege(builder: HarnessBuilder<App>) -> Bench {
    let mut bench = Bench::with(builder, Sample::Siege);
    bench
        .window
        .state_mut()
        .set_exports(writer(Some(bench.folder.folders())));
    bench.window.run();
    bench
}

fn bench() -> Bench {
    siege(builder(Theme::Light, [1280.0, 800.0], 1.0))
}

fn has(window: &Window, label: &str) -> bool {
    window.query_all_by_label(label).next().is_some()
}

/// Le bouton du bas est prêt : ce qui est demandé est écrit en mémoire.
fn is_ready(window: &Window) -> bool {
    let mut all = window.query_all_by_label(CHOOSE);
    all.any(|node| !node.accesskit_node().is_disabled())
}

fn ready(bench: &mut Bench) {
    bench.window.run();
    bench.until("l'export est prêt", is_ready);
    bench.window.run();
}

/// Par le bouton de la barre, ou par « ··· » s'il n'y est pas.
fn begin(bench: &mut Bench) {
    bench.window.run();
    if !has(&bench.window, EXPORT) {
        bench.window.get_by_label("Autres commandes").click();
        bench.window.run();
    }
    bench.window.get_by_label(EXPORT).click();
    ready(bench);
}

/// « Annuler » est aussi dans la barre, derrière : celui de la fenêtre vient après.
fn last<'a>(window: &'a Window, label: &'a str) -> egui_kittest::Node<'a> {
    window.query_all_by_label(label).last().unwrap()
}

fn press(bench: &mut Bench, label: &str) {
    last(&bench.window, label).click_accesskit();
    bench.window.run();
}

/// La case dont le nom commence par « Masquer » et finit ainsi.
fn hide(bench: &mut Bench, end: &str) {
    let label = {
        let nodes = bench.window.root().children_recursive();
        let mut labels = nodes.filter_map(|node| node.accesskit_node().label());
        labels
            .find(|label| label.starts_with("Masquer\u{a0}: ") && label.ends_with(end))
            .unwrap()
    };
    press(bench, &label);
    ready(bench);
}

fn done(bench: &mut Bench, words: &str) {
    bench.until(words, |window| message(window).contains(words));
    bench.window.run();
}

/// Tout le parcours au clavier, et le schéma reste ce qu'il était.
#[test]
fn exporter_au_clavier_sans_rien_changer_au_schema() {
    let mut bench = bench();
    let path = bench.folder.at("Mon plan.kyftopo");
    bench.save_as(&path);
    bench.change();
    bench.key(CONTROL, Key::S);
    bench.until("enregistrer", |window| state(window) == State::Saved);
    bench.window.run();
    let (file, document) = (
        std::fs::read(&path).unwrap(),
        bench.window.state().session().document().clone(),
    );
    let version = bench.window.state().session().version();
    bench.window.get_by_label(EXPORT).focus();
    bench.window.run();
    bench.key(Modifiers::NONE, Key::Enter);
    ready(&mut bench);
    assert_eq!(focused(&bench.window).as_deref(), Some(KYFTOPO));
    // Bas passe au format suivant, et s'arrête au dernier qui marche.
    for wanted in [DRAWIO, VISIO, VISIO] {
        bench.key(Modifiers::NONE, Key::ArrowDown);
        bench.window.run();
        assert_eq!(focused(&bench.window).as_deref(), Some(wanted));
    }
    bench.key(Modifiers::NONE, Key::ArrowUp);
    ready(&mut bench);
    assert_eq!(focused(&bench.window).as_deref(), Some(DRAWIO));
    let to = bench.folder.at("Pour le client.drawio");
    bench.plan(&[&to]);
    let mut tabs = 0;
    while focused(&bench.window).as_deref() != Some(CHOOSE) {
        bench.key(Modifiers::NONE, Key::Tab);
        tabs += 1;
        assert!(tabs < 12, "le bouton ne s'atteint pas");
    }
    bench.key(Modifiers::NONE, Key::Enter);
    done(&mut bench, "«\u{a0}Pour le client.drawio\u{a0}» exporté.");
    assert!(!has(&bench.window, TITLE));
    let wanted = bench.planned.wanted.lock().unwrap().last().cloned();
    let name = "Mon plan.drawio".to_owned();
    let Some(Wanted::Export(Some(_), own, Format::DrawIo)) = wanted else {
        panic!("Windows n'a rien demandé : {wanted:?}");
    };
    assert_eq!(own, name);
    let text = std::fs::read_to_string(&to).unwrap();
    assert!(text.contains(&document.devices()[0].name));
    press(&mut bench, REVEAL);
    let revealed = bench.planned.revealed.lock().unwrap().clone();
    assert_eq!(revealed, [kyf_app::files::shown_path(&to)]);
    // Ni le schéma, ni son fichier, ni son histoire.
    let session = bench.window.state().session();
    assert_eq!(*session.document(), document);
    assert_eq!(session.version(), version);
    assert!(session.can_undo() && !session.can_redo());
    assert_eq!(std::fs::read(&path).unwrap(), file);
    assert_eq!(bench.names(), ["Mon plan"]);
}

#[test]
fn ce_qui_est_masque_n_est_pas_dans_le_fichier_ni_dans_son_nom() {
    let mut bench = bench();
    begin(&mut bench);
    press(&mut bench, DRAWIO);
    ready(&mut bench);
    hide(&mut bench, "adresses IP");
    hide(&mut bench, "noms d'équipements");
    let to = bench.folder.at("Sans rien.drawio");
    bench.plan(&[&to]);
    press(&mut bench, CHOOSE);
    done(&mut bench, "exporté, adresses IP et noms masqués");
    let text = std::fs::read_to_string(&to).unwrap();
    let document = bench.window.state().session().document().clone();
    for device in document.devices() {
        if let Some(address) = &device.address {
            assert!(!text.contains(&**address), "{address}");
        }
    }
    assert!(text.contains("Équipement 1") && text.contains("Adresse 1"));
    assert!(!text.contains("SW-Core"));
}

#[test]
fn rien_ne_se_remplace_sans_question() {
    let mut bench = bench();
    let own = bench.folder.at("Siege.kyftopo");
    bench.save_as(&own);
    let mine = std::fs::read(&own).unwrap();
    begin(&mut bench);
    // Le fichier du schéma ouvert : jamais.
    bench.plan(&[&own]);
    press(&mut bench, CHOOSE);
    bench.until("le refus", |window| {
        has(window, "«\u{a0}Siege.kyftopo\u{a0}» n'est pas écrit")
    });
    bench.window.run();
    assert_eq!(focused(&bench.window).as_deref(), Some("Choisir un autre nom…"));
    assert_eq!(std::fs::read(&own).unwrap(), mine);
    // Un autre nom, sans extension : Windows n'a pas parlé du fichier qui existe déjà.
    let there = bench.folder.at("Copie.kyftopo");
    std::fs::write(&there, b"ancien").unwrap();
    bench.plan(&[&bench.folder.at("Copie")]);
    bench.key(Modifiers::NONE, Key::Enter);
    bench.until("la question", |window| {
        has(window, "Remplacer «\u{a0}Copie.kyftopo\u{a0}»\u{a0}?")
    });
    bench.window.run();
    assert_eq!(std::fs::read(&there).unwrap(), b"ancien");
    // Échap n'écrit rien et revient aux choix.
    bench.key(Modifiers::NONE, Key::Escape);
    bench.window.run();
    assert!(has(&bench.window, TITLE));
    assert_eq!(std::fs::read(&there).unwrap(), b"ancien");
    bench.plan(&[&bench.folder.at("Copie")]);
    press(&mut bench, CHOOSE);
    bench.until("la question", |window| has(window, "Remplacer"));
    press(&mut bench, "Remplacer");
    done(&mut bench, "«\u{a0}Copie.kyftopo\u{a0}» exporté.");
    assert_eq!(read(&there), *bench.window.state().session().document());
}

#[test]
fn le_dessin_importe_ne_se_remplace_pas() {
    let mut bench = bench();
    let drawing = bench.folder.at("Agence.drawio");
    let pages = super::importing::drawing(&[("Rez", 1, 1)]);
    std::fs::write(&drawing, &pages).unwrap();
    bench.plan(&[&drawing]);
    bench.key(CONTROL, Key::O);
    bench.until("le compte rendu", |window| has(window, "Garder"));
    bench.window.run();
    press(&mut bench, "Garder");
    settle(&mut bench.window);
    begin(&mut bench);
    press(&mut bench, DRAWIO);
    ready(&mut bench);
    bench.plan(&[&drawing]);
    press(&mut bench, CHOOSE);
    bench.until("le refus", |window| {
        has(window, "«\u{a0}Agence.drawio\u{a0}» n'est pas écrit")
    });
    assert_eq!(std::fs::read_to_string(&drawing).unwrap(), pages);
}

/// Échap et « Annuler » ferment sans rien écrire, et le clavier revient d'où il venait.
#[test]
fn renoncer_ne_laisse_rien() {
    let mut bench = bench();
    for by_key in [true, false] {
        bench.window.get_by_label(EXPORT).focus();
        bench.window.run();
        bench.key(Modifiers::NONE, Key::Enter);
        ready(&mut bench);
        if by_key {
            bench.key(Modifiers::NONE, Key::Escape);
        } else {
            press(&mut bench, CANCEL);
        }
        bench.window.run();
        assert!(!has(&bench.window, TITLE));
        assert_eq!(focused(&bench.window).as_deref(), Some(EXPORT));
    }
    assert!(bench.planned.wanted.lock().unwrap().is_empty());
}

/// Une valeur masquée qui se lit encore est annoncée, et ce qui n'existe pas n'a pas de ligne.
#[test]
fn la_fenetre_ne_dit_que_ce_qui_est_vrai() {
    let mut bench = Bench::new();
    bench.window.state_mut().set_exports(writer(None));
    begin(&mut bench);
    assert!(has(&bench.window, "Ni adresse, ni nom d'équipement."));
    press(&mut bench, CANCEL);
    let mut document = template(0);
    let mut devices = document.devices().to_vec();
    devices[0].name = "Port".to_owned();
    document = Document::new("Port 1", devices, document.links().to_vec()).unwrap();
    bench.start_from(document);
    begin(&mut bench);
    let said = |bench: &Bench, text: &str| shows(&bench.window, text);
    assert!(!said(&bench, "série") && !said(&bench, "note"));
    assert!(!said(&bench, "\u{a0}» reste dans"));
    hide(&mut bench, "noms d'équipements");
    assert!(said(&bench, "«\u{a0}Port\u{a0}» reste dans"));
    // Une case cochée reste en vue, même si le schéma n'a plus rien à masquer.
    press(&mut bench, CANCEL);
    bench.start_from(Document::new("Vide", Vec::new(), Vec::new()).unwrap());
    begin(&mut bench);
    hide(&mut bench, "nom d'équipement");
    assert!(said(&bench, "Ni adresse, ni nom d'équipement."));
    for (name, help) in [
        ("Image SVG", "Nette à toute taille."),
        ("PDF", "Une page par feuille."),
    ] {
        let card = format!("{name}. {help}");
        assert!(bench.window.get_by_label(&card).accesskit_node().is_disabled());
    }
}

/// Un schéma dont deux noms masqués se lisent encore dans le titre.
fn ambiguous(bench: &mut Bench) {
    let mut devices = template(0).devices().to_vec();
    devices[0].name = "Port".to_owned();
    devices[1].name = "SW".to_owned();
    let document = Document::new("Port 1 et SW", devices, template(0).links().to_vec());
    bench.start_from(document.unwrap());
}

/// L'avis sur les noms qui restent passe avant tout le reste, et se voit en entier. La case ne bouge pas sous la souris, ni en la
/// cochant, ni en la décochant. Le message de la fin le redit.
#[test]
fn l_avis_vient_en_premier_sans_faire_bouger_la_case() {
    let names = |window: &Window| {
        let nodes = window.root().children_recursive();
        let mut rows = nodes.filter(|node| node.accesskit_node().role() == Role::CheckBox);
        rows.find(|node| {
            node.accesskit_node()
                .label()
                .is_some_and(|label| label.ends_with("noms d'équipements"))
        })
        .unwrap()
        .rect()
    };
    let spot = |window: &Window, label: &str| window.query_all_by_label(label).last().unwrap().rect();
    for size in [
        [470.0, 540.0],
        [713.0, 640.0],
        [919.0, 500.0],
        [1280.0, 800.0],
        [3440.0, 1440.0],
    ] {
        for card in [None, Some(DRAWIO)] {
            let mut bench = siege(builder(Theme::Light, size, 1.0));
            ambiguous(&mut bench);
            begin(&mut bench);
            match card {
                Some(card) if size[0] >= 560.0 => press(&mut bench, card),
                Some(_) => {
                    press(
                        &mut bench,
                        "Format\u{a0}: kyfTopo (.kyftopo). Tout, pour le rouvrir ici.",
                    );
                    press(&mut bench, "draw.io");
                }
                None => {}
            }
            ready(&mut bench);
            // Le clavier amène la case en vue ; la souris fait le reste.
            let label = "Masquer\u{a0}: 9 noms d'équipements";
            bench.window.get_by_label(label).focus();
            bench.window.run();
            let before = names(&bench.window);
            for is_hidden in [true, false, true] {
                click(&mut bench.window, before.center(), Modifiers::NONE);
                // Même pendant que l'export se prépare, image par image.
                for _ in 0..400 {
                    bench.window.step();
                    let now = names(&bench.window);
                    assert!(
                        (now.min - before.min).length() < 1.0,
                        "{size:?} {card:?} {before:?} {now:?}"
                    );
                    if is_ready(&bench.window) && has(&bench.window, texts::LEFT) == is_hidden {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(2));
                }
                bench.window.run();
                let now = names(&bench.window);
                assert!(
                    (now.min - before.min).length() < 1.0,
                    "{size:?} {card:?} {before:?} {now:?}"
                );
                assert_eq!(has(&bench.window, texts::LEFT), is_hidden, "{size:?}");
            }
            // En entier, au-dessus de la case et de tout ce qui se voit encore à droite.
            let notice = spot(&bench.window, texts::LEFT);
            let line = "«\u{a0}Port\u{a0}» reste dans 1 texte, comme «\u{a0}Port 1 et SW\u{a0}»";
            let line = spot(&bench.window, line);
            assert!(
                notice.max.y <= line.min.y && line.max.y < before.min.y,
                "{size:?} {notice:?} {line:?}"
            );
            let top = spot(&bench.window, "Exporter le schéma").max.y;
            assert!(
                notice.min.y > top && notice.min.y < top + 60.0,
                "{size:?} {top} {notice:?}"
            );
        }
    }
    let mut bench = bench();
    ambiguous(&mut bench);
    begin(&mut bench);
    hide(&mut bench, "noms d'équipements");
    bench.plan(&[&bench.folder.at("Plan.kyftopo")]);
    press(&mut bench, CHOOSE);
    done(&mut bench, "exporté, noms masqués, sauf 2 noms.");
}

/// Retient une écriture qui échouera.
struct Gate(Arc<(Mutex<bool>, Condvar)>);

impl Gate {
    /// Laisse l'écriture échouer, et la fenêtre l'apprendre.
    fn open(self, bench: &mut Bench) {
        *self.0.0.lock().unwrap() = true;
        self.0.1.notify_all();
        for _ in 0..40 {
            bench.window.step();
            std::thread::sleep(Duration::from_millis(5));
        }
        bench.window.run();
    }
}

/// Une écriture qui n'aboutit pas avant qu'on le dise, et qui échoue.
fn failing_late(bench: &mut Bench) -> Gate {
    let gate = Arc::new((Mutex::new(false), Condvar::new()));
    let own = Arc::clone(&gate);
    let slow: Writer = Arc::new(move |_| {
        let mut open = own.0.lock().unwrap();
        while !*open {
            open = own.1.wait(open).unwrap();
        }
        Err(Unwritten::Crash)
    });
    bench.window.state_mut().set_exports(slow);
    Gate(gate)
}

/// Fermer pendant l'écriture ne l'arrête pas, et un échec se dit quand même.
#[test]
fn une_ecriture_lente_n_enferme_personne() {
    let mut bench = bench();
    let gate = failing_late(&mut bench);
    begin(&mut bench);
    bench.plan(&[&bench.folder.at("Lent.kyftopo")]);
    press(&mut bench, CHOOSE);
    bench.window.run();
    assert!(shows(&bench.window, "Écriture du fichier…"));
    assert!(!is_ready(&bench.window));
    bench.key(Modifiers::NONE, Key::Escape);
    bench.window.run();
    assert!(!has(&bench.window, TITLE));
    gate.open(&mut bench);
    done(&mut bench, "«\u{a0}Lent.kyftopo\u{a0}» n'a pas pu s'écrire.");
}

/// L'accueil ne montre aucun schéma : rien ne s'y exporte, même avec un onglet ouvert derrière.
#[test]
fn rien_ne_s_exporte_depuis_l_accueil() {
    let mut bench = bench();
    bench.window.get_by_label("Accueil").click();
    bench.window.run();
    assert!(bench.window.state().is_home());
    assert_eq!(bench.window.state().tabs().all().len(), 1);
    assert!(!has(&bench.window, EXPORT) && !has(&bench.window, "Autres commandes"));
    bench.key(CONTROL | Modifiers::SHIFT, Key::E);
    bench.window.run();
    assert!(bench.window.state().is_home() && !has(&bench.window, TITLE));
    assert!(bench.planned.wanted.lock().unwrap().is_empty());
}

/// Le message de l'export passe devant « Annuler » d'une ligne retirée, puis le rend.
#[test]
fn l_export_ne_perd_pas_une_ligne_retiree() {
    let Hall { mut bench, .. } = hall();
    bench
        .window
        .state_mut()
        .set_exports(writer(Some(bench.folder.folders())));
    drafts(&mut bench, 1);
    let before = names(&bench.window);
    hold(&mut bench, Key::Delete, 0);
    assert!(message(&bench.window).contains("écarté"));
    bench.key(CONTROL, Key::N);
    bench.start_from(template(1));
    begin(&mut bench);
    let to = bench.folder.at("Plan.kyftopo");
    bench.plan(&[&to]);
    press(&mut bench, CHOOSE);
    done(&mut bench, "exporté");
    let left = |bench: &Bench| bench.window.state().tabs().closed_drafts().count();
    assert_eq!(left(&bench), 1);
    press(&mut bench, REVEAL);
    assert_eq!(bench.planned.revealed.lock().unwrap().len(), 1);
    assert!(
        message(&bench.window).contains("écarté"),
        "{}",
        message(&bench.window)
    );
    // Celui du message est le plus bas : l'autre est dans la barre.
    let undo = bench.window.query_all_by_label(CANCEL).map(|node| node.rect());
    let undo = undo.max_by(|one, other| one.top().total_cmp(&other.top()));
    click(&mut bench.window, undo.unwrap().center(), Modifiers::NONE);
    bench.window.run();
    assert!(!message(&bench.window).contains("écarté"));
    bench.window.get_by_label("Accueil").click();
    bench.window.run();
    assert_eq!(names(&bench.window), before);
}

/// Un échec arrivé pendant qu'une ligne se rend encore attend son tour, et se dit.
#[test]
fn un_echec_attend_qu_une_ligne_ne_se_rende_plus() {
    let Hall { mut bench, .. } = hall();
    drafts(&mut bench, 1);
    bench.key(CONTROL, Key::N);
    bench.start_from(template(1));
    let gate = failing_late(&mut bench);
    begin(&mut bench);
    bench.plan(&[&bench.folder.at("Lent.kyftopo")]);
    press(&mut bench, CHOOSE);
    bench.key(Modifiers::NONE, Key::Escape);
    bench.window.get_by_label("Accueil").click();
    bench.window.run();
    let draft = names(&bench.window);
    let draft = draft.iter().rfind(|name| name.starts_with("Nouveau schéma"));
    bench.go_to(&draft.unwrap().clone());
    hold(&mut bench, Key::Delete, 0);
    assert!(message(&bench.window).contains("écarté"));
    gate.open(&mut bench);
    assert!(message(&bench.window).contains("écarté"));
    wait(&mut bench.window, 12.0);
    bench.key(Modifiers::NONE, Key::Escape);
    bench.window.run();
    done(&mut bench, "«\u{a0}Lent.kyftopo\u{a0}» n'a pas pu s'écrire.");
}

/// Un `.kyftopo` exporté est pour quelqu'un d'autre : il n'entre dans les récents que si on l'ouvre.
#[test]
fn un_export_n_entre_pas_dans_les_recents() {
    let mut bench = Bench::new();
    bench
        .window
        .state_mut()
        .set_exports(writer(Some(bench.folder.folders())));
    let path = bench.file("Siege.kyftopo", template(1));
    bench.open(&[&path]);
    begin(&mut bench);
    let copy = bench.folder.at("Copie.kyftopo");
    bench.plan(&[&copy]);
    press(&mut bench, CHOOSE);
    done(&mut bench, "exporté");
    bench.window.get_by_label("Accueil").click();
    bench.until("sa ligne", |window| names(window) == ["Siege"]);
    // Ni au lancement suivant.
    bench.crash(Vec::new());
    bench.until("sa ligne", |window| names(window) == ["Siege"]);
    bench.open(&[&copy]);
    bench.window.get_by_label("Accueil").click();
    bench.until("les deux", |window| names(window).len() == 2);
    assert!(names(&bench.window).contains(&"Copie".to_owned()));
}

/// Du mobile au très large : le bas reste visible, et rien ne sort de la fenêtre.
#[test]
fn la_fenetre_tient_a_toutes_les_tailles() {
    for size in [
        [470.0, 540.0],
        [560.0, 600.0],
        [713.0, 640.0],
        [919.0, 500.0],
        [1280.0, 800.0],
        [3440.0, 1440.0],
    ] {
        let mut bench = siege(builder(Theme::Dark, size, 1.0));
        begin(&mut bench);
        if size[0] < 560.0 {
            let list = "Format\u{a0}: kyfTopo (.kyftopo). Tout, pour le rouvrir ici.";
            assert_eq!(focused(&bench.window).as_deref(), Some(list));
            bench.key(Modifiers::NONE, Key::Enter);
            bench.window.run();
            press(&mut bench, "Visio (.vsdx)");
        } else {
            press(&mut bench, VISIO);
        }
        ready(&mut bench);
        assert!(shows(&bench.window, "Dans Visio, ceci change\u{a0}:"));
        for label in [CANCEL, CHOOSE] {
            let place = last(&bench.window, label).rect();
            assert!(
                place.min.x >= 0.0 && place.max.x <= size[0] && place.max.y <= size[1],
                "{size:?} : {label} {place:?}"
            );
        }
    }
}

#[cfg(windows)]
mod images {
    use super::*;
    use std::sync::PoisonError;

    #[test]
    #[ignore = "ne contrôle rien : à lancer avec --ignored pour regarder les images"]
    fn ecrire_exporter() {
        let folder = std::env::var_os("KYFTOPO_CAPTURES").map(PathBuf::from).unwrap();
        let _turn = crate::images::TURN.lock().unwrap_or_else(PoisonError::into_inner);
        std::fs::create_dir_all(&folder).unwrap();
        type Act = fn(&mut Bench);
        let scenes: [(&str, Act); 8] = [
            ("e8-ambigu-fait", |bench| {
                ambiguous(bench);
                begin(bench);
                choose(bench, DRAWIO, "draw.io");
                hide(bench, "noms d'équipements");
                bench.plan(&[&bench.folder.at("Plan du siege.drawio")]);
                press(bench, CHOOSE);
                done(bench, "sauf 2 noms");
            }),
            ("e1-kyftopo", begin),
            ("e2-visio", |bench| {
                begin(bench);
                choose(bench, VISIO, "Visio (.vsdx)");
            }),
            ("e3-drawio-masque", |bench| {
                begin(bench);
                choose(bench, DRAWIO, "draw.io");
                hide(bench, "adresses IP");
                hide(bench, "noms d'équipements");
            }),
            ("e4-liste", |bench| {
                begin(bench);
                let list = "Format\u{a0}: kyfTopo (.kyftopo). Tout, pour le rouvrir ici.";
                if has(&bench.window, list) {
                    press(bench, list);
                }
            }),
            ("e5-fait", |bench| {
                begin(bench);
                choose(bench, VISIO, "Visio (.vsdx)");
                hide(bench, "adresses IP");
                bench.plan(&[&bench.folder.at("Plan du siege.vsdx")]);
                press(bench, CHOOSE);
                done(bench, "exporté");
            }),
            ("e6-refus", |bench| {
                let own = bench.folder.at("Siege.kyftopo");
                bench.save_as(&own);
                begin(bench);
                bench.plan(&[&own]);
                press(bench, CHOOSE);
                bench.until("le refus", |window| has(window, "Choisir un autre nom…"));
            }),
            ("e7-ambigu", |bench| {
                ambiguous(bench);
                begin(bench);
                hide(bench, "noms d'équipements");
            }),
        ];
        let wanted = std::env::var("KYFTOPO_SCENE").unwrap_or_default();
        for (name, act) in scenes.into_iter().filter(|(name, _)| name.contains(&wanted)) {
            for (tone, theme, high) in [
                ("clair", Theme::Light, false),
                ("fonce", Theme::Dark, false),
                ("contraste", Theme::Dark, true),
            ] {
                for size in [[470.0, 540.0], [713.0, 640.0], [1280.0, 800.0], [3440.0, 1440.0]] {
                    let mut bench = siege(builder(theme, size, 1.0).wgpu());
                    theme::set_contrast(&bench.window.ctx, high);
                    act(&mut bench);
                    bench.window.run_steps(12);
                    let path = folder.join(format!("{name}-{tone}-{}.png", size[0]));
                    bench.window.render().unwrap().save(path).unwrap();
                }
            }
        }
    }

    fn choose(bench: &mut Bench, card: &str, line: &str) {
        if has(&bench.window, card) {
            press(bench, card);
        } else {
            press(
                bench,
                "Format\u{a0}: kyfTopo (.kyftopo). Tout, pour le rouvrir ici.",
            );
            press(bench, line);
        }
        ready(bench);
    }
}
