use super::*;
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};
use windows_sys::Win32::Foundation::{ERROR_ALREADY_EXISTS, ERROR_SHARING_VIOLATION};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_ATTRIBUTE_TEMPORARY, FILE_SHARE_DELETE, FILE_SHARE_READ,
    FILE_SHARE_WRITE,
};

/// Un outil lancé ne montre aucune fenêtre.
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Un dossier à cet essai, retiré à la fin : dans celui que donne `KYFTOPO_ESSAI_DISQUE`, sinon parmi les fichiers temporaires du
/// système. Jamais dans un dossier synchronisé : un nuage recevrait tout ce qui s'y écrit.
struct Folder(PathBuf);

/// Un nuage marque ses dossiers : épinglé, libéré, ou point d'analyse. Ceux du dessus comptent aussi.
fn is_synced(place: &Path) -> bool {
    let marks = FILE_ATTRIBUTE_PINNED | FILE_ATTRIBUTE_UNPINNED | FILE_ATTRIBUTE_REPARSE_POINT;
    let place = fs::canonicalize(place).unwrap();
    place.ancestors().any(|folder| attributes(folder) & marks != 0)
}

impl Folder {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!(
            "kyftopo-windows-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let place = std::env::var_os("KYFTOPO_ESSAI_DISQUE").map_or_else(std::env::temp_dir, PathBuf::from);
        assert!(!is_synced(&place), "dossier synchronisé : en choisir un autre");
        let folder = place.join(name);
        fs::create_dir(&folder).unwrap();
        Self(folder)
    }

    fn file(&self, name: &str, content: &str) -> PathBuf {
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

/// Règle les droits d'un fichier avec l'outil de Windows, par numéros de groupes : aucun nom de compte.
fn icacls(path: &Path, arguments: &[&str]) {
    let tool = Path::new(&std::env::var_os("SystemRoot").unwrap()).join(r"System32\icacls.exe");
    let done = Command::new(tool)
        .arg(path)
        .args(arguments)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .unwrap();
    assert!(done.status.success(), "icacls");
}

fn attributes(path: &Path) -> u32 {
    fs::metadata(path).unwrap().file_attributes()
}

/// Crée un fichier comme le fait l'écriture sûre : neuf, ouvert à nous seuls, puis habillé.
fn dressed(dress: &Dress, path: &Path) -> bool {
    let file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .share_mode(0)
        .open(path)
        .unwrap();
    dress.put_on(&file, path).unwrap()
}

#[test]
fn les_droits_reserves_sont_recopies() {
    let folder = Folder::new();
    let (old, new) = (folder.file("ancien", "a"), folder.0.join("neuf"));
    // Tout le monde, et les invités en lecture ; plus rien ne vient du dossier.
    icacls(
        &old,
        &["/inheritance:r", "/grant:r", "*S-1-1-0:F", "*S-1-5-32-546:R"],
    );
    let dress = Dress::of(&old).unwrap();
    assert_ne!(dress.rights.control() & SE_DACL_PROTECTED, 0);
    assert!(dressed(&dress, &new));
    assert_eq!(Dress::of(&new).unwrap(), dress);
}

#[test]
fn les_droits_du_dossier_plus_un_sont_recopies() {
    let folder = Folder::new();
    let (old, new) = (folder.file("ancien", "a"), folder.0.join("neuf"));
    let plain = Dress::of(&old).unwrap();
    icacls(&old, &["/grant", "*S-1-5-32-546:R"]);
    let dress = Dress::of(&old).unwrap();
    assert_ne!(dress.rights, plain.rights);
    assert!(dressed(&dress, &new));
    let found = Dress::of(&new).unwrap();
    assert_eq!(found.rights, dress.rights);
    // Le lien avec le dossier reste : un changement de ses droits atteindra encore le fichier.
    let tied = SE_DACL_AUTO_INHERITED | SE_DACL_PROTECTED;
    assert_eq!(found.rights.control() & tied, dress.rights.control() & tied);
}

/// Déplacé, un fichier garde les droits de son ancien dossier. Les recalculer l'ouvrirait à d'autres.
#[test]
fn les_droits_venus_d_un_autre_dossier_restent() {
    let folder = Folder::new();
    let private = folder.0.join("prive");
    fs::create_dir(&private).unwrap();
    icacls(&private, &["/inheritance:r", "/grant:r", "*S-1-1-0:(OI)(CI)F"]);
    fs::write(private.join("schema"), "a").unwrap();
    let (old, new) = (folder.0.join("ancien"), folder.0.join("neuf"));
    fs::rename(private.join("schema"), &old).unwrap();
    let ordinary = Dress::of(&folder.file("ordinaire", "a")).unwrap();
    let dress = Dress::of(&old).unwrap();
    assert_ne!(dress.rights, ordinary.rights);
    assert!(dressed(&dress, &new));
    assert_eq!(Dress::of(&new).unwrap().rights, dress.rights);
}

#[test]
fn l_epinglage_et_cache_suivent_mais_pas_temporaire() {
    let folder = Folder::new();
    let (old, new) = (folder.file("ancien", "a"), folder.0.join("neuf"));
    let given = FILE_ATTRIBUTE_PINNED | FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_TEMPORARY;
    set_attributes(&OpenOptions::new().write(true).open(&old).unwrap(), given).unwrap();
    assert_eq!(attributes(&old) & given, given);
    assert!(dressed(&Dress::of(&old).unwrap(), &new));
    assert_eq!(
        attributes(&new) & given,
        FILE_ATTRIBUTE_PINNED | FILE_ATTRIBUTE_HIDDEN
    );
}

/// « Archive » dit aux sauvegardes qu'un fichier a changé.
#[test]
fn archive_reste_au_fichier_neuf() {
    let folder = Folder::new();
    for given in [0, FILE_ATTRIBUTE_PINNED, FILE_ATTRIBUTE_NOT_CONTENT_INDEXED] {
        let (old, new) = (folder.file("ancien", "a"), folder.0.join("neuf"));
        set_attributes(&OpenOptions::new().write(true).open(&old).unwrap(), given).unwrap();
        assert!(dressed(&Dress::of(&old).unwrap(), &new));
        assert_eq!(
            attributes(&new) & (KEPT | FILE_ATTRIBUTE_ARCHIVE),
            given | FILE_ATTRIBUTE_ARCHIVE
        );
        fs::remove_file(&new).unwrap();
    }
}

/// Dans un dossier épinglé, un fichier neuf naît épinglé. Celui qu'il remplace ne l'était peut-être pas.
#[test]
fn l_epinglage_du_dossier_ne_gagne_pas_le_fichier() {
    let folder = Folder::new();
    let dress = Dress::of(&folder.file("ancien", "a")).unwrap();
    let new = folder.file("neuf", "");
    let file = OpenOptions::new().write(true).open(&new).unwrap();
    set_attributes(&file, FILE_ATTRIBUTE_PINNED).unwrap();
    assert!(dress.put_on(&file, &new).unwrap());
    assert_eq!(attributes(&new) & FILE_ATTRIBUTE_PINNED, 0);
}

#[test]
fn la_marque_venu_d_internet_est_recopiee() {
    let folder = Folder::new();
    let (old, new) = (folder.file("ancien", "a"), folder.0.join("neuf"));
    assert_eq!(read_zone(&old), None);
    write_zone(&old, b"[ZoneTransfer]\r\nZoneId=3\r\n").unwrap();
    assert!(dressed(&Dress::of(&old).unwrap(), &new));
    assert_eq!(read_zone(&new).unwrap(), b"[ZoneTransfer]\r\nZoneId=3\r\n");
    assert_eq!(fs::read(&new).unwrap(), b"");
}

#[test]
fn lecture_seule_se_dit() {
    let folder = Folder::new();
    let old = folder.file("ancien", "a");
    assert!(!Dress::of(&old).unwrap().read_only());
    let file = OpenOptions::new().write(true).open(&old).unwrap();
    set_attributes(&file, FILE_ATTRIBUTE_READONLY).unwrap();
    assert!(Dress::of(&old).unwrap().read_only());
    set_attributes(&file, 0).unwrap();
}

#[test]
fn un_fichier_tenu_se_voit_avant_d_ecrire() {
    let folder = Folder::new();
    let old = folder.file("ancien", "a");
    let holder = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
        .open(&old)
        .unwrap();
    let error = Dress::of(&old).unwrap_err();
    assert_eq!(error.raw_os_error(), Some(ERROR_SHARING_VIOLATION as i32));
    drop(holder);
    assert!(Dress::of(&old).is_ok());
}

#[test]
fn deplacer_sans_remplacer_laisse_l_ancien() {
    let folder = Folder::new();
    let (from, to) = (folder.file("de", "neuf"), folder.file("vers", "ancien"));
    let error = place_file(&from, &to).unwrap_err();
    assert_eq!(error.raw_os_error(), Some(ERROR_ALREADY_EXISTS as i32));
    assert_eq!(fs::read(&to).unwrap(), b"ancien");
    assert_eq!(fs::read(&from).unwrap(), b"neuf");
    replace_file(&from, &to).unwrap();
    assert_eq!(fs::read(&to).unwrap(), b"neuf");
    assert!(!from.exists());
}

/// C'est ce qui ferme la porte entre la comparaison et le remplacement : on tient l'ancien fichier, interdit d'écriture, et on
/// le remplace pendant ce temps.
#[test]
fn un_fichier_tenu_par_nous_se_remplace_et_personne_n_y_ecrit() {
    let folder = Folder::new();
    let (from, to) = (folder.file("de", "neuf"), folder.file("vers", "ancien"));
    let mut held = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_DELETE)
        .open(&to)
        .unwrap();
    let error = OpenOptions::new().write(true).open(&to).unwrap_err();
    assert_eq!(error.raw_os_error(), Some(ERROR_SHARING_VIOLATION as i32));
    replace_file(&from, &to).unwrap();
    assert_eq!(fs::read(&to).unwrap(), b"neuf");
    let mut old = String::new();
    held.read_to_string(&mut old).unwrap();
    assert_eq!(old, "ancien");
}

#[test]
fn un_zero_dans_un_chemin_est_refuse() {
    let error = replace_file(Path::new("a\0b"), Path::new("c")).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
}

/// Le repli, pour un disque qui ne connaît pas l'autre façon.
#[test]
fn le_repli_remplace_aussi() {
    let folder = Folder::new();
    let (from, to) = (folder.file("de", "neuf"), folder.file("vers", "ancien"));
    move_file(&from, &to, MOVEFILE_REPLACE_EXISTING).unwrap();
    assert_eq!(fs::read(&to).unwrap(), b"neuf");
    assert!(!from.exists());
}

#[test]
fn un_chemin_long_se_remplace() {
    let folder = Folder::new();
    let mut deep = fs::canonicalize(&folder.0).unwrap();
    for _ in 0..3 {
        deep.push("d".repeat(100));
        fs::create_dir(&deep).unwrap();
    }
    let (from, to) = (deep.join("de"), deep.join("vers"));
    fs::write(&from, "neuf").unwrap();
    fs::write(&to, "ancien").unwrap();
    assert!(Dress::of(&to).is_ok());
    replace_file(&from, &to).unwrap();
    assert_eq!(fs::read(&to).unwrap(), b"neuf");
}
