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
