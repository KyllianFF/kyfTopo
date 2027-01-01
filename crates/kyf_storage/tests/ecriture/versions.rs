//! Combien de versions restent, et lesquelles : ni trop, ni jamais la dernière d'un schéma.

use crate::faux_disque::{Breakdown, FakeDisk, When};
use crate::{FILE, VERSIONS, versions};
use kyf_storage::{Cause, Disk, Kind, LAST_VERSIONS, Owner, Reason, Secrecy, VERSIONS_ROOM, Version};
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
    versions().trim(disk, LAST_VERSIONS, room, &day);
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

/// Le réglage en garde plus, jamais moins de 50.
#[test]
fn on_peut_en_garder_plus_jamais_moins_que_cinquante() {
    let disk = midnight();
    for _ in 0..120 {
        disk.tick(Duration::from_secs(300));
        keep(&disk, FILE);
    }
    let day = |time: Duration| (time.as_secs() / DAY) as i64;
    for (last, left) in [(200, 120), (100, 100), (3, 50)] {
        versions().trim(&disk, last, VERSIONS_ROOM, &day);
        assert_eq!(list(&disk, FILE).len(), left, "{last}");
    }
}

/// « Effacer des versions… » : chacun garde sa dernière, un schéma sans fichier aussi, et rien d'autre que des versions ne part.
#[test]
fn effacer_les_anciennes_laisse_la_derniere_de_chacun() {
    let disk = midnight();
    keep(&disk, QUIET);
    for _ in 0..4 {
        disk.tick(Duration::from_secs(3_600));
        keep(&disk, FILE);
        keep_draft(&disk, "/reprises/a.kyftopo");
    }
    disk.tick(Duration::from_secs(3_600));
    let own = folder_of(&disk, FILE);
    let notes = format!("{}/notes.txt", own.replace('\\', "/"));
    disk.put(&notes, b"a quelqu'un");
    let (last, quiet) = (list(&disk, FILE)[0].clone(), list(&disk, QUIET));
    let weight = versions().weigh(&disk);
    let bytes: u64 = list(&disk, FILE).iter().chain(&quiet).map(|one| one.size).sum();
    assert_eq!(weight.spare, 6);
    assert!(weight.bytes > bytes, "les schémas sans fichier comptent aussi");

    let erased = versions().thin(&disk);
    assert_eq!((erased.gone, erased.left), (6, 0));
    assert_eq!(list(&disk, FILE), [last]);
    assert_eq!(list(&disk, QUIET), quiet);
    assert_eq!(counts(&disk, "unnamed-"), [1]);
    assert!(disk.content(&notes).is_some());
    assert_eq!(versions().weigh(&disk).spare, 0);
    assert_eq!(versions().thin(&disk).gone, 0);
}

/// Ce qui vient d'être gardé protège peut-être un enregistrement en cours ; une version datée d'après maintenant n'est pas la dernière ;
/// une version retenue par un autre programme se dit restée.
#[test]
fn effacer_les_anciennes_epargne_ce_qui_vient_d_etre_garde() {
    let disk = midnight();
    keep(&disk, FILE);
    disk.tick(Duration::from_secs(3_600));
    keep(&disk, FILE);
    disk.tick(Duration::from_secs(10));
    keep(&disk, FILE);
    disk.tick(Duration::from_secs(5));
    let kept = list(&disk, FILE);
    assert_eq!(versions().weigh(&disk).spare, 1);
    assert_eq!(versions().thin(&disk).gone, 1);
    assert_eq!(list(&disk, FILE), kept[..2]);

    disk.tick(Duration::from_secs(3_600));
    let own = folder_of(&disk, FILE);
    let at = |name: &str| format!("{}/{name}", own.replace('\\', "/"));
    let ahead = at(&format!(
        "{:012}-working-0123456789abcdef.kyftopo",
        disk.now().as_secs() + DAY
    ));
    disk.put(&ahead, b"son horloge avancait");
    disk.hold(&at(&kept[1].name), true);
    let erased = versions().thin(&disk);
    assert_eq!((erased.gone, erased.left), (1, 1));
    assert!(disk.content(&ahead).is_none());
    assert_eq!(list(&disk, FILE), kept[..2]);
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
    // La toute dernière vient d'être gardée : elle attend une minute.
    trim(&disk, 0);
    assert_eq!((counts(&disk, "unnamed-").len(), list(&disk, FILE).len()), (1, 1));
    disk.tick(Duration::from_secs(60));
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

/// Des versions datées de tant de secondes après maintenant, dans le dossier de ce fichier.
fn put_ahead(disk: &FakeDisk, path: &str, count: u64, ahead: u64) {
    versions()
        .keep(
            disk,
            Owner::File(Path::new(path)),
            Reason::Working,
            b"x",
            Secrecy::Ordinary,
        )
        .unwrap();
    let folder = folder_of(disk, path);
    for one in 0..count {
        let taken = disk.now().as_secs() + ahead + one;
        disk.put(
            &format!("{folder}/{taken:012}-working-{one:016x}.kyftopo"),
            b"avance",
        );
    }
}

/// Le dossier de ses versions.
fn folder_of(disk: &FakeDisk, path: &str) -> String {
    let version = list(disk, path).remove(0).name;
    let mut names = disk.names().into_iter();
    let own = names.rfind(|name| name.ends_with(&version)).unwrap();
    Path::new(&own).parent().unwrap().to_string_lossy().into_owned()
}

/// L'horloge avançait, puis elle est remise à l'heure : ce que l'on vient de garder reste, quelle que soit la raison, et ce qui est daté
/// d'après maintenant part d'abord quand la place manque.
#[test]
fn l_horloge_qui_recule_ne_retire_pas_ce_qui_vient_d_etre_garde() {
    for ahead in [5, 59, 61, 600, 365 * DAY] {
        for reason in [Reason::Opened, Reason::SetAside, Reason::GoingBack] {
            let disk = midnight();
            put_ahead(&disk, FILE, 60, ahead);
            for hour in 0_u8..4 {
                disk.tick(Duration::from_secs(1));
                let owner = Owner::File(Path::new(FILE));
                let kept = versions().keep(&disk, owner, reason, &[hour; 10], Secrecy::Ordinary);
                let kept = kept.unwrap().path().to_string_lossy().into_owned();
                for room in [VERSIONS_ROOM, 0] {
                    trim(&disk, room);
                    assert!(disk.content(&kept).is_some(), "{ahead} {reason:?} {hour} {room}");
                }
                if ahead > 100 {
                    assert!(
                        list(&disk, FILE).iter().all(|one| one.taken <= disk.now()),
                        "{ahead}"
                    );
                }
            }
        }
    }
}

/// Une avance de quelques secondes, d'un autre poste ou d'une autre fenêtre, n'est pas « après maintenant » : ces versions-là comptent
/// parmi les cinquante. Au-delà d'une minute, elles ne prennent la place de personne.
#[test]
fn quelques_secondes_d_avance_comptent_comme_maintenant() {
    for (ahead, left) in [(3, 50), (59, 50), (3_600, 61)] {
        let disk = midnight();
        put_ahead(&disk, FILE, 0, 0);
        let folder = folder_of(&disk, FILE);
        for one in 0..60 {
            let taken = disk.now().as_secs() + ahead;
            disk.put(&format!("{folder}/{taken:012}-working-{one:016x}.kyftopo"), b"x");
        }
        // Elles viennent d'arriver : le ménage attend une minute.
        trim(&disk, VERSIONS_ROOM);
        assert_eq!(list(&disk, FILE).len(), 61, "{ahead}");
        disk.tick(Duration::from_secs(120));
        trim(&disk, VERSIONS_ROOM);
        assert_eq!(list(&disk, FILE).len(), left, "{ahead}");
    }
}

/// Un état déjà gardé, mais daté d'après maintenant, partirait d'abord : il se garde de nouveau.
#[test]
fn un_exemplaire_date_du_futur_ne_vaut_pas_pour_maintenant() {
    let disk = midnight();
    let keep = || {
        versions()
            .keep(
                &disk,
                Owner::File(Path::new(FILE)),
                Reason::Opened,
                b"a",
                Secrecy::Ordinary,
            )
            .unwrap()
            .path()
            .to_owned()
    };
    let kept = keep();
    let folder = folder_of(&disk, FILE);
    let content = disk.content(&kept.to_string_lossy()).unwrap();
    let end = kept.file_name().unwrap().to_string_lossy()[12..].to_owned();
    disk.other_removes(&kept.to_string_lossy());
    disk.put(
        &format!("{folder}/{:012}{end}", disk.now().as_secs() + DAY),
        &content,
    );
    let again = keep();
    assert_eq!(list(&disk, FILE).len(), 2);
    trim(&disk, 0);
    assert!(disk.content(&again.to_string_lossy()).is_some());
    // S'il n'y a que lui, c'est la dernière de ce fichier : elle reste.
    disk.other_removes(&again.to_string_lossy());
    disk.put(
        &format!("{folder}/{:012}{end}", disk.now().as_secs() + DAY),
        &content,
    );
    trim(&disk, 0);
    assert_eq!(list(&disk, FILE).len(), 1);
}

fn follow(disk: &FakeDisk) -> bool {
    versions()
        .follow(disk, Path::new(FILE), Path::new(OTHER), None)
        .is_ok()
}

/// Un fichier déplacé : toutes ses versions vont à sa nouvelle place, et s'y relisent.
#[test]
fn les_versions_suivent_leur_fichier() {
    let disk = midnight();
    assert!(follow(&disk), "rien à déplacer n'est pas un échec");
    for _ in 0..3 {
        disk.tick(Duration::from_secs(60));
        keep(&disk, FILE);
    }
    let own = list(&disk, FILE);
    assert!(follow(&disk));
    assert_eq!((list(&disk, FILE), list(&disk, OTHER)), (Vec::new(), own.clone()));
    let read = |one: &Version| versions().read_one(&disk, Path::new(OTHER), one).is_ok();
    assert!(own.iter().all(read));
    // Le même fichier, écrit autrement.
    let capitals = OTHER.to_uppercase();
    let done = versions().follow(&disk, Path::new(OTHER), Path::new(&capitals), None);
    assert!(done.is_ok());
    assert_eq!(list(&disk, OTHER), own);
}

/// Une place qui a déjà des versions n'en reçoit pas d'autres : les deux listes restent telles quelles, même après le ménage.
#[test]
fn une_place_qui_a_deja_des_versions_ne_recoit_rien() {
    for (theirs, ours) in [(1, 1), (50, 50), (1, 50), (50, 1)] {
        let disk = midnight();
        for (path, count) in [(OTHER, theirs), (FILE, ours)] {
            for _ in 0..count {
                disk.tick(Duration::from_secs(60));
                keep(&disk, path);
            }
        }
        let before = (list(&disk, FILE), list(&disk, OTHER));
        assert!(follow(&disk));
        disk.tick(Duration::from_secs(120));
        trim(&disk, VERSIONS_ROOM);
        assert_eq!((list(&disk, FILE), list(&disk, OTHER)), before);
    }
}

/// La place était vide quand on a retrouvé le fichier, et l'écriture vient d'y garder un état : les versions suivent. Une seule
/// version d'avant, et rien ne bouge.
#[test]
fn ce_que_l_ecriture_vient_de_garder_n_empeche_rien() {
    for (has_older, expected) in [(false, (0, 3)), (true, (2, 2))] {
        let disk = midnight();
        for _ in 0..2 {
            disk.tick(Duration::from_secs(60));
            keep(&disk, FILE);
        }
        if has_older {
            keep(&disk, OTHER);
        }
        disk.tick(Duration::from_secs(1));
        let since = disk.now();
        keep(&disk, OTHER);
        let done = versions().follow(&disk, Path::new(FILE), Path::new(OTHER), Some(since));
        assert!(done.is_ok());
        assert_eq!((list(&disk, FILE).len(), list(&disk, OTHER).len()), expected);
    }
}

/// L'autre fenêtre a tout déplacé et retiré le dossier : Windows répond 3, « ce dossier n'existe pas ». Ce n'est pas un échec.
#[test]
fn un_dossier_retire_par_l_autre_fenetre_n_est_pas_un_echec() {
    let start = || {
        let disk = midnight();
        for _ in 0..3 {
            disk.tick(Duration::from_secs(60));
            keep(&disk, FILE);
        }
        disk.restart();
        disk
    };
    let disk = start();
    let old = folder_of(&disk, FILE);
    disk.restart();
    assert!(follow(&disk));
    for at in 0..disk.operations() {
        let (disk, old) = (start(), old.clone());
        disk.event(When::Before(at), move |disk| {
            for name in disk.names().into_iter().filter(|name| name.starts_with(&old)) {
                disk.other_removes(&name);
            }
            let _ = disk.remove_folder(Path::new(&old));
        });
        assert!(follow(&disk), "{at}");
    }
}

/// Une panne à n'importe quelle étape : tout est à l'ancienne place, ou tout est à la nouvelle. Une panne qui dure peut en laisser des
/// deux côtés, jamais en perdre.
#[test]
fn une_panne_pendant_le_deplacement_ne_perd_aucune_version() {
    let start = || {
        let disk = midnight();
        for _ in 0..3 {
            disk.tick(Duration::from_secs(60));
            keep(&disk, FILE);
        }
        disk.restart();
        disk
    };
    let disk = start();
    assert!(follow(&disk));
    let operations = disk.operations();
    for at in 0..operations {
        for (code, lasts) in [(5, false), (5, true), (112, false), (112, true)] {
            for done_anyway in [false, true] {
                let disk = start();
                disk.break_down(Some(Breakdown {
                    at,
                    code,
                    lasts,
                    done_anyway,
                }));
                let is_done = follow(&disk);
                disk.break_down(None);
                let counts = (list(&disk, FILE).len(), list(&disk, OTHER).len());
                let what = format!("{at} {code} {lasts} {done_anyway} {is_done} {counts:?}");
                assert_eq!(counts.0 + counts.1, 3, "{what}");
                if !lasts {
                    assert!(counts == if is_done { (0, 3) } else { (3, 0) }, "{what}");
                }
            }
        }
    }
}

/// Un dossier illisible n'est pas un dossier vide.
#[test]
fn un_dossier_de_versions_illisible_se_dit() {
    let disk = midnight();
    assert_eq!(list(&disk, FILE), []);
    keep(&disk, FILE);
    for code in [5, 53, 1117] {
        disk.restart();
        disk.break_down(Some(Breakdown {
            at: 0,
            code,
            lasts: true,
            done_anyway: false,
        }));
        assert!(versions().list(&disk, Path::new(FILE)).is_err(), "{code}");
    }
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

/// L'autre fil, ou une autre fenêtre, efface les mêmes au même moment, et retire leur dossier : rien ne reste, et rien ne se dit resté.
#[test]
fn effacer_a_deux_ne_compte_rien_de_reste() {
    for rank in 0..12 {
        let disk = FakeDisk::default();
        keep(&disk, FILE);
        disk.tick(Duration::from_secs(60));
        keep(&disk, FILE);
        disk.event(When::Before(disk.operations() + rank), |disk| {
            assert_eq!(versions().erase(disk, Path::new(FILE)).left, 0);
        });
        let erased = versions().erase(&disk, Path::new(FILE));
        assert_eq!(erased.left, 0, "{rank}");
        assert!(list(&disk, FILE).is_empty(), "{rank}");
    }
}
