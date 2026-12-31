//! Le disque refuse, à chaque étape et pour chaque raison (critères 14 et 15, invariant 8).

use crate::faux_disque::{Breakdown, FakeDress, When};
use crate::{DRAFTS, FakeDisk};
use crate::{FILE, FOLDER, NEW, OLD, VERSIONS, cause, disk, kept, open_and_save, temporaries, versions};
use kyf_storage::{
    Cause, Disk, Fault, Fingerprint, OpenFile, Outside, Reason, Recovery, Secrecy, Step, Work, leftovers,
    tidy,
};
use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

const CODES: [u32; 7] = [5, 32, 33, 39, 112, 1167, 1295];

#[test]
fn chaque_panne_a_chaque_etape() {
    let whole = disk();
    let (mut file, _) = OpenFile::open(&whole, Path::new(FILE), Work::start()).unwrap();
    whole.restart();
    file.save(&whole, &versions(), NEW, 1).unwrap();
    let steps = whole.trace();
    let mut refused = 0;
    for (at, (name, path)) in steps.iter().enumerate() {
        for code in CODES {
            for (lasts, done_anyway) in [(false, false), (true, false), (false, true)] {
                let disk = disk();
                let (mut file, _) = OpenFile::open(&disk, Path::new(FILE), Work::start()).unwrap();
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
    OpenFile::create(&whole, Path::new(neuf), NEW, 1, Work::start(), Secrecy::Ordinary).unwrap();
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
                let result =
                    OpenFile::create(&disk, Path::new(neuf), NEW, 1, Work::start(), Secrecy::Ordinary);
                disk.break_down(None);
                let found = disk.content(neuf);
                assert!(found.as_deref().is_none_or(|found| found == NEW));
                assert!(result.is_err() || found.is_some());
                if !(*name == "create" && done_anyway) {
                    assert!(temporaries(&disk, Path::new(FOLDER)).is_empty(), "{name} {code}");
                }
                // Recommencer réussit, même si le fichier était déjà là sans qu'on l'ait su.
                if result.is_err() {
                    OpenFile::create(&disk, Path::new(neuf), NEW, 1, Work::start(), Secrecy::Ordinary)
                        .unwrap();
                }
            }
        }
    }
}

#[test]
fn tenu_puis_rendu_s_ecrit_tout_seul() {
    let disk = disk();
    let (mut file, _) = OpenFile::open(&disk, Path::new(FILE), Work::start()).unwrap();
    disk.hold(FILE, true);
    disk.event(When::Wait(4), |disk| disk.hold(FILE, false));
    file.save(&disk, &versions(), NEW, 1).unwrap();
    assert_eq!(disk.content(FILE).unwrap(), NEW);
    assert_eq!(disk.waits(), 5);
}

#[test]
fn tenu_longtemps_se_dit_sans_rien_ecrire() {
    let disk = disk();
    let (mut file, _) = OpenFile::open(&disk, Path::new(FILE), Work::start()).unwrap();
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
        let (mut file, _) = OpenFile::open(&disk, Path::new(FILE), Work::start()).unwrap();
        file.skip_version();
        disk.restart();
        // Quatre gestes par tentative : relire le fichier, ses droits, son nom, et remplacer. La onzième est la dernière.
        let first = 9;
        let last = first + 10 * 4;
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
        read_only: true,
        ..FakeDress::default()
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
            ..FakeDress::default()
        },
    );
    open_and_save(&disk, Path::new(FILE), &versions()).unwrap();
    assert_eq!(disk.dress(FILE).rights, 3);
}

/// Sans version possible, rien n'est remplacé ; l'utilisateur peut passer outre.
#[test]
fn sans_version_l_enregistrement_attend_une_decision() {
    let disk = disk();
    let (mut file, _) = OpenFile::open(&disk, Path::new(FILE), Work::start()).unwrap();
    disk.restart();
    // Le rang de l'écriture de la version, trouvé sur un autre disque. Le disque des versions est plein.
    let probe = crate::disk();
    let (mut other, _) = OpenFile::open(&probe, Path::new(FILE), Work::start()).unwrap();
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

/// Le dossier laisserait remplacer un fichier où il est interdit d'écrire. Nous, non.
#[test]
fn interdit_d_ecrire_n_est_pas_contourne() {
    let disk = disk();
    let (mut file, _) = OpenFile::open(&disk, Path::new(FILE), Work::start()).unwrap();
    disk.set_dress(
        FILE,
        FakeDress {
            rights: 5,
            ..FakeDress::default()
        },
    );
    disk.restart();
    let error = file.save(&disk, &versions(), NEW, 1).unwrap_err();
    assert_eq!((error.cause, error.step), (Cause::Refused, Step::Locate));
    assert_eq!(disk.content(FILE).unwrap(), OLD);
    assert!(!disk.trace().iter().any(|(name, _)| *name == "create"));
}

/// Quelqu'un resserre les droits pendant l'enregistrement : le fichier neuf ne les rouvre pas.
#[test]
fn les_droits_changes_en_route_sont_ceux_du_fichier_neuf() {
    let whole = disk();
    let (mut file, _) = OpenFile::open(&whole, Path::new(FILE), Work::start()).unwrap();
    whole.restart();
    file.save(&whole, &versions(), NEW, 1).unwrap();
    let steps = whole.trace();
    let last = steps
        .iter()
        .position(|(name, path)| *name == "replace" && path == Path::new(FILE))
        .unwrap();
    let narrow = FakeDress {
        rights: 3,
        ..FakeDress::default()
    };
    // Après la dernière lecture des droits, il reste un instant que rien ne ferme : le temps de vérifier le nom.
    for (rank, (name, _)) in steps.iter().enumerate().take(last - 1) {
        let disk = disk();
        let (mut file, _) = OpenFile::open(&disk, Path::new(FILE), Work::start()).unwrap();
        disk.restart();
        disk.event(When::Before(rank), move |disk| disk.set_dress(FILE, narrow));
        file.save(&disk, &versions(), NEW, 1).unwrap();
        assert_eq!(disk.content(FILE).unwrap(), NEW);
        assert_eq!(disk.dress(FILE), narrow, "avant {name} ({rank})");
        assert!(temporaries(&disk, Path::new(FOLDER)).is_empty());
    }
}

/// La version d'un fichier chiffré par Windows l'est aussi : sinon, son contenu se lirait à côté.
#[test]
fn la_version_d_un_fichier_chiffre_est_chiffree() {
    let disk = disk();
    let secret = FakeDress {
        encrypted: true,
        ..FakeDress::default()
    };
    disk.set_dress(FILE, secret);
    let (mut file, _) = OpenFile::open(&disk, Path::new(FILE), Work::start()).unwrap();
    file.save(&disk, &versions(), NEW, 1).unwrap();
    assert!(disk.dress(FILE).encrypted);
    let kept = file.version(Reason::Opened).unwrap();
    assert!(disk.dress(kept.path().to_str().unwrap()).encrypted);
}

/// Le remplaçant d'un fichier chiffré ne s'ouvrirait plus qu'à nous.
#[test]
fn un_fichier_chiffre_pour_plusieurs_n_est_pas_remplace() {
    let disk = disk();
    let shared = FakeDress {
        encrypted: true,
        accounts: 2,
        ..FakeDress::default()
    };
    disk.set_dress(FILE, shared);
    let (mut file, _) = OpenFile::open(&disk, Path::new(FILE), Work::start()).unwrap();
    disk.restart();
    let error = file.save(&disk, &versions(), NEW, 1).unwrap_err();
    assert_eq!((error.cause, error.step), (Cause::RightsLost, Step::Locate));
    assert_eq!(disk.content(FILE).unwrap(), OLD);
    assert!(!disk.trace().iter().any(|(name, _)| *name == "create"));
}

/// Ouvrir ne suit pas non plus un deux-points : ce serait un flux caché. Le disque n'est pas touché.
#[test]
fn un_flux_cache_ne_s_ouvre_pas() {
    for name in ["a:b.kyftopo", "a:b", "x.kyftopo:flux"] {
        let disk = disk();
        let path = format!("{FOLDER}/{name}");
        disk.put(&path, OLD);
        disk.restart();
        let error = OpenFile::open(&disk, Path::new(&path), Work::start()).unwrap_err();
        assert_eq!((error.cause, error.step), (Cause::Name, Step::Locate), "{name:?}");
        assert!(disk.trace().is_empty(), "{name:?}");
    }
}

/// Un appareil ou un canal n'est pas un fichier : le disque n'en sait rien. Un partage, si.
#[cfg(windows)]
#[test]
fn un_appareil_ne_s_ouvre_pas() {
    for path in [
        r"\\.\COM1",
        r"\\.\C:\a.kyftopo",
        r"\\.\pipe\a.kyftopo",
        r"\\?\pipe\a.kyftopo",
        r"\\?\GLOBALROOT\Device\a.kyftopo",
        r"\\?\Volume{0}\a.kyftopo",
        "//./pipe/a.kyftopo",
        "//?/pipe/a.kyftopo",
        r"\\poste\PIPE\a.kyftopo",
        r"\\?\UNC\poste\pipe\a.kyftopo",
        r"\\poste\mailslot\a.kyftopo",
    ] {
        let disk = disk();
        disk.restart();
        let opened = OpenFile::open(&disk, Path::new(path), Work::start()).unwrap_err();
        let made = OpenFile::create(&disk, Path::new(path), NEW, 1, Work::start(), Secrecy::Ordinary);
        assert_eq!(
            (opened.cause, made.unwrap_err().cause),
            (Cause::Name, Cause::Name),
            "{path}"
        );
        assert!(disk.trace().is_empty(), "{path}");
    }
    for path in [
        r"C:\a.kyftopo",
        r"\\?\C:\a.kyftopo",
        r"\\poste\partage\a.kyftopo",
        r"\\?\UNC\poste\partage\a.kyftopo",
        "//poste/partage/a.kyftopo",
    ] {
        assert!(kyf_storage::openable(Path::new(path)).is_ok(), "{path}");
    }
}

/// Le fichier n'est plus chiffré : rien n'est écrit, pas même un temporaire, avant un oui. Ses versions le restent.
#[test]
fn un_fichier_moins_protege_ne_recoit_rien() {
    let disk = secret_disk();
    let (mut file, _) = OpenFile::open(&disk, Path::new(FILE), Work::start()).unwrap();
    disk.set_dress(FILE, FakeDress::default());
    disk.restart();
    let error = file.save(&disk, &versions(), NEW, 1).unwrap_err();
    assert_eq!((error.cause, error.code()), (Cause::Exposed, "STO-013"));
    assert!(disk.trace().iter().all(|(act, _)| *act != "create"));
    assert_eq!(disk.content(FILE).unwrap(), OLD);
    file.protect(Secrecy::Ordinary, true);
    file.save(&disk, &versions(), NEW, 1).unwrap();
    assert_eq!(disk.content(FILE).unwrap(), NEW);
    let kept = kept(&disk, Path::new(VERSIONS));
    assert!(!kept.is_empty() && file.secrecy() == Secrecy::Encrypted);
    // Changé ailleurs : c'est cela qui se dit.
    file.protect(Secrecy::Ordinary, false);
    disk.put(FILE, b"un autre");
    let error = file.save(&disk, &versions(), OLD, 2).unwrap_err();
    assert!(matches!(error.cause, Cause::Changed(_)));
}

/// Windows écrirait ailleurs : sous un autre nom, dans un flux caché, ou vers un appareil.
#[test]
fn un_nom_que_windows_changerait_est_refuse() {
    for name in [
        "Reseau.",
        "Reseau ",
        "Reseau. .",
        "a:b.kyftopo",
        "a:b",
        "x.kyftopo:flux",
        "CON",
        "con.kyftopo",
        "NUL",
        "NUL.kyftopo",
        "NUL .kyftopo",
        "COM1.kyftopo",
        "LPT².kyftopo",
        "CONIN$",
        "a?.kyftopo",
        "a*b",
        "a<b",
        "a|b",
        "a\"b",
        "a\u{7}b",
        ".ecriture-abc123.tmp",
    ] {
        let disk = disk();
        // Le voisin qui porterait le nom changé.
        disk.put("/schemas/Reseau", OLD);
        disk.restart();
        let path = format!("{FOLDER}/{name}");
        assert!(
            OpenFile::create(&disk, Path::new(&path), NEW, 1, Work::start(), Secrecy::Ordinary).is_err(),
            "{name:?}"
        );
        assert!(
            !disk.trace().iter().any(|(name, _)| *name == "create"),
            "{name:?}"
        );
    }
    for name in [
        "Reseau.kyftopo",
        ".cache",
        "CONSEIL.kyftopo",
        "v1.2 (3).kyftopo",
        "été.kyftopo",
    ] {
        let path = format!("{FOLDER}/{name}");
        OpenFile::create(
            &disk(),
            Path::new(&path),
            NEW,
            1,
            Work::start(),
            Secrecy::Ordinary,
        )
        .unwrap();
    }
}

/// Un fichier créé à travers un lien reste celui-là, même si le lien mène ensuite ailleurs.
#[test]
fn un_fichier_cree_garde_son_vrai_chemin() {
    let disk = disk();
    disk.make_folder(Path::new("/autre")).unwrap();
    disk.put("/autre/neuf.kyftopo", OLD);
    disk.link("/lien", FOLDER);
    let (mut file, _) = OpenFile::create(
        &disk,
        Path::new("/lien/neuf.kyftopo"),
        OLD,
        1,
        Work::start(),
        Secrecy::Ordinary,
    )
    .unwrap();
    assert_eq!(file.target(), Path::new("/schemas/neuf.kyftopo"));
    disk.link("/lien", "/autre");
    file.save(&disk, &versions(), NEW, 2).unwrap();
    assert_eq!(disk.content("/schemas/neuf.kyftopo").unwrap(), NEW);
    assert_eq!(disk.content("/autre/neuf.kyftopo").unwrap(), OLD);
}

/// Le fichier, chiffré pour nous seuls.
fn secret_disk() -> FakeDisk {
    let disk = disk();
    disk.set_dress(
        FILE,
        FakeDress {
            encrypted: true,
            ..FakeDress::default()
        },
    );
    disk
}

/// Rien de ce qui vient d'un fichier chiffré ne s'écrit en clair, temporaires compris.
#[test]
fn les_reprises_et_les_deux_versions_d_un_fichier_chiffre_le_sont() {
    let disk = secret_disk();
    let work = Work::start();
    let (mut file, _) = OpenFile::open(&disk, Path::new(FILE), work).unwrap();
    assert_eq!(file.secrecy(), Secrecy::Encrypted);
    disk.restart();
    let watched = Rc::new(Cell::new(true));
    for rank in 0..60 {
        let watched = watched.clone();
        disk.event(When::After(rank), move |disk| {
            let (_, path) = disk.trace().last().unwrap().clone();
            let path = path.to_str().unwrap();
            let named = path.contains(".tmp") || path.ends_with(".kyftopo");
            if watched.get() && named && disk.content(path).is_some_and(|bytes| !bytes.is_empty()) {
                assert!(disk.dress(path).encrypted, "{path}");
            }
        });
    }
    let mut recovery = Recovery::open(&disk, Path::new(DRAFTS)).unwrap();
    let mut draft = recovery.draft(work);
    draft
        .write(&disk, NEW, 1, Fingerprint::of(NEW), file.secrecy())
        .unwrap();
    assert!(disk.other_writes(FILE, b"un autre"));
    file.overrule(Fingerprint::of(b"un autre"));
    file.save(&disk, &versions(), NEW, 1).unwrap();
    assert!(disk.trace().len() < 60);
    assert_eq!(kept(&disk, Path::new(VERSIONS)).len(), 2);
    watched.set(false);
    // Écarter ce reste demande une version chiffrée elle aussi.
    drop(recovery);
    let copy = leftovers(&disk, Path::new(DRAFTS)).unwrap().found.remove(0);
    let secrecy = copy.look.secrecy;
    assert_eq!(secrecy, Secrecy::Encrypted);
    let clear = versions()
        .keep(&disk, copy.owner(None), Reason::SetAside, NEW, Secrecy::Ordinary)
        .unwrap();
    let (copy, error) = copy.forget(&disk, &clear).unwrap_err();
    assert_eq!((error.cause, error.step), (Cause::RightsLost, Step::Remove));
    disk.tick(Duration::from_secs(1));
    let safe = versions()
        .keep(&disk, copy.owner(None), Reason::SetAside, NEW, secrecy)
        .unwrap();
    assert_ne!(safe.path(), clear.path());
    copy.forget(&disk, &safe).unwrap();
}

/// Le disque des versions ne chiffre pas : on le dit, et rien n'est écrit en clair.
#[test]
fn sans_chiffrement_la_version_s_arrete() {
    let disk = secret_disk();
    let (mut file, _) = OpenFile::open(&disk, Path::new(FILE), Work::start()).unwrap();
    disk.restart();
    // Le temporaire du fichier est créé, puis le disque perd ce pouvoir.
    disk.event(When::After(2), |disk| {
        assert_eq!(disk.trace().last().unwrap().0, "create");
        disk.never_encrypts("/");
    });
    let error = file.save(&disk, &versions(), NEW, 1).unwrap_err();
    assert_eq!(
        (error.cause, error.step, error.system),
        (Cause::RightsLost, Step::Keep, Some(6004))
    );
    assert_eq!(disk.content(FILE).unwrap(), OLD);
    assert!(kept(&disk, Path::new(VERSIONS)).is_empty());
    assert!(temporaries(&disk, Path::new(FOLDER)).is_empty());
}

/// Chiffré pendant qu'il est ouvert : les copies suivantes le savent dès le contrôle de fond.
#[test]
fn un_fichier_chiffre_en_route_se_voit() {
    let disk = disk();
    let (mut file, _) = OpenFile::open(&disk, Path::new(FILE), Work::start()).unwrap();
    assert_eq!(file.secrecy(), Secrecy::Ordinary);
    let secret = FakeDress {
        encrypted: true,
        ..FakeDress::default()
    };
    disk.set_dress(FILE, secret);
    assert_eq!(file.check(&disk).unwrap(), Outside::Same);
    assert_eq!(file.secrecy(), Secrecy::Encrypted);
}

/// Des droits qui changent sans arrêt : on renonce, et rien n'est remplacé.
#[test]
fn des_droits_qui_changent_sans_arret_se_disent() {
    let disk = disk();
    let (mut file, _) = OpenFile::open(&disk, Path::new(FILE), Work::start()).unwrap();
    file.skip_version();
    disk.restart();
    for rank in 0..200 {
        disk.event(When::After(rank), |disk| {
            let mut dress = disk.dress(FILE);
            dress.rights = dress.rights.wrapping_add(4);
            disk.set_dress(FILE, dress);
        });
    }
    let error = file.save(&disk, &versions(), NEW, 1).unwrap_err();
    assert_eq!((error.cause, error.step), (Cause::Held, Step::Dress));
    assert_eq!(disk.content(FILE).unwrap(), OLD);
    assert!(temporaries(&disk, Path::new(FOLDER)).is_empty());
}

/// Sous Windows, un dossier joint à `z:b.kyftopo` donne `z:b.kyftopo` : le dossier disparaît, et le fichier irait sur un autre lecteur.
/// En mémoire seulement : jamais un tel nom sur un vrai disque.
#[test]
fn un_chemin_sans_racine_est_refuse() {
    let disk = disk();
    disk.restart();
    for path in [
        PathBuf::from("bureau.kyftopo"),
        PathBuf::from("schemas/bureau.kyftopo"),
    ]
    .into_iter()
    .chain(cfg!(windows).then(|| Path::new(FOLDER).join("z:b.kyftopo")))
    {
        let made = OpenFile::create(&disk, &path, NEW, 1, Work::start(), Secrecy::Ordinary).unwrap_err();
        assert_eq!(made.cause, Cause::Name, "{path:?}");
        let opened = OpenFile::open(&disk, &path, Work::start()).unwrap_err();
        assert_eq!(opened.cause, Cause::Name, "{path:?}");
    }
    assert!(disk.trace().is_empty(), "rien n'a été demandé au disque");
}
