//! Le vrai disque, dans un dossier que l'essai crée et retire.

use crate::{NEW, OLD, cause, kept, open_and_save, temporaries, write_draft};
use kyf_storage::{
    Cause, Disk, MAX_FILE, OpenFile, Outside, Recovery, Secrecy, SystemDisk, Versions, Work, leftovers, tidy,
};
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, SystemTime};

const DISK: SystemDisk = SystemDisk;
const PREFIX: &str = "kyftopo-ecriture-";

/// Un dossier à cet essai, retiré à la fin : dans celui que donne `KYFTOPO_ESSAI_DISQUE`, sinon parmi les fichiers temporaires du
/// système. Jamais dans un dossier synchronisé : un nuage recevrait tout ce qui s'y écrit.
pub struct Folder(PathBuf);

/// Un chemin sous ce dossier, vérifié avant toute écriture et tout ménage. Un nom peut mener ailleurs : `join` lit « a:b » comme le
/// lecteur A:, et Windows lit NUL comme un appareil. Les noms de cette sorte ne s'essaient qu'en mémoire.
pub fn under(root: &Path, name: &str) -> PathBuf {
    for part in name.split(['/', '\\']) {
        let stem = part.split('.').next().unwrap().trim_end().to_uppercase();
        let device =
            ["", "CON", "PRN", "AUX", "NUL"].contains(&stem.as_str()) && !part.starts_with(".ecriture-");
        let odd = part.contains(':') || part.ends_with(['.', ' ']);
        assert!(!device && !odd, "un nom qui mène hors du dossier d'essai");
    }
    let path = root.join(name);
    assert!(path.starts_with(root) && path != root);
    path
}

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
            "{PREFIX}{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let place = std::env::var_os("KYFTOPO_ESSAI_DISQUE").map_or_else(std::env::temp_dir, PathBuf::from);
        assert!(!is_synced(&place), "dossier synchronisé : en choisir un autre");
        let folder = under(&place, &name);
        fs::create_dir(&folder).unwrap();
        Self(fs::canonicalize(folder).unwrap())
    }

    pub fn root(&self) -> &Path {
        &self.0
    }

    pub fn at(&self, name: &str) -> PathBuf {
        under(&self.0, name)
    }

    pub fn versions(&self) -> Versions {
        Versions::new(self.at("versions"))
    }

    fn file(&self, name: &str, content: &[u8]) -> PathBuf {
        let path = self.at(name);
        fs::write(&path, content).unwrap();
        path
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        // Un chemin entier, et un nom à nous : rien d'autre ne s'efface.
        let ours = self.0.file_name().and_then(|name| name.to_str());
        if self.0.is_absolute() && ours.is_some_and(|name| name.starts_with(PREFIX)) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}

/// La garde des essais elle-même. Rien ici ne touche un disque.
#[test]
fn un_nom_ne_sort_pas_du_dossier_d_essai() {
    let root = Path::new("/essai");
    assert!(under(root, "a/b.kyftopo").starts_with(root));
    for name in [
        "a:b",
        "C:/x",
        "../x",
        "a/../../x",
        "/x",
        "",
        "NUL",
        "a/CON.txt",
        "x.",
        "x ",
    ] {
        assert!(
            std::panic::catch_unwind(|| under(root, name)).is_err(),
            "{name:?}"
        );
    }
}

#[test]
fn ouvrir_enregistrer_rouvrir() {
    let folder = Folder::new();
    let path = folder.file("bureau.kyftopo", OLD);
    let (mut file, opened) = OpenFile::open(&DISK, &path, Work::start()).unwrap();
    assert_eq!(opened, OLD);
    file.save(&DISK, &folder.versions(), NEW, 1).unwrap();
    assert_eq!(fs::read(&path).unwrap(), NEW);
    assert_eq!(kept(&DISK, &folder.at("versions")), [OLD]);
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
    assert!(temporaries(&DISK, folder.root()).is_empty());
}

#[test]
fn creer_ne_remplace_jamais() {
    let folder = Folder::new();
    let path = folder.at("neuf.kyftopo");
    let (mut file, _) = OpenFile::create(&DISK, &path, OLD, 1, Work::start(), Secrecy::Ordinary).unwrap();
    assert_eq!(
        cause(OpenFile::create(
            &DISK,
            &path,
            NEW,
            1,
            Work::start(),
            Secrecy::Ordinary
        )),
        Cause::Exists
    );
    assert_eq!(fs::read(&path).unwrap(), OLD);
    // Un fichier né ici n'a pas d'état d'ouverture à garder.
    file.save(&DISK, &folder.versions(), NEW, 2).unwrap();
    assert!(!folder.at("versions").exists());
    assert!(temporaries(&DISK, folder.root()).is_empty());
}

#[test]
fn un_dossier_disparu_est_injoignable() {
    let folder = Folder::new();
    let path = folder.at("absent/neuf.kyftopo");
    assert_eq!(
        cause(OpenFile::create(
            &DISK,
            &path,
            NEW,
            1,
            Work::start(),
            Secrecy::Ordinary
        )),
        Cause::Unreachable
    );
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
    let path = folder.at("enorme.kyftopo");
    File::create(&path).unwrap().set_len(MAX_FILE as u64 + 1).unwrap();
    assert_eq!(
        cause(OpenFile::open(&DISK, &path, Work::start()).map(|(_, bytes)| bytes.len())),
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
    fs::create_dir(folder.at(".ecriture-dossie.tmp")).unwrap();
    let below = folder.at(".ecriture-dossie.tmp/.ecriture-abc123.tmp");
    fs::write(&below, b"temoin").unwrap();
    aged(&below, 1000);

    assert_eq!(tidy(&DISK, folder.root()).unwrap(), 1);
    assert!(!ours.exists());
    assert!(young.exists() && below.exists());
    for name in others {
        assert_eq!(fs::read(folder.at(name)).unwrap(), b"temoin", "{name}");
    }
}

#[test]
fn deux_fenetres_et_un_reste() {
    let folder = Folder::new();
    let root = folder.at("reprise");
    let mut alive = Recovery::open(&DISK, &root).unwrap();
    write_draft(&mut alive.draft(Work::start()), &DISK, OLD, 1).unwrap();
    let mut dead = Recovery::open(&DISK, &root).unwrap();
    let mut draft = dead.draft(Work::start());
    write_draft(&mut draft, &DISK, OLD, 1).unwrap();
    write_draft(&mut draft, &DISK, NEW, 2).unwrap();
    drop(dead);
    let mut found = leftovers(&DISK, &root).unwrap().found;
    assert_eq!(found.len(), 1);
    let copy = found.remove(0);
    let bytes = copy.read(&DISK).unwrap();
    assert_eq!(bytes, NEW);
    let kept = write_draft(&mut alive.draft(Work::start()), &DISK, &bytes, 1).unwrap();
    copy.forget(&DISK, &kept).unwrap();
    assert_eq!(DISK.list(&root).unwrap().len(), 1);
}

#[cfg(unix)]
#[test]
fn un_lien_reste_un_lien() {
    let folder = Folder::new();
    let path = folder.file("bureau.kyftopo", OLD);
    let link = folder.at("lien.kyftopo");
    std::os::unix::fs::symlink(&path, &link).unwrap();
    open_and_save(&DISK, &link, &folder.versions()).unwrap();
    assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
    assert_eq!(fs::read(&path).unwrap(), NEW);
}

#[cfg(windows)]
mod windows {
    use super::*;
    use kyf_storage::{Binned, Entry, Fault, Identity, Look, Owner, Reason, Secrecy, Whereabouts};
    use std::cell::Cell;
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
        let path = folder.at("bureau.kyftopo");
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
        let (mut file, _) = OpenFile::open(&DISK, &path, Work::start()).unwrap();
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
        assert!(temporaries(&DISK, folder.root()).is_empty());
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
        fs::create_dir(folder.at("vrai")).unwrap();
        let path = folder.file(r"vrai\bureau.kyftopo", OLD);
        let far = folder.file(r"vrai\.ecriture-abc123.tmp", b"temoin");
        aged(&far, 1000);
        let link = folder.at(".ecriture-lien01.tmp");
        junction(&link, &folder.at("vrai"));
        // Elle aussi est vieille, et porte un nom à nous : seule sa nature la protège.
        let itself = File::options()
            .access_mode(WRITE_ATTRIBUTES)
            .custom_flags(BACKUP_SEMANTICS | OPEN_REPARSE_POINT)
            .open(&link)
            .unwrap();
        itself.set_modified(SystemTime::UNIX_EPOCH).unwrap();
        drop(itself);

        assert_eq!(tidy(&DISK, folder.root()).unwrap(), 0);
        assert!(far.exists() && link.exists());

        let (direct, _) = OpenFile::open(&DISK, &folder.at(r"VRAI\Bureau.kyftopo"), Work::start()).unwrap();
        let (mut linked, _) = OpenFile::open(&DISK, &under(&link, "bureau.kyftopo"), Work::start()).unwrap();
        assert_eq!(direct.target(), linked.target());
        linked.save(&DISK, &folder.versions(), NEW, 1).unwrap();
        assert_eq!(fs::read(&path).unwrap(), NEW);
        assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
        // Retirée seule : ce qu'elle désigne reste.
        fs::remove_dir(&link).unwrap();
        assert!(path.exists());
    }

    /// Le même fichier par le partage de ce poste. Les droits du poste peuvent le fermer : l'essai ne dit alors rien.
    #[test]
    fn un_partage_de_ce_poste_mene_au_meme_fichier() {
        let folder = Folder::new();
        let path = folder.file("bureau.kyftopo", OLD);
        let plain = folder.root().to_str().unwrap().trim_start_matches(r"\\?\");
        let shared = PathBuf::from(format!(r"\\localhost\{}${}", &plain[..1], &plain[2..]));
        let shared = under(&shared, "bureau.kyftopo");
        let (direct, _) = OpenFile::open(&DISK, &path, Work::start()).unwrap();
        // Avant toute écriture : ce chemin mène bien au fichier de l'essai.
        if !direct.is_at(&DISK, &shared) {
            println!("partage fermé : rien n'est essayé");
            return;
        }
        let (mut far, _) = OpenFile::open(&DISK, &shared, Work::start()).unwrap();
        assert_ne!(far.target(), direct.target());
        assert!(far.is_at(&DISK, &path));
        // Un partage ne sait pas remplacer un fichier ouvert : c'est l'autre façon qui sert.
        far.save(&DISK, &folder.versions(), NEW, 1).unwrap();
        assert_eq!(fs::read(&path).unwrap(), NEW);
        assert!(temporaries(&DISK, folder.root()).is_empty());
    }

    /// Un autre programme remplace le fichier entier : son numéro change, et la garde ne suffit plus.
    #[test]
    fn un_fichier_remplace_n_est_plus_celui_qu_on_a_lu() {
        let folder = Folder::new();
        let path = folder.file("bureau.kyftopo", OLD);
        let (_, guard) = DISK.read(&path).unwrap();
        assert!(DISK.is_still(&path, &guard).unwrap());
        DISK.replace(&folder.file("autre", OLD), &path).unwrap();
        assert!(!DISK.is_still(&path, &guard).unwrap());
        fs::remove_file(&path).unwrap();
        assert_eq!(DISK.is_still(&path, &guard).unwrap_err().cause, Cause::Missing);
    }

    /// Un second nom garde l'ancien contenu : dit dans l'ADR 9.
    #[test]
    fn un_second_nom_garde_l_ancien_contenu() {
        let folder = Folder::new();
        let path = folder.file("bureau.kyftopo", OLD);
        let second = folder.at("second.kyftopo");
        fs::hard_link(&path, &second).unwrap();
        open_and_save(&DISK, &path, &folder.versions()).unwrap();
        assert_eq!(fs::read(&path).unwrap(), NEW);
        assert_eq!(fs::read(&second).unwrap(), OLD);
    }

    /// Le dossier permet de remplacer ces deux fichiers, pas d'y écrire.
    #[test]
    fn interdit_d_ecrire_reste_intact() {
        for arguments in [
            &["/inheritance:r", "/grant:r", "*S-1-1-0:R"][..],
            &["/deny", "*S-1-1-0:(WD,AD)"],
        ] {
            let folder = Folder::new();
            let path = folder.file("bureau.kyftopo", OLD);
            let arguments: Vec<_> = arguments.iter().map(AsRef::as_ref).collect();
            // Sur certains postes, un fichier naît avec des droits à lui, que ces deux formes laisseraient.
            tool("icacls.exe", &[path.as_os_str(), "/reset".as_ref()]);
            tool("icacls.exe", &[&[path.as_os_str()], &arguments[..]].concat());
            assert!(
                File::options().append(true).open(&path).is_err(),
                "l'essai n'interdit rien"
            );
            let before = rights(&path);
            let result = open_and_save(&DISK, &path, &folder.versions());
            assert_eq!(fs::read(&path).unwrap(), OLD);
            assert_eq!(cause(result), Cause::Refused);
            assert_eq!(rights(&path), before);
            assert!(!folder.at("versions").exists());
            assert!(temporaries(&DISK, folder.root()).is_empty());
        }
    }

    /// Un lecteur qui interdit d'écrire, mais accepte qu'on remplace : le droit est là, et le fichier s'enregistre.
    #[test]
    fn un_lecteur_qui_interdit_d_ecrire_ne_gene_pas() {
        let folder = Folder::new();
        let path = folder.file("bureau.kyftopo", OLD);
        let reader = File::options().read(true).share_mode(5).open(&path).unwrap();
        open_and_save(&DISK, &path, &folder.versions()).unwrap();
        drop(reader);
        assert_eq!(fs::read(&path).unwrap(), NEW);
    }

    /// Le vrai disque, où un autre programme agit pendant notre première attente. Aucune horloge : la lenteur du poste n'y change rien.
    struct Meanwhile<F>(Cell<Option<F>>);

    impl<F: FnOnce()> Disk for Meanwhile<F> {
        type File = <SystemDisk as Disk>::File;
        type Guard = <SystemDisk as Disk>::Guard;
        type Dress = <SystemDisk as Disk>::Dress;
        type Lock = <SystemDisk as Disk>::Lock;

        fn wait(&self, time: Duration) {
            match self.0.take() {
                Some(act) => act(),
                None => DISK.wait(time),
            }
        }

        fn resolve(&self, path: &Path) -> Result<PathBuf, Fault> {
            DISK.resolve(path)
        }
        fn dress_of(&self, path: &Path) -> Result<Self::Dress, Fault> {
            DISK.dress_of(path)
        }
        fn obstacle(&self, dress: &Self::Dress) -> Option<Cause> {
            DISK.obstacle(dress)
        }
        fn secrecy(&self, dress: &Self::Dress) -> Secrecy {
            DISK.secrecy(dress)
        }
        fn create(&self, path: &Path, secrecy: Secrecy) -> Result<File, Fault> {
            DISK.create(path, secrecy)
        }
        fn put_on(&self, file: &mut File, path: &Path, dress: &Self::Dress) -> Result<(), Fault> {
            DISK.put_on(file, path, dress)
        }
        fn write(&self, file: &mut File, bytes: &[u8]) -> Result<(), Fault> {
            DISK.write(file, bytes)
        }
        fn flush(&self, file: &mut File) -> Result<(), Fault> {
            DISK.flush(file)
        }
        fn read(&self, path: &Path) -> Result<(Vec<u8>, File), Fault> {
            DISK.read(path)
        }
        fn is_still(&self, path: &Path, guard: &File) -> Result<bool, Fault> {
            DISK.is_still(path, guard)
        }
        fn replace(&self, from: &Path, to: &Path) -> Result<(), Fault> {
            DISK.replace(from, to)
        }
        fn replace_closed(&self, from: &Path, to: &Path) -> Result<(), Fault> {
            DISK.replace_closed(from, to)
        }
        fn place(&self, from: &Path, to: &Path) -> Result<(), Fault> {
            DISK.place(from, to)
        }
        fn remove(&self, path: &Path) -> Result<(), Fault> {
            DISK.remove(path)
        }
        fn recycle(&self, path: &Path, known: Identity) -> Result<Option<Binned>, Fault> {
            DISK.recycle(path, known)
        }
        fn restore(&self, binned: &Binned, path: &Path) -> Result<(), Fault> {
            DISK.restore(binned, path)
        }
        fn is_alive(&self, place: &Path, known: Identity) -> Result<bool, Fault> {
            DISK.is_alive(place, known)
        }
        fn erase(&self, path: &Path, known: Identity, seen: Look) -> Result<bool, Fault> {
            DISK.erase(path, known, seen)
        }
        fn is_held(&self, path: &Path) -> bool {
            DISK.is_held(path)
        }
        fn look(&self, path: &Path) -> Result<Look, Fault> {
            DISK.look(path)
        }
        fn identity(&self, path: &Path) -> Result<Identity, Fault> {
            DISK.identity(path)
        }
        fn has_other_name(&self, path: &Path) -> bool {
            DISK.has_other_name(path)
        }
        fn list(&self, folder: &Path) -> Result<Vec<Entry>, Fault> {
            DISK.list(folder)
        }
        fn make_folder(&self, folder: &Path) -> Result<(), Fault> {
            DISK.make_folder(folder)
        }
        fn remove_folder(&self, folder: &Path) -> Result<(), Fault> {
            DISK.remove_folder(folder)
        }
        fn is_private(&self, folder: &Path) -> Result<bool, Fault> {
            DISK.is_private(folder)
        }
        fn whereabouts(&self, path: &Path) -> Whereabouts {
            DISK.whereabouts(path)
        }
        fn lock(&self, path: &Path, make: bool) -> Result<Option<File>, Fault> {
            DISK.lock(path, make)
        }
        fn now(&self) -> Duration {
            DISK.now()
        }
    }

    /// Un autre tient le fichier et resserre ses droits avant de le rendre. Nos droits sont lus avant ; la comparaison attend.
    #[test]
    fn les_droits_resserres_pendant_l_attente_tiennent() {
        let folder = Folder::new();
        let path = folder.file("bureau.kyftopo", OLD);
        let (mut file, _) = OpenFile::open(&DISK, &path, Work::start()).unwrap();
        file.skip_version();
        let holder = File::options().append(true).open(&path).unwrap();
        let wide = rights(&path);
        let narrow = Cell::new(None);
        let disk = Meanwhile(Cell::new(Some(|| {
            // Le propriétaire seul.
            let owner = ["/inheritance:r", "/grant:r", "*S-1-3-4:F"].map(AsRef::as_ref);
            tool("icacls.exe", &[&[path.as_os_str()], &owner[..]].concat());
            narrow.set(Some(rights(&path)));
            drop(holder);
        })));
        file.save(&disk, &folder.versions(), NEW, 1).unwrap();
        let narrow = narrow.take().expect("la comparaison a attendu");
        assert_ne!(narrow, wide);
        assert_eq!(fs::read(&path).unwrap(), NEW);
        assert_eq!(rights(&path), narrow);
    }

    /// Les données locales peuvent être loin, elles aussi.
    #[test]
    fn les_versions_et_les_reprises_vont_au_bout_d_un_chemin_long() {
        let folder = Folder::new();
        // Sans le préfixe des chemins longs, comme l'application les donnera.
        let mut deep = PathBuf::from(folder.root().to_str().unwrap().trim_start_matches(r"\\?\"));
        while deep.as_os_str().len() < 230 {
            deep = under(&deep, &"d".repeat(20));
        }
        assert!(fs::canonicalize(folder.root()).unwrap() == folder.root());
        fs::create_dir_all(&deep).unwrap();
        let mut recovery = Recovery::open(&DISK, &under(&deep, "reprise")).unwrap();
        write_draft(&mut recovery.draft(Work::start()), &DISK, NEW, 1).unwrap();
        let versions = Versions::new(under(&deep, "versions"));
        let kept = versions
            .keep(
                &DISK,
                Owner::Draft(&deep),
                Reason::SetAside,
                NEW,
                Secrecy::Ordinary,
            )
            .unwrap();
        assert!(kept.path().as_os_str().len() > 270);
        assert_eq!(versions.read(&DISK, &kept).unwrap(), NEW);
    }

    #[test]
    fn un_chemin_long_s_ecrit() {
        let folder = Folder::new();
        let mut deep = folder.root().to_owned();
        for _ in 0..3 {
            deep = under(&deep, "dossier au nom long ".repeat(5).trim());
            fs::create_dir(&deep).unwrap();
        }
        let path = under(&deep, "bureau.kyftopo");
        assert!(path.as_os_str().len() > 300);
        let (mut file, _) = OpenFile::create(&DISK, &path, OLD, 1, Work::start(), Secrecy::Ordinary).unwrap();
        file.save(&DISK, &folder.versions(), NEW, 2).unwrap();
        assert_eq!(fs::read(&path).unwrap(), NEW);
    }
}

/// Seulement l'effacement et ses refus : la vraie Corbeille n'est jamais demandée ici.
#[cfg(windows)]
#[test]
fn effacer_ne_touche_que_le_fichier_montre() {
    let folder = Folder::new();
    let (path, other) = (folder.file("a.kyftopo", OLD), folder.file("b.kyftopo", NEW));
    let real = DISK.resolve(&path).unwrap();
    let (known, seen) = (DISK.identity(&real).unwrap(), DISK.look(&real).unwrap());
    let refused = |path: &Path| DISK.erase(path, known, seen).unwrap_err().cause;
    assert_eq!(refused(&other), Cause::Missing);
    assert!(DISK.is_alive(&real, known).unwrap());
    fs::remove_file(&path).unwrap();
    assert!(!DISK.is_alive(&real, known).unwrap());
    assert_eq!(refused(&real), Cause::Missing);
    let path = folder.file("a.kyftopo", OLD);
    assert_eq!(refused(&path), Cause::Missing);
    assert!(path.exists() && other.exists());
    // Un autre programme y écrit après que l'utilisateur l'a vu.
    let (known, seen) = (DISK.identity(&real).unwrap(), DISK.look(&real).unwrap());
    fs::write(&path, NEW).unwrap();
    assert_eq!(DISK.identity(&real).unwrap(), known);
    assert!(!DISK.erase(&real, known, seen).unwrap());
    assert_eq!(fs::read(&path).unwrap(), NEW);
    assert!(DISK.erase(&real, known, DISK.look(&real).unwrap()).unwrap());
    assert!(!path.exists() && other.exists());
}
