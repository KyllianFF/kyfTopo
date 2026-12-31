//! La vraie Corbeille est celle de quelqu'un : aucun essai n'y touche, sauf `la_vraie_corbeille`, réservé à GitHub. [`recycle`] n'est
//! appelé nulle part ailleurs ici.

use super::shell::Guard;
use super::*;
use crate::files::file_identity;
use crate::files::tests::Folder;
use std::fs;
use std::os::windows::fs::MetadataExt;
use std::os::windows::process::CommandExt;
use windows_sys::Win32::Foundation::{E_ABORT, S_OK};
use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ;
use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;
use windows_sys::Win32::UI::Shell::TSF_DELETE_RECYCLE_IF_POSSIBLE;

const RECYCLE: u32 = TSF_DELETE_RECYCLE_IF_POSSIBLE as u32;

fn kind<T: std::fmt::Debug>(done: io::Result<T>) -> io::ErrorKind {
    done.unwrap_err().kind()
}

/// Sans regarder si un autre programme y a écrit.
fn erase(path: &Path, identity: (u64, [u8; 16])) -> io::Result<bool> {
    erase_file(path, identity, |_| true)
}

/// Un autre programme y écrit entre la question et l'effacement. Il l'a encore ouvert, ou il vient de le fermer.
#[test]
fn un_fichier_ou_l_on_ecrit_ne_s_efface_pas() {
    let folder = Folder::new();
    let path = folder.file("a.kyftopo", "montré");
    let identity = file_identity(&path).unwrap();
    let seen = path.metadata().unwrap();
    let is_same = |now: &Metadata| {
        // Tant que l'on compare, personne ne peut y écrire ; lire se peut.
        let writer = OpenOptions::new().write(true).open(&path);
        assert_eq!(writer.unwrap_err().raw_os_error(), Some(32));
        assert!(fs::read(&path).is_ok());
        (now.len(), now.modified().unwrap()) == (seen.len(), seen.modified().unwrap())
    };
    // En partageant tout, comme font beaucoup de programmes.
    let mut writer = OpenOptions::new().write(true).open(&path).unwrap();
    let held = erase_file(&path, identity, |_| panic!("il ne s'ouvre pas"));
    assert_eq!(held.unwrap_err().raw_os_error(), Some(32));
    std::io::Write::write_all(&mut writer, b"un travail plus long").unwrap();
    drop(writer);
    assert_eq!(file_identity(&path).unwrap(), identity);
    assert!(!erase_file(&path, identity, is_same).unwrap());
    assert_eq!(fs::read_to_string(&path).unwrap(), "un travail plus long");
    // Sans changement, il part.
    let path = folder.file("b.kyftopo", "b");
    let seen = path.metadata().unwrap().len();
    assert!(erase_file(&path, file_identity(&path).unwrap(), |now| now.len() == seen).unwrap());
    assert!(!path.exists());
}

/// Déplacé, renommé, à la Corbeille ou sous un second nom, un fichier vit encore. Effacé, ou remplacé, non.
#[test]
fn un_fichier_range_ailleurs_vit_encore() {
    let folder = Folder::new();
    let path = folder.file("a.kyftopo", "a");
    let identity = file_identity(&path).unwrap();
    assert!(is_alive(&path, identity).unwrap());
    let bin = folder.at(BIN);
    fs::create_dir(&bin).unwrap();
    for place in [folder.at("ailleurs.kyftopo"), bin.join("$RAB12.kyftopo")] {
        fs::rename(&path, &place).unwrap();
        assert!(is_alive(&path, identity).unwrap());
        // Un autre a pris son nom : cela n'y change rien.
        folder.file("a.kyftopo", "un autre");
        assert!(is_alive(&path, identity).unwrap());
        fs::remove_file(&path).unwrap();
        // Même tenu par un programme qui ne partage rien.
        let held = OpenOptions::new().read(true).share_mode(0).open(&place).unwrap();
        assert!(is_alive(&path, identity).unwrap());
        drop(held);
        fs::rename(&place, &path).unwrap();
    }
    let second = folder.at("b.kyftopo");
    fs::hard_link(&path, &second).unwrap();
    fs::remove_file(&path).unwrap();
    assert!(is_alive(&path, identity).unwrap());
    fs::remove_file(&second).unwrap();
    assert!(!is_alive(&path, identity).unwrap());
    folder.file("a.kyftopo", "un autre");
    assert!(!is_alive(&path, identity).unwrap());
}

/// Dans le doute, on ne dit pas qu'il n'existe plus.
#[test]
fn un_disque_que_l_on_ne_connait_pas_ne_dit_rien() {
    let folder = Folder::new();
    let path = folder.file("a.kyftopo", "a");
    let (volume, number) = file_identity(&path).unwrap();
    assert!(is_alive(&path, (volume ^ 1, number)).is_err());
    // Un autre disque a pris cette lettre : qu'il n'ait pas ce numéro ne dit rien du fichier.
    fs::remove_file(&path).unwrap();
    assert!(!is_alive(&path, (volume, number)).unwrap());
    assert!(is_alive(&path, (volume ^ 1, number)).is_err());
    for far in [
        r"\\serveur\plans\a.kyftopo",
        r"\\?\UNC\serveur\plans\a.kyftopo",
        "a.kyftopo",
        "",
    ] {
        assert!(is_alive(Path::new(far), (volume, number)).is_err(), "{far}");
    }
}

/// Un fichier déplacé par un autre pendant que l'on tient le bon : c'est le bon qui change de nom.
#[test]
fn c_est_le_fichier_ouvert_qui_revient() {
    let folder = Folder::new();
    let (binned, path) = (folder.file("$RAB12.kyftopo", "le bon"), folder.at("a.kyftopo"));
    let identity = file_identity(&binned).unwrap();
    let held = aim(&binned, identity, DELETE | SYNCHRONIZE | FILE_READ_ATTRIBUTES).unwrap();
    fs::rename(&binned, folder.at("ailleurs.kyftopo")).unwrap();
    fs::write(&binned, "un autre").unwrap();
    place_open_file(&held, &path).unwrap();
    drop(held);
    assert_eq!(fs::read_to_string(&path).unwrap(), "le bon");
    assert_eq!(fs::read_to_string(&binned).unwrap(), "un autre");
    assert!(!folder.at("ailleurs.kyftopo").exists());
}

#[test]
fn seul_le_fichier_designe_s_efface() {
    let folder = Folder::new();
    let (path, other) = (folder.file("a.kyftopo", "a"), folder.file("b.kyftopo", "b"));
    let identity = file_identity(&path).unwrap();
    assert_eq!(kind(erase(&other, identity)), io::ErrorKind::NotFound);
    assert!(path.exists() && other.exists());
    assert!(erase(&path, identity).unwrap());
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
    assert_eq!(kind(erase(&path, identity)), io::ErrorKind::NotFound);
    assert_eq!(fs::read_to_string(&path).unwrap(), "un autre");
}

#[test]
fn ni_un_dossier_ni_un_chemin_sans_racine_ne_s_efface() {
    let folder = Folder::new();
    let inside = folder.at("dossier");
    fs::create_dir(&inside).unwrap();
    assert!(erase(&inside, (1, [1; 16])).is_err());
    assert!(inside.exists());
    for path in ["a.kyftopo", r"dossier\a.kyftopo", "*", ""] {
        let done = erase(Path::new(path), (1, [1; 16]));
        assert_eq!(kind(done), io::ErrorKind::InvalidInput, "{path}");
        assert!(is_fixed(Path::new(path)).is_err(), "{path}");
    }
    let path = folder.file("a.kyftopo", "a");
    let identity = file_identity(&path).unwrap();
    assert!(erase(&path.with_file_name("*.kyftopo"), identity).is_err());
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
    assert!(erase(&second, identity).unwrap());
    assert!(path.exists() && !second.exists());
    let link = folder.at("lien.kyftopo");
    // Windows ne le permet pas à tous les comptes. Chez GitHub, si : l'essai n'y est jamais sauté.
    let made = std::os::windows::fs::symlink_file(&path, &link);
    if std::env::var("GITHUB_ACTIONS").as_deref() == Ok("true") {
        assert!(made.is_ok(), "{made:?}");
    }
    if made.is_ok() {
        assert_eq!(file_identity(&link).unwrap(), identity);
        assert_eq!(kind(erase(&link, identity)), io::ErrorKind::InvalidInput);
        assert!(link.symlink_metadata().is_ok() && path.exists());
    }
}

/// Un dossier du chemin mène maintenant ailleurs. Une jonction se pose sans droit d'administrateur.
#[test]
fn un_dossier_devie_ne_fait_pas_effacer_un_autre() {
    let folder = Folder::new();
    let (shown, other, link) = (folder.at("montre"), folder.at("autre"), folder.at("jonction"));
    for (place, content) in [(&shown, "montré"), (&other, "un autre")] {
        fs::create_dir(place).unwrap();
        fs::write(place.join("a.kyftopo"), content).unwrap();
    }
    // `mklink` lit « /nom » comme une option.
    let plain = |path: &Path| path.to_str().unwrap().replace('/', "\\");
    let lead_to = |goal: &Path| {
        let made = std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .args([plain(&link), plain(goal)])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .unwrap();
        assert!(made.status.success(), "{made:?}");
    };
    let path = link.join("a.kyftopo");
    lead_to(&shown);
    let identity = file_identity(&path).unwrap();
    // Le vrai chemin, celui que l'on donne à l'Explorateur, ne passe plus par elle.
    let held = aim(&path, identity, FILE_READ_ATTRIBUTES).unwrap();
    assert!(place_of(&held).unwrap().ends_with(r"montre\a.kyftopo"));
    drop(held);
    fs::remove_dir(&link).unwrap();
    lead_to(&other);
    assert_eq!(kind(erase(&path, identity)), io::ErrorKind::NotFound);
    assert_eq!(fs::read_to_string(other.join("a.kyftopo")).unwrap(), "un autre");
    assert_eq!(fs::read_to_string(shown.join("a.kyftopo")).unwrap(), "montré");
    // Ni la jonction elle-même.
    assert!(erase(&link, file_identity(&other.join("a.kyftopo")).unwrap()).is_err());
    fs::remove_dir(&link).unwrap();
    assert!(other.join("a.kyftopo").exists());
}

#[test]
fn un_second_nom_se_voit() {
    let folder = Folder::new();
    let path = folder.file("a.kyftopo", "a");
    assert!(!has_other_name(&path).unwrap());
    let second = folder.at("b.kyftopo");
    fs::hard_link(&path, &second).unwrap();
    assert!(has_other_name(&path).unwrap() && has_other_name(&second).unwrap());
    fs::remove_file(&second).unwrap();
    assert!(!has_other_name(&path).unwrap());
    assert!(has_other_name(&second).is_err());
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
    assert_eq!(erase(&path, identity).unwrap_err().raw_os_error(), Some(32));
    drop(held);
    let plain = path.metadata().unwrap().permissions();
    let mut locked = plain.clone();
    locked.set_readonly(true);
    fs::set_permissions(&path, locked).unwrap();
    assert_eq!(erase(&path, identity).unwrap_err().raw_os_error(), Some(5));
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
    let identity = file_identity(&file).unwrap();
    assert!(matches!(
        restore(&file, identity, &path).unwrap_err().raw_os_error(),
        Some(80 | 183)
    ));
    assert_eq!(fs::read_to_string(&path).unwrap(), "un autre");
    assert!(file.exists() && about.exists());
    // Hors de la Corbeille, ou sans la marque des siens, rien ne bouge.
    let outside = folder.file("$RAB12.kyftopo", "dehors");
    let free = folder.at("libre.kyftopo");
    for wrong in [&outside, &about, &path] {
        let own = file_identity(wrong).unwrap();
        assert_eq!(kind(restore(wrong, own, &free)), io::ErrorKind::InvalidInput);
    }
    assert_eq!(
        kind(restore(&file, identity, Path::new("libre.kyftopo"))),
        io::ErrorKind::InvalidInput
    );
    // La Corbeille s'est vidée, et un autre fichier y a pris ce nom : rien ne bouge.
    let kept = folder.at("gardé.kyftopo");
    fs::rename(&file, &kept).unwrap();
    fs::write(&file, "un autre").unwrap();
    assert_eq!(kind(restore(&file, identity, &free)), io::ErrorKind::NotFound);
    assert!(file.exists() && about.exists());
    fs::remove_file(&file).unwrap();
    fs::rename(&kept, &file).unwrap();
    assert!(!free.exists());
    restore(&file, identity, &free).unwrap();
    assert_eq!(fs::read_to_string(&free).unwrap(), "a");
    assert!(!file.exists() && !about.exists());
    assert_eq!(
        kind(restore(&file, identity, &folder.at("c.kyftopo"))),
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
    assert!(restore(&binned, identity, &path).is_err());
    fs::remove_file(&path).unwrap();
    assert!(restore(&binned, (identity.0, [7; 16]), &path).is_err());
    assert!(binned.exists());
    restore(&binned, identity, &path).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "témoin");
}
