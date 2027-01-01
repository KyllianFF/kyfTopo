//! Retirer : seulement ce qui est à kyfTopo.

use crate::faux_systeme::{World, home, places};
use crate::{NEW, OLD, everything, install, remove, usual};
use kyf_install::{Data, Fate, Item, Kept, Machine, Stop};
use kyf_storage::Fingerprint;

fn draft(name: &str) -> std::path::PathBuf {
    home()
        .join("kyfTopo")
        .join("reprise")
        .join("0123456789abc")
        .join(name)
}

#[test]
fn un_retrait_rend_le_poste_comme_avant() {
    for update in [false, true] {
        let world = World::new();
        let before = world.photo();
        install(&world, &OLD, &everything()).unwrap();
        if update {
            install(&world, &NEW, &everything()).unwrap();
        }
        assert_eq!(remove(&world, Fate::Keep).unwrap().kept, []);
        assert_eq!(world.photo(), before);
        assert_eq!(remove(&world, Fate::Keep), Err(Stop::NotInstalled));
    }
}

#[test]
fn ce_qui_n_est_pas_a_nous_reste() {
    let world = World::new();
    install(&world, &OLD, &everything()).unwrap();
    let folder = usual();
    // Un schéma dans le dossier, un fichier inconnu, et un programme changé.
    for name in ["schema.kyftopo", "notes.txt", "kyftopo.exe"] {
        world.put(&folder.join(name), b"a quelqu'un");
    }
    // Un inventaire qui en demande plus.
    let inventory = folder.join("installation.txt");
    let mut text = String::from_utf8(world.content(&inventory).unwrap()).unwrap();
    let print = kyf_storage::Fingerprint::of(b"a quelqu'un");
    for name in [
        "schema.kyftopo",
        "notes.txt",
        r"..\..\kyfTopo\reglages\reglages.json",
    ] {
        text.push_str(&format!("fichier {print} {name}\n"));
    }
    world.put(&inventory, text.as_bytes());
    // Un raccourci qui mène ailleurs, et une association reprise par un autre.
    let desktop = places().desktop.join("kyfTopo.lnk");
    world.put(&desktop, b"vers D:\\Autre\\kyftopo.exe");
    let key = r"Software\Classes\.kyftopo";
    world.machine.set_value(key, "", &Data::text("Autre.1")).unwrap();
    let done = remove(&world, Fate::Keep).unwrap();
    assert_eq!(done.kept, [Kept::File(Item::Program), Kept::Folder]);
    for name in ["schema.kyftopo", "notes.txt", "kyftopo.exe"] {
        assert_eq!(
            world.content(&folder.join(name)).unwrap(),
            b"a quelqu'un",
            "{name}"
        );
    }
    assert!(world.content(&desktop).is_some());
    assert_eq!(world.value(key, "").unwrap(), "Autre.1");
    assert!(
        world
            .content(&home().join("kyfTopo").join("reglages").join("reglages.json"))
            .is_some()
    );
}

#[test]
fn les_donnees_ne_partent_que_si_on_le_demande() {
    let world = World::new();
    install(&world, &OLD, &everything()).unwrap();
    world.put(&draft("schema-1.kyftopo"), b"un travail");
    world.put(&draft("lock"), b"");
    world.put(&home().join("kyfTopo").join("fenetre-1-abc").join("lock"), b"");
    // À personne que nous connaissions.
    let stranger = home().join("kyfTopo").join("autre").join("a.txt");
    world.put(&stranger, b"a garder");
    let ask = || world.engine().survey_removal(&usual().to_string_lossy()).unwrap();
    let asked = ask();
    assert_eq!((asked.version, asked.is_open), (Some(OLD.version), false));
    assert_eq!((asked.data.size, asked.data.drafts.count()), (12, 1));
    assert!(!asked.data.is_used && !asked.data.is_elsewhere);
    // Un travail de plus depuis la question : on redemande, et rien n'a bougé.
    world.put(&draft("schema-2.kyftopo"), b"un autre");
    let before = world.photo();
    assert_eq!(
        remove(
            &world,
            Fate::Erase {
                drafts: asked.data.drafts
            }
        ),
        Err(Stop::Drafts(2))
    );
    assert_eq!(world.photo(), before);
    let drafts = ask().data.drafts;
    let done = remove(&world, Fate::Erase { drafts }).unwrap();
    // Le dossier des données reste, avec ce que nous ne connaissons pas.
    assert_eq!(done.kept, [Kept::PersonalData]);
    let left = world.disk.names();
    let left: Vec<_> = left.iter().filter(|name| name.contains("/kyfTopo/")).collect();
    assert_eq!(left.len(), 1, "{left:?}");
    assert!(world.content(&stranger).is_some());
    assert!(
        world
            .content(&places().documents.unwrap().join("schema.kyftopo"))
            .is_some()
    );
}

#[test]
fn rien_n_est_retire_si_kyftopo_est_ouvert() {
    let world = World::new();
    install(&world, &OLD, &everything()).unwrap();
    let before = world.photo();
    world.machine.state.borrow_mut().is_open = true;
    assert_eq!(remove(&world, Fate::Keep), Err(Stop::Open));
    assert_eq!(world.photo(), before);
}

/// Un désinstallateur resté là est ramassé par l'installation suivante, et lui seul : son nom dit ce qu'il contient.
#[test]
fn un_reste_de_desinstallateur_est_ramasse() {
    let world = World::new();
    let programs = home().join("Programs");
    let print = &Fingerprint::of(b"reste").to_string()[..16];
    let names = [
        format!("kyfTopo-retrait-{print}-a1b2c3.exe"),
        // Le même genre de nom, mais un autre contenu.
        "kyfTopo-retrait-0123456789abcdef-a1b2c3.exe".into(),
        "kyfTopo-retrait-a1b2c3.exe".into(),
        "kyfTopo-retrait-.exe".into(),
        format!("kyfTopo-retrait-{print}-a1b2c3.exe.txt"),
    ];
    for name in &names {
        world.put(&programs.join(name), b"reste");
    }
    install(&world, &OLD, &everything()).unwrap();
    let left = names.map(|name| world.content(&programs.join(name)).is_some());
    assert_eq!(left, [false, true, true, true, true]);
}
