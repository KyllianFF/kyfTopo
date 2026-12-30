//! Les copies de reprise, sur le faux disque (critères 17 et 18).

use crate::{DRAFTS, FILE, NEW, OLD, VERSIONS, disk, kept, versions};
use kyf_storage::{Disk, OpenFile, Reason, Recovery, leftovers};
use std::path::Path;

fn root() -> &'static Path {
    Path::new(DRAFTS)
}

#[test]
fn une_fenetre_vivante_garde_ses_copies() {
    let disk = disk();
    let mut alive = Recovery::open(&disk, root()).unwrap();
    alive.draft().write(&disk, OLD, 1).unwrap();
    let mut dead = Recovery::open(&disk, root()).unwrap();
    dead.draft().write(&disk, NEW, 1).unwrap();
    dead.draft().write(&disk, OLD, 2).unwrap();
    drop(dead);
    let found = leftovers(&disk, root()).unwrap().found;
    assert_eq!(found.len(), 2);
    // Une autre fenêtre ne propose pas les mêmes en même temps.
    assert!(leftovers(&disk, root()).unwrap().found.is_empty());
    drop(found);
    assert_eq!(leftovers(&disk, root()).unwrap().found.len(), 2);
}

/// Au lancement, seul le dossier des reprises est lu, et aucune copie n'est ouverte.
#[test]
fn le_chemin_d_origine_n_est_jamais_touche() {
    let disk = disk();
    let mut dead = Recovery::open(&disk, root()).unwrap();
    dead.draft().write(&disk, NEW, 1).unwrap();
    drop(dead);
    disk.restart();
    assert_eq!(leftovers(&disk, root()).unwrap().found.len(), 1);
    for (name, path) in disk.trace() {
        assert!(path.starts_with(root()) && name != "read", "{name} {path:?}");
    }
}

#[test]
fn la_plus_recente_vient_d_abord() {
    let disk = disk();
    let mut dead = Recovery::open(&disk, root()).unwrap();
    for content in [OLD, NEW] {
        dead.draft().write(&disk, content, 1).unwrap();
        disk.tick(std::time::Duration::from_secs(5));
    }
    drop(dead);
    let found = leftovers(&disk, root()).unwrap().found;
    assert_eq!(found[0].read(&disk).unwrap(), NEW);
}

/// L'enregistrement de l'état 1 finit après la copie de l'état 2 : elle reste.
#[test]
fn une_copie_plus_recente_que_le_fichier_reste() {
    let disk = disk();
    let mut recovery = Recovery::open(&disk, root()).unwrap();
    let mut draft = recovery.draft();
    let (mut file, _) = OpenFile::open(&disk, Path::new(FILE)).unwrap();
    draft.write(&disk, b"un", 1).unwrap();
    let first = file.save(&disk, &versions(), b"un", 1).unwrap();
    draft.write(&disk, b"deux", 2).unwrap();
    assert!(!draft.retire(&disk, &first));
    let second = file.save(&disk, &versions(), b"trois", 3).unwrap();
    assert!(draft.retire(&disk, &second));
    recovery.close(&disk);
    assert!(disk.list(root()).unwrap().is_empty());
}

/// « Écarter » : la copie va dans les versions, puis s'en va.
#[test]
fn un_reste_ne_part_que_garde_ailleurs() {
    let disk = disk();
    let mut dead = Recovery::open(&disk, root()).unwrap();
    dead.draft().write(&disk, NEW, 1).unwrap();
    drop(dead);
    let copy = leftovers(&disk, root()).unwrap().found.remove(0);
    let wrong = versions().keep(&disk, None, Reason::SetAside, OLD).unwrap();
    let (copy, _) = copy.forget(&disk, &wrong).unwrap_err();
    let bytes = copy.read(&disk).unwrap();
    let right = versions().keep(&disk, None, Reason::SetAside, &bytes).unwrap();
    copy.forget(&disk, &right).unwrap();
    assert!(kept(&disk, Path::new(VERSIONS)).contains(&NEW.to_vec()));
    assert!(disk.list(root()).unwrap().is_empty());
}

/// « Reprendre » : la copie passe dans la fenêtre courante avant de quitter l'ancienne.
#[test]
fn un_reste_repris_change_de_fenetre() {
    let disk = disk();
    let mut dead = Recovery::open(&disk, root()).unwrap();
    dead.draft().write(&disk, NEW, 1).unwrap();
    drop(dead);
    let mut alive = Recovery::open(&disk, root()).unwrap();
    let copy = leftovers(&disk, root()).unwrap().found.remove(0);
    let bytes = copy.read(&disk).unwrap();
    let kept = alive.draft().write(&disk, &bytes, 1).unwrap();
    copy.forget(&disk, &kept).unwrap();
    drop(alive);
    let found = leftovers(&disk, root()).unwrap().found;
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].read(&disk).unwrap(), NEW);
}

#[test]
fn ce_qui_n_est_pas_a_nous_reste() {
    let disk = disk();
    let mut dead = Recovery::open(&disk, root()).unwrap();
    let kept = dead.draft().write(&disk, NEW, 1).unwrap();
    let folder = kept.path().parent().unwrap().to_owned();
    drop(dead);
    disk.put(folder.join("notes.txt").to_str().unwrap(), b"a moi");
    disk.make_folder(&root().join("autre")).unwrap();
    disk.put("/local/reprise/autre/schema-1.kyftopo", b"a moi");
    let copy = leftovers(&disk, root()).unwrap().found.remove(0);
    let aside = versions().keep(&disk, None, Reason::SetAside, NEW).unwrap();
    copy.forget(&disk, &aside).unwrap();
    assert!(leftovers(&disk, root()).unwrap().found.is_empty());
    assert_eq!(
        disk.content(folder.join("notes.txt").to_str().unwrap()).unwrap(),
        b"a moi"
    );
    assert!(disk.content("/local/reprise/autre/schema-1.kyftopo").is_some());
}

#[test]
fn sans_dossier_il_n_y_a_rien() {
    let disk = disk();
    assert!(
        leftovers(&disk, Path::new("/ailleurs/reprise"))
            .unwrap()
            .found
            .is_empty()
    );
}
