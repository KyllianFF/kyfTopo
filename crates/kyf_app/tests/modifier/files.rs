//! Du schéma ouvert au fichier, et retour : on retrouve ce qu'on a laissé.

use crate::Dice;
use crate::session::{drawings, picture, settle};
use kyf_app::files::{self, Access, NotYet};
use kyf_app::samples;
use kyf_app::session::{Refused, Session};
use kyf_edit::{Command, LinkSetting};
use kyf_model::{CableShape, Medium, ObjectId, Position};
use kyf_scene::{Item, Point, Scene, Shape, View};
use std::collections::HashMap;
use std::time::Instant;

const WITNESS: &[u8] = include_bytes!("../../../../testdata/format/format-1.kyftopo");
const PAGES: &[u8] = include_bytes!("../../../../testdata/format/format-1-pages.kyftopo");
const WORDS: &[u8] = include_bytes!("../../../../testdata/format/mots-inconnus.kyftopo");
const NEWER: &[u8] = include_bytes!("../../../../testdata/format/plus-recent.kyftopo");

fn save(session: &Session) -> Vec<u8> {
    session.saving().bytes(None).unwrap()
}

/// Rouvre un fichier, à la même vue.
fn reopen(bytes: &[u8]) -> Session {
    let mut session = files::open(bytes).unwrap().session;
    session.resize(1200.0, 800.0);
    session.set_view(View {
        zoom: 0.6,
        origin: Point::default(),
    });
    session
}

/// Les traits de chaque câble.
fn cables(scene: &Scene) -> HashMap<&str, Vec<&Item>> {
    let mut all: HashMap<&str, Vec<&Item>> = HashMap::new();
    for item in &scene.items {
        if matches!(item.shape, Shape::Path { .. }) {
            all.entry(&item.object).or_default().push(item);
        }
    }
    all
}

#[test]
fn un_schema_enregistre_se_rouvre_tel_quel() {
    let large = samples::generated(2_000).unwrap();
    for document in drawings().into_iter().chain([large]) {
        let session = Session::new(document);
        let bytes = save(&session);
        assert!(bytes == save(&session));
        let again = files::open(&bytes).unwrap();
        assert!(again.recovery.is_none());
        let again = again.session;
        assert_eq!(again.document(), session.document());
        assert!(
            picture(&again) == picture(&session),
            "{}",
            session.document().title()
        );
        assert_eq!(again.shortcuts(), session.shortcuts());
        assert!(!again.is_changed() && !again.can_undo() && again.draft().is_none());
        assert!(save(&again) == bytes);
    }
}

/// Après cent déplacements, les tracés et les étiquettes sont ceux qu'on a laissés.
#[test]
fn un_schema_travaille_se_rouvre_avec_les_memes_traces() {
    let mut dice = Dice(0x5a7e);
    let large = samples::generated(2_000).unwrap();
    for document in drawings().into_iter().chain([large]) {
        let mut session = Session::new(document);
        let devices: Vec<_> = session
            .document()
            .devices()
            .iter()
            .map(|device| device.id.clone())
            .collect();
        for step in 0..100 {
            let objects = vec![devices[dice.roll(devices.len())].clone()];
            let mut one = || (dice.roll(21) as f64 - 10.0) * 20.0;
            let by = Point::new(one(), one());
            if step % 2 == 0 {
                session.start_drag(objects).unwrap();
                session.drag_to(by).unwrap();
                session.end_drag().unwrap();
            } else {
                let by = Position { x: by.x, y: by.y };
                session.play(&Command::Move { objects, by }).unwrap();
            }
            settle(&mut session);
        }
        let again = files::open(&save(&session)).unwrap().session;
        assert!(
            picture(&again) == picture(&session),
            "{}",
            session.document().title()
        );
    }
}

#[test]
fn l_inconnu_survit_a_cent_commandes_puis_a_leur_annulation() {
    // GARDE : à refaire aussi sur `PAGES` quand un tel schéma se modifiera.
    let first = save(&reopen(WITNESS));
    let mut dice = Dice(0xf11e);
    for _ in 0..20 {
        let mut session = reopen(WITNESS);
        let mut done = 0;
        while done < 100 {
            let command = dice.command(session.document());
            done += 1;
            session.play(&command).unwrap();
            if dice.roll(4) == 0 {
                settle(&mut session);
            }
            if dice.roll(3) == 0 {
                session.undo().unwrap();
            }
            // À tout moment, plan attendu ou non, le schéma s'enregistre, et ce qui reste garde son inconnu.
            let again = reopen(&save(&session));
            assert_eq!(again.document(), session.document());
        }
        while session.undo().unwrap() {}
        assert!(save(&session) == first);
        settle(&mut session);
        assert!(picture(&session) == picture(&reopen(WITNESS)));
    }
}

#[test]
fn pendant_un_deplacement_c_est_le_schema_d_avant_qui_s_enregistre() {
    let mut session = Session::new(samples::siege().unwrap());
    let before = save(&session);
    let objects = vec![session.document().devices()[0].id.clone()];
    session.start_drag(objects).unwrap();
    session.drag_to(Point::new(200.0, 40.0)).unwrap();
    assert!(save(&session) == before);
    session.end_drag().unwrap();
    // Lâché : la dernière image s'enregistre, sans attendre le plan.
    let saving = session.saving();
    assert_eq!(saving.version(), session.version());
    let bytes = std::thread::spawn(move || saving.bytes(None).unwrap())
        .join()
        .unwrap();
    settle(&mut session);
    let again = files::open(&bytes).unwrap().session;
    assert_eq!(cables(again.scene()), cables(session.scene()));
}

#[test]
fn un_schema_plus_recent_ne_change_pas() {
    let mut session = reopen(NEWER);
    assert!(matches!(session.access(), Access::Newer(_)));
    let (before, scene) = (session.document().clone(), session.scene().clone());
    session.select_all();
    let objects = session.selection().to_vec();
    let by = Position { x: 20.0, y: 0.0 };
    let commands = [
        Command::Attach {
            kind: "pc".to_owned(),
            at: by,
            from: session.document().devices()[0].id.clone(),
        },
        Command::Delete { objects: vec![] },
        Command::Delete {
            objects: objects.clone(),
        },
        Command::Move {
            objects: objects.clone(),
            by,
        },
    ];
    for command in commands {
        assert_eq!(session.play(&command), Err(Refused::ReadOnly));
    }
    assert_eq!(session.delete_selection(), Err(Refused::ReadOnly));
    assert_eq!(session.start_drag(objects), Err(Refused::ReadOnly));
    assert_eq!(Refused::ReadOnly.code(), "APP-001");
    assert!(!session.undo().unwrap() && !session.redo().unwrap());
    assert_eq!((session.document(), session.scene()), (&before, &scene));
    assert!(session.draft().is_none() && session.live().is_none() && !session.is_changed());
    assert_eq!(session.saving().bytes(None).unwrap_err().code(), "FMT-016");
    assert_eq!(reopen(WITNESS).access(), &Access::Write);
}

/// GARDE : seule la première page se montre, et rien ne se modifie.
#[test]
fn un_schema_de_plusieurs_pages_se_regarde_seulement() {
    let mut session = reopen(PAGES);
    assert_eq!(session.access(), &Access::NotYet(NotYet::Pages));
    let shown = session.document().clone();
    let names: Vec<&str> = shown.devices().iter().map(|device| &*device.name).collect();
    assert_eq!(names, ["COEUR", "ETAGE", "ACCUEIL"]);
    assert!(shown.pages().is_empty());
    // Chacun à sa place sur cette page, et les seuls câbles qui s'y dessinent.
    assert_eq!(shown.devices()[1].position, Position { x: 200.0, y: 120.0 });
    assert_eq!(shown.links().len(), 4);

    session.select_all();
    let objects = session.selection().to_vec();
    let by = Position { x: 20.0, y: 0.0 };
    let commands = [
        Command::Delete {
            objects: objects.clone(),
        },
        Command::Move {
            objects: objects.clone(),
            by,
        },
        Command::Rename {
            device: objects[0].clone(),
            name: "Autre".to_owned(),
        },
    ];
    for command in commands {
        assert_eq!(session.play(&command), Err(Refused::ReadOnly));
    }
    assert_eq!(session.start_drag(objects), Err(Refused::ReadOnly));
    assert!(!session.undo().unwrap() && !session.is_changed());
    assert_eq!(*session.document(), shown);
    assert_eq!(session.saving().bytes(None).unwrap_err().code(), "FMT-016");
}

#[test]
fn la_note_de_reprise_ne_reste_pas_dans_le_schema() {
    let session = Session::new(samples::siege().unwrap());
    let copy = session.saving().bytes(Some(b"{}")).unwrap();
    let opened = files::open(&copy).unwrap();
    assert_eq!(opened.recovery.as_deref(), Some(&b"{}"[..]));
    assert!(save(&opened.session) == save(&session));
}

/// À lancer en version finale, avec `--ignored --nocapture`.
#[test]
#[ignore = "une mesure"]
fn mesurer_un_grand_schema() {
    for count in [500, 2_000] {
        let session = Session::new(samples::generated(count).unwrap());
        let start = Instant::now();
        let saving = session.saving();
        let asked = start.elapsed();
        let start = Instant::now();
        let bytes = saving.bytes(None).unwrap();
        let written = start.elapsed();
        let start = Instant::now();
        kyf_format::read(&bytes).unwrap();
        let read = start.elapsed();
        let start = Instant::now();
        files::open(&bytes).unwrap();
        let opened = start.elapsed();
        println!(
            "{count} : {} octets, demande {asked:?}, écrit {written:?}, lu {read:?}, ouvert {opened:?}",
            bytes.len()
        );
    }
}

/// Un mot que cette version ne connaît pas ne revient pas après un choix de l'utilisateur, sauf par « Annuler ».
#[test]
fn un_mot_inconnu_ne_survit_pas_a_un_choix() {
    // Le mot « laser » est aussi celui d'un autre câble.
    let words = |session: &Session| {
        let kept = format!("{:?}", kyf_format::read(&save(session)).unwrap().kept);
        ["laser", "spiral", "huge"].map(|word| kept.matches(word).count())
    };
    let link = vec![ObjectId::new("l")];
    let set = |session: &mut Session, setting: LinkSetting, waits: bool| {
        let objects = link.clone();
        assert!(
            session
                .play(&Command::SetLink { objects, setting })
                .unwrap()
                .is_some()
        );
        if waits {
            settle(session);
        }
    };
    let first = save(&reopen(WORDS));
    for waits in [false, true] {
        let mut session = reopen(WORDS);
        assert_eq!(words(&session), [2, 1, 1]);
        let earlier = session.saving();
        set(&mut session, LinkSetting::Medium(Medium::SingleModeFiber), waits);
        assert_eq!(words(&session), [1, 1, 1]);
        // Le cuivre est la valeur par défaut, celle qu'un mot inconnu montre.
        set(&mut session, LinkSetting::Medium(Medium::Copper), waits);
        assert_eq!(words(&session), [1, 1, 1]);
        set(&mut session, LinkSetting::Shape(CableShape::Angled), waits);
        assert_eq!(words(&session), [1, 0, 1]);
        let last = save(&session);
        let mut seen = Vec::new();
        while session.undo().unwrap() {
            seen.push(words(&session));
            if waits {
                settle(&mut session);
            }
        }
        assert_eq!(seen, [[1, 1, 1], [1, 1, 1], [2, 1, 1]]);
        assert!(save(&session) == first);
        while session.redo().unwrap() {}
        assert!(save(&session) == last);
        // Un enregistrement déjà demandé ne change pas.
        assert!(earlier.bytes(None).unwrap() == first);
    }
}

#[test]
fn les_mots_inconnus_reviennent_tous_en_annulant_tout() {
    let first = save(&reopen(WORDS));
    let mut dice = Dice(0x3075);
    for _ in 0..30 {
        let mut session = reopen(WORDS);
        for _ in 0..60 {
            let objects = dice.objects(session.document());
            let settings = [
                LinkSetting::Medium(Medium::Copper),
                LinkSetting::Medium(Medium::Wan),
                LinkSetting::Shape(CableShape::Angled),
                LinkSetting::Shape(CableShape::Straight),
            ];
            let command = match dice.roll(3) {
                0 => dice.command(session.document()),
                _ => Command::SetLink {
                    objects,
                    setting: settings[dice.roll(4)],
                },
            };
            session.play(&command).unwrap();
            match dice.roll(6) {
                0 => _ = session.undo().unwrap(),
                1 => _ = session.redo().unwrap(),
                2 => settle(&mut session),
                _ => {}
            }
        }
        while session.undo().unwrap() {}
        assert!(save(&session) == first);
    }
}
