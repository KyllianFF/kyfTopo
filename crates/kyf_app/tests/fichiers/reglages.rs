//! Les réglages du poste : ce qui se lit d'un fichier quelconque, et ce qui se garde quand plusieurs fenêtres y écrivent.

use crate::faux_disque::{Breakdown, FakeDisk, When};
use crate::fils::Folder;
use kyf_app::display::Level;
use kyf_app::exporting::mask::Hidden;
use kyf_app::exporting::sheets::{MAX_FIELD, Paper, Sheets};
use kyf_app::file_texts::Moment;
use kyf_app::files::{ShelfDesk, ShelfJob};
use kyf_app::model::CableShape;
use kyf_app::settings::{
    ALL_KEPT, Change, Keeper, LAST_WAIT, Motion, NewLook, Settings, SettingsFile, Theme, page,
};
use kyf_storage::{Disk, SystemDisk};
use serde_json::{Value, json};
use std::time::Duration;

const FILE: &str = "/local/reglages/reglages.json";

fn file() -> SettingsFile {
    SettingsFile::new("/local/reglages".into())
}

fn theme(disk: &FakeDisk) -> Theme {
    file().read(disk).theme
}

fn keep(disk: &FakeDisk, theme: Theme) -> bool {
    file().keep(disk, &Change::Theme(theme))
}

fn written(disk: &FakeDisk) -> Value {
    serde_json::from_slice(&disk.content(FILE).unwrap()).unwrap()
}

/// Les fichiers mis de côté, avec ce qu'ils disent.
fn aside(disk: &FakeDisk) -> Vec<Vec<u8>> {
    let names = disk.names();
    let broken = names.iter().filter(|name| name.contains("reglages-abime-"));
    broken.map(|name| disk.content(name).unwrap()).collect()
}

#[test]
fn chaque_theme_se_garde_et_se_relit() {
    let disk = FakeDisk::default();
    assert_eq!(theme(&disk), Theme::System);
    assert_eq!(disk.names(), [""; 0]);
    for (wanted, word) in [
        (Theme::Dark, "dark"),
        (Theme::Light, "light"),
        (Theme::System, "system"),
    ] {
        assert!(keep(&disk, wanted));
        assert_eq!(theme(&disk), wanted);
        assert_eq!(written(&disk), json!({ "version": 1, "theme": word }));
    }
}

/// Chaque réglage se garde, se relit, et laisse les autres comme ils sont. Les valeurs de départ sont celles d'avant la page.
#[test]
fn chaque_reglage_se_garde_et_se_relit() {
    let start = Settings::default();
    assert_eq!(
        (start.text_size, start.motion, start.kept_versions),
        (100, Motion::All, 50)
    );
    assert!(start.has_grid && start.snaps && start.folder.is_none());
    assert!(!start.hidden.any() && !start.is_hidden_lost);
    assert_eq!(
        start.look,
        NewLook {
            shape: CableShape::Straight,
            level: Level::All
        }
    );
    let folder = std::env::temp_dir().join("Schémas d'essai");
    let hidden = Hidden {
        names: false,
        addresses: true,
    };
    // Le titre, la date et les pages ne valent que pour un schéma.
    let sheets = Sheets {
        paper: Paper::A3,
        has_block: false,
        has_legend: false,
        apart: [2].into(),
        title: "Titre d'essai".to_owned(),
        author: "Service d'essai".to_owned(),
        date: "01/01/2027".to_owned(),
    };
    let disk = FakeDisk::default();
    let mut expected = Settings::default();
    for change in [
        Change::Theme(Theme::Dark),
        Change::TextSize(130),
        Change::Motion(Motion::Essential),
        Change::Grid(false),
        Change::Snap(false),
        Change::Shape(CableShape::Curved),
        Change::Level(Level::Addresses),
        Change::Folder(Some(folder.clone())),
        Change::KeptVersions(200),
        Change::Hidden(hidden),
        Change::Sheets(sheets.clone()),
    ] {
        assert!(file().keep(&disk, &change), "{change:?}");
        expected.apply(&change);
        assert_eq!(file().read(&disk), expected, "{change:?}");
    }
    assert_eq!(expected.hidden, hidden);
    assert!(expected.sheets == sheets.kept() && expected.sheets.author == sheets.author);
    assert!(file().keep(&disk, &Change::Sheets(Sheets::default())));
    // Revenir au dossier de toujours ne laisse pas son chemin dans le fichier.
    assert!(file().keep(&disk, &Change::Folder(None)));
    assert!(file().read(&disk).folder.is_none());
    assert!(!written(&disk).to_string().contains("essai"));
    let changes = [Change::Folder(Some(folder)), Change::Sheets(sheets)];
    let traced = format!("{expected:?} {changes:?}");
    assert!(!traced.contains("essai"), "{traced}");
}

/// Un réglage qui ne veut rien dire vaut la valeur de départ, et ne coûte pas les autres.
#[test]
fn une_valeur_impossible_vaut_celle_de_depart() {
    let disk = FakeDisk::default();
    let odd = json!({
        "version": 1, "theme": "dark", "textSize": 1_000, "animations": 3, "showGrid": "non", "snap": null,
        "cables": "ronds", "labels": [], "folder": "ailleurs",
        "sheetPaper": "a0", "sheetBlock": 1, "sheetLegend": "oui", "sheetAuthor": ["moi"],
    });
    disk.put(FILE, odd.to_string().as_bytes());
    let expected = Settings {
        theme: Theme::Dark,
        ..Settings::default()
    };
    assert_eq!(file().read(&disk), expected);
    // Un auteur trop long, ou sur plusieurs lignes, tient dans son champ.
    let long = json!({ "version": 1, "sheetAuthor": format!("a\nb{}", "é".repeat(5_000)) });
    disk.put(FILE, long.to_string().as_bytes());
    let author = file().read(&disk).sheets.author;
    assert!(author.chars().count() <= MAX_FIELD && !author.contains('\n') && author.starts_with("a b"));
}

/// Un choix de confidentialité perdu se dit, et tout se masque jusqu'au choix suivant, même d'un lancement à l'autre. De même, le plus de
/// versions reste : une erreur n'en efface aucune.
#[test]
fn un_choix_perdu_se_dit_et_masque_tout() {
    let all = Hidden {
        names: true,
        addresses: true,
    };
    let huge = vec![b' '; 64 * 1024 + 1];
    for broken in [b"{".to_vec(), huge] {
        let disk = FakeDisk::default();
        disk.put(FILE, &broken);
        let lost = |kept: usize| {
            let read = file().read(&disk);
            assert!(read.is_hidden_lost);
            assert_eq!((read.hidden, read.kept_versions), (all, kept));
        };
        lost(ALL_KEPT);
        // Changer autre chose récrit le fichier : ce qui est perdu le reste.
        assert!(keep(&disk, Theme::Dark));
        lost(ALL_KEPT);
        assert!(file().keep(&disk, &Change::KeptVersions(50)));
        lost(50);
        let chosen = Hidden::default();
        assert!(file().keep(&disk, &Change::Hidden(chosen)));
        let read = file().read(&disk);
        assert!(!read.is_hidden_lost);
        assert_eq!((read.hidden, read.theme), (chosen, Theme::Dark));
    }
    // Un seul des deux est illisible : tout se masque, comme le dit la page.
    let disk = FakeDisk::default();
    disk.put(
        FILE,
        br#"{"hideNames":false,"hideAddresses":"oui","keptVersions":7}"#,
    );
    let read = file().read(&disk);
    assert!(read.is_hidden_lost);
    assert_eq!(read.hidden, all);
    assert_eq!(read.kept_versions, ALL_KEPT);
    // Le disque ne répond pas : on n'en sait rien non plus.
    disk.put(FILE, br#"{"hideNames":true}"#);
    disk.hold(FILE, true);
    assert!(file().read(&disk).is_hidden_lost);
    disk.hold(FILE, false);
    let read = file().read(&disk);
    assert!(read.hidden.names && !read.hidden.addresses && !read.is_hidden_lost);
}

/// Abîmé ou trop profond : les valeurs de départ, sans rien toucher. Il n'est mis de côté qu'au premier changement.
#[test]
fn un_fichier_abime_ne_perd_rien() {
    let deep = format!(
        "{{\"theme\":\"dark\",\"a\":{}{}}}",
        "[".repeat(5_000),
        "]".repeat(5_000)
    );
    for bytes in [
        b"{".to_vec(),
        b"[\"dark\"]".to_vec(),
        b"null".to_vec(),
        b"\xff\xfe\x00".to_vec(),
        vec![0; 300],
        deep.into_bytes(),
    ] {
        let disk = FakeDisk::default();
        disk.put(FILE, &bytes);
        assert_eq!(theme(&disk), Theme::System);
        assert_eq!(disk.content(FILE).unwrap(), bytes);
        assert!(aside(&disk).is_empty());
        assert!(keep(&disk, Theme::Dark));
        assert_eq!(theme(&disk), Theme::Dark);
        assert_eq!(aside(&disk), [bytes]);
    }
}

/// Trois copies au plus : les plus récentes.
#[test]
fn les_fichiers_abimes_ne_s_accumulent_pas() {
    let disk = FakeDisk::default();
    for rank in 1..=5 {
        disk.put(FILE, format!("abîmé {rank}").as_bytes());
        assert!(keep(&disk, Theme::Dark));
        disk.tick(Duration::from_secs(1));
    }
    assert_eq!(
        aside(&disk),
        [3, 4, 5].map(|rank| format!("abîmé {rank}").into_bytes())
    );
    assert_eq!(theme(&disk), Theme::Dark);
}

/// Au-delà de 64 Ko, il ne se lit pas, et n'est gardé nulle part. Juste en dessous, il se lit.
#[test]
fn un_fichier_trop_gros_ne_se_garde_pas() {
    let sized = |size: usize| {
        let (start, end) = ("{\"theme\":\"light\",\"a\":\"", "\"}");
        format!("{start}{}{end}", "x".repeat(size - start.len() - end.len()))
    };
    for (size, is_read) in [(64 * 1024, true), (64 * 1024 + 1, false)] {
        let disk = FakeDisk::default();
        disk.put(FILE, sized(size).as_bytes());
        assert_eq!(theme(&disk) == Theme::Light, is_read);
        assert_eq!(disk.content(FILE).unwrap().len(), size);
        if !is_read {
            assert!(keep(&disk, Theme::Dark));
            assert_eq!(
                written(&disk),
                json!({
                    "version": 1, "theme": "dark",
                    "keptVersions": null, "hideNames": null, "hideAddresses": null,
                })
            );
            assert!(aside(&disk).is_empty());
        }
    }
    // Le vrai disque, avec un fichier plus gros que tout ce que kyfTopo sait lire.
    let folder = Folder::new();
    let place = folder.folders().settings;
    std::fs::create_dir_all(&place).unwrap();
    let huge = std::fs::File::create(place.join("reglages.json")).unwrap();
    huge.set_len(200 * 1024 * 1024).unwrap();
    drop(huge);
    let file = SettingsFile::new(place.clone());
    assert!(file.keep(&SystemDisk, &Change::Theme(Theme::Dark)));
    assert_eq!(file.read(&SystemDisk).theme, Theme::Dark);
    let all = std::fs::read_dir(&place).unwrap().map(|entry| entry.unwrap());
    assert!(all.map(|entry| entry.metadata().unwrap().len()).sum::<u64>() < 1_000);
}

/// Vide, il a été coupé net : ce qu'il disait est perdu. Il n'y a rien à garder de côté.
#[test]
fn un_fichier_vide_est_perdu() {
    let disk = FakeDisk::default();
    disk.put(FILE, b"");
    let check = |theme: Theme| {
        let read = file().read(&disk);
        assert_eq!(read.theme, theme);
        assert!(read.is_hidden_lost && read.hidden.names && read.hidden.addresses);
        assert_eq!(read.kept_versions, ALL_KEPT);
    };
    check(Theme::System);
    assert!(keep(&disk, Theme::Light));
    check(Theme::Light);
    assert!(aside(&disk).is_empty());
}

/// Une version plus récente peut en garder plus : son nombre vaut. Un nombre qui ne veut rien dire n'efface rien.
#[test]
fn un_nombre_de_versions_inconnu_n_en_efface_pas() {
    let disk = FakeDisk::default();
    for (written, wanted) in [
        ("500", 500),
        ("50", 50),
        ("75", 75),
        ("7", ALL_KEPT),
        ("-1", ALL_KEPT),
        ("99999999999999999999999", ALL_KEPT),
        ("\"toutes\"", ALL_KEPT),
    ] {
        disk.put(FILE, format!("{{\"keptVersions\":{written}}}").as_bytes());
        assert_eq!(file().read(&disk).kept_versions, wanted, "{written}");
        let now = file().read(&disk);
        assert_eq!(page::is_fewer(&now, 50), wanted > 50, "{written}");
    }
}

/// Le ménage relit le réglage : une fenêtre restée à 50 n'efface pas ce qu'une autre vient de demander de garder. S'il ne se lit pas,
/// rien ne s'efface.
#[test]
fn le_menage_suit_le_reglage_d_une_autre_fenetre() {
    let left = |own: usize, page: Option<&[u8]>, is_held: bool| {
        let disk = FakeDisk::default();
        // Toutes du même jour, bien avant les trente derniers.
        let folder = "/local/versions/0123456789abcdef";
        disk.tick(Duration::from_secs(100 * 86_400));
        disk.make_folder(folder.as_ref()).unwrap();
        let day = (disk.now().as_secs() / 86_400 - 40) * 86_400;
        for rank in 0..250 {
            let name = format!("{folder}/{:012}-opened-0123456789abcdef.kyftopo", day + rank);
            disk.put(&name, b"une version inventee");
        }
        if let Some(page) = page {
            disk.put(FILE, page);
            disk.hold(FILE, is_held);
        }
        let place = |name: &str| std::path::Path::new("/local").join(name);
        let mut desk = ShelfDesk::new(
            disk.clone(),
            place("recents"),
            place("versions"),
            place("reglages"),
        );
        desk.run(ShelfJob::Trim(own, Moment::utc));
        disk.names()
            .iter()
            .filter(|name| name.starts_with(folder))
            .count()
    };
    let asks = |count: usize| format!("{{\"keptVersions\":{count}}}").into_bytes();
    // Le plus récent du jour est déjà parmi les derniers.
    assert_eq!(left(50, None, false), 50);
    assert_eq!(left(50, Some(&asks(50)), false), 50);
    assert_eq!(left(50, Some(&asks(200)), false), 200);
    assert_eq!(left(200, Some(&asks(50)), false), 200);
    for lost in [&b"{"[..], b"", b"{\"keptVersions\":null}"] {
        assert_eq!(left(50, Some(lost), false), 250);
    }
    assert_eq!(left(50, Some(&asks(50)), true), 250);
    // Cette fenêtre n'a pas pu le relire : elle n'efface rien non plus.
    assert_eq!(left(ALL_KEPT, Some(&asks(50)), false), 250);
}

/// Une case n'écrit qu'elle : celle que l'autre fenêtre vient de cocher le reste.
#[test]
fn deux_fenetres_cochent_chacune_la_leur() {
    for order in [[0, 1], [1, 0]] {
        let disk = FakeDisk::default();
        for rank in order {
            let change = [Change::Names(true), Change::Addresses(true)][rank].clone();
            assert!(file().keep(&disk, &change));
        }
        let read = file().read(&disk);
        assert!(read.hidden.names && read.hidden.addresses && !read.is_hidden_lost);
    }
}

/// Le fichier ne s'écrit pas : le fil le dit, garde les choix, et les écrit tous dès que c'est possible.
#[test]
fn un_choix_qui_ne_s_ecrit_pas_attend_et_se_dit() {
    let folder = Folder::new();
    let folders = folder.folders();
    // Un dossier à la place du fichier : rien ne s'y lit ni ne s'y écrit.
    let place = folders.settings.join("reglages.json");
    std::fs::create_dir_all(&place).unwrap();
    let (wake, woken) = std::sync::mpsc::channel();
    let mut keeper = Keeper::new(&folders).waking(move || {
        let _ = wake.send(());
    });
    assert!(keeper.unsaved().is_empty());
    let changes = [
        Change::Names(true),
        Change::KeptVersions(200),
        Change::Names(false),
    ];
    let wait = Duration::from_secs(30);
    for (rank, change) in changes.iter().enumerate() {
        keeper.keep(change.clone());
        woken.recv_timeout(wait).unwrap();
        assert_eq!(keeper.unsaved().len(), [1, 2, 2][rank]);
    }
    assert_eq!(
        keeper.unsaved(),
        [Change::KeptVersions(200), Change::Names(false)]
    );
    std::fs::remove_dir(&place).unwrap();
    woken.recv_timeout(wait).unwrap();
    assert!(keeper.unsaved().is_empty());
    let read = SettingsFile::new(folders.settings.clone()).read(&SystemDisk);
    assert_eq!((read.kept_versions, read.hidden), (200, Hidden::default()));
}

/// Le disque refuse jusqu'à la fermeture : le fil essaie encore avant de finir.
#[test]
fn la_fermeture_essaie_encore() {
    let folder = Folder::new();
    let folders = folder.folders();
    let place = folders.settings.join("reglages.json");
    std::fs::create_dir_all(&place).unwrap();
    let (wake, woken) = std::sync::mpsc::channel();
    let mut keeper = Keeper::new(&folders).waking(move || {
        let _ = wake.send(());
    });
    keeper.keep(Change::Addresses(true));
    woken.recv_timeout(Duration::from_secs(30)).unwrap();
    std::fs::remove_dir(&place).unwrap();
    keeper.finish(Duration::from_secs(30));
    let read = SettingsFile::new(folders.settings.clone()).read(&SystemDisk);
    assert!(read.hidden.addresses);
}

/// Une dizaine de choix, un disque lent, et la fenêtre qui se ferme : ils s'écrivent en une fois. Un par un, le temps laissé n'y suffit
/// pas, et les derniers se perdent.
#[test]
fn la_fermeture_ecrit_tout_en_une_fois() {
    let folder = Folder::new();
    let folders = folder.folders();
    let place = folders.settings.join("reglages.json");
    std::fs::create_dir_all(&place).unwrap();
    let (told, tells) = std::sync::mpsc::channel();
    let (go, goes) = std::sync::mpsc::channel::<()>();
    let goes = std::sync::Mutex::new(goes);
    let mut keeper = Keeper::new(&folders).waking(move || {
        let _ = told.send(());
        let _ = goes.lock().unwrap().recv();
    });
    // Le disque refuse le premier, et le fil attend là que les autres soient demandés.
    keeper.keep(Change::Theme(Theme::Dark));
    tells.recv_timeout(Duration::from_secs(30)).unwrap();
    for change in [
        Change::TextSize(115),
        Change::Motion(Motion::Still),
        Change::Grid(false),
        Change::Snap(false),
        Change::Shape(CableShape::Curved),
        Change::KeptVersions(200),
        Change::Names(true),
        Change::Addresses(true),
    ] {
        keeper.keep(change);
    }
    keeper.leave();
    go.send(()).unwrap();
    tells.recv_timeout(Duration::from_secs(30)).unwrap();
    assert_eq!(keeper.unsaved().len(), 9, "les choix se tentent un par un");
    std::fs::remove_dir(&place).unwrap();
    drop(go);
    assert!(keeper.ending().wait(LAST_WAIT, &|| false));
    let read = SettingsFile::new(folders.settings.clone()).read(&SystemDisk);
    assert!(read.hidden.names && read.hidden.addresses && !read.has_grid && !read.snaps);
    assert_eq!((read.theme, read.kept_versions), (Theme::Dark, 200));
}

/// Un antivirus tient le fichier au lancement, trois secondes : les réglages sont là quand même. Tenu sans fin, tout est perdu pour cette
/// fenêtre, cela se dit, et le fichier ne change pas.
#[cfg(windows)]
#[test]
fn un_fichier_tenu_au_lancement_se_relit() {
    use std::os::windows::fs::OpenOptionsExt;
    let folder = Folder::new();
    let file = SettingsFile::new(folder.folders().settings);
    assert!(file.keep(&SystemDisk, &Change::Theme(Theme::Dark)));
    let place = folder.folders().settings.join("reglages.json");
    let alone = || {
        std::fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&place)
            .unwrap()
    };
    let held = alone();
    let held = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(3));
        drop(held);
    });
    let read = file.read(&SystemDisk);
    held.join().unwrap();
    assert!(read.theme == Theme::Dark && !read.is_hidden_lost, "{read:?}");
    let held = alone();
    let read = file.read(&SystemDisk);
    assert!(read.is_hidden_lost && read.is_all_lost && read.theme == Theme::System);
    drop(held);
    assert_eq!(file.read(&SystemDisk).theme, Theme::Dark);
}

/// Une fois la fenêtre partie : rien à écrire n'attend pas, un refus attend, et Windows qui s'arrête passe avant.
#[test]
fn la_fin_n_attend_que_ce_qui_reste() {
    let folder = Folder::new();
    let folders = folder.folders();
    let long = Duration::from_secs(600);
    let mut keeper = Keeper::new(&folders);
    let ending = keeper.ending();
    keeper.leave();
    assert!(ending.wait(Duration::ZERO, &|| false));
    keeper.keep(Change::Theme(Theme::Dark));
    keeper.leave();
    assert!(ending.wait(long, &|| false));
    let file = SettingsFile::new(folders.settings.clone());
    assert_eq!(file.read(&SystemDisk).theme, Theme::Dark);

    let place = folders.settings.join("reglages.json");
    std::fs::remove_file(&place).unwrap();
    std::fs::create_dir(&place).unwrap();
    keeper.keep(Change::Theme(Theme::Light));
    keeper.leave();
    assert!(!ending.wait(long, &|| true));
}

/// Un mot inconnu vaut la valeur de départ. Ce qu'une version plus récente a écrit reste, son numéro aussi.
#[test]
fn ce_que_l_on_ne_comprend_pas_reste() {
    for odd in [
        json!("sepia"),
        json!("Dark"),
        json!(3),
        json!(null),
        json!(["dark"]),
    ] {
        let disk = FakeDisk::default();
        let newer = json!({ "version": 9, "theme": odd, "grid": { "step": 12 } });
        disk.put(FILE, newer.to_string().as_bytes());
        assert_eq!(theme(&disk), Theme::System, "{odd}");
        assert_eq!(written(&disk), newer);
        assert!(keep(&disk, Theme::Dark));
        let kept = json!({ "version": 9, "theme": "dark", "grid": { "step": 12 } });
        assert_eq!(written(&disk), kept);
        assert!(aside(&disk).is_empty());
    }
}

/// À chaque opération, un refus du disque laisse l'ancien fichier ou le nouveau, entier, et rien ne s'écrit sur ce qui ne se lit pas.
#[test]
fn une_panne_laisse_un_fichier_entier() {
    let old = br#"{"version":1,"theme":"light"}"#;
    let count = {
        let disk = FakeDisk::default();
        disk.put(FILE, old);
        disk.restart();
        assert!(keep(&disk, Theme::Dark));
        disk.operations()
    };
    assert!(count > 3);
    let mut refused = 0;
    for at in 0..=count {
        // Accès refusé, puis disque plein.
        for code in [5, 112] {
            let disk = FakeDisk::default();
            disk.put(FILE, old);
            disk.restart();
            disk.break_down(Some(Breakdown {
                at,
                code,
                lasts: true,
                done_anyway: false,
            }));
            let is_kept = keep(&disk, Theme::Dark);
            disk.break_down(None);
            refused += usize::from(!is_kept);
            // Écrit, puis illisible au moment de le vérifier : le nouveau est entier, lui aussi.
            let is_new = theme(&disk) == Theme::Dark;
            assert!(
                is_new || !is_kept && disk.content(FILE).unwrap() == old,
                "{at} {code}"
            );
            assert_eq!(written(&disk)["version"], 1);
            assert!(aside(&disk).is_empty());
        }
    }
    assert!(refused > 0);
}

/// Un fichier abîmé, vide ou trop gros, et une panne ou une coupure à chaque opération : ce qui est perdu le reste, tout de suite, après
/// un nouvel essai et au lancement suivant. Ce qu'il disait se garde une fois, même après plusieurs essais.
#[test]
fn une_panne_n_oublie_pas_ce_qui_est_perdu() {
    let is_lost = |disk: &FakeDisk| {
        let read = file().read(disk);
        read.is_hidden_lost && read.hidden.names && read.hidden.addresses && read.kept_versions == ALL_KEPT
    };
    for broken in [b"{".to_vec(), Vec::new(), vec![b' '; 64 * 1024 + 1]] {
        let start = || {
            let disk = FakeDisk::default();
            disk.put(FILE, &broken);
            disk.restart();
            disk
        };
        let copies = if broken == b"{" {
            vec![broken.clone()]
        } else {
            Vec::new()
        };
        let count = {
            let disk = start();
            assert!(keep(&disk, Theme::Dark));
            disk.operations()
        };
        let mut refused = 0;
        for (at, code, lasts, done_anyway) in (0..=count).flat_map(|at| {
            let codes = [5, 32, 112].into_iter();
            codes.flat_map(move |code| (0..4).map(move |bits| (at, code, bits & 1 > 0, bits & 2 > 0)))
        }) {
            let place = format!("{} {at} {code} {lasts} {done_anyway}", broken.len());
            let disk = start();
            disk.break_down(Some(Breakdown {
                at,
                code,
                lasts,
                done_anyway,
            }));
            // Le fil réessaie, plus tard, tant que c'est refusé.
            for _ in 0..3 {
                refused += usize::from(!keep(&disk, Theme::Dark));
                disk.tick(Duration::from_secs(1));
            }
            disk.break_down(None);
            assert!(is_lost(&disk), "{place}");
            assert!(keep(&disk, Theme::Light), "{place}");
            assert!(is_lost(&disk) && theme(&disk) == Theme::Light, "{place}");
            assert_eq!(aside(&disk), copies, "{place}");
        }
        assert!(refused > 0);
        for rank in 0..=count {
            let disk = start();
            disk.crash(When::During(rank));
            keep(&disk, Theme::Dark);
            for disk in disk.after_reboot() {
                assert!(is_lost(&disk), "coupure {} {rank}", broken.len());
                assert!(keep(&disk, Theme::Light) && is_lost(&disk));
            }
        }
    }
}

/// Une coupure de courant rend l'ancien fichier ou le nouveau, jamais un mélange.
#[test]
fn une_coupure_ne_melange_rien() {
    let old = br#"{"version":1,"theme":"light"}"#;
    for rank in 0..40 {
        let disk = FakeDisk::default();
        disk.put(FILE, old);
        disk.restart();
        disk.crash(When::During(rank));
        keep(&disk, Theme::Dark);
        for disk in disk.after_reboot() {
            assert_ne!(theme(&disk), Theme::System, "{rank}");
        }
    }
}

/// Les deux fenêtres partent du même fichier. La dernière gagne, et ce que l'autre a changé à côté reste.
#[test]
fn deux_fenetres_la_derniere_gagne() {
    let disk = FakeDisk::default();
    assert!(keep(&disk, Theme::Light));
    let (one, other) = (file(), file());
    assert_eq!(one.read(&disk), other.read(&disk));
    assert!(one.keep(&disk, &Change::Theme(Theme::Dark)));
    let mut all = written(&disk);
    all["grid"] = json!(true);
    disk.put(FILE, all.to_string().as_bytes());
    assert!(other.keep(&disk, &Change::Theme(Theme::System)));
    assert_eq!(
        written(&disk),
        json!({ "version": 1, "theme": "system", "grid": true })
    );
}

/// Le vrai fil, sur le vrai disque : lire ne crée rien, et la fermeture attend le dernier choix.
#[test]
fn le_fil_garde_le_dernier_choix() {
    let folder = Folder::new();
    let folders = folder.folders();
    let mut keepers = [(); 2].map(|()| Keeper::new(&folders));
    assert_eq!(keepers[0].read(), Settings::default());
    assert!(!folders.settings.exists());
    for theme in [Theme::Dark, Theme::Light, Theme::Dark] {
        for keeper in &mut keepers {
            keeper.keep(Change::Theme(theme));
        }
    }
    for keeper in &mut keepers {
        keeper.finish(Duration::from_secs(30));
    }
    let file = SettingsFile::new(folders.settings.clone());
    assert_eq!(file.read(&SystemDisk).theme, Theme::Dark);
    assert!(!format!("{keepers:?} {folders:?}").contains("local"));
}
