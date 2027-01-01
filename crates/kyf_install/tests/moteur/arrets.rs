//! Une panne ou une coupure à chaque opération, l'une après l'autre.

use crate::faux_disque::{Breakdown, When};
use crate::faux_systeme::{Photo, World};
use crate::{NEW, OLD, everything, install, remove};
use kyf_install::{Fate, Package, Stop};
use kyf_storage::Disk;

/// Le poste avant, et ce que l'on y installe.
fn cases() -> [(bool, &'static Package<'static>); 2] {
    [(false, &OLD), (true, &NEW)]
}

fn start(is_update: bool) -> World {
    let world = World::new();
    if is_update {
        install(&world, &OLD, &everything()).unwrap();
    }
    world.disk.restart();
    world
}

/// Le poste quand tout va bien.
fn finished(package: &Package<'_>) -> Photo {
    let world = World::new();
    install(&world, package, &everything()).unwrap();
    sorted(&world)
}

/// L'inventaire d'une réparation nomme les mêmes clés, dans un autre ordre peut-être.
fn sorted(world: &World) -> Photo {
    let path = crate::usual().join("installation.txt");
    if let Some(bytes) = world.content(&path) {
        let text = String::from_utf8(bytes).unwrap();
        let mut lines: Vec<&str> = text.lines().collect();
        lines.sort_unstable();
        world.put(&path, lines.join("\n").as_bytes());
    }
    world.photo()
}

fn operations(is_update: bool, package: &Package<'_>) -> usize {
    let world = start(is_update);
    install(&world, package, &everything()).unwrap();
    world.disk.operations()
}

#[test]
fn une_panne_a_chaque_operation_remet_tout() {
    for (is_update, package) in cases() {
        let before = start(is_update).photo();
        let good = finished(package);
        // 112 : disque plein. 5 : accès refusé. Le second passe parfois au nouvel essai.
        for (code, at) in [112, 5]
            .into_iter()
            .flat_map(|code| (0..operations(is_update, package)).map(move |at| (code, at)))
        {
            let world = start(is_update);
            world.disk.break_down(Some(Breakdown {
                at,
                code,
                lasts: false,
                done_anyway: false,
            }));
            let done = install(&world, package, &everything());
            let operation = world.disk.trace()[at].clone();
            match done {
                // Une copie de l'ancienne version résiste : l'installation suivante, ou le retrait, l'emporte.
                Ok(_) if ["remove", "erase"].contains(&operation.0) => {
                    install(&world, package, &everything()).unwrap();
                    assert_eq!(sorted(&world), good, "{at}");
                }
                Ok(done) if done.kept.is_empty() => assert_eq!(sorted(&world), good, "{at} {operation:?}"),
                // Un raccourci manque, et le dit.
                Ok(_) => {}
                Err(stop) => {
                    if let Stop::Failed(failure) = stop {
                        assert!(failure.is_restored, "{at} {operation:?} {failure}");
                    }
                    assert_eq!(world.photo(), before, "{at} {operation:?} {stop:?}");
                }
            }
        }
    }
}

/// Un accès refusé qui dure : au pire, l'ancienne version et le message disent ce qui manque. Jamais un programme à moitié écrit.
#[test]
fn une_panne_qui_dure_ne_laisse_jamais_un_programme_abime() {
    for (is_update, package) in cases() {
        for at in 0..operations(is_update, package) {
            let world = start(is_update);
            let before = world.photo();
            world.disk.break_down(Some(Breakdown {
                at,
                code: 112,
                lasts: true,
                done_anyway: false,
            }));
            let done = install(&world, package, &everything());
            let program = world.content(&crate::usual().join("kyftopo.exe"));
            assert!(
                [None, Some(OLD.program.to_vec()), Some(NEW.program.to_vec())].contains(&program),
                "{at}"
            );
            if let Err(Stop::Failed(failure)) = done
                && failure.is_restored
            {
                assert_eq!(world.photo(), before, "{at} {failure}");
            }
            // Le disque rendu, le retrait enlève tout ce qui a pu rester, et relancer répare.
            world.disk.break_down(None);
            let other = world.after_reboot().remove(0);
            match remove(&other, Fate::Keep) {
                Ok(_) => assert_eq!(other.photo(), World::new().photo(), "{at}"),
                // Rien n'a pu se poser, pas même l'inventaire : au pire un temporaire, que l'installation suivante retire.
                Err(Stop::NotInstalled) => {
                    for name in ["kyftopo.exe", "desinstaller.exe", "AVIS-DE-LICENCE.txt"] {
                        assert_eq!(other.content(&crate::usual().join(name)), None, "{at}");
                    }
                }
                Err(stop) => panic!("{at} {stop:?}"),
            }
            install(&world, package, &everything()).unwrap();
            assert_eq!(
                world.content(&crate::usual().join("kyftopo.exe")).unwrap(),
                package.program
            );
        }
    }
}

#[test]
fn une_coupure_a_chaque_operation_se_repare_ou_se_retire() {
    for (is_update, package) in cases() {
        let clean = World::new().photo();
        let good = finished(package);
        for at in 0..operations(is_update, package) {
            for when in [When::Before(at), When::During(at)] {
                let world = start(is_update);
                world.disk.crash(when);
                // Coupée pendant le dernier ménage, elle a déjà réussi.
                let _ = install(&world, package, &everything());
                for after in world.after_reboot() {
                    let program = after.content(&crate::usual().join("kyftopo.exe"));
                    let whole = [None, Some(OLD.program.to_vec()), Some(NEW.program.to_vec())];
                    assert!(whole.contains(&program), "{when:?}");
                    // Le retirer, sur une copie du même poste. Rien n'y est encore, ou rien n'y reste.
                    let other = after.after_reboot().remove(0);
                    let is_bare = matches!(remove(&other, Fate::Keep), Err(Stop::NotInstalled));
                    if !is_bare {
                        assert_eq!(other.photo(), clean, "{when:?}");
                    }
                    let done = install(&after, package, &everything());
                    assert!(done.is_ok(), "{when:?} {done:?}");
                    assert_eq!(sorted(&after), good, "{when:?}");
                }
            }
        }
    }
}

/// Un fichier qui n'est pas à nous porte l'un de nos noms : ni une panne, ni une coupure, ni la reprise ne le perdent.
#[test]
fn ce_qui_n_est_pas_a_nous_survit_a_chaque_coupure() {
    let prepare = || {
        let world = start(true);
        world.put(&crate::usual().join("AVIS-DE-LICENCE.txt"), b"a quelqu'un");
        world.disk.restart();
        world
    };
    let is_there = |world: &World| {
        let folder = crate::usual();
        let entries = world.disk.list(&folder).unwrap();
        let mut bytes = entries
            .iter()
            .map(|entry| world.content(&folder.join(&entry.name)));
        bytes.any(|bytes| bytes.as_deref() == Some(b"a quelqu'un"))
    };
    let world = prepare();
    install(&world, &NEW, &everything()).unwrap();
    for at in 0..world.disk.operations() {
        let world = prepare();
        world.disk.break_down(Some(Breakdown {
            at,
            code: 112,
            lasts: false,
            done_anyway: false,
        }));
        let _ = install(&world, &NEW, &everything());
        assert!(is_there(&world), "{at}");
        for when in [When::Before(at), When::During(at)] {
            let world = prepare();
            world.disk.crash(when);
            let _ = install(&world, &NEW, &everything());
            for after in world.after_reboot() {
                assert!(is_there(&after), "{when:?}");
                install(&after, &NEW, &everything()).unwrap();
                assert!(is_there(&after), "{when:?}");
            }
        }
    }
}

#[test]
fn une_coupure_pendant_le_retrait_se_finit() {
    let clean = World::new().photo();
    let world = start(true);
    remove(&world, Fate::Keep).unwrap();
    for at in 0..world.disk.operations() {
        for when in [When::Before(at), When::During(at)] {
            let world = start(true);
            world.disk.crash(when);
            let _ = remove(&world, Fate::Keep);
            for after in world.after_reboot() {
                let other = after.after_reboot().remove(0);
                match remove(&other, Fate::Keep) {
                    Ok(_) | Err(Stop::NotInstalled) => assert_eq!(other.photo(), clean, "{when:?}"),
                    Err(stop) => panic!("{when:?} {stop:?}"),
                }
                // Ou le remettre.
                install(&after, &NEW, &everything()).unwrap();
                assert_eq!(
                    after.content(&crate::usual().join("kyftopo.exe")).unwrap(),
                    NEW.program
                );
            }
        }
    }
}

/// Un octet changé sur le disque entre l'écriture et la relecture : l'ancienne version reste.
#[test]
fn un_octet_change_arrete_tout() {
    let count = operations(true, &NEW);
    let mut caught = 0;
    for at in 0..count {
        let world = start(true);
        let before = world.photo();
        world.disk.event(When::After(at), |disk| {
            let (name, path) = disk.trace().last().unwrap().clone();
            if name == "flush" && path.extension().is_some_and(|end| end == "tmp") {
                disk.other_writes(path.to_str().unwrap(), b"autre chose");
            }
        });
        if let Err(stop) = install(&world, &NEW, &everything()) {
            let Stop::Failed(failure) = stop else {
                panic!("{stop:?}")
            };
            assert!(
                failure.is_restored && failure.error.code() == "STO-006",
                "{failure}"
            );
            assert_eq!(world.photo(), before);
            caught += 1;
        }
    }
    // L'inventaire, trois fichiers neufs, trois copies, et l'inventaire final.
    assert_eq!(caught, 8);
}
