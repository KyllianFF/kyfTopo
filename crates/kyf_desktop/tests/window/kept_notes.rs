//! Une note que l'on écrit, et les fichiers : enregistrer, changer d'onglet ou fermer pendant la frappe ne perd rien.

use super::*;

/// Un fichier ouvert, et une note en cours de frappe.
fn writing(name: &str) -> (Bench, PathBuf) {
    writing_in(builder(Theme::Light, [1280.0, 800.0], 1.0), name)
}

fn writing_in(window: HarnessBuilder<App>, name: &str) -> (Bench, PathBuf) {
    let mut bench = Bench::with(window, Sample::Siege);
    let path = bench.folder.at(name);
    bench.save_as(&path);
    for name in ["Texte", "Info"] {
        let role = if name == "Info" {
            Role::MenuItem
        } else {
            Role::Button
        };
        bench.window.get_by_role_and_label(role, name).click_accesskit();
        settle(&mut bench.window);
    }
    letters(&mut bench.window, "Prévenir l'accueil");
    (bench, path)
}

fn texts(path: &Path) -> Vec<String> {
    let saved = read(path);
    saved.notes().iter().map(|note| note.text.clone()).collect()
}

#[test]
fn enregistrer_pendant_la_frappe_garde_la_note() {
    let (mut bench, path) = writing("Note.kyftopo");
    bench.key(CONTROL, Key::S);
    bench.until("enregistrer", |window| {
        message(window).contains("est enregistré.")
    });
    assert_eq!(texts(&path), ["Prévenir l'accueil"]);
}

#[test]
fn fermer_la_fenetre_pendant_la_frappe_garde_la_note() {
    use egui::ViewportCommand::Close;
    let (mut bench, path) = writing("Note.kyftopo");
    close(&mut bench.window);
    if !sent(&bench.window, &Close) {
        bench.until("se fermer", |window| sent(window, &Close));
    }
    bench.window.state_mut().finish_files();
    assert_eq!(texts(&path), ["Prévenir l'accueil"]);
}

/// Un texte que le schéma refuse : sa note est partie pendant que l'on écrivait.
fn refused(bench: &mut Bench) {
    bench
        .window
        .key_press_modifiers(egui::Modifiers::COMMAND, Key::Enter);
    bench.window.run();
    settle(&mut bench.window);
    bench.key(egui::Modifiers::NONE, Key::F2);
    settle(&mut bench.window);
    letters(&mut bench.window, " ce soir");
    let session = bench.window.state_mut().session_mut();
    let note = session.document().notes()[0].id.clone();
    let gone = kyf_app::Command::Delete { objects: vec![note] };
    session.play(&gone).unwrap();
}

const BACK: &str = "Revenir au texte";
const COPY: &str = "Copier le texte et fermer";
const LOSE: &str = "Fermer sans ce texte";
const REFUSED: &str = "Prévenir l'accueil ce soir";

/// La croix, ou Ctrl+W, avec un texte refusé : la question est là.
fn asked(closes_tab: bool) -> Bench {
    let (mut bench, _) = writing("Note.kyftopo");
    refused(&mut bench);
    leave(&mut bench, closes_tab);
    bench
}

fn leave(bench: &mut Bench, closes_tab: bool) {
    if closes_tab {
        bench.key(CONTROL, Key::W);
    } else {
        close(&mut bench.window);
        assert!(sent(&bench.window, &egui::ViewportCommand::CancelClose));
    }
    bench.asks(BACK);
}

/// Cette réponse, une fois la question lue.
fn answer(bench: &mut Bench, label: &str) {
    bench.reads();
    bench.window.get_by_label(label).click();
    bench.window.step();
}

fn is_asked(bench: &Bench) -> bool {
    bench.window.query_by_label(BACK).is_some()
}

/// La fenêtre, ou l'onglet, se ferme.
fn closes(bench: &mut Bench, closes_tab: bool) {
    if closes_tab {
        bench.until("fermer l'onglet", |window| window.state().tabs().all().is_empty());
        assert!(!sent(&bench.window, &egui::ViewportCommand::Close));
    } else if !sent(&bench.window, &egui::ViewportCommand::Close) {
        bench.until("se fermer", |window| sent(window, &egui::ViewportCommand::Close));
    }
    bench.window.state_mut().finish_files();
}

/// Ni la fenêtre ni l'onglet ne se ferment, même plus tard.
fn stays(bench: &mut Bench) {
    for _ in 0..60 {
        bench.window.step();
        assert!(!sent(&bench.window, &egui::ViewportCommand::Close));
    }
    assert_eq!(bench.names(), ["Note"]);
}

/// Le bouton plein a le clavier, et Échap ou Entrée ramènent au texte, prêt à continuer.
#[test]
fn fermer_avec_un_texte_refuse_ramene_au_texte() {
    for closes_tab in [false, true] {
        for key in [Key::Escape, Key::Enter, Key::Space] {
            let mut bench = asked(closes_tab);
            assert_eq!(focused(&bench.window).as_deref(), Some(BACK));
            for label in [COPY, LOSE] {
                assert!(bench.window.query_by_label(label).is_some(), "{label}");
            }
            stays(&mut bench);
            bench.reads();
            let press = |pressed| Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: Modifiers::NONE,
            };
            // Windows envoie la lettre avec la touche.
            let letter = (key == Key::Space).then(|| Event::Text(" ".to_owned()));
            let events = [press(true)].into_iter().chain(letter);
            bench.window.input_mut().events.extend(events);
            bench.window.step();
            bench.window.event(press(false));
            bench.window.run_steps(3);
            assert!(!is_asked(&bench));
            settle(&mut bench.window);
            // Le champ a le texte entier et le clavier ; son message, qui n'a plus rien à dire, est parti.
            letters(&mut bench.window, " à 18 h");
            assert!(!message(&bench.window).contains("Prévenir"));
            stays(&mut bench);
            bench.window.key_press_modifiers(Modifiers::COMMAND, Key::Enter);
            settle(&mut bench.window);
            let notes = bench.window.state().session().document().notes().to_vec();
            assert_eq!(notes.len(), 1);
            assert_eq!(notes[0].text, format!("{REFUSED} à 18 h"));
            // Rien n'est plus refusé : plus de question.
            if closes_tab {
                bench.key(CONTROL, Key::W);
            } else {
                close(&mut bench.window);
            }
            bench.window.step();
            assert!(!is_asked(&bench));
        }
    }
}

#[test]
fn fermer_avec_un_texte_refuse_le_copie_puis_ferme() {
    for closes_tab in [false, true] {
        let mut bench = asked(closes_tab);
        answer(&mut bench, COPY);
        closes(&mut bench, closes_tab);
        assert_eq!(*bench.planned.copied.lock().unwrap(), [REFUSED]);
    }
}

/// Deux textes refusés : une seule question, et les deux se copient. Revenir rouvre le dernier ; l'autre garde son message.
#[test]
fn deux_textes_refuses_se_demandent_ensemble() {
    for copies in [false, true] {
        let (mut bench, _) = writing("Note.kyftopo");
        refused(&mut bench);
        bench.key(CONTROL, Key::S);
        settle(&mut bench.window);
        for (role, name) in [(Role::Button, "Texte"), (Role::MenuItem, "Info")] {
            bench.window.get_by_role_and_label(role, name).click_accesskit();
            settle(&mut bench.window);
        }
        letters(&mut bench.window, "Accès");
        refused(&mut bench);
        leave(&mut bench, false);
        if copies {
            answer(&mut bench, "Copier les textes et fermer");
            closes(&mut bench, false);
            let copied = bench.planned.copied.lock().unwrap();
            assert_eq!(*copied, [format!("{REFUSED}\n\nAccès ce soir")]);
        } else {
            answer(&mut bench, BACK);
            settle(&mut bench.window);
            assert!(message(&bench.window).contains(REFUSED));
            bench.window.key_press_modifiers(Modifiers::COMMAND, Key::Enter);
            settle(&mut bench.window);
            let notes = bench.window.state().session().document().notes().to_vec();
            assert_eq!(notes.len(), 1);
            assert_eq!(notes[0].text, "Accès ce soir");
            copied(&mut bench);
        }
    }
}

#[test]
fn fermer_sans_le_texte_refuse_ferme() {
    for closes_tab in [false, true] {
        let mut bench = asked(closes_tab);
        answer(&mut bench, LOSE);
        closes(&mut bench, closes_tab);
        assert!(bench.planned.copied.lock().unwrap().is_empty());
    }
}

/// Un autre programme tient le presse-papiers : la question le dit, rien ne ferme, et l'on peut encore sortir.
#[test]
fn une_copie_refusee_se_dit_et_ne_ferme_pas() {
    for closes_tab in [false, true] {
        let mut bench = asked(closes_tab);
        bench.planned.jams.store(true, Ordering::Relaxed);
        for _ in 0..2 {
            answer(&mut bench, COPY);
            bench.until("le dire", |window| {
                window.query_all_by_label("Le texte n'est pas copié").count() > 0
            });
            bench.window.run();
            assert_eq!(focused(&bench.window).as_deref(), Some(BACK));
            stays(&mut bench);
        }
        // La question a changé : elle se lit d'abord, elle aussi.
        bench.planned.jams.store(closes_tab, Ordering::Relaxed);
        answer(&mut bench, if closes_tab { LOSE } else { COPY });
        closes(&mut bench, closes_tab);
    }
}

/// La même garde que les autres questions : un clic parti avant elle, ou dans sa première demi-seconde, n'y répond pas.
#[test]
fn la_question_du_texte_attend_d_avoir_ete_lue() {
    for label in [COPY, LOSE] {
        let mut bench = asked(false);
        let place = bench.window.get_by_label(label).rect().center();
        click(&mut bench.window, place, Modifiers::NONE);
        bench.window.run_steps(5);
        assert!(is_asked(&bench), "{label}");
        assert!(bench.planned.copied.lock().unwrap().is_empty());
        stays(&mut bench);
    }
}

/// Un texte n'est demandé qu'en fermant son onglet, ou kyfTopo.
#[test]
fn un_autre_onglet_se_ferme_sans_question() {
    let (mut bench, _) = writing("Note.kyftopo");
    refused(&mut bench);
    bench.key(CONTROL, Key::N);
    bench.start_from(template(0));
    bench.key(CONTROL, Key::W);
    bench.until("fermer", |window| window.state().tabs().all().len() == 1);
    assert!(!is_asked(&bench));
    // « Copier », dans le message, attend toujours.
    bench.until("« Copier »", |window| window.query_by_label("Copier").is_some());
    leave(&mut bench, true);
    answer(&mut bench, LOSE);
    closes(&mut bench, true);
}

/// « Fermer les autres » : l'onglet du texte reste, et le texte revient dans le sien.
#[test]
fn le_texte_d_un_autre_onglet_revient_dans_le_sien() {
    let (mut bench, _) = writing("Note.kyftopo");
    refused(&mut bench);
    bench.key(CONTROL, Key::N);
    bench.start_from(template(0));
    let other = bench.window.state().tabs().shown().unwrap().name();
    close(&mut bench.window);
    bench.asks(BACK);
    bench.reads();
    bench.key(Modifiers::NONE, Key::Escape);
    settle(&mut bench.window);
    assert_eq!(bench.window.state().tabs().shown().unwrap().name(), "Note");
    assert_eq!(bench.names(), ["Note".to_owned(), other]);
    letters(&mut bench.window, " !");
    bench.key(CONTROL, Key::S);
    let notes = bench.window.state().session().document().notes().to_vec();
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].text, format!("{REFUSED} !"));
}

/// « Copier », dans le message, dit aussi quand il n'a pas pu, et garde le texte.
#[test]
fn copier_depuis_le_message_dit_s_il_n_a_pas_pu() {
    let (mut bench, _) = writing("Note.kyftopo");
    refused(&mut bench);
    bench.key(CONTROL, Key::N);
    settle(&mut bench.window);
    bench.planned.jams.store(true, Ordering::Relaxed);
    bench
        .window
        .get_by_role_and_label(Role::Button, "Copier")
        .click_accesskit();
    settle(&mut bench.window);
    assert!(
        message(&bench.window).contains("n'est pas copié"),
        "{}",
        message(&bench.window)
    );
    bench.planned.jams.store(false, Ordering::Relaxed);
    copied(&mut bench);
}

/// Clique « Copier » : le presse-papiers a tout le texte, et le message s'en va.
fn copied(bench: &mut Bench) {
    let button = bench.window.get_by_role_and_label(Role::Button, "Copier");
    button.click_accesskit();
    bench.window.step();
    assert_eq!(*bench.planned.copied.lock().unwrap(), [REFUSED]);
    settle(&mut bench.window);
    let left = bench.window.query_by_role_and_label(Role::Button, "Copier");
    assert!(left.is_none() && !message(&bench.window).contains("Prévenir"));
}

#[test]
fn changer_d_onglet_ne_perd_pas_un_texte_refuse() {
    let (mut bench, _) = writing("Note.kyftopo");
    refused(&mut bench);
    bench.key(CONTROL, Key::N);
    bench.start_from(template(0));
    settle(&mut bench.window);
    wait(&mut bench.window, 20.0);
    copied(&mut bench);
}

/// Le schéma est passé en lecture seule : le texte revient quand même dans son champ, et l'on sort toujours.
#[test]
fn un_schema_en_lecture_seule_rend_le_texte_et_se_ferme() {
    let (mut bench, _) = writing("Note.kyftopo");
    bench.window.state_mut().session_mut().freeze(true);
    close(&mut bench.window);
    bench.asks(BACK);
    bench.reads();
    bench.key(Modifiers::NONE, Key::Escape);
    settle(&mut bench.window);
    assert!(bench.window.query_by_role(Role::MultilineTextInput).is_some());
    leave(&mut bench, false);
    assert!(bench.window.state().session().document().notes().is_empty());
    answer(&mut bench, LOSE);
    closes(&mut bench, false);
}

#[test]
fn changer_d_onglet_pendant_la_frappe_garde_la_note() {
    let (mut bench, _) = writing("Note.kyftopo");
    bench.key(CONTROL, Key::N);
    bench.start_from(template(0));
    bench.key(CONTROL, Key::Tab);
    settle(&mut bench.window);
    let notes = bench.window.state().session().document().notes().to_vec();
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].text, "Prévenir l'accueil");
}

#[cfg(windows)]
mod images {
    use super::*;
    use std::sync::PoisonError;

    #[test]
    #[ignore = "ne contrôle rien : à lancer avec --ignored pour regarder les images"]
    fn ecrire_la_question_du_texte() {
        let folder = std::env::var_os("KYFTOPO_CAPTURES").map(PathBuf::from).unwrap();
        let _turn = crate::images::TURN.lock().unwrap_or_else(PoisonError::into_inner);
        std::fs::create_dir_all(&folder).unwrap();
        for (tone, theme, high) in [
            ("clair", Theme::Light, false),
            ("fonce", Theme::Dark, false),
            ("contraste", Theme::Dark, true),
        ] {
            for size in [[470.0, 540.0], [1280.0, 800.0]] {
                let window = builder(theme, size, 1.0).wgpu();
                let (mut bench, _) = writing_in(window, "Note.kyftopo");
                theme::set_contrast(&bench.window.ctx, high);
                refused(&mut bench);
                let shoot = |bench: &mut Bench, name: &str| {
                    bench.window.run_steps(12);
                    let path = folder.join(format!("{name}-{tone}-{}x{}.png", size[0], size[1]));
                    bench.window.render().unwrap().save(path).unwrap();
                };
                leave(&mut bench, false);
                shoot(&mut bench, "10-fermer-texte");
                bench.planned.jams.store(true, Ordering::Relaxed);
                answer(&mut bench, COPY);
                shoot(&mut bench, "11-texte-non-copie");
                bench.reads();
                bench.key(Modifiers::NONE, Key::Escape);
                shoot(&mut bench, "12-retour-au-texte");
            }
        }
    }
}
