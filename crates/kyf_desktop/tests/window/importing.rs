//! Importer un schéma de kyfRev, de draw.io ou de Visio : le choisir, le lire, voir le compte rendu, puis garder. Le fichier d'origine ne change jamais.

use super::*;
use kyf_app::import::Source;
use std::fmt::Write as _;
use std::sync::Condvar;

#[path = "../../../../testdata/visio/pack.rs"]
mod visio_file;

const IMPORT: &str = "Importer un schéma…";
const CHOOSE: &str = "Choisir le fichier…";
const KEEP: &str = "Garder";
const GIVE_UP: &str = "Annuler l'import";
const STOP: &str = "Arrêter";

/// Une page draw.io inventée : un routeur, `switches` switchs, et des bornes dont le type est à confirmer.
pub(super) fn sheet(name: &str, switches: usize, aps: usize) -> String {
    let mut cells = String::new();
    let mut cell = |id: &str, text: &str, style: &str, x: usize, y: usize| {
        write!(
            cells,
            r#"<mxCell id="{name}{id}" value="{text}" style="{style}" vertex="1" parent="1"><mxGeometry x="{x}" y="{y}" width="64" height="48" as="geometry"/></mxCell>"#
        )
        .unwrap();
    };
    let is_full = switches + aps > 0;
    if is_full {
        let router = "shape=mxgraph.cisco.routers.router;html=1;";
        cell("r", "RT-1&lt;br&gt;10.1.0.1", router, 400, 0);
    }
    for rank in 0..switches {
        let switch = "shape=mxgraph.cisco.switches.workgroup_switch;";
        let text = format!("SW-{}", rank + 1);
        cell(&format!("s{rank}"), &text, switch, rank * 220, 200);
    }
    for rank in 0..aps {
        let laptop = "image;image=img/lib/Laptop_128x128.png;";
        let text = format!("PC-{}", rank + 1);
        cell(&format!("a{rank}"), &text, laptop, rank * 150, 400);
    }
    cell("z", "Baie A", "swimlane;startSize=24;", 1400, 0);
    cell("t", "Plan inventé", "text;html=1;", 1400, 300);
    let mut cable = |id: String, from: String, to: String, style: &str| {
        write!(
            cells,
            r#"<mxCell id="{name}{id}" style="{style}" edge="1" parent="1" source="{name}{from}" target="{name}{to}"><mxGeometry relative="1" as="geometry"/></mxCell>"#
        )
        .unwrap();
    };
    for rank in 0..switches {
        cable(
            format!("c{rank}"),
            "r".to_owned(),
            format!("s{rank}"),
            "endArrow=none;",
        );
    }
    for rank in 0..aps.min(switches * 8) {
        let switch = format!("s{}", rank % switches);
        cable(
            format!("d{rank}"),
            switch,
            format!("a{rank}"),
            "endArrow=classic;",
        );
    }
    format!(
        r#"<diagram name="{name}"><mxGraphModel><root><mxCell id="0"/><mxCell id="1" parent="0"/>{cells}</root></mxGraphModel></diagram>"#
    )
}

pub(super) fn drawing(pages: &[(&str, usize, usize)]) -> String {
    let pages = pages
        .iter()
        .map(|(name, switches, aps)| sheet(name, *switches, *aps));
    format!("<mxfile>{}</mxfile>", pages.collect::<String>())
}

const THREE: [(&str, usize, usize); 3] = [("Rez", 2, 3), ("Étage 1", 1, 2), ("Légende", 0, 0)];
/// La seconde page des essais d'un grand dessin.
const EACH_LAST: &str = "Étage 1, 4 équipements, 3 câbles, 1 zone, 1 texte";
/// Ce que le compte rendu dit de chacune.
const EACH: [&str; 3] = [
    "Rez, 6 équipements, 5 câbles, 1 zone, 1 texte",
    "Étage 1, 4 équipements, 3 câbles, 1 zone, 1 texte",
    "Légende, Aucun équipement, 1 zone, 1 texte",
];

fn put(bench: &Bench, name: &str, pages: &[(&str, usize, usize)]) -> PathBuf {
    let path = bench.folder.at(name);
    std::fs::write(&path, drawing(pages)).unwrap();
    path
}

/// Presse « Importer un schéma… » du schéma vide.
fn begin(bench: &mut Bench) {
    bench.window.run();
    bench.window.get_by_label(IMPORT).click();
    bench.window.run();
}

fn has(window: &Window, label: &str) -> bool {
    window.query_all_by_label(label).next().is_some()
}

/// Attend ces mots. Un titre est aussi le nom de sa fenêtre : il peut y être deux fois.
fn comes(bench: &mut Bench, label: &str) {
    bench.until(label, |window| has(window, label));
    bench.window.run();
}

/// Attend que ce libellé s'en aille : un schéma refait vient d'un autre fil.
fn goes(bench: &mut Bench, label: &str) {
    bench.until(label, |window| !has(window, label));
    bench.window.run();
}

/// Passe ce temps en une seule image : l'autre fil n'a presque pas avancé.
fn jump(window: &mut Window, seconds: f64) {
    let now = window.ctx.input(|input| input.time);
    window.input_mut().time = Some(now + seconds);
    window.step();
    window.input_mut().time = None;
}

fn enter(bench: &mut Bench) {
    bench.key(Modifiers::NONE, Key::Enter);
}

/// Une lecture que l'essai retient.
fn held_back(bench: &mut Bench) -> Arc<(Mutex<bool>, Condvar)> {
    let gate = Arc::new((Mutex::new(false), Condvar::new()));
    let own = Arc::clone(&gate);
    let source: Source = Arc::new(move |path| {
        let mut open = own.0.lock().unwrap();
        while !*open {
            open = own.1.wait(open).unwrap();
        }
        Ok((std::fs::read(path).unwrap(), kyf_app::import::Secrecy::default()))
    });
    bench.window.state_mut().set_drawings(source);
    gate
}

fn let_through(gate: &(Mutex<bool>, Condvar)) {
    *gate.0.lock().unwrap() = true;
    gate.1.notify_all();
}

/// Tout le parcours au clavier : le schéma vide, le fichier, le compte rendu, l'onglet.
#[test]
fn importer_au_clavier_du_schema_vide_a_l_onglet() {
    let mut bench = Bench::new();
    let path = put(&bench, "Agence nord.drawio", &THREE);
    let before = std::fs::read(&path).unwrap();
    begin(&mut bench);
    assert_eq!(focused(&bench.window).as_deref(), Some(CHOOSE));
    bench.plan(&[&path]);
    enter(&mut bench);
    comes(&mut bench, KEEP);
    assert_eq!(*bench.planned.wanted.lock().unwrap(), [Wanted::Drawings]);
    assert_eq!(focused(&bench.window).as_deref(), Some(KEEP));
    for label in [
        "Repris",
        "Approché",
        "5 câbles à flèche, repris sans la flèche",
        "À choisir\u{a0}: 1 forme à confirmer, 5 sur le plan",
    ] {
        assert!(has(&bench.window, label), "{label}");
    }
    // Les zones et les textes sont repris : rien n'est laissé.
    assert!(!has(&bench.window, "Laissé"));
    // Rien n'est posé avant « Garder ».
    assert_eq!(bench.names(), ["Nouveau schéma"]);
    enter(&mut bench);
    bench.window.run();
    // Trois pages, un schéma.
    assert_eq!(bench.names(), ["Agence nord"]);
    assert_eq!(bench.window.state().session().document().page_count(), 3);
    assert!(message(&bench.window).contains("Agence nord\u{a0}» est importé."));
    assert!(!bench.window.state().session().can_undo());
    // Un brouillon est gardé ; aucun fichier n'est créé, et le dessin n'a pas changé.
    bench.until("les brouillons", |window| {
        let mut tabs = window.state().tabs().all().iter();
        tabs.all(|tab| tab.keeping().has_copy() && tab.keeping().path().is_none())
    });
    assert_eq!(std::fs::read(&path).unwrap(), before);
    // Tout le plan se voit.
    let session = bench.window.state().session();
    let size = session.size();
    for device in session.document().devices() {
        let at = session
            .view()
            .to_screen(kyf_scene::Point::new(device.position.x, device.position.y));
        assert!(at.x > 0.0 && at.y > 0.0 && at.x < size.x && at.y < size.y);
    }
}

/// Fermer l'onglet importé suffit à défaire l'import.
#[test]
fn un_import_s_annule_en_fermant_l_onglet() {
    let mut bench = Bench::new();
    let path = put(&bench, "Agence.drawio", &[("Rez", 1, 1)]);
    bench.plan(&[&path]);
    bench.key(CONTROL, Key::O);
    comes(&mut bench, KEEP);
    enter(&mut bench);
    bench.window.run();
    assert_eq!(bench.names(), ["Agence"]);
    assert!(message(&bench.window).contains("Agence\u{a0}» est importé."));
    assert!(has(&bench.window, "Enregistrer…"));
    bench.key(CONTROL, Key::W);
    bench.until("fermer", |window| window.state().is_home());
    assert!(path.exists());
}

/// « Importer un schéma… » du menu « ⋯ » mène au même endroit, même sur un schéma déjà dessiné, qui ne change pas.
#[test]
fn importer_du_menu_autres_commandes() {
    let mut bench = Bench::new();
    let plan = bench.file("Siege.kyftopo", template(1));
    let path = put(&bench, "Agence.drawio", &[("Rez", 2, 1)]);
    bench.plan(&[&plan]);
    bench.key(CONTROL, Key::O);
    bench.until("le schéma ouvert", |window| {
        window.state().session().document().devices().len() > 1
    });
    let before = bench.window.state().session().document().clone();
    bench.plan(&[&path]);
    bench.window.get_by_label("Autres commandes").click();
    bench.window.run();
    bench.window.get_by_label(IMPORT).click();
    comes(&mut bench, CHOOSE);
    bench.window.get_by_label(CHOOSE).click();
    comes(&mut bench, KEEP);
    assert_eq!(bench.window.state().session().document(), &before);
    enter(&mut bench);
    bench.window.run();
    assert_eq!(bench.names(), ["Siege", "Agence"]);
}

/// Ctrl+O : un dessin se reconnaît à son contenu. Les schémas s'ouvrent, les dessins viennent l'un après l'autre.
#[test]
fn ouvrir_des_dessins_et_un_schema_a_la_fois() {
    let mut bench = Bench::new();
    let plan = bench.file("Siege.kyftopo", template(1));
    let first = put(&bench, "Un.drawio", &[("A", 1, 0)]);
    let second = put(&bench, "Deux.txt", &[("A", 1, 0)]);
    bench.plan(&[&plan, &first, &second]);
    bench.key(CONTROL, Key::O);
    comes(&mut bench, KEEP);
    assert!(has(&bench.window, "«\u{a0}Un.drawio\u{a0}» · 1 page"));
    assert_eq!(bench.names(), ["Siege"]);
    enter(&mut bench);
    comes(&mut bench, "«\u{a0}Deux.txt\u{a0}» · 1 page");
    // Échap renonce au second, et ne touche pas au premier.
    bench.key(Modifiers::NONE, Key::Escape);
    bench.window.run();
    assert!(!has(&bench.window, KEEP));
    assert_eq!(bench.names(), ["Siege", "Un"]);
}

#[test]
fn echap_renonce_a_chaque_etape() {
    let mut bench = Bench::new();
    let path = put(&bench, "Agence.drawio", &THREE);
    begin(&mut bench);
    bench.key(Modifiers::NONE, Key::Escape);
    bench.window.run();
    assert!(!has(&bench.window, CHOOSE));
    // Renoncer dans la fenêtre de Windows revient au choix.
    begin(&mut bench);
    enter(&mut bench);
    bench.window.run();
    assert!(has(&bench.window, CHOOSE));
    bench.plan(&[&path]);
    enter(&mut bench);
    comes(&mut bench, GIVE_UP);
    bench.key(Modifiers::NONE, Key::Escape);
    bench.window.run();
    assert!(!has(&bench.window, GIVE_UP) && !has(&bench.window, CHOOSE));
    assert_eq!(bench.names(), ["Nouveau schéma"]);
}

/// Une lecture longue se montre après une demi-seconde. Entrée n'y fait rien, Échap l'arrête.
#[test]
fn une_lecture_longue_se_voit_et_s_arrete() {
    let mut bench = Bench::new();
    let path = put(&bench, "Agence.drawio", &THREE);
    let gate = held_back(&mut bench);
    begin(&mut bench);
    bench.plan(&[&path]);
    enter(&mut bench);
    wait(&mut bench.window, 0.3);
    assert!(!has(&bench.window, STOP));
    wait(&mut bench.window, 0.6);
    assert!(has(&bench.window, STOP) && has(&bench.window, "Lecture de «\u{a0}Agence.drawio\u{a0}»"));
    for key in [Key::Enter, Key::Space] {
        bench.key(Modifiers::NONE, key);
        assert!(has(&bench.window, STOP));
    }
    // Elle attend sans redessiner sans fin.
    bench.window.run();
    bench.key(Modifiers::NONE, Key::Escape);
    bench.window.run();
    assert!(!has(&bench.window, STOP));
    let_through(&gate);
    std::thread::sleep(Duration::from_millis(50));
    wait(&mut bench.window, 2.0);
    assert!(!has(&bench.window, KEEP));
    // La suivante va au bout, et le compte rendu prend la place de la lecture.
    *gate.0.lock().unwrap() = false;
    begin(&mut bench);
    bench.plan(&[&path]);
    enter(&mut bench);
    wait(&mut bench.window, 0.8);
    assert!(has(&bench.window, STOP));
    let_through(&gate);
    comes(&mut bench, KEEP);
    assert_eq!(focused(&bench.window).as_deref(), Some(KEEP));
}

/// Une lecture qui finit pendant que l'on écrit un nom attend : « Garder » ne prend pas la touche.
#[test]
fn le_compte_rendu_attend_la_fin_de_la_frappe() {
    let mut bench = Bench::new();
    let plan = bench.file("Siege.kyftopo", template(1));
    let path = put(&bench, "Agence.drawio", &THREE);
    bench.open(&[&plan]);
    let gate = held_back(&mut bench);
    bench.plan(&[&path]);
    bench.key(CONTROL, Key::O);
    wait(&mut bench.window, 0.1);
    let name = bench.window.state().session().document().devices()[1]
        .name
        .clone();
    let place = at(&bench.window, &name);
    for _ in 0..2 {
        click(&mut bench.window, place, Modifiers::NONE);
    }
    bench.window.step();
    assert!(has(&bench.window, "Nom de l'équipement"));
    let_through(&gate);
    for _ in 0..40 {
        letters(&mut bench.window, "a");
        std::thread::sleep(Duration::from_millis(1));
        bench.window.run_steps(6);
        assert!(!has(&bench.window, KEEP) && !has(&bench.window, STOP));
    }
    enter(&mut bench);
    assert!(!has(&bench.window, KEEP));
    comes(&mut bench, KEEP);
    assert_eq!(bench.names(), ["Siege"]);
}

/// Un fichier lâché sur la fenêtre.
#[derive(Debug)]
pub(super) struct Dropped(pub(super) PathBuf);

impl egui::DroppedFile for Dropped {
    fn path(&self) -> &Path {
        &self.0
    }

    fn bytes(&self) -> Result<Vec<u8>, String> {
        Err("kyfTopo lit lui-même".to_owned())
    }
}

/// Un dessin déposé dans le cadre, ou sur la fenêtre, mène au compte rendu.
#[test]
fn deposer_un_dessin() {
    for is_open in [true, false] {
        let mut bench = Bench::new();
        let path = put(&bench, "Agence.drawio", &THREE);
        if is_open {
            begin(&mut bench);
        }
        let dropped = std::sync::Arc::new(Dropped(path));
        bench.window.input_mut().dropped_files.push(dropped);
        bench.window.step();
        comes(&mut bench, KEEP);
    }
}

/// Le type d'une forme se choisit au clavier. Échap ferme d'abord la liste, et le clavier revient à son bouton.
#[test]
fn choisir_le_type_d_une_forme() {
    let mut bench = Bench::new();
    let path = put(&bench, "Agence.drawio", &[("Rez", 1, 3)]);
    bench.plan(&[&path]);
    bench.key(CONTROL, Key::O);
    comes(&mut bench, KEEP);
    let button = |window: &Window| {
        let nodes = window.root().children_recursive();
        let mut labels = nodes.filter_map(|node| node.accesskit_node().label());
        labels.find(|label| label.contains(" devient\u{a0}: ")).unwrap()
    };
    let first = button(&bench.window);
    bench.window.get_by_label(&first).focus();
    bench.window.step();
    bench.key(Modifiers::NONE, Key::Space);
    bench.window.run();
    assert!(has(&bench.window, "Pare-feu"));
    bench.key(Modifiers::NONE, Key::Escape);
    bench.window.run();
    assert!(!has(&bench.window, "Pare-feu") && has(&bench.window, KEEP));
    assert_eq!(focused(&bench.window), Some(first.clone()));
    bench.key(Modifiers::NONE, Key::Space);
    bench.window.run();
    bench.window.get_by_label("Pare-feu").focus();
    bench.window.run();
    enter(&mut bench);
    bench.window.run();
    let now = button(&bench.window);
    assert!(now.ends_with("Pare-feu"), "{now}");
    assert_eq!(focused(&bench.window), Some(now));
    bench.window.get_by_label(KEEP).click_accesskit();
    bench.window.run();
    goes(&mut bench, KEEP);
    let devices = bench.window.state().session().document().devices().to_vec();
    let of = |name: &str| devices.iter().find(|device| device.name == name).unwrap();
    assert!(
        (1..=3).all(|rank| &*of(&format!("PC-{rank}")).kind == "pare-feu"),
        "{devices:?}"
    );
    assert_ne!(&*of("SW-1").kind, "pare-feu");
}

/// La liste des types s'ouvre sur celui d'à présent, le clavier dessus ; les flèches vont d'une ligne à l'autre, même hors de vue.
#[test]
fn la_liste_des_types_s_ouvre_sur_celui_d_a_present() {
    let mut bench = Bench::new();
    let path = put(&bench, "Agence.drawio", &[("Rez", 1, 3)]);
    bench.plan(&[&path]);
    bench.key(CONTROL, Key::O);
    comes(&mut bench, KEEP);
    let button = "laptop devient\u{a0}: Ordinateur portable";
    bench.window.get_by_label(button).focus();
    bench.window.step();
    bench.key(Modifiers::NONE, Key::Space);
    bench.window.run();
    let names: Vec<_> = kyf_app::catalog::all().iter().map(|kind| kind.name).collect();
    let at = names
        .iter()
        .position(|name| *name == "Ordinateur portable")
        .unwrap();
    assert_eq!(focused(&bench.window).as_deref(), Some(names[at]));
    let line = bench.window.get_by_role_and_label(Role::MenuItemRadio, names[at]);
    assert!(line.accesskit_node().raw_bounds().is_some());
    for (key, to) in [
        (Key::ArrowDown, at + 1),
        (Key::ArrowUp, at),
        (Key::ArrowUp, at - 1),
        (Key::Home, 0),
        (Key::ArrowUp, 0),
        (Key::End, names.len() - 1),
        (Key::ArrowDown, names.len() - 1),
    ] {
        bench.key(Modifiers::NONE, key);
        bench.window.run();
        assert_eq!(focused(&bench.window).as_deref(), Some(names[to]));
    }
    enter(&mut bench);
    bench.window.run();
    let last = format!("laptop devient\u{a0}: {}", names[names.len() - 1]);
    assert_eq!(focused(&bench.window), Some(last));
}

/// Sans aucune page, le clavier n'est pas sur « Garder », grisé, mais sur « Tout cocher ».
#[test]
fn sans_page_le_clavier_est_sur_tout_cocher() {
    let mut bench = Bench::new();
    let path = put(&bench, "Agence.drawio", &THREE);
    bench.plan(&[&path]);
    bench.key(CONTROL, Key::O);
    comes(&mut bench, KEEP);
    // La fenêtre se centre à l'image qui suit.
    bench.window.run();
    for page in EACH {
        let at = bench.window.get_by_label(page).rect().center();
        click(&mut bench.window, at, Modifiers::NONE);
        bench.window.run();
    }
    assert_eq!(focused(&bench.window).as_deref(), Some("Tout cocher"));
    // Une page sans équipement se coche comme les autres.
    let empty = bench.window.get_by_label(EACH[2]);
    assert_eq!(empty.accesskit_node().role(), Role::CheckBox);
    enter(&mut bench);
    bench.window.run();
    assert!(!has(&bench.window, "Tout cocher"));
    // Le clavier revient à « Garder », qui répond de nouveau.
    assert_eq!(focused(&bench.window).as_deref(), Some(KEEP));
}

/// En fenêtre étroite, ce qui n'est pas repris tel quel se dit à côté des boutons, et y mène.
#[test]
fn en_fenetre_etroite_un_lien_mene_a_ce_qui_manque() {
    let mut bench = Bench::with(builder(Theme::Light, [470.0, 540.0], 1.0), Sample::Empty);
    let path = put(&bench, "Agence.drawio", &THREE);
    bench.plan(&[&path]);
    bench.key(CONTROL, Key::O);
    comes(&mut bench, KEEP);
    bench.window.run();
    let see = "Voir\u{a0}: 5 câbles à flèche, repris sans la flèche";
    let is_seen = |window: &Window| {
        let node = window.get_by_label(see);
        node.accesskit_node().raw_bounds().is_some()
    };
    assert!(!is_seen(&bench.window));
    bench.window.get_by_label("5 approchés").click();
    bench.window.run();
    assert!(is_seen(&bench.window));
}

/// Arrêter une lecture abandonne aussi les dessins qui attendaient, et le dit. Un seul, ou plusieurs.
#[test]
fn arreter_dit_ce_qui_n_a_pas_ete_lu() {
    for (all, said) in [
        (1, ""),
        (2, "1 autre fichier n'a pas été lu."),
        (3, "2 autres fichiers n'ont pas été lus."),
    ] {
        let mut bench = Bench::new();
        let paths: Vec<_> = (0..all)
            .map(|rank| put(&bench, &format!("Plan {rank}.drawio"), &[("A", 1, 1)]))
            .collect();
        let gate = held_back(&mut bench);
        bench.plan(&paths.iter().map(PathBuf::as_path).collect::<Vec<_>>());
        bench.key(CONTROL, Key::O);
        comes(&mut bench, STOP);
        bench.key(Modifiers::NONE, Key::Escape);
        bench.window.run();
        assert_eq!(message(&bench.window).contains("autre"), all > 1);
        assert!(
            message(&bench.window).contains(said),
            "{}",
            message(&bench.window)
        );
        let_through(&gate);
        wait(&mut bench.window, 1.0);
        assert!(!has(&bench.window, KEEP) && !has(&bench.window, STOP));
    }
}

/// Un dessin déposé pendant une lecture ou sur un compte rendu attend son tour.
#[test]
fn deposer_pendant_un_import() {
    for is_read in [false, true] {
        let mut bench = Bench::new();
        let paths = ["Un.drawio", "Deux.drawio"].map(|name| put(&bench, name, &[("A", 1, 1)]));
        let gate = held_back(&mut bench);
        if is_read {
            let_through(&gate);
        }
        bench.plan(&[&paths[0]]);
        bench.key(CONTROL, Key::O);
        comes(&mut bench, if is_read { KEEP } else { STOP });
        let dropped = std::sync::Arc::new(Dropped(paths[1].clone()));
        bench.window.input_mut().dropped_files.push(dropped);
        bench.window.step();
        let_through(&gate);
        comes(&mut bench, "«\u{a0}Un.drawio\u{a0}» · 1 page");
        bench.window.run();
        enter(&mut bench);
        comes(&mut bench, "«\u{a0}Deux.drawio\u{a0}» · 1 page");
        bench.window.run();
        enter(&mut bench);
        bench.window.run();
        assert_eq!(bench.names(), ["Un", "Deux"]);
    }
}

/// Renoncer rend le clavier au bouton d'où l'on venait.
#[test]
fn renoncer_rend_le_clavier() {
    let mut bench = Bench::new();
    bench.window.get_by_label(IMPORT).focus();
    bench.window.step();
    enter(&mut bench);
    comes(&mut bench, CHOOSE);
    bench.window.run();
    assert_eq!(focused(&bench.window).as_deref(), Some(CHOOSE));
    bench.key(Modifiers::NONE, Key::Escape);
    bench.window.run();
    assert_eq!(focused(&bench.window).as_deref(), Some(IMPORT));
}

/// Une question de fermeture passe devant la lecture. « Rester » la retrouve avec son titre, même si le dessin est lu entre-temps.
#[test]
fn rester_retrouve_le_titre_de_la_lecture() {
    let title = "Lecture de «\u{a0}Agence.drawio\u{a0}»";
    for is_read_meanwhile in [false, true] {
        let mut bench = Bench::new();
        let plan = bench.file("Siege.kyftopo", template(0));
        bench.open(&[&plan]);
        let path = put(&bench, "Agence.drawio", &THREE);
        let gate = held_back(&mut bench);
        // Rien ne s'écrit plus : fermer pose alors une question.
        bench.cut.store(true, Ordering::Relaxed);
        bench.change();
        bench.plan(&[&path]);
        bench.key(CONTROL, Key::O);
        comes(&mut bench, STOP);
        close(&mut bench.window);
        bench.until("la question", |window| has(window, "Rester"));
        if is_read_meanwhile {
            let_through(&gate);
        }
        for _ in 0..200 {
            bench.window.step();
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(!has(&bench.window, STOP));
        bench.window.get_by_label("Rester").click();
        let mut seen = 0;
        for _ in 0..200 {
            bench.window.step();
            if has(&bench.window, STOP) {
                seen += 1;
                assert!(has(&bench.window, title), "{is_read_meanwhile}, image {seen}");
            }
        }
        assert!(seen > 0, "{is_read_meanwhile}");
        let_through(&gate);
        comes(&mut bench, KEEP);
    }
}

/// « Voir » montre l'objet au milieu du plan, sans rien pouvoir y changer. Les flèches vont au suivant ; Échap revient à la même ligne.
#[test]
fn voir_sur_le_plan_avant_de_garder() {
    let mut bench = Bench::new();
    let path = put(&bench, "Agence.drawio", &THREE);
    bench.plan(&[&path]);
    bench.key(CONTROL, Key::O);
    comes(&mut bench, KEEP);
    let line = "Voir\u{a0}: 5 câbles à flèche, repris sans la flèche";
    let back = "Revenir au compte rendu";
    for (link, stops) in [
        (
            "Les voir sur le plan",
            [
                "PC-1\u{a0}: 1 sur 5",
                "PC-2\u{a0}: 2 sur 5",
                "PC-2\u{a0}: 5 sur 5",
            ],
        ),
        (
            line,
            [
                "SW-1 – PC-1\u{a0}: 1 sur 5",
                "SW-2 – PC-2\u{a0}: 2 sur 5",
                "SW-1 – PC-2\u{a0}: 5 sur 5",
            ],
        ),
    ] {
        bench.window.get_by_label(link).focus();
        bench.window.step();
        enter(&mut bench);
        bench.window.run();
        assert_eq!(focused(&bench.window).as_deref(), Some(back));
        assert!(!has(&bench.window, KEEP));
        assert!(
            message(&bench.window).contains(stops[0]),
            "{}",
            message(&bench.window)
        );
        bench.key(Modifiers::NONE, Key::ArrowRight);
        bench.window.run();
        assert!(
            message(&bench.window).contains(stops[1]),
            "{}",
            message(&bench.window)
        );
        // Du premier, on revient au dernier, sur une autre page.
        for _ in 0..2 {
            bench.key(Modifiers::NONE, Key::ArrowLeft);
        }
        bench.window.run();
        assert!(
            message(&bench.window).contains(stops[2]),
            "{}",
            message(&bench.window)
        );
        assert_eq!(focused(&bench.window).as_deref(), Some(back));
        bench.key(Modifiers::NONE, Key::Escape);
        bench.window.run();
        assert_eq!(focused(&bench.window).as_deref(), Some(link));
        assert!(has(&bench.window, KEEP));
    }
    // La vue regardée ne suit pas le schéma gardé : il se montre en entier.
    bench.window.get_by_label(KEEP).click_accesskit();
    bench.window.run();
    let session = bench.window.state().session();
    let (scene, size) = (
        session.scene().on_screen(&session.view()).unwrap(),
        session.size(),
    );
    assert!(scene.min.x >= 0.0 && scene.min.y >= 0.0 && scene.max.x <= size.x && scene.max.y <= size.y);
}

/// Les pages se cochent ; sans aucune, « Garder » ne garde rien et dit pourquoi.
#[test]
fn cocher_les_pages() {
    let mut bench = Bench::new();
    let path = put(&bench, "Agence.drawio", &THREE);
    bench.plan(&[&path]);
    bench.key(CONTROL, Key::O);
    comes(&mut bench, KEEP);
    for page in EACH {
        bench.window.get_by_label(page).click_accesskit();
        bench.window.run();
    }
    assert!(has(&bench.window, "Cochez au moins une page."));
    bench.window.get_by_label(KEEP).click_accesskit();
    bench.window.run();
    assert!(has(&bench.window, KEEP));
    // Au clavier aussi, et « Tout cocher » les remet.
    bench.window.get_by_label("Tout cocher").click_accesskit();
    bench.window.run();
    assert!(!has(&bench.window, "Tout cocher"));
    for page in [EACH[0], EACH[2]] {
        bench.window.get_by_label(page).focus();
        bench.window.step();
        bench.key(Modifiers::NONE, Key::Space);
        bench.window.run();
    }
    bench.window.get_by_label(KEEP).focus();
    bench.window.step();
    enter(&mut bench);
    goes(&mut bench, KEEP);
    assert_eq!(bench.names(), ["Agence, Étage 1"]);
}

/// Un dessin dont on laisse une page : son schéma se refait sans figer la fenêtre. Appuyer deux fois sur « Garder » n'en donne qu'un.
#[test]
fn garder_des_pages_ne_fige_pas_la_fenetre() {
    let mut bench = Bench::new();
    let path = put(&bench, "Agence.drawio", &[("Rez", 300, 2400), ("Étage 1", 1, 2)]);
    bench.plan(&[&path]);
    bench.key(CONTROL, Key::O);
    comes(&mut bench, KEEP);
    let leave = |bench: &mut Bench| {
        bench.window.get_by_label(EACH_LAST).click_accesskit();
        bench.window.run();
        bench.window.get_by_label(KEEP).focus();
        bench.window.step();
    };
    leave(&mut bench);
    enter(&mut bench);
    // Rien n'est encore posé : la fenêtre a repris la main avant que le schéma soit prêt.
    assert_eq!(bench.names(), ["Nouveau schéma"]);
    assert!(has(&bench.window, KEEP));
    enter(&mut bench);
    bench.window.get_by_label("Tout cocher").click_accesskit();
    bench.until("le schéma", |window| {
        window.state().tabs().all()[0].name() != "Nouveau schéma"
    });
    wait(&mut bench.window, 0.3);
    assert_eq!(bench.names(), ["Agence, Rez"]);
    assert!(!has(&bench.window, KEEP));
}

/// Si cela dure, l'attente se montre. Arrêter revient au compte rendu, tel qu'on l'a laissé.
#[test]
fn arreter_la_preparation_revient_au_compte_rendu() {
    let mut bench = Bench::new();
    let path = put(&bench, "Agence.drawio", &[("Rez", 300, 2400), ("Étage 1", 1, 2)]);
    bench.plan(&[&path]);
    bench.key(CONTROL, Key::O);
    comes(&mut bench, KEEP);
    bench.window.get_by_label(EACH_LAST).click_accesskit();
    bench.window.run();
    bench.window.get_by_label(KEEP).focus();
    bench.window.step();
    bench.window.key_press_modifiers(Modifiers::NONE, Key::Enter);
    bench.window.step();
    jump(&mut bench.window, 0.6);
    let title = "Préparation de «\u{a0}Agence.drawio\u{a0}»";
    assert!(has(&bench.window, title) && !has(&bench.window, KEEP));
    // Entrée, pressée une fois de trop, n'arrête rien.
    enter(&mut bench);
    assert!(!has(&bench.window, KEEP));
    bench.key(Modifiers::NONE, Key::Escape);
    bench.window.run();
    assert!(has(&bench.window, KEEP) && has(&bench.window, "Tout cocher"));
    wait(&mut bench.window, 2.0);
    assert_eq!(bench.names(), ["Nouveau schéma"]);
    // Et l'on peut garder ensuite.
    bench.window.get_by_label(KEEP).focus();
    bench.window.step();
    enter(&mut bench);
    bench.until("le schéma", |window| {
        window.state().tabs().all()[0].name() == "Agence, Rez"
    });
}

/// Des milliers de types inconnus : seuls ceux que l'on voit se posent, et le clavier va plus loin qu'eux.
#[test]
fn une_longue_liste_de_formes_ne_pose_que_ce_qui_se_voit() {
    let devices: Vec<_> = (0..20_000)
        .map(|rank| {
            let (x, y) = (rank % 140 * 120, rank / 140 * 120);
            format!(r#"{{ "id": "e{rank}", "type": "truc-{rank}", "position": {{ "x": {x}, "y": {y} }} }}"#)
        })
        .collect();
    let mut bench = Bench::new();
    let path = bench.folder.at("Agence.json");
    std::fs::write(
        &path,
        format!(r#"{{ "format": 4, "equipements": [{}] }}"#, devices.join(",")),
    )
    .unwrap();
    bench.plan(&[&path]);
    bench.key(CONTROL, Key::O);
    comes(&mut bench, KEEP);
    let posed = |bench: &Bench| {
        let nodes = bench.window.root().children_recursive();
        let is_kind = |label: String| label.contains(" devient\u{a0}: ");
        nodes
            .filter(|node| is_kind(node.accesskit_node().label().unwrap_or_default()))
            .count()
    };
    assert!((1..40).contains(&posed(&bench)), "{}", posed(&bench));
    bench
        .window
        .get_by_label("truc-0 devient\u{a0}: Équipement générique")
        .focus();
    bench.window.step();
    for rank in 1..30 {
        bench.key(Modifiers::NONE, Key::Tab);
        bench.window.run();
        let wanted = format!("truc-{rank} devient\u{a0}: Équipement générique");
        assert_eq!(focused(&bench.window), Some(wanted));
    }
    assert!(posed(&bench) < 40);
}

/// Espace décoche une page, Espace la recoche : le clavier reste sur sa ligne quand « Tout cocher » apparaît.
#[test]
fn espace_deux_fois_recoche_la_page() {
    for size in [[470.0, 540.0], [1280.0, 720.0]] {
        let mut bench = Bench::with(builder(Theme::Light, size, 1.0), Sample::Empty);
        let path = put(&bench, "Agence.drawio", &THREE);
        bench.plan(&[&path]);
        bench.key(CONTROL, Key::O);
        comes(&mut bench, KEEP);
        let page = EACH[0];
        bench.window.get_by_label(page).focus();
        bench.window.run();
        for is_offered in [true, false] {
            bench.key(Modifiers::NONE, Key::Space);
            bench.window.run();
            assert_eq!(focused(&bench.window).as_deref(), Some(page), "{size:?}");
            assert_eq!(has(&bench.window, "Tout cocher"), is_offered, "{size:?}");
        }
    }
}

/// Un fichier refusé n'ouvre rien. « Choisir un autre fichier… » a le clavier, et rouvre la fenêtre de Windows.
#[test]
fn un_refus_fait_choisir_un_autre_fichier() {
    let mut bench = Bench::new();
    let bad = bench.folder.at("Plan.xml");
    std::fs::write(&bad, b"<html/>").unwrap();
    let good = put(&bench, "Agence.drawio", &THREE);
    begin(&mut bench);
    bench.plan(&[&bad]);
    enter(&mut bench);
    comes(&mut bench, "«\u{a0}Plan.xml\u{a0}» ne s'ouvre pas");
    assert!(has(
        &bench.window,
        "Ce n'est ni un schéma de kyfRev, ni un dessin de draw.io ou de Visio."
    ));
    assert_eq!(
        focused(&bench.window).as_deref(),
        Some("Choisir un autre fichier…")
    );
    bench.plan(&[&good]);
    enter(&mut bench);
    comes(&mut bench, KEEP);
    assert_eq!(bench.names(), ["Nouveau schéma"]);
    // Un dessin sans équipement dit ce qu'il contient.
    bench.key(Modifiers::NONE, Key::Escape);
    let empty = put(&bench, "Vide.drawio", &[("Légende", 0, 0)]);
    bench.plan(&[&empty]);
    bench.key(CONTROL, Key::O);
    comes(&mut bench, "Aucun équipement dans «\u{a0}Vide.drawio\u{a0}»");
    assert!(has(&bench.window, "1 zone\u{a0}: «\u{a0}Baie A\u{a0}»"));
}

/// Un dessin Visio s'ouvre comme un dessin de draw.io : par la fenêtre de Windows, par « Importer un schéma… », ou déposé.
#[test]
fn un_dessin_visio_mene_au_meme_compte_rendu() {
    for way in 0..3 {
        let mut bench = Bench::new();
        let path = bench.folder.at("Agence nord.vsdx");
        let bytes = visio_file::pack(&visio_file::SIEGE);
        std::fs::write(&path, &bytes).unwrap();
        match way {
            0 => {
                bench.plan(&[&path]);
                bench.key(CONTROL, Key::O);
            }
            1 => {
                begin(&mut bench);
                assert!(has(&bench.window, "Visio\u{a0}: .vsdx"));
                bench.plan(&[&path]);
                enter(&mut bench);
            }
            _ => {
                let dropped = std::sync::Arc::new(Dropped(path.clone()));
                bench.window.input_mut().dropped_files.push(dropped);
                bench.window.step();
            }
        }
        comes(&mut bench, KEEP);
        assert_eq!(bench.names(), ["Nouveau schéma"]);
        enter(&mut bench);
        assert_eq!(bench.names(), ["Agence nord"], "{way}");
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
    }
}

const AGENCE: &[u8] = include_bytes!("../../../../testdata/kyfrev/agence.json");

/// Un schéma de kyfRev s'ouvre comme un dessin de draw.io, de toutes les façons. Son fichier ne change pas.
#[test]
fn un_schema_de_kyfrev_mene_au_meme_compte_rendu() {
    for way in 0..4 {
        let mut bench = Bench::new();
        let path = bench.folder.at("Agence.json");
        std::fs::write(&path, AGENCE).unwrap();
        match way {
            0 => {
                bench.plan(&[&path]);
                bench.key(CONTROL, Key::O);
            }
            1 => {
                begin(&mut bench);
                assert!(has(&bench.window, "kyfRev\u{a0}: .json"));
                bench.plan(&[&path]);
                enter(&mut bench);
            }
            2 => {
                let dropped = std::sync::Arc::new(Dropped(path.clone()));
                bench.window.input_mut().dropped_files.push(dropped);
                bench.window.step();
            }
            _ => bench.window.state_mut().launch(vec![path.clone()]),
        }
        comes(&mut bench, KEEP);
        assert!(
            has(&bench.window, "1 relation de kyfRev, qui n'est pas un câble"),
            "{way}"
        );
        assert_eq!(bench.names(), ["Nouveau schéma"]);
        enter(&mut bench);
        assert_eq!(bench.names(), ["Agence nord"], "{way}");
        // Une relation ferait rouvrir le schéma en lecture seule : elle est dite, et reste au fichier de kyfRev.
        let document = bench.window.state().session().document();
        assert_eq!(
            (document.page_count(), document.relations().len()),
            (3, 0),
            "{way}"
        );
        // Des brouillons : rien ne les relie au fichier de kyfRev.
        assert!(
            bench
                .window
                .state()
                .tabs()
                .all()
                .iter()
                .all(|tab| tab.keeping().path().is_none())
        );
        assert_eq!(std::fs::read(&path).unwrap(), AGENCE);
    }
}

/// Un fichier à macros ne s'ouvre pas, et dit comment en faire un fichier qui se lit.
#[test]
fn un_fichier_visio_a_macros_dit_quoi_faire() {
    let mut bench = Bench::new();
    let path = bench.folder.at("Baie nord.vsdm");
    let mut parts = visio_file::SIEGE.to_vec();
    parts.push(("visio/vbaProject.bin", b"rien"));
    std::fs::write(&path, visio_file::pack(&parts)).unwrap();
    bench.plan(&[&path]);
    bench.key(CONTROL, Key::O);
    comes(&mut bench, "Ce fichier contient des macros");
    assert!(has(&bench.window, "3. Importez le nouveau fichier."));
    assert_eq!(bench.names(), ["Nouveau schéma"]);
}

/// Un fichier protégé dit la même chose par Ctrl+O, par « Importer un schéma… » ou déposé, même avec un schéma qui s'ouvre.
#[test]
fn un_fichier_protege_dit_la_meme_chose_partout() {
    for way in 0..4 {
        let mut bench = Bench::new();
        let path = bench.folder.at("Baie nord.vsdx");
        let mut bytes = b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1".to_vec();
        bytes.extend("EncryptedPackage".encode_utf16().flat_map(u16::to_le_bytes));
        std::fs::write(&path, bytes).unwrap();
        match way {
            0 => {
                bench.plan(&[&path]);
                bench.key(CONTROL, Key::O);
            }
            1 => {
                begin(&mut bench);
                bench.plan(&[&path]);
                enter(&mut bench);
            }
            2 => {
                let dropped = std::sync::Arc::new(Dropped(path.clone()));
                bench.window.input_mut().dropped_files.push(dropped);
                bench.window.step();
            }
            _ => {
                let plan = bench.file("Siege.kyftopo", template(1));
                bench.plan(&[&plan, &path]);
                bench.key(CONTROL, Key::O);
            }
        }
        comes(&mut bench, "Ce fichier est protégé");
        let said = "S'il vient de Visio, enregistrez-en là-bas une copie sans protection, puis importez-la.";
        assert!(has(&bench.window, said), "{way}");
    }
}

/// Une question tient sous la barre de titre, qui reste entière.
#[track_caller]
pub(super) fn under_the_bar(window: &Window, what: &str) {
    let place = area(window, "Question");
    let bottom = window.ctx.content_rect().bottom();
    assert!(
        place.top() > 35.4 && place.bottom() < bottom + 0.6,
        "{what} : {place:?}"
    );
}

/// À toute taille, le titre et les boutons se voient, et rien ne dépasse.
#[test]
fn le_compte_rendu_tient_dans_la_fenetre() {
    let names: Vec<String> = (1..=30).map(|rank| format!("Page {rank}")).collect();
    let pages: Vec<_> = names.iter().map(|name| (&**name, 1, 2)).collect();
    for size in [[470.0, 540.0], [600.0, 540.0], [1280.0, 720.0], [3440.0, 1440.0]] {
        for pages in [&pages[..], &THREE[..], &THREE[..1]] {
            let mut bench = Bench::with(builder(Theme::Light, size, 1.0), Sample::Empty);
            let path = put(&bench, "Agence nord.drawio", pages);
            bench.plan(&[&path]);
            bench.key(CONTROL, Key::O);
            comes(&mut bench, KEEP);
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, size.into());
            for label in [KEEP, GIVE_UP] {
                let place = bench.window.get_by_label(label).rect();
                assert!(
                    screen.shrink(8.0).contains_rect(place),
                    "{label} : {place:?} à {size:?}"
                );
            }
            let window = egui::Id::unique("Question");
            let window = bench.window.ctx.memory(|memory| memory.area_rect(window));
            let width = window.unwrap().width();
            under_the_bar(&bench.window, &format!("{size:?}"));
            if size[0] >= 1280.0 {
                assert!((width - 680.0).abs() < 3.0, "{width}");
            } else if size[0] < 560.0 {
                assert!((width - size[0]).abs() < 1.0, "{width}");
            }
        }
    }
}

/// Un grand dessin se lit sans figer la fenêtre, et son compte rendu se redessine vite.
#[test]
fn un_grand_dessin_ne_fige_pas_la_fenetre() {
    let mut bench = Bench::new();
    let path = put(&bench, "Grand.drawio", &[("Rez", 400, 1600)]);
    bench.plan(&[&path]);
    bench.key(CONTROL, Key::O);
    comes(&mut bench, KEEP);
    enter(&mut bench);
    bench.window.run();
    assert_eq!(bench.window.state().session().document().devices().len(), 2001);
}

/// 2 000 équipements : la plus longue image et la médiane, de la lecture à l'onglet.
#[test]
#[ignore = "ne contrôle rien : une mesure, à lancer seule et en release"]
fn mesurer_un_grand_import() {
    let mut bench = Bench::new();
    let path = put(&bench, "Grand.drawio", &[("Rez", 400, 1600)]);
    bench.plan(&[&path]);
    let press = |bench: &mut Bench, key, modifiers| {
        for pressed in [true, false] {
            bench.window.input_mut().events.push(Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers,
            });
        }
    };
    type Seen = fn(&Window) -> bool;
    let steps: [(&str, Key, Modifiers, Seen); 5] = [
        ("lire", Key::O, CONTROL, |window| has(window, KEEP)),
        ("voir sur le plan", Key::Enter, Modifiers::NONE, |window| {
            has(window, "Revenir au compte rendu")
        }),
        ("suivant", Key::ArrowRight, Modifiers::NONE, |_| true),
        ("revenir", Key::Escape, Modifiers::NONE, |window| {
            has(window, KEEP)
        }),
        ("garder", Key::Enter, Modifiers::NONE, |window| !has(window, KEEP)),
    ];
    for (what, key, modifiers, done) in steps {
        match what {
            "voir sur le plan" => bench.window.get_by_label("Les voir sur le plan").focus(),
            "garder" => bench.window.get_by_label(KEEP).focus(),
            _ => {}
        }
        bench.window.step();
        press(&mut bench, key, modifiers);
        let (start, mut times, mut after) = (Instant::now(), Vec::new(), 0);
        while after < 40 {
            let image = Instant::now();
            bench.window.step();
            times.push(image.elapsed().as_secs_f64() * 1e3);
            after += usize::from(done(&bench.window));
            assert!(start.elapsed() < Duration::from_secs(30), "{what}");
            std::thread::sleep(Duration::from_millis(1));
        }
        times.sort_by(|a, b| b.total_cmp(a));
        println!(
            "{what} : {} images, pires {:.1?}, médiane {:.1}",
            times.len(),
            &times[..3],
            times[times.len() / 2]
        );
    }
}

/// N'importe quels gestes, n'importe quand : aucun schéma ne se perd, aucun dessin ne change.
#[test]
fn au_hasard_rien_ne_se_perd() {
    for seed in 1..=6_u64 {
        let mut bench = Bench::new();
        let drawings = [
            put(&bench, "Un.drawio", &THREE),
            put(&bench, "Deux.drawio", &[("A", 1, 1)]),
        ];
        let bad = bench.folder.at("Faux.drawio");
        std::fs::write(&bad, b"<mxfile><diagram>%%</diagram></mxfile>").unwrap();
        let before: Vec<_> = drawings.iter().map(|path| std::fs::read(path).unwrap()).collect();
        let mut state = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let mut pick = |most: u64| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state % most
        };
        let mut most = 1;
        for _ in 0..100 {
            match pick(12) {
                0 => {
                    bench.plan(&[&drawings[pick(2) as usize], &bad]);
                    bench.key(CONTROL, Key::O);
                }
                1 if has(&bench.window, IMPORT) => bench.window.get_by_label(IMPORT).click(),
                2 => bench.plan(&[&drawings[pick(2) as usize]]),
                3 | 4 => enter(&mut bench),
                5 => bench.key(Modifiers::NONE, Key::Escape),
                6 | 7 => bench.key(Modifiers::NONE, Key::Tab),
                8 => bench.key(Modifiers::NONE, Key::Space),
                9 => {
                    let at = pos2(pick(900) as f32, pick(700) as f32);
                    click(&mut bench.window, at, Modifiers::NONE);
                }
                _ => {
                    std::thread::sleep(Duration::from_millis(2));
                    wait(&mut bench.window, pick(3) as f32 * 0.4);
                }
            }
            bench.window.step();
            // Rien ne ferme un onglet ici, sauf un schéma vide qui laisse sa place.
            let tabs = bench.window.state().tabs().all().iter();
            let full = tabs
                .filter(|tab| !tab.session().document().devices().is_empty())
                .count();
            assert!(full + 1 >= most, "graine {seed}");
            most = most.max(full);
        }
        for (path, before) in drawings.iter().zip(&before) {
            assert_eq!(&std::fs::read(path).unwrap(), before);
        }
    }
}

#[cfg(windows)]
mod images {
    use super::*;
    use std::sync::PoisonError;

    fn report(bench: &mut Bench, pages: &[(&str, usize, usize)]) {
        let path = put(bench, "Agence nord.drawio", pages);
        bench.plan(&[&path]);
        bench.key(CONTROL, Key::O);
        comes(bench, KEEP);
    }

    fn visio(bench: &mut Bench, parts: &[(&str, &[u8])]) {
        let path = bench.folder.at("Agence nord.vsdx");
        std::fs::write(&path, visio_file::pack(parts)).unwrap();
        bench.plan(&[&path]);
        bench.key(CONTROL, Key::O);
    }

    fn kyfrev(bench: &mut Bench) {
        let path = bench.folder.at("Agence nord.json");
        std::fs::write(&path, AGENCE).unwrap();
        bench.plan(&[&path]);
        bench.key(CONTROL, Key::O);
        comes(bench, KEEP);
    }

    /// Le milieu du compte rendu, une fois défilé jusque-là.
    fn below(bench: &mut Bench) {
        let at = bench.window.get_by_label(KEEP).rect().center() - egui::vec2(200.0, 200.0);
        bench.window.event(Event::PointerMoved(at));
        for _ in 0..12 {
            bench.window.event(Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, -120.0),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Unknown,
                modifiers: Modifiers::NONE,
            });
            bench.window.run();
        }
    }

    #[test]
    #[ignore = "ne contrôle rien : à lancer avec --ignored pour regarder les images"]
    fn ecrire_importer() {
        let folder = std::env::var_os("KYFTOPO_CAPTURES").map(PathBuf::from).unwrap();
        let _turn = crate::images::TURN.lock().unwrap_or_else(PoisonError::into_inner);
        std::fs::create_dir_all(&folder).unwrap();
        type Act = fn(&mut Bench);
        let scenes: [(&str, Act); 19] = [
            ("i1-choisir", begin),
            ("i2-lire", |bench| {
                // La première page est longue à lire : elle se voit pendant ce temps.
                let pages = [("Rez", 600, 2400), ("Étage 1", 1, 2), ("Légende", 0, 0)];
                let path = put(bench, "Agence nord.drawio", &pages);
                begin(bench);
                bench.plan(&[&path]);
                enter(bench);
                wait(&mut bench.window, 0.8);
                comes(bench, "Page 1 sur 3\u{a0}: Rez");
            }),
            ("i13-preparer", |bench| {
                report(bench, &[("Rez", 300, 2400), ("Étage 1", 1, 2)]);
                bench.window.get_by_label(EACH_LAST).click_accesskit();
                bench.window.run();
                bench.window.get_by_label(KEEP).focus();
                bench.window.step();
                enter(bench);
                jump(&mut bench.window, 0.6);
            }),
            ("i3-compte-rendu", |bench| report(bench, &THREE)),
            ("i4-compte-rendu-bas", |bench| {
                report(bench, &THREE);
                below(bench);
            }),
            ("i5-une-page", |bench| report(bench, &[("Rez", 4, 12)])),
            ("i6-liste-des-types", |bench| {
                report(bench, &[("Rez", 2, 3)]);
                below(bench);
                let nodes = bench.window.root().children_recursive();
                let mut nodes = nodes.filter(|node| {
                    let label = node.accesskit_node().label().unwrap_or_default();
                    label.contains(" devient\u{a0}: ")
                });
                nodes.next().unwrap().click();
            }),
            ("i6b-table", |bench| {
                report(bench, &[("Rez", 2, 3)]);
                below(bench);
            }),
            ("i11-voir-les-formes", |bench| {
                report(bench, &THREE);
                bench
                    .window
                    .get_by_label("Les voir sur le plan")
                    .click_accesskit();
                bench.window.run();
                bench.key(Modifiers::NONE, Key::ArrowRight);
            }),
            ("i12-voir-un-cable", |bench| {
                report(bench, &THREE);
                let line = "Voir\u{a0}: 5 câbles à flèche, repris sans la flèche";
                bench.window.get_by_label(line).click_accesskit();
                bench.window.run();
            }),
            ("i7-aucune-page", |bench| {
                report(bench, &THREE);
                for page in EACH {
                    bench.window.get_by_label(page).click_accesskit();
                    bench.window.run();
                }
            }),
            ("i8-refus", |bench| {
                let bad = bench.folder.at("Plan.xml");
                std::fs::write(&bad, b"<html/>").unwrap();
                begin(bench);
                bench.plan(&[&bad]);
                enter(bench);
                comes(bench, "Fermer");
            }),
            ("v1-compte-rendu-visio", |bench| {
                visio(bench, &visio_file::SIEGE);
                comes(bench, KEEP);
                below(bench);
            }),
            ("k1-compte-rendu-kyfrev", |bench| kyfrev(bench)),
            ("k2-compte-rendu-kyfrev-bas", |bench| {
                kyfrev(bench);
                below(bench);
            }),
            ("v2-macros", |bench| {
                let mut parts = visio_file::SIEGE.to_vec();
                parts.push(("visio/vbaProject.bin", b"rien"));
                visio(bench, &parts);
                comes(bench, "Fermer");
            }),
            ("v3-trop-ancien", |bench| {
                let path = bench.folder.at("Plan 2009.vsd");
                std::fs::write(&path, b"<VisioDocument/>").unwrap();
                bench.plan(&[&path]);
                bench.key(CONTROL, Key::O);
                comes(bench, "Fermer");
            }),
            ("i9-aucun-equipement", |bench| {
                let empty = put(bench, "Vide.drawio", &[("Légende", 0, 0)]);
                bench.plan(&[&empty]);
                bench.key(CONTROL, Key::O);
                comes(bench, "Fermer");
            }),
            ("i10-garde", |bench| {
                report(bench, &THREE);
                enter(bench);
            }),
        ];
        let wanted = std::env::var("KYFTOPO_SCENE").unwrap_or_default();
        for (name, act) in scenes.into_iter().filter(|(name, _)| name.contains(&wanted)) {
            for (tone, theme, high) in [
                ("clair", Theme::Light, false),
                ("fonce", Theme::Dark, false),
                ("contraste", Theme::Dark, true),
            ] {
                for size in [[470.0, 540.0], [900.0, 700.0], [1280.0, 800.0], [3440.0, 1440.0]] {
                    let mut bench = Bench::with(builder(theme, size, 1.0).wgpu(), Sample::Empty);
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
