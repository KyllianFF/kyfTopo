//! Les onglets et l'enregistrement, geste par geste.

use crate::faux_disque::FakeDress;
use crate::monde::{A, B, FOLDER, World, bytes, ms, s, small};
use crate::reprise::restarted;
use kyf_app::display::Level;
use kyf_app::files::{Leaving, Lock, State, Trouble, Unopened, Work};
use kyf_app::model::{Area, CableShape, Document, Extent, Note, NoteKind, Position};
use kyf_app::settings::NewLook;
use kyf_app::tabs::{Choice, Event, Notice, Question, Save};
use kyf_app::{Command, file_texts, samples};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Un fichier « a » ouvert.
fn opened() -> World {
    let mut world = World::new();
    world.disk.put(A, &bytes(small(1)));
    world.open(A);
    world
}

fn clock() -> file_texts::Clock<'static> {
    file_texts::Clock {
        now: file_texts::Moment::default(),
        local: &|_| file_texts::Moment::default(),
    }
}

#[test]
fn un_schema_neuf_non_modifie_n_ecrit_rien() {
    let mut world = World::new();
    let first = world.tabs.add(world.now);
    world.pass(s(60));
    assert_eq!(world.state(), State::NoFile);
    // « + » y ramène.
    assert_eq!(world.tabs.add(world.now), first);
    world.tabs.close(first, world.now);
    world.pass(s(5));
    assert!(world.tabs.all().is_empty() && !world.tabs.can_reopen());
    assert!(world.sent.is_empty() && world.disk.names().is_empty());
}

/// Le réglage vaut pour les schémas vides, à partir du suivant. Un schéma touché, un fichier et un modèle gardent ce qu'ils montrent.
#[test]
fn un_schema_neuf_suit_le_reglage() {
    let look = |world: &World| {
        let document = world.document();
        (document.cabling().shape, Level::of(document.labels()))
    };
    let mut world = World::new();
    let first = world.tabs.add(world.now);
    assert_eq!(look(&world), (CableShape::Straight, Some(Level::All)));
    world.tabs.set_look(NewLook {
        shape: CableShape::Curved,
        level: Level::Names,
    });
    assert_eq!(look(&world), (CableShape::Straight, Some(Level::All)));
    // Personne n'y avait touché : le neuf prend sa place et son nom, et rien ne s'écrit.
    let name = world.tabs.shown().unwrap().name();
    let second = world.tabs.add(world.now);
    assert_ne!(first, second);
    assert_eq!(look(&world), (CableShape::Curved, Some(Level::Names)));
    assert_eq!(
        (world.tabs.all().len(), world.tabs.shown().unwrap().name()),
        (1, name)
    );
    assert!(world.tabs.shown().unwrap().is_blank());
    assert_eq!(world.tabs.add(world.now), second);
    world.pass(s(60));
    assert!(world.sent.is_empty() && !world.tabs.can_reopen());

    world.tabs.add_from(samples::siege().unwrap(), world.now);
    assert_eq!(world.document(), samples::siege().unwrap());
}

/// Choisir « Non précisé » à la place d'un mot plus récent ne change pas ce que l'on sait du réseau, mais bien le fichier : il s'enregistre,
/// et « Annuler » rend le mot.
#[test]
fn oublier_un_mot_plus_recent_s_enregistre() {
    let details = include_bytes!("../../../../testdata/format/format-1-details.kyftopo");
    let mut world = World::new();
    world.disk.put(A, details);
    world.open(A);
    world.pass(s(60));
    let has_word = |world: &World| {
        let opened = kyf_app::files::open(&world.disk.content(A).unwrap()).unwrap();
        opened
            .session
            .has_newer_negotiation(&kyf_app::model::ObjectId::new("p2"))
    };
    assert!(has_word(&world));
    let bundle = kyf_app::model::ObjectId::new("p2");
    let command = Command::SetLacp { bundle, lacp: None };
    world.tabs.session_mut().unwrap().play(&command).unwrap();
    world.pass(s(60));
    assert_eq!(world.state(), State::Saved);
    assert!(!has_word(&world));
    world.undo();
    world.pass(s(60));
    assert_eq!(world.state(), State::Saved);
    assert!(has_word(&world));
}

#[test]
fn regarder_n_ecrit_rien() {
    let mut world = opened();
    world.sent.clear();
    let session = world.tabs.session_mut().unwrap();
    session.pan_by(50.0, 20.0);
    session.zoom_step(true);
    session.select_all();
    world.pass(s(5));
    assert_eq!(world.state(), State::Saved);
    assert!(world.sent.iter().all(|(_, job)| *job == "check"));
}

#[test]
fn une_modification_part_apres_deux_secondes_et_enregistre_se_dit_ensuite() {
    let mut world = opened();
    world.pass(s(1));
    let start = world.now;
    world.edit(20.0);
    let edited = world.document();
    world.pass(ms(1_999));
    assert_eq!((world.state(), world.count("save")), (State::Modified, 0));
    world.pass(ms(1));
    assert_eq!((world.state(), world.count("save")), (State::Writing, 1));
    world.pass(ms(100));
    assert_eq!(world.state(), State::Saved);
    assert_eq!(world.read(A).unwrap(), edited);
    assert!(!world.tabs.shown().unwrap().session().is_changed());
    assert!(world.sent.contains(&(start + s(2), "draft")));
    // La copie de reprise s'en va, et l'état d'ouverture est dans les versions.
    assert_eq!(world.local("reprise").len(), 0);
    assert_eq!(world.local("versions").len(), 1);
}

#[test]
fn tout_annuler_avant_l_ecriture_n_ecrit_rien_et_apres_ecrit_une_fois() {
    let mut world = opened();
    let before = world.document();
    world.edit(20.0);
    world.pass(s(1));
    world.undo();
    world.pass(s(20));
    assert_eq!((world.count("save"), world.count("draft")), (0, 0));
    world.edit(20.0);
    world.pass(s(5));
    world.undo();
    world.pass(s(20));
    assert_eq!(world.count("save"), 2);
    assert_eq!(world.read(A).unwrap(), before);
    assert_eq!(world.state(), State::Saved);
}

/// Annulé après la copie de reprise seule : elle s'en va, contre une vraie relecture du fichier.
#[test]
fn tout_annuler_retire_la_copie_apres_relecture() {
    let mut world = opened();
    world.weather.borrow_mut().files = Some(112);
    world.edit(20.0);
    world.pass(s(3));
    assert_eq!(world.state(), State::Trouble(Trouble::Full));
    assert_eq!(world.local("reprise").len(), 1);
    world.undo();
    world.pass(s(40));
    assert_eq!(world.state(), State::Saved);
    assert_eq!(world.count("confirm"), 1);
    assert_eq!(world.local("reprise").len(), 0);
}

#[test]
fn un_glissement_en_cours_n_est_jamais_ecrit() {
    let mut world = opened();
    let session = world.tabs.session_mut().unwrap();
    let id = session.document().devices()[0].id.clone();
    assert!(session.start_drag(vec![id]).unwrap());
    session.drag_to(kyf_scene::Point::new(200.0, 0.0)).unwrap();
    world.pass(s(30));
    assert_eq!((world.count("save"), world.count("draft")), (0, 0));
    world.tabs.session_mut().unwrap().end_drag().unwrap();
    world.pass(s(3));
    assert_eq!(world.count("save"), 1);
    assert_eq!(world.read(A).unwrap(), world.document());
}

#[test]
fn le_meme_fichier_par_deux_chemins_n_a_qu_un_onglet() {
    let mut world = opened();
    let first = world.shown();
    world.disk.link("/lien", FOLDER);
    world.disk.put(B, &bytes(small(2)));
    world.open(B);
    assert_eq!(world.open("/lien/a.kyftopo"), first);
    assert_eq!(world.tabs.all().len(), 2);
    assert_eq!(world.said(), [Notice::AlreadyOpen("a".into())]);
}

#[test]
fn enregistrer_sous_ne_prend_pas_le_fichier_d_un_autre_onglet() {
    let mut world = opened();
    let before = world.disk.content(A);
    world.disk.put(B, &bytes(small(2)));
    let b = world.open(B);
    world.edit(20.0);
    world.tabs.save_as(b, Path::new(A), world.now);
    world.pass(s(5));
    assert_eq!(world.said(), [Notice::TakenBy("a".into())]);
    assert_eq!(world.disk.content(A), before);
    // Son propre fichier suit toujours.
    assert_eq!(world.read(B).unwrap(), world.document());
    assert_eq!(world.state(), State::Saved);
}

#[test]
fn un_nom_sans_extension_la_recoit_et_la_question_est_posee() {
    let mut world = World::new();
    world.disk.put("/schemas/plan.kyftopo", b"autre chose");
    let work = world.tabs.add_from(small(3), world.now);
    world.edit(20.0);
    assert_eq!(world.tabs.save(work, world.now), Save::Where);
    assert_eq!(
        world.tabs.suggested(work),
        (None, "Nouveau schéma.kyftopo".into())
    );
    world.tabs.save_as(work, Path::new("/schemas/plan"), world.now);
    world.pass(s(1));
    let path = PathBuf::from("/schemas/plan.kyftopo");
    assert_eq!(
        world.tabs.question(world.now),
        Some(Question::Replace(work, path))
    );
    assert_eq!(
        world.disk.content("/schemas/plan.kyftopo").unwrap(),
        b"autre chose"
    );
    world.tabs.replace(world.now);
    world.pass(s(5));
    assert_eq!(
        (world.state(), world.tabs.question(world.now)),
        (State::Saved, None)
    );
    assert_eq!(world.tabs.shown().unwrap().name(), "plan");
    assert_eq!(world.read("/schemas/plan.kyftopo").unwrap(), world.document());
    // L'ancien contenu est dans les versions.
    let kept = world.local("versions");
    assert!(
        kept.iter()
            .any(|path| world.disk.content(path).unwrap() == b"autre chose")
    );
}

#[test]
fn ctrl_s_repond_toujours() {
    let mut world = opened();
    let work = world.shown();
    assert_eq!(world.tabs.save(work, world.now), Save::Underway);
    world.pass(ms(100));
    assert_eq!(world.said(), [Notice::Saved("a".into())]);
    world.edit(20.0);
    world.tabs.save(work, world.now);
    world.pass(ms(100));
    assert_eq!(world.state(), State::Saved);
    assert_eq!(world.said(), [Notice::Saved("a".into())]);
}

#[test]
fn la_lecture_seule_ne_change_rien_et_sa_copie_se_modifie() {
    let mut world = World::new();
    world.disk.put(A, &bytes(small(1)));
    let dress = FakeDress {
        read_only: true,
        ..FakeDress::default()
    };
    world.disk.set_dress(A, dress);
    let work = world.open(A);
    assert_eq!(world.state(), State::ReadOnly(Lock::Attribute));
    let session = world.tabs.session_mut().unwrap();
    let objects = vec![session.document().devices()[0].id.clone()];
    let by = Position { x: 20.0, y: 0.0 };
    assert!(session.play(&Command::Move { objects, by }).is_err());
    assert_eq!(world.tabs.save(work, world.now), Save::ReadOnly);
    world.tabs.save_as(work, Path::new(B), world.now);
    world.pass(ms(200));
    assert_eq!((world.state(), world.disk.dress(A)), (State::Saved, dress));
    world.edit(20.0);
    world.pass(s(3));
    assert_eq!(world.read(B).unwrap(), world.document());
    assert_eq!(world.read(A).unwrap(), small(1));
}

#[test]
fn rouvrir_rend_le_meme_schema_au_meme_rang() {
    let mut world = opened();
    let a = world.shown();
    world.edit(20.0);
    let edited = world.document();
    world.disk.put(B, &bytes(small(2)));
    let b = world.open(B);
    world.tabs.close(a, world.now);
    world.pass(s(1));
    assert_eq!(world.tabs.all().len(), 1);
    assert_eq!(world.read(A).unwrap(), edited);
    world.tabs.reopen(world.now);
    world.pass(s(1));
    assert_eq!(
        (world.shown(), world.tabs.rank(a), world.tabs.rank(b)),
        (a, Some(0), Some(1))
    );
    assert_eq!((world.document(), world.state()), (edited, State::Saved));
    world.undo();
    world.pass(s(3));
    assert_eq!(world.read(A).unwrap(), small(1));
}

/// Fermé, un fichier peut se rouvrir autrement ; l'onglet fermé lui laisse alors la place.
#[test]
fn rouvrir_un_fichier_deja_revenu_montre_son_onglet() {
    let mut world = opened();
    let first = world.shown();
    world.tabs.close(first, world.now);
    world.pass(ms(100));
    let second = world.open(A);
    assert_ne!(first, second);
    world.tabs.reopen(world.now);
    world.pass(ms(100));
    assert_eq!((world.shown(), world.tabs.all().len()), (second, 1));
    assert_eq!(world.said(), [Notice::AlreadyOpen("a".into())]);
}

/// Fermé avec un travail que son fichier n'a pas, puis rouvert alors que ce fichier a déjà un autre onglet. Le disque met une seconde à
/// le dire. Rend l'onglet rouvert, l'autre, et ce travail.
fn taken_meanwhile() -> (World, Work, Work, Document) {
    let mut world = opened();
    let first = world.shown();
    world.weather.borrow_mut().files = Some(112);
    world.edit(20.0);
    let mine = world.document();
    world.pass(s(3));
    world.tabs.close(first, world.now);
    world.pass(s(5));
    world.weather.borrow_mut().files = None;
    let second = world.open(A);
    assert_eq!(world.document(), small(1));
    world.pass(s(1));
    world.said();
    world.slow(s(1), ms(5));
    world.tabs.reopen(world.now);
    world.pass(ms(100));
    assert_eq!((world.shown(), world.document()), (first, mine.clone()));
    (world, first, second, mine)
}

/// L'onglet a laissé « a » à un autre.
fn lost(is_open: bool, is_kept: bool) -> Notice {
    Notice::LostFile {
        name: "a".into(),
        away: None,
        is_open,
        is_kept,
    }
}

/// Fermé avec un travail que son fichier n'a pas, puis rouvert alors que ce fichier a déjà un autre onglet. Ctrl+S, avant même que le
/// disque réponde, n'écrit rien dans ce fichier : l'onglet rouvert le perd, le dit, et garde son travail dans son brouillon.
#[test]
fn rouvrir_un_travail_dont_le_fichier_est_repris_le_laisse_sans_fichier() {
    for saves in [false, true] {
        let (mut world, first, second, mine) = taken_meanwhile();
        let before = world.disk.content(A);
        // Le disque n'a pas répondu : les deux onglets montrent encore ce fichier.
        let path = |world: &World, work| world.tabs.get(work).unwrap().keeping().path().map(Path::to_owned);
        assert_eq!(path(&world, first), Some(A.into()));
        assert_eq!(world.tabs.get(first).unwrap().name(), "a");
        if saves {
            assert_eq!(world.tabs.save(first, world.now), Save::Underway);
        }
        world.pass(s(60));
        assert_eq!(world.said(), [lost(true, true)], "{saves}");
        assert_eq!(world.tabs.get(first).unwrap().name(), "a (reprise)");
        assert_eq!(world.tabs.get(second).unwrap().name(), "a");
        assert_eq!(world.tabs.suggested(first), (None, "a (reprise).kyftopo".into()));
        assert_eq!((world.shown(), world.state()), (first, State::NoFile));
        assert_eq!((world.document(), world.tabs.all().len()), (mine.clone(), 2));
        let drafts = world.local("reprise");
        assert!(
            drafts.iter().any(|path| world.read(path).as_ref() == Some(&mine)),
            "{saves}"
        );
        assert_eq!(
            (path(&world, second), world.disk.content(A)),
            (Some(A.into()), before.clone())
        );
        // Ensuite, Ctrl+S demande où. Ce fichier-là reste à l'autre onglet ; un autre nom convient.
        assert_eq!(world.tabs.save(first, world.now), Save::Where);
        world.tabs.save_as(first, Path::new(A), world.now);
        world.pass(s(5));
        assert_eq!(world.said(), [Notice::TakenBy("a".into())]);
        assert_eq!(world.disk.content(A), before);
        world.tabs.save_as(first, Path::new(B), world.now);
        world.pass(s(5));
        assert_eq!((world.state(), world.read(B)), (State::Saved, Some(mine)));
    }
}

/// « Son brouillon est gardé » ne se dit que s'il a tout ce travail : ni quand le disque de ce poste est plein, ni avant qu'il s'écrive.
#[test]
fn un_onglet_qui_perd_son_fichier_ne_promet_son_brouillon_que_s_il_est_ecrit() {
    for full in [None, Some(112)] {
        let (mut world, first, _, mine) = taken_meanwhile();
        world.weather.borrow_mut().local = full;
        world.edit(20.0);
        world.tabs.activate(false, world.now);
        world.pass(ms(950));
        let is_kept = full.is_none();
        assert_eq!(world.said(), [lost(true, is_kept)], "{full:?}");
        assert_ne!(world.document(), mine);
        assert_eq!(world.state() == State::Unkept, !is_kept);
        world.weather.borrow_mut().local = None;
        world.pass(s(60));
        assert_eq!((world.shown(), world.state()), (first, State::NoFile));
    }
    // Une modification attend encore, son brouillon est en route, ou elle est annulée et le brouillon a l'état d'avant.
    let acts: [fn(&mut World); 3] = [
        |world| world.edit(20.0),
        |world| {
            world.slow(s(1), s(5));
            world.edit(20.0);
            world.tabs.activate(false, world.now);
        },
        World::undo,
    ];
    for (rank, act) in acts.into_iter().enumerate() {
        let (mut world, ..) = taken_meanwhile();
        world.pass(ms(800));
        act(&mut world);
        world.pass(ms(150));
        assert_eq!(world.said(), [lost(true, false)], "{rank}");
        let now = world.document();
        world.pass(s(20));
        let drafts = world.local("reprise");
        assert!(
            drafts.iter().any(|path| world.read(path).as_ref() == Some(&now)),
            "{rank}"
        );
    }
}

/// « A (reprise) » peut être pris : le suivant a un numéro. Le brouillon et le lancement suivant gardent ce nom.
#[test]
fn un_onglet_qui_perd_son_fichier_garde_son_nouveau_nom_apres_un_arret() {
    for is_taken in [false, true] {
        let (mut world, first, _, mine) = taken_meanwhile();
        let mut wanted = "a (reprise)";
        if is_taken {
            let other = "/partage/a (reprise).kyftopo";
            world.disk.put(other, &bytes(small(2)));
            world.mute(A, true);
            world.open(other);
            world.pass(s(2));
            world.tabs.show(first, world.now);
            world.mute(A, false);
            wanted = "a (reprise) 2";
        }
        world.pass(s(2));
        assert_eq!(world.tabs.get(first).unwrap().name(), wanted);
        let world = restarted(world);
        let all: Vec<_> = world.tabs.all().iter().map(kyf_app::tabs::Tab::name).collect();
        assert_eq!((all, world.document()), (vec![wanted.to_owned()], mine));
        assert_eq!(world.state(), State::NoFile);
    }
}

/// Pendant l'attente, l'un des deux se ferme, ou l'on regarde l'autre : la phrase reste vraie, ou ne se dit pas.
#[test]
fn un_onglet_qui_perd_son_fichier_le_dit_selon_ce_que_l_on_regarde() {
    // « Ce travail-ci » parlerait de l'autre.
    let (mut world, first, second, _) = taken_meanwhile();
    world.tabs.show(second, world.now);
    world.pass(s(3));
    let away = Notice::LostFile {
        name: "a".into(),
        away: Some("a (reprise)".into()),
        is_open: true,
        is_kept: true,
    };
    assert_eq!((world.said(), world.shown()), (vec![away], second));
    assert_eq!(world.tabs.get(first).unwrap().name(), "a (reprise)");
    // L'autre s'est fermé.
    let (mut world, first, second, _) = taken_meanwhile();
    world.tabs.close(second, world.now);
    world.pass(s(3));
    assert_eq!((world.said(), world.shown()), (vec![lost(false, true)], first));
    // Lui-même s'est fermé sans attendre le disque plus longtemps : « Rouvrir » reste à l'écran.
    let (mut world, first, _, mine) = taken_meanwhile();
    world.mute(A, true);
    world.tabs.close(first, world.now);
    world.pass(s(10));
    world.mute(A, false);
    world.pass(s(3));
    assert!(world.tabs.get(first).is_none());
    let said = world.said();
    let lost = |one: &Notice| matches!(one, Notice::LostFile { .. });
    assert!(!said.iter().any(lost), "{said:?}");
    world.tabs.reopen(world.now);
    world.pass(s(5));
    assert_eq!((world.shown(), world.document()), (first, mine));
    assert_eq!(world.tabs.get(first).unwrap().name(), "a (reprise)");
}

#[test]
fn ouvrir_prend_la_place_d_un_schema_vide_intact() {
    let mut world = World::new();
    world.disk.put(A, &bytes(small(1)));
    world.tabs.add(world.now);
    world.open(A);
    assert_eq!(world.tabs.all().len(), 1);
    // Touché, il reste.
    let blank = world.tabs.add_from(small(1), world.now);
    world.edit(20.0);
    world.disk.put(B, &bytes(small(2)));
    world.open(B);
    assert!(world.tabs.get(blank).is_some());
    let names: Vec<String> = world.tabs.all().iter().map(kyf_app::tabs::Tab::name).collect();
    assert_eq!(names, ["a", "Nouveau schéma", "b"]);
}

/// Un modèle choisi depuis un schéma vide en prend la place, et le nom.
#[test]
fn un_modele_prend_la_place_et_le_nom_du_schema_vide() {
    let mut world = World::new();
    let blank = world.tabs.add(world.now);
    let work = world.tabs.add_from(small(3), world.now);
    world.pass(s(1));
    let names = |world: &World| -> Vec<String> {
        let names = world.tabs.all().iter().map(kyf_app::tabs::Tab::name);
        names.collect()
    };
    assert_eq!(names(&world), ["Nouveau schéma"]);
    assert_eq!((world.shown(), world.document()), (work, small(3)));
    assert!(world.tabs.get(blank).is_none());
    // Celui-ci n'est pas vide : le suivant s'ajoute.
    world.tabs.add_from(small(1), world.now);
    assert_eq!(names(&world), ["Nouveau schéma", "Nouveau schéma 2"]);
}

#[test]
fn les_refus_d_un_meme_geste_se_disent_ensemble() {
    let mut world = World::new();
    world.disk.put(A, &bytes(small(1)));
    world
        .disk
        .put("/schemas/b.vsdx", b"PK\x03\x04 visio/document.xml");
    world.disk.put("/schemas/c.kyftopo", b"abc");
    let paths = ["b.vsdx", "a.kyftopo", "c.kyftopo", "rien.kyftopo"];
    world.tabs.open(paths.map(|name| Path::new(FOLDER).join(name)));
    world.pass(s(5));
    assert_eq!((world.tabs.all().len(), world.tabs.is_opening()), (1, 0));
    let events = std::mem::take(&mut world.events);
    let refused = events.into_iter().find_map(|event| match event {
        Event::NotOpened(refused, 4) => Some(refused),
        _ => None,
    });
    let why: Vec<Unopened> = refused.unwrap().into_iter().map(|(_, one)| one.why).collect();
    assert!(matches!(
        why[..],
        [Unopened::Foreign(_), Unopened::Format(_), Unopened::Storage(_)]
    ));
}

/// Un fichier abîmé rend la dernière version gardée ici.
#[test]
fn un_fichier_abime_propose_sa_version_gardee() {
    let mut world = opened();
    world.edit(20.0);
    world.pass(s(3));
    let work = world.shown();
    world.tabs.close(work, world.now);
    world.pass(ms(100));
    let mut broken = world.disk.content(A).unwrap();
    broken.truncate(broken.len() / 2);
    world.disk.put(A, &broken);
    world.tabs.open([PathBuf::from(A)]);
    world.pass(ms(100));
    let events = std::mem::take(&mut world.events);
    let refused = events.into_iter().find_map(|event| match event {
        Event::NotOpened(mut refused, 1) => refused.pop(),
        _ => None,
    });
    let (path, refused) = refused.unwrap();
    let said = file_texts::refusal(&path, &refused, clock());
    assert!(said.spare.is_some());
    let spare = refused.spare.unwrap();
    assert_eq!(spare.session.document(), &small(1));
    world.tabs.open_spare(&path, spare, world.now);
    world.pass(ms(100));
    assert_eq!(world.state(), State::NoFile);
    assert_eq!(world.local("reprise").len(), 1);
    assert_eq!(world.disk.content(A).unwrap(), broken);
}

#[test]
fn change_ailleurs_sans_changement_ici_se_relit() {
    let mut world = opened();
    world.edit(20.0);
    world.pass(s(3));
    // Le même contenu, réécrit : rien à dire.
    let same = world.disk.content(A).unwrap();
    assert!(world.disk.other_writes(A, &same));
    world.pass(s(11));
    assert!(world.said().is_empty());
    assert!(world.disk.other_writes(A, &bytes(small(7))));
    world.pass(s(11));
    assert_eq!(world.document(), small(7));
    assert_eq!(world.said(), [Notice::Reloaded("a".into())]);
    assert_eq!(
        (world.state(), world.tabs.question(world.now)),
        (State::Saved, None)
    );
    assert!(!world.tabs.shown().unwrap().session().can_undo());
    // Et la suite s'enregistre par-dessus celle-là.
    world.edit(20.0);
    world.pass(s(3));
    assert_eq!(world.read(A).unwrap(), world.document());
}

/// Un conflit : modifié des deux côtés.
fn conflict() -> (World, Vec<u8>) {
    let mut world = opened();
    world.edit(20.0);
    let theirs = bytes(small(7));
    assert!(world.disk.other_writes(A, &theirs));
    world.pass(s(3));
    let question = Question::Conflict(world.shown());
    assert_eq!(world.tabs.question(world.now), Some(question));
    assert_eq!(world.state(), State::Trouble(Trouble::Changed(false)));
    (world, theirs)
}

#[test]
fn les_trois_choix_d_un_conflit_gardent_les_deux_contenus() {
    for choice in [Choice::Beside, Choice::Mine, Choice::Theirs] {
        let (mut world, theirs) = conflict();
        let mine = world.document();
        world.tabs.choose(world.shown(), choice, world.now);
        world.pass(s(3));
        assert_eq!(world.state(), State::Saved, "{choice:?}");
        let everywhere: Vec<Vec<u8>> = world
            .under("/")
            .iter()
            .map(|path| world.disk.content(path).unwrap())
            .collect();
        assert!(everywhere.contains(&theirs), "{choice:?}");
        let is_mine = |bytes: &Vec<u8>| {
            kyf_app::files::open(bytes).is_ok_and(|opened| *opened.session.document() == mine)
        };
        assert!(everywhere.iter().any(is_mine), "{choice:?}");
        assert_eq!(world.local("reprise").len(), 0, "{choice:?}");
        match choice {
            Choice::Beside => {
                assert_eq!(world.disk.content(A).unwrap(), theirs);
                assert_eq!(world.tabs.shown().unwrap().name(), "a (2)");
            }
            Choice::Mine => assert_eq!(world.read(A).unwrap(), mine),
            _ => assert_eq!(world.document(), small(7)),
        }
    }
}

#[test]
fn a_cote_prend_le_premier_nom_libre() {
    let (mut world, _) = conflict();
    world.disk.put("/schemas/a (2).kyftopo", b"pris");
    world.tabs.choose(world.shown(), Choice::Beside, world.now);
    world.pass(s(1));
    assert_eq!(world.tabs.shown().unwrap().name(), "a (3)");
    assert_eq!(world.disk.content("/schemas/a (2).kyftopo").unwrap(), b"pris");
}

#[test]
fn un_conflit_remis_n_ecrit_plus_le_fichier_mais_la_copie_suit() {
    let (mut world, theirs) = conflict();
    world.tabs.choose(world.shown(), Choice::Later, world.now);
    world.sent.clear();
    for _ in 0..5 {
        world.edit(20.0);
        world.pass(s(20));
        assert_eq!(world.tabs.question(world.now), None);
    }
    assert_eq!((world.count("save"), world.count("draft")), (0, 5));
    assert_eq!(world.disk.content(A).unwrap(), theirs);
    let banner = file_texts::banner(world.tabs.shown().unwrap(), world.now, clock()).unwrap();
    assert!(banner.text.ends_with("votre travail est dans un brouillon."));
    world.tabs.choose(world.shown(), Choice::Again, world.now);
    assert!(matches!(
        world.tabs.question(world.now),
        Some(Question::Conflict(_))
    ));
}

/// Tout annuler pendant la question : il n'y a plus rien à garder ici, donc plus rien à choisir.
#[test]
fn tout_annuler_pendant_un_conflit_relit_le_fichier() {
    let (mut world, _) = conflict();
    world.undo();
    world.pass(s(1));
    assert_eq!((world.state(), world.document()), (State::Saved, small(7)));
    assert_eq!(world.tabs.question(world.now), None);
    assert_eq!(world.said(), [Notice::Reloaded("a".into())]);
}

/// La nouvelle version arrive pendant que l'on modifie : ni l'une ni l'autre ne se perd.
#[test]
fn modifier_pendant_la_relecture_fait_un_conflit() {
    let mut world = opened();
    world.slow(s(1), ms(20));
    assert!(world.disk.other_writes(A, &bytes(small(7))));
    while world.count("theirs") == 0 {
        world.pass(ms(500));
    }
    world.edit(20.0);
    let mine = world.document();
    world.pass(s(5));
    assert_eq!(world.document(), mine);
    assert_eq!(world.state(), State::Trouble(Trouble::Changed(false)));
    assert_eq!(world.read(A).unwrap(), small(7));
}

#[test]
fn un_fichier_absent_un_instant_ne_dit_rien_et_absent_longtemps_n_est_pas_recree() {
    let mut world = opened();
    let content = world.disk.content(A).unwrap();
    world.disk.other_removes(A);
    world.pass(s(30));
    assert_eq!(world.state(), State::Trouble(Trouble::Missing));
    assert!(world.disk.content(A).is_none());
    // Plus aucun fichier ne l'a : même sans changement, sa copie de reprise existe.
    assert_eq!(world.local("reprise").len(), 1);
    world.edit(20.0);
    world.pass(s(30));
    assert!(world.disk.content(A).is_none());
    // Il revient : comparé, puis l'enregistrement reprend.
    world.disk.put(A, &content);
    world.pass(s(35));
    assert_eq!(world.state(), State::Saved);
    assert_eq!(world.read(A).unwrap(), world.document());
}

#[test]
fn un_fichier_tenu_ou_un_dossier_absent_s_ecrit_au_retour() {
    let mut world = opened();
    world.disk.hold(A, true);
    world.edit(20.0);
    world.pass(s(5));
    assert_eq!(world.state(), State::Trouble(Trouble::Held(false)));
    world.pass(s(35));
    assert_eq!(world.state(), State::Trouble(Trouble::Held(true)));
    world.disk.hold(A, false);
    world.pass(s(3));
    assert_eq!(world.state(), State::Saved);

    world.weather.borrow_mut().away = true;
    world.edit(20.0);
    world.pass(s(5));
    assert_eq!(world.state(), State::Trouble(Trouble::Unreachable));
    let banner = file_texts::banner(world.tabs.shown().unwrap(), world.now, clock()).unwrap();
    assert!(banner.text.contains("dans un brouillon"));
    world.weather.borrow_mut().away = false;
    world.pass(s(3));
    assert_eq!(world.state(), State::Saved);
    assert_eq!(world.read(A).unwrap(), world.document());
}

/// Rien ne s'écrit nulle part : c'est dit, et la fermeture demande.
#[test]
fn ni_fichier_ni_copie_se_dit_et_retient_la_fermeture() {
    let mut world = opened();
    *world.weather.borrow_mut() = crate::monde::Weather {
        away: false,
        files: Some(112),
        local: Some(112),
    };
    world.edit(20.0);
    world.pass(s(5));
    assert_eq!(world.state(), State::Unkept);
    let tab = world.tabs.shown().unwrap();
    let banner = file_texts::banner(tab, world.now, clock()).unwrap();
    assert_eq!(banner.title, "Votre travail n'est gardé nulle part.");
    assert!(!banner.text.contains("brouillon"));
    let work = world.shown();
    world.tabs.quit(world.now);
    world.pass(s(5));
    assert_eq!(world.tabs.question(world.now), Some(Question::Leave(work)));
    assert!(!world.tabs.is_ready_to_quit(world.now));
    world.tabs.stay(world.now);
    assert_eq!(world.tabs.question(world.now), None);
    // La place revient : tout s'écrit.
    *world.weather.borrow_mut() = crate::monde::Weather::default();
    world.pass(s(40));
    assert_eq!(world.state(), State::Saved);
}

/// Fermer un onglet ne pose pas de question si son travail est dans un brouillon ; mais il dit que le fichier ne l'a pas, et pourquoi.
#[test]
fn fermer_un_travail_que_le_fichier_n_a_pas_le_dit() {
    let conflict = "« a » n'est pas enregistré. Le fichier a changé ailleurs. Son brouillon est gardé.";
    let full = "« a » n'est pas enregistré. Le disque est plein. Son brouillon est gardé.";
    for (case, text) in [("conflit", conflict), ("plein", full), ("plein ensuite", full)] {
        let mut world = opened();
        let work = world.shown();
        if case == "conflit" {
            world.disk.put(A, &bytes(small(7)));
        } else {
            world.weather.borrow_mut().files = Some(112);
        }
        world.edit(20.0);
        let mine = world.document();
        if case == "plein ensuite" {
            // Le disque répond quand l'onglet est déjà fermé.
            world.slow(s(4), ms(20));
        }
        world.pass(s(3));
        if case == "conflit" {
            assert_eq!(world.tabs.question(world.now), Some(Question::Conflict(work)));
            world.tabs.choose(work, Choice::Later, world.now);
        }
        world.said();
        world.tabs.close(work, world.now);
        world.pass(s(20));
        assert!(world.tabs.all().is_empty(), "{case}");
        let said = world.said();
        assert_eq!(said.len(), 1, "{case} : {said:?}");
        let phrase = file_texts::notice(&said[0]);
        let shown = phrase.name.unwrap() + &phrase.text;
        assert_eq!(shown.replace('\u{a0}', " "), text, "{case}");
        assert_eq!(phrase.button, Some(file_texts::Button::Reopen));
        // Le bouton rend ce travail, et le refermer le redit.
        world.tabs.reopen(world.now);
        world.pass(s(1));
        assert_eq!((world.shown(), world.document()), (work, mine));
        world.tabs.close(work, world.now);
        world.pass(s(20));
        assert_eq!(world.said().len(), 1, "{case}");
    }
}

/// « Fermer sans garder » ne jette rien tant que toute la fermeture n'est pas acceptée : « Rester », ensuite, rend tout.
#[test]
fn rester_rend_ce_qu_on_allait_fermer_sans_garder() {
    for quit in [true, false] {
        let mut world = opened();
        world.disk.put(B, &bytes(small(2)));
        world.edit(20.0);
        let mut works = vec![(world.shown(), world.document())];
        // Rien ne s'écrit plus, ni là ni sur ce poste.
        (world.weather.borrow_mut().files, world.weather.borrow_mut().local) = (Some(112), Some(112));
        world.open(B);
        world.edit(20.0);
        works.push((world.shown(), world.document()));
        world.pass(s(5));
        let leave = |world: &mut World| {
            if quit {
                world.tabs.quit(world.now);
            } else {
                for (work, _) in &works {
                    world.tabs.close(*work, world.now);
                }
            }
            world.pass(s(5));
        };
        let ask = |rank: usize| Some(Question::Leave(works[rank].0));
        leave(&mut world);
        assert_eq!(world.tabs.question(world.now), ask(0));
        assert!(!world.tabs.close_anyway(works[0].0, world.now));
        world.pass(s(1));
        assert_eq!(world.tabs.question(world.now), ask(1));
        world.tabs.stay(world.now);
        world.pass(s(1));
        assert_eq!(world.tabs.question(world.now), None);
        for (work, mine) in &works {
            let tab = world.tabs.get(*work).expect("ce travail est perdu");
            assert_eq!(tab.session().document(), mine);
            assert!(tab.session().is_changed() && tab.session().can_undo());
            assert_eq!(tab.state(world.now), State::Unkept);
        }
        // La question revient pour les deux. Tout accepter ferme tout.
        leave(&mut world);
        assert_eq!(world.tabs.question(world.now), ask(0));
        world.tabs.close_anyway(works[0].0, world.now);
        assert_eq!(world.tabs.question(world.now), ask(1));
        assert_eq!(world.tabs.close_anyway(works[1].0, world.now), quit);
        assert_eq!(world.tabs.question(world.now), None);
        world.pass(s(1));
        assert_eq!(world.tabs.is_ready_to_quit(world.now), quit);
        assert!(quit || (world.tabs.all().is_empty() && !world.tabs.can_reopen()));
    }
}

/// « Fermer sans garder », puis l'utilisateur redemande ce schéma pendant qu'un autre retient la fermeture : il ne part plus sans un
/// nouveau oui.
#[test]
fn un_schema_redemande_ne_part_plus_sans_garder() {
    for how in ["onglets", "kyfTopo", "rouvert"] {
        let far = "/partage/loin.kyftopo";
        let mut world = opened();
        world.disk.put(far, &bytes(small(3)));
        // Un premier enregistrement : l'état d'ouverture est dans les versions.
        world.edit(20.0);
        world.pass(s(5));
        world.edit(20.0);
        let (work, mine) = (world.shown(), world.document());
        (world.weather.borrow_mut().files, world.weather.borrow_mut().local) = (Some(112), Some(112));
        world.pass(s(5));
        let other = world.open(far);
        world.mute(far, true);
        world.edit(20.0);
        world.pass(s(2));
        if how == "kyfTopo" {
            world.tabs.quit(world.now);
        } else {
            world.tabs.close(work, world.now);
            world.tabs.close(other, world.now);
        }
        world.pass(s(5));
        world.tabs.close_anyway(work, world.now);
        world.pass(s(1));
        assert_eq!(
            world.tabs.question(world.now),
            Some(Question::Leave(other)),
            "{how}"
        );
        if how == "rouvert" {
            // La place revient : il s'enregistre, donc se ferme, et l'utilisateur le rouvre.
            world.weather.borrow_mut().files = None;
            world.pass(s(60));
            assert!(world.tabs.get(work).is_none());
            world.tabs.reopen(world.now);
        } else {
            world.tabs.open([PathBuf::from(A)]);
        }
        world.pass(s(1));
        assert_eq!(world.shown(), work, "{how}");
        let is_leaving = world.tabs.close_anyway(other, world.now);
        world.pass(s(2));
        assert!(!is_leaving, "{how}");
        let tab = world.tabs.get(work).expect("il est parti sans un oui");
        assert_eq!(tab.session().document(), &mine);
        if how == "kyfTopo" {
            assert_eq!(world.tabs.question(world.now), Some(Question::Leave(work)));
        } else {
            // Le refermer repose la question, ou l'enregistre.
            world.edit(20.0);
            world.weather.borrow_mut().files = Some(112);
            world.tabs.close(work, world.now);
            world.pass(s(5));
            assert_eq!(
                world.tabs.question(world.now),
                Some(Question::Leave(work)),
                "{how}"
            );
        }
    }
}

#[test]
fn quitter_avec_trois_schemas_modifies_ne_demande_rien() {
    let mut world = opened();
    world.edit(20.0);
    let a = world.document();
    world.disk.put(B, &bytes(small(2)));
    world.open(B);
    world.edit(20.0);
    let b = world.document();
    world.tabs.add_from(small(3), world.now);
    world.edit(20.0);
    let loose = world.document();
    world.tabs.quit(world.now);
    world.pass(s(1));
    assert!(world.tabs.is_ready_to_quit(world.now));
    assert_eq!(world.tabs.question(world.now), None);
    assert_eq!((world.read(A).unwrap(), world.read(B).unwrap()), (a, b));
    let left = world.local("reprise");
    assert_eq!(left.len(), 1);
    assert_eq!(world.read(&left[0]).unwrap(), loose);
}

/// Un disque très lent : après deux secondes, la copie de reprise suffit.
#[test]
fn un_fichier_lent_ne_retient_la_fermeture_que_deux_secondes() {
    let mut world = opened();
    world.slow(s(60), ms(20));
    world.edit(20.0);
    world.tabs.quit(world.now);
    world.pass(ms(1_900));
    let leaving = world.tabs.shown().unwrap().keeping().leaving(world.now);
    assert_eq!(leaving, Leaving::Wait);
    world.pass(ms(200));
    assert!(world.tabs.is_ready_to_quit(world.now));
}

#[test]
fn une_ecriture_lente_prend_ensuite_la_modification_faite_entre_temps() {
    let mut world = opened();
    world.slow(s(5), ms(20));
    world.pass(s(6));
    world.edit(20.0);
    while world.state() != State::Writing || world.count("save") == 0 {
        world.pass(ms(500));
    }
    world.edit(20.0);
    world.pass(s(30));
    assert_eq!((world.count("save"), world.state()), (2, State::Saved));
    assert_eq!(world.read(A).unwrap(), world.document());
}

/// Soixante secondes de modifications sans arrêt : jamais plus de dix secondes sans copie.
#[test]
fn modifier_sans_arret_ne_laisse_jamais_plus_de_dix_secondes() {
    let mut world = opened();
    let mut edits: Vec<(Duration, f64)> = Vec::new();
    let place = |document: &kyf_app::model::Document| document.devices()[0].position.x;
    for _ in 0..120 {
        world.edit(20.0);
        edits.push((world.now, place(&world.document())));
        world.pass(ms(500));
        let kept = world.local("reprise").first().and_then(|path| world.read(path));
        let kept = kept
            .or_else(|| world.read(A))
            .map(|document| place(&document))
            .unwrap();
        let file = place(&world.read(A).unwrap());
        let kept = kept.max(file);
        let waiting = edits.iter().find(|(_, at)| *at > kept);
        assert!(waiting.is_none_or(|(time, _)| world.now - *time <= s(10)));
    }
}

/// Le plan peut arriver après coup et choisir d'autres routes, sans que le document change : la version reste figée.
#[test]
fn un_meme_etat_part_toujours_avec_les_memes_octets() {
    let mut session = kyf_app::session::Session::new(samples::siege().unwrap());
    let objects = vec![session.document().devices()[0].id.clone()];
    let by = Position { x: 400.0, y: 300.0 };
    session.play(&Command::Move { objects, by }).unwrap().unwrap();
    let before = session.saving();
    let first = before.bytes(None).unwrap();
    // Encore, et depuis un autre fil.
    assert_eq!(before.bytes(None).unwrap(), first);
    let other = before.clone();
    let there = std::thread::spawn(move || other.bytes(None).unwrap());
    assert_eq!(there.join().unwrap(), first);
    // Le même fichier, ouvert deux fois.
    let reopened = || {
        kyf_app::files::open(&first)
            .unwrap()
            .session
            .saving()
            .bytes(None)
            .unwrap()
    };
    assert_eq!(reopened(), reopened());
    // Le plan de cet état arrive : la même version, mais ses routes à elle.
    let plan = session.draft().unwrap().compute();
    assert!(session.receive(plan));
    let after = session.saving();
    assert!(after.version() == before.version());
    assert_eq!(before.bytes(None).unwrap(), first, "le figé ne bouge pas");
}

/// Un fichier que Windows chiffre : sa copie de reprise l'est aussi, et une copie ailleurs également.
#[test]
fn un_fichier_chiffre_a_une_reprise_chiffree() {
    let mut world = World::new();
    world.disk.put(A, &bytes(small(1)));
    let dress = FakeDress {
        encrypted: true,
        ..FakeDress::default()
    };
    world.disk.set_dress(A, dress);
    let work = world.open(A);
    world.weather.borrow_mut().files = Some(112);
    world.edit(20.0);
    world.pass(s(3));
    let copy = world.local("reprise").remove(0);
    assert!(world.disk.dress(&copy).encrypted);
    world.weather.borrow_mut().files = None;
    world.tabs.save_as(work, Path::new(B), world.now);
    world.pass(s(1));
    assert!(world.said().is_empty() && world.disk.dress(B).encrypted);
    assert_eq!(world.state(), State::Saved);
}

/// Un fichier qui a `network` ou un champ inconnu le dit une fois à l'ouverture, et s'ouvre comme un autre. Zones, notes et images n'en
/// sont pas ; ni un fichier en lecture seule, dont le bandeau dit déjà pourquoi.
#[test]
fn des_reglages_que_l_on_ne_montre_pas_se_disent_une_fois() {
    let network = include_bytes!("../../../../testdata/format/format-1-reseau-a-venir.kyftopo");
    let mut world = World::new();
    world.disk.put(A, network);
    world.open(A);
    assert_eq!(world.said(), [Notice::Unshown]);
    assert_eq!(
        kyf_app::file_texts::notice(&Notice::Unshown).text,
        "Ce fichier contient des réglages que cette version ne montre pas. Ils sont gardés. Une copie d'équipement ne les reprend pas."
    );
    world.edit(20.0);
    world.pass(s(60));
    assert_eq!(world.state(), State::Saved);
    assert!(!world.said().contains(&Notice::Unshown));

    // Un fichier qui n'a que des zones et des notes ne dit rien.
    let (here, id) = (Position::default(), kyf_app::model::ObjectId::new);
    let area = Area::new(
        id("zone"),
        here,
        Extent {
            width: 90.0,
            height: 60.0,
        },
    );
    let note = Note::new(id("note"), NoteKind::Info, "À revoir", here);
    let document = samples::siege().unwrap().with_areas(vec![area]).unwrap();
    let document = document.with_notes(vec![note]).unwrap();
    // Et le bandeau d'un fichier en lecture seule dit déjà qu'il y a plus.
    for content in [bytes(document), crate::ailleurs::newer(network)] {
        let mut world = World::new();
        world.disk.put(A, &content);
        world.open(A);
        assert_eq!(world.said(), []);
    }
    // Une relation ne met plus en lecture seule : ce que son tunnel a de plus se dit comme le reste.
    let tunnel = include_bytes!("../../../../testdata/format/format-1-tunnel-a-venir.kyftopo");
    let mut world = World::new();
    world.disk.put(A, tunnel);
    world.open(A);
    assert_eq!(world.said(), [Notice::Unshown]);
}
