//! Une panne ou une coupure à chaque opération, l'une après l'autre.

use crate::faux_disque::{Breakdown, When};
use crate::faux_systeme::{Photo, World, native};
use crate::{NEW, OLD, everything, install, remove, usual};
use kyf_install::{Fate, Flow, Item, Kept, Object, Package, Stop};
use std::path::{Path, PathBuf};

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
                    if let Stop::Failed(failure) = &stop {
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

/// Les fichiers inconnus d'un essai : où ils étaient, ce qu'ils contiennent, et ce que le rapport en dira.
struct Strangers(Vec<(PathBuf, Vec<u8>, Option<Object>)>);

/// Le poste avant : rien, l'ancienne version, ou une installation coupée au milieu. Chaque nom de kyfTopo y est pris par un inconnu ; une
/// fois sur deux, l'inventaire aussi.
fn crowded(is_update: bool) -> (World, Strangers) {
    let world = start(is_update);
    let mut names: Vec<_> = Item::ALL
        .map(|item| (item.name(), Some(Object::File(item))))
        .into();
    if !is_update {
        names.push(("installation.txt", Some(Object::Inventory)));
    }
    let mut strangers: Vec<_> = names
        .into_iter()
        .map(|(name, object)| {
            (
                usual().join(name),
                format!("inconnu, {name}").into_bytes(),
                object,
            )
        })
        .collect();
    // Gardé à côté par une installation d'avant, et un fichier d'ailleurs.
    let before = usual().join("mis-de-cote-a1b2c3-kyftopo.exe");
    strangers.push((before, b"inconnu d'avant".to_vec(), None));
    let desktop = crate::faux_systeme::places().desktop.join("kyfTopo.lnk");
    strangers.push((desktop, b"vers C:\\Autre\\autre.exe".to_vec(), None));
    for (path, bytes, _) in &strangers {
        world.put(path, bytes);
    }
    world.disk.restart();
    (world, Strangers(strangers))
}

impl Strangers {
    /// Chacun existe encore une fois, octet pour octet. S'il n'est plus à sa place, le rapport le nomme. Aucun rapport : le programme a été
    /// coupé.
    #[track_caller]
    fn survive(&self, world: &World, said: Option<&[Object]>, when: &str) {
        let names: Vec<PathBuf> = world.disk.names().into_iter().map(PathBuf::from).collect();
        for (path, bytes, object) in &self.0 {
            let holders: Vec<_> = names
                .iter()
                .filter(|name| world.content_of(name).as_ref() == Some(bytes))
                .collect();
            assert_eq!(holders.len(), 1, "{when} : {} {holders:?}", path.display());
            if world.content(path).as_ref() != Some(bytes)
                && let Some(said) = said
            {
                assert!(
                    said.contains(&object.unwrap()),
                    "{when} : {} {said:?}",
                    path.display()
                );
            }
        }
    }
}

/// Ce que dit le rapport de ce qui est gardé à côté.
fn said(done: &Result<kyf_install::Installed, Stop>) -> Vec<Object> {
    match done {
        Ok(done) => {
            let aside = |kept: &Kept| match kept {
                Kept::Aside(object) => Some(*object),
                _ => None,
            };
            done.kept.iter().filter_map(aside).collect()
        }
        Err(Stop::Failed(failure)) => failure.aside.clone(),
        Err(_) => Vec::new(),
    }
}

fn steps(is_update: bool) -> usize {
    let (world, strangers) = crowded(is_update);
    let done = install(&world, &NEW, &everything());
    strangers.survive(&world, Some(&said(&done)), "tout va bien");
    done.unwrap();
    world.disk.operations()
}

/// Rien d'inconnu ne se perd : ni une panne, brève ou qui dure, ni une opération faite et annoncée ratée.
#[test]
fn rien_d_inconnu_ne_se_perd_dans_une_panne() {
    for is_update in [false, true] {
        for at in 0..steps(is_update) {
            for (code, lasts, done_anyway) in [
                (112, false, false),
                (112, true, false),
                (5, true, false),
                (32, true, false),
                (112, false, true),
                (112, true, true),
            ] {
                let (world, strangers) = crowded(is_update);
                world.disk.break_down(Some(Breakdown {
                    at,
                    code,
                    lasts,
                    done_anyway,
                }));
                let done = install(&world, &NEW, &everything());
                let when = format!(
                    "{is_update} {at} {code} {lasts} {done_anyway} {:?}",
                    world.disk.trace()[at]
                );
                world.disk.break_down(None);
                strangers.survive(&world, Some(&said(&done)), &when);
                // Relancé, ou retiré.
                let other = world.after_reboot().remove(0);
                let _ = remove(&other, Fate::Keep);
                strangers.survive(&other, None, &when);
                let done = install(&world, &NEW, &everything());
                strangers.survive(&world, Some(&said(&done)), &when);
                done.unwrap();
            }
        }
    }
}

/// Ni une coupure, ni une deuxième pendant la reprise. Aucune n'ajoute de copie, et la reprise nomme ce qu'elle trouve gardé à côté.
#[test]
fn rien_d_inconnu_ne_se_perd_dans_une_coupure() {
    for is_update in [false, true] {
        for at in 0..steps(is_update) {
            for when in [When::Before(at), When::During(at)] {
                let (world, strangers) = crowded(is_update);
                world.disk.crash(when);
                let _ = install(&world, &NEW, &everything());
                for after in world.after_reboot() {
                    strangers.survive(&after, None, &format!("{when:?}"));
                    for again in [at / 2, at] {
                        let twice = after.after_reboot().remove(0);
                        twice.disk.crash(When::During(again));
                        let _ = install(&twice, &NEW, &everything());
                        let twice = twice.after_reboot().remove(0);
                        strangers.survive(&twice, None, &format!("{when:?} {again}"));
                        let _ = remove(&twice, Fate::Keep);
                        strangers.survive(&twice, None, &format!("{when:?} {again}, retrait"));
                    }
                    let done = install(&after, &NEW, &everything());
                    strangers.survive(&after, Some(&said(&done)), &format!("{when:?}, repris"));
                    done.unwrap();
                }
            }
        }
    }
}

/// Ni un antivirus qui tient les fichiers, ni quelqu'un qui en remplace un, puis « Annuler ».
#[test]
fn rien_d_inconnu_ne_se_perd_si_un_autre_s_en_mele() {
    for is_update in [false, true] {
        for at in 0..steps(is_update) {
            let (world, strangers) = crowded(is_update);
            world.disk.event(When::After(at), |disk| {
                for name in disk.names() {
                    let name = native(Path::new(&name));
                    if name.starts_with(usual()) {
                        disk.hold(name.to_str().unwrap(), true);
                    }
                }
            });
            let done = world.engine().install(&NEW, &everything(), &mut |_| {
                if world.disk.operations() > at {
                    Flow::Cancel
                } else {
                    Flow::Go
                }
            });
            strangers.survive(&world, Some(&said(&done)), &format!("tenu {at}"));
            // Lâchés, puis relancé.
            for name in world.disk.names() {
                let name = native(Path::new(&name));
                world.disk.hold(name.to_str().unwrap(), false);
            }
            let done = install(&world, &NEW, &everything());
            strangers.survive(&world, Some(&said(&done)), &format!("lâché {at}"));
            done.unwrap();
        }
        // À chaque avancée, un nouveau venu prend la place du programme.
        for rank in 0..8 {
            for cancels in [false, true] {
                let (world, mut strangers) = crowded(is_update);
                let (program, mut seen) = (usual().join("kyftopo.exe"), 0);
                let was = world.content(&program).unwrap();
                let mut is_replaced = false;
                let done = world.engine().install(&NEW, &everything(), &mut |_| {
                    seen += 1;
                    if seen == rank + 1 {
                        is_replaced = world.content(&program) == Some(was.clone());
                        world.disk.other_removes(program.to_str().unwrap());
                        world.put(&program, b"nouveau venu");
                    }
                    if cancels && seen > rank {
                        Flow::Cancel
                    } else {
                        Flow::Go
                    }
                });
                // Le premier a été remplacé là où il était : ce n'est plus à nous de le garder.
                strangers.0.retain(|(path, ..)| !is_replaced || *path != program);
                strangers.0.push((
                    program,
                    b"nouveau venu".to_vec(),
                    Some(Object::File(Item::Program)),
                ));
                strangers.survive(&world, Some(&said(&done)), &format!("remplacé {rank} {cancels}"));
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
