//! Ce qu'un installateur demande à Windows pour un dossier, un programme, et sa propre disparition.

use crate::files::wide;
use crate::owner::account_text;
use std::fs::{File, OpenOptions};
use std::io;
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{ChildStdin, Command, Stdio};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{
    ERROR_ALREADY_EXISTS, ERROR_SHARING_VIOLATION, GetLastError, HANDLE_FLAG_INHERIT, LocalFree,
    SetHandleInformation,
};
use windows_sys::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows_sys::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
use windows_sys::Win32::Storage::FileSystem::{
    CreateDirectoryW, DELETE, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT,
    FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_DELETE_ON_CLOSE, FILE_FLAG_OPEN_REPARSE_POINT, FILE_LIST_DIRECTORY,
    FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, FILE_WRITE_DATA,
    GetDiskFreeSpaceExW,
};
use windows_sys::Win32::System::Threading::{CREATE_NO_WINDOW, CreateMutexW};

/// La place que ce compte peut encore prendre sur le disque de ce dossier, qui existe.
///
/// # Errors
/// Le disque ne le dit pas.
pub fn free_space(folder: &Path) -> io::Result<u64> {
    let folder = wide(folder)?;
    let mut free = 0;
    // SAFETY: le chemin finit par un zéro et vit pendant l'appel ; Windows écrit un nombre à nous, et rien là où l'adresse est nulle.
    let done = unsafe { GetDiskFreeSpaceExW(folder.as_ptr(), &raw mut free, null_mut(), null_mut()) };
    if done == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(free)
}

/// Crée un dossier, et lui seul, où n'ont accès que ce compte, le système et les administrateurs. Il naît ainsi : aucun autre ne peut y
/// entrer avant.
///
/// # Errors
/// Il n'est pas créé. Il existe peut-être déjà.
pub fn make_private_folder(path: &Path) -> io::Result<()> {
    let us = account_text()?;
    let rights = Descriptor::new(&format!(
        "O:{us}D:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;FA;;;{us})"
    ))?;
    let asked = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: rights.0,
        bInheritHandle: 0,
    };
    let path = wide(path)?;
    // SAFETY: le chemin finit par un zéro ; lui, la demande et les droits qu'elle désigne vivent pendant l'appel.
    let done = unsafe { CreateDirectoryW(path.as_ptr(), &raw const asked) };
    if done == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// Tient un vrai dossier ouvert : tant que ceci vit, ni lui ni ceux qui le contiennent ne changent de nom, ne se retirent, ni ne
/// deviennent autre chose. On y écrit et on y retire toujours des fichiers.
///
/// Un dossier encore vide peut malgré tout devenir un lien : le relire après y avoir mis un premier fichier.
///
/// # Errors
/// Il est absent, ce n'est pas un vrai dossier, ou un autre programme est en train de le renommer ou de le retirer.
pub fn hold_folder(path: &Path) -> io::Result<File> {
    let folder = OpenOptions::new()
        // Windows ne partage que ce qui se lit ou s'écrit : lire ses seuls attributs ne le retiendrait pas.
        .access_mode(FILE_LIST_DIRECTORY | FILE_READ_ATTRIBUTES)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)?;
    let marks = folder.metadata()?.file_attributes();
    if marks & FILE_ATTRIBUTE_DIRECTORY == 0 || marks & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err(io::ErrorKind::NotFound.into());
    }
    Ok(folder)
}

/// Des droits lus d'un texte, rendus à Windows quand ils ne servent plus.
pub(crate) struct Descriptor(
    PSECURITY_DESCRIPTOR,
    #[cfg_attr(not(test), expect(dead_code))] u32,
);

impl Descriptor {
    pub(crate) fn new(text: &str) -> io::Result<Self> {
        let text: Vec<u16> = text.encode_utf16().chain([0]).collect();
        let (mut found, mut size) = (null_mut(), 0);
        // SAFETY: le texte finit par un zéro et vit pendant l'appel ; Windows écrit une adresse et un nombre à nous.
        let done = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                text.as_ptr(),
                SDDL_REVISION_1,
                &raw mut found,
                &raw mut size,
            )
        };
        if done == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Self(found, size))
    }

    /// Une copie de ses octets.
    #[cfg(test)]
    pub(crate) fn bytes(&self) -> Vec<u8> {
        let bytes = std::ptr::slice_from_raw_parts(self.0.cast::<u8>(), self.1 as usize);
        // SAFETY: Windows vient d'écrire `self.1` octets à cette adresse, qui n'est pas encore rendue.
        unsafe { &*bytes }.to_vec()
    }
}

impl Drop for Descriptor {
    fn drop(&mut self) {
        // SAFETY: l'adresse vient de Windows, qui demande de la rendre ainsi ; elle ne sert plus.
        unsafe { LocalFree(self.0) };
    }
}

/// Ouvre le programme en cours pour lui-même : tant que ceci vit, personne ne peut le changer ni le remplacer.
///
/// # Errors
/// Un autre programme est en train d'y écrire, ou Windows ne dit pas où il est.
pub fn hold_own_program() -> io::Result<File> {
    OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .open(std::env::current_exe()?)
}

/// Retient un programme fermé : tant que ceci vit, Windows refuse de le lancer, dans toutes les séances et tous les comptes. Il peut
/// encore être remplacé ou retiré. `None` : il tourne, ou un autre programme le tient.
///
/// # Errors
/// Il est absent, ou ce compte ne peut pas y écrire.
pub fn hold_program(path: &Path) -> io::Result<Option<File>> {
    // Windows ne laisse pas écrire dans un programme qui tourne, ni lancer un programme où l'on écrit.
    let held = OpenOptions::new()
        .access_mode(FILE_WRITE_DATA | FILE_READ_ATTRIBUTES)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_DELETE)
        .open(path);
    match held {
        Ok(file) => Ok(Some(file)),
        Err(error) if error.raw_os_error() == Some(ERROR_SHARING_VIOLATION as i32) => Ok(None),
        Err(error) => Err(error),
    }
}

/// Le tour de ce programme, dans cette séance. Windows le rend s'il s'arrête.
#[derive(Debug)]
pub struct Turn(#[expect(dead_code, reason = "sa fin compte, pas son contenu")] OwnedHandle);

/// Prend le tour qui porte ce nom. `None` : un autre l'a.
///
/// # Errors
/// Windows refuse.
pub fn take_turn(name: &str) -> io::Result<Option<Turn>> {
    let name: Vec<u16> = format!(r"Local\{name}").encode_utf16().chain([0]).collect();
    // SAFETY: le nom finit par un zéro et vit pendant l'appel ; l'adresse nulle demande les droits habituels.
    let handle = unsafe { CreateMutexW(null(), 0, name.as_ptr()) };
    // SAFETY: l'appel ne lit que le code du dernier échec de ce fil.
    let code = unsafe { GetLastError() };
    if handle.is_null() {
        return Err(io::Error::from_raw_os_error(code as i32));
    }
    // SAFETY: l'appel a réussi : cette poignée est ouverte, et à nous seuls.
    let turn = Turn(unsafe { OwnedHandle::from_raw_handle(handle) });
    Ok((code != ERROR_ALREADY_EXISTS).then_some(turn))
}

/// Ouvre un programme « à supprimer à la fermeture », avant de le lancer. Il hérite de cette ouverture. Quand le dernier la rend, Windows
/// efface le fichier, sauf si l'image du programme est encore tenue : le fichier reste alors, entier et libre, et personne ne réessaie. Le
/// programme lancé doit donc appeler [`vanish_after_exit`], puis [`outlast_exit`].
///
/// # Errors
/// Il ne sera pas supprimé.
pub fn open_to_vanish(path: &Path) -> io::Result<File> {
    let file = OpenOptions::new()
        .access_mode(DELETE | FILE_READ_ATTRIBUTES)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_DELETE)
        .custom_flags(FILE_FLAG_DELETE_ON_CLOSE)
        .open(path)?;
    // SAFETY: le fichier est ouvert pendant l'appel, qui ne change qu'une marque de sa poignée.
    let done =
        unsafe { SetHandleInformation(file.as_raw_handle(), HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT) };
    if done == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(file)
}

/// Dans le même programme : lance la suite, attend sa fin, et rend son code. Elle ne reçoit aucune de nos ouvertures. Sinon, tout ce qu'elle
/// lancerait à son tour, kyfTopo compris, tiendrait celle de [`open_to_vanish`] tant qu'il vit, et la copie ne partirait pas avant lui.
///
/// # Errors
/// Elle ne se lance pas.
pub fn run_next(command: &mut Command) -> io::Result<Option<i32>> {
    // Sans rien recevoir, elle n'a ni entrée ni sortie : ce sont des vides, et non des numéros qui ne désignent plus rien.
    Ok(command.inherit_handles(false).status()?.code())
}

/// Combien de programmes de Windows tiennent l'ouverture l'un après l'autre. Plus nombreux, ils ne durent pas plus.
const WITNESSES: usize = 3;

/// Dans le programme lancé avec [`open_to_vanish`], dès son début : fait tenir cette ouverture un instant de plus que lui. C'est une
/// chance de partir, et non une promesse, s'il est arrêté net : Windows garde parfois son image plus longtemps qu'eux, et le fichier reste,
/// entier et libre. S'il finit de lui-même, il appelle aussi [`outlast_exit`].
///
/// C'est `sort.exe`, de System32, qui la tient : sans argument, sans fenêtre, il lit un tuyau où rien ne vient, et s'arrête après nous,
/// de quelques millisecondes. Un programme qui occupe beaucoup de mémoire met plus longtemps à s'arrêter : celui qui appelle ceci doit
/// rester léger, et laisser le gros du travail à un programme qu'il attend. `windows` : le dossier de Windows.
///
/// # Errors
/// Il ne se lance pas. Arrêté net, le programme restera sur le disque.
pub fn vanish_after_exit(windows: &Path) -> io::Result<()> {
    // Ce bout du premier tuyau se ferme quand nous nous arrêtons, et pas avant. Chacun finit alors après celui d'avant.
    std::mem::forget(witnesses(windows, Stdio::piped())?);
    Ok(())
}

/// Les lance. `pipe` : ce que lit le premier. Rend l'autre bout, s'il est à nous.
fn witnesses(windows: &Path, mut pipe: Stdio) -> io::Result<Option<ChildStdin>> {
    let system = windows.join("System32");
    let mut ours = None;
    for rank in 1..=WITNESSES {
        let mut witness = Command::new(system.join("sort.exe"))
            .current_dir(&system)
            .stdin(pipe)
            .stdout(if rank < WITNESSES {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()?;
        ours = ours.or(witness.stdin.take());
        pipe = witness.stdout.take().map_or_else(Stdio::null, Stdio::from);
    }
    Ok(ours)
}

/// Dans le même programme, juste avant qu'il s'arrête : fait tenir l'ouverture encore un moment. Windows garde l'image d'un programme un
/// instant après sa mort. Si l'ouverture se ferme à ce moment, l'effacement est refusé, et personne ne réessaie.
///
/// C'est `net.exe`, de System32, sans argument : il écrit son aide, que personne ne lit, et s'arrête. rustup fait de même. Mesures et
/// limites : `docs/adr/0024-moteur-d-installation.md`. `windows` : le dossier de Windows.
///
/// # Errors
/// Il ne se lance pas. Il reste les témoins de [`vanish_after_exit`].
pub fn outlast_exit(windows: &Path) -> io::Result<()> {
    let system = windows.join("System32");
    Command::new(system.join("net.exe"))
        .current_dir(&system)
        // Rien de ce que kyfTopo a reçu ne change ce qu'il charge ou ce qu'il fait.
        .env_clear()
        .env("SystemRoot", windows)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()?;
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests;
