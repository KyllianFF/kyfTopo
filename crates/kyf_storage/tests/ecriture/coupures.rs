//! L'ordinateur s'arrête, avant, pendant et après chaque opération (critère 10, invariant 7).

use crate::faux_disque::{FakeDisk, When};
use crate::{
    DRAFTS, FILE, FOLDER, NEW, OLD, VERSIONS, disk, kept, open_and_save, temporaries, versions, write_draft,
};
use kyf_storage::{Disk, OpenFile, Recovery, Secrecy, Work, leftovers, tidy};
use std::path::Path;
use std::time::Duration;

/// Refait `act` sur un disque neuf, coupé à chaque endroit possible, et rend chaque disque retrouvé au redémarrage, avec ce que
/// `act` avait eu le temps de dire.
fn everywhere<T: Clone>(
    start: fn() -> FakeDisk,
    act: impl Fn(&FakeDisk) -> T,
    mut check: impl FnMut(&T, &FakeDisk),
) -> usize {
    let whole = start();
    whole.restart();
    act(&whole);
    let count = whole.trace().len();
    let mut seen = 0;
    for rank in 0..count {
        for when in [When::Before(rank), When::During(rank), When::After(rank)] {
            let disk = start();
            disk.restart();
            disk.crash(when);
            let said = act(&disk);
            assert!(disk.is_dead(), "{when:?} n'est jamais arrivé");
            for after in disk.after_reboot() {
                check(&said, &after);
                seen += 1;
            }
        }
    }
    seen
}

#[test]
fn le_fichier_est_l_ancien_ou_le_nouveau_entier() {
    let (mut olds, mut news) = (0, 0);
    let seen = everywhere(
        disk,
        |disk| open_and_save(disk, Path::new(FILE), &versions()).is_ok(),
        |saved, after| {
            let found = after.content(FILE).expect("le nom n'est jamais absent");
            if found == NEW {
                news += 1;
                // L'état d'ouverture était déjà en sûreté.
                assert!(kept(after, Path::new(VERSIONS)).contains(&OLD.to_vec()));
            } else {
                olds += 1;
                assert_eq!(found, OLD);
                assert!(!saved, "« Enregistré » a été dit trop tôt");
            }
            // Le travail reprend sans gêne, et le temporaire oublié part un jour plus tard.
            open_and_save(after, Path::new(FILE), &versions()).unwrap();
            assert_eq!(after.content(FILE).unwrap(), NEW);
            after.tick(Duration::from_secs(25 * 3600));
            tidy(after, Path::new(FOLDER)).unwrap();
            assert!(temporaries(after, Path::new(FOLDER)).is_empty());
        },
    );
    assert!(
        olds > 100 && news > 20,
        "{seen} états : {olds} anciens, {news} nouveaux"
    );
}

#[test]
fn un_fichier_neuf_est_absent_ou_entier() {
    let neuf = "/schemas/neuf.kyftopo";
    everywhere(
        disk,
        |disk| OpenFile::create(disk, Path::new(neuf), NEW, 1, Work::start(), Secrecy::Ordinary).is_ok(),
        |saved, after| match after.content(neuf) {
            None => assert!(!saved),
            Some(found) => assert_eq!(found, NEW),
        },
    );
}

/// Une version à moitié écrite ne passe jamais pour une version.
#[test]
fn une_version_est_absente_ou_entiere() {
    everywhere(
        disk,
        |disk| open_and_save(disk, Path::new(FILE), &versions()).is_ok(),
        |_, after| {
            for version in kept(after, Path::new(VERSIONS)) {
                assert_eq!(version, OLD);
            }
        },
    );
}

/// Toute la vie d'un travail : copie, copie suivante, enregistrement, retrait de la copie. Ce qui a été dit écrit se retrouve
/// toujours, dans le fichier ou dans la reprise (critères 17 et 18).
#[test]
fn le_travail_est_toujours_quelque_part() {
    let first = b"premier jet".to_vec();
    everywhere(
        disk,
        |disk| {
            let mut last = OLD.to_vec();
            let Ok(mut recovery) = Recovery::open(disk, Path::new(DRAFTS)) else {
                return last;
            };
            let work = Work::start();
            let mut draft = recovery.draft(work);
            if write_draft(&mut draft, disk, b"premier jet", 1).is_ok() {
                last = b"premier jet".to_vec();
            }
            if write_draft(&mut draft, disk, NEW, 2).is_ok() {
                last = NEW.to_vec();
            }
            let Ok((mut file, _)) = OpenFile::open(disk, Path::new(FILE), work) else {
                return last;
            };
            if let Ok(saved) = file.save(disk, &versions(), NEW, 2) {
                last = NEW.to_vec();
                draft.retire(disk, &saved);
            }
            recovery.close(disk);
            last
        },
        |last, after| {
            let file = after.content(FILE).unwrap();
            let found = leftovers(after, Path::new(DRAFTS)).unwrap();
            assert_eq!(found.unreadable, 0);
            let drafts: Vec<_> = found.found.iter().map(|copy| copy.read(after).unwrap()).collect();
            assert!(drafts.len() <= 1);
            for draft in &drafts {
                assert!(*draft == first || draft == NEW, "copie abîmée");
            }
            // Le dernier état dit écrit, ou celui d'après s'il a eu le temps d'arriver.
            let safe = |bytes: &[u8]| file == bytes || drafts.iter().any(|draft| draft == bytes);
            assert!(
                safe(last) || (*last != NEW && (safe(NEW) || safe(&first))),
                "perdu"
            );
        },
    );
}

/// Un reste vide n'est pas proposé, et son dossier s'en va.
#[test]
fn un_dossier_sans_copie_est_retire() {
    everywhere(
        disk,
        |disk| {
            Recovery::open(disk, Path::new(DRAFTS))
                .map(|mut recovery| drop(recovery.draft(Work::start())))
                .is_ok()
        },
        |_, after| {
            assert!(leftovers(after, Path::new(DRAFTS)).unwrap().found.is_empty());
            for folder in after.list(Path::new(DRAFTS)).unwrap() {
                // Sans verrou, on ne sait pas si une fenêtre s'ouvre : il reste, vide.
                assert!(
                    after
                        .list(&Path::new(DRAFTS).join(folder.name))
                        .unwrap()
                        .is_empty()
                );
            }
        },
    );
}
