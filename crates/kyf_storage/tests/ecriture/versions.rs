//! Combien de versions restent, et lesquelles : ni trop, ni jamais la dernière d'un schéma.

use crate::faux_disque::{Breakdown, FakeDisk};
use crate::{FILE, VERSIONS, versions};
use kyf_storage::{Cause, Disk, Kind, Owner, Reason, Secrecy, VERSIONS_ROOM, Version};
use std::path::{Path, PathBuf};
use std::time::Duration;

const DAY: u64 = 86_400;
const OTHER: &str = "/schemas/autre.kyftopo";
const QUIET: &str = "/schemas/ancien.kyftopo";

fn list(disk: &FakeDisk, path: &str) -> Vec<Version> {
    versions().list(disk, Path::new(path)).unwrap()
}

/// Le ménage, à l'heure de Greenwich.
fn trim(disk: &FakeDisk, room: u64) {
    trim_at(disk, room, 0);
}

/// Le ménage d'un poste en avance de tant d'heures.
fn trim_at(disk: &FakeDisk, room: u64, ahead: i64) {
    let day = |time: Duration| (time.as_secs() as i64 + ahead * 3_600).div_euclid(DAY as i64);
    versions().trim(disk, room, &day);
}

/// Combien de versions dans chaque dossier dont le nom commence ainsi.
fn counts(disk: &FakeDisk, start: &str) -> Vec<usize> {
    let mut folders = std::collections::BTreeMap::new();
    for name in disk.names() {
        if name.starts_with(&format!("{VERSIONS}/{start}")) && disk.content(&name).is_some() {
            *folders
                .entry(Path::new(&name).parent().unwrap().to_owned())
                .or_insert(0) += 1;
        }
    }
    folders.into_values().collect()
}

/// Garde un état jamais vu d'un schéma sans fichier.
fn keep_draft(disk: &FakeDisk, copy: &str) {
    disk.tick(Duration::from_secs(60));
    let bytes = disk.now().as_secs().to_string();
    let owner = Owner::Draft(Path::new(copy));
    versions()
        .keep(disk, owner, Reason::SetAside, bytes.as_bytes(), Secrecy::Ordinary)
        .unwrap();
}

/// Garde un état jamais vu. Il porte sa date.
fn keep(disk: &FakeDisk, path: &str) {
    let bytes = format!("{path} {}", disk.now().as_secs());
    let owner = Owner::File(Path::new(path));
    versions()
        .keep(disk, owner, Reason::Working, bytes.as_bytes(), Secrecy::Ordinary)
        .unwrap();
}

/// Minuit, un jour récent.
fn midnight() -> FakeDisk {
    let disk = FakeDisk::default();
    let next = 20_000 * DAY - disk.now().as_secs() % DAY;
    disk.tick(Duration::from_secs(next) - Duration::from_nanos(u64::from(disk.now().subsec_nanos())));
    disk
}

/// Critère 49. Cinq versions par jour pour l'un, une par jour pour l'autre, une seule le premier jour pour le troisième.
#[test]
fn soixante_jours_laissent_le_compte_exact() {
    let disk = midnight();
    let start = disk.now().as_secs() / DAY;
    keep(&disk, QUIET);
    for day in 0..60 {
        for _ in 0..5 {
            disk.tick(Duration::from_secs(3_600));
            keep(&disk, FILE);
        }
        keep(&disk, OTHER);
        trim(&disk, VERSIONS_ROOM);
        assert_eq!(list(&disk, QUIET).len(), 1, "jour {day}");
        assert_eq!(list(&disk, OTHER).len(), usize::min(day + 1, 50), "jour {day}");
        // 50 en dix jours, puis une par jour jusqu'à trente.
        let expected = usize::min(5 * (day + 1), 50) + (day + 1).clamp(10, 30) - 10;
        assert_eq!(list(&disk, FILE).len(), expected, "jour {day}");
        if day < 59 {
            disk.tick(Duration::from_secs(DAY - 5 * 3_600));
        }
    }
    let all = list(&disk, FILE);
    assert!(all.windows(2).all(|two| two[0].taken > two[1].taken));
    // De chaque vieux jour, la dernière : celle de cinq heures. Et aucun jour ne manque.
    let old: Vec<(u64, u64)> = all[50..]
        .iter()
        .map(|one| (one.taken.as_secs() / DAY - start, one.taken.as_secs() % DAY))
        .collect();
    let expected: Vec<(u64, u64)> = (30..50).rev().map(|day| (day, 5 * 3_600)).collect();
    assert_eq!(old, expected);
}

#[test]
fn la_place_se_rend_par_les_plus_anciennes_jamais_la_derniere() {
    let disk = midnight();
    let state = |path: &str, number: u8| {
        disk.tick(Duration::from_secs(60));
        let owner = Owner::File(Path::new(path));
        let kept = versions().keep(&disk, owner, Reason::Opened, &[number; 1_000], Secrecy::Ordinary);
        kept.unwrap();
    };
    state(QUIET, 0);
    for number in 1..=10 {
        state(FILE, number);
        state(OTHER, number);
    }
    trim(&disk, 21_000);
    assert_eq!((list(&disk, FILE).len(), list(&disk, OTHER).len()), (10, 10));
    trim(&disk, 20_999);
    assert_eq!((list(&disk, FILE).len(), list(&disk, OTHER).len()), (9, 10));
    trim(&disk, 10_000);
    assert_eq!((list(&disk, FILE).len(), list(&disk, OTHER).len()), (4, 5));
    let last = list(&disk, FILE)[0].clone();
    trim(&disk, 0);
    assert_eq!(list(&disk, FILE), [last]);
    assert_eq!((list(&disk, OTHER).len(), list(&disk, QUIET).len()), (1, 1));
}

/// Cinquante pour chacun, pas pour tous ensemble.
#[test]
fn un_schema_sans_fichier_n_efface_pas_les_versions_d_un_autre() {
    let disk = midnight();
    let (quiet, busy) = (
        "/local/reprise/a/schema-1.kyftopo",
        "/local/reprise/a/schema-2.kyftopo",
    );
    keep_draft(&disk, quiet);
    for _ in 0..60 {
        keep_draft(&disk, busy);
    }
    // Celui d'une version de kyfTopo où ils étaient tous ensemble.
    for at in 1..=60 {
        disk.make_folder(Path::new(&format!("{VERSIONS}/unnamed")))
            .unwrap();
        disk.put(
            &format!("{VERSIONS}/unnamed/{at:012}-set-aside-0123456789abcdef.kyftopo"),
            b"ancien",
        );
    }
    disk.tick(Duration::from_secs(40 * DAY));
    trim(&disk, VERSIONS_ROOM);
    assert_eq!(counts(&disk, "unnamed/"), [50]);
    let mut each = counts(&disk, "unnamed-");
    each.sort_unstable();
    assert_eq!(each, [1, 50]);
}

/// Un schéma écarté sans fichier a un dossier à lui : sans cela, des milliers dépasseraient la place pour toujours.
#[test]
fn la_derniere_d_un_schema_sans_fichier_rend_sa_place() {
    let disk = midnight();
    keep(&disk, FILE);
    for number in 0..5 {
        keep_draft(&disk, &format!("/local/reprise/a/schema-{number}.kyftopo"));
    }
    let each = 10;
    trim(&disk, 2 * each + list(&disk, FILE)[0].size);
    assert_eq!((counts(&disk, "unnamed-").len(), list(&disk, FILE).len()), (2, 1));
    trim(&disk, 0);
    assert_eq!((counts(&disk, "unnamed-").len(), list(&disk, FILE).len()), (0, 1));
}

/// 22 h 30 et 23 h 30 à Greenwich : deux jours à Paris, un seul à Londres ou à New York.
#[test]
fn un_jour_change_a_minuit_du_poste() {
    for (ahead, expected) in [(0, 51), (1, 52), (-5, 51)] {
        let disk = midnight();
        for wait in [22 * 3_600 + 1_800, 3_600] {
            disk.tick(Duration::from_secs(wait));
            keep(&disk, FILE);
        }
        disk.tick(Duration::from_secs(10 * DAY));
        for _ in 0..50 {
            disk.tick(Duration::from_secs(1));
            keep(&disk, FILE);
        }
        trim_at(&disk, VERSIONS_ROOM, ahead);
        assert_eq!(list(&disk, FILE).len(), expected, "{ahead}");
    }
}

/// Ce qui n'est pas une version ne s'efface pas, même au même endroit, même très vieux.
#[test]
fn le_menage_ne_touche_qu_a_nos_versions() {
    let disk = midnight();
    for _ in 0..60 {
        disk.tick(Duration::from_secs(60));
        keep(&disk, FILE);
    }
    let folder = disk
        .names()
        .into_iter()
        .find(|name| name.starts_with(VERSIONS))
        .map(|name| Path::new(&name).parent().unwrap().to_str().unwrap().to_owned())
        .unwrap();
    let version = "000000000001-opened-0123456789abcdef.kyftopo";
    let strangers = [
        format!("{folder}/notes.txt"),
        format!("{folder}/plan.kyftopo"),
        format!("{VERSIONS}/{version}"),
        format!("{VERSIONS}/photos/{version}"),
        format!("{VERSIONS}/photos/000000000002-opened-0123456789abcdef.kyftopo"),
        format!("{VERSIONS}/unnamed-photos/{version}"),
        format!("{VERSIONS}/unnamed0123456789abcdef/{version}"),
        format!("/schemas/{version}"),
    ];
    for name in ["photos", "unnamed-photos", "unnamed0123456789abcdef"] {
        disk.make_folder(Path::new(&format!("{VERSIONS}/{name}")))
            .unwrap();
    }
    disk.make_folder(Path::new("/schemas")).unwrap();
    for path in &strangers {
        disk.put(path, b"a l'utilisateur");
    }
    trim(&disk, 0);
    assert_eq!(list(&disk, FILE).len(), 1);
    for path in &strangers {
        assert!(disk.content(path).is_some(), "{path}");
    }
}

/// Une panne à n'importe quelle étape du ménage : la dernière de chacun reste.
#[test]
fn une_panne_pendant_le_menage_laisse_la_derniere() {
    let start = || {
        let disk = midnight();
        for _ in 0..4 {
            disk.tick(Duration::from_secs(60));
            keep(&disk, FILE);
            keep(&disk, OTHER);
        }
        disk.restart();
        disk
    };
    let disk = start();
    trim(&disk, 0);
    let operations = disk.operations();
    assert!(operations >= 9);
    for at in 0..operations {
        for lasts in [false, true] {
            let disk = start();
            let last = [FILE, OTHER].map(|path| list(&disk, path)[0].clone());
            disk.restart();
            disk.break_down(Some(Breakdown {
                at,
                code: 5,
                lasts,
                done_anyway: false,
            }));
            trim(&disk, 0);
            disk.break_down(None);
            assert_eq!(
                [FILE, OTHER].map(|path| list(&disk, path)[0].clone()),
                last,
                "{at}"
            );
        }
    }
}

/// Un état revenu longtemps après se garde de nouveau : l'ancien exemplaire peut s'en aller.
#[test]
fn un_etat_deja_garde_ne_compte_que_s_il_est_le_dernier() {
    let disk = midnight();
    let keep = |bytes: &[u8]| {
        disk.tick(Duration::from_secs(60));
        let owner = Owner::File(Path::new(FILE));
        versions()
            .keep(&disk, owner, Reason::GoingBack, bytes, Secrecy::Ordinary)
            .unwrap();
        list(&disk, FILE).len()
    };
    assert_eq!([keep(b"a"), keep(b"a"), keep(b"b"), keep(b"a")], [1, 1, 2, 3]);
}

#[test]
fn une_version_abimee_ou_d_un_autre_nom_ne_se_lit_pas() {
    let disk = midnight();
    keep(&disk, FILE);
    let version = list(&disk, FILE).remove(0);
    let read = |version: &Version| versions().read_one(&disk, Path::new(FILE), version);
    assert!(read(&version).is_ok());
    let path = disk
        .names()
        .into_iter()
        .find(|name| name.ends_with(&version.name))
        .unwrap();
    disk.put("/schemas/secret.kyftopo", b"ailleurs");
    for name in [
        "../../../schemas/secret.kyftopo",
        "/schemas/secret.kyftopo",
        "C:secret.kyftopo",
        "",
    ] {
        let name = name.to_owned();
        let error = read(&Version {
            name,
            ..version.clone()
        })
        .unwrap_err();
        assert_eq!(error.cause, Cause::Name);
    }
    disk.put(&path, b"abime");
    assert!(matches!(read(&version).unwrap_err().cause, Cause::Changed(_)));
    assert_eq!(versions().of(&disk, Path::new(FILE)).count(), 0);
    disk.other_removes(&path);
    assert_eq!(read(&version).unwrap_err().cause, Cause::Missing);
    // Un schéma jamais gardé n'a pas de dossier : ce n'est pas une erreur.
    assert!(list(&disk, OTHER).is_empty());
    let entries = disk.list(&PathBuf::from(VERSIONS)).unwrap();
    assert!(entries.iter().all(|entry| entry.kind == Kind::Folder));
}

/// « Supprimer pour de bon » : ses versions, nos temporaires et son dossier. Ni celles d'un autre schéma, ni un fichier qui n'est pas à nous.
#[test]
fn effacer_les_versions_d_un_seul_schema() {
    let disk = FakeDisk::default();
    keep(&disk, FILE);
    disk.tick(Duration::from_secs(60));
    keep(&disk, FILE);
    keep(&disk, OTHER);
    let folder = |disk: &FakeDisk, path: &str| {
        let name = list(disk, path)[0].name.clone();
        let mut names = disk.names().into_iter();
        let place = names.find(|one| one.ends_with(&name)).unwrap();
        Path::new(&place).parent().unwrap().to_owned()
    };
    let own = folder(&disk, FILE);
    let at = |name: &str| format!("{}/{name}", own.to_str().unwrap().replace('\\', "/"));
    disk.put(&at(".ecriture-aaaaaa.tmp"), b"");
    let erased = versions().erase(&disk, Path::new(FILE));
    assert_eq!((erased.gone, erased.left), (3, 0));
    assert!(list(&disk, FILE).is_empty());
    assert!(disk.list(&own).is_err(), "son dossier vide s'en va");
    assert_eq!(list(&disk, OTHER).len(), 1);
    // Rien à effacer n'est pas un échec.
    let again = versions().erase(&disk, Path::new(FILE));
    assert_eq!((again.gone, again.left), (0, 0));

    keep(&disk, FILE);
    disk.put(&at("notes.txt"), b"a quelqu'un");
    let last = at(&list(&disk, FILE)[0].name);
    disk.hold(&last, true);
    let erased = versions().erase(&disk, Path::new(FILE));
    assert_eq!((erased.gone, erased.left), (0, 1));
    disk.hold(&last, false);
    assert_eq!(versions().erase(&disk, Path::new(FILE)).gone, 1);
    assert!(disk.content(&at("notes.txt")).is_some());
}
