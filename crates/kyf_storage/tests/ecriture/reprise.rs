//! Les copies de reprise, sur le faux disque (critères 17 et 18).

use crate::faux_disque::Breakdown;
use crate::write_draft;
use crate::{DRAFTS, FILE, NEW, OLD, VERSIONS, disk, kept, versions};
use kyf_storage::{Disk, Fingerprint, OpenFile, Reason, Recovery, Secrecy, Work, leftovers};
use std::path::Path;

fn root() -> &'static Path {
    Path::new(DRAFTS)
}

#[test]
fn une_fenetre_vivante_garde_ses_copies() {
    let disk = disk();
    let mut alive = Recovery::open(&disk, root()).unwrap();
    write_draft(&mut alive.draft(Work::start()), &disk, OLD, 1).unwrap();
    let mut dead = Recovery::open(&disk, root()).unwrap();
    write_draft(&mut dead.draft(Work::start()), &disk, NEW, 1).unwrap();
    write_draft(&mut dead.draft(Work::start()), &disk, OLD, 2).unwrap();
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
    write_draft(&mut dead.draft(Work::start()), &disk, NEW, 1).unwrap();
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
        write_draft(&mut dead.draft(Work::start()), &disk, content, 1).unwrap();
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
    let work = Work::start();
    let mut draft = recovery.draft(work);
    let (mut file, _) = OpenFile::open(&disk, Path::new(FILE), work).unwrap();
    write_draft(&mut draft, &disk, b"un", 1).unwrap();
    let first = file.save(&disk, &versions(), b"un", 1).unwrap();
    write_draft(&mut draft, &disk, b"deux", 2).unwrap();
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
    write_draft(&mut dead.draft(Work::start()), &disk, NEW, 1).unwrap();
    drop(dead);
    let copy = leftovers(&disk, root()).unwrap().found.remove(0);
    let wrong = versions()
        .keep(&disk, copy.owner(None), Reason::SetAside, OLD, Secrecy::Ordinary)
        .unwrap();
    let (copy, _) = copy.forget(&disk, &wrong).unwrap_err();
    let bytes = copy.read(&disk).unwrap();
    let right = versions()
        .keep(
            &disk,
            copy.owner(None),
            Reason::SetAside,
            &bytes,
            Secrecy::Ordinary,
        )
        .unwrap();
    copy.forget(&disk, &right).unwrap();
    assert!(kept(&disk, Path::new(VERSIONS)).contains(&NEW.to_vec()));
    assert!(disk.list(root()).unwrap().is_empty());
}

/// « Reprendre » : la copie passe dans la fenêtre courante avant de quitter l'ancienne.
#[test]
fn un_reste_repris_change_de_fenetre() {
    let disk = disk();
    let mut dead = Recovery::open(&disk, root()).unwrap();
    write_draft(&mut dead.draft(Work::start()), &disk, NEW, 1).unwrap();
    drop(dead);
    let mut alive = Recovery::open(&disk, root()).unwrap();
    let copy = leftovers(&disk, root()).unwrap().found.remove(0);
    let bytes = copy.read(&disk).unwrap();
    let kept = write_draft(&mut alive.draft(Work::start()), &disk, &bytes, 1).unwrap();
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
    let kept = write_draft(&mut dead.draft(Work::start()), &disk, NEW, 1).unwrap();
    let folder = kept.path().parent().unwrap().to_owned();
    drop(dead);
    disk.put(folder.join("notes.txt").to_str().unwrap(), b"a moi");
    disk.make_folder(&root().join("autre")).unwrap();
    disk.put("/local/reprise/autre/schema-1.kyftopo", b"a moi");
    let copy = leftovers(&disk, root()).unwrap().found.remove(0);
    let aside = versions()
        .keep(&disk, copy.owner(None), Reason::SetAside, NEW, Secrecy::Ordinary)
        .unwrap();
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

/// L'enregistrement d'un schéma ne dit rien de la copie d'un autre.
#[test]
fn la_copie_d_un_schema_ne_part_pas_pour_un_autre() {
    let disk = disk();
    let mut recovery = Recovery::open(&disk, root()).unwrap();
    let mut draft = recovery.draft(Work::start());
    write_draft(&mut draft, &disk, b"travail de A", 3).unwrap();
    let (mut other, _) = OpenFile::open(&disk, Path::new(FILE), Work::start()).unwrap();
    let saved = other.save(&disk, &versions(), b"travail de B", 9).unwrap();
    assert!(!draft.retire(&disk, &saved));
}

/// Même numéro, autre contenu : le numéro ment, la copie reste.
#[test]
fn une_copie_au_contenu_different_reste() {
    let disk = disk();
    let mut recovery = Recovery::open(&disk, root()).unwrap();
    let work = Work::start();
    let mut draft = recovery.draft(work);
    let (mut file, _) = OpenFile::open(&disk, Path::new(FILE), work).unwrap();
    write_draft(&mut draft, &disk, b"cinq", 5).unwrap();
    let saved = file.save(&disk, &versions(), b"cinq", 5).unwrap();
    write_draft(&mut draft, &disk, b"pas encore enregistre", 3).unwrap();
    assert!(!draft.retire(&disk, &saved));
}

/// Le même état, puis un état plus récent, suffisent. La fiche de reprise ne compte pas dans la comparaison.
#[test]
fn une_copie_part_pour_son_propre_travail() {
    let disk = disk();
    let work = Work::start();
    let mut recovery = Recovery::open(&disk, root()).unwrap();
    let mut draft = recovery.draft(work);
    let (mut file, _) = OpenFile::open(&disk, Path::new(FILE), work).unwrap();
    let write = |draft: &mut kyf_storage::Draft, content: &[u8], revision| {
        let card = [b"la fiche, puis ", content].concat();
        let content = Fingerprint::of(content);
        draft
            .write(&disk, &card, revision, content, Secrecy::Ordinary)
            .unwrap();
    };
    write(&mut draft, NEW, 4);
    let saved = file.save(&disk, &versions(), NEW, 4).unwrap();
    assert!(draft.retire(&disk, &saved));
    write(&mut draft, b"cinq", 5);
    let saved = file.save(&disk, &versions(), b"six", 6).unwrap();
    assert!(draft.retire(&disk, &saved));
    recovery.close(&disk);
    assert!(disk.list(root()).unwrap().is_empty());
}

/// Un ancien enregistrement ne retire pas la copie écrite après le retrait, même si son numéro a reculé.
#[test]
fn le_plus_grand_numero_reste_apres_un_retrait() {
    let disk = disk();
    let mut recovery = Recovery::open(&disk, root()).unwrap();
    let work = Work::start();
    let mut draft = recovery.draft(work);
    let (mut file, _) = OpenFile::open(&disk, Path::new(FILE), work).unwrap();
    write_draft(&mut draft, &disk, b"cinq", 5).unwrap();
    let saved = file.save(&disk, &versions(), b"six", 6).unwrap();
    assert!(draft.retire(&disk, &saved));
    write_draft(&mut draft, &disk, b"quatre", 4).unwrap();
    assert!(!draft.retire(&disk, &saved));
}

/// Un travail que l'on accepte de perdre : sa vieille copie va dans les versions. À chaque opération qui échoue, elle est encore ici ou
/// déjà là-bas, entière.
#[test]
fn une_vieille_copie_ecartee_ne_se_perd_pas() {
    let run = |broken: Option<Breakdown>| {
        let disk = disk();
        let mut draft = Recovery::open(&disk, root()).unwrap().draft(Work::start());
        write_draft(&mut draft, &disk, NEW, 1).unwrap();
        disk.restart();
        disk.break_down(broken);
        let is_gone = draft.set_aside(&disk, &versions(), Some(Path::new(FILE))).is_ok();
        let count = disk.trace().len();
        disk.break_down(None);
        let holds = |folder: &str| {
            let mut names = disk.names().into_iter().filter(|name| name.starts_with(folder));
            names.any(|name| disk.content(&name).unwrap() == NEW)
        };
        (is_gone, holds(DRAFTS), holds(VERSIONS), count)
    };
    let (is_gone, here, there, count) = run(None);
    assert!(is_gone && !here && there);
    for at in 0..count {
        for (code, lasts, done_anyway) in [(5, false, false), (32, true, false), (5, false, true)] {
            let broken = Breakdown {
                at,
                code,
                lasts,
                done_anyway,
            };
            let (is_gone, here, there, _) = run(Some(broken));
            assert!(here != there && is_gone == there, "{broken:?}");
        }
    }
}
