//! Le fichier change ailleurs pendant que nous l'écrivons (critères 11 et 12, invariant 10).

use crate::faux_disque::{Breakdown, FakeDress, WRITE, When};
use crate::{
    DRAFTS, FILE, FOLDER, NEW, OLD, VERSIONS, cause, disk, kept, temporaries, versions, write_draft,
};
use kyf_storage::{Cause, Fingerprint, OpenFile, Outside, Owner, Reason, Recovery, Secrecy, Step, Work};
use std::cell::Cell;
use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

const THEIRS: &[u8] = b"le contenu d'un autre poste";

/// Un autre programme écrit dans le fichier, ou le remplace, à chaque étape.
#[test]
fn change_a_chaque_etape_aucune_version_perdue() {
    let whole = disk();
    let (mut file, _) = OpenFile::open(&whole, Path::new(FILE), Work::start()).unwrap();
    whole.restart();
    file.save(&whole, &versions(), NEW, 1).unwrap();
    let steps = whole.trace();
    let mut conflicts = 0;
    for (rank, (name, path)) in steps.iter().enumerate() {
        for in_place in [true, false] {
            let disk = disk();
            let (mut file, _) = OpenFile::open(&disk, Path::new(FILE), Work::start()).unwrap();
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
    let (mut file, _) = OpenFile::open(&disk, Path::new(FILE), Work::start()).unwrap();
    file.skip_version();
    disk.restart();
    // Juste avant le remplacement.
    disk.event(When::Before(9), |disk| {
        assert_eq!(disk.trace().last().unwrap().0, "replace");
        disk.hold(FILE, true);
    });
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
    let (mut file, _) = OpenFile::open(&disk, Path::new(FILE), Work::start()).unwrap();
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

/// « Garder la mienne » n'a pas pu s'écrire : le fichier est à l'autre, et rien ne dit le contraire. Annuler tout ne le prouve pas non
/// plus.
#[test]
fn garder_la_mienne_sans_ecrire_ne_rend_pas_le_fichier_a_nous() {
    let disk = disk();
    let (mut file, _) = OpenFile::open(&disk, Path::new(FILE), Work::start()).unwrap();
    assert!(disk.other_writes(FILE, THEIRS));
    let theirs = Cause::Changed(Fingerprint::of(THEIRS));
    file.overrule(Fingerprint::of(THEIRS));
    disk.restart();
    disk.break_down(Some(Breakdown {
        at: 0,
        code: 112,
        lasts: true,
        done_anyway: false,
    }));
    assert!(file.save(&disk, &versions(), NEW, 1).is_err());
    disk.break_down(None);
    assert_eq!(disk.content(FILE).unwrap(), THEIRS);
    assert_eq!(cause(file.confirm(&disk, 2)), theirs);
    assert_eq!(
        file.check(&disk).unwrap(),
        Outside::Changed(Fingerprint::of(THEIRS))
    );
    // Le choix vaut encore, une fois le disque revenu.
    file.save(&disk, &versions(), NEW, 3).unwrap();
    assert_eq!(disk.content(FILE).unwrap(), NEW);
    file.confirm(&disk, 4).unwrap();
}

/// Rattaché à un fichier d'un autre contenu : ni preuve, ni remplacement sans l'accord de l'utilisateur.
#[test]
fn un_fichier_d_un_autre_contenu_n_est_pas_le_notre() {
    let disk = disk();
    let (mut file, _) = OpenFile::open(&disk, Path::new(FILE), Work::start()).unwrap();
    file.disown();
    let old = Cause::Changed(Fingerprint::of(OLD));
    assert_eq!(cause(file.confirm(&disk, 1)), old);
    assert_eq!(cause(file.save(&disk, &versions(), NEW, 2)), old);
    assert_eq!(disk.content(FILE).unwrap(), OLD);
    file.overrule(Fingerprint::of(OLD));
    file.save(&disk, &versions(), NEW, 3).unwrap();
    assert_eq!(file.check(&disk).unwrap(), Outside::Same);
}

/// Le choix portait sur un contenu précis. S'il change encore, la question se repose.
#[test]
fn garder_la_mienne_ne_vaut_que_pour_ce_qu_on_a_vu() {
    let disk = disk();
    let (mut file, _) = OpenFile::open(&disk, Path::new(FILE), Work::start()).unwrap();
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
    let (mut file, _) = OpenFile::open(&disk, Path::new(FILE), Work::start()).unwrap();
    disk.put(FILE, OLD);
    file.save(&disk, &versions(), NEW, 1).unwrap();
    // Et si l'autre a écrit exactement ce que nous allions écrire, il n'y a rien à remplacer.
    let (mut file, _) = OpenFile::open(&disk, Path::new(FILE), Work::start()).unwrap();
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
    OpenFile::create(&whole, Path::new(neuf), NEW, 1, Work::start(), Secrecy::Ordinary).unwrap();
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
            cause(OpenFile::create(
                &disk,
                Path::new(neuf),
                NEW,
                1,
                Work::start(),
                Secrecy::Ordinary
            )),
            Cause::Exists
        );
        assert_eq!(disk.content(neuf).unwrap(), THEIRS);
        assert!(temporaries(&disk, Path::new(FOLDER)).is_empty());
    }
}

#[test]
fn disparu_n_est_jamais_recree() {
    let disk = disk();
    let (mut file, _) = OpenFile::open(&disk, Path::new(FILE), Work::start()).unwrap();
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
    let (mut file, _) = OpenFile::open(&disk, Path::new(FILE), Work::start()).unwrap();
    disk.other_removes(FILE);
    disk.event(When::Wait(15), |disk| disk.put(FILE, OLD));
    file.save(&disk, &versions(), NEW, 1).unwrap();
    assert_eq!(disk.content(FILE).unwrap(), NEW);
}

#[test]
fn le_controle_de_fond_ne_relit_que_s_il_le_faut() {
    let disk = disk();
    let (mut file, _) = OpenFile::open(&disk, Path::new(FILE), Work::start()).unwrap();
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
    let (mut file, opened) = OpenFile::open(&disk, Path::new(FILE), Work::start()).unwrap();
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

/// Un remplacement refusé rend le fichier : un autre peut y écrire avant le suivant. On compare donc de nouveau.
#[test]
fn jamais_deux_remplacements_sans_comparer_entre_les_deux() {
    let whole = disk();
    let (mut file, _) = OpenFile::open(&whole, Path::new(FILE), Work::start()).unwrap();
    whole.restart();
    file.save(&whole, &versions(), NEW, 1).unwrap();
    let at = whole
        .trace()
        .iter()
        .position(|(name, path)| *name == "replace" && path == Path::new(FILE))
        .unwrap();
    for code in [5, 32] {
        let disk = disk();
        let (mut file, _) = OpenFile::open(&disk, Path::new(FILE), Work::start()).unwrap();
        disk.restart();
        disk.break_down(Some(Breakdown {
            at,
            code,
            lasts: false,
            done_anyway: false,
        }));
        disk.event(When::Before(at + 1), |disk| {
            assert!(disk.other_writes(FILE, THEIRS))
        });
        let result = file.save(&disk, &versions(), NEW, 1);
        assert_eq!(disk.content(FILE).unwrap(), THEIRS, "code {code}");
        assert_eq!(cause(result), Cause::Changed(Fingerprint::of(THEIRS)));
    }
}

/// Après un conflit, l'état d'ouverture n'est plus sur le disque : les deux états partent dans les versions.
#[test]
fn garder_la_mienne_garde_les_deux_autres() {
    let disk = disk();
    let (mut file, _) = OpenFile::open(&disk, Path::new(FILE), Work::start()).unwrap();
    assert!(disk.other_writes(FILE, THEIRS));
    file.overrule(Fingerprint::of(THEIRS));
    file.save(&disk, &versions(), NEW, 1).unwrap();
    let kept = |reason| versions().read(&disk, file.version(reason).unwrap()).unwrap();
    assert_eq!(kept(Reason::SetAside), THEIRS);
    assert_eq!(kept(Reason::Opened), OLD);
}

/// Un disque qui ne sait pas remplacer un fichier ouvert : l'autre façon ne sert que là, et seulement après une comparaison de plus.
#[test]
fn l_autre_facon_de_remplacer_compare_encore() {
    let whole = disk();
    whole.only_closed();
    let (mut file, _) = OpenFile::open(&whole, Path::new(FILE), Work::start()).unwrap();
    whole.restart();
    file.save(&whole, &versions(), NEW, 1).unwrap();
    assert_eq!(whole.content(FILE).unwrap(), NEW);
    let steps = whole.trace();
    let place = |wanted| {
        let mut steps = steps.iter();
        steps
            .position(|(name, path)| *name == wanted && path == Path::new(FILE))
            .unwrap()
    };
    let (first, last) = (place("replace"), place("replace_closed"));
    let between: Vec<_> = steps[first + 1..last].iter().map(|(name, _)| *name).collect();
    assert_eq!(between, ["read", "dress_of", "is_still"]);
    // Écrit pendant que le fichier est rendu : vu.
    let disk = disk();
    disk.only_closed();
    let (mut file, _) = OpenFile::open(&disk, Path::new(FILE), Work::start()).unwrap();
    disk.restart();
    disk.event(When::Before(first + 1), |disk| {
        assert!(disk.other_writes(FILE, THEIRS))
    });
    assert!(matches!(
        cause(file.save(&disk, &versions(), NEW, 1)),
        Cause::Changed(_)
    ));
    assert_eq!(disk.content(FILE).unwrap(), THEIRS);
    // Ailleurs, elle ne sert jamais, même quand le remplacement est refusé.
    for code in [5, 32, 112] {
        let whole = crate::disk();
        let (mut file, _) = OpenFile::open(&whole, Path::new(FILE), Work::start()).unwrap();
        whole.restart();
        file.save(&whole, &versions(), NEW, 1).unwrap();
        let mut steps = whole.trace().into_iter();
        let at = steps
            .position(|(name, path)| name == "replace" && path == Path::new(FILE))
            .unwrap();
        let disk = crate::disk();
        let (mut file, _) = OpenFile::open(&disk, Path::new(FILE), Work::start()).unwrap();
        disk.restart();
        disk.break_down(Some(Breakdown {
            at,
            code,
            lasts: true,
            done_anyway: false,
        }));
        file.save(&disk, &versions(), NEW, 1).unwrap_err();
        assert!(!disk.trace().iter().any(|(name, _)| *name == "replace_closed"));
    }
}

/// La version de l'autre ne peut pas s'écrire : celle de l'ouverture, déjà gardée, ne l'est pas deux fois.
#[test]
fn les_deux_etats_se_gardent_en_deux_fois_s_il_le_faut() {
    let whole = disk();
    let conflict = |disk: &crate::FakeDisk| {
        let (mut file, _) = OpenFile::open(disk, Path::new(FILE), Work::start()).unwrap();
        assert!(disk.other_writes(FILE, THEIRS));
        file.overrule(Fingerprint::of(THEIRS));
        disk.restart();
        file
    };
    conflict(&whole).save(&whole, &versions(), NEW, 1).unwrap();
    let count = whole.trace().len();
    for at in 0..count {
        let disk = disk();
        let mut file = conflict(&disk);
        disk.break_down(Some(Breakdown {
            at,
            code: 112,
            lasts: false,
            done_anyway: false,
        }));
        let result = file.save(&disk, &versions(), NEW, 1);
        disk.break_down(None);
        if disk.content(FILE).unwrap() != NEW {
            assert!(result.is_err());
            file.save(&disk, &versions(), NEW, 1).unwrap();
        }
        let mut found = kept(&disk, Path::new(VERSIONS));
        found.sort();
        assert_eq!(found, [OLD, THEIRS], "{at}");
    }
}

/// Deux chemins, un seul fichier : un lien, ou un second nom. Une copie du contenu n'est pas le fichier.
#[test]
fn le_meme_fichier_se_reconnait() {
    let disk = disk();
    disk.link("/lien", FOLDER);
    disk.second_name(FILE, "/schemas/second.kyftopo");
    disk.put("/schemas/copie.kyftopo", OLD);
    let (mut file, _) = OpenFile::open(&disk, Path::new(FILE), Work::start()).unwrap();
    let at = |file: &OpenFile, path: &str| file.is_at(&disk, Path::new(path));
    assert!(at(&file, FILE) && at(&file, "/lien/bureau.kyftopo") && at(&file, "/schemas/second.kyftopo"));
    assert!(!at(&file, "/schemas/copie.kyftopo") && !at(&file, "/schemas/absent.kyftopo"));
    // Enregistré, il se sépare de son second nom, qui garde l'ancien contenu.
    file.save(&disk, &versions(), NEW, 1).unwrap();
    assert!(at(&file, FILE) && !at(&file, "/schemas/second.kyftopo"));
    assert_eq!(disk.content("/schemas/second.kyftopo").unwrap(), OLD);
}

/// Tout est annulé : le fichier est relu vraiment, et sa preuve retire la copie de reprise.
#[test]
fn confirmer_prouve_que_le_fichier_a_toujours_ce_contenu() {
    let disk = disk();
    let work = Work::start();
    let (mut file, _) = OpenFile::open(&disk, Path::new(FILE), work).unwrap();
    let mut window = Recovery::open(&disk, Path::new(DRAFTS)).unwrap();
    let mut draft = window.draft(work);
    write_draft(&mut draft, &disk, NEW, 1).unwrap();
    disk.restart();
    let saved = file.confirm(&disk, 2).unwrap();
    assert!(disk.trace().iter().any(|(act, _)| *act == "read"));
    assert_eq!(saved.fingerprint(), Fingerprint::of(OLD));
    assert!(draft.retire(&disk, &saved));

    // Retirée sans preuve, elle ne revient pas ; un disque en panne la laisse, et le dit.
    write_draft(&mut draft, &disk, NEW, 3).unwrap();
    disk.restart();
    disk.break_down(Some(Breakdown {
        at: 0,
        code: 5,
        lasts: true,
        done_anyway: false,
    }));
    assert!(!draft.discard(&disk));
    disk.break_down(None);
    assert!(draft.discard(&disk) && draft.discard(&disk));

    // Changé ailleurs : aucune preuve.
    write_draft(&mut draft, &disk, NEW, 3).unwrap();
    assert!(disk.other_writes(FILE, THEIRS));
    assert_eq!(
        cause(file.confirm(&disk, 4)),
        Cause::Changed(Fingerprint::of(THEIRS))
    );
}

#[test]
fn ce_qui_interdit_d_ecrire_se_voit_des_l_ouverture() {
    let disk = disk();
    let (file, _) = OpenFile::open(&disk, Path::new(FILE), Work::start()).unwrap();
    assert_eq!(file.obstacle(&disk), None);
    // Tenu n'est pas interdit.
    disk.hold(FILE, true);
    assert_eq!(file.obstacle(&disk), None);
    disk.hold(FILE, false);
    let ordinary = FakeDress::default();
    for (dress, found) in [
        (
            FakeDress {
                read_only: true,
                ..ordinary
            },
            Cause::ReadOnly,
        ),
        (
            FakeDress {
                rights: 7 & !WRITE,
                ..ordinary
            },
            Cause::Refused,
        ),
        (
            FakeDress {
                encrypted: true,
                accounts: 2,
                ..ordinary
            },
            Cause::RightsLost,
        ),
    ] {
        disk.set_dress(FILE, dress);
        assert_eq!(file.obstacle(&disk), Some(found));
    }
}

#[test]
fn les_versions_d_un_fichier_viennent_la_plus_recente_d_abord() {
    let disk = disk();
    let versions = versions();
    for content in [OLD, NEW, THEIRS] {
        disk.tick(Duration::from_secs(60));
        let owner = Owner::File(Path::new(FILE));
        versions
            .keep(&disk, owner, Reason::Opened, content, Secrecy::Ordinary)
            .unwrap();
    }
    let found: Vec<(Duration, Secrecy, Vec<u8>)> = versions.of(&disk, Path::new(FILE)).collect();
    let contents: Vec<&[u8]> = found.iter().map(|(_, _, bytes)| bytes.as_slice()).collect();
    assert_eq!(contents, [THEIRS, NEW, OLD]);
    assert!(found[0].0 > found[1].0);
    assert_eq!(versions.of(&disk, Path::new("/schemas/autre.kyftopo")).count(), 0);
}
