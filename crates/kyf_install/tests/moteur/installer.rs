//! Ce que fait une installation, et ce qu'elle refuse.

use crate::faux_disque::{Breakdown, When};
use crate::faux_systeme::{World, home, native, path, places};
use crate::{NEW, OLD, everything, install, remove, usual};
use kyf_install::{
    Choices, Data, Fate, Flow, Item, Kept, Machine, Object, Order, Others, Progress, Refusal, Situation,
    Step, Stop, Version,
};
use kyf_storage::Disk;
use std::cell::RefCell;
use std::path::{Path, PathBuf};

const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\kyfTopo";

fn at(folder: &Path) -> Order {
    Order {
        folder: Some(folder.to_string_lossy().into_owned()),
        ..Order::default()
    }
}

#[test]
fn une_premiere_installation_pose_tout() {
    let world = World::new();
    let survey = world.engine().survey(&OLD, &everything()).unwrap();
    assert_eq!((survey.situation, &survey.folder), (Situation::Fresh, &usual()));
    assert!(!survey.is_open && survey.needed > OLD.size());
    let done = install(&world, &OLD, &everything()).unwrap();
    assert_eq!((done.kept, done.before), (vec![], Situation::Fresh));
    assert_eq!(done.program, usual().join("kyftopo.exe"));
    for (name, bytes) in [
        ("desinstaller.exe", OLD.uninstaller),
        ("AVIS-DE-LICENCE.txt", OLD.notices),
        ("kyftopo.exe", OLD.program),
    ] {
        assert_eq!(world.content(&usual().join(name)).unwrap(), bytes, "{name}");
    }
    for folder in [places().start_menu, places().desktop] {
        let target = world.machine.shortcut_target(&folder.join("kyfTopo.lnk"));
        assert_eq!(target, Some(usual().join("kyftopo.exe")));
    }
    assert_eq!(world.value(UNINSTALL, "DisplayVersion").unwrap(), "0.1.0");
    assert_eq!(
        world.value(r"Software\Classes\.kyftopo", "").unwrap(),
        "kyfTopo.Schema.1"
    );
    // Ni draw.io ni Visio ne perdent leurs fichiers : kyfTopo se propose, c'est tout.
    assert_eq!(world.value(r"Software\Classes\.drawio", "").unwrap(), "draw.io");
    assert_eq!(
        world.value(r"Software\Classes\.vsdx", "").unwrap(),
        "Visio.Drawing.15"
    );
    assert!(
        world
            .value(r"Software\Classes\.drawio\OpenWithProgids", "kyfTopo.Schema.1")
            .is_some()
    );
    // Aucun temporaire, et l'Explorateur le sait.
    assert!(!world.disk.names().iter().any(|name| name.contains(".tmp")));
    assert_eq!(world.machine.state.borrow().announced, 1);
}

#[test]
fn les_etapes_sont_celles_de_la_planche() {
    let world = World::new();
    let seen = RefCell::new(Vec::<Progress>::new());
    let mut watch = |progress| {
        seen.borrow_mut().push(progress);
        Flow::Go
    };
    world.engine().install(&OLD, &everything(), &mut watch).unwrap();
    let seen = seen.into_inner();
    let mut steps: Vec<Step> = seen.iter().map(|one| one.step).collect();
    steps.dedup();
    assert_eq!(steps, [Step::Room, Step::Files, Step::Links, Step::Check]);
    assert!(seen.is_sorted_by_key(|one| one.percent) && seen.last().unwrap().percent == 100);
    // « Annuler » s'en va une fois, et ne revient pas.
    assert!(seen[0].can_cancel && seen.is_sorted_by_key(|one| !one.can_cancel));
    assert!(seen.iter().all(|one| one.can_cancel == (one.step < Step::Links)));
}

#[test]
fn une_mise_a_jour_garde_le_dossier_et_les_choix() {
    let world = World::new();
    let folder = path(&["Outils", "kyfTopo"]);
    let mut order = at(&folder);
    order.choices = Choices {
        start_menu: true,
        desktop: true,
        own_files: false,
        other_files: false,
    };
    install(&world, &OLD, &order).unwrap();
    // L'utilisateur a retiré le raccourci du Bureau depuis : il ne revient pas.
    let desktop = places().desktop.join("kyfTopo.lnk");
    world.disk.other_removes(desktop.to_str().unwrap());
    let survey = world.engine().survey(&NEW, &Order::default()).unwrap();
    assert_eq!(survey.situation, Situation::Update(Version(0, 1, 0)));
    assert_eq!((&survey.folder, survey.choices), (&folder, order.choices));
    let done = install(&world, &NEW, &Order::default()).unwrap();
    assert_eq!(
        (done.before, done.kept),
        (Situation::Update(Version(0, 1, 0)), vec![])
    );
    assert_eq!(world.content(&folder.join("kyftopo.exe")).unwrap(), NEW.program);
    assert_eq!(world.content(&desktop), None);
    assert_eq!(world.value(UNINSTALL, "DisplayVersion").unwrap(), "0.2.0");
    assert_eq!(world.value(r"Software\Classes\.kyftopo", ""), None);
    assert_eq!(world.content(&usual().join("kyftopo.exe")), None);
}

#[test]
fn une_version_plus_ancienne_est_refusee_et_la_meme_repare() {
    let world = World::new();
    install(&world, &NEW, &everything()).unwrap();
    let before = world.photo();
    assert_eq!(
        install(&world, &OLD, &everything()),
        Err(Stop::Newer(NEW.version))
    );
    assert_eq!(world.photo(), before);
    world.put(&usual().join("kyftopo.exe"), b"abime");
    let done = install(&world, &NEW, &everything()).unwrap();
    assert_eq!(done.before, Situation::Same);
    // Il n'est plus tel que nous l'avions posé : peut-être à quelqu'un. Il est gardé à côté, et c'est la seule différence.
    assert_eq!(done.kept, [Kept::Aside(Object::File(Item::Program))]);
    let aside = world.disk.names();
    let aside = aside.iter().filter(|name| name.contains("/mis-de-cote-"));
    let aside: Vec<_> = aside.filter_map(|name| Path::new(name).file_name()).collect();
    let [aside] = aside[..] else { panic!("{aside:?}") };
    let aside = usual().join(aside);
    assert_eq!(world.content(&aside).unwrap(), b"abime");
    world.disk.remove(&aside).unwrap();
    assert_eq!(world.photo(), before);
}

#[test]
fn rien_ne_change_si_kyftopo_est_ouvert_ou_si_un_autre_installe() {
    let world = World::new();
    install(&world, &OLD, &everything()).unwrap();
    let before = world.photo();
    world.machine.state.borrow_mut().is_open = true;
    assert!(world.engine().is_open(&usual()) && world.engine().survey(&NEW, &everything()).unwrap().is_open);
    assert_eq!(install(&world, &NEW, &everything()), Err(Stop::Open));
    world.machine.state.borrow_mut().is_open = false;
    world.machine.state.borrow_mut().is_busy = true;
    assert_eq!(install(&world, &NEW, &everything()), Err(Stop::Busy));
    assert_eq!(world.photo(), before);
}

/// Ouvert entre le premier regard et le remplacement : tout est remis.
#[test]
fn kyftopo_rouvert_au_dernier_instant_arrete_tout() {
    let world = World::new();
    install(&world, &OLD, &everything()).unwrap();
    let before = world.photo();
    let state = world.machine.state.clone();
    let mut watch = |progress: Progress| {
        state.borrow_mut().is_open = progress.percent >= 60;
        Flow::Go
    };
    let stopped = world.engine().install(&NEW, &everything(), &mut watch);
    assert_eq!(stopped, Err(Stop::Open));
    assert_eq!(world.photo(), before);
}

#[test]
fn la_place_se_verifie_avant_tout() {
    let world = World::new();
    let before = world.photo();
    world.machine.state.borrow_mut().free = Some(1000);
    let Err(Stop::NoRoom { needed, free: 1000 }) = install(&world, &OLD, &everything()) else {
        panic!("la place manque")
    };
    assert_eq!(needed, world.engine().survey(&OLD, &everything()).unwrap().needed);
    assert_eq!(world.photo(), before);
}

#[test]
fn une_installation_pour_tous_est_reconnue() {
    let world = World::new();
    let name = |name: &str| (UNINSTALL.to_owned(), name.to_owned());
    world
        .machine
        .state
        .borrow_mut()
        .common
        .insert(name("DisplayVersion"), Data::text("0.1.0"));
    let before = world.photo();
    assert_eq!(
        install(&world, &NEW, &everything()),
        Err(Stop::ForEveryone(Some(Version(0, 1, 0))))
    );
    assert_eq!(world.photo(), before);
    // Dans l'autre ordre : celle de ce compte se met à jour.
    let world = World::new();
    install(&world, &OLD, &everything()).unwrap();
    world
        .machine
        .state
        .borrow_mut()
        .common
        .insert(name("DisplayVersion"), Data::text("0.1.0"));
    assert!(install(&world, &NEW, &everything()).is_ok());
    let everyone = Order {
        scope: kyf_install::Scope::Everyone,
        ..everything()
    };
    assert_eq!(install(&world, &NEW, &everyone), Err(Stop::NotYet));
}

#[test]
fn un_dossier_qui_ne_convient_pas_est_refuse() {
    let world = World::new();
    world.disk.make_folder(Path::new("/partage/outils")).unwrap();
    world.disk.make_folder(&path(&["Public", "Outils"])).unwrap();
    world.disk.make_folder(&path(&["Ouvert"])).unwrap();
    let everything_allowed = Others {
        change: true,
        displace: true,
    };
    let mut others = [
        (path(&["Public"]), everything_allowed),
        (
            path(&["Ouvert"]),
            Others {
                change: true,
                displace: false,
            },
        ),
        // Comme la racine d'un disque : chacun y ajoute, mais ne retire rien.
        (
            path(&[]),
            Others {
                change: true,
                displace: false,
            },
        ),
    ]
    .into();
    world.machine.state.borrow_mut().others.append(&mut others);
    let refusal = |folder: &Path| match world.engine().check_folder(&folder.to_string_lossy()) {
        Err(Stop::Refused(refusal)) => Some(refusal),
        other => {
            assert!(other.is_ok(), "{other:?}");
            None
        }
    };
    let profile = places().profile;
    for (folder, expected) in [
        (path(&["Windows"]), Some(Refusal::Windows)),
        (path(&["windows", "kyfTopo"]), Some(Refusal::Windows)),
        (profile.clone(), Some(Refusal::Personal)),
        (profile.join("Documents"), Some(Refusal::Personal)),
        (home().join("kyfTopo"), Some(Refusal::Data)),
        (home().join("KYFTOPO").join("dedans"), Some(Refusal::Data)),
        // Occupé, il donnerait le dossier des données.
        (home(), Some(Refusal::Data)),
        (path(&["Public", "Outils", "kyfTopo"]), Some(Refusal::Exposed)),
        (path(&["Ouvert"]), Some(Refusal::Exposed)),
        (path(&["Ouvert", "kyfTopo"]), None),
        (path(&["Neuf", "Outils", "kyfTopo"]), None),
        ("Z:\\kyfTopo".into(), Some(Refusal::Drive)),
        ("outils".into(), Some(Refusal::Path)),
    ] {
        assert_eq!(refusal(&folder), expected, "{}", folder.display());
    }
}

#[test]
fn un_lien_ne_trompe_pas() {
    let world = World::new();
    let link = path(&["Lien"]);
    world
        .disk
        .link(link.to_str().unwrap(), path(&["Windows"]).to_str().unwrap());
    let found = world
        .engine()
        .check_folder(&link.join("kyfTopo").to_string_lossy());
    assert_eq!(found, Err(Stop::Refused(Refusal::Windows)));
    world.disk.make_folder(Path::new("/partage")).unwrap();
    world.disk.link(link.to_str().unwrap(), "/partage");
    let found = world
        .engine()
        .check_folder(&link.join("kyfTopo").to_string_lossy());
    assert!(matches!(found, Err(Stop::Refused(_))), "{found:?}");
}

/// Un dossier interdit peut être lui-même un lien : ni son nom ni son vrai dossier ne conviennent, ni ce qui est dedans.
#[test]
fn un_dossier_interdit_l_est_aussi_derriere_un_lien() {
    let real = path(&["Ailleurs"]);
    for (linked, refusal) in [
        (home().join("kyfTopo"), Refusal::Data),
        (path(&["Windows"]), Refusal::Windows),
    ] {
        let world = World::new();
        world.disk.make_folder(&real).unwrap();
        let check = |folder: &Path| world.engine().check_folder(&folder.to_string_lossy());
        assert_eq!(check(&real), Ok(real.clone()));
        world.disk.link(linked.to_str().unwrap(), real.to_str().unwrap());
        for folder in [&linked, &linked.join("kyfTopo"), &real, &real.join("kyfTopo")] {
            let found = check(folder);
            assert_eq!(found, Err(Stop::Refused(refusal)), "{}", folder.display());
        }
    }
}

#[test]
fn un_dossier_occupe_recoit_un_sous_dossier() {
    let world = World::new();
    let folder = path(&["Outils"]);
    world.put(&folder.join("notes.txt"), b"a garder");
    let done = install(&world, &OLD, &at(&folder)).unwrap();
    assert_eq!(done.program, folder.join("kyfTopo").join("kyftopo.exe"));
    assert_eq!(world.content(&folder.join("notes.txt")).unwrap(), b"a garder");
    // Lui-même occupé par autre chose : refusé. Un inventaire d'un autre n'y change rien.
    let world = World::new();
    for name in ["notes.txt", "installation.txt"] {
        world.put(&folder.join("kyfTopo").join(name), b"autre");
    }
    world.put(&folder.join("autre.txt"), b"autre");
    assert_eq!(
        install(&world, &OLD, &at(&folder)),
        Err(Stop::Refused(Refusal::Occupied))
    );
    let inside = at(&folder.join("kyfTopo"));
    assert_eq!(
        install(&world, &OLD, &inside),
        Err(Stop::Refused(Refusal::Occupied))
    );
}

/// Ce qui est à un autre programme le reste, et se dit.
#[test]
fn ce_qui_est_a_un_autre_reste() {
    let world = World::new();
    let key = r"Software\Classes\.kyftopo";
    world.machine.set_value(key, "", &Data::text("Autre.1")).unwrap();
    let desktop = places().desktop.join("kyfTopo.lnk");
    world.put(&desktop, b"vers C:\\Autre\\autre.exe");
    let done = install(&world, &OLD, &everything()).unwrap();
    assert_eq!(done.kept, [Kept::Desktop, Kept::OwnFiles]);
    assert_eq!(world.value(key, "").unwrap(), "Autre.1");
    assert_eq!(world.content(&desktop).unwrap(), b"vers C:\\Autre\\autre.exe");
}

/// Dans un dossier choisi, seule l'entrée de Windows dit où est kyfTopo.
fn chosen() -> (PathBuf, Order) {
    let folder = path(&["Outils", "kyfTopo"]);
    let order = at(&folder);
    (folder, order)
}

/// Un inventaire abîmé ne fait pas une seconde installation ailleurs. Le retrait, puis l'installation, en sortent.
#[test]
fn un_inventaire_abime_se_dit() {
    let world = World::new();
    let (folder, order) = chosen();
    install(&world, &OLD, &order).unwrap();
    world.put(&folder.join("installation.txt"), b"abime");
    let before = world.photo();
    assert_eq!(install(&world, &NEW, &everything()), Err(Stop::Damaged));
    assert_eq!(world.photo(), before);
    let removed = world
        .engine()
        .remove(&folder.to_string_lossy(), Fate::Keep, &mut |_| {});
    assert!(removed.unwrap().kept.contains(&Kept::Folder));
    assert!(install(&world, &NEW, &everything()).is_ok());
}

/// Coupée dans un dossier choisi, la première installation reprend au même endroit. Ailleurs, il ne peut rester que son inventaire.
#[test]
fn une_coupure_dans_un_dossier_choisi_ne_laisse_pas_d_orphelin() {
    let (folder, order) = chosen();
    let world = World::new();
    world.disk.restart();
    install(&world, &OLD, &order).unwrap();
    for at in 0..world.disk.operations() {
        let world = World::new();
        world.disk.restart();
        world.disk.crash(When::During(at));
        let _ = install(&world, &OLD, &order);
        for after in world.after_reboot() {
            let has_files = after
                .disk
                .names()
                .iter()
                .filter(|name| name.contains("/Outils/kyfTopo/"))
                .count()
                > 1;
            // Relancé sans rien choisir.
            let done = install(&after, &OLD, &everything()).unwrap();
            assert!(!has_files || done.program.starts_with(&folder), "{at}");
        }
    }
}

/// Quelqu'un efface ce dossier à la main.
pub fn vanish(world: &World, folder: &Path) {
    for name in world.disk.names() {
        let name = native(Path::new(&name));
        if name.starts_with(folder) {
            world.disk.other_removes(name.to_str().unwrap());
        }
    }
    world.disk.remove_folder(folder).unwrap();
    // Écrire ailleurs rend cela sûr : une coupure ne le fait pas revenir.
    world.put(
        &home().join("kyfTopo").join("reglages").join("reglages.json"),
        b"{}",
    );
    world.disk.restart();
}

/// Plus rien de nous. L'inventaire perdu, la seule clé commune que nous avions créée ici reste, vide : elle a pu être là avant nous.
#[track_caller]
fn assert_left_clean(world: &World, when: &str) {
    assert!(
        world
            .machine
            .drop_empty_key(r"Software\Classes\.drawio\OpenWithProgids"),
        "{when}"
    );
    assert_eq!(world.photo(), World::new().photo(), "{when}");
}

/// Les raccourcis qui menaient au dossier disparu étaient les nôtres : ils se remplacent à l'installation, et il ne reste au retrait
/// qu'une clé vide. Celui d'un autre programme reste.
#[test]
fn ce_qui_menait_au_dossier_disparu_est_a_nous() {
    let (start_menu, desktop) = (
        places().start_menu.join("kyfTopo.lnk"),
        places().desktop.join("kyfTopo.lnk"),
    );
    let begin = || {
        let world = World::new();
        let (folder, mut order) = chosen();
        order.choices.desktop = true;
        install(&world, &OLD, &order).unwrap();
        vanish(&world, &folder);
        world
    };
    // Retiré sans être remis.
    let world = begin();
    let folder = world.engine().location().unwrap();
    let removed = world.engine().remove(&folder, Fate::Keep, &mut |_| {});
    assert_eq!(removed.unwrap().kept, []);
    assert_left_clean(&world, "sans être remis");
    // Remis ailleurs, avec ou sans raccourci sur le Bureau, ou au même endroit.
    for (order, has_desktop) in [
        (everything(), true),
        (Order::default(), false),
        (chosen().1, false),
    ] {
        let world = begin();
        let done = install(&world, &NEW, &order).unwrap();
        assert_eq!(done.kept, []);
        let target = |link| world.machine.shortcut_target(link);
        assert_eq!(target(&start_menu), Some(done.program.clone()));
        let is_same = done.before == Situation::Fresh;
        assert_eq!(
            target(&desktop),
            (has_desktop || is_same).then(|| done.program.clone())
        );
        let folder = done.program.parent().unwrap().to_string_lossy().into_owned();
        let removed = world.engine().remove(&folder, Fate::Keep, &mut |_| {});
        assert_eq!(removed.unwrap().kept, []);
        assert_left_clean(&world, &folder);
    }
    // Un raccourci qui vise autre chose reste.
    let world = begin();
    world.put(&start_menu, b"vers D:\\Autre\\kyftopo.exe");
    assert_eq!(
        install(&world, &NEW, &everything()).unwrap().kept,
        [Kept::StartMenu]
    );
    assert_eq!(remove(&world, Fate::Keep).unwrap().kept, []);
    assert_eq!(
        world.content(&start_menu).unwrap(),
        b"vers D:\\Autre\\kyftopo.exe"
    );
}

/// Ni « Annuler », ni une coupure, ni une panne n'y changent rien.
#[test]
fn un_dossier_disparu_se_remplace_ou_se_remet() {
    let (folder, mut order) = chosen();
    order.choices.desktop = true;
    let begin = || {
        let world = World::new();
        install(&world, &OLD, &order).unwrap();
        vanish(&world, &folder);
        world
    };
    let world = begin();
    install(&world, &NEW, &everything()).unwrap();
    let before = begin().photo();
    for at in 0..world.disk.operations() {
        let world = begin();
        world.disk.break_down(Some(Breakdown {
            at,
            code: 112,
            lasts: false,
            done_anyway: false,
        }));
        match install(&world, &NEW, &everything()) {
            Ok(_) => assert_eq!(remove(&world, Fate::Keep).unwrap().kept, [], "{at}"),
            Err(_) => assert_eq!(world.photo(), before, "{at}"),
        }
        let world = begin();
        world.disk.crash(When::During(at));
        let _ = install(&world, &NEW, &everything());
        for after in world.after_reboot() {
            assert_eq!(install(&after, &NEW, &everything()).unwrap().kept, [], "{at}");
            assert_eq!(remove(&after, Fate::Keep).unwrap().kept, [], "{at}");
            assert_left_clean(&after, &at.to_string());
        }
    }
}

/// Le disque est là, mais pas le dossier : effacé à la main, ou une autre clé a pris la lettre. On peut réinstaller, et cela se dit avant.
#[test]
fn un_dossier_disparu_se_dit_sans_bloquer() {
    for asks_same in [false, true] {
        let world = World::new();
        let (folder, order) = chosen();
        install(&world, &OLD, &order).unwrap();
        vanish(&world, &folder);
        let order = if asks_same { order } else { everything() };
        // Au même endroit, rien n'est laissé derrière.
        let expected = if asks_same {
            Situation::Fresh
        } else {
            Situation::Gone
        };
        let before = world.photo();
        let survey = world.engine().survey(&NEW, &order).unwrap();
        assert_eq!(survey.situation, expected);
        assert_eq!(world.engine().location().unwrap(), folder.to_string_lossy());
        assert_eq!(world.photo(), before);
        let done = install(&world, &NEW, &order).unwrap();
        assert_eq!(done.before, expected);
        // Une fois dit, c'est fini.
        let survey = world.engine().survey(&NEW, &order).unwrap();
        assert_eq!(survey.situation, Situation::Same);
    }
}

#[test]
fn un_programme_en_lecture_seule_le_dit() {
    let world = World::new();
    install(&world, &OLD, &everything()).unwrap();
    let program = usual().join("kyftopo.exe");
    let program = program.to_str().unwrap();
    let mut dress = world.disk.dress(program);
    dress.read_only = true;
    world.disk.set_dress(program, dress);
    let before = world.photo();
    for stop in [
        install(&world, &NEW, &everything()).unwrap_err(),
        remove(&world, Fate::Keep).unwrap_err(),
    ] {
        let Stop::Failed(failure) = stop else {
            panic!("{stop:?}")
        };
        assert_eq!(
            (failure.object, failure.error.code()),
            (Object::File(Item::Program), "STO-008")
        );
    }
    assert_eq!(world.photo(), before);
}

#[test]
fn annuler_remet_tout_a_chaque_etape() {
    for (is_update, package) in [(false, &OLD), (true, &NEW)] {
        for rank in 0.. {
            let world = World::new();
            if is_update {
                install(&world, &OLD, &everything()).unwrap();
            }
            let before = world.photo();
            let mut seen = 0;
            let mut could = true;
            let done = world.engine().install(package, &everything(), &mut |progress| {
                seen += 1;
                if seen <= rank {
                    return Flow::Go;
                }
                could &= progress.can_cancel;
                Flow::Cancel
            });
            if !could {
                // Trop tard : l'installation va au bout.
                assert!(done.is_ok() && rank > 4);
                break;
            }
            assert_eq!(done, Err(Stop::Cancelled), "{rank}");
            assert_eq!(world.photo(), before, "{rank}");
        }
    }
}

/// Réparer remet ce que l'installation avait posé, un raccourci effacé compris. Une mise à jour, elle, respecte ce que l'on a retiré, et ce
/// qu'elle rend le dit.
#[test]
fn reparer_remet_un_raccourci_efface() {
    let link = places().start_menu.join("kyfTopo.lnk");
    for (next, is_back) in [(&OLD, true), (&NEW, false)] {
        let world = World::new();
        assert!(install(&world, &OLD, &everything()).unwrap().is_in_start_menu);
        world.disk.other_removes(link.to_str().unwrap());
        let done = install(&world, next, &Order::default()).unwrap();
        assert_eq!(world.content(&link).is_some(), is_back, "{}", next.version);
        assert_eq!(done.is_in_start_menu, is_back, "{}", next.version);
        assert_eq!(done.kept, []);
    }
    // Celui d'un autre programme porte ce nom : il n'est pas à nous.
    let world = World::new();
    world.put(&link, b"autre");
    assert!(!install(&world, &OLD, &everything()).unwrap().is_in_start_menu);
    // Et sans l'avoir demandé.
    let world = World::new();
    let mut order = everything();
    order.choices.start_menu = false;
    assert!(!install(&world, &OLD, &order).unwrap().is_in_start_menu);
}

/// Ce que l'on trouve dit si le programme est là : entier, l'ancien ou le nouveau, même après une coupure.
#[test]
fn le_programme_entier_se_constate() {
    let program = usual().join("kyftopo.exe");
    let mut whole = 0;
    for at in 0..120 {
        let world = World::new();
        install(&world, &OLD, &everything()).unwrap();
        world.disk.restart();
        world.disk.crash(When::During(at));
        let _ = install(&world, &NEW, &everything());
        for after in world.after_reboot() {
            let Ok(seen) = after.engine().survey(&NEW, &Order::default()) else {
                continue;
            };
            let found = after.content(&program);
            let is_whole = found.is_some_and(|found| found == OLD.program || found == NEW.program);
            assert_eq!(seen.has_program, is_whole, "{at}");
            whole += usize::from(seen.situation == Situation::Interrupted && is_whole);
        }
    }
    assert!(whole > 0);
    for bytes in [None, Some(b"abime")] {
        let world = World::new();
        install(&world, &OLD, &everything()).unwrap();
        world.disk.other_removes(program.to_str().unwrap());
        if let Some(bytes) = bytes {
            world.put(&program, bytes);
        }
        let seen = world.engine().survey(&OLD, &Order::default()).unwrap();
        assert!(!seen.has_program);
    }
}

/// Déjà installé là, et un autre compte peut maintenant y écrire : proposer un autre dossier n'y ferait rien.
#[test]
fn une_installation_dont_le_dossier_s_est_ouvert_se_dit() {
    let world = World::new();
    let (folder, order) = chosen();
    install(&world, &OLD, &order).unwrap();
    let open = Others {
        change: true,
        displace: false,
    };
    world
        .machine
        .state
        .borrow_mut()
        .others
        .insert(folder.clone(), open);
    let before = world.photo();
    for order in [order, everything()] {
        let seen = world.engine().survey(&NEW, &order).map(|seen| seen.folder);
        assert_eq!(seen, Err(Stop::Unfit(Refusal::Exposed)));
        assert_eq!(install(&world, &NEW, &order), Err(Stop::Unfit(Refusal::Exposed)));
    }
    assert_eq!(world.photo(), before);
    // Le retirer, puis installer, en sort.
    let removed = world
        .engine()
        .remove(&folder.to_string_lossy(), Fate::Keep, &mut |_| {});
    assert_eq!(removed.unwrap().kept, []);
    assert!(install(&world, &NEW, &everything()).is_ok());
}
