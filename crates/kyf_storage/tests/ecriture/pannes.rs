//! Le disque refuse, à chaque étape et pour chaque raison (critères 14 et 15, invariant 8).

use crate::faux_disque::{Breakdown, FakeDress, When};
use crate::{FILE, FOLDER, NEW, OLD, VERSIONS, cause, disk, kept, open_and_save, temporaries, versions};
use kyf_storage::{Cause, Disk, Fault, OpenFile, Outside, Step, tidy};
use std::path::Path;
use std::time::Duration;

const CODES: [u32; 7] = [5, 32, 33, 39, 112, 1167, 1295];

#[test]
fn chaque_panne_a_chaque_etape() {
    let whole = disk();
    let (mut file, _) = OpenFile::open(&whole, Path::new(FILE)).unwrap();
    whole.restart();
    file.save(&whole, &versions(), NEW, 1).unwrap();
    let steps = whole.trace();
    let mut refused = 0;
    for (at, (name, path)) in steps.iter().enumerate() {
        for code in CODES {
            for (lasts, done_anyway) in [(false, false), (true, false), (false, true)] {
                let disk = disk();
                let (mut file, _) = OpenFile::open(&disk, Path::new(FILE)).unwrap();
                disk.restart();
                disk.break_down(Some(Breakdown {
                    at,
                    code,
                    lasts,
                    done_anyway,
                }));
                let result = file.save(&disk, &versions(), NEW, 1);
                disk.break_down(None);
                let what = format!("{name}, code {code}, dure : {lasts}, faite : {done_anyway} : {result:?}");

                // Le fichier est entier, et « Enregistré » n'est dit que s'il l'est.
                let found = disk.content(FILE).unwrap();
                assert!(found == OLD || found == NEW, "{what}");
                assert!(result.is_err() || found == NEW, "{what}");
                if found == NEW {
                    assert!(kept(&disk, Path::new(VERSIONS)).contains(&OLD.to_vec()), "{what}");
                }
                // Un fichier tenu un instant ne se voit pas.
                let passes = matches!(code, 5 | 32 | 33) && !matches!(*name, "write" | "flush");
                if passes && !lasts && !done_anyway {
                    assert!(result.is_ok(), "{what}");
                }
                if let Err(error) = result {
                    refused += 1;
                    let expected = match (*name, Fault::windows(code).cause) {
                        ("put_on", Cause::Refused) => Cause::RightsLost,
                        (_, cause) => cause,
                    };
                    assert_eq!(error.cause, expected, "{what}");
                    assert_eq!(error.system, Some(code), "{what}");
                    if path.starts_with(VERSIONS) {
                        assert_eq!(error.step, Step::Keep, "{what}");
                    }
                }
                // Aucun temporaire, sauf si c'est lui qu'on ne peut pas retirer, ou créé sans que le disque le dise.
                if *name != "remove" && !(*name == "create" && done_anyway) {
                    assert!(temporaries(&disk, Path::new(FOLDER)).is_empty(), "{what}");
                }

                // La panne finie, on recommence : jamais un faux conflit.
                assert_eq!(file.check(&disk).unwrap(), Outside::Same, "{what}");
                file.save(&disk, &versions(), NEW, 2)
                    .unwrap_or_else(|error| panic!("{what} puis {error}"));
                assert_eq!(disk.content(FILE).unwrap(), NEW);
                assert!(kept(&disk, Path::new(VERSIONS)).contains(&OLD.to_vec()), "{what}");
            }
        }
    }
    assert!(refused > 100, "{refused} refus seulement");
}

#[test]
fn chaque_panne_a_la_creation() {
    let neuf = "/schemas/neuf.kyftopo";
    let whole = disk();
    whole.restart();
    OpenFile::create(&whole, Path::new(neuf), NEW, 1).unwrap();
    for (at, (name, _)) in whole.trace().iter().enumerate() {
        for code in CODES {
            for (lasts, done_anyway) in [(false, false), (true, false), (false, true)] {
                let disk = disk();
                disk.restart();
                disk.break_down(Some(Breakdown {
                    at,
                    code,
                    lasts,
                    done_anyway,
                }));
                let result = OpenFile::create(&disk, Path::new(neuf), NEW, 1);
                disk.break_down(None);
                let found = disk.content(neuf);
                assert!(found.as_deref().is_none_or(|found| found == NEW));
                assert!(result.is_err() || found.is_some());
                if !(*name == "create" && done_anyway) {
                    assert!(temporaries(&disk, Path::new(FOLDER)).is_empty(), "{name} {code}");
                }
                // Recommencer réussit, même si le fichier était déjà là sans qu'on l'ait su.
                if result.is_err() {
                    OpenFile::create(&disk, Path::new(neuf), NEW, 1).unwrap();
                }
            }
        }
    }
}

#[test]
fn tenu_puis_rendu_s_ecrit_tout_seul() {
    let disk = disk();
    let (mut file, _) = OpenFile::open(&disk, Path::new(FILE)).unwrap();
    disk.hold(FILE, true);
    disk.event(When::Wait(4), |disk| disk.hold(FILE, false));
    file.save(&disk, &versions(), NEW, 1).unwrap();
    assert_eq!(disk.content(FILE).unwrap(), NEW);
    assert_eq!(disk.waits(), 5);
}

#[test]
fn tenu_longtemps_se_dit_sans_rien_ecrire() {
    let disk = disk();
    let (mut file, _) = OpenFile::open(&disk, Path::new(FILE)).unwrap();
    disk.hold(FILE, true);
    let error = file.save(&disk, &versions(), NEW, 1).unwrap_err();
    assert_eq!((error.cause, error.step), (Cause::Held, Step::Locate));
    assert_eq!(disk.waits(), 10);
    assert!(!disk.trace().iter().any(|(name, _)| *name == "create"));
}

/// Le code 5 d'un fichier que l'on tient n'est pas un manque de droits.
#[test]
fn acces_refuse_sur_un_fichier_tenu_se_dit_tenu() {
    for held in [true, false] {
        let disk = disk();
        let (mut file, _) = OpenFile::open(&disk, Path::new(FILE)).unwrap();
        file.skip_version();
        disk.restart();
        // Chaque tentative relit une fois et remplace deux fois. La onzième est la dernière.
        let first = 7;
        let last = first + 10 * 3 + 1;
        disk.break_down(Some(Breakdown {
            at: first,
            code: 5,
            lasts: true,
            done_anyway: false,
        }));
        disk.event(When::Before(last), move |disk| {
            assert_eq!(disk.trace().last().unwrap().0, "replace");
            disk.hold(FILE, held);
        });
        let error = file.save(&disk, &versions(), NEW, 1).unwrap_err();
        assert_eq!(error.cause, if held { Cause::Held } else { Cause::Refused });
        assert_eq!(error.step, Step::Replace);
        assert_eq!(disk.trace()[last].0, "replace");
    }
}

/// Un dossier qui porte le nom et l'âge d'un de nos temporaires.
#[test]
fn le_menage_ne_vise_pas_un_dossier() {
    let disk = disk();
    let trap = Path::new("/schemas/.ecriture-abc123.tmp");
    disk.make_folder(trap).unwrap();
    disk.tick(Duration::from_secs(100 * 3600));
    disk.restart();
    assert_eq!(tidy(&disk, Path::new(FOLDER)).unwrap(), 0);
    assert_eq!(disk.trace(), [("list", FOLDER.into())]);
}

#[test]
fn lecture_seule_n_est_pas_touche() {
    let disk = disk();
    let dress = FakeDress {
        rights: 7,
        read_only: true,
    };
    disk.set_dress(FILE, dress);
    assert_eq!(
        cause(open_and_save(&disk, Path::new(FILE), &versions())),
        Cause::ReadOnly
    );
    assert_eq!(disk.content(FILE).unwrap(), OLD);
    assert_eq!(disk.dress(FILE), dress);
}

#[test]
fn les_droits_suivent_le_contenu() {
    let disk = disk();
    disk.set_dress(
        FILE,
        FakeDress {
            rights: 3,
            read_only: false,
        },
    );
    open_and_save(&disk, Path::new(FILE), &versions()).unwrap();
    assert_eq!(disk.dress(FILE).rights, 3);
}

/// Sans version possible, rien n'est remplacé ; l'utilisateur peut passer outre.
#[test]
fn sans_version_l_enregistrement_attend_une_decision() {
    let disk = disk();
    let (mut file, _) = OpenFile::open(&disk, Path::new(FILE)).unwrap();
    disk.restart();
    // Le rang de l'écriture de la version, trouvé sur un autre disque. Le disque des versions est plein.
    let probe = crate::disk();
    let (mut other, _) = OpenFile::open(&probe, Path::new(FILE)).unwrap();
    probe.restart();
    other.save(&probe, &versions(), NEW, 1).unwrap();
    let at = probe
        .trace()
        .iter()
        .position(|(name, path)| *name == "write" && path.starts_with(VERSIONS))
        .unwrap();
    disk.break_down(Some(Breakdown {
        at,
        code: 112,
        lasts: false,
        done_anyway: false,
    }));
    let error = file.save(&disk, &versions(), NEW, 1).unwrap_err();
    assert_eq!((error.cause, error.step), (Cause::Full, Step::Keep));
    assert_eq!(disk.content(FILE).unwrap(), OLD);
    file.skip_version();
    file.save(&disk, &versions(), NEW, 2).unwrap();
    assert_eq!(disk.content(FILE).unwrap(), NEW);
}
