//! L'accueil : commencer, retrouver un schéma récent, et le voir sans l'ouvrir. Tous les fichiers sont inventés.

use super::*;
use kyf_app::samples::Template;
use kyf_desktop::home::shelf::{Recent, Shelf, Whereabouts};

const DAY: u64 = 86_400;

/// Tant de jours avant aujourd'hui, à cette heure de Greenwich.
fn ago(days: u64, hour: u64, minute: u64) -> Duration {
    let today = TODAY.as_secs() / DAY;
    Duration::from_secs((today - days) * DAY + hour * 3600 + minute * 60)
}

/// Un schéma récent, dessiné comme ce modèle.
fn recent(id: u64, name: &str, folder: &str, time: Duration, sample: Option<Sample>) -> Recent {
    let session = sample.map(|sample| Session::new(sample.document()));
    Recent {
        id,
        name: name.to_owned(),
        folder: folder.to_owned(),
        path: PathBuf::from(format!(r"C:\Essais\{folder}\{name}.kyftopo")),
        whereabouts: Whereabouts::Here,
        is_pinned: false,
        devices: session.as_ref().map(|session| session.document().devices().len()),
        time,
        picture: session.map(|session| (session, time)),
    }
}

/// La liste des planches 3A et 3H.
fn shelf() -> Shelf {
    let model = |template| Some(Sample::Template(template));
    let schemas = r"Documents\Schémas";
    let mut all = vec![
        recent(1, "Réseau du siège", schemas, ago(0, 9, 32), Some(Sample::Siege)),
        recent(
            2,
            "Plan salle B",
            schemas,
            ago(1, 17, 5),
            model(Template::DataCenter),
        ),
        recent(
            3,
            "Étage type",
            r"Documents\Schémas\Modèles",
            ago(7, 9, 0),
            model(Template::Floor),
        ),
        recent(
            4,
            "Atelier",
            r"Documents\Schémas\Agences",
            ago(9, 9, 0),
            model(Template::SmallOffice),
        ),
        recent(
            5,
            "Site distant",
            r"Documents\Schémas\Agences",
            ago(13, 9, 40),
            model(Template::RemoteSite),
        ),
        recent(
            6,
            "Wi-Fi du bâtiment B",
            "",
            ago(16, 9, 0),
            model(Template::SmallOffice),
        ),
        recent(
            7,
            "Cours réseau",
            r"Documents\Schémas\Cours",
            ago(19, 9, 0),
            model(Template::Lab),
        ),
        recent(8, "Agence sud", "", ago(20, 9, 0), None),
        recent(9, "Ancien réseau", schemas, ago(28, 9, 0), model(Template::Lab)),
    ];
    (all[0].is_pinned, all[1].is_pinned) = (true, true);
    all[5].whereabouts = Whereabouts::Shared;
    all[7].whereabouts = Whereabouts::Online;
    all[8].whereabouts = Whereabouts::Missing(false);
    Shelf::new(all)
}

impl Bench {
    /// kyfTopo vient d'être lancé, avec ces récents.
    fn at_home(theme: Theme, size: [f32; 2], shelf: Shelf) -> Self {
        Self::at_home_of(builder(theme, size, 1.0), shelf)
    }

    fn at_home_of(builder: HarnessBuilder<App>, shelf: Shelf) -> Self {
        let mut bench = Self::with(builder, Sample::Empty);
        let folder = Folder::new();
        let disks = Disks::start(folder.folders(), || {}).unwrap();
        let app = App::bare("Carte d'essai".to_owned());
        let mut app = app.with_outside(Box::new(disks), Box::new(bench.planned.clone()));
        app.set_today(TODAY);
        app.set_recents(shelf);
        app.launch(Vec::new());
        *bench.window.state_mut() = app;
        bench.folder = folder;
        bench.window.run();
        bench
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
    row.unwrap_or_else(|| panic!("pas de ligne {name}")).rect()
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
        let scenes: [(&str, Act); 6] = [
            ("h1-liste", |_| {}),
            ("h2-apercu", |bench| bench.rest_on("Plan salle B", 0.8)),
            ("h3-introuvable", |bench| bench.rest_on("Ancien réseau", 0.8)),
            ("h4-partage", |bench| bench.rest_on("Wi-Fi", 0.8)),
            ("h5-sans-dessin", |bench| bench.rest_on("Agence sud", 0.8)),
            ("h6-menu", |bench| {
                let name = "Autres actions sur «\u{a0}Plan salle B\u{a0}»";
                bench.window.get_by_label(name).click();
            }),
        ];
        let sizes = [[470.0, 640.0], [960.0, 640.0], [1440.0, 640.0]];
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
                    let mut bench = Bench::at_home_of(builder(theme, size, 1.0).wgpu(), shelf());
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
                let mut bench = Bench::at_home_of(builder(Theme::Light, size, 1.0).wgpu(), Shelf::default());
                settle(&mut bench.window);
                let image = bench.window.render().unwrap();
                image.save(folder.join(format!("{file}.png"))).unwrap();
            }
        }
    }
}
