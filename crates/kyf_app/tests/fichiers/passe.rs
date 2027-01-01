//! Les versions précédentes : les regarder, y revenir, en ouvrir une à côté.

use crate::ailleurs::secret;
use crate::faux_disque::Breakdown;
use crate::monde::{A, B, World, bytes, ms, s, small};
use kyf_app::Command;
use kyf_app::files::{Failure, RecentId, Reply, ShelfReply, State, VersionId, open};
use kyf_app::model::Position;
use kyf_app::session::Session;
use kyf_app::tabs::{Choice, Event, KeptWork, Notice, Question, Save};
use kyf_storage::{Cause, Disk, Reason};
use std::path::Path;
use std::time::Duration;

/// Un fichier avec des mots et des champs que cette version ne connaît pas.
const WORDS: &[u8] = include_bytes!("../../../../testdata/format/mots-inconnus.kyftopo");
const NEWER: &[u8] = include_bytes!("../../../../testdata/format/plus-recent.kyftopo");

fn minutes(count: u64) -> Duration {
    Duration::from_secs(count * 60)
}

/// Le fichier est ouvert, changé et enregistré ; son panneau est ouvert, avec l'état d'ouverture.
fn start(content: &[u8]) -> World {
    let mut world = World::new();
    world.disk.put(A, content);
    world.open(A);
    world.edit(20.0);
    world.pass(s(10));
    world.tabs.show_history(world.shown(), world.now);
    world.pass(ms(100));
    world
}

fn lines(world: &World) -> Vec<(VersionId, Option<Reason>, Option<usize>)> {
    let history = world.tabs.history().unwrap();
    assert!(history.is_known());
    history
        .lines()
        .iter()
        .map(|line| (line.id, line.reason, line.devices))
        .collect()
}

fn reasons(world: &World) -> Vec<Reason> {
    lines(world)
        .into_iter()
        .map(|(_, reason, _)| reason.unwrap())
        .collect()
}

/// Choisit cette ligne et attend.
fn look(world: &mut World, rank: usize) {
    let id = lines(world)[rank].0;
    world.tabs.look_at(Some(id), world.now);
    world.pass(ms(100));
    assert!(!world.tabs.history().unwrap().is_opening());
}

fn session(world: &World) -> &Session {
    world.tabs.shown().unwrap().session()
}

fn saved(world: &World) -> Vec<u8> {
    session(world).saving().bytes(None).unwrap()
}

fn step(session: &Session) -> Command {
    let objects = vec![session.document().devices()[0].id.clone()];
    let by = Position { x: 20.0, y: 0.0 };
    Command::Move { objects, by }
}

/// Le réglage garde plus de versions ; les effacer laisse la dernière, le dit, et le panneau ouvert suit. Le fichier n'est pas touché.
#[test]
fn les_versions_se_pesent_et_s_effacent_sur_demande() {
    let mut world = start(&bytes(small(1)));
    assert_eq!(world.tabs.kept_versions(), 50);
    world.tabs.set_kept_versions(200);
    assert_eq!(world.tabs.kept_versions(), 200);
    for rank in 0..3_u8 {
        world.pass(minutes(11));
        world.edit(20.0 + f64::from(rank));
        world.pass(s(10));
    }
    let before = lines(&world);
    assert!(before.len() > 2, "{before:?}");
    world.pass(minutes(2));
    assert!(world.tabs.weight().is_none());
    world.tabs.weigh_versions();
    world.pass(ms(100));
    let weight = world.tabs.weight().unwrap();
    assert_eq!(weight.spare, before.len() - 1);
    assert!(weight.bytes > 0);
    assert_eq!(lines(&world), before, "peser n'efface rien");
    world.said();

    let file = world.disk.content(A).unwrap();
    world.tabs.thin_versions();
    world.pass(ms(100));
    let gone = before.len() - 1;
    let said = world.said();
    assert!(
        matches!(&*said, [Notice::Thinned(erased)] if (erased.gone, erased.left) == (gone, 0)),
        "{said:?}"
    );
    assert_eq!(lines(&world), before[..1]);
    assert_eq!(world.tabs.weight().unwrap().spare, 0);
    assert_eq!(world.disk.content(A).unwrap(), file);
}

/// Critère 50, avec un fichier ordinaire, puis avec un titre et de l'inconnu que l'état présent n'a plus.
#[test]
fn revenir_puis_annuler_rend_l_etat_d_avant_a_l_octet() {
    for content in [bytes(small(1)), WORDS.to_vec()] {
        let mut world = start(&content);
        // Un autre programme y met un tout autre schéma : autre titre, autres objets, autre inconnu.
        let other = if content == WORDS {
            bytes(small(3))
        } else {
            WORDS.to_vec()
        };
        assert!(world.disk.other_writes(A, &other));
        world.tabs.activate(false, world.now);
        world.tabs.activate(true, world.now);
        world.pass(s(5));
        world.edit(40.0);
        world.pass(s(10));
        let before = saved(&world);
        let oldest = lines(&world).len() - 1;
        look(&mut world, oldest);
        let past = saved(&world);
        assert_eq!(
            world.document(),
            open(&content).unwrap().session.document().clone()
        );
        assert!(world.tabs.can_go_back());
        world.tabs.go_back(world.now);
        world.pass(s(10));
        assert!(world.tabs.history().is_none() && !world.tabs.shown().unwrap().is_past());
        assert!(saved(&world) == past, "ce n'est pas la version");
        // Il est dans le fichier, et l'état d'avant est dans les versions.
        assert_eq!(world.state(), State::Saved);
        assert_eq!(
            world.read(A).unwrap(),
            open(&content).unwrap().session.document().clone()
        );
        let all = world.local("versions");
        assert!(
            all.iter()
                .any(|path| path.contains("going-back") && world.disk.content(path).unwrap() == before)
        );
        world.undo();
        world.pass(s(10));
        assert!(saved(&world) == before, "l'état d'avant n'est pas revenu");
        assert!(world.disk.content(A).unwrap() == before);
        assert!(world.tabs.session_mut().unwrap().redo().unwrap());
        world.pass(s(10));
        assert!(world.disk.content(A).unwrap() == past);
        // Et les pas d'avant s'annulent toujours.
        world.undo();
        world.undo();
    }
}

#[test]
fn regarder_ne_change_et_n_enregistre_rien() {
    let mut world = start(&bytes(small(1)));
    let (work, before, file) = (world.shown(), world.document(), world.disk.content(A).unwrap());
    let view = session(&world).view();
    let count = session(&world).document().devices().len();
    assert_eq!(
        lines(&world)
            .iter()
            .map(|line| (line.1, line.2))
            .collect::<Vec<_>>(),
        [(Some(Reason::Opened), Some(count))]
    );
    look(&mut world, 0);
    assert_eq!(world.document(), small(1));
    assert!(world.tabs.shown().unwrap().is_past());
    let refused = world.tabs.session_mut().unwrap();
    let command = step(refused);
    assert!(refused.play(&command).is_err() && !refused.undo().unwrap());
    assert_eq!(world.tabs.save(work, world.now), Save::Past);
    world.tabs.save_as(work, Path::new(B), world.now);
    world.tabs.session_mut().unwrap().zoom_reset();
    world.tabs.session_mut().unwrap().pan_by(300.0, 0.0);
    let versions = world.local("versions");
    world.pass(minutes(30));
    assert_eq!(world.disk.content(A).unwrap(), file);
    assert_eq!(world.disk.content(B), None);
    assert_eq!(world.local("versions"), versions);
    // « Maintenant » : comme on l'avait laissé, avec sa vue.
    world.tabs.look_at(None, world.now);
    assert_eq!((world.document(), session(&world).view()), (before.clone(), view));
    world.edit(20.0);
    // Un changement pas encore enregistré ne se perd pas en regardant ailleurs.
    let edited = world.document();
    look(&mut world, 0);
    world.pass(s(10));
    assert_eq!(world.read(A).unwrap(), edited);
    world.tabs.hide_history(world.now);
    assert_eq!(world.document(), edited);
}

/// L'état présent ne peut pas être gardé : on ne revient pas, et on le dit.
#[test]
fn sans_garder_l_etat_present_rien_ne_change() {
    let mut world = start(&bytes(small(1)));
    let before = world.document();
    look(&mut world, 0);
    world.said();
    world.weather.borrow_mut().local = Some(112);
    world.tabs.go_back(world.now);
    world.pass(s(1));
    let said = world.said();
    assert!(
        matches!(&said[..], [Notice::NotGoneBack(_, Failure::Storage(error))] if error.cause == Cause::Full)
    );
    assert!(world.tabs.shown().unwrap().is_past() && !world.tabs.history().unwrap().is_going_back());
    world.tabs.look_at(None, world.now);
    assert_eq!(world.document(), before);
    // La place revient : cela marche.
    world.weather.borrow_mut().local = None;
    look(&mut world, 0);
    world.tabs.go_back(world.now);
    world.pass(s(10));
    assert_eq!(world.read(A).unwrap(), small(1));
}

/// Le schéma est relu pendant que l'état d'avant se garde : c'est le nouveau qu'il faut garder.
#[test]
fn un_schema_relu_entre_temps_se_garde_aussi() {
    let mut world = start(&bytes(small(1)));
    let work = world.shown();
    let state = session(&world).version();
    look(&mut world, 0);
    world.tabs.go_back(world.now);
    // La demande part, mais sa réponse tarde.
    drop(world.tabs.tick(world.now));
    assert!(world.tabs.history().unwrap().is_going_back());
    let other = bytes(small(5));
    assert!(world.disk.other_writes(A, &other));
    world.tabs.activate(false, world.now);
    world.tabs.activate(true, world.now);
    world.pass(s(5));
    let kept = Reply::Shelf(ShelfReply::Kept(work, Reason::GoingBack, state, Ok(())));
    world.tabs.receive(kept, world.now);
    assert!(world.tabs.shown().unwrap().is_past());
    world.pass(s(10));
    assert_eq!(world.document(), small(1));
    let all = world.local("versions");
    assert!(
        all.iter()
            .any(|path| path.contains("going-back") && world.disk.content(path).unwrap() == other)
    );
}

/// Un retour abandonné, puis un changement et un autre retour : la réponse du premier ne vaut pas pour le second.
#[test]
fn la_reponse_d_un_retour_abandonne_ne_compte_pas() {
    let mut world = start(&bytes(small(1)));
    let (work, first) = (world.shown(), session(&world).version());
    look(&mut world, 0);
    world.tabs.go_back(world.now);
    drop(world.tabs.tick(world.now));
    world.tabs.hide_history(world.now);
    world.edit(20.0);
    world.tabs.show_history(work, world.now);
    world.pass(s(1));
    look(&mut world, 0);
    world.tabs.go_back(world.now);
    drop(world.tabs.tick(world.now));
    let kept = Reply::Shelf(ShelfReply::Kept(work, Reason::GoingBack, first, Ok(())));
    world.tabs.receive(kept, world.now);
    assert!(world.tabs.history().unwrap().is_going_back() && world.tabs.shown().unwrap().is_past());
}

#[test]
fn une_version_perdue_se_dit() {
    let mut world = start(&bytes(small(1)));
    let before = world.document();
    let path = world.local("versions").remove(0);
    world.disk.put(&path, b"rien");
    world.said();
    let id = lines(&world)[0].0;
    world.tabs.look_at(Some(id), world.now);
    assert!(world.tabs.history().unwrap().is_opening());
    world.pass(ms(100));
    assert!(matches!(&world.said()[..], [Notice::VersionLost(_)]));
    assert!(world.tabs.history().unwrap().chosen().is_none() && !world.tabs.can_go_back());
    assert_eq!(world.document(), before);
}

#[test]
fn ouvrir_a_cote_laisse_le_schema_et_son_fichier() {
    let mut world = start(&bytes(small(1)));
    let (work, before, file) = (world.shown(), world.document(), world.disk.content(A).unwrap());
    assert_eq!(world.tabs.open_beside(world.now), None);
    look(&mut world, 0);
    let beside = world.tabs.open_beside(world.now).unwrap();
    world.pass(s(1));
    assert_eq!((world.shown(), world.document()), (beside, small(1)));
    assert!(world.tabs.shown().unwrap().keeping().path().is_none());
    // Il se modifie, et sa copie de reprise le garde.
    world.edit(60.0);
    world.pass(s(10));
    assert!(world.is_kept(&world.document()));
    assert_eq!(world.disk.content(A).unwrap(), file);
    world.tabs.show(work, world.now);
    assert_eq!(world.document(), before);
    assert!(world.tabs.history().unwrap().chosen().is_none());
}

/// Une version toutes les dix minutes de travail, aucune sans travail.
#[test]
fn dix_minutes_de_travail_font_une_version() {
    let mut world = World::new();
    world.disk.put(A, &bytes(small(1)));
    let work = world.open(A);
    world.tabs.show_history(work, world.now);
    world.pass(minutes(60));
    assert_eq!(lines(&world), []);
    // Un autre fichier en a une de trop : elle s'en va avec la première gardée.
    let other = "/local/versions/0123456789abcdef";
    world.disk.make_folder(Path::new(other)).unwrap();
    for taken in 1..=51 {
        let name = format!("{other}/{taken:012}-working-0123456789abcdef.kyftopo");
        world.disk.put(&name, b"une version");
    }
    // 35 minutes de travail : l'état d'ouverture, puis trois.
    for _ in 0..70 {
        world.edit(20.0);
        world.pass(s(30));
    }
    use Reason::{Opened, Working};
    assert_eq!(reasons(&world), [Working, Working, Working, Opened]);
    assert_eq!(world.under(other).len(), 50);
    // Le panneau ouvert les a vues venir, avec leur nombre d'équipements.
    assert!(lines(&world).iter().all(|line| line.2.is_some()));
    world.pass(minutes(600));
    assert_eq!(lines(&world).len(), 4);
}

/// Une version protégée ne finit pas en clair dans un fichier qui ne l'est plus.
#[test]
fn revenir_a_une_version_protegee_garde_la_protection() {
    let mut world = secret("/usb");
    world.edit(20.0);
    world.pass(s(10));
    // Le fichier perd sa protection, avec un autre contenu ; au lancement suivant, il s'ouvre comme un fichier ordinaire.
    world.disk.put(A, &bytes(small(4)));
    world.disk.set_dress(A, crate::faux_disque::FakeDress::default());
    let mut world = World::on(world.disk.clone());
    let work = world.open(A);
    world.tabs.show_history(work, world.now);
    world.pass(ms(100));
    let last = lines(&world).len() - 1;
    look(&mut world, last);
    world.tabs.go_back(world.now);
    world.pass(s(10));
    assert_eq!(world.document(), small(1));
    assert_eq!(world.read(A).unwrap(), small(4));
    assert!(matches!(
        world.tabs.question(world.now),
        Some(kyf_app::tabs::Question::Unprotected(..))
    ));
}

/// Des clics rapides, un onglet quitté, un onglet fermé : on ne reste jamais sur une version sans son panneau.
#[test]
fn seul_le_dernier_choix_se_montre() {
    let mut world = start(&bytes(small(1)));
    let work = world.shown();
    let now = world.document();
    look(&mut world, 0);
    world.tabs.go_back(world.now);
    world.pass(s(10));
    world.tabs.show_history(work, world.now);
    world.pass(ms(100));
    assert_eq!(lines(&world).len(), 2);
    let ids: Vec<VersionId> = lines(&world).iter().map(|line| line.0).collect();
    world.tabs.look_at(Some(ids[0]), world.now);
    world.tabs.look_at(Some(ids[1]), world.now);
    world.tabs.look_at(None, world.now);
    world.pass(ms(100));
    assert!(!world.tabs.shown().unwrap().is_past());
    world.tabs.look_at(Some(ids[1]), world.now);
    world.tabs.look_at(Some(ids[0]), world.now);
    world.pass(ms(100));
    assert_eq!(world.document(), now);
    // Un autre onglet n'a pas de panneau ; le sien l'attend.
    world.disk.put(B, &bytes(small(2)));
    let other = world.open(B);
    assert!(world.tabs.history().is_none() && !world.tabs.shown().unwrap().is_past());
    world.tabs.show(work, world.now);
    assert!(world.tabs.history().is_some() && world.tabs.shown().unwrap().is_past());
    // Le panneau d'un autre ferme celui-ci.
    world.tabs.show(other, world.now);
    world.tabs.show_history(other, world.now);
    assert!(!world.tabs.get(work).unwrap().is_past());
    world.tabs.show(work, world.now);
    world.tabs.show_history(work, world.now);
    world.pass(ms(100));
    look(&mut world, 0);
    world.tabs.close(work, world.now);
    world.pass(s(1));
    assert!(world.tabs.get(work).is_none() && world.tabs.history().is_none());
    world.tabs.reopen(world.now);
    world.pass(s(1));
    assert!(!world.tabs.get(work).unwrap().is_past());
}

/// « Enregistrer sous » change de fichier : le panneau montre les versions du nouveau.
#[test]
fn le_panneau_suit_le_fichier() {
    let mut world = start(&bytes(small(1)));
    let work = world.shown();
    assert_eq!(lines(&world).len(), 1);
    world.tabs.save_as(work, Path::new(B), world.now);
    world.pass(s(5));
    assert_eq!(lines(&world), []);
    // Un schéma sans fichier n'a pas de panneau.
    world.tabs.hide_history(world.now);
    let blank = world.tabs.add(world.now);
    assert!(!world.tabs.has_history(blank));
    world.tabs.show_history(blank, world.now);
    assert!(world.tabs.history().is_none());
}

/// Un fichier que l'on ne peut que regarder ne revient à rien, et une version plus récente que ce programme non plus.
#[test]
fn ce_qui_ne_se_modifie_pas_ne_revient_pas() {
    let mut world = start(&bytes(small(1)));
    let path = world.local("versions").remove(0);
    // La même place, le contenu d'un programme plus récent : son nom doit le dire.
    let print = kyf_storage::Fingerprint::of(NEWER).to_string();
    let name = format!("{}{}.kyftopo", &path[..path.len() - 24], &print[..16]);
    world.disk.put(&name, NEWER);
    world.disk.other_removes(&path);
    let work = world.shown();
    world.tabs.show_history(work, world.now);
    world.pass(ms(100));
    look(&mut world, 0);
    assert!(!world.tabs.can_go_back());
    world.tabs.go_back(world.now);
    world.pass(s(1));
    assert!(world.tabs.shown().unwrap().is_past());
    assert!(
        !world
            .events
            .iter()
            .any(|event| matches!(event, Event::NotOpened(..)))
    );
}

/// Le dossier des versions de ce fichier.
fn folder(path: &str) -> String {
    let print = kyf_storage::Fingerprint::of(path.to_lowercase().as_bytes()).to_string();
    format!("/local/versions/{}", &print[..16])
}

/// Combien de versions a ce fichier.
fn count(world: &World, path: &str) -> usize {
    let start = folder(path);
    let all = world.local("versions").into_iter();
    all.filter(|name| name.replace('\\', "/").starts_with(&start))
        .count()
}

/// L'horloge avançait : cinquante versions sont datées de plus tard. Ce que l'on quitte en revenant est gardé quand même, après le ménage.
#[test]
fn revenir_apres_une_horloge_qui_a_recule_garde_ce_que_l_on_quitte() {
    let mut world = start(&bytes(small(1)));
    let later = world.disk.now().as_secs() + 3_600;
    let content = bytes(small(7));
    let print = kyf_storage::Fingerprint::of(&content).to_string();
    for one in 0..50 {
        let name = format!(
            "{}/{:012}-working-{}.kyftopo",
            folder(A),
            later + one,
            &print[..16]
        );
        world.disk.put(&name, &content);
    }
    world.edit(60.0);
    world.pass(s(10));
    let before = world.document();
    world.tabs.show_history(world.shown(), world.now);
    world.pass(ms(100));
    look(&mut world, 0);
    world.tabs.go_back(world.now);
    world.pass(s(10));
    assert_eq!(world.document(), small(7));
    assert!(world.is_kept(&before), "l'état quitté est perdu");
}

/// « Un fichier porte ce nom : le remplacer ? », alors que l'on regarde une version. Oui ferme les versions, et remplace.
#[test]
fn remplacer_pendant_qu_on_regarde_remplace() {
    let mut world = start(&bytes(small(1)));
    let work = world.shown();
    let own = world.document();
    world.disk.put(B, &bytes(small(9)));
    world.slow(s(3), ms(20));
    // Sans l'extension : kyfTopo pose lui-même la question.
    world
        .tabs
        .save_as(work, Path::new(B.trim_end_matches(".kyftopo")), world.now);
    world.pass(ms(100));
    look(&mut world, 0);
    world.pass(s(5));
    assert!(matches!(
        world.tabs.question(world.now),
        Some(Question::Replace(..))
    ));
    assert!(world.tabs.shown().unwrap().is_past());
    world.tabs.replace(world.now);
    assert!(!world.tabs.shown().unwrap().is_past() && world.tabs.history().is_none());
    world.pass(s(20));
    assert_eq!((world.read(B).unwrap(), world.document()), (own.clone(), own));
    assert_eq!(world.tabs.question(world.now), None);
    assert!(world.is_kept(&small(9)));
}

/// Un conflit arrive pendant que l'on regarde. Chaque réponse porte sur le schéma, jamais sur la version, qui reste à l'écran.
#[test]
fn un_conflit_se_tranche_pendant_qu_on_regarde() {
    for choice in [Choice::Beside, Choice::Mine, Choice::Theirs] {
        let mut world = start(&bytes(small(1)));
        let work = world.shown();
        world.edit(20.0);
        let mine = world.document();
        assert!(world.disk.other_writes(A, &bytes(small(5))));
        look(&mut world, 0);
        world.pass(s(20));
        assert_eq!(world.tabs.question(world.now), Some(Question::Conflict(work)));
        world.tabs.choose(work, choice, world.now);
        world.pass(s(10));
        assert_eq!(world.tabs.question(world.now), None, "{choice:?}");
        assert_eq!(world.document(), small(1), "{choice:?}");
        // Le schéma, lui, est celui que l'on a choisi, dans son fichier.
        world.tabs.hide_history(world.now);
        let (shown, in_a) = match choice {
            Choice::Theirs => (small(5), small(5)),
            Choice::Mine => (mine.clone(), mine.clone()),
            _ => (mine.clone(), small(5)),
        };
        assert_eq!(world.document(), shown, "{choice:?}");
        assert_eq!(world.read(A).unwrap(), in_a, "{choice:?}");
        assert_eq!(world.state(), State::Saved);
        for kept in [&mine, &small(5)] {
            assert!(world.is_kept(kept), "{choice:?}");
        }
    }
}

/// Le schéma a changé de fichier pendant que l'on regardait : ce que l'on quitte se range avec son fichier d'aujourd'hui.
#[test]
fn l_etat_quitte_se_range_sous_le_fichier_d_aujourd_hui() {
    let mut world = start(&bytes(small(1)));
    let work = world.shown();
    world.edit(20.0);
    let mine = world.document();
    assert!(world.disk.other_writes(A, &bytes(small(5))));
    look(&mut world, 0);
    world.pass(s(20));
    world.tabs.choose(work, Choice::Beside, world.now);
    world.pass(s(10));
    let tab = world.tabs.get(work).unwrap();
    let now = tab.keeping().path().unwrap().to_string_lossy().into_owned();
    assert!(tab.is_past() && now != A);
    let before = (count(&world, A), count(&world, &now));
    world.tabs.go_back(world.now);
    world.pass(s(10));
    assert_eq!(world.document(), small(1));
    assert_eq!((count(&world, A), count(&world, &now)), (before.0, before.1 + 1));
    world.tabs.show_history(work, world.now);
    world.pass(ms(100));
    assert!(reasons(&world).contains(&Reason::GoingBack));
    let rank = reasons(&world).iter().position(|one| *one == Reason::GoingBack);
    look(&mut world, rank.unwrap());
    assert_eq!(world.document(), mine);
}

/// kyfTopo se ferme pendant que l'on regarde, et le travail n'est nulle part : la question vient, et « Rester » ne change rien.
#[test]
fn fermer_pendant_qu_on_regarde_garde_le_travail() {
    for goes_back in [false, true] {
        let mut world = start(&bytes(small(1)));
        world.edit(20.0);
        let edited = world.document();
        look(&mut world, 0);
        if goes_back {
            world.tabs.go_back(world.now);
        }
        world.tabs.quit(world.now);
        world.pass(s(5));
        assert!(world.tabs.is_ready_to_quit(world.now));
        assert!(world.is_kept(&edited), "{goes_back}");
    }
    // Ni le fichier ni ce poste n'écrivent.
    let mut world = start(&bytes(small(1)));
    let work = world.shown();
    world.weather.borrow_mut().files = Some(112);
    world.weather.borrow_mut().local = Some(112);
    world.edit(20.0);
    let edited = world.document();
    look(&mut world, 0);
    world.tabs.quit(world.now);
    world.pass(s(5));
    assert_eq!(world.tabs.question(world.now), Some(Question::Leave(work)));
    world.tabs.stay(world.now);
    world.pass(s(1));
    assert_eq!(
        (world.tabs.question(world.now), world.document()),
        (None, small(1))
    );
    world.weather.borrow_mut().files = None;
    world.weather.borrow_mut().local = None;
    world.tabs.retry(work, world.now);
    world.pass(s(5));
    assert_eq!((world.state(), world.read(A).unwrap()), (State::Saved, edited));
}

/// La copie ne serait pas protégée, et la question vient pendant que l'on regarde. Oui ferme les versions, et enregistre.
#[test]
fn enregistrer_en_clair_pendant_qu_on_regarde() {
    let mut world = secret("/usb");
    let work = world.shown();
    world.edit(20.0);
    world.pass(s(10));
    let own = world.document();
    world.tabs.show_history(work, world.now);
    world.pass(ms(100));
    world.slow(s(3), ms(20));
    world
        .tabs
        .save_as(work, Path::new("/usb/copie.kyftopo"), world.now);
    world.pass(ms(100));
    look(&mut world, 0);
    world.pass(s(5));
    assert!(matches!(
        world.tabs.question(world.now),
        Some(Question::Unprotected(..))
    ));
    world.tabs.accept_in_clear(world.now);
    assert!(!world.tabs.shown().unwrap().is_past() && world.tabs.history().is_none());
    world.pass(s(20));
    assert_eq!(world.read("/usb/copie.kyftopo").unwrap(), own);
}

/// Le fichier est déplacé hors de kyfTopo, puis retrouvé : ses versions le suivent, même pendant que l'on en regarde une, et se
/// joignent à celles de la nouvelle place.
#[test]
fn chercher_le_fichier_fait_suivre_ses_versions() {
    for (is_looking, is_taken) in [(false, false), (true, false), (false, true), (true, true)] {
        let mut world = World::new();
        if is_taken {
            world.disk.put(B, &bytes(small(8)));
            world.open(B);
            world.edit(20.0);
            world.pass(s(10));
            world.tabs.close(world.shown(), world.now);
            world.pass(s(1));
            world.disk.other_removes(B);
        }
        world.disk.put(A, &bytes(small(1)));
        let work = world.open(A);
        world.edit(20.0);
        world.pass(s(10));
        world.tabs.show_history(work, world.now);
        world.pass(ms(100));
        if is_looking {
            look(&mut world, 0);
        }
        let content = world.disk.content(A).unwrap();
        world.disk.other_removes(A);
        world.disk.put(B, &content);
        world.pass(s(20));
        world.tabs.find(work, B.into());
        world.pass(s(5));
        // Une place qui a déjà des versions n'en reçoit pas d'autres.
        let left = usize::from(is_taken);
        assert_eq!((count(&world, A), count(&world, B)), (left, 1), "{is_looking}");
        assert_eq!(lines(&world).len(), 1, "{is_looking}");
        assert_eq!(world.tabs.shown().unwrap().is_past(), is_looking);
        look(&mut world, 0);
        if is_taken {
            continue;
        }
        // Un tout autre schéma prend l'ancien nom : il n'a que les siennes.
        world.disk.put(A, &bytes(small(9)));
        let other = world.open(A);
        world.tabs.show_history(other, world.now);
        world.pass(ms(100));
        assert_eq!(lines(&world), []);
    }
}

/// Depuis l'accueil aussi. Si le déplacement échoue, tout reste à l'ancienne place, et le fichier s'ouvre quand même.
#[test]
fn chercher_le_fichier_d_une_ligne_fait_suivre_ses_versions() {
    for fails in [false, true] {
        let mut world = start(&bytes(small(1)));
        world.tabs.close(world.shown(), world.now);
        world.pass(s(1));
        world.tabs.seek_recents();
        world.pass(s(1));
        let content = world.disk.content(A).unwrap();
        world.disk.other_removes(A);
        world.disk.put(B, &content);
        world.weather.borrow_mut().local = fails.then_some(5);
        world.tabs.find_recent(RecentId::of(Path::new(A)), B.into());
        world.pass(s(5));
        assert_eq!(world.tabs.shown().unwrap().keeping().path(), Some(Path::new(B)));
        let left = if fails { (1, 0) } else { (0, 1) };
        assert_eq!((count(&world, A), count(&world, B)), left);
    }
}

/// Le dossier des versions ne se lit pas : cela se sait, et ne passe pas pour « aucune version ». La fois d'après, il se lit.
#[test]
fn un_dossier_de_versions_illisible_se_sait() {
    let mut world = start(&bytes(small(1)));
    let work = world.shown();
    let at = world.disk.operations();
    let breakdown = Breakdown {
        at,
        code: 5,
        lasts: true,
        done_anyway: false,
    };
    world.disk.break_down(Some(breakdown));
    world.tabs.show_history(work, world.now);
    world.pass(s(2));
    let history = world.tabs.history().unwrap();
    assert!(history.is_known() && history.is_unreadable() && history.lines().is_empty());
    world.disk.break_down(None);
    world.tabs.show_history(work, world.now);
    world.pass(s(1));
    assert!(!world.tabs.history().unwrap().is_unreadable());
    assert_eq!(lines(&world).len(), 1);
}

/// Une journée de travail sur ce fichier : cinquante versions. Rend leurs noms.
fn full(world: &mut World, path: &str, number: u32) -> Vec<String> {
    world.disk.put(path, &bytes(small(number)));
    world.open(path);
    world.edit(20.0);
    world.pass(s(5));
    let (folder, now) = (folder(path), world.disk.now().as_secs());
    for one in 0..49_u64 {
        let name = format!("{folder}/{:012}-working-{one:016x}.kyftopo", now + one);
        world.disk.put(&name, b"x");
    }
    world.pass(minutes(5));
    let work = world.shown();
    world.tabs.close(work, world.now);
    world.pass(s(3));
    let own = world.under(&folder);
    assert_eq!(own.len(), 50);
    own
}

/// Le mauvais fichier, choisi dans « Chercher le fichier… » : il garde toutes ses versions, et le fichier perdu les siennes.
#[test]
fn le_mauvais_fichier_choisi_ne_perd_aucune_version() {
    for by_tab in [false, true] {
        let mut world = World::new();
        world.disk.tick(s(40 * 86_400));
        let theirs = full(&mut world, B, 4);
        let ours = full(&mut world, A, 1);
        world.tabs.seek_recents();
        world.pass(s(1));
        if by_tab {
            let work = world.open(A);
            world.disk.other_removes(A);
            world.pass(s(20));
            world.tabs.find(work, B.into());
            world.pass(s(5));
            assert_eq!(world.tabs.question(world.now), Some(Question::Conflict(work)));
            world.tabs.choose(work, Choice::Beside, world.now);
        } else {
            world.disk.other_removes(A);
            world.tabs.find_recent(RecentId::of(Path::new(A)), B.into());
        }
        world.pass(minutes(3));
        for list in [&theirs, &ours] {
            assert!(
                list.iter().all(|name| world.disk.content(name).is_some()),
                "{by_tab}"
            );
        }
        assert_eq!(count(&world, A), ours.len(), "{by_tab}");
    }
}

/// Toutes ces versions sont encore là.
fn all_left(world: &World, names: &[String]) -> bool {
    names.iter().all(|name| world.disk.content(name).is_some())
}

/// Une vieille copie de sauvegarde, faite à l'état de la dernière version : ce n'est pas ce que le fichier perdu contenait. Les deux
/// listes sont pleines, et aucune ne perd rien.
#[test]
fn une_copie_de_sauvegarde_ne_prend_pas_les_versions() {
    let mut world = World::new();
    world.disk.tick(s(40 * 86_400));
    let theirs = full(&mut world, B, 4);
    let mut ours = full(&mut world, A, 1);
    let old = bytes(small(5));
    let print = kyf_storage::Fingerprint::of(&old).to_string();
    let now = world.disk.now().as_secs();
    // À la place de la plus ancienne : le ménage n'a rien à retirer.
    let name = format!("{}/{now:012}-working-{}.kyftopo", folder(A), &print[..16]);
    world.disk.put(&name, &old);
    ours.push(name);
    world.disk.other_removes(&ours.remove(0));
    world.disk.put(B, &old);
    world.tabs.seek_recents();
    world.pass(minutes(5));
    world.disk.other_removes(A);
    world.tabs.find_recent(RecentId::of(Path::new(A)), B.into());
    world.pass(minutes(3));
    assert_eq!(world.tabs.shown().unwrap().keeping().path(), Some(Path::new(B)));
    assert_eq!((count(&world, A), count(&world, B)), (50, 50));
    assert!(all_left(&world, &ours) && all_left(&world, &theirs));
    for _ in 0..3 {
        world.edit(20.0);
        world.pass(minutes(11));
    }
    assert!(all_left(&world, &ours));
}

/// Deux copies d'un même modèle : l'une a été travaillée, l'autre est choisie par erreur. Seule celle qui n'a jamais changé est bien le
/// même schéma, et ses versions suivent.
#[test]
fn deux_copies_d_un_modele_ne_se_melangent_pas() {
    for (is_edited, number, is_full) in [
        (true, 1, false),
        (true, 1, true),
        (true, 3, false),
        (false, 1, false),
        (false, 1, true),
    ] {
        let what = format!("{is_edited} {number} {is_full}");
        let mut world = World::new();
        world.disk.tick(s(40 * 86_400));
        let theirs = if is_full {
            full(&mut world, B, 7)
        } else {
            Vec::new()
        };
        world.disk.put(A, &bytes(small(1)));
        let work = world.open(A);
        if is_edited {
            world.edit(20.0);
        } else {
            // Gardée un autre jour. Son dossier existe.
            let folder = folder(A);
            world.disk.make_folder(Path::new(&folder)).unwrap();
            let name = format!("{folder}/000003000000-working-0123456789abcdef.kyftopo");
            world.disk.put(&name, b"x");
        }
        world.pass(s(10));
        world.tabs.close(work, world.now);
        world.pass(s(1));
        world.tabs.seek_recents();
        world.pass(s(1));
        let ours = world.under(&folder(A));
        assert!(!ours.is_empty(), "{what}");
        world.disk.put(B, &bytes(small(number)));
        world.disk.other_removes(A);
        world.tabs.find_recent(RecentId::of(Path::new(A)), B.into());
        world.pass(minutes(3));
        let follows = !is_edited && !is_full;
        assert!(all_left(&world, &theirs), "{what}");
        assert_eq!(count(&world, A), if follows { 0 } else { ours.len() }, "{what}");
        for _ in 0..2 {
            world.edit(20.0);
            world.pass(minutes(11));
        }
        assert_eq!(all_left(&world, &ours), !follows, "{what}");
    }
}

/// Le même contenu, mais une place qui a déjà des versions, depuis l'onglet et depuis l'accueil : les deux listes sont pleines, et
/// aucune n'en perd.
#[test]
fn une_place_qui_a_des_versions_n_en_recoit_pas_d_autres() {
    for by_tab in [false, true] {
        let mut world = World::new();
        world.disk.tick(s(40 * 86_400));
        let theirs = full(&mut world, B, 4);
        let ours = full(&mut world, A, 1);
        let content = world.disk.content(A).unwrap();
        world.tabs.seek_recents();
        world.pass(s(1));
        if by_tab {
            let work = world.open(A);
            world.disk.other_removes(A);
            world.disk.put(B, &content);
            world.pass(s(20));
            world.tabs.find(work, B.into());
        } else {
            world.disk.other_removes(A);
            world.disk.put(B, &content);
            world.tabs.find_recent(RecentId::of(Path::new(A)), B.into());
        }
        world.pass(minutes(3));
        assert_eq!(world.tabs.question(world.now), None);
        assert_eq!(world.tabs.shown().unwrap().keeping().path(), Some(Path::new(B)));
        assert_eq!((count(&world, A), count(&world, B)), (50, 50), "{by_tab}");
        assert!(all_left(&world, &ours) && all_left(&world, &theirs), "{by_tab}");
        for _ in 0..3 {
            world.edit(20.0);
            world.pass(minutes(11));
        }
        assert!(all_left(&world, &ours), "{by_tab}");
    }
}

/// Un choix remis à plus tard, l'onglet fermé, et onze heures de travail dans l'autre fichier : quand l'onglet revient et que l'on choisit,
/// la place n'est plus vide depuis longtemps. Chacun garde sa liste.
#[test]
fn un_choix_tardif_ne_melange_pas_deux_listes() {
    for choice in [Choice::Mine, Choice::Theirs] {
        let mut world = World::new();
        world.disk.tick(s(40 * 86_400));
        let ours = full(&mut world, A, 1);
        let work = world.open(A);
        world.disk.other_removes(A);
        world.disk.put(B, &bytes(small(4)));
        world.pass(s(20));
        world.tabs.find(work, B.into());
        world.pass(s(5));
        assert_eq!(world.tabs.question(world.now), Some(Question::Conflict(work)));
        world.tabs.choose(work, Choice::Later, world.now);
        world.tabs.close(work, world.now);
        world.pass(s(10));
        let other = world.open(B);
        for _ in 0..110 {
            world.edit(20.0);
            world.pass(minutes(6));
        }
        let theirs = world.under(&folder(B));
        assert!(theirs.len() > 30);
        world.tabs.close(other, world.now);
        world.pass(s(5));
        world.tabs.reopen_kept(KeptWork::Closed(work), world.now);
        world.pass(s(20));
        assert_eq!(world.tabs.question(world.now), Some(Question::Conflict(work)));
        world.tabs.choose(work, choice, world.now);
        world.pass(minutes(3));
        for _ in 0..2 {
            world.edit(20.0);
            world.pass(minutes(11));
        }
        assert_eq!(count(&world, A), 50, "{choice:?}");
        assert!(all_left(&world, &ours) && all_left(&world, &theirs), "{choice:?}");
    }
}

/// Le fichier retrouvé a le contenu connu, et du travail attendait : il s'écrit aussitôt, et garde l'état d'avant dans les versions. Ce
/// que cette écriture vient d'y mettre n'empêche pas les autres de suivre.
#[test]
fn les_versions_suivent_meme_quand_du_travail_attendait() {
    let mut world = start(&bytes(small(1)));
    let work = world.shown();
    let content = world.disk.content(A).unwrap();
    world.disk.other_removes(A);
    world.edit(20.0);
    world.pass(s(20));
    world.disk.put(B, &content);
    world.tabs.find(work, B.into());
    world.pass(s(20));
    assert_eq!(world.state(), State::Saved);
    assert_eq!(world.read(B).unwrap(), world.document());
    assert_eq!(count(&world, A), 0);
    assert!(count(&world, B) >= 2);
}

/// Un autre contenu : les versions attendent que l'on ait tranché, et ne vont que là où il n'y en a pas encore.
#[test]
fn un_autre_contenu_ne_prend_les_versions_qu_apres_un_choix() {
    for is_empty in [true, false] {
        for choice in [Choice::Mine, Choice::Theirs, Choice::Beside, Choice::Later] {
            let mut world = World::new();
            if !is_empty {
                world.disk.put(B, &bytes(small(8)));
                world.open(B);
                world.edit(20.0);
                world.pass(s(10));
                world.tabs.close(world.shown(), world.now);
                world.pass(s(1));
            }
            world.disk.put(A, &bytes(small(1)));
            let work = world.open(A);
            world.edit(20.0);
            world.pass(s(10));
            world.disk.other_removes(A);
            world.disk.put(B, &bytes(small(4)));
            world.pass(s(20));
            world.tabs.find(work, B.into());
            world.pass(s(5));
            assert_eq!(world.tabs.question(world.now), Some(Question::Conflict(work)));
            let before = usize::from(!is_empty);
            assert_eq!((count(&world, A), count(&world, B)), (1, before), "{choice:?}");
            world.tabs.choose(work, choice, world.now);
            world.pass(s(20));
            // Le schéma continue, dans le fichier choisi ou à côté.
            world.edit(20.0);
            world.pass(s(20));
            let follows = is_empty && matches!(choice, Choice::Mine | Choice::Theirs);
            assert_eq!(count(&world, A), usize::from(!follows), "{is_empty} {choice:?}");
            assert!(count(&world, B) >= before + usize::from(follows));
        }
    }
}

/// Depuis l'accueil, un autre contenu ne prend jamais les versions, même s'il n'en a aucune.
#[test]
fn depuis_l_accueil_un_autre_contenu_ne_prend_rien() {
    for is_open in [false, true] {
        let mut world = start(&bytes(small(1)));
        world.tabs.close(world.shown(), world.now);
        world.pass(s(1));
        world.disk.other_removes(A);
        world.disk.put(B, &bytes(small(4)));
        if is_open {
            world.open(B);
            world.pass(s(1));
        }
        world.tabs.seek_recents();
        world.pass(s(1));
        world.tabs.find_recent(RecentId::of(Path::new(A)), B.into());
        world.pass(s(5));
        world.edit(20.0);
        world.pass(s(20));
        assert_eq!(world.tabs.shown().unwrap().keeping().path(), Some(Path::new(B)));
        assert_eq!((count(&world, A), count(&world, B)), (1, 1), "{is_open}");
    }
}

/// « Écarter » un travail fermé depuis le lancement, et le disque refuse, à n'importe quelle étape : il revient, et se dit.
#[test]
fn un_travail_ferme_que_le_disque_refuse_d_ecarter_revient() {
    let mut refused = 0;
    for ahead in 0..8 {
        let mut world = World::new();
        world.disk.put(A, &bytes(small(1)));
        let work = world.open(A);
        world.weather.borrow_mut().files = Some(112);
        world.edit(20.0);
        let edited = world.document();
        world.pass(s(3));
        world.tabs.close(work, world.now);
        world.pass(s(10));
        world.said();
        let at = world.disk.operations() + ahead;
        world.disk.break_down(Some(Breakdown {
            at,
            code: 5,
            lasts: true,
            done_anyway: false,
        }));
        world.tabs.set_draft_aside(work);
        assert!(
            world.tabs.unsaved().is_empty(),
            "il ne revient pas le temps que le disque réponde"
        );
        world.pass(s(5));
        world.disk.break_down(None);
        let said = world.said();
        assert!(world.is_kept(&edited));
        if let [Notice::NotSetAside(name, _)] = said.as_slice() {
            refused += 1;
            assert_eq!(name, "a");
            // Il s'écarte la fois d'après, ou se rouvre avec tout son travail.
            assert_eq!(world.tabs.unsaved().len(), 1);
            if ahead % 2 == 0 {
                world.tabs.set_draft_aside(work);
                world.pass(s(5));
                assert!(world.tabs.unsaved().is_empty() && world.said().is_empty());
                assert!(world.local("reprise").is_empty() && world.is_kept(&edited));
            } else {
                world.weather.borrow_mut().files = None;
                world.tabs.reopen_kept(KeptWork::Closed(work), world.now);
                world.pass(s(20));
                assert_eq!((world.document(), world.state()), (edited.clone(), State::Saved));
                assert_eq!(world.read(A).unwrap(), edited);
            }
        } else {
            assert!(
                said.is_empty() && world.tabs.unsaved().is_empty(),
                "{ahead} {said:?}"
            );
            assert!(world.local("reprise").is_empty(), "{ahead}");
        }
    }
    assert!(refused >= 2, "{refused}");
}

/// Deux travaux fermés d'un même fichier, écartés ensemble et refusés : ils reviennent dans leur ordre, et le plus récent va toujours
/// dans le fichier.
#[test]
fn deux_travaux_refuses_reviennent_dans_leur_ordre() {
    let mut world = World::new();
    world.disk.put(A, &bytes(small(1)));
    world.weather.borrow_mut().files = Some(112);
    for rank in 1..=2 {
        let work = world.open(A);
        world.edit(20.0 * f64::from(rank));
        world.pass(s(3));
        world.tabs.close(work, world.now);
        world.pass(s(10));
    }
    let list = |world: &World| -> Vec<(KeptWork, bool)> {
        let all = world.tabs.unsaved().into_iter();
        all.map(|one| (one.kept, one.goes_beside)).collect()
    };
    let before = list(&world);
    assert_eq!(before.iter().map(|one| one.1).collect::<Vec<_>>(), [false, true]);
    for order in [[0, 1], [1, 0]] {
        // Plus aucune copie ne se relit.
        world.disk.break_down(Some(Breakdown {
            at: world.disk.operations(),
            code: 5,
            lasts: true,
            done_anyway: false,
        }));
        for rank in order {
            let KeptWork::Closed(work) = before[rank].0 else {
                unreachable!()
            };
            world.tabs.set_draft_aside(work);
        }
        world.pass(s(10));
        world.disk.break_down(None);
        assert_eq!(list(&world), before, "{order:?}");
    }
}

/// Les phrases sur des versions restées, parmi celles qui viennent de se dire.
fn stayed(world: &mut World) -> Vec<Notice> {
    let is_ours = |one: &Notice| matches!(one, Notice::VersionsStayed(..));
    world.said().into_iter().filter(is_ours).collect()
}

/// Depuis l'onglet : la phrase ne se dit que si l'ancienne place garde des versions, une seule fois, et une fois le choix fait.
#[test]
fn des_versions_restees_se_disent_depuis_l_onglet() {
    let choices = [Choice::Mine, Choice::Theirs, Choice::Beside, Choice::Later];
    for is_taken in [false, true] {
        for has_own in [true, false] {
            for choice in choices.map(Some).into_iter().chain([None]) {
                let what = format!("{is_taken} {has_own} {choice:?}");
                let mut world = World::new();
                if is_taken {
                    world.disk.put(B, &bytes(small(8)));
                    world.open(B);
                    world.edit(20.0);
                    world.pass(s(10));
                    world.tabs.close(world.shown(), world.now);
                    world.pass(s(1));
                    world.disk.other_removes(B);
                }
                world.disk.put(A, &bytes(small(1)));
                let work = world.open(A);
                if has_own {
                    world.edit(20.0);
                }
                world.pass(s(10));
                let content = world.disk.content(A).unwrap();
                world.disk.other_removes(A);
                world.pass(s(20));
                let other = bytes(small(4));
                world
                    .disk
                    .put(B, if choice.is_some() { &other } else { &content });
                world.said();
                world.tabs.find(work, B.into());
                world.pass(s(5));
                if let Some(choice) = choice {
                    assert_eq!(stayed(&mut world), [], "{what} : le choix n'est pas fait");
                    world.tabs.choose(work, choice, world.now);
                }
                world.pass(s(20));
                world.edit(20.0);
                world.pass(s(20));
                let is_settled = matches!(choice, None | Some(Choice::Mine | Choice::Theirs));
                let expected = if is_taken && has_own && is_settled {
                    vec![Notice::VersionsStayed(
                        "b".to_owned(),
                        false,
                        RecentId::of(Path::new(A)),
                    )]
                } else {
                    Vec::new()
                };
                assert_eq!(stayed(&mut world), expected, "{what}");
            }
        }
    }
}

/// Depuis l'accueil : une place qui en a déjà, un autre contenu, un disque qui refuse. Un fichier déjà ouvert le dit dans la même phrase.
#[test]
fn des_versions_restees_se_disent_depuis_l_accueil() {
    for has_own in [true, false] {
        for (is_taken, is_other, fails, was_open) in [
            (false, false, false, false),
            (true, false, false, false),
            (false, true, false, false),
            (false, false, true, false),
            (false, true, false, true),
            (false, false, false, true),
        ] {
            let what = format!("{has_own} {is_taken} {is_other} {fails} {was_open}");
            let mut world = World::new();
            if is_taken {
                full(&mut world, B, 7);
            }
            world.disk.put(A, &bytes(small(1)));
            let work = world.open(A);
            if has_own {
                world.edit(20.0);
            }
            world.pass(s(10));
            world.tabs.close(work, world.now);
            world.pass(s(1));
            world.tabs.seek_recents();
            world.pass(s(1));
            let content = world.disk.content(A).unwrap();
            world.disk.other_removes(A);
            let other = bytes(small(4));
            world.disk.put(B, if is_other { &other } else { &content });
            if was_open {
                world.open(B);
                world.pass(s(1));
            }
            world.said();
            world.weather.borrow_mut().local = fails.then_some(5);
            world.tabs.find_recent(RecentId::of(Path::new(A)), B.into());
            world.pass(s(5));
            let expected = if has_own && (is_taken || is_other || fails) {
                vec![Notice::VersionsStayed(
                    "b".to_owned(),
                    was_open,
                    RecentId::of(Path::new(A)),
                )]
            } else {
                Vec::new()
            };
            assert_eq!(count(&world, A), expected.len(), "{what}");
            assert_eq!(stayed(&mut world), expected, "{what}");
        }
    }
}

/// Revenu à sa place et montré par un autre chemin (un lecteur réseau, un lien) : ses versions sont où il faut, il n'y a rien à dire.
#[test]
fn a_sa_place_par_un_autre_chemin_ses_versions_ne_sont_pas_restees() {
    for is_other in [false, true] {
        let mut world = World::new();
        let link = "/lecteur/a.kyftopo";
        world.disk.link(link, A);
        world.disk.put(A, &bytes(small(1)));
        let work = world.open(A);
        world.edit(20.0);
        world.pass(s(10));
        world.tabs.pin_recent(RecentId::of(Path::new(A)), true);
        let content = world.disk.content(A).unwrap();
        world.disk.other_removes(A);
        world.pass(s(20));
        let other = bytes(small(4));
        world.disk.put(A, if is_other { &other } else { &content });
        world.said();
        world.tabs.find(work, link.into());
        world.pass(s(5));
        if is_other {
            world.tabs.choose(work, Choice::Theirs, world.now);
            world.pass(s(5));
        }
        assert!(count(&world, A) > 0, "{is_other}");
        assert_eq!(stayed(&mut world), [], "{is_other}");
        world.tabs.seek_recents();
        world.pass(s(1));
        let own = world.tabs.recents().get(RecentId::of(Path::new(A)));
        assert!(own.is_some_and(|line| line.is_pinned), "{is_other}");
    }
}
