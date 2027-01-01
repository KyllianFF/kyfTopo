//! Une note que l'on écrit, et les fichiers : enregistrer, changer d'onglet ou fermer pendant la frappe ne perd rien.

use super::*;

/// Un fichier ouvert, et une note en cours de frappe.
fn writing(name: &str) -> (Bench, PathBuf) {
    let mut bench = Bench::with(builder(Theme::Light, [1280.0, 800.0], 1.0), Sample::Siege);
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

/// Rien ne ferme tant que le texte refusé n'est pas copié : ni la fenêtre, demandée deux fois, ni le temps, ni un autre message.
#[test]
fn fermer_la_fenetre_ne_perd_pas_un_texte_refuse() {
    use egui::ViewportCommand::{CancelClose, Close};
    let (mut bench, _) = writing("Note.kyftopo");
    refused(&mut bench);
    for _ in 0..2 {
        close(&mut bench.window);
        assert!(sent(&bench.window, &CancelClose));
        for _ in 0..30 {
            bench.window.step();
            assert!(!sent(&bench.window, &Close));
        }
        // « est enregistré » passe devant, et s'en va.
        bench.key(CONTROL, Key::S);
        wait(&mut bench.window, 20.0);
        assert!(
            message(&bench.window).contains("Prévenir l'accueil"),
            "{}",
            message(&bench.window)
        );
    }
    copied(&mut bench);
    close(&mut bench.window);
    // Tout est déjà gardé : rien ne la retient plus.
    if sent(&bench.window, &CancelClose) {
        bench.until("se fermer", |window| sent(window, &Close));
    }
    bench.window.state_mut().finish_files();
}

/// Clique « Copier » : le presse-papiers a tout le texte, et le message s'en va.
fn copied(bench: &mut Bench) {
    let button = bench.window.get_by_role_and_label(Role::Button, "Copier");
    button.click_accesskit();
    bench.window.step();
    let copies = |window: &Window| {
        let commands = window.output().platform_output.commands.iter();
        let mut texts = commands.filter_map(|command| match command {
            egui::OutputCommand::CopyText(text) => Some(text.clone()),
            _ => None,
        });
        texts.next()
    };
    let mut text = copies(&bench.window);
    for _ in 0..3 {
        if text.is_none() {
            bench.window.step();
            text = copies(&bench.window);
        }
    }
    assert_eq!(text.as_deref(), Some("Prévenir l'accueil ce soir"));
    settle(&mut bench.window);
    let left = bench.window.query_by_role_and_label(Role::Button, "Copier");
    assert!(left.is_none() && !message(&bench.window).contains("Prévenir"));
}

#[test]
fn changer_d_onglet_ou_le_fermer_ne_perd_pas_un_texte_refuse() {
    for closes in [false, true] {
        let (mut bench, _) = writing("Note.kyftopo");
        refused(&mut bench);
        if closes {
            bench.key(CONTROL, Key::W);
        } else {
            bench.key(CONTROL, Key::N);
            bench.start_from(template(0));
        }
        settle(&mut bench.window);
        wait(&mut bench.window, 20.0);
        copied(&mut bench);
    }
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
