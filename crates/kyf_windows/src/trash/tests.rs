//! La vraie Corbeille est celle de quelqu'un : aucun essai n'y touche, sauf `la_vraie_corbeille`, réservé à GitHub. [`recycle`] n'est
//! appelé nulle part ailleurs ici.

use super::shell::Guard;
use super::*;
use crate::files::file_identity;
use crate::files::tests::Folder;
use std::fs;
use std::os::windows::fs::MetadataExt;
use windows_sys::Win32::Foundation::{E_ABORT, S_OK};
use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ;
use windows_sys::Win32::UI::Shell::TSF_DELETE_RECYCLE_IF_POSSIBLE;

const RECYCLE: u32 = TSF_DELETE_RECYCLE_IF_POSSIBLE as u32;

fn kind(done: io::Result<()>) -> io::ErrorKind {
    done.unwrap_err().kind()
}

#[test]
fn seul_le_fichier_designe_s_efface() {
    let folder = Folder::new();
    let (path, other) = (folder.file("a.kyftopo", "a"), folder.file("b.kyftopo", "b"));
    let identity = file_identity(&path).unwrap();
    assert_eq!(kind(erase_file(&other, identity)), io::ErrorKind::NotFound);
    assert!(path.exists() && other.exists());
    erase_file(&path, identity).unwrap();
    assert!(!path.exists() && other.exists());
}

/// Le même nom, un autre fichier : un nuage ou un autre programme l'a remplacé.
#[test]
fn un_fichier_remplace_ne_s_efface_pas() {
    let folder = Folder::new();
    let path = folder.file("a.kyftopo", "montré");
    let identity = file_identity(&path).unwrap();
    fs::rename(&path, folder.at("ailleurs.kyftopo")).unwrap();
    folder.file("a.kyftopo", "un autre");
    assert_eq!(kind(erase_file(&path, identity)), io::ErrorKind::NotFound);
    assert_eq!(fs::read_to_string(&path).unwrap(), "un autre");
}

#[test]
fn ni_un_dossier_ni_un_chemin_sans_racine_ne_s_efface() {
    let folder = Folder::new();
    let inside = folder.at("dossier");
    fs::create_dir(&inside).unwrap();
    assert!(erase_file(&inside, (1, [1; 16])).is_err());
    assert!(inside.exists());
    for path in ["a.kyftopo", r"dossier\a.kyftopo", "*", ""] {
        let done = erase_file(Path::new(path), (1, [1; 16]));
        assert_eq!(kind(done), io::ErrorKind::InvalidInput, "{path}");
        assert!(is_fixed(Path::new(path)).is_err(), "{path}");
    }
    let path = folder.file("a.kyftopo", "a");
    let identity = file_identity(&path).unwrap();
    assert!(erase_file(&path.with_file_name("*.kyftopo"), identity).is_err());
    assert!(path.exists());
}

/// Par un second nom, le fichier est le même : seul le nom demandé s'en va. Par un lien, rien ne s'en va.
#[test]
fn un_lien_n_est_pas_suivi() {
    let folder = Folder::new();
    let path = folder.file("a.kyftopo", "a");
    let identity = file_identity(&path).unwrap();
    let second = folder.at("b.kyftopo");
    fs::hard_link(&path, &second).unwrap();
    erase_file(&second, identity).unwrap();
    assert!(path.exists() && !second.exists());
    let link = folder.at("lien.kyftopo");
    // Windows ne le permet pas à tous les comptes.
    if std::os::windows::fs::symlink_file(&path, &link).is_ok() {
        assert_eq!(file_identity(&link).unwrap(), identity);
        assert_eq!(kind(erase_file(&link, identity)), io::ErrorKind::InvalidInput);
        assert!(link.symlink_metadata().is_ok() && path.exists());
    }
}

#[test]
fn un_fichier_tenu_ou_en_lecture_seule_reste() {
    let folder = Folder::new();
    let path = folder.file("a.kyftopo", "a");
    let identity = file_identity(&path).unwrap();
    let held = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .open(&path)
        .unwrap();
    assert_eq!(erase_file(&path, identity).unwrap_err().raw_os_error(), Some(32));
    drop(held);
    let plain = path.metadata().unwrap().permissions();
    let mut locked = plain.clone();
    locked.set_readonly(true);
    fs::set_permissions(&path, locked).unwrap();
    assert_eq!(erase_file(&path, identity).unwrap_err().raw_os_error(), Some(5));
    fs::set_permissions(&path, plain).unwrap();
    assert_eq!(path.metadata().unwrap().file_size(), 1);
}

/// Une fausse Corbeille, dans le dossier de l'essai : même nom, mêmes fichiers.
#[test]
fn restaurer_ne_remplace_rien_et_ne_sort_que_de_la_corbeille() {
    let folder = Folder::new();
    let bin = folder.at(BIN);
    fs::create_dir(&bin).unwrap();
    let (file, about) = (bin.join("$RAB12.kyftopo"), bin.join("$IAB12.kyftopo"));
    fs::write(&file, "a").unwrap();
    fs::write(&about, "son nom").unwrap();
    let path = folder.file("a.kyftopo", "un autre");
    assert!(matches!(
        restore(&file, &path).unwrap_err().raw_os_error(),
        Some(80 | 183)
    ));
    assert_eq!(fs::read_to_string(&path).unwrap(), "un autre");
    assert!(file.exists() && about.exists());
    // Hors de la Corbeille, ou sans la marque des siens, rien ne bouge.
    let outside = folder.file("$RAB12.kyftopo", "dehors");
    let free = folder.at("libre.kyftopo");
    for wrong in [&outside, &about, &path] {
        assert_eq!(kind(restore(wrong, &free)), io::ErrorKind::InvalidInput);
    }
    assert_eq!(
        kind(restore(&file, Path::new("libre.kyftopo"))),
        io::ErrorKind::InvalidInput
    );
    assert!(!free.exists());
    restore(&file, &free).unwrap();
    assert_eq!(fs::read_to_string(&free).unwrap(), "a");
    assert!(!file.exists() && !about.exists());
    assert_eq!(
        kind(restore(&file, &folder.at("c.kyftopo"))),
        io::ErrorKind::NotFound
    );
}

/// L'Explorateur annonce ce qu'il va faire : sans la marque de la Corbeille, il effacerait pour de bon. On ne lui parle pas ici : seul
/// notre surveillant répond.
#[test]
fn l_explorateur_est_arrete_avant_d_effacer() {
    let folder = Folder::new();
    let path = folder.file("a.kyftopo", "a");
    let guard = Guard::new(&path, file_identity(&path).unwrap());
    let ask = |flags: u32| {
        // SAFETY: le surveillant est vivant, et ne lit pas l'élément.
        unsafe { shell::pre_delete(guard.object(), flags, std::ptr::null_mut()) }
    };
    assert_eq!(ask(RECYCLE), S_OK);
    assert!(!guard.sink().no_bin.load(std::sync::atomic::Ordering::Acquire));
    assert_eq!(ask(0), E_ABORT);
    assert!(guard.sink().no_bin.load(std::sync::atomic::Ordering::Acquire));
    // Un autre fichier vient de prendre ce nom.
    fs::rename(&path, folder.at("ailleurs.kyftopo")).unwrap();
    folder.file("a.kyftopo", "un autre");
    assert_eq!(ask(RECYCLE), E_ABORT);
}

#[test]
fn un_partage_et_un_lecteur_inconnu_n_ont_pas_de_corbeille() {
    for path in [
        r"\\serveur\plans\a.kyftopo",
        r"\\?\UNC\serveur\plans\a.kyftopo",
        r"\\.\pipe\a",
    ] {
        assert!(!is_fixed(Path::new(path)).unwrap(), "{path}");
        assert_eq!(plain(Path::new(path)), None);
    }
    assert_eq!(plain(Path::new(r"\\?\C:\a\b")).unwrap(), Path::new(r"C:\a\b"));
    assert!(is_binned(Path::new(r"\\?\C:\$RECYCLE.BIN\S-1\$RA.kyftopo")));
    assert!(!is_binned(Path::new(r"\\?\C:\a\$Recycle.Bin")));
    assert!(!is_binned(Path::new(r"C:\a\Recycle.Bin\b")));
}

/// La vraie Corbeille : seulement sur une machine de GitHub, qui n'est à personne.
#[test]
#[ignore = "touche la vraie Corbeille : seulement chez GitHub"]
fn la_vraie_corbeille() {
    if std::env::var("GITHUB_ACTIONS").as_deref() != Ok("true") {
        return;
    }
    let folder = Folder::new();
    let path = folder.file("a.kyftopo", "témoin");
    let identity = file_identity(&path).unwrap();
    assert!(recycle(&path, (identity.0, [7; 16])).is_err());
    assert!(path.exists());
    let binned = recycle(&path, identity)
        .unwrap()
        .expect("ce disque a une Corbeille");
    assert!(is_binned(&binned) && !path.exists());
    assert_eq!(file_identity(&binned).unwrap(), identity);
    folder.file("a.kyftopo", "un autre");
    assert!(restore(&binned, &path).is_err());
    fs::remove_file(&path).unwrap();
    restore(&binned, &path).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "témoin");
}
