//! Le vrai disque, dans un dossier que l'essai crée et retire.

use crate::{NEW, OLD, cause, kept, open_and_save, temporaries};
use kyf_storage::{
    Cause, Disk, MAX_FILE, OpenFile, Outside, Recovery, SystemDisk, Versions, leftovers, tidy,
};
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, SystemTime};

const DISK: SystemDisk = SystemDisk;

/// Un dossier à cet essai, retiré à la fin : dans celui que donne `KYFTOPO_ESSAI_DISQUE`, sinon parmi les fichiers temporaires du
/// système. Jamais dans un dossier synchronisé : un nuage recevrait tout ce qui s'y écrit.
pub struct Folder(pub PathBuf);

/// Un nuage marque ses dossiers : épinglé, libéré, ou point d'analyse. Ceux du dessus comptent aussi.
#[cfg(windows)]
fn is_synced(place: &Path) -> bool {
    let place = fs::canonicalize(place).unwrap();
    let marks = |folder| std::os::windows::fs::MetadataExt::file_attributes(&fs::metadata(folder).unwrap());
    place.ancestors().any(|folder| marks(folder) & 0x18_0400 != 0)
}

#[cfg(not(windows))]
fn is_synced(_place: &Path) -> bool {
    false
}

impl Folder {
    pub fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!(
            "kyftopo-ecriture-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let place = std::env::var_os("KYFTOPO_ESSAI_DISQUE").map_or_else(std::env::temp_dir, PathBuf::from);
        assert!(!is_synced(&place), "dossier synchronisé : en choisir un autre");
        let folder = place.join(name);
        fs::create_dir(&folder).unwrap();
        Self(fs::canonicalize(folder).unwrap())
    }

    pub fn versions(&self) -> Versions {
        Versions::new(self.0.join("versions"))
    }

    fn file(&self, name: &str, content: &[u8]) -> PathBuf {
        let path = self.0.join(name);
        fs::write(&path, content).unwrap();
        path
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn ouvrir_enregistrer_rouvrir() {
    let folder = Folder::new();
    let path = folder.file("bureau.kyftopo", OLD);
    let (mut file, opened) = OpenFile::open(&DISK, &path).unwrap();
    assert_eq!(opened, OLD);
    file.save(&DISK, &folder.versions(), NEW, 1).unwrap();
    assert_eq!(fs::read(&path).unwrap(), NEW);
    assert_eq!(kept(&DISK, &folder.0.join("versions")), [OLD]);
    assert_eq!(file.check(&DISK).unwrap(), Outside::Same);
    fs::write(&path, b"ailleurs").unwrap();
    assert!(matches!(file.check(&DISK).unwrap(), Outside::Changed(_)));
    assert!(matches!(
        cause(file.save(&DISK, &folder.versions(), OLD, 2)),
        Cause::Changed(_)
    ));
    assert_eq!(fs::read(&path).unwrap(), b"ailleurs");
    fs::remove_file(&path).unwrap();
    assert_eq!(file.check(&DISK).unwrap(), Outside::Missing);
    assert!(temporaries(&DISK, &folder.0).is_empty());
}

#[test]
fn creer_ne_remplace_jamais() {
    let folder = Folder::new();
    let path = folder.0.join("neuf.kyftopo");
    let (mut file, _) = OpenFile::create(&DISK, &path, OLD, 1).unwrap();
    assert_eq!(cause(OpenFile::create(&DISK, &path, NEW, 1)), Cause::Exists);
    assert_eq!(fs::read(&path).unwrap(), OLD);
    // Un fichier né ici n'a pas d'état d'ouverture à garder.
    file.save(&DISK, &folder.versions(), NEW, 2).unwrap();
    assert!(!folder.0.join("versions").exists());
    assert!(temporaries(&DISK, &folder.0).is_empty());
}

#[test]
fn un_dossier_disparu_est_injoignable() {
    let folder = Folder::new();
    let path = folder.0.join("absent").join("neuf.kyftopo");
    assert_eq!(cause(OpenFile::create(&DISK, &path, NEW, 1)), Cause::Unreachable);
}

#[test]
fn lecture_seule_reste_intact() {
    let folder = Folder::new();
    let path = folder.file("bureau.kyftopo", OLD);
    let before = fs::metadata(&path).unwrap().permissions();
    let mut locked = before.clone();
    locked.set_readonly(true);
    fs::set_permissions(&path, locked).unwrap();
    assert_eq!(
        cause(open_and_save(&DISK, &path, &folder.versions())),
        Cause::ReadOnly
    );
    assert!(fs::metadata(&path).unwrap().permissions().readonly());
    assert_eq!(fs::read(&path).unwrap(), OLD);
    fs::set_permissions(&path, before).unwrap();
}

#[test]
fn un_fichier_trop_grand_ne_se_lit_pas_en_entier() {
    let folder = Folder::new();
    let path = folder.0.join("enorme.kyftopo");
    File::create(&path).unwrap().set_len(MAX_FILE as u64 + 1).unwrap();
    assert_eq!(
        cause(OpenFile::open(&DISK, &path).map(|(_, bytes)| bytes.len())),
        Cause::TooLarge
    );
}

/// Un fichier vieux de tant d'heures.
fn aged(path: &Path, hours: u64) {
    let time = SystemTime::now() - Duration::from_secs(hours * 3600);
    File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(time)
        .unwrap();
}

/// Critère 19 : seuls nos vieux temporaires partent.
#[test]
fn le_menage_ne_touche_que_les_notres() {
    let folder = Folder::new();
    let ours = folder.file(".ecriture-abc123.tmp", b"");
    aged(&ours, 25);
    let others = [
        ".ecriture-abc1234.tmp",
        ".ecriture-abc12.tmp",
        "ecriture-abc123.tmp",
        ".ecriture-abc123.tmp.bak",
        ".ecriture-abc-23.tmp",
        "notes.tmp",
        "bureau.kyftopo",
    ];
    for name in others {
        aged(&folder.file(name, b"temoin"), 1000);
    }
    let young = folder.file(".ecriture-jeune1.tmp", b"temoin");
    aged(&young, 23);
    fs::create_dir(folder.0.join(".ecriture-dossie.tmp")).unwrap();
    let below = folder.0.join(".ecriture-dossie.tmp").join(".ecriture-abc123.tmp");
    fs::write(&below, b"temoin").unwrap();
    aged(&below, 1000);

    assert_eq!(tidy(&DISK, &folder.0).unwrap(), 1);
    assert!(!ours.exists());
    assert!(young.exists() && below.exists());
    for name in others {
        assert_eq!(fs::read(folder.0.join(name)).unwrap(), b"temoin", "{name}");
    }
}

#[test]
fn deux_fenetres_et_un_reste() {
    let folder = Folder::new();
    let root = folder.0.join("reprise");
    let mut alive = Recovery::open(&DISK, &root).unwrap();
    alive.draft().write(&DISK, OLD, 1).unwrap();
    let mut dead = Recovery::open(&DISK, &root).unwrap();
    let mut draft = dead.draft();
    draft.write(&DISK, OLD, 1).unwrap();
    draft.write(&DISK, NEW, 2).unwrap();
    drop(dead);
    let mut found = leftovers(&DISK, &root).unwrap().found;
    assert_eq!(found.len(), 1);
    let copy = found.remove(0);
    let bytes = copy.read(&DISK).unwrap();
    assert_eq!(bytes, NEW);
    let kept = alive.draft().write(&DISK, &bytes, 1).unwrap();
    copy.forget(&DISK, &kept).unwrap();
    assert_eq!(DISK.list(&root).unwrap().len(), 1);
}

#[cfg(unix)]
#[test]
fn un_lien_reste_un_lien() {
    let folder = Folder::new();
    let path = folder.file("bureau.kyftopo", OLD);
    let link = folder.0.join("lien.kyftopo");
    std::os::unix::fs::symlink(&path, &link).unwrap();
    open_and_save(&DISK, &link, &folder.versions()).unwrap();
    assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
    assert_eq!(fs::read(&path).unwrap(), NEW);
}

#[cfg(windows)]
mod windows {
    use super::*;
    use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const HIDDEN: u32 = 0x2;
    const TEMPORARY: u32 = 0x100;
    const PINNED: u32 = 0x8_0000;
    const WRITE_ATTRIBUTES: u32 = 0x100;
    const BACKUP_SEMANTICS: u32 = 0x0200_0000;
    const OPEN_REPARSE_POINT: u32 = 0x0020_0000;

    /// Un outil de Windows, sans fenêtre.
    fn tool(name: &str, arguments: &[&std::ffi::OsStr]) -> Vec<u8> {
        let tool = Path::new(&std::env::var_os("SystemRoot").unwrap())
            .join("System32")
            .join(name);
        let done = Command::new(tool)
            .args(arguments)
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .unwrap();
        assert!(done.status.success(), "{name}");
        done.stdout
    }

    /// Une jonction, vers un dossier. Le chemin court de `mklink` ne veut pas du préfixe des chemins longs.
    fn junction(link: &Path, to: &Path) {
        let plain = |path: &Path| path.to_str().unwrap().trim_start_matches(r"\\?\").to_owned();
        let (link, to) = (plain(link), plain(to));
        tool(
            "cmd.exe",
            &[
                "/c".as_ref(),
                "mklink".as_ref(),
                "/J".as_ref(),
                link.as_ref(),
                to.as_ref(),
            ],
        );
    }

    fn rights(path: &Path) -> String {
        let shown = String::from_utf8_lossy(&tool("icacls.exe", &[path.as_ref()])).into_owned();
        // Le chemin est au début de la première ligne.
        shown.replace(path.to_str().unwrap(), "")
    }

    #[test]
    fn les_droits_et_les_marques_sont_ceux_d_avant() {
        let folder = Folder::new();
        let path = folder.file("bureau.kyftopo", OLD);
        let zone = format!("{}:Zone.Identifier", path.display());
        fs::write(&zone, "[ZoneTransfer]\r\nZoneId=3\r\n").unwrap();
        let everyone = ["/inheritance:r", "/grant:r", "*S-1-1-0:F"].map(AsRef::as_ref);
        tool("icacls.exe", &[&[path.as_os_str()], &everyone[..]].concat());
        tool("attrib.exe", &["+P".as_ref(), path.as_ref()]);
        let before = rights(&path);
        assert_ne!(before, rights(&folder.file("ordinaire", b"")));

        open_and_save(&DISK, &path, &folder.versions()).unwrap();
        assert_eq!(fs::read(&path).unwrap(), NEW);
        assert_eq!(rights(&path), before);
        assert_eq!(fs::read(&zone).unwrap(), b"[ZoneTransfer]\r\nZoneId=3\r\n");
        let attributes = fs::metadata(&path).unwrap().file_attributes();
        assert_eq!(attributes & (PINNED | TEMPORARY | HIDDEN), PINNED);
    }

    /// Un fichier que kyfRev avait marqué « temporaire » redevient visible pour la synchronisation.
    #[test]
    fn temporaire_ne_reste_jamais() {
        let folder = Folder::new();
        let path = folder.0.join("bureau.kyftopo");
        let mut marked = File::options()
            .write(true)
            .create_new(true)
            .attributes(TEMPORARY)
            .open(&path)
            .unwrap();
        std::io::Write::write_all(&mut marked, OLD).unwrap();
        drop(marked);
        assert_ne!(fs::metadata(&path).unwrap().file_attributes() & TEMPORARY, 0);
        open_and_save(&DISK, &path, &folder.versions()).unwrap();
        assert_eq!(fs::metadata(&path).unwrap().file_attributes() & TEMPORARY, 0);
    }

    #[test]
    fn tenu_puis_rendu() {
        let folder = Folder::new();
        let path = folder.file("bureau.kyftopo", OLD);
        let (mut file, _) = OpenFile::open(&DISK, &path).unwrap();
        // Ouvert sans rien partager.
        let holder = File::options().read(true).share_mode(0).open(&path).unwrap();
        let release = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            drop(holder);
        });
        file.save(&DISK, &folder.versions(), NEW, 1).unwrap();
        release.join().unwrap();
        let holder = File::options().read(true).share_mode(0).open(&path).unwrap();
        assert_eq!(cause(file.save(&DISK, &folder.versions(), OLD, 2)), Cause::Held);
        drop(holder);
        assert_eq!(fs::read(&path).unwrap(), NEW);
        assert!(temporaries(&DISK, &folder.0).is_empty());
    }

    /// Un antivirus ou une synchronisation qui lit en partageant tout ne gêne pas.
    #[test]
    fn un_lecteur_poli_ne_gene_pas() {
        let folder = Folder::new();
        let path = folder.file("bureau.kyftopo", OLD);
        let mut reader = File::open(&path).unwrap();
        open_and_save(&DISK, &path, &folder.versions()).unwrap();
        let mut seen = Vec::new();
        std::io::Read::read_to_end(&mut reader, &mut seen).unwrap();
        assert_eq!(seen, OLD);
        assert_eq!(fs::read(&path).unwrap(), NEW);
    }

    /// Le même fichier par une autre casse, ou par une jonction. Elle reste une jonction, et le ménage ne la suit pas.
    #[test]
    fn une_jonction_mene_au_vrai_fichier() {
        let folder = Folder::new();
        fs::create_dir(folder.0.join("vrai")).unwrap();
        let path = folder.file(r"vrai\bureau.kyftopo", OLD);
        let far = folder.file(r"vrai\.ecriture-abc123.tmp", b"temoin");
        aged(&far, 1000);
        let link = folder.0.join(".ecriture-lien01.tmp");
        junction(&link, &folder.0.join("vrai"));
        // Elle aussi est vieille, et porte un nom à nous : seule sa nature la protège.
        let itself = File::options()
            .access_mode(WRITE_ATTRIBUTES)
            .custom_flags(BACKUP_SEMANTICS | OPEN_REPARSE_POINT)
            .open(&link)
            .unwrap();
        itself.set_modified(SystemTime::UNIX_EPOCH).unwrap();
        drop(itself);

        assert_eq!(tidy(&DISK, &folder.0).unwrap(), 0);
        assert!(far.exists() && link.exists());

        let (direct, _) = OpenFile::open(&DISK, &folder.0.join(r"VRAI\Bureau.kyftopo")).unwrap();
        let (mut linked, _) = OpenFile::open(&DISK, &link.join("bureau.kyftopo")).unwrap();
        assert_eq!(direct.target(), linked.target());
        linked.save(&DISK, &folder.versions(), NEW, 1).unwrap();
        assert_eq!(fs::read(&path).unwrap(), NEW);
        assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
        // Retirée seule : ce qu'elle désigne reste.
        fs::remove_dir(&link).unwrap();
        assert!(path.exists());
    }

    #[test]
    fn un_chemin_long_s_ecrit() {
        let folder = Folder::new();
        let mut deep = folder.0.clone();
        for _ in 0..3 {
            deep.push("dossier au nom long ".repeat(5).trim());
            fs::create_dir(&deep).unwrap();
        }
        let path = deep.join("bureau.kyftopo");
        assert!(path.as_os_str().len() > 300);
        let (mut file, _) = OpenFile::create(&DISK, &path, OLD, 1).unwrap();
        file.save(&DISK, &folder.versions(), NEW, 2).unwrap();
        assert_eq!(fs::read(&path).unwrap(), NEW);
    }
}
