//! Un schéma de plusieurs pages, dans l'application entière : tout ce qui se voit vient de celle que l'on regarde.

use super::display::press;
use super::modify::{at, click, drag, names_chosen, written};
use super::ports::id;
use super::*;
use kyf_app::model::ObjectId;
use kyf_app::{Command, PageCommand};

/// Le siège, et cinq de ses équipements sur une seconde page, que l'on regarde.
fn second(builder: HarnessBuilder<App>) -> Window {
    let mut window = build(builder, Sample::Siege);
    let objects: Vec<ObjectId> = ["SW-Core", "SW-Etage1", "PC-101", "PC-201", "SW-Etage2"]
        .iter()
        .map(|name| id(&window, name))
        .collect();
    let show = Command::Pages(PageCommand::Show {
        objects,
        from: 0,
        on: None,
    });
    let session = window.state_mut().session_mut();
    session.play(&show).unwrap().unwrap();
    assert!(session.go_to_page(1));
    settle(&mut window);
    window
}

#[test]
fn le_plan_ne_montre_que_la_page_regardee() {
    let mut window = second(builder(Theme::Light, [1280.0, 800.0], 1.0));
    let names: Vec<String> = written(&window).into_iter().map(|(name, _)| name).collect();
    assert!(names.iter().any(|name| name == "SW-Core"), "{names:?}");
    assert!(!names.iter().any(|name| name == "SRV-Web"), "{names:?}");
    // Un clic choisit ce qui s'y trouve, et le déplacer ne change que cette page.
    let first = window.state().session().shared().on_page(0);
    let (from, by) = (at(&window, "SW-Core"), egui::vec2(60.0, 40.0));
    click(&mut window, from, Modifiers::NONE);
    settle(&mut window);
    assert_eq!(names_chosen(&window), ["SW-Core"]);
    drag(&mut window, from, from + by);
    settle(&mut window);
    let session = window.state().session();
    assert!(session.is_changed() && session.can_undo());
    assert!(at(&window, "SW-Core").distance(from + by) < 12.0);
    assert_eq!(window.state().session().shared().on_page(0), first);
}

/// Un point de la revue parle de tout le schéma : il mène à la page où il se voit.
#[test]
fn un_point_de_la_revue_mene_a_sa_page() {
    let mut window = build(builder(Theme::Light, [1280.0, 800.0], 1.0), Sample::Siege);
    let add = Command::Pages(PageCommand::Add { after: 0 });
    window.state_mut().session_mut().play(&add).unwrap().unwrap();
    settle(&mut window);
    assert_eq!(window.state().session().page(), 1);
    let review = review_name(&window, Role::Button).unwrap();
    press(&mut window, &review);
    let start = Instant::now();
    while !window.state().review().is_settled(window.state().session()) {
        assert!(start.elapsed() < Duration::from_secs(60), "la revue n'arrive pas");
        std::thread::sleep(Duration::from_millis(1));
        window.step();
    }
    settle(&mut window);
    window.key_press(Key::Space);
    settle(&mut window);
    assert_eq!(window.state().session().page(), 0);
    assert!(!window.state().session().selection().is_empty());
}

#[cfg(windows)]
mod images {
    use super::*;
    use std::path::PathBuf;
    use std::sync::PoisonError;

    #[test]
    #[ignore = "ne contrôle rien : à lancer avec --ignored pour regarder les images"]
    fn ecrire_pages() {
        let folder = std::env::var_os("KYFTOPO_CAPTURES").map(PathBuf::from).unwrap();
        let _turn = crate::images::TURN.lock().unwrap_or_else(PoisonError::into_inner);
        std::fs::create_dir_all(&folder).unwrap();
        for (theme, tone) in [(Theme::Light, "clair"), (Theme::Dark, "fonce")] {
            for size in [[470.0, 540.0], [1280.0, 800.0]] {
                let mut window = second(builder(theme, size, 1.0).wgpu());
                window.state_mut().draw_window(true);
                for page in [1, 0] {
                    window.state_mut().session_mut().go_to_page(page);
                    settle(&mut window);
                    let file = format!("a-page{}-{tone}-{}.png", page + 1, size[0]);
                    window.render().unwrap().save(folder.join(file)).unwrap();
                }
            }
        }
    }
}
