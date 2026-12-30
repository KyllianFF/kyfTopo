//! Le fichier change ailleurs pendant que nous l'écrivons (critères 11 et 12, invariant 10).

use crate::faux_disque::When;
use crate::{FILE, FOLDER, NEW, OLD, VERSIONS, cause, disk, kept, temporaries, versions};
use kyf_storage::{Cause, Fingerprint, OpenFile, Outside, Reason, Step};
use std::cell::Cell;
use std::path::Path;
use std::rc::Rc;

const THEIRS: &[u8] = b"le contenu d'un autre poste";

/// Un autre programme écrit dans le fichier, ou le remplace, à chaque étape.
#[test]
fn change_a_chaque_etape_aucune_version_perdue() {
    let whole = disk();
    let (mut file, _) = OpenFile::open(&whole, Path::new(FILE)).unwrap();
    whole.restart();
    file.save(&whole, &versions(), NEW, 1).unwrap();
    let steps = whole.trace();
    let mut conflicts = 0;
    for (rank, (name, path)) in steps.iter().enumerate() {
        for in_place in [true, false] {
            let disk = disk();
            let (mut file, _) = OpenFile::open(&disk, Path::new(FILE)).unwrap();
            disk.restart();
            let wrote = Rc::new(Cell::new(true));
            let told = wrote.clone();
            disk.event(When::Before(rank), move |disk| {
                if in_place {
                    told.set(disk.other_writes(FILE, THEIRS));
                } else {
                    disk.put(FILE, THEIRS);
                }
            });
            let result = file.save(&disk, &versions(), NEW, 1);
            let found = disk.content(FILE).unwrap();
            let what = format!("avant {name} ({rank}), sur place : {in_place} : {result:?}");
            let window = *name == "replace" && path == Path::new(FILE);
            if window && in_place {
                // Nous tenons le fichier : l'autre est refusé, et recommencera.
                assert!(!wrote.get(), "{what}");
            } else if window {
                // La seule place où un remplacement passe inaperçu : entre deux appels qui se suivent.
                assert_eq!(found, NEW, "{what}");
                continue;
            }
            if !wrote.get() {
                assert_eq!(found, NEW, "{what}");
                continue;
            }
            assert_eq!(found, THEIRS, "{what}");
            match result {
                Err(error) => {
                    conflicts += 1;
                    assert_eq!(error.cause, Cause::Changed(Fingerprint::of(THEIRS)), "{what}");
                    assert!(matches!(error.step, Step::Compare | Step::Verify), "{what}");
                }
                // Changé après notre relecture : c'est une modification de plus, et elle se voit.
                Ok(_) => assert_eq!(
                    file.check(&disk).unwrap(),
                    Outside::Changed(Fingerprint::of(THEIRS)),
                    "{what}"
                ),
            }
            assert!(temporaries(&disk, Path::new(FOLDER)).is_empty(), "{what}");
        }
    }
    assert!(conflicts > 10, "{conflicts} conflits");
}

/// Celui qui tient le fichier le change avant de le rendre.
#[test]
fn change_pendant_l_attente_est_un_conflit() {
    let disk = disk();
    let (mut file, _) = OpenFile::open(&disk, Path::new(FILE)).unwrap();
    file.skip_version();
    disk.restart();
    // Juste avant le remplacement.
    disk.event(When::Before(7), |disk| disk.hold(FILE, true));
    disk.event(When::Wait(2), |disk| {
        assert!(disk.other_writes(FILE, THEIRS));
        disk.hold(FILE, false);
    });
    assert_eq!(
        cause(file.save(&disk, &versions(), NEW, 1)),
        Cause::Changed(Fingerprint::of(THEIRS))
    );
    assert_eq!(disk.content(FILE).unwrap(), THEIRS);
}

#[test]
fn garder_la_mienne_met_l_autre_dans_les_versions() {
    let disk = disk();
    let (mut file, _) = OpenFile::open(&disk, Path::new(FILE)).unwrap();
    assert!(disk.other_writes(FILE, THEIRS));
    let Cause::Changed(found) = cause(file.save(&disk, &versions(), NEW, 1)) else {
        panic!("un conflit")
    };
    file.overrule(found);
    file.save(&disk, &versions(), NEW, 1).unwrap();
    assert_eq!(disk.content(FILE).unwrap(), NEW);
    let aside = file.version(Reason::SetAside).unwrap();
    assert_eq!(versions().read(&disk, aside).unwrap(), THEIRS);
}

/// Le choix portait sur un contenu précis. S'il change encore, la question se repose.
#[test]
fn garder_la_mienne_ne_vaut_que_pour_ce_qu_on_a_vu() {
    let disk = disk();
    let (mut file, _) = OpenFile::open(&disk, Path::new(FILE)).unwrap();
    file.overrule(Fingerprint::of(THEIRS));
    disk.other_writes(FILE, b"encore autre chose");
    assert!(matches!(
        cause(file.save(&disk, &versions(), NEW, 1)),
        Cause::Changed(_)
    ));
    assert_eq!(disk.content(FILE).unwrap(), b"encore autre chose");
}

#[test]
fn le_meme_contenu_reecrit_ailleurs_n_est_pas_un_conflit() {
    let disk = disk();
    let (mut file, _) = OpenFile::open(&disk, Path::new(FILE)).unwrap();
    disk.put(FILE, OLD);
    file.save(&disk, &versions(), NEW, 1).unwrap();
    // Et si l'autre a écrit exactement ce que nous allions écrire, il n'y a rien à remplacer.
    let (mut file, _) = OpenFile::open(&disk, Path::new(FILE)).unwrap();
    disk.other_writes(FILE, THEIRS);
    disk.restart();
    file.save(&disk, &versions(), THEIRS, 2).unwrap();
    assert!(!disk.trace().iter().any(|(name, _)| *name == "replace"));
    assert!(temporaries(&disk, Path::new(FOLDER)).is_empty());
}

#[test]
fn un_fichier_cree_entre_temps_reste_intact() {
    let neuf = "/schemas/neuf.kyftopo";
    let whole = disk();
    whole.restart();
    OpenFile::create(&whole, Path::new(neuf), NEW, 1).unwrap();
    let place = whole
        .trace()
        .iter()
        .position(|(name, _)| *name == "place")
        .unwrap();
    for rank in 0..=place {
        let disk = disk();
        disk.restart();
        disk.event(When::Before(rank), move |disk| disk.put(neuf, THEIRS));
        assert_eq!(
            cause(OpenFile::create(&disk, Path::new(neuf), NEW, 1)),
            Cause::Exists
        );
        assert_eq!(disk.content(neuf).unwrap(), THEIRS);
        assert!(temporaries(&disk, Path::new(FOLDER)).is_empty());
    }
}

#[test]
fn disparu_n_est_jamais_recree() {
    let disk = disk();
    let (mut file, _) = OpenFile::open(&disk, Path::new(FILE)).unwrap();
    disk.other_removes(FILE);
    assert_eq!(file.check(&disk).unwrap(), Outside::Missing);
    let error = file.save(&disk, &versions(), NEW, 1).unwrap_err();
    assert_eq!((error.cause, error.step), (Cause::Missing, Step::Locate));
    assert_eq!(disk.content(FILE), None);
    // Revenu, il est comparé, puis l'enregistrement reprend.
    disk.put(FILE, OLD);
    file.save(&disk, &versions(), NEW, 1).unwrap();
}

/// Une synchronisation retire parfois le fichier avant de poser le nouveau.
#[test]
fn absent_un_instant_n_est_pas_introuvable() {
    let disk = disk();
    let (mut file, _) = OpenFile::open(&disk, Path::new(FILE)).unwrap();
    disk.other_removes(FILE);
    disk.event(When::Wait(15), |disk| disk.put(FILE, OLD));
    file.save(&disk, &versions(), NEW, 1).unwrap();
    assert_eq!(disk.content(FILE).unwrap(), NEW);
}

#[test]
fn le_controle_de_fond_ne_relit_que_s_il_le_faut() {
    let disk = disk();
    let (mut file, _) = OpenFile::open(&disk, Path::new(FILE)).unwrap();
    let reads = |disk: &crate::FakeDisk| disk.trace().iter().filter(|(name, _)| *name == "read").count();
    disk.restart();
    assert_eq!(file.check(&disk).unwrap(), Outside::Same);
    assert_eq!(reads(&disk), 0);
    disk.other_writes(FILE, OLD);
    assert_eq!(file.check(&disk).unwrap(), Outside::Same);
    assert_eq!(file.check(&disk).unwrap(), Outside::Same);
    assert_eq!(reads(&disk), 1);
    file.save(&disk, &versions(), NEW, 1).unwrap();
    disk.restart();
    assert_eq!(file.check(&disk).unwrap(), Outside::Same);
    assert_eq!(reads(&disk), 0);
}

#[test]
fn seul_l_etat_d_ouverture_est_garde() {
    let disk = disk();
    let (mut file, opened) = OpenFile::open(&disk, Path::new(FILE)).unwrap();
    for turn in 0..5u8 {
        file.save(&disk, &versions(), &[turn; 20], turn.into()).unwrap();
    }
    assert_eq!(kept(&disk, Path::new(VERSIONS)), [opened]);
    assert_eq!(
        versions()
            .read(&disk, file.version(Reason::Opened).unwrap())
            .unwrap(),
        OLD
    );
    // Le même état, ouvert et gardé une autre fois, n'est pas copié deux fois.
    disk.put(FILE, OLD);
    crate::open_and_save(&disk, Path::new(FILE), &versions()).unwrap();
    assert_eq!(kept(&disk, Path::new(VERSIONS)).len(), 1);
}
