//! La Corbeille de Windows, et l'effacement d'un fichier désigné par ce qu'il est, pas seulement par son nom.
//!
//! Le danger est d'effacer autre chose, ou d'effacer pour de bon ce qui devait aller à la Corbeille. Tout passe donc par [`aim`], qui
//! ouvre le fichier et vérifie que c'est bien lui, et rien n'est dit à la Corbeille avant de l'y avoir vu.

mod shell;

use crate::files::{FIXED, open_file_identity, place_open_file};
use std::fs::{File, Metadata, OpenOptions};
use std::io;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle};
use std::path::{Component, Path, PathBuf, Prefix};
use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
use windows_sys::Win32::Storage::FileSystem::{
    DELETE, ExtendedFileIdType, FILE_DISPOSITION_FLAG_DELETE, FILE_DISPOSITION_FLAG_POSIX_SEMANTICS,
    FILE_DISPOSITION_INFO, FILE_DISPOSITION_INFO_EX, FILE_FLAG_BACKUP_SEMANTICS,
    FILE_FLAG_OPEN_REPARSE_POINT, FILE_FLAG_WRITE_THROUGH, FILE_ID_128, FILE_ID_DESCRIPTOR,
    FILE_ID_DESCRIPTOR_0, FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
    FILE_STANDARD_INFO, FileDispositionInfo, FileDispositionInfoEx, FileStandardInfo, GetDriveTypeW,
    GetFileInformationByHandleEx, GetFinalPathNameByHandleW, GetVolumeNameForVolumeMountPointW, OpenFileById,
    SYNCHRONIZE, SetFileInformationByHandle,
};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RegGetValueW,
};

/// Le dossier de la Corbeille, à la racine de chaque disque.
const BIN: &str = "$Recycle.Bin";
/// Où Windows note les réglages de la Corbeille, disque par disque, et la règle d'une entreprise.
const SETTINGS: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\BitBucket\Volume\";
const POLICY: &str = r"Software\Microsoft\Windows\CurrentVersion\Policies\Explorer";

/// Ce que les autres programmes peuvent faire pendant que l'on tient un fichier ouvert : tout.
const SHARED: u32 = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;

/// Met un seul fichier à la Corbeille, sans rien demander à l'utilisateur. `identity` : son volume et son numéro, relus juste avant ; un
/// autre fichier du même nom n'est pas touché, un dossier ou un lien non plus. Rend où il est dans la Corbeille. `None` : il n'y a pas
/// de Corbeille à cet endroit, et rien n'est effacé.
///
/// # Errors
/// Il n'est pas à la Corbeille.
pub fn recycle(path: &Path, identity: (u64, [u8; 16])) -> io::Result<Option<PathBuf>> {
    // Un partage ou un lecteur amovible n'en a pas : il n'est même pas ouvert.
    if !is_fixed(path)? {
        return Ok(None);
    }
    // Le droit de le supprimer se demande d'abord ici : l'échec a alors un code clair, celui d'un fichier tenu par exemple.
    let size = aim(path, identity, DELETE | FILE_READ_ATTRIBUTES)?
        .metadata()?
        .len();
    // Ensuite, sans aucun droit qui gênerait Windows. Ouvert, il se suit jusque dans la Corbeille.
    let held = aim(path, identity, FILE_READ_ATTRIBUTES)?;
    // Le chemin sans lien ni nom court, et sans la marque `\\?\` que l'Explorateur ne lit pas.
    let Some(plain) = plain(&place_of(&held)?) else {
        return Ok(None);
    };
    if !is_fixed(&plain)? || !keeps(&plain, size) {
        return Ok(None);
    }
    // Il y est déjà : ce n'est pas celui que l'on montre.
    if is_binned(&plain) {
        return Err(io::ErrorKind::NotFound.into());
    }
    // Sans cette marque, « a. » se lirait « a » : le même fichier doit encore répondre.
    aim(&plain, identity, FILE_READ_ATTRIBUTES)?;
    let done = shell::delete(&plain, identity);
    // Seul ce que l'on voit compte : Windows répond parfois oui sans l'avoir fait.
    let place = place_of(&held)?;
    if is_binned(&place) {
        return Ok(Some(place));
    }
    match done {
        Ok(shell::Done::NoBin) => Ok(None),
        Ok(shell::Done::Asked) => Err(io::Error::other("le fichier n'est pas dans la Corbeille")),
        Err(error) => Err(error),
    }
}

/// Sort un fichier de la Corbeille et le remet à ce chemin. Il ne remplace jamais rien. `identity` : le volume et le numéro qu'il avait ;
/// la Corbeille a pu se vider, et un autre y prendre le même nom.
///
/// # Errors
/// Il est toujours dans la Corbeille, ou n'y est plus. Rien n'a bougé.
pub fn restore(binned: &Path, identity: (u64, [u8; 16]), path: &Path) -> io::Result<()> {
    // « $R… » est le fichier ; « $I… », à côté, ce que la Corbeille en dit.
    let name = binned.file_name().and_then(|name| name.to_str());
    let Some(rest) = name.and_then(|name| name.strip_prefix("$R")) else {
        return Err(io::ErrorKind::InvalidInput.into());
    };
    if !is_binned(binned) || !path.is_absolute() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    // C'est ce fichier ouvert qui se déplace : un autre ne peut pas prendre sa place entre les deux.
    let file = aim(binned, identity, DELETE | SYNCHRONIZE | FILE_READ_ATTRIBUTES)?;
    place_open_file(&file, path)?;
    drop(file);
    // S'il reste, la Corbeille montre une ligne vide, que Windows retire en la vidant.
    let _ = std::fs::remove_file(binned.with_file_name(format!("$I{rest}")));
    Ok(())
}

/// Efface un seul fichier, sans passer par la Corbeille. L'identité se lit sur le fichier ouvert, et c'est lui qui s'efface : aucun
/// autre ne peut prendre son nom entre les deux. `is_expected` dit si c'est toujours celui que l'utilisateur a vu ; sinon, rend faux, et il
/// reste. De cette lecture à l'effacement, aucun programme ne peut y écrire.
///
/// # Errors
/// Il est toujours là. Un programme qui l'a ouvert pour y écrire le retient (code 32).
pub fn erase_file(
    path: &Path,
    identity: (u64, [u8; 16]),
    is_expected: impl FnOnce(&Metadata) -> bool,
) -> io::Result<bool> {
    let file = aim_sharing(
        path,
        identity,
        DELETE | FILE_READ_ATTRIBUTES,
        FILE_SHARE_READ | FILE_SHARE_DELETE,
    )?;
    // Personne n'écrit plus : sa taille et sa date sont les dernières.
    if !is_expected(&file.metadata()?) {
        return Ok(false);
    }
    let now = FILE_DISPOSITION_INFO_EX {
        Flags: FILE_DISPOSITION_FLAG_DELETE | FILE_DISPOSITION_FLAG_POSIX_SEMANTICS,
    };
    // SAFETY: le fichier est ouvert pendant l'appel, avec le droit de le supprimer ; Windows ne fait que lire `now`, dont la taille est
    // la bonne.
    let done = unsafe {
        SetFileInformationByHandle(
            file.as_raw_handle(),
            FileDispositionInfoEx,
            (&raw const now).cast(),
            size_of::<FILE_DISPOSITION_INFO_EX>() as u32,
        )
    };
    if done != 0 {
        return Ok(true);
    }
    let error = io::Error::last_os_error();
    // Un disque qui ne connaît pas cette demande : reste celle d'avant.
    if !matches!(error.raw_os_error(), Some(1 | 50 | 87 | 124)) {
        return Err(error);
    }
    let later = FILE_DISPOSITION_INFO { DeleteFile: true };
    // SAFETY: comme au-dessus, avec `later` et sa taille.
    let done = unsafe {
        SetFileInformationByHandle(
            file.as_raw_handle(),
            FileDispositionInfo,
            (&raw const later).cast(),
            size_of::<FILE_DISPOSITION_INFO>() as u32,
        )
    };
    if done == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(true)
    }
}

/// Vrai si ce fichier existe encore sur ce disque, où qu'il soit : sous un autre nom, dans un autre dossier ou dans la Corbeille. `place` :
/// où il était ; seule sa lettre compte.
///
/// # Errors
/// On ne le sait pas : ce n'est pas un disque fixe, ce n'est plus le même, ou il ne sait pas répondre.
pub fn is_alive(place: &Path, identity: (u64, [u8; 16])) -> io::Result<bool> {
    let Some(letter) = letter(place).filter(|_| is_fixed(place).unwrap_or(false)) else {
        return Err(io::ErrorKind::Unsupported.into());
    };
    let root = OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
        .open(format!(r"{}:\", char::from(letter)))?;
    let (volume, folder) = open_file_identity(&root)?;
    if volume != identity.0 {
        // Un autre disque a pris cette lettre.
        return Err(io::ErrorKind::Unsupported.into());
    }
    // Un numéro que personne ne porte et une demande inconnue ont le même code. La racine, elle, existe : si elle répond, ce disque sait.
    if open_file_identity(&open_by_number(&root, folder)?)? != (volume, folder) {
        return Err(io::ErrorKind::Unsupported.into());
    }
    match open_by_number(&root, identity.1) {
        Ok(found) if open_file_identity(&found)? == identity => Ok(true),
        Ok(_) => Err(io::ErrorKind::Unsupported.into()),
        Err(error) if matches!(error.raw_os_error(), Some(2 | 87)) => Ok(false),
        Err(error) => Err(error),
    }
}

/// Ouvre un fichier ou un dossier par son numéro, sans droit sur son contenu. `near` : n'importe quoi d'ouvert sur le même disque.
fn open_by_number(near: &File, number: [u8; 16]) -> io::Result<File> {
    let wanted = FILE_ID_DESCRIPTOR {
        dwSize: size_of::<FILE_ID_DESCRIPTOR>() as u32,
        Type: ExtendedFileIdType,
        Anonymous: FILE_ID_DESCRIPTOR_0 {
            ExtendedFileId: FILE_ID_128 { Identifier: number },
        },
    };
    // SAFETY: `near` est ouvert pendant l'appel ; Windows ne fait que lire `wanted`, dont la taille et la sorte sont les bonnes. La place des
    // droits est nulle : ceux d'office.
    let handle = unsafe {
        OpenFileById(
            near.as_raw_handle(),
            &raw const wanted,
            FILE_READ_ATTRIBUTES,
            SHARED,
            std::ptr::null(),
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
        )
    };
    if handle == INVALID_HANDLE_VALUE || handle.is_null() {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: l'appel vient de l'ouvrir pour nous, et personne d'autre ne le fermera.
    Ok(unsafe { File::from_raw_handle(handle) })
}

/// Vrai si ce fichier porte aussi un autre nom (un « lien dur ») : effacer celui-ci laisse alors son contenu.
///
/// # Errors
/// Il est absent, ou son disque ne le dit pas.
pub fn has_other_name(path: &Path) -> io::Result<bool> {
    let file = OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)?;
    let mut info = FILE_STANDARD_INFO::default();
    // SAFETY: le fichier est ouvert pendant l'appel ; Windows écrit une `FILE_STANDARD_INFO` à nous, dont la taille est la bonne.
    let read = unsafe {
        GetFileInformationByHandleEx(
            file.as_raw_handle(),
            FileStandardInfo,
            (&raw mut info).cast(),
            size_of::<FILE_STANDARD_INFO>() as u32,
        )
    };
    if read == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(info.NumberOfLinks > 1)
}

/// Montre un fichier dans l'Explorateur. N'attend pas : un partage muet retient un fil à part.
///
/// # Errors
/// Le système ne donne pas de fil.
pub fn show_in_folder(path: &Path) -> io::Result<()> {
    let _ = path;
    Err(io::ErrorKind::Unsupported.into())
}

/// Ouvre ce fichier, et vérifie que c'est lui : un fichier ordinaire, ni dossier ni lien, avec ce volume et ce numéro. Un lien n'est pas
/// suivi. Windows refuse de lui-même un nom qui porte un joker.
fn aim(path: &Path, identity: (u64, [u8; 16]), access: u32) -> io::Result<File> {
    aim_sharing(path, identity, access, SHARED)
}

/// Pareil. `share` : ce que les autres programmes peuvent faire tant qu'il est ouvert.
fn aim_sharing(path: &Path, identity: (u64, [u8; 16]), access: u32, share: u32) -> io::Result<File> {
    if !path.is_absolute() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let file = OpenOptions::new()
        .access_mode(access)
        .share_mode(share)
        // Le second ne sert qu'à un changement de nom : il est sur le disque avant que l'appel ne rende la main.
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_WRITE_THROUGH)
        .open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    if open_file_identity(&file)? != identity {
        // Celui que l'on cherchait n'est plus là.
        return Err(io::ErrorKind::NotFound.into());
    }
    Ok(file)
}

/// Vrai si ce chemin entier est sur un disque fixe de ce poste.
fn is_fixed(path: &Path) -> io::Result<bool> {
    if !path.is_absolute() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let Some(letter) = letter(path) else {
        return Ok(false);
    };
    let root = [u16::from(letter), u16::from(b':'), u16::from(b'\\'), 0];
    // SAFETY: `root` finit par un zéro et vit pendant l'appel, qui ne fait que le lire.
    Ok(unsafe { GetDriveTypeW(root.as_ptr()) } == FIXED)
}

fn letter(path: &Path) -> Option<u8> {
    match path.components().next()? {
        Component::Prefix(prefix) => match prefix.kind() {
            Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => Some(letter),
            _ => None,
        },
        _ => None,
    }
}

/// Le chemin d'un fichier ouvert, tel qu'il est maintenant.
fn place_of(file: &File) -> io::Result<PathBuf> {
    let mut text = vec![0u16; 512];
    for _ in 0..4 {
        let size = u32::try_from(text.len()).unwrap_or(u32::MAX);
        // SAFETY: le fichier est ouvert pendant l'appel ; Windows écrit au plus `size` unités dans un tampon à nous qui en a autant.
        let length =
            unsafe { GetFinalPathNameByHandleW(file.as_raw_handle(), text.as_mut_ptr(), size, 0) } as usize;
        if length == 0 {
            return Err(io::Error::last_os_error());
        }
        // Trop court : `length` dit alors la place qu'il faut.
        if let Some(found) = text.get(..length).filter(|_| length < text.len()) {
            return Ok(std::ffi::OsString::from_wide(found).into());
        }
        text = vec![0; length + 1];
    }
    Err(io::Error::other("le chemin change sans arrêt"))
}

/// Ce chemin sans la marque `\\?\`. `None` s'il n'est pas sur un disque à lettre.
fn plain(path: &Path) -> Option<PathBuf> {
    letter(path)?;
    let text = path.to_str()?;
    Some(text.strip_prefix(r"\\?\").unwrap_or(text).into())
}

/// Vrai si ce chemin est dans la Corbeille d'un disque.
fn is_binned(path: &Path) -> bool {
    let is_bin = |part: Component<'_>| part.as_os_str().eq_ignore_ascii_case(BIN);
    path.is_absolute()
        && path
            .parent()
            .is_some_and(|folder| folder.components().any(is_bin))
}

/// Faux si l'utilisateur, ou son entreprise, a réglé ce disque pour effacer tout de suite, ou si ce fichier n'y tient pas : Windows
/// l'effacerait alors sans rien dire. Sans réglage, il y a une Corbeille.
fn keeps(path: &Path, size: u64) -> bool {
    let is_banned = |place: HKEY| number(place, POLICY, "NoRecycleFiles").is_some_and(|value| value != 0);
    if is_banned(HKEY_CURRENT_USER) || is_banned(HKEY_LOCAL_MACHINE) {
        return false;
    }
    let Some(volume) = letter(path).and_then(volume) else {
        return true;
    };
    let settings = format!("{SETTINGS}{volume}");
    if number(HKEY_CURRENT_USER, &settings, "NukeOnDelete").is_some_and(|value| value != 0) {
        return false;
    }
    // En mégaoctets.
    let most = number(HKEY_CURRENT_USER, &settings, "MaxCapacity");
    most.is_none_or(|most| size <= u64::from(most) * 1024 * 1024)
}

/// Le nom que Windows donne au volume de cette lettre : `{…}`.
fn volume(letter: u8) -> Option<String> {
    let root = [u16::from(letter), u16::from(b':'), u16::from(b'\\'), 0];
    let mut name = [0u16; 64];
    // SAFETY: `root` finit par un zéro ; Windows écrit au plus 64 unités, zéro compris, dans un tampon à nous qui en a autant.
    let found =
        unsafe { GetVolumeNameForVolumeMountPointW(root.as_ptr(), name.as_mut_ptr(), name.len() as u32) };
    if found == 0 {
        return None;
    }
    let name = String::from_utf16_lossy(&name);
    let (_, rest) = name.split_once('{')?;
    let (inside, _) = rest.split_once('}')?;
    Some(format!("{{{inside}}}"))
}

/// Un nombre du registre, lu seulement.
fn number(place: HKEY, key: &str, value: &str) -> Option<u32> {
    let text = |text: &str| -> Vec<u16> { text.encode_utf16().chain([0]).collect() };
    let (key, value) = (text(key), text(value));
    let (mut found, mut size) = (0u32, size_of::<u32>() as u32);
    // SAFETY: les deux textes finissent par un zéro et vivent pendant l'appel ; Windows écrit au plus `size` octets dans `found`, qui
    // en a autant, et ne rend qu'un nombre de cette taille.
    let code = unsafe {
        RegGetValueW(
            place,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            (&raw mut found).cast(),
            &mut size,
        )
    };
    (code == 0).then_some(found)
}

/// Un texte pour l'Explorateur, fini par un zéro.
fn text(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain([0]).collect()
}

#[cfg(test)]
mod tests;
