//! Ce qu'un arrêt brutal laisse, et ce qu'on en fait.

use crate::faux_disque::FakeDress;
use crate::monde::{A, World, bytes, ms, s, small};
use kyf_app::files::{State, Trouble};
use kyf_app::model::Document;
use kyf_app::tabs::{Notice, Question};
use kyf_storage::{Reason, Versions};
use std::path::Path;

/// Un travail sur « a », arrêté net alors que seule sa copie de reprise avait pu s'écrire. Rend le nouveau lancement.
fn stopped() -> (World, Document) {
    let mut world = World::new();
    world.disk.put(A, &bytes(small(1)));
    world.open(A);
    world.weather.borrow_mut().files = Some(112);
    world.edit(20.0);
    world.pass(s(3));
    let work = world.document();
    (restarted(world), work)
}

/// Le programme s'arrête net : le disque rend ses verrous, et tout recommence.
pub fn restarted(world: World) -> World {
    let disk = world.disk.clone();
    drop(world);
    let mut next = World::on(disk);
    next.tabs.seek_leftovers();
    next.pass(ms(100));
    next
}

#[test]
fn reprendre_rend_le_travail_puis_l_enregistre() {
    let (mut world, work) = stopped();
    assert!(world.tabs.all().is_empty());
    let left = &world.tabs.leftovers()[0];
    assert_eq!((left.note.name.as_str(), left.session.document()), ("a", &work));
    let id = left.id;
    world.tabs.take(id, false, world.now);
    assert_eq!(world.document(), work);
    assert!(world.tabs.shown().unwrap().session().is_changed());
    world.pass(s(5));
    assert_eq!(world.state(), State::Saved);
    assert_eq!(world.read(A).unwrap(), work);
    assert_eq!(world.local("reprise").len(), 0);
    assert!(world.tabs.leftovers().is_empty());
}

#[test]
fn reprendre_un_fichier_change_depuis_est_un_conflit() {
    let (mut world, work) = stopped();
    assert!(world.disk.other_writes(A, &bytes(small(7))));
    let id = world.tabs.leftovers()[0].id;
    let tab = world.tabs.take(id, false, world.now).unwrap();
    world.pass(s(5));
    assert_eq!(world.tabs.question(world.now), Some(Question::Conflict(tab)));
    assert_eq!((world.document(), world.read(A).unwrap()), (work, small(7)));
}

/// Son fichier n'est plus là : le travail est repris quand même, et le fichier attendu.
#[test]
fn reprendre_sans_le_fichier_attend_son_retour() {
    let (mut world, work) = stopped();
    let content = world.disk.content(A).unwrap();
    world.disk.other_removes(A);
    let id = world.tabs.leftovers()[0].id;
    world.tabs.take(id, false, world.now);
    world.pass(s(5));
    assert_eq!(world.state(), State::Trouble(Trouble::Missing));
    world.disk.put(A, &content);
    world.pass(s(35));
    assert_eq!((world.state(), world.read(A).unwrap()), (State::Saved, work));
}

/// Son fichier a déjà un onglet : le travail repris le lui laisse, et le dit.
#[test]
fn reprendre_un_fichier_deja_ouvert_le_laisse_a_son_onglet() {
    let (mut world, work) = stopped();
    let owner = world.open(A);
    let id = world.tabs.leftovers()[0].id;
    let tab = world.tabs.take(id, false, world.now).unwrap();
    world.pass(s(5));
    let lost = Notice::LostFile {
        name: "a".into(),
        away: None,
        is_open: true,
        is_kept: true,
    };
    assert_eq!(world.said(), [lost]);
    assert_eq!((world.shown(), world.document()), (tab, work));
    assert_eq!(world.state(), State::NoFile);
    let names = [tab, owner].map(|one| world.tabs.get(one).unwrap().name());
    assert_eq!(names, ["a (reprise)", "a"]);
}

/// Trois travaux pour un même fichier, de trois lancements : seul le plus récent peut y aller, dans quelque ordre qu'on les rouvre.
#[test]
fn seul_le_travail_le_plus_recent_va_dans_son_fichier() {
    for order in [[2, 1, 0], [1, 0, 2], [0, 1, 2]] {
        let mut world = World::new();
        world.disk.put(A, &bytes(small(1)));
        for rank in 0..3 {
            world.open(A);
            world.weather.borrow_mut().files = Some(112);
            world.edit(20.0 * f64::from(rank + 1));
            world.pass(s(3));
            world.disk.tick(s(60));
            world = restarted(world);
        }
        let kept: Vec<_> = world
            .tabs
            .unsaved()
            .iter()
            .map(|one| (one.kept, one.session.document().clone()))
            .collect();
        let beside: Vec<bool> = world.tabs.unsaved().iter().map(|one| one.goes_beside).collect();
        assert_eq!(beside, [false, true, true]);
        for rank in order {
            world.tabs.reopen_kept(kept[rank].0, world.now);
            world.pass(s(5));
            assert_eq!(world.document(), kept[rank].1);
        }
        assert_eq!(world.read(A).unwrap(), kept[0].1, "{order:?}");
        let files = world
            .tabs
            .all()
            .iter()
            .filter(|tab| tab.keeping().path().is_some());
        assert_eq!(files.count(), 1);
    }
}

#[test]
fn ecarter_met_le_travail_dans_les_versions() {
    let (mut world, work) = stopped();
    let before = world.local("versions").len();
    let id = world.tabs.leftovers()[0].id;
    world.tabs.set_aside(id);
    world.pass(ms(100));
    assert!(world.tabs.leftovers().is_empty());
    assert_eq!(world.local("reprise").len(), 0);
    let versions = world.local("versions");
    assert_eq!(versions.len(), before + 1);
    assert!(versions.iter().any(|path| world.read(path).unwrap() == work));
}

/// Deux schémas sans fichier, fermés puis écartés : chacun a ses versions, dans un dossier à lui.
#[test]
fn deux_schemas_sans_fichier_ecartes_ne_se_melangent_pas() {
    let mut world = World::new();
    for number in 1..=2 {
        let work = world.tabs.add_from(small(number), world.now);
        world.edit(20.0);
        world.pass(s(3));
        world.tabs.close(work, world.now);
        world.pass(s(1));
    }
    let mut world = restarted(world);
    let ids: Vec<_> = world.tabs.leftovers().iter().map(|left| left.id).collect();
    for id in ids {
        world.tabs.set_aside(id);
    }
    world.pass(ms(100));
    assert_eq!(world.local("reprise").len(), 0);
    let versions = world.local("versions");
    let folder = |path: &str| path.rsplit_once('/').unwrap().0.to_owned();
    assert_eq!(versions.len(), 2);
    assert_ne!(folder(&versions[0]), folder(&versions[1]));
}

/// Avant son premier enregistrement, un schéma n'a que sa copie de reprise : il n'y a aucune version à faire suivre. Celles d'après sont
/// au fichier.
#[test]
fn un_schema_enregistre_n_a_de_versions_que_celles_de_son_fichier() {
    let mut world = World::new();
    let work = world.tabs.add_from(small(3), world.now);
    for _ in 0..15 {
        world.edit(20.0);
        world.pass(s(60));
    }
    assert_eq!(
        (world.local("reprise").len(), world.local("versions").len()),
        (1, 0)
    );
    world.tabs.save_as(work, Path::new(A), world.now);
    world.pass(s(5));
    assert_eq!(world.state(), State::Saved);
    assert_eq!(world.local("reprise").len(), 0);
    let path = world.tabs.shown().unwrap().keeping().path().unwrap();
    let versions = Versions::new("/local/versions".into());
    let of_file = versions.list(&world.disk, path).unwrap();
    assert_eq!((of_file.len(), world.local("versions").len()), (1, 1));
    assert_eq!(of_file[0].reason, Some(Reason::Working));
}

#[test]
fn ne_rien_decider_laisse_la_question_au_lancement_suivant() {
    let (world, work) = stopped();
    let world = restarted(world);
    assert_eq!(world.tabs.leftovers()[0].session.document(), &work);
}

#[test]
fn voir_les_deux_ouvre_le_travail_sans_fichier() {
    let (mut world, work) = stopped();
    let id = world.tabs.leftovers()[0].id;
    world.tabs.take(id, true, world.now);
    world.open(A);
    world.pass(s(5));
    let names: Vec<String> = world.tabs.all().iter().map(kyf_app::tabs::Tab::name).collect();
    assert_eq!(names, ["a (reprise)", "a"]);
    assert_eq!(world.tabs.all()[0].session().document(), &work);
    assert_eq!(world.read(A).unwrap(), small(1));
    // Sa copie dit maintenant qu'il n'a pas de fichier : au prochain lancement, il revient seul.
    let mut world = restarted(world);
    assert_eq!(world.said(), [Notice::Back("a (reprise)".into())]);
}

/// kyfTopo s'arrête entre l'enregistrement et le retrait de la copie : le fichier dit tout, il n'y a rien à demander.
#[test]
fn une_copie_deja_dans_son_fichier_s_en_va_sans_question() {
    for (path, is_kept) in [(A, false), ("/partage/a.kyftopo", true)] {
        let mut world = World::new();
        world.disk.put(path, &bytes(small(1)));
        world.open(path);
        world.edit(20.0);
        // L'enregistrement se fait tout de suite, et sa réponse n'arrive jamais.
        world.slow(s(600), ms(20));
        world.pass(s(5));
        let work = world.document();
        assert_eq!(world.read(path).unwrap(), work);
        assert_eq!(world.local("reprise").len(), 1);
        let world = restarted(world);
        // Un partage ne se touche pas sans un geste.
        assert_eq!(world.tabs.leftovers().len(), usize::from(is_kept));
        assert_eq!(world.local("reprise").len(), usize::from(is_kept));
        assert_eq!((world.read(path).unwrap(), world.tabs.unreadable()), (work, 0));
    }
}

/// « Fermer sans garder » alors qu'un brouillon plus ancien est là : il va dans les versions, et n'est plus proposé.
#[test]
fn le_vieux_brouillon_d_un_travail_jete_n_est_plus_propose() {
    for (has_file, quit) in [(true, false), (true, true), (false, false), (false, true)] {
        let mut world = World::new();
        let work = if has_file {
            world.disk.put(A, &bytes(small(1)));
            world.open(A)
        } else {
            world.tabs.add_from(small(3), world.now)
        };
        world.weather.borrow_mut().files = Some(112);
        world.edit(20.0);
        world.pass(s(5));
        let old = world.document();
        assert_eq!(world.local("reprise").len(), 1);
        world.weather.borrow_mut().local = Some(112);
        world.edit(20.0);
        world.pass(s(5));
        if quit {
            world.tabs.quit(world.now);
        } else {
            world.tabs.close(work, world.now);
        }
        world.pass(s(5));
        assert_eq!(world.tabs.question(world.now), Some(Question::Leave(work)));
        assert_eq!(world.local("reprise").len(), 1, "rien n'est encore accepté");
        assert_eq!(world.tabs.close_anyway(work, world.now), quit);
        world.pass(s(1));
        assert_eq!(world.tabs.is_ready_to_quit(world.now), quit);
        assert_eq!(world.local("reprise").len(), 0, "{has_file} {quit}");
        let versions = world.local("versions");
        assert!(
            versions
                .iter()
                .any(|path| world.read(path).as_ref() == Some(&old))
        );
        let world = restarted(world);
        assert!(world.tabs.all().is_empty() && world.tabs.leftovers().is_empty());
    }
}

/// Il ne peut pas partir : il reste, et la fermeture ne l'attend pas.
#[test]
fn un_vieux_brouillon_qui_resiste_ne_retient_rien() {
    let mut world = World::new();
    let work = world.tabs.add_from(small(3), world.now);
    world.edit(20.0);
    world.pass(s(5));
    world.weather.borrow_mut().local = Some(112);
    world.edit(20.0);
    world.pass(s(5));
    world.tabs.quit(world.now);
    world.pass(s(5));
    // Un autre programme tient ce brouillon.
    world.disk.hold(&world.local("reprise")[0], true);
    assert!(world.tabs.close_anyway(work, world.now));
    world.pass(s(5));
    assert!(world.tabs.is_ready_to_quit(world.now));
    assert_eq!(
        (world.tabs.question(world.now), world.local("reprise").len()),
        (None, 1)
    );
}

/// Le dossier des données de ce poste est chiffré par Windows, donc les copies aussi ; le travail, lui, n'a jamais été protégé.
#[test]
fn un_dossier_local_chiffre_ne_protege_pas_le_travail() {
    for is_saved in [false, true] {
        let mut world = World::new();
        world.disk.put(A, &bytes(small(1)));
        world.open(A);
        world.weather.borrow_mut().files = (!is_saved).then_some(112);
        world.edit(20.0);
        if is_saved {
            // Le fichier a tout, et la copie est encore là.
            world.slow(s(600), ms(20));
        }
        world.pass(s(3));
        let mine = world.document();
        let copies = world.local("reprise");
        assert_eq!(copies.len(), 1);
        let encrypted = FakeDress {
            encrypted: true,
            ..FakeDress::default()
        };
        world.disk.set_dress(&copies[0], encrypted);
        let mut world = restarted(world);
        if is_saved {
            assert!(world.tabs.leftovers().is_empty() && world.local("reprise").is_empty());
            continue;
        }
        let id = world.tabs.leftovers()[0].id;
        world.tabs.take(id, false, world.now);
        world.pass(s(5));
        assert_eq!(world.tabs.question(world.now), None);
        assert_eq!((world.state(), world.read(A).unwrap()), (State::Saved, mine));
    }
}

/// Fermer kyfTopo ne veut pas dire abandonner un dessin ; fermer son onglet, si.
#[test]
fn un_schema_sans_fichier_revient_seul_sauf_si_on_l_a_ferme() {
    for is_tab_closed in [false, true] {
        let mut world = World::new();
        let work = world.tabs.add_from(small(3), world.now);
        world.edit(20.0);
        let drawn = world.document();
        world.pass(s(3));
        if is_tab_closed {
            world.tabs.close(work, world.now);
            world.pass(s(1));
            assert_eq!(world.said(), [Notice::ClosedWithoutFile("Nouveau schéma".into())]);
        }
        world.tabs.quit(world.now);
        world.pass(s(1));
        assert!(world.tabs.is_ready_to_quit(world.now));
        let mut world = restarted(world);
        if is_tab_closed {
            assert!(world.tabs.all().is_empty() && world.said().is_empty());
            assert!(world.tabs.leftovers()[0].note.closed);
        } else {
            assert_eq!(world.document(), drawn);
            assert_eq!(world.said(), [Notice::Back("Nouveau schéma".into())]);
            assert_eq!(world.state(), State::NoFile);
        }
    }
}

/// Fermé puis rouvert : il n'est plus abandonné.
#[test]
fn rouvrir_un_schema_sans_fichier_le_fait_revenir_ensuite() {
    let mut world = World::new();
    let work = world.tabs.add_from(small(3), world.now);
    world.edit(20.0);
    world.pass(s(3));
    world.tabs.close(work, world.now);
    world.pass(s(1));
    world.tabs.reopen(world.now);
    world.pass(s(1));
    let world = restarted(world);
    assert_eq!(world.tabs.all().len(), 1);
}

/// Une copie abîmée ne s'efface pas, et se dit.
#[test]
fn une_copie_abimee_reste_et_se_compte() {
    let (world, _) = stopped();
    let path = world.local("reprise").remove(0);
    let mut content = world.disk.content(&path).unwrap();
    content.truncate(100);
    world.disk.put(&path, &content);
    let world = restarted(world);
    assert_eq!((world.tabs.leftovers().len(), world.tabs.unreadable()), (0, 1));
    assert_eq!(world.disk.content(&path).unwrap(), content);
}

/// « Fermer sans garder », le brouillon part dans les versions, et un second lancement retient la fenêtre : le travail reste à l'écran, il
/// lui faut un nouveau brouillon.
#[test]
fn un_brouillon_mis_de_cote_est_refait_si_l_on_reste() {
    // Le disque de ce poste revient juste avant ou juste après ; une modification suit, ou non.
    for (is_back, is_edited) in [(false, false), (true, false), (false, true), (true, true)] {
        for wait in [0, 100, 200] {
            let case = format!("{is_back} {is_edited} {wait}");
            let mut world = World::new();
            world.disk.put(A, &bytes(small(1)));
            world.open(A);
            world.weather.borrow_mut().files = Some(112);
            world.edit(20.0);
            world.pass(s(10));
            world.weather.borrow_mut().local = Some(112);
            world.edit(20.0);
            let work = world.shown();
            world.tabs.quit(world.now);
            world.pass(s(8));
            assert_eq!(
                world.tabs.question(world.now),
                Some(Question::Leave(work)),
                "{case}"
            );
            if is_back {
                world.weather.borrow_mut().local = None;
            }
            assert!(world.tabs.close_anyway(work, world.now), "{case}");
            world.pass(ms(wait));
            world.tabs.stay(world.now);
            world.weather.borrow_mut().local = None;
            if is_edited {
                world.edit(20.0);
            }
            let mine = world.document();
            world.pass(s(20));
            // Ce qui se dit est vrai : le brouillon est bien là.
            let has_copy = world.tabs.get(work).unwrap().keeping().has_copy();
            assert_eq!((has_copy, world.local("reprise").len()), (true, 1), "{case}");
            // La croix suivante ferme, et le lancement d'après propose ce travail.
            world.tabs.quit(world.now);
            world.pass(s(8));
            assert!(world.tabs.is_ready_to_quit(world.now), "{case}");
            let mut world = restarted(world);
            let id = world.tabs.leftovers()[0].id;
            world.tabs.take(id, false, world.now);
            world.pass(s(1));
            assert_eq!(world.document(), mine, "{case}");
        }
    }
}
