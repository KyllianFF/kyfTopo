//! À qui est un dossier, et dans quelle séance tourne kyfTopo.

use std::fs::{File, OpenOptions};
use std::io;
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::Path;
use windows_sys::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, HANDLE, WAIT_TIMEOUT};
use windows_sys::Win32::Security::{
    DACL_SECURITY_INFORMATION, GetKernelObjectSecurity, GetTokenInformation, OWNER_SECURITY_INFORMATION,
    TOKEN_INFORMATION_CLASS, TOKEN_QUERY, TokenElevationType, TokenElevationTypeFull, TokenUser,
};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS,
    FILE_FLAG_OPEN_REPARSE_POINT, FILE_READ_ATTRIBUTES, READ_CONTROL,
};
use windows_sys::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows_sys::Win32::System::SystemInformation::{ComputerNamePhysicalDnsHostname, GetComputerNameExW};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
    WaitForSingleObject,
};

/// Un compte, tel que Windows l'écrit : version, nombre de parties, autorité sur six octets, puis les parties.
type Account = Vec<u8>;

/// Vrai si ce dossier est un vrai dossier, et que nous seuls y avons accès, avec le système et les administrateurs. Une entrée que
/// l'on ne sait pas lire compte pour un inconnu.
///
/// # Errors
/// Le dossier est absent, ou ne se laisse pas lire.
pub fn is_private(folder: &Path) -> io::Result<bool> {
    let folder = OpenOptions::new()
        .access_mode(READ_CONTROL | FILE_READ_ATTRIBUTES)
        // Un lien s'ouvre lui-même, et se voit.
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(folder)?;
    let marks = folder.metadata()?.file_attributes();
    if marks & FILE_ATTRIBUTE_DIRECTORY == 0 || marks & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Ok(false);
    }
    let us = user()?;
    Ok(is_only_ours(&descriptor(&folder)?, &us).unwrap_or(false))
}

/// Le numéro de la séance de Windows où tourne ce programme : deux séances d'un même compte n'ont pas le même écran. `None` s'il a été
/// lancé « en tant qu'administrateur » : il ne doit rien recevoir d'un programme qui n'a pas ses droits.
///
/// # Errors
/// Windows ne le dit pas.
pub fn session() -> io::Result<Option<u32>> {
    // SAFETY: cette poignée est une constante, toujours valable, et ne se rend pas.
    let us = unsafe { GetCurrentProcess() };
    let kind = token(us, TokenElevationType)?;
    if kind.first_chunk() == Some(&TokenElevationTypeFull.to_ne_bytes()) {
        return Ok(None);
    }
    session_of(std::process::id()).map(Some)
}

fn session_of(process: u32) -> io::Result<u32> {
    let mut session = 0;
    // SAFETY: Windows écrit un entier à nous.
    let done = unsafe { ProcessIdToSessionId(process, &raw mut session) };
    if done == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(session)
}

/// Vrai si ce numéro est celui d'un programme vivant, de la même séance et du même compte que nous. Faux au moindre doute.
pub(crate) fn is_companion(process: u32) -> bool {
    let look = || {
        // SAFETY: l'appel ne prend que des nombres, et rend une poignée à nous ou un pointeur nul.
        let handle = unsafe {
            OpenProcess(
                PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
                0,
                process,
            )
        };
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: l'appel a réussi : cette poignée est ouverte, et à nous seuls.
        let other = unsafe { OwnedHandle::from_raw_handle(handle) };
        // SAFETY: la poignée est ouverte. Une attente nulle dit seulement si le programme s'est arrêté.
        let is_alive = unsafe { WaitForSingleObject(other.as_raw_handle(), 0) } == WAIT_TIMEOUT;
        let is_here = session()? == Some(session_of(process)?);
        Ok(is_alive && is_here && user_of(other.as_raw_handle())? == user()?)
    };
    look().unwrap_or(false)
}

/// Le nom de ce poste. Un dossier du compte peut être partagé entre deux postes.
///
/// # Errors
/// Windows ne le dit pas.
pub fn computer() -> io::Result<String> {
    let mut name = [0u16; 256];
    let mut size = 256;
    // SAFETY: Windows écrit au plus `size` caractères dans un tampon à nous qui en a autant, puis leur nombre dans un entier à nous.
    let done =
        unsafe { GetComputerNameExW(ComputerNamePhysicalDnsHostname, name.as_mut_ptr(), &raw mut size) };
    if done == 0 {
        return Err(io::Error::last_os_error());
    }
    let name = name.get(..size as usize).unwrap_or_default();
    Ok(String::from_utf16_lossy(name))
}

/// Notre compte.
fn user() -> io::Result<Account> {
    // SAFETY: cette poignée est une constante, toujours valable, et ne se rend pas.
    user_of(unsafe { GetCurrentProcess() })
}

/// Le compte d'un programme, par une poignée ouverte.
fn user_of(process: HANDLE) -> io::Result<Account> {
    // Une adresse, des marques, puis le compte lui-même, dans le même tampon. Le compte finit le tampon.
    let bytes = token(process, TokenUser)?;
    let start = size_of::<usize>() * 2;
    account(&bytes, start).ok_or_else(|| io::Error::other("un compte illisible"))
}

/// Une réponse de Windows sur un programme, par une poignée ouverte.
fn token(process: HANDLE, what: TOKEN_INFORMATION_CLASS) -> io::Result<Vec<u8>> {
    let mut handle = std::ptr::null_mut();
    // SAFETY: Windows refuse une poignée qui n'est pas celle d'un programme ; il écrit une poignée à nous.
    let opened = unsafe { OpenProcessToken(process, TOKEN_QUERY, &raw mut handle) };
    if opened == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: l'appel a réussi : cette poignée est ouverte, et à nous seuls.
    let token = unsafe { OwnedHandle::from_raw_handle(handle) };
    read(|buffer, size, needed| {
        // SAFETY: la poignée est ouverte pendant l'appel ; Windows écrit au plus `size` octets dans un tampon à nous qui en a autant.
        unsafe { GetTokenInformation(token.as_raw_handle(), what, buffer, size, needed) }
    })
}

/// Le propriétaire et la liste d'accès d'un dossier.
fn descriptor(folder: &File) -> io::Result<Vec<u8>> {
    let asked = OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION;
    read(|buffer, size, needed| {
        // SAFETY: le dossier est ouvert pendant l'appel ; Windows écrit au plus `size` octets dans un tampon à nous qui en a autant.
        unsafe { GetKernelObjectSecurity(folder.as_raw_handle(), asked, buffer, size, needed) }
    })
}

/// Demande avec un tampon, plus grand s'il le faut.
fn read(ask: impl Fn(*mut core::ffi::c_void, u32, *mut u32) -> i32) -> io::Result<Vec<u8>> {
    // Des mots de huit octets : Windows veut un tampon aligné.
    let mut buffer = vec![0u64; 128];
    for _ in 0..8 {
        let mut needed = 0;
        let size = u32::try_from(buffer.len() * 8).unwrap_or(u32::MAX);
        if ask(buffer.as_mut_ptr().cast(), size, &raw mut needed) != 0 {
            let bytes: Vec<u8> = buffer.iter().flat_map(|word| word.to_ne_bytes()).collect();
            return Ok(bytes);
        }
        let error = io::Error::last_os_error();
        if error.raw_os_error() != Some(ERROR_INSUFFICIENT_BUFFER as i32) {
            return Err(error);
        }
        buffer = vec![0u64; (needed as usize).div_ceil(8)];
    }
    Err(io::Error::other("la réponse grandit sans arrêt"))
}

fn account(bytes: &[u8], start: usize) -> Option<Account> {
    let parts = usize::from(*bytes.get(start + 1)?);
    bytes.get(start..start + 8 + parts * 4).map(<[u8]>::to_vec)
}

/// Le système (S-1-5-18), les administrateurs (S-1-5-32-544), et « celui qui crée » (S-1-3-0, S-1-3-4), qui ne peut être que l'un
/// d'eux ou nous.
fn is_trusted(account: &[u8]) -> bool {
    const SYSTEM: &[u8] = &[1, 1, 0, 0, 0, 0, 0, 5, 18, 0, 0, 0];
    const ADMINISTRATORS: &[u8] = &[1, 2, 0, 0, 0, 0, 0, 5, 32, 0, 0, 0, 0x20, 2, 0, 0];
    const CREATOR: &[u8] = &[1, 1, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0];
    const OWNER: &[u8] = &[1, 1, 0, 0, 0, 0, 0, 3, 4, 0, 0, 0];
    [SYSTEM, ADMINISTRATORS, CREATOR, OWNER].contains(&account)
}

/// Lit un descripteur « relatif ». `None` : il n'est pas comme prévu.
fn is_only_ours(bytes: &[u8], us: &[u8]) -> Option<bool> {
    let word = |at: usize| Some(u32::from_le_bytes(*bytes.get(at..)?.first_chunk()?) as usize);
    let short = |at: usize| Some(usize::from(u16::from_le_bytes(*bytes.get(at..)?.first_chunk()?)));
    let is_known = |account: &[u8]| account == us || is_trusted(account);
    // En-tête : quatre octets, puis la place du propriétaire, du groupe, de la liste d'audit et de la liste d'accès.
    let (owner, list) = (word(4)?, word(16)?);
    // Sans liste, tout le monde a tous les droits.
    if owner == 0 || list == 0 || !is_known(&account(bytes, owner)?) {
        return Some(false);
    }
    let mut entry = list + 8;
    for _ in 0..short(list + 4)? {
        match bytes.get(entry)? {
            // Permis : la permission sur quatre octets, puis le compte. Celles qui ne valent que pour les fichiers à venir comptent.
            0 if is_known(&account(bytes, entry + 8)?) => {}
            // Interdit.
            1 => {}
            _ => return Some(false),
        }
        entry += short(entry + 2)?;
    }
    Some(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};

    #[test]
    fn un_programme_mort_ou_d_un_autre_compte_n_est_pas_des_notres() {
        const NO_WINDOW: u32 = 0x0800_0000;
        // Lancé en tant qu'administrateur, on ne reconnaît personne.
        assert_eq!(is_companion(std::process::id()), session().unwrap().is_some());
        // Personne, le système, et un numéro que Windows ne donne pas.
        assert!([0, 4, u32::MAX].into_iter().all(|process| !is_companion(process)));
        // Cet essai, relancé pour dire sa liste. Sa poignée, gardée, empêche un autre de reprendre son numéro.
        let mut other = Command::new(std::env::current_exe().unwrap())
            .arg("--list")
            .stdout(Stdio::null())
            .creation_flags(NO_WINDOW)
            .spawn()
            .unwrap();
        other.wait().unwrap();
        assert!(!is_companion(other.id()));
    }
}
