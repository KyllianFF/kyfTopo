//! Ce qu'une relecture indépendante a trouvé, et qui ne doit plus arriver. Chaque essai a d'abord été vu en échec.

use crate::detour::{Act, Detour};
use crate::faux_disque::{Breakdown, FakeDisk, FakeDress};
use crate::monde::{A, B, World, bytes, ms, s, small};
use crate::reprise::restarted;
use kyf_app::Command;
use kyf_app::files::{Errand, FileDesk, FileJob, FileReply, Registry, State, Trouble, Work, open};
use kyf_app::model::{Document, Position};
use kyf_app::samples;
use kyf_app::session::Session;
use kyf_app::tabs::{Choice, Event, Notice, Question};
use kyf_storage::{Disk, Fault};
use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

const C: &str = "/schemas/c.kyftopo";

fn opened() -> World {
    let mut world = World::new();
    world.disk.put(A, &bytes(small(1)));
    world.open(A);
    world
}

/// Laisse passer ce temps, et vérifie « enregistré » à chaque événement.
fn pass(world: &mut World, time: Duration) {
    world.pass_with(time, World::check_saved);
}

fn drag(world: &mut World) {
    let session = world.tabs.session_mut().unwrap();
    let id = session.document().devices()[2].id.clone();
    assert!(session.start_drag(vec![id]).unwrap());
    session.drag_to(kyf_scene::Point::new(40.0, 60.0)).unwrap();
}

/// Point 1. « Garder la mienne » échoue, puis tout est annulé : le fichier a toujours la version de l'autre.
#[test]
fn garder_la_mienne_qui_echoue_n_enregistre_rien() {
    for code in [112, 5, 64] {
        let mut world = opened();
        let work = world.shown();
        world.disk.put(A, &bytes(small(7)));
        world.edit(20.0);
        pass(&mut world, s(3));
        assert_eq!(world.state(), State::Trouble(Trouble::Changed(false)));
        world.weather.borrow_mut().files = Some(code);
        world.tabs.choose(work, Choice::Mine, world.now);
        pass(&mut world, s(1));
        world.undo();
        pass(&mut world, s(40));
        world.weather.borrow_mut().files = None;
        pass(&mut world, s(40));
        // Rien n'a changé ici : c'est la version de l'autre qui se montre.
        assert_eq!(world.state(), State::Saved, "{code}");
        assert_eq!(world.document(), small(7));
    }
}

/// « Garder la mienne » échoue, puis réussit seule : le choix reste valable, et la version de l'autre va dans les versions.
#[test]
fn garder_la_mienne_reste_choisi_apres_une_panne() {
    let mut world = opened();
    let work = world.shown();
    world.disk.put(A, &bytes(small(7)));
    world.edit(20.0);
    world.pass(s(3));
    world.weather.borrow_mut().files = Some(112);
    world.tabs.choose(work, Choice::Mine, world.now);
    world.pass(s(5));
    world.weather.borrow_mut().files = None;
    pass(&mut world, s(40));
    assert_eq!(world.state(), State::Saved);
    let versions = world.local("versions");
    assert!(versions.iter().any(|path| world.read(path).unwrap() == small(7)));
}

/// Point 1. « Chercher le fichier… » mène à un autre contenu : il n'est ni « enregistré », ni remplacé sans question.
#[test]
fn chercher_vers_un_autre_contenu_n_enregistre_rien() {
    let mut world = opened();
    let (work, mine) = (world.shown(), world.document());
    world.edit(20.0);
    world.disk.other_removes(A);
    world.disk.put(B, &bytes(small(7)));
    pass(&mut world, s(8));
    world.tabs.find(work, B.into());
    pass(&mut world, s(1));
    assert_eq!(world.tabs.question(world.now), Some(Question::Conflict(work)));
    world.undo();
    pass(&mut world, s(15));
    assert_eq!(world.document(), mine);
    assert!(world.is_kept(&mine));
    world.edit(40.0);
    pass(&mut world, s(20));
    assert_eq!(world.read(B).unwrap(), small(7));
    assert_eq!(world.tabs.question(world.now), Some(Question::Conflict(work)));
    // Arrêté net, puis repris : l'autre contenu n'est toujours pas le nôtre.
    let work = world.document();
    let mut world = restarted(world);
    let id = world.tabs.leftovers()[0].id;
    world.tabs.take(id, false, world.now);
    pass(&mut world, s(20));
    assert_eq!(world.document(), work);
    assert_eq!(world.state(), State::Trouble(Trouble::Changed(false)));
    assert_eq!(world.read(B).unwrap(), small(7));
}

/// Point 2. Le partage se coupe à n'importe quelle opération d'« Enregistrer sous », puis tout est annulé.
#[test]
fn enregistrer_sous_coupe_au_milieu_ne_dit_pas_enregistre() {
    for (target, code) in [(A, 64), (A, 53), (B, 64)] {
        for step in 0..45 {
            for done_anyway in [true, false] {
                let mut world = opened();
                let work = world.shown();
                world.disk.put(B, &bytes(small(7)));
                world.edit(20.0);
                let mine = world.document();
                world.disk.break_down(Some(Breakdown {
                    at: world.disk.trace().len() + step,
                    code,
                    lasts: false,
                    done_anyway,
                }));
                world.tabs.save_as(work, Path::new(target), world.now);
                pass(&mut world, ms(50));
                assert!(world.is_kept(&mine) || world.state() != State::Saved);
                world.undo();
                pass(&mut world, s(40));
                assert_eq!(world.state(), State::Saved, "{target} {code} {step}");
            }
        }
    }
}

fn scene(session: &Session) -> String {
    format!("{:?}", session.scene().items)
}

/// Point 3, critère 8. Rouvert, un schéma a le même dessin qu'à l'écran, même enregistré avant que son plan n'arrive.
#[test]
fn rouvert_le_dessin_est_le_meme() {
    let all = [
        samples::siege().unwrap(),
        samples::template(samples::Template::DataCenter).unwrap(),
        samples::generated(50).unwrap(),
    ];
    for (which, document) in all.iter().enumerate() {
        for (late, by_hand) in [
            (Some(ms(0)), false),
            (Some(ms(5)), true),
            (Some(ms(400)), true),
            (Some(s(4)), true),
            (Some(s(4)), false),
        ] {
            let mut different = Vec::new();
            for seed in 1..=if cfg!(debug_assertions) { 6 } else { 100 } {
                let mut dice = crate::hasard::Dice(seed * 7_919 + 1);
                let mut world = World::new();
                world.disk.put(A, &bytes(document.clone()));
                world.plans = late;
                let work = world.open(A);
                for _ in 0..6 {
                    let session = world.tabs.session_mut().unwrap();
                    let devices = session.document().devices();
                    let id = devices[dice.roll(devices.len() as u64) as usize].id.clone();
                    let mut step = || (dice.roll(21) as f64 - 10.0) * 40.0;
                    let by = Position { x: step(), y: step() };
                    let _ = session.play(&Command::Move {
                        objects: vec![id],
                        by,
                    });
                    if by_hand {
                        let _ = world.tabs.save(work, world.now);
                    }
                    world.pass(ms(700));
                }
                world.pass(s(14));
                assert_eq!(world.state(), State::Saved);
                assert!(world.local("reprise").is_empty());
                let again = open(&world.disk.content(A).unwrap()).unwrap().session;
                if scene(&again) != scene(world.tabs.shown().unwrap().session()) {
                    different.push(seed);
                }
            }
            assert!(different.is_empty(), "schéma {which}, {late:?} : {different:?}");
        }
    }
}

/// Un onglet quitté avant que son plan n'arrive : la fenêtre ne le calculera plus, et il s'enregistre quand même.
#[test]
fn quitte_avant_son_plan_il_s_enregistre() {
    let mut world = opened();
    world.plans = None;
    let work = world.shown();
    world.edit(20.0);
    let mine = world.document();
    world.tabs.add(world.now);
    world.pass(ms(200));
    assert_eq!(world.tabs.get(work).unwrap().state(world.now), State::Saved);
    assert_eq!(world.read(A).unwrap(), mine);
}

/// Point 4. « Enregistrer sous » puis Ctrl+W : le nouveau fichier s'ouvre comme un autre.
#[test]
fn enregistrer_sous_puis_fermer_ne_condamne_pas_le_fichier() {
    for slow in [ms(20), s(1), s(5)] {
        let mut world = World::new();
        let work = world.tabs.add_from(small(1), world.now);
        world.edit(20.0);
        world.pass(s(4));
        let mine = world.document();
        world.slow(slow, ms(20));
        world.tabs.save_as(work, Path::new(B), world.now);
        world.tabs.close(work, world.now);
        world.pass(s(20));
        assert!(world.tabs.all().is_empty());
        assert_eq!(world.read(B).unwrap(), mine);
        world.slow(ms(20), ms(20));
        world.open(B);
        assert_eq!((world.document(), world.state()), (mine, State::Saved));
    }
}

/// Un schéma vide en train de s'enregistrer n'est plus un schéma vide : un fichier ouvert ne prend pas sa place.
#[test]
fn un_schema_vide_qui_s_enregistre_garde_son_onglet() {
    let mut world = World::new();
    world.disk.put(A, &bytes(small(1)));
    let work = world.tabs.add(world.now);
    world.slow(s(1), ms(20));
    world.tabs.open([PathBuf::from(A)]);
    world.settle();
    world.tabs.save_as(work, Path::new(B), world.now);
    world.pass(s(4));
    assert_eq!(world.tabs.all().len(), 2);
    world.open(B);
    world.pass(s(2));
    assert_eq!(world.shown(), work);
    assert_eq!(world.state(), State::Saved);
}

/// Point 4. « Remplacer ? » et « La copie ne sera pas protégée » retiennent l'onglet, ou le ramènent : « oui » écrit.
#[test]
fn une_question_en_retard_ramene_l_onglet() {
    for quit in [false, true] {
        for slow in [ms(500), s(3)] {
            let mut world = World::new();
            world.disk.put(B, &bytes(small(7)));
            let work = world.tabs.add_from(small(1), world.now);
            world.edit(20.0);
            world.pass(s(4));
            let mine = world.document();
            world.slow(slow, ms(20));
            world.tabs.save_as(work, Path::new("/schemas/b"), world.now);
            if quit {
                world.tabs.quit(world.now);
            } else {
                world.tabs.close(work, world.now);
            }
            world.pass(s(6));
            assert!(
                matches!(world.tabs.question(world.now), Some(Question::Replace(one, _)) if one == work),
                "{quit} {slow:?}"
            );
            assert_eq!(world.shown(), work);
            assert!(!world.tabs.is_ready_to_quit(world.now));
            world.tabs.replace(world.now);
            world.pass(s(10));
            assert_eq!(world.read(B).unwrap(), mine);
            assert_eq!(world.state(), State::Saved);
        }
    }
}

/// Point 5. Le fichier est abîmé ailleurs, et rien n'a changé ici : ce que montre l'onglet est la dernière bonne copie.
#[test]
fn abime_ailleurs_une_copie_est_gardee_et_c_est_dit() {
    // Fermé après la découverte, juste avant elle, ou en même temps.
    for wait in [s(12), s(10), Duration::ZERO] {
        for quit in [false, true] {
            let mut world = opened();
            let (work, mine) = (world.shown(), world.document());
            world.slow(ms(300), ms(20));
            world.pass(s(1));
            assert!(world.disk.other_writes(A, b"abime"));
            world.pass(wait);
            if wait > s(11) {
                assert!(world.is_kept(&mine));
                assert_eq!(world.state(), State::Trouble(Trouble::Changed(false)));
                let told = world
                    .events
                    .iter()
                    .filter(|event| matches!(event, Event::TheirsNotOpened(..)));
                assert_eq!(told.count(), 1);
            } else if wait.is_zero() {
                world.tabs.activate(false, world.now);
                world.tabs.activate(true, world.now);
                world.settle();
            }
            if quit {
                world.tabs.quit(world.now);
                world.pass(s(5));
                assert!(world.tabs.is_ready_to_quit(world.now));
            } else {
                world.tabs.close(work, world.now);
                world.pass(s(5));
                assert!(world.tabs.all().is_empty());
            }
            assert!(world.is_kept(&mine), "{wait:?} {quit}");
            assert_eq!(world.disk.content(A).unwrap(), b"abime");
        }
    }
}

/// Réparé ensuite, tel qu'il était : « Garder la mienne » n'a rien à remplacer, et la copie s'en va.
#[test]
fn garder_la_mienne_repare_un_fichier_abime() {
    let mut world = opened();
    let (work, mine) = (world.shown(), world.document());
    assert!(world.disk.other_writes(A, b"abime"));
    world.pass(s(12));
    assert_eq!(world.tabs.question(world.now), Some(Question::Conflict(work)));
    world.tabs.choose(work, Choice::Mine, world.now);
    pass(&mut world, s(3));
    assert_eq!((world.state(), world.read(A)), (State::Saved, Some(mine)));
    assert!(world.local("reprise").is_empty());
    let versions = world.local("versions");
    assert!(
        versions
            .iter()
            .any(|path| world.disk.content(path).unwrap() == b"abime")
    );
}

/// Point 6. Le fichier d'un autre onglet a disparu : son nom n'est pas libre pour autant.
#[test]
fn le_fichier_disparu_d_un_onglet_reste_le_sien() {
    let mut world = opened();
    world.disk.put(B, &bytes(small(2)));
    let first = world.shown();
    let work = world.open(B);
    world.disk.other_removes(A);
    for name in [A, "/schemas/A.KYFTOPO"] {
        world.said();
        world.tabs.save_as(work, Path::new(name), world.now);
        world.pass(s(8));
        assert_eq!(world.said(), [Notice::TakenBy("a".into())], "{name}");
        assert_eq!(world.tabs.get(work).unwrap().name(), "b");
    }
    assert!(world.disk.content(A).is_none());
    // Son propre fichier disparu, lui, se recrée : l'utilisateur vient de le demander.
    world.tabs.save_as(first, Path::new(A), world.now);
    world.pass(s(8));
    assert_eq!(world.tabs.get(first).unwrap().state(world.now), State::Saved);
    assert_eq!(world.read(A).unwrap(), small(1));
}

/// Point 6. Pareil si le réseau a un raté pendant que l'on regarde à qui est ce nom : ne pas savoir n'est pas « à personne ».
#[test]
fn un_rate_ne_donne_pas_le_fichier_disparu_a_un_autre() {
    for code in [53, 64, 1] {
        for at in 0..30 {
            let mut world = opened();
            world.disk.put(B, &bytes(small(2)));
            let work = world.open(B);
            world.disk.other_removes(A);
            world.disk.break_down(Some(Breakdown {
                at: world.disk.operations() + at,
                code,
                lasts: false,
                done_anyway: false,
            }));
            world.tabs.save_as(work, Path::new(A), world.now);
            world.pass(ms(1500));
            let name = world.tabs.get(work).unwrap().name();
            assert_eq!(name, "b", "code {code}, rang {at}");
        }
    }
}

/// Point 6. Ctrl+Maj+T pendant une vérification lente, alors qu'un autre onglet a pris le fichier.
#[test]
fn rouvrir_pendant_une_verification_ne_fait_pas_deux_onglets() {
    for (modified, wait) in [
        (false, Duration::ZERO),
        (false, ms(2500)),
        (true, Duration::ZERO),
        (true, ms(2500)),
    ] {
        let mut world = opened();
        let work = world.shown();
        world.pass(s(1));
        world.slow(s(3), ms(20));
        if modified {
            world.edit(20.0);
        }
        world.tabs.activate(false, world.now);
        world.tabs.activate(true, world.now);
        world.settle();
        world.tabs.close(work, world.now);
        world.pass(wait);
        world.tabs.open([PathBuf::from(A)]);
        world.settle();
        world.tabs.reopen(world.now);
        world.pass(s(30));
        let mine = world.tabs.all().iter();
        let mine = mine.filter(|tab| tab.keeping().path().is_some());
        assert_eq!(mine.count(), 1, "{modified} {wait:?}");
        world.check_saved();
    }
}

/// Point 7. « Enregistrer sous » pendant une écriture lente, puis fermer ou quitter : le nouveau fichier est écrit.
#[test]
fn enregistrer_sous_pendant_une_ecriture_lente_part_quand_meme() {
    for quit in [false, true] {
        for slow in [s(1), s(4)] {
            let mut world = opened();
            let work = world.shown();
            world.slow(slow, ms(20));
            world.edit(20.0);
            let _ = world.tabs.save(work, world.now);
            world.pass(ms(200));
            world.edit(20.0);
            let mine = world.document();
            world.tabs.save_as(work, Path::new(B), world.now);
            if quit {
                world.tabs.quit(world.now);
                // Sans attendre de passage : la demande n'est pas encore partie.
                assert!(!world.tabs.is_ready_to_quit(world.now));
                let mut late = false;
                world.pass_with(s(4), |world| {
                    if !late && world.tabs.is_ready_to_quit(world.now) {
                        late = true;
                        // Écrit, ou gardé pour le lancement suivant.
                        assert!(world.is_kept(&mine), "{slow:?}");
                    }
                });
                assert!(late);
            } else {
                world.tabs.close(work, world.now);
                world.pass(s(20));
                assert!(world.tabs.all().is_empty());
            }
            assert_eq!(world.read(B).unwrap(), mine, "{quit} {slow:?}");
        }
    }
}

/// Le même, vers un partage qui ne répond pas : quitter n'attend pas, et le travail revient au lancement suivant, même si son ancien
/// fichier avait tout.
#[test]
fn quitter_pendant_un_enregistrer_sous_muet_se_retrouve_ensuite() {
    for closed_before in [false, true] {
        let mut world = opened();
        let work = world.shown();
        world.edit(20.0);
        world.pass(s(3));
        let mine = world.document();
        world.mute("/partage/b.kyftopo", true);
        world
            .tabs
            .save_as(work, Path::new("/partage/b.kyftopo"), world.now);
        if closed_before {
            world.tabs.close(work, world.now);
            world.pass(s(3));
            assert!(world.tabs.all().is_empty());
        }
        world.tabs.quit(world.now);
        world.pass(s(3));
        assert!(world.tabs.is_ready_to_quit(world.now));
        let world = restarted(world);
        let found = world.tabs.leftovers();
        assert_eq!(found.len(), 1, "{closed_before}");
        assert_eq!(found[0].session.document(), &mine);
    }
}

/// Point 8. Un geste fait entre la réponse du disque et le passage suivant reste à l'écran.
#[test]
fn un_geste_entre_deux_passages_reste_a_l_ecran() {
    let mut world = opened();
    world.disk.put(A, &bytes(small(7)));
    world.at_theirs = Some(20.0);
    world.pass(s(20));
    assert!(world.at_theirs.is_none());
    assert_ne!(world.document(), small(7));
    assert_eq!(world.state(), State::Saved);
    assert_eq!(world.read(A).unwrap(), world.document());
    world.undo();
    assert_eq!(world.document(), small(7));
}

/// Points 9 et suivants. Pendant un glissement, la version d'un autre attend : l'onglet ne dit pas « enregistré ».
#[test]
fn pendant_un_glissement_rien_n_est_dit_enregistre_a_tort() {
    let mut world = opened();
    world.pass(s(1));
    drag(&mut world);
    world.disk.put(A, &bytes(small(7)));
    world.pass(s(11));
    pass(&mut world, s(20));
    assert!(world.tabs.session_mut().unwrap().cancel_drag());
    pass(&mut world, s(5));
    assert_eq!((world.state(), world.document()), (State::Saved, small(7)));
}

/// Un travail repris dont le fichier est devenu « lecture seule » : il n'y est pas, et cela se dit.
#[test]
fn repris_sur_une_lecture_seule_le_travail_n_y_est_pas() {
    let mut world = opened();
    world.weather.borrow_mut().files = Some(112);
    world.edit(20.0);
    let mine = world.document();
    world.pass(s(3));
    let mut world = restarted(world);
    let protected = FakeDress {
        read_only: true,
        ..world.disk.dress(A)
    };
    world.disk.set_dress(A, protected);
    let id = world.tabs.leftovers()[0].id;
    world.tabs.take(id, false, world.now);
    world.pass(s(5));
    assert_eq!(world.state(), State::Trouble(Trouble::Refused));
    assert!(world.tabs.shown().unwrap().keeping().has_copy());
    world.disk.set_dress(
        A,
        FakeDress {
            read_only: false,
            ..protected
        },
    );
    world.pass(s(40));
    assert_eq!((world.state(), world.read(A)), (State::Saved, Some(mine)));
}

/// Une lecture seule absente un moment, puis revenue : sa copie s'en va, et rien ne revient au lancement suivant.
#[test]
fn une_lecture_seule_revenue_ne_laisse_pas_de_reprise() {
    let mut world = opened();
    world.disk.set_dress(
        A,
        FakeDress {
            read_only: true,
            ..world.disk.dress(A)
        },
    );
    let work = world.shown();
    world.tabs.close(work, world.now);
    world.pass(s(1));
    world.open(A);
    assert!(matches!(world.state(), State::ReadOnly(_)));
    let (content, dress) = (world.disk.content(A).unwrap(), world.disk.dress(A));
    world.disk.other_removes(A);
    world.pass(s(20));
    assert!(world.is_kept(&small(1)));
    world.disk.put(A, &content);
    world.disk.set_dress(A, dress);
    world.pass(s(60));
    assert!(matches!(world.state(), State::ReadOnly(_)));
    assert!(world.local("reprise").is_empty());
}

/// Rien n'est nulle part, et chaque nouvel essai échoue : la question de fermeture reste posée, sans clignoter.
#[test]
fn la_question_de_fermeture_ne_clignote_pas() {
    for before in [ms(100), s(3)] {
        let mut world = opened();
        let work = world.shown();
        world.weather.borrow_mut().files = Some(112);
        world.weather.borrow_mut().local = Some(112);
        world.edit(20.0);
        world.pass(before);
        world.tabs.close(work, world.now);
        let mut seen = Vec::new();
        world.pass_with(s(12), |world| {
            let asks = matches!(world.tabs.question(world.now), Some(Question::Leave(_)));
            if seen.last() != Some(&asks) {
                seen.push(asks);
            }
        });
        assert_eq!(seen, [false, true], "{before:?}");
        // Le disque des reprises revient : la question s'en va, et l'onglet se ferme.
        world.weather.borrow_mut().local = None;
        world.pass(s(35));
        assert!(world.tabs.all().is_empty());
    }
}

/// Ctrl+O sur le fichier d'un onglet qui finit de se fermer : il reste.
#[test]
fn ouvrir_pendant_une_fermeture_lente_garde_l_onglet() {
    for wait in [Duration::ZERO, ms(1500), s(3)] {
        let mut world = opened();
        let work = world.shown();
        world.slow(s(1), ms(20));
        world.edit(20.0);
        let mine = world.document();
        world.tabs.close(work, world.now);
        world.pass(wait);
        world.tabs.open([PathBuf::from(A)]);
        world.pass(s(6));
        assert_eq!(world.tabs.all().len(), 1, "{wait:?}");
        assert_eq!((world.document(), world.state()), (mine, State::Saved));
    }
}

/// Un fichier rouvert dont un onglet fermé garde un travail non enregistré : c'est dit, et « Rouvrir » le rend.
#[test]
fn un_travail_ferme_en_conflit_s_annonce() {
    let mut world = opened();
    world.disk.put(A, &bytes(small(7)));
    world.edit(20.0);
    let (work, mine) = (world.shown(), world.document());
    world.pass(s(4));
    world.tabs.close(work, world.now);
    world.pass(s(5));
    // Un autre onglet fermé depuis.
    let other = world.tabs.add_from(small(3), world.now);
    world.edit(20.0);
    world.pass(s(3));
    world.tabs.close(other, world.now);
    world.pass(s(3));
    world.said();
    world.open(A);
    assert_eq!(world.said(), [Notice::Waiting("a".into())]);
    assert_eq!(world.document(), small(7));
    world.tabs.reopen(world.now);
    world.pass(s(3));
    assert_eq!((world.shown(), world.document()), (work, mine.clone()));
    assert!(world.is_kept(&mine));
}

/// Annuler, défaire, puis quitter aussitôt : rien n'est à reprendre au lancement suivant.
#[test]
fn quitter_sans_rien_a_garder_ne_laisse_pas_de_reprise() {
    // Un fichier dont l'écriture échouait, puis tout annulé.
    let mut world = opened();
    world.weather.borrow_mut().files = Some(112);
    world.edit(20.0);
    world.pass(s(3));
    world.weather.borrow_mut().files = None;
    world.undo();
    world.tabs.quit(world.now);
    world.pass(s(2));
    assert!(world.tabs.is_ready_to_quit(world.now));
    assert!(restarted(world).tabs.leftovers().is_empty());
    // Un schéma sans fichier, revenu à son point de départ.
    for quit in [false, true] {
        let mut world = World::new();
        let work = world.tabs.add_from(small(1), world.now);
        world.edit(20.0);
        world.pass(s(4));
        world.undo();
        world.pass(s(4));
        if quit {
            world.tabs.quit(world.now);
        } else {
            world.tabs.close(work, world.now);
        }
        world.pass(s(2));
        let next = restarted(world);
        assert!(
            next.tabs.leftovers().is_empty() && next.tabs.all().is_empty(),
            "{quit}"
        );
    }
}

/// La fiche d'un travail fermé par l'utilisateur le dit, que sa copie ait été écrite avant la fermeture ou pendant.
#[test]
fn la_fiche_dit_toujours_qui_a_ferme() {
    for wait in [ms(500), s(4)] {
        let mut world = opened();
        world.weather.borrow_mut().files = Some(112);
        world.edit(20.0);
        world.pass(wait);
        let work = world.shown();
        world.tabs.close(work, world.now);
        world.pass(s(6));
        let world = restarted(world);
        let found: Vec<bool> = world
            .tabs
            .leftovers()
            .iter()
            .map(|left| left.note.closed)
            .collect();
        assert_eq!(found, [true], "{wait:?}");
    }
}

/// Ctrl+S aussitôt après « Reprendre », partage absent : rien n'est dit enregistré.
#[test]
fn ctrl_s_apres_reprendre_attend_le_fichier() {
    let mut world = opened();
    world.weather.borrow_mut().files = Some(112);
    world.edit(20.0);
    world.pass(s(3));
    let mut world = restarted(world);
    let id = world.tabs.leftovers()[0].id;
    let work = world.tabs.take(id, false, world.now).unwrap();
    world.weather.borrow_mut().away = true;
    let _ = world.tabs.save(work, world.now);
    world.pass(s(3));
    assert_eq!(world.state(), State::Trouble(Trouble::Unreachable));
    assert!(world.said().is_empty());
    world.weather.borrow_mut().away = false;
    world.pass(s(3));
    assert_eq!(world.said(), [Notice::Saved("a".into())]);
}

/// Ni un nom d'utilisateur ni un dossier ne part dans un journal.
#[test]
fn les_traces_ne_montrent_pas_les_chemins() {
    let mut world = opened();
    let folder = "/schemas/dossier-de-quelqu-un";
    world.disk.make_folder(Path::new(folder)).unwrap();
    let path = PathBuf::from(folder).join("plan.kyftopo");
    let work = world.shown();
    world.tabs.save_as(work, &path, world.now);
    world.pass(s(1));
    let place = world.tabs.shown().unwrap().keeping().place().unwrap();
    let note = kyf_app::files::Note {
        path: Some(path.clone()),
        ..kyf_app::files::Note::default()
    };
    let shown = [
        format!("{place:?}"),
        format!("{note:?}"),
        format!("{:?}", Question::Replace(work, path.clone())),
        format!("{:?}", Question::Unprotected(work, path.clone())),
        format!("{:?}", kyf_app::files::Folders::under(Path::new(folder))),
        format!(
            "{:?}",
            kyf_app::files::Errand::new(work, Path::new(r"\\serveur\quelqu-un\a"))
        ),
    ];
    for shown in shown {
        assert!(!shown.contains("quelqu"), "{shown}");
    }
}

/// Deux travaux de plus que ceux que l'on regarde ne se gênent pas : le nom d'un fichier en route compte.
#[test]
fn deux_enregistrer_sous_vers_le_meme_nom() {
    let mut world = World::new();
    let one = world.tabs.add_from(small(1), world.now);
    world.edit(20.0);
    let other = world.tabs.add_from(small(2), world.now);
    world.edit(40.0);
    world.tabs.save_as(one, Path::new(C), world.now);
    world.tabs.save_as(other, Path::new(C), world.now);
    world.pass(s(3));
    let with_file = |document: &Document| world.read(C).as_ref() == Some(document);
    let all = world.tabs.all().iter();
    let mine: Vec<_> = all.filter(|tab| tab.keeping().path().is_some()).collect();
    assert_eq!(mine.len(), 1);
    assert!(with_file(mine[0].session().document()));
}

/// Une faute du programme pendant qu'un onglet se rouvre : son fichier est à lui quand même, ou à celui qui l'a pris entre-temps.
/// Jamais aux deux.
#[test]
fn une_faute_a_la_reouverture_ne_donne_pas_le_fichier_a_deux() {
    for is_taken in [false, true] {
        let fake = FakeDisk::default();
        fake.put(A, &bytes(small(1)));
        let is_broken = Rc::new(Cell::new(false));
        let broken = Rc::clone(&is_broken);
        let disk = Detour {
            disk: fake,
            before: move |_: &Path, _: Act| -> Result<(), Fault> {
                assert!(!broken.get(), "faute voulue par l'essai");
                Ok(())
            },
        };
        let mut desk = FileDesk::new(disk, "/local/versions".into(), Registry::default());
        let [first, second, third] = [(); 3].map(|()| Errand::new(Work::start(), Path::new(A)));
        let open = || FileJob::Open(A.into());
        assert!(matches!(desk.run(&first, open()), Some(FileReply::Opened(_))));
        assert!(desk.run(&first, FileJob::Hide).is_none());
        if is_taken {
            assert!(matches!(desk.run(&second, open()), Some(FileReply::Opened(_))));
        }
        is_broken.set(true);
        let reply = desk.run(&first, FileJob::Show);
        is_broken.set(false);
        let owner = if is_taken {
            assert!(matches!(reply, Some(FileReply::TakenBy(work)) if work == second.work()));
            second.work()
        } else {
            assert!(matches!(reply, Some(FileReply::Failed(_))));
            first.work()
        };
        assert!(matches!(desk.run(&third, open()), Some(FileReply::TakenBy(work)) if work == owner));
    }
}

/// « Chercher le fichier… » et « Ouvrir » ne suivent pas un nom que Windows lirait autrement : le deux-points mène à un flux caché. En
/// mémoire seulement.
#[test]
fn chercher_un_nom_a_deux_points_est_refuse() {
    let hidden = "/schemas/b.kyftopo:cache";
    let mut world = opened();
    world.disk.put(hidden, &bytes(small(7)));
    world.edit(20.0);
    world.disk.other_removes(A);
    pass(&mut world, s(8));
    let (work, mine) = (world.shown(), world.document());
    world.disk.restart();
    world.tabs.find(work, hidden.into());
    world.tabs.open([hidden.into()]);
    pass(&mut world, s(1));
    assert!(
        !world
            .disk
            .trace()
            .iter()
            .any(|(_, path)| path == Path::new(hidden))
    );
    assert_eq!((world.shown(), world.document()), (work, mine));
    assert_eq!(world.tabs.get(work).unwrap().keeping().path(), Some(Path::new(A)));
}

/// Tout annuler pendant une écriture lente : le fichier reçoit l'état d'avant l'annulation. La copie qui n'a pas pu s'écrire pendant ce
/// temps reste à refaire, et « Non gardé » se dit si le fichier tombe en panne à son tour.
#[test]
fn annuler_pendant_une_ecriture_garde_la_copie_a_refaire() {
    let mut world = opened();
    world.pass(s(1));
    world.slow(s(6), ms(20));
    world.edit(20.0);
    world.pass(s(3));
    world.undo();
    let mine = world.document();
    world.weather.borrow_mut().local = Some(112);
    world.pass(s(3));
    assert_ne!(world.read(A).unwrap(), mine);
    world.weather.borrow_mut().away = true;
    world.pass(s(12));
    assert_eq!(world.state(), State::Unkept);
    world.weather.borrow_mut().local = None;
    world.pass(s(20));
    assert!(world.is_kept(&mine));
}

/// « Prendre celle du disque », puis tout annuler avant qu'elle n'arrive : le fichier a toujours l'autre contenu, et rien ne dit le
/// contraire en attendant. Il se relit ensuite, puisque plus rien n'a changé ici.
#[test]
fn annuler_pendant_que_celle_du_disque_arrive_n_enregistre_rien() {
    let mut world = opened();
    let work = world.shown();
    world.disk.put(A, &bytes(small(7)));
    world.edit(20.0);
    pass(&mut world, s(3));
    world.slow(ms(500), ms(20));
    world.tabs.choose(work, Choice::Theirs, world.now);
    pass(&mut world, ms(100));
    world.undo();
    pass(&mut world, s(10));
    assert_eq!((world.state(), world.document()), (State::Saved, small(7)));
}

/// Un onglet qui arrive pendant la fermeture se ferme aussi : même si son partage ne répond plus, kyfTopo finit par quitter.
#[test]
fn un_onglet_arrive_pendant_la_fermeture_ne_la_retient_pas() {
    const FAR: &str = "/partage/loin.kyftopo";
    for how in ["rouvert", "ouvert", "modifié"] {
        let mut world = opened();
        world.disk.put(FAR, &bytes(small(3)));
        if how == "rouvert" {
            let far = world.open(FAR);
            world.tabs.close(far, world.now);
            pass(&mut world, s(1));
        }
        world.slow(ms(1800), ms(20));
        world.edit(20.0);
        world.tabs.quit(world.now);
        pass(&mut world, ms(20));
        world.slow(ms(20), ms(20));
        if how == "rouvert" {
            world.tabs.reopen(world.now);
        } else {
            world.tabs.open([PathBuf::from(FAR)]);
        }
        pass(&mut world, ms(50));
        assert_eq!(world.tabs.all().len(), 2, "{how}");
        world.mute(FAR, true);
        if how != "ouvert" {
            world.edit(40.0);
        }
        let work = world.document();
        let start = world.now;
        while !world.tabs.is_ready_to_quit(world.now) {
            pass(&mut world, ms(100));
            assert!(world.now - start < s(10), "{how} : la fermeture ne finit pas");
        }
        assert!(world.is_kept(&work), "{how}");
    }
}
