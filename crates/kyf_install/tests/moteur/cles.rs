//! Les clés du registre qui en contiennent d'autres, et que kyfTopo crée si elles manquent (`…\Uninstall`, `Applications`, `.drawio`…) :
//! aucune ne doit rester après lui, et aucune de celles qui étaient là ne doit partir. Ici le compte est neuf : elles manquent toutes.

use crate::faux_disque::{Breakdown, When};
use crate::faux_systeme::{World, home};
use crate::installer::vanish;
use crate::{NEW, OLD, everything, install, remove, usual};
use kyf_install::{Data, Fate, Flow, Machine, Order, Situation, Stop};
use std::cell::Cell;
use std::collections::BTreeSet;
use std::path::Path;
use std::rc::Rc;

const LIST: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";
/// Celles qui ne portent pas notre nom.
const SHARED: [&str; 8] = [
    LIST,
    r"Software\Classes\Applications",
    r"Software\Classes\.kyftopo",
    r"Software\Classes\.kyftopo\OpenWithProgids",
    r"Software\Classes\.drawio",
    r"Software\Classes\.drawio\OpenWithProgids",
    r"Software\Classes\.vsdx",
    r"Software\Classes\.vsdx\OpenWithProgids",
];

/// Et qui ne sont pas non plus à nos fichiers : d'autres programmes s'en servent.
const COMMON: [&str; 6] = [
    LIST,
    r"Software\Classes\Applications",
    r"Software\Classes\.drawio",
    r"Software\Classes\.drawio\OpenWithProgids",
    r"Software\Classes\.vsdx",
    r"Software\Classes\.vsdx\OpenWithProgids",
];

/// Un compte neuf : ni draw.io, ni Visio, ni un autre programme installé. `is_old` : kyfTopo y est déjà.
fn bare(is_old: bool) -> World {
    let world = World::new();
    {
        let mut state = world.machine.state.borrow_mut();
        state.values.clear();
        state.keys.clear();
    }
    // Chaque compte y a déjà quelque chose.
    world.machine.make_key(r"Software\Classes\Autre");
    world
        .machine
        .make_key(r"Software\Microsoft\Windows\CurrentVersion");
    if is_old {
        install(&world, &OLD, &everything()).unwrap();
    }
    world.disk.restart();
    world
}

fn keys(world: &World) -> BTreeSet<String> {
    world.machine.state.borrow().keys.clone()
}

fn list() -> BTreeSet<String> {
    BTreeSet::from([LIST.to_owned()])
}

/// Tout part, de ce poste ou d'une copie. Jamais installé, il n'y a rien à retirer.
#[track_caller]
fn leaves(world: &World, when: &str) -> BTreeSet<String> {
    match remove(world, Fate::Keep) {
        Ok(_) | Err(Stop::NotInstalled) => {}
        Err(stop) => panic!("{when} {stop:?}"),
    }
    keys(world)
}

/// Combien d'opérations pour ce travail.
fn count(is_old: bool, work: impl Fn(&World)) -> usize {
    let world = bare(is_old);
    work(&world);
    world.disk.operations()
}

fn chosen() -> Order {
    let folder = crate::faux_systeme::path(&["Outils", "kyfTopo"]);
    Order {
        folder: Some(folder.to_string_lossy().into_owned()),
        ..everything()
    }
}

/// Une seule coupure laisse quelque chose : dans un dossier choisi, entre la clé de kyfTopo et sa première valeur, puis refaite ailleurs.
/// Plus rien ne dit alors que la clé qui la contient, vide, est de nous.
#[test]
fn une_installation_coupee_ne_laisse_aucune_cle() {
    let before = keys(&bare(false));
    let mut left_over = BTreeSet::new();
    for order in [everything(), chosen()] {
        for is_old in [false, true] {
            for at in 0..count(is_old, |world| drop(install(world, &NEW, &order))) {
                for moment in [When::Before(at), When::During(at)] {
                    let when = format!("{is_old} {moment:?} {:?}", order.folder);
                    let world = bare(is_old);
                    world.disk.crash(moment);
                    let _ = install(&world, &NEW, &order);
                    for after in world.after_reboot() {
                        // Relancée là où elle est, ou sans rien choisir. Puis retirée, d'où qu'elle soit.
                        let done = install(&after, &NEW, &everything()).unwrap();
                        let folder = done.program.parent().unwrap().to_string_lossy().into_owned();
                        let removed = after.engine().remove(&folder, Fate::Keep, &mut |_| {});
                        assert!(removed.is_ok(), "{when} {removed:?}");
                        let left = keys(&after);
                        if Some(&folder) != order.folder.as_ref()
                            && order.folder.is_some()
                            && left.contains(LIST)
                        {
                            assert_eq!(left, &before | &list(), "{when}, refaite ailleurs puis retirée");
                            left_over.insert((is_old, at));
                        } else {
                            assert_eq!(left, before, "{when}, réparée puis retirée");
                        }
                    }
                    if order.folder.is_none() {
                        for after in world.after_reboot() {
                            let left = leaves(&after, &when);
                            assert_eq!(left, before, "{when}, retirée aussitôt");
                        }
                    }
                }
            }
        }
    }
    // Avant une opération, ou à la fin de celle d'avant : le même instant.
    assert!(left_over.len() <= 2, "{left_over:?}");
}

/// Annulée, ou en panne : ce qui est remis l'est aussi dans le registre.
#[test]
fn une_installation_annulee_ou_ratee_ne_laisse_aucune_cle() {
    for is_old in [false, true] {
        let before = keys(&bare(is_old));
        let most = count(is_old, |world| drop(install(world, &NEW, &everything())));
        for at in 0..most {
            let world = bare(is_old);
            let done = world.engine().install(&NEW, &everything(), &mut |_| {
                if world.disk.operations() > at {
                    Flow::Cancel
                } else {
                    Flow::Go
                }
            });
            if done.is_err() {
                assert_eq!(keys(&world), before, "annulée {at}");
            }
            let world = bare(is_old);
            world.disk.break_down(Some(Breakdown {
                at,
                code: 112,
                lasts: false,
                done_anyway: false,
            }));
            if install(&world, &NEW, &everything()).is_err() {
                assert_eq!(keys(&world), before, "ratée {at} {:?}", world.disk.trace()[at]);
            }
        }
    }
}

/// Une coupure à la toute fin laisse une clé vide : l'inventaire est déjà effacé, et plus rien ne dit que nous avions créé celle qui
/// contient la clé de kyfTopo.
#[test]
fn un_retrait_coupe_ne_laisse_au_pire_que_la_derniere_cle() {
    let before = keys(&bare(false));
    let mut left_over = 0;
    for at in 0..count(true, |world| drop(remove(world, Fate::Keep))) {
        for moment in [When::Before(at), When::During(at)] {
            let world = bare(true);
            world.disk.crash(moment);
            let _ = remove(&world, Fate::Keep);
            let has_inventory = world.content(&usual().join("installation.txt")).is_some();
            let is_late = !has_inventory && keys(&world).contains(LIST);
            for after in world.after_reboot() {
                let left = leaves(&after, &format!("{moment:?}"));
                if is_late {
                    assert_eq!(left, &before | &list(), "{moment:?}");
                } else {
                    assert_eq!(left, before, "{moment:?}");
                }
            }
            left_over += usize::from(is_late);
        }
    }
    println!(
        "{left_over} sur {}",
        2 * count(true, |world| drop(remove(world, Fate::Keep)))
    );
    assert!(left_over > 0);
}

/// Un autre programme retire une clé vide pendant que kyfTopo s'installe : c'est alors kyfTopo qui la crée, et il doit le savoir.
#[test]
fn une_cle_disparue_en_route_est_a_nous() {
    let mut unseen = 0;
    for shared in SHARED {
        let start = || {
            let world = bare(false);
            world.machine.make_key(shared);
            world.disk.restart();
            world
        };
        for at in 0..count(false, |world| drop(install(world, &NEW, &everything()))) {
            for cut in [None, Some(at + 1), Some(at + 3), Some(at + 9)] {
                let world = start();
                let is_gone = Rc::new(Cell::new(false));
                let (machine, said) = (world.machine.clone(), is_gone.clone());
                world.disk.event(When::Before(at), move |_| {
                    said.set(machine.drop_empty_key(shared))
                });
                if let Some(cut) = cut {
                    world.disk.crash(When::Before(cut));
                }
                let done = install(&world, &NEW, &everything());
                let trace = world.disk.trace();
                let world = if cut.is_some() {
                    world.after_reboot().pop().unwrap()
                } else {
                    assert!(done.is_ok(), "{done:?}");
                    world
                };
                let left = leaves(&world, shared);
                // Vide et toujours là, elle y était avant nous.
                let is_left = left.contains(shared);
                // Entre le dernier regard et sa création : rien ne peut le voir.
                let mut next = trace.iter().skip(at).map(|(_, path)| path.file_name().unwrap());
                let is_unseen = next
                    .find(|name| *name != "has_key")
                    .is_some_and(|name| name == "create_key");
                if is_gone.get() && is_left && is_unseen {
                    unseen += 1;
                } else {
                    assert_eq!(is_left, !is_gone.get(), "{shared} {at} {cut:?}");
                }
            }
        }
    }
    println!("{unseen} sans regard possible");
}

/// Un autre programme crée une clé avant nous : elle est à lui, sauf si elle manquait encore quand nous l'avons noté.
#[test]
fn une_cle_apparue_en_route_ne_trompe_que_sur_une_cle_vide() {
    for shared in SHARED {
        for at in 0..count(false, |world| drop(install(world, &NEW, &everything()))) {
            let world = bare(false);
            let machine = world.machine.clone();
            world
                .disk
                .event(When::Before(at), move |_| machine.make_key(shared));
            install(&world, &NEW, &everything()).unwrap();
            let text = world.content(&usual().join("installation.txt")).unwrap();
            let is_noted = String::from_utf8(text)
                .unwrap()
                .contains(&format!("cle {shared}\n"));
            assert_eq!(
                leaves(&world, shared).contains(shared),
                !is_noted,
                "{shared} {at}"
            );
            // Un programme installé entre-temps garde la sienne.
            let world = bare(false);
            let (machine, other) = (world.machine.clone(), format!(r"{shared}\Autre"));
            let key = other.clone();
            world
                .disk
                .event(When::Before(at), move |_| machine.make_key(&key));
            install(&world, &NEW, &everything()).unwrap();
            assert!(leaves(&world, shared).contains(&other), "{shared} {at}");
        }
    }
}

/// Ce qu'a montré un contrôle chez GitHub : l'inventaire suivant perd une ligne. Il suffit qu'un autre programme occupe la clé à l'instant
/// où nous la retirons. Elle lui revient, et elle reste, vide, quand il la quitte.
#[test]
fn une_cle_occupee_un_instant_pendant_le_retrait_reste() {
    let other = format!(r"{LIST}\Autre");
    let mut lost = Vec::new();
    let most = count(true, |world| drop(remove(world, Fate::Keep)));
    for at in 0..most {
        let world = bare(true);
        let (machine, key) = (world.machine.clone(), other.clone());
        world
            .disk
            .event(When::Before(at), move |_| machine.make_key(&key));
        let (machine, key) = (world.machine.clone(), other.clone());
        world.disk.event(When::Before(at + 1), move |_| {
            machine.drop_empty_key(&key);
        });
        remove(&world, Fate::Keep).unwrap();
        world.machine.drop_empty_key(&other);
        if world.machine.has_key(LIST).unwrap() {
            install(&world, &NEW, &everything()).unwrap();
            let text = world.content(&usual().join("installation.txt")).unwrap();
            assert!(
                !String::from_utf8(text)
                    .unwrap()
                    .contains(&format!("cle {LIST}\n"))
            );
            lost.push(at);
        }
    }
    println!("{lost:?} sur {most}");
    assert!(!lost.is_empty());
}

/// Un compte où ces clés étaient là avant nous, vides.
fn bare_with(shared: &[&str]) -> World {
    let world = bare(false);
    for key in shared {
        world.machine.make_key(key);
    }
    world.disk.restart();
    world
}

/// Ce qu'a montré un second contrôle chez GitHub : l'inventaire perdu, le retrait enlevait `Uninstall`, vide mais là avant nous.
#[test]
fn sans_inventaire_une_cle_commune_d_avant_nous_reste() {
    let folder = chosen().folder.unwrap();
    for start in [bare as fn(bool) -> World, |_| bare_with(&COMMON)] {
        // Le dossier effacé à la main, puis kyfTopo installé ailleurs.
        let moved = start(false);
        let before = keys(&moved);
        install(&moved, &OLD, &chosen()).unwrap();
        vanish(&moved, Path::new(&folder));
        assert_eq!(
            install(&moved, &NEW, &everything()).unwrap().before,
            Situation::Gone
        );
        // L'inventaire abîmé.
        let damaged = start(false);
        install(&damaged, &OLD, &everything()).unwrap();
        damaged.put(&usual().join("installation.txt"), b"abime");
        for (world, when) in [(moved, "dossier perdu"), (damaged, "inventaire abîmé")] {
            let left = leaves(&world, when);
            assert!(left.is_superset(&before), "{when} {left:?}");
            // Celles que nous avions créées peuvent rester, vides ; aucune ne porte notre nom.
            for key in left.difference(&before) {
                assert!(COMMON.contains(&key.as_str()), "{when} {key}");
                let state = world.machine.state.borrow();
                assert!(!state.values.keys().any(|(one, _)| one == key), "{when} {key}");
            }
        }
    }
}

/// Coupée n'importe où, refaite là ou ailleurs, puis retirée : aucune de celles qui étaient là ne part.
#[test]
fn une_coupure_n_emporte_aucune_cle_d_avant_nous() {
    let before = keys(&bare_with(&SHARED));
    for order in [everything(), chosen()] {
        let whole = bare_with(&SHARED);
        install(&whole, &NEW, &order).unwrap();
        for at in 0..whole.disk.operations() {
            let world = bare_with(&SHARED);
            world.disk.crash(When::During(at));
            let _ = install(&world, &NEW, &order);
            for after in world.after_reboot() {
                let done = install(&after, &NEW, &everything()).unwrap();
                let folder = done.program.parent().unwrap().to_string_lossy().into_owned();
                after.engine().remove(&folder, Fate::Keep, &mut |_| {}).unwrap();
                assert_eq!(keys(&after), before, "{at} {:?}", order.folder);
            }
        }
    }
}

/// Une valeur d'un autre, dans une clé que nous avons créée : elle reste, avec sa clé.
#[test]
fn une_cle_que_nous_avons_creee_et_qui_sert_reste() {
    for shared in SHARED {
        let world = bare(true);
        world
            .machine
            .set_value(shared, "Autre", &Data::text("a garder"))
            .unwrap();
        assert!(leaves(&world, shared).contains(shared));
        assert_eq!(world.value(shared, "Autre").unwrap(), "a garder");
    }
    assert!(usual().starts_with(home()));
}
