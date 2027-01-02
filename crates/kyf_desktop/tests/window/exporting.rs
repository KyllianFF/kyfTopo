//! Exporter le schéma : choisir le format, masquer, dire où. Le schéma ouvert et son fichier ne changent jamais.

use super::home::{Hall, drafts, hall, hold, names};
use super::*;
use crate::modify::click;
use kyf_app::exporting::texts;
use kyf_app::exporting::{Format, Unwritten, Writer, writer};
use std::sync::Condvar;

const EXPORT: &str = "Exporter";
/// La même chose, dans le menu de kyfTopo.
const LINE: &str = "Exporter…";
const CHOOSE: &str = "Choisir le dossier…";
const CANCEL: &str = "Annuler";
const TITLE: &str = "Exporter le schéma";
const DRAWIO: &str = "draw.io. À retoucher dans draw.io.";
const VISIO: &str = "Visio (.vsdx). Expérimental. À retoucher dans Visio.";
pub(super) const SVG: &str = "Image SVG. Nette à toute taille.";
const PNG: &str = "Image PNG. Pour un message ou un document.";
const PDF: &str = "PDF. Une page par feuille. À imprimer, à archiver.";
pub(super) const CSV: &str = "Tableau (.csv). Les équipements ou l'adressage, pour un tableur.";
const KYFTOPO: &str = "kyfTopo (.kyftopo). Tout, pour le rouvrir ici.";
const KYFREV: &str = "kyfRev (.json). Pour le rouvrir dans kyfRev.";
const REVEAL: &str = "Ouvrir le dossier";

mod export_pages;
mod export_relations;
mod export_sheets;
pub(super) use export_sheets::inventory;

/// Le schéma du siège, dans une fenêtre de cette taille.
pub(super) fn siege(builder: HarnessBuilder<App>) -> Bench {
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

/// Par le bouton de l'en-tête, ou par le menu de kyfTopo s'il n'y est pas.
pub(super) fn begin(bench: &mut Bench) {
    let name = in_header(&mut bench.window, EXPORT, LINE);
    bench.window.get_by_label(name).click();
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

/// Choisit un format : sa carte, ou `line` dans la liste d'une fenêtre étroite.
pub(super) fn choose(bench: &mut Bench, card: &str, line: &str) {
    if has(&bench.window, card) {
        press(bench, card);
    } else {
        press(bench, &format!("Format\u{a0}: {KYFTOPO}"));
        press(bench, line);
    }
    ready(bench);
}

/// Le nom entier de la case qui commence par « Masquer » et finit ainsi.
pub(super) fn to_hide(window: &Window, end: &str) -> String {
    let nodes = window.root().children_recursive();
    let mut labels = nodes.filter_map(|node| node.accesskit_node().label());
    labels
        .find(|label| label.starts_with("Masquer\u{a0}: ") && label.ends_with(end))
        .unwrap()
}

/// Coche ou décoche cette case.
fn hide(bench: &mut Bench, end: &str) {
    let label = to_hide(&bench.window, end);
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
    let name = in_header(&mut bench.window, EXPORT, LINE);
    bench.window.get_by_label(name).focus();
    bench.window.run();
    bench.key(Modifiers::NONE, Key::Enter);
    ready(&mut bench);
    assert_eq!(focused(&bench.window).as_deref(), Some(KYFTOPO));
    // Bas passe au format suivant, et s'arrête au dernier.
    for wanted in [KYFREV, DRAWIO, VISIO, SVG, PNG, PDF, CSV, CSV] {
        bench.key(Modifiers::NONE, Key::ArrowDown);
        bench.window.run();
        assert_eq!(focused(&bench.window).as_deref(), Some(wanted));
    }
    for _ in 0..5 {
        bench.key(Modifiers::NONE, Key::ArrowUp);
        bench.window.run();
    }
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
    hide(&mut bench, "adresses IP et MAC");
    hide(&mut bench, "noms d'équipements");
    let to = bench.folder.at("Sans rien.drawio");
    bench.plan(&[&to]);
    press(&mut bench, CHOOSE);
    done(&mut bench, "exporté, adresses et noms d'équipements masqués");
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

/// Remplacer un fichier, puis l'écrire sans protection : un clic sur ces boutons, dès que leur question arrive, ne fait rien. Une fois lue,
/// elle répond.
#[test]
fn une_question_de_l_export_ne_repond_pas_trop_tot() {
    for size in [[470.0, 540.0], [1280.0, 800.0]] {
        let mut bench = siege(builder(Theme::Light, size, 1.0));
        let count = Arc::new(Mutex::new(0));
        let seen = Arc::clone(&count);
        let refusing: Writer = Arc::new(move |order| {
            *seen.lock().unwrap() += 1;
            match (order.replaces, order.in_clear) {
                (false, _) => Err(Unwritten::Exists),
                (true, false) => Err(Unwritten::Unprotected),
                (true, true) => Ok(()),
            }
        });
        bench.window.state_mut().set_exports(refusing);
        begin(&mut bench);
        bench.plan(&[&bench.folder.at("Autre")]);
        press(&mut bench, CHOOSE);
        for (rank, button) in ["Remplacer", "Enregistrer sans protection"].iter().enumerate() {
            let what = format!("{size:?} {button}");
            bench.until(button, |window| has(window, button));
            // egui la place à sa deuxième image.
            bench.window.step();
            let at = bench.window.get_by_label(button).rect().center();
            click(&mut bench.window, at, Modifiers::NONE);
            bench.window.run_steps(10);
            assert!(has(&bench.window, button), "{what}");
            assert_eq!(*count.lock().unwrap(), rank + 1, "{what}");
            bench.reads();
            let at = bench.window.get_by_label(button).rect().center();
            click(&mut bench.window, at, Modifiers::NONE);
            bench.window.run_steps(2);
            assert!(!has(&bench.window, button), "{what}");
        }
        done(&mut bench, "exporté");
        assert_eq!(*count.lock().unwrap(), 3, "{size:?}");
    }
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
    // D'un schéma vide, il n'y a pas d'image : le bouton se grise, et la fenêtre dit pourquoi.
    for card in [SVG, PNG, PDF] {
        press(&mut bench, card);
        bench.until("la raison", |window| {
            shows(window, "Rien à exporter\u{a0}: le schéma est vide.")
        });
        assert!(!is_ready(&bench.window));
    }
}

/// Le plan peut cacher ce que le fichier contient : la fenêtre le dit, à toutes les tailles, et seulement quand c'est vrai.
#[test]
fn ce_que_le_plan_cache_se_dit_avant_d_exporter() {
    use kyf_app::display::Level;
    const HIDDEN: &str = "les adresses, que le plan ne montre pas";
    // En vue sans rien faire défiler : on ne valide pas sans l'avoir eue sous les yeux.
    let says = |window: &Window| {
        let line = window
            .query_all_by_label_contains(HIDDEN)
            .last()
            .map(|node| node.rect());
        let end = last(window, CHOOSE).rect().top();
        line.is_some_and(|line| window.ctx.content_rect().contains_rect(line) && line.bottom() < end)
    };
    for size in [[470.0, 540.0], [1280.0, 800.0]] {
        let mut bench = siege(builder(Theme::Light, size, 1.0));
        begin(&mut bench);
        assert!(has(&bench.window, "Ce fichier contient") && !says(&bench.window));
        press(&mut bench, CANCEL);
        let session = bench.window.state_mut().session_mut();
        let command = Level::Names.command(session.document());
        session.play(&command).unwrap();
        settle(&mut bench.window);
        begin(&mut bench);
        assert!(has(&bench.window, "Ce fichier contient") && says(&bench.window));
        // Une fois masquées, elles n'y sont plus.
        hide(&mut bench, "adresses IP et MAC");
        assert!(!shows(&bench.window, HIDDEN));
        hide(&mut bench, "adresses IP et MAC");
        assert!(shows(&bench.window, HIDDEN));
    }
}

/// Un schéma au long titre, avec des ports et des VLAN.
fn long_title(bench: &mut Bench) {
    let own = bench.window.state().session().document().clone();
    let title = "Réseau du siège et de ses trois agences, version de janvier à relire";
    let document = Document::new(title, own.devices().to_vec(), own.links().to_vec()).unwrap();
    let document = document.with_vlans(own.vlans().to_vec()).unwrap();
    bench.start_from(document);
}

/// Dès qu'une case est cochée, une ligne sous les cases dit ce qui reste. Elle se lit en entier, à toutes les tailles.
#[test]
fn ce_qui_n_est_pas_masque_se_dit_sous_les_cases() {
    for size in [
        [470.0, 540.0],
        [560.0, 600.0],
        [713.0, 640.0],
        [1280.0, 800.0],
        [3440.0, 1440.0],
    ] {
        let mut bench = siege(builder(Theme::Light, size, 1.0));
        long_title(&mut bench);
        begin(&mut bench);
        // Une case peut se poser près du clic qui a ouvert la fenêtre : elle attend que l'on ait pu lire.
        wait(&mut bench.window, 0.6);
        let line = |window: &Window| {
            let nodes = window.root().children_recursive();
            let mut nodes = nodes.filter(|node| {
                let said = node.accesskit_node().value();
                said.is_some_and(|said| said.starts_with("Restent lisibles"))
            });
            nodes
                .next()
                .map(|node| (node.accesskit_node().value().unwrap(), node.rect()))
        };
        assert_eq!(line(&bench.window), None);
        if size[0] >= 713.0 {
            // Les deux cases se voient sans rien faire défiler.
            let row = to_hide(&bench.window, "noms d'équipements");
            let row = bench.window.get_by_label(&row).rect();
            assert!(row.height() > 30.0, "{size:?} {row:?}");
        }
        for end in ["adresses IP et MAC", "noms d'équipements"] {
            // La souris : la case se voit déjà, et la ligne doit se voir aussi sans rien faire.
            let label = to_hide(&bench.window, end);
            bench.window.get_by_label(&label).focus();
            bench.window.run();
            let place = bench.window.get_by_label(&label).rect();
            click(&mut bench.window, place.center(), Modifiers::NONE);
            ready(&mut bench);
            let (text, place) = line(&bench.window).unwrap();
            assert!(
                text.contains("le titre «\u{a0}Réseau du siège et de ses trois agences…\u{a0}»"),
                "{text}"
            );
            let foot = last(&bench.window, CHOOSE).rect();
            assert!(
                place.min.x >= 0.0 && place.max.x <= size[0] && place.max.y <= foot.min.y,
                "{size:?} {end} {place:?} {foot:?}"
            );
            let row = bench
                .window
                .get_by_label(&to_hide(&bench.window, "noms d'équipements"))
                .rect();
            assert!(
                (row.max.y..row.max.y + 30.0).contains(&place.min.y),
                "{size:?} {row:?} {place:?}"
            );
        }
        let (text, _) = line(&bench.window).unwrap();
        assert!(
            !text.contains("équipements") && !text.contains("adresses"),
            "{text}"
        );
        for end in ["adresses IP et MAC", "noms d'équipements"] {
            hide(&mut bench, end);
        }
        assert_eq!(line(&bench.window), None);
    }
}

/// Un schéma plein de détails : la phrase reste courte à l'écran, et se lit entière au survol et par le lecteur d'écran.
#[test]
fn les_details_qui_restent_lisibles_se_nomment() {
    for size in [[470.0, 540.0], [1280.0, 800.0]] {
        let mut bench = siege(builder(Theme::Light, size, 1.0));
        let own = bench.window.state().session().document().clone();
        let mut devices = own.devices().to_vec();
        let mut details = kyf_app::model::DeviceDetails::default();
        for (_, _, text) in details.texts_mut() {
            *text = "zorille".to_owned();
        }
        devices[0].details = kyf_app::model::noted(details);
        bench.start_from(Document::new("", devices, own.links().to_vec()).unwrap());
        begin(&mut bench);
        // Les numéros se masquent avec les noms : elle ne les cite pas.
        hide(&mut bench, "noms d'équipements");
        let said = |node: &egui_kittest::Node<'_>| {
            let node = node.accesskit_node();
            node.value().or_else(|| node.label()).unwrap_or_default()
        };
        let whole = |window: &Window| -> Vec<eframe::egui::Rect> {
            let nodes = window.root().children_recursive();
            let ends = |text: &str| {
                text.starts_with("Restent lisibles") && text.contains("systèmes et leurs versions")
            };
            nodes
                .filter(|node| ends(&said(node)))
                .map(|node| node.rect())
                .collect()
        };
        let [place] = whole(&bench.window)[..] else {
            panic!("{size:?}");
        };
        // Trois lignes au plus, là où la phrase entière en prendrait cinq.
        assert!(place.height() < 60.0, "{size:?} {place:?}");
        bench.window.hover_at(place.center());
        wait(&mut bench.window, 1.0);
        let places = whole(&bench.window);
        assert_eq!(places.len(), 2, "{size:?}");
        let is_in = |place: &eframe::egui::Rect| place.min.x >= 0.0 && place.max.x <= size[0];
        assert!(places.iter().all(is_in), "{size:?} {places:?}");
        if let Some(folder) = std::env::var_os("KYFTOPO_CAPTURES").map(PathBuf::from) {
            let name = format!("10-export-{}x{}.png", size[0], size[1]);
            bench.window.render().unwrap().save(folder.join(name)).unwrap();
        }
    }
}

/// Tant que tout tient, cocher les cases ne coupe rien en haut, et elles ne bougent pas : c'est l'aperçu qui cède la place.
#[test]
fn rien_ne_defile_tant_que_tout_tient() {
    for (size, cards) in [
        ([1280.0, 800.0], &[KYFTOPO, KYFREV, DRAWIO, VISIO, SVG, PNG][..]),
        ([713.0, 640.0], &[KYFTOPO][..]),
        ([3440.0, 1440.0], &[KYFTOPO, KYFREV, DRAWIO, VISIO, SVG, PNG][..]),
    ] {
        for (card, format) in cards.iter().zip(Format::ALL) {
            let mut bench = siege(builder(Theme::Light, size, 1.0));
            long_title(&mut bench);
            begin(&mut bench);
            press(&mut bench, card);
            ready(&mut bench);
            let ends = ["adresses IP et MAC", "noms d'équipements"];
            let row = |window: &Window, end| window.get_by_label(&to_hide(window, end)).rect();
            let before = ends.map(|end| row(&bench.window, end));
            for is_hidden in [true, false, true] {
                for (rank, end) in ends.into_iter().enumerate() {
                    click(&mut bench.window, before[rank].center(), Modifiers::NONE);
                    ready(&mut bench);
                    let title = last(&bench.window, texts::change(format)).rect();
                    let top = last(&bench.window, "Format").rect().min.y;
                    let what = format!("{size:?} {format:?} {is_hidden} {end} {title:?}");
                    // Coupé, il serait moins haut, ou contre le bord.
                    assert!(title.height() > 17.0 && title.min.y > top + 5.0, "{what}");
                    for (end, before) in ends.iter().zip(before) {
                        let now = row(&bench.window, *end);
                        assert!(
                            (now.min - before.min).length() < 1.0 && now.height() > 30.0,
                            "{what} {before:?} {now:?}"
                        );
                    }
                }
            }
        }
    }
}

/// Le siège, dont deux noms sont trop longs pour le plan.
fn long_names(bench: &mut Bench) {
    let own = bench.window.state().session().document().clone();
    let mut devices = own.devices().to_vec();
    for (rank, device) in devices.iter_mut().take(2).enumerate() {
        device.name =
            format!("Commutateur de la salle des machines du bâtiment nord, deuxième étage, baie {rank}");
    }
    let document = Document::new("Nouveau schéma", devices, own.links().to_vec()).unwrap();
    let document = document.with_vlans(own.vlans().to_vec()).unwrap();
    bench.start_from(document.with_cabling(own.cabling()).with_labels(own.labels()));
}

/// La ligne sur les noms coupés ne fait rien défiler : l'aperçu lui cède sa place. Masquer les noms l'enlève, et la case ne bouge pas.
#[test]
fn les_noms_coupes_se_disent_sans_faire_defiler() {
    let said = "2 noms coupés, entiers dans draw.io et Visio";
    let ends = ["adresses IP et MAC", "noms d'équipements"];
    let rows = |window: &Window| ends.map(|end| window.get_by_label(&to_hide(window, end)).rect());
    for size in [[900.0, 660.0], [900.0, 700.0], [1280.0, 800.0]] {
        for (card, name) in [(SVG, "Image SVG"), (PNG, "Image PNG")] {
            let open = |is_long: bool| {
                let mut bench = siege(builder(Theme::Light, size, 1.0));
                if is_long {
                    long_names(&mut bench);
                }
                begin(&mut bench);
                choose(&mut bench, card, name);
                assert_eq!(has(&bench.window, said), is_long, "{size:?} {card}");
                bench
            };
            open(false);
            let mut bench = open(true);
            // Coupé en haut ou en bas, l'un d'eux serait moins haut, ou contre le bord.
            let title = last(&bench.window, texts::change(Format::Png)).rect();
            let top = last(&bench.window, "Format").rect().min.y;
            let now = rows(&bench.window);
            assert!(
                title.height() > 17.0 && title.min.y > top + 5.0 && now.iter().all(|row| row.height() > 30.0),
                "{size:?} {card} {title:?} {now:?}"
            );
            let note = last(&bench.window, said).rect();
            assert!(note.height() > 17.0 && note.max.y < now[0].min.y, "{note:?}");
            hide(&mut bench, ends[1]);
            assert!(!has(&bench.window, said));
            assert!((rows(&bench.window)[1].min - now[1].min).length() < 1.0);
        }
    }
    // Étroite, la partie droite défile déjà : la ligne y est aussi.
    let mut bench = siege(builder(Theme::Light, [470.0, 540.0], 1.0));
    long_names(&mut bench);
    begin(&mut bench);
    choose(&mut bench, PNG, "Image PNG");
    assert!(has(&bench.window, said));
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
    done(&mut bench, "exporté, noms d'équipements masqués, sauf 2 noms.");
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

/// Les fichiers comptés au moment du oui, celui d'un onglet fermé compris : Ctrl+Maj+T le rouvrirait.
#[test]
fn le_fichier_d_un_onglet_ferme_ne_se_remplace_pas() {
    let mut bench = bench();
    let own = bench.file("Ferme.kyftopo", template(0));
    let mine = std::fs::read(&own).unwrap();
    bench.open(&[&own]);
    bench.key(CONTROL, Key::W);
    bench.until("fermer", |window| {
        window.state().tabs().closed_files().next().is_some()
    });
    bench.window.run();
    if bench.window.state().is_home() {
        bench.key(CONTROL, Key::N);
        bench.window.run();
    }
    begin(&mut bench);
    bench.plan(&[&own]);
    press(&mut bench, CHOOSE);
    bench.until("le refus", |window| {
        has(window, "«\u{a0}Ferme.kyftopo\u{a0}» n'est pas écrit")
    });
    bench.key(Modifiers::NONE, Key::Escape);
    bench.window.run();
    assert_eq!(std::fs::read(&own).unwrap(), mine);
    // « Remplacer » recompte les fichiers : ils ont pu changer depuis la question.
    let orders = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&orders);
    let refusing: Writer = Arc::new(move |order| {
        seen.lock().unwrap().push(order.open.clone());
        if order.replaces {
            Ok(())
        } else {
            Err(Unwritten::Exists)
        }
    });
    bench.window.state_mut().set_exports(refusing);
    bench.plan(&[&bench.folder.at("Autre")]);
    press(&mut bench, CHOOSE);
    bench.until("la question", |window| has(window, "Remplacer"));
    press(&mut bench, "Remplacer");
    done(&mut bench, "exporté");
    let orders = orders.lock().unwrap();
    assert_eq!(orders.len(), 2);
    let own = kyf_app::files::shown_path(&own);
    for open in &*orders {
        assert!(
            open.iter().any(|path| kyf_app::files::shown_path(path) == own),
            "{open:?}"
        );
    }
}

/// L'avis se déplie pour montrer toute la liste, à la souris comme au clavier, et la case reste visible.
#[test]
fn tout_l_avis_se_lit() {
    for size in [[470.0, 540.0], [713.0, 640.0], [1280.0, 800.0], [3440.0, 1440.0]] {
        let mut bench = siege(builder(Theme::Light, size, 1.0));
        many_ambiguous(&mut bench);
        begin(&mut bench);
        hide(&mut bench, "noms d'équipements");
        let more = |window: &Window| {
            let nodes = window.root().children_recursive();
            let mut labels = nodes.filter_map(|node| node.accesskit_node().label());
            labels.find(|label| label.starts_with("et ") && label.ends_with(" autres"))
        };
        let button = more(&bench.window).unwrap();
        assert!(!has(
            &bench.window,
            "«\u{a0}N8\u{a0}» reste dans 1 texte, comme «\u{a0}N8 et rien\u{a0}»"
        ));
        bench.window.get_by_label(&button).focus();
        bench.window.run();
        bench.key(Modifiers::NONE, Key::Enter);
        bench.window.run();
        // Toute la liste est là, et le clavier y est.
        assert_eq!(focused(&bench.window).as_deref(), Some(texts::LEFT));
        let line = |rank: usize| {
            format!("«\u{a0}N{rank}\u{a0}» reste dans 1 texte, comme «\u{a0}N{rank} et rien\u{a0}»")
        };
        for rank in 0..9 {
            assert!(has(&bench.window, &line(rank)), "{size:?} {rank}");
        }
        let list = |window: &Window| {
            let mut all = window.query_all_by_label(texts::LEFT);
            all.find(|node| node.accesskit_node().role() == Role::List)
                .unwrap()
                .rect()
        };
        let place = list(&bench.window);
        let last_line = |window: &Window| last(window, &line(8)).rect();
        bench.key(Modifiers::NONE, Key::End);
        bench.window.run();
        let end = last_line(&bench.window);
        assert!(
            end.min.y >= place.min.y && end.max.y <= place.max.y + 1.0,
            "{size:?} {end:?} {place:?}"
        );
        assert!(last(&bench.window, texts::FEWER).rect().max.y < last(&bench.window, CHOOSE).rect().min.y);
        bench.key(Modifiers::NONE, Key::Home);
        bench.window.run();
        let first = last(&bench.window, &line(0)).rect();
        assert!(
            first.min.y >= place.min.y - 1.0 && first.max.y <= place.max.y,
            "{size:?} {first:?}"
        );
        // Tab mène à « Voir moins », qui la referme et garde le clavier.
        bench.key(Modifiers::NONE, Key::Tab);
        bench.window.run();
        assert_eq!(focused(&bench.window).as_deref(), Some(texts::FEWER));
        bench.key(Modifiers::NONE, Key::Enter);
        bench.window.run();
        assert_eq!(focused(&bench.window), Some(button));
        assert!(!has(&bench.window, texts::FEWER));
    }
}

/// Ce que trouve Windows à ce point : le dernier nœud posé qui le contient, comme le font une loupe ou un lecteur d'écran à la souris.
/// Même règle qu'AccessKit : les enfants avant leur parent, du dernier au premier, sans ce qui n'est qu'un contenant.
fn under(window: &Window, at: egui::Pos2) -> Option<(Role, String)> {
    fn seek(node: egui_kittest::kittest::AccessKitNode<'_>, at: egui::Pos2) -> Option<(Role, String)> {
        if node.is_hidden() {
            return None;
        }
        let children: Vec<_> = node.children().collect();
        if let Some(found) = children.into_iter().rev().find_map(|child| seek(child, at)) {
            return Some(found);
        }
        let place = node.bounding_box()?;
        let holds = place.x0 <= at.x.into()
            && place.x1 > at.x.into()
            && place.y0 <= at.y.into()
            && place.y1 > at.y.into();
        let counts = node.is_focused() || !matches!(node.role(), Role::GenericContainer | Role::TextRun);
        (holds && counts).then(|| (node.role(), node.label().unwrap_or_default()))
    }
    seek(window.root().accesskit_node(), at)
}

/// En tableau : les équipements, ou l'adressage. Le choix ne sort pas du tableau.
#[test]
fn le_tableau_liste_les_equipements_ou_l_adressage() {
    for size in [[470.0, 540.0], [1280.0, 800.0]] {
        let mut bench = siege(builder(Theme::Light, size, 1.0));
        crate::review::put(&mut bench.window, crate::addressing::planche());
        begin(&mut bench);
        choose(&mut bench, CSV, "Tableau (.csv)");
        let read = crate::review::read(&bench.window);
        assert!(read.contains("une ligne par équipement"), "{size:?} {read}");
        press(&mut bench, "Contenu\u{a0}: Adressage");
        ready(&mut bench);
        let read = crate::review::read(&bench.window);
        assert!(read.contains("une ligne par adresse prise"), "{size:?} {read}");
        assert!(read.contains("2 adresses n'y sont pas"), "{size:?} {read}");
        let to = bench.folder.at("Plan.csv");
        bench.plan(&[&to]);
        press(&mut bench, CHOOSE);
        done(&mut bench, "exporté");
        let text = std::fs::read_to_string(&to).unwrap();
        let mut lines = text.lines();
        let head = "\u{feff}VLAN;Nom;Plage;Passerelle;Adresse;Équipement;Port;Page";
        assert_eq!(lines.next(), Some(head));
        assert_eq!(
            lines.next(),
            Some("10;Bureaux;10.0.10.0/24;10.0.10.1;10.0.10.1;SW-Core;Vlan10;Page 1")
        );
    }
}

/// Tout le parcours jusqu'au fichier écrit, dans chaque format, avec et sans masque, à la souris puis par ce que Windows trouve sous un
/// point, comme une loupe ou un lecteur d'écran.
#[test]
fn chaque_format_s_ecrit_a_la_souris_et_par_l_accessibilite() {
    for (card, name) in [
        (KYFTOPO, "Plan.kyftopo"),
        (KYFREV, "Plan.json"),
        (DRAWIO, "Plan.drawio"),
        (VISIO, "Plan.vsdx"),
        (SVG, "Plan.svg"),
        (PNG, "Plan.png"),
        (PDF, "Plan.pdf"),
        (CSV, "Plan.csv"),
    ] {
        for is_masked in [false, true] {
            for by_mouse in [true, false] {
                let what = format!("{name} {is_masked} {by_mouse}");
                let mut bench = bench();
                let document = bench.window.state().session().document().clone();
                begin(&mut bench);
                let reach = |bench: &mut Bench, label: &str, role: Role| {
                    let at = last(&bench.window, label).rect().center();
                    assert_eq!(under(&bench.window, at), Some((role, label.to_owned())), "{what}");
                    if by_mouse {
                        click(&mut bench.window, at, Modifiers::NONE);
                        bench.window.run();
                    } else {
                        press(bench, label);
                    }
                };
                reach(&mut bench, card, Role::RadioButton);
                ready(&mut bench);
                if is_masked {
                    for end in ["adresses IP et MAC", "noms d'équipements"] {
                        let label = to_hide(&bench.window, end);
                        last(&bench.window, &label).focus();
                        bench.window.run();
                        reach(&mut bench, &label, Role::CheckBox);
                        ready(&mut bench);
                    }
                }
                let to = bench.folder.at(name);
                bench.plan(&[&to]);
                reach(&mut bench, CHOOSE, Role::Button);
                done(
                    &mut bench,
                    if card == PDF {
                        "écrit, 1 feuille"
                    } else {
                        "exporté"
                    },
                );
                let bytes = std::fs::read(&to).unwrap();
                let masked = message(&bench.window).contains("adresses et noms d'équipements masqués");
                assert_eq!(masked, is_masked, "{what}");
                match card {
                    KYFTOPO if is_masked => {
                        let out = read(&to);
                        assert_eq!(out.devices().len(), document.devices().len());
                        assert!(
                            out.devices()
                                .iter()
                                .all(|one| one.name.starts_with("Équipement "))
                        );
                    }
                    KYFTOPO => assert_eq!(read(&to), document),
                    PNG => assert!(bytes.starts_with(b"\x89PNG") && bytes.len() > 5000, "{what}"),
                    PDF => assert!(bytes.starts_with(b"%PDF-1.7") && bytes.len() > 5000, "{what}"),
                    KYFREV | DRAWIO | SVG | CSV => {
                        let text = String::from_utf8(bytes).unwrap();
                        assert_eq!(text.contains("SW-Core"), !is_masked, "{what}");
                        assert_eq!(text.contains("10.0.99.1"), !is_masked, "{what}");
                    }
                    // Son contenu est dans une archive : les essais de kyf_app la relisent.
                    _ => assert!(bytes.starts_with(b"PK") && bytes.len() > 5000, "{what}"),
                }
                assert_eq!(*bench.window.state().session().document(), document);
            }
        }
    }
}

/// Derrière une fenêtre, le plan et ses équipements n'existent plus pour l'accessibilité. Avant, le plan, une « image » qui se cliquait et
/// tenait toute la place, prenait les clics demandés à la case posée dessus.
#[test]
fn le_plan_derriere_ne_prend_aucun_clic() {
    let mut bench = bench();
    let plans = |window: &Window| {
        fn count(node: egui_kittest::kittest::AccessKitNode<'_>) -> usize {
            let own = node.role() == Role::Canvas
                || node.label().is_some_and(|label| label.contains("Pare-feu, 10."));
            usize::from(own && !node.is_hidden()) + node.children().map(count).sum::<usize>()
        }
        count(window.root().accesskit_node())
    };
    assert_eq!(plans(&bench.window), 3);
    begin(&mut bench);
    assert_eq!(plans(&bench.window), 0);
    bench.key(Modifiers::NONE, Key::Escape);
    bench.window.run();
    assert_eq!(plans(&bench.window), 3);
}

/// Neuf noms trop courts, chacun dans le nom d'un port.
fn many_ambiguous(bench: &mut Bench) {
    // Ceux du siège, sans leurs câbles.
    let mut devices = bench.window.state().session().document().devices().to_vec();
    devices.truncate(9);
    for (rank, device) in devices.iter_mut().enumerate() {
        device.name = format!("N{rank}");
        device.interfaces.truncate(1);
        device.interfaces[0].name = format!("N{rank} et rien");
    }
    bench.start_from(Document::new("Plan", devices, Vec::new()).unwrap());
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
    bench.go_home();
    bench.window.run();
    assert!(bench.window.state().is_home());
    assert_eq!(bench.window.state().tabs().all().len(), 1);
    assert!(!has(&bench.window, EXPORT));
    bench.window.get_by_label("Menu de kyfTopo").click();
    bench.window.run();
    assert!(has(&bench.window, "Lab de TP"));
    assert!(!has(&bench.window, EXPORT) && !has(&bench.window, LINE));
    bench.key(Modifiers::NONE, Key::Escape);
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
    bench.go_home();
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
    bench.go_home();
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
    bench.go_home();
    bench.until("sa ligne", |window| names(window) == ["Siege"]);
    // Ni au lancement suivant.
    bench.crash(Vec::new());
    bench.until("sa ligne", |window| names(window) == ["Siege"]);
    bench.open(&[&copy]);
    bench.go_home();
    bench.until("les deux", |window| names(window).len() == 2);
    assert!(names(&bench.window).contains(&"Copie".to_owned()));
}

/// Du mobile au très large : le bas reste visible, et rien ne sort de la fenêtre.
#[test]
fn la_fenetre_tient_a_toutes_les_tailles() {
    for (size, card) in [
        [470.0, 540.0],
        [560.0, 600.0],
        [713.0, 640.0],
        [919.0, 500.0],
        [1280.0, 800.0],
        [3440.0, 1440.0],
    ]
    .into_iter()
    .flat_map(|size| [KYFREV, VISIO, SVG, PNG, PDF, CSV].map(|card| (size, card)))
    {
        let mut bench = siege(builder(Theme::Dark, size, 1.0));
        begin(&mut bench);
        let (name, title) = match card {
            KYFREV => ("kyfRev (.json)", "Dans kyfRev, ceci change\u{a0}:"),
            VISIO => ("Visio (.vsdx)", "Dans Visio, ceci change\u{a0}:"),
            SVG => ("Image SVG", "Dans cette image\u{a0}:"),
            PDF => ("PDF", "Ce fichier montre"),
            CSV => ("Tableau (.csv)", "Dans ce tableau\u{a0}:"),
            _ => ("Image PNG", "Dans cette image\u{a0}:"),
        };
        if size[0] < 560.0 {
            let list = "Format\u{a0}: kyfTopo (.kyftopo). Tout, pour le rouvrir ici.";
            assert_eq!(focused(&bench.window).as_deref(), Some(list));
            bench.key(Modifiers::NONE, Key::Enter);
            bench.window.run();
            press(&mut bench, name);
        } else {
            press(&mut bench, card);
        }
        ready(&mut bench);
        assert!(shows(&bench.window, title));
        super::importing::under_the_bar(&bench.window, &format!("{size:?}"));
        for label in [CANCEL, CHOOSE] {
            let place = last(&bench.window, label).rect();
            assert!(
                place.min.x >= 0.0 && place.max.x <= size[0] && place.max.y <= size[1],
                "{size:?} : {label} {place:?}"
            );
        }
    }
}

/// Le premier pixel du PNG exporté avec ce fond : sa couleur, et son opacité s'il en a une.
fn corner(bench: &mut Bench, backdrop: &str) -> Vec<u8> {
    begin(bench);
    press(bench, PNG);
    ready(bench);
    press(bench, backdrop);
    ready(bench);
    let to = bench.folder.at(&format!("{}.png", backdrop.len()));
    bench.plan(&[&to]);
    press(bench, CHOOSE);
    done(bench, "exporté");
    let file = std::fs::File::open(&to).unwrap();
    let mut reader = png::Decoder::new(std::io::BufReader::new(file))
        .read_info()
        .unwrap();
    let samples = reader.info().color_type.samples();
    let mut values = vec![0; reader.output_buffer_size().unwrap()];
    reader.next_frame(&mut values).unwrap();
    values.truncate(samples);
    values
}

/// « Clair » reste clair dans une fenêtre foncée, « Comme à l'écran » suit son thème et le contraste élevé, « Transparent » n'a pas de fond.
#[test]
fn le_fond_d_une_image_se_choisit() {
    use kyf_scene::Token;
    use kyf_scene::theme::Theme as Scene;
    for (is_high, theme) in [(false, Scene::Dark), (true, Scene::Contrast)] {
        let mut bench = siege(builder(Theme::Dark, [1280.0, 800.0], 1.0));
        theme::set_contrast(&bench.window.ctx, is_high);
        bench.window.run();
        assert_eq!(
            corner(&mut bench, "Fond\u{a0}: Clair"),
            Scene::Light.color(Token::Plan)
        );
        assert_eq!(
            corner(&mut bench, "Fond\u{a0}: Comme à l'écran"),
            theme.color(Token::Plan)
        );
        assert_eq!(corner(&mut bench, "Fond\u{a0}: Transparent")[3], 0);
    }
}

/// Un dessin n'a pas de fond à choisir. Une image a le sien, et rien de grisé pour plus tard.
#[test]
fn le_fond_n_est_qu_aux_images() {
    let mut bench = bench();
    begin(&mut bench);
    let clear = "Fond\u{a0}: Transparent";
    for (card, is_there) in [(DRAWIO, false), (SVG, true), (VISIO, false), (PNG, true)] {
        press(&mut bench, card);
        ready(&mut bench);
        assert_eq!(has(&bench.window, clear), is_there, "{card}");
        // Le pied a son bouton « Légende » : il n'est pas de l'export.
        let foot = area(&bench.window, FOOT);
        for later in ["Cartouche", "Légende"] {
            let mut all = bench.window.query_all_by_label(later);
            assert!(all.all(|node| foot.contains_rect(node.rect())), "{card} {later}");
        }
    }
}

/// À 470 pixels de large, chaque choix d'une image s'atteint au clavier, et se voit quand on y arrive.
#[test]
fn les_choix_d_une_image_s_atteignent_au_clavier() {
    let mut bench = siege(builder(Theme::Light, [470.0, 540.0], 1.0));
    begin(&mut bench);
    bench.key(Modifiers::NONE, Key::Enter);
    bench.window.run();
    press(&mut bench, "Image PNG");
    ready(&mut bench);
    let (addresses, names) = (
        to_hide(&bench.window, "adresses IP et MAC"),
        to_hide(&bench.window, "noms d'équipements"),
    );
    let wanted = [
        "Aperçu",
        "Fond\u{a0}: Clair",
        "Fond\u{a0}: Comme à l'écran",
        "Fond\u{a0}: Transparent",
        &addresses,
        &names,
        CANCEL,
        CHOOSE,
    ];
    for wanted in wanted {
        bench.key(Modifiers::NONE, Key::Tab);
        bench.window.run();
        bench.window.run();
        assert_eq!(focused(&bench.window).as_deref(), Some(wanted));
        let place = last(&bench.window, wanted).rect();
        assert!(
            place.height() > 20.0 && place.min.x >= 0.0 && place.max.x <= 470.0 && place.max.y <= 540.0,
            "{wanted} {place:?}"
        );
    }
    // Sur l'aperçu, les flèches le font glisser : le clavier y reste.
    last(&bench.window, "Aperçu").focus();
    bench.window.run();
    for arrow in [Key::ArrowDown, Key::ArrowRight, Key::ArrowUp, Key::ArrowLeft] {
        bench.key(Modifiers::NONE, arrow);
        bench.window.run();
        assert_eq!(focused(&bench.window).as_deref(), Some("Aperçu"));
    }
    last(&bench.window, "Fond\u{a0}: Transparent").focus();
    bench.window.run();
    bench.key(Modifiers::NONE, Key::Space);
    ready(&mut bench);
    let node = last(&bench.window, "Fond\u{a0}: Transparent");
    assert!(
        node.accesskit_node()
            .toggled()
            .is_some_and(|on| on == egui::accesskit::Toggled::True)
    );
}

/// Une grande image se prépare sans figer la fenêtre, le dit, et s'abandonne.
#[test]
fn une_grande_image_se_dit_et_s_abandonne() {
    let mut bench = Bench::new();
    bench.start_from(kyf_app::samples::generated(1_500).unwrap());
    begin(&mut bench);
    press(&mut bench, PNG);
    assert!(!is_ready(&bench.window));
    wait(&mut bench.window, 0.5);
    assert!(has(&bench.window, "Préparation…") || shows(&bench.window, "Préparation…"));
    press(&mut bench, CANCEL);
    assert!(!has(&bench.window, TITLE));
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
        let scenes: [(&str, Act); 16] = [
            ("i1-svg", |bench| {
                begin(bench);
                choose(bench, SVG, "Image SVG");
            }),
            ("i2-png-masque", |bench| {
                begin(bench);
                choose(bench, PNG, "Image PNG");
                hide(bench, "adresses IP et MAC");
                hide(bench, "noms d'équipements");
            }),
            ("i3-png-transparent", |bench| {
                begin(bench);
                choose(bench, PNG, "Image PNG");
                press(bench, "Fond\u{a0}: Transparent");
                ready(bench);
            }),
            ("i4-png-ecran", |bench| {
                bench.start_from(kyf_app::samples::bundles().unwrap());
                begin(bench);
                choose(bench, PNG, "Image PNG");
                press(bench, "Fond\u{a0}: Comme à l'écran");
                ready(bench);
            }),
            ("e11-reste", |bench| {
                long_title(bench);
                begin(bench);
                hide(bench, "adresses IP et MAC");
                hide(bench, "noms d'équipements");
            }),
            ("e10-avis-replie", |bench| {
                many_ambiguous(bench);
                begin(bench);
                hide(bench, "noms d'équipements");
            }),
            ("e9-toute-la-liste", |bench| {
                many_ambiguous(bench);
                begin(bench);
                hide(bench, "noms d'équipements");
                let label = {
                    let nodes = bench.window.root().children_recursive();
                    let mut labels = nodes.filter_map(|node| node.accesskit_node().label());
                    labels.find(|label| label.starts_with("et ") && label.ends_with(" autres"))
                };
                press(bench, &label.unwrap());
            }),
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
                hide(bench, "adresses IP et MAC");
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
                hide(bench, "adresses IP et MAC");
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
            ("i6-noms-coupes", |bench| {
                long_names(bench);
                begin(bench);
                choose(bench, PNG, "Image PNG");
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
                for size in [
                    [470.0, 540.0],
                    [713.0, 640.0],
                    [900.0, 700.0],
                    [1280.0, 800.0],
                    [3440.0, 1440.0],
                ] {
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
}

/// Une image ou un PDF sort comme la vue, et la fenêtre le dit. « Vue physique » n'agit que sur cet export : le plan garde sa vue.
#[test]
fn une_image_suit_le_vlan_du_plan_et_le_dit() {
    const SAYS: &str = "Vue VLAN 30\u{a0}: le reste est pâli.";
    let cards = [(SVG, "Image SVG"), (PDF, "PDF")];
    for (size, (card, name)) in [[470.0, 540.0], [1280.0, 800.0]]
        .into_iter()
        .flat_map(|size| cards.map(|card| (size, card)))
    {
        let mut bench = siege(builder(Theme::Light, size, 1.0));
        let vlan = kyf_app::model::VlanId::new(30);
        bench.window.state_mut().session_mut().follow(vlan);
        settle(&mut bench.window);
        begin(&mut bench);
        // Un fichier à retoucher reste entier : rien à en dire.
        assert!(!has(&bench.window, SAYS), "{size:?}");
        choose(&mut bench, card, name);
        assert!(has(&bench.window, SAYS), "{size:?} {name}");
        press(&mut bench, "Vue physique");
        ready(&mut bench);
        assert!(!has(&bench.window, SAYS));
        press(&mut bench, CANCEL);
        assert_eq!(bench.window.state().session().followed(), vlan);
        // L'export suivant repart de la vue du plan.
        begin(&mut bench);
        assert!(has(&bench.window, SAYS));
    }
}
