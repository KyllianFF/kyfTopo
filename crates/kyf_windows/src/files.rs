//! Ce qu'un remplacement de fichier perdrait : les droits, quelques attributs, la marque « venu d'Internet ».

use std::ffi::OsString;
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::{Component, Path, Prefix};
use windows_sys::Win32::Foundation::{
    ERROR_ACCESS_DENIED, ERROR_INSUFFICIENT_BUFFER, ERROR_INVALID_PARAMETER, ERROR_NOT_SUPPORTED,
    ERROR_SHARING_VIOLATION,
};
use windows_sys::Win32::Security::{
    AccessCheck, DACL_SECURITY_INFORMATION, DuplicateToken, GENERIC_MAPPING, GROUP_SECURITY_INFORMATION,
    GetKernelObjectSecurity, OWNER_SECURITY_INFORMATION, SE_DACL_AUTO_INHERIT_REQ, SE_DACL_AUTO_INHERITED,
    SE_DACL_PRESENT, SE_DACL_PROTECTED, SecurityIdentification, SetKernelObjectSecurity, TOKEN_DUPLICATE,
    TOKEN_QUERY,
};
use windows_sys::Win32::Storage::FileSystem::{
    DELETE, ENCRYPTION_CERTIFICATE_HASH_LIST, FILE_ALL_ACCESS, FILE_APPEND_DATA, FILE_ATTRIBUTE_ARCHIVE,
    FILE_ATTRIBUTE_ENCRYPTED, FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_NORMAL,
    FILE_ATTRIBUTE_NOT_CONTENT_INDEXED, FILE_ATTRIBUTE_PINNED, FILE_ATTRIBUTE_READONLY,
    FILE_ATTRIBUTE_SYSTEM, FILE_ATTRIBUTE_TEMPORARY, FILE_ATTRIBUTE_UNPINNED, FILE_BASIC_INFO,
    FILE_FLAG_WRITE_THROUGH, FILE_GENERIC_EXECUTE, FILE_GENERIC_READ, FILE_GENERIC_WRITE, FILE_ID_INFO,
    FILE_READ_ATTRIBUTES, FILE_REMOTE_PROTOCOL_INFO, FILE_RENAME_INFO, FILE_WRITE_DATA, FileBasicInfo,
    FileIdInfo, FileRemoteProtocolInfo, FileRenameInfoEx, FreeEncryptionCertificateHashList,
    GetFileInformationByHandleEx, GetVolumeInformationByHandleW, MOVEFILE_REPLACE_EXISTING,
    MOVEFILE_WRITE_THROUGH, MoveFileExW, QueryUsersOnEncryptedFile, READ_CONTROL, SYNCHRONIZE,
    SetFileInformationByHandle, WRITE_DAC,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

/// Les attributs qui suivent un fichier remplacé. « Temporaire » n'en est pas : Proton Drive et OneDrive n'envoient pas un
/// fichier qui le porte. « Lecture seule » non plus : un tel fichier ne se remplace pas.
const KEPT: u32 = FILE_ATTRIBUTE_HIDDEN
    | FILE_ATTRIBUTE_SYSTEM
    | FILE_ATTRIBUTE_NOT_CONTENT_INDEXED
    | FILE_ATTRIBUTE_PINNED
    | FILE_ATTRIBUTE_UNPINNED;

/// Le flux où Windows note qu'un fichier vient d'Internet.
const ZONE: &str = ":Zone.Identifier";
/// Il fait moins de 1 Ko. Au-delà, ce n'est pas le sien : il est laissé.
const MAX_ZONE: u64 = 64 * 1024;

/// Deux demandes faites au remplacement (`FILE_RENAME_FLAG_…`), que `windows-sys` ne donne qu'aux pilotes.
const REPLACE_IF_EXISTS: u32 = 1;
const POSIX_SEMANTICS: u32 = 2;
/// Ce que dit un disque qui sait remplacer un fichier ouvert (`FILE_SUPPORTS_POSIX_UNLINK_RENAME`).
const SUPPORTS_POSIX_RENAME: u32 = 0x400;

/// Écrire dans un fichier, et à sa suite.
const WRITE: u32 = FILE_WRITE_DATA | FILE_APPEND_DATA;

/// Ce qu'un fichier porte en plus de son contenu, et que son remplaçant doit reprendre.
#[derive(Clone, Debug)]
pub struct Dress {
    rights: Rights,
    attributes: u32,
    zone: Option<Vec<u8>>,
    /// Combien de certificats ouvrent un fichier chiffré par Windows. `None` : il ne l'est pas, ou on ne sait pas.
    certificates: Option<u32>,
    /// Faux si un autre programme a empêché de savoir si l'on a le droit d'écrire.
    proven: bool,
}

/// Ce que porte le fichier, et non ce qu'on a pu en prouver : pendant que nous le tenons, la preuve manque, et rien n'a changé.
impl PartialEq for Dress {
    fn eq(&self, other: &Self) -> bool {
        self.rights == other.rights
            && self.attributes == other.attributes
            && self.zone == other.zone
            && self.certificates == other.certificates
    }
}

impl Eq for Dress {}

impl Dress {
    /// Lit ce que porte ce fichier.
    ///
    /// L'ouverture demande aussi le droit de le supprimer, sans s'en servir : le remplacement en aura besoin. Le droit d'y
    /// écrire est demandé à part. Le remplacement, lui, s'en passerait : il ne dépend que du dossier.
    ///
    /// # Errors
    /// Le fichier est absent ou tenu ; ou bien y écrire est interdit (code 5).
    pub fn of(path: &Path) -> io::Result<Self> {
        let file = OpenOptions::new()
            .access_mode(READ_CONTROL | DELETE | FILE_READ_ATTRIBUTES)
            .open(path)?;
        let attributes = file.metadata()?.file_attributes();
        // En lecture seule, Windows refuserait aussi, et l'on ne saurait plus pourquoi.
        let proven = attributes & FILE_ATTRIBUTE_READONLY != 0 || may_write(&file, path)?;
        let encrypted = attributes & FILE_ATTRIBUTE_ENCRYPTED != 0;
        Ok(Self {
            rights: Rights::of(&file)?,
            attributes,
            zone: read_zone(path),
            certificates: if encrypted { certificates(path).ok() } else { None },
            proven,
        })
    }

    /// Faux si rien ne prouve encore que l'on a le droit d'écrire dans ce fichier : un autre programme le tient, et sa liste d'accès ne
    /// se lit pas d'ici. Il faut alors réessayer, jamais remplacer.
    pub fn proven(&self) -> bool {
        self.proven
    }

    /// Vrai si le fichier est en lecture seule.
    pub fn read_only(&self) -> bool {
        self.attributes & FILE_ATTRIBUTE_READONLY != 0
    }

    /// Vrai si Windows chiffre ce fichier.
    pub fn encrypted(&self) -> bool {
        self.attributes & FILE_ATTRIBUTE_ENCRYPTED != 0
    }

    /// Vrai si d'autres que nous peuvent ouvrir ce fichier chiffré, ou si l'on n'en sait rien. Son remplaçant, chiffré pour nous
    /// seuls, leur serait fermé. Un compte qui a deux certificats compte aussi pour deux : mieux vaut refuser à tort.
    pub fn shared(&self) -> bool {
        self.encrypted() && self.certificates != Some(1)
    }

    /// Donne tout cela à un fichier neuf et encore vide, ouvert en écriture. Rend faux si les droits ou le chiffrement ne
    /// sont pas les mêmes ensuite. La marque et les attributs, eux, ne bloquent pas : tous les disques ne les connaissent pas.
    ///
    /// # Errors
    /// Les droits du fichier neuf n'ont pas pu être lus ou posés.
    pub fn put_on(&self, file: &File, path: &Path) -> io::Result<bool> {
        // Dans le même dossier, les droits sont le plus souvent déjà les bons. Sur bien des partages, on ne peut que les lire.
        if Rights::of(file)? != self.rights {
            // Ce droit-là ne gêne pas une ouverture exclusive.
            let door = OpenOptions::new()
                .access_mode(READ_CONTROL | WRITE_DAC)
                .open(path)?;
            self.rights.put_on(&door)?;
            if Rights::of(&door)? != self.rights {
                return Ok(false);
            }
        }
        let now = file.metadata()?.file_attributes();
        if (now ^ self.attributes) & FILE_ATTRIBUTE_ENCRYPTED != 0 {
            return Ok(false);
        }
        if let Some(zone) = &self.zone {
            let _ = write_zone(path, zone);
        }
        // « Archive » reste : c'est à lui que les sauvegardes voient un fichier changé.
        let wanted = (now & FILE_ATTRIBUTE_ARCHIVE) | (self.attributes & KEPT);
        if wanted != now & (FILE_ATTRIBUTE_ARCHIVE | FILE_ATTRIBUTE_TEMPORARY | KEPT) {
            let _ = set_attributes(file, wanted);
        }
        Ok(true)
    }
}

/// Échoue si les droits interdisent d'écrire dans ce fichier ; rend faux si rien ne le prouve. Rien n'est écrit, et la date ne change
/// pas.
fn may_write(file: &File, path: &Path) -> io::Result<bool> {
    let asked = OpenOptions::new().access_mode(WRITE).open(path);
    proof(asked.map(drop), allowed(file))
}

/// Deux témoins : l'ouverture, et la liste d'accès. « Tenu » (code 32) ne dit rien du droit : l'ordre des contrôles dépend du disque et
/// des filtres posés dessus. Une ouverture réussie ne suffit pas non plus contre la liste : un privilège passe outre.
fn proof(asked: io::Result<()>, listed: Option<bool>) -> io::Result<bool> {
    match (asked, listed) {
        (Err(error), _) if error.raw_os_error() != Some(ERROR_SHARING_VIOLATION as i32) => Err(error),
        (_, Some(false)) => Err(io::Error::from_raw_os_error(ERROR_ACCESS_DENIED as i32)),
        (Ok(()), _) | (Err(_), Some(true)) => Ok(true),
        (Err(_), None) => Ok(false),
    }
}

/// Ce que la liste d'accès de ce fichier donne à notre compte, sans aucun privilège. `None` : on ne sait pas. C'est toujours le cas sur
/// un partage : les groupes de l'autre poste ne sont pas les nôtres.
fn allowed(file: &File) -> Option<bool> {
    if !is_local(file) {
        return None;
    }
    // Windows veut aussi le propriétaire et le groupe.
    let what = OWNER_SECURITY_INFORMATION | GROUP_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION;
    let mut descriptor = descriptor(file, what).ok()?;
    let token = own_token().ok()?;
    let mapping = GENERIC_MAPPING {
        GenericRead: FILE_GENERIC_READ,
        GenericWrite: FILE_GENERIC_WRITE,
        GenericExecute: FILE_GENERIC_EXECUTE,
        GenericAll: FILE_ALL_ACCESS,
    };
    // Les privilèges utilisés : au plus un ou deux, de douze octets chacun.
    let mut privileges = [0u32; 64];
    let mut size = size_of_val(&privileges) as u32;
    let (mut granted, mut status) = (0, 0);
    // SAFETY: le descripteur vient de Windows, entier et aligné ; le jeton est ouvert pendant l'appel ; Windows écrit au plus `size`
    // octets dans un tampon à nous qui en a autant, et deux nombres à nous.
    let checked = unsafe {
        AccessCheck(
            descriptor.as_mut_ptr().cast(),
            token.as_raw_handle(),
            WRITE,
            &mapping,
            privileges.as_mut_ptr().cast(),
            &mut size,
            &mut granted,
            &mut status,
        )
    };
    (checked != 0).then_some(status != 0 && granted & WRITE == WRITE)
}

/// Windows refuse cette réponse à une adresse qui n'est pas un multiple de huit (code 998), et `windows-sys` ne promet que quatre.
#[repr(C, align(8))]
#[derive(Default)]
struct RemoteInfo(FILE_REMOTE_PROTOCOL_INFO);

/// Vrai si ce fichier est sur un disque de ce poste. Dans le doute, faux.
fn is_local(file: &File) -> bool {
    let mut info = RemoteInfo::default();
    // SAFETY: le fichier est ouvert pendant l'appel ; Windows écrit au plus la taille donnée, celle d'une valeur à nous.
    let remote = unsafe {
        GetFileInformationByHandleEx(
            file.as_raw_handle(),
            FileRemoteProtocolInfo,
            (&raw mut info.0).cast(),
            size_of::<FILE_REMOTE_PROTOCOL_INFO>() as u32,
        )
    };
    // Un disque de ce poste ne connaît pas la question.
    remote == 0 && io::Error::last_os_error().raw_os_error() == Some(ERROR_INVALID_PARAMETER as i32)
}

/// Une copie du jeton de notre programme, qui ne sert qu'à poser des questions.
fn own_token() -> io::Result<OwnedHandle> {
    // SAFETY: cet appel ne demande rien, et rend une valeur fixe qui ne se ferme pas.
    let process = unsafe { GetCurrentProcess() };
    let mut raw = std::ptr::null_mut();
    // SAFETY: Windows n'écrit que `raw`, à nous.
    if unsafe { OpenProcessToken(process, TOKEN_DUPLICATE | TOKEN_QUERY, &mut raw) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: l'appel a réussi : ce jeton est ouvert, et à nous seuls.
    let token = unsafe { OwnedHandle::from_raw_handle(raw) };
    let mut raw = std::ptr::null_mut();
    // SAFETY: le premier jeton est ouvert pendant l'appel ; Windows n'écrit que `raw`, à nous.
    if unsafe { DuplicateToken(token.as_raw_handle(), SecurityIdentification, &mut raw) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: comme plus haut.
    Ok(unsafe { OwnedHandle::from_raw_handle(raw) })
}

/// Combien de certificats ouvrent ce fichier chiffré. Ceux de la récupération, posés par l'entreprise, n'y sont pas.
fn certificates(path: &Path) -> io::Result<u32> {
    let path = wide(path)?;
    let mut list: *mut ENCRYPTION_CERTIFICATE_HASH_LIST = std::ptr::null_mut();
    // SAFETY: le chemin est à nous pendant l'appel, et finit par un zéro ; Windows n'écrit que l'adresse d'une liste à lui.
    let code = unsafe { QueryUsersOnEncryptedFile(path.as_ptr(), &mut list) };
    if code != 0 {
        return Err(io::Error::from_raw_os_error(code as i32));
    }
    if list.is_null() {
        return Ok(0);
    }
    // SAFETY: l'appel a réussi : l'adresse, qui n'est pas nulle, est celle d'une liste entière, jusqu'à ce qu'on la rende.
    let count = unsafe { (*list).nCert_Hash };
    // SAFETY: cette liste vient de Windows, n'est rendue qu'une fois, et ne sert plus ensuite.
    unsafe { FreeEncryptionCertificateHashList(list) };
    Ok(count)
}

/// Le volume et le numéro d'un fichier, les mêmes par tous ses chemins : un partage de ce poste, ou un second nom. Ils changent quand
/// le fichier est remplacé.
///
/// # Errors
/// Le fichier est absent, ou son disque ne donne pas de numéro sûr.
pub fn file_identity(path: &Path) -> io::Result<(u64, [u8; 16])> {
    open_file_identity(&OpenOptions::new().access_mode(FILE_READ_ATTRIBUTES).open(path)?)
}

/// La même chose, pour un fichier déjà ouvert.
///
/// # Errors
/// Son disque ne donne pas de numéro sûr.
pub fn open_file_identity(file: &File) -> io::Result<(u64, [u8; 16])> {
    let mut info = FILE_ID_INFO::default();
    // SAFETY: le fichier est ouvert pendant l'appel ; Windows écrit une `FILE_ID_INFO` à nous, dont la taille est la bonne.
    let read = unsafe {
        GetFileInformationByHandleEx(
            file.as_raw_handle(),
            FileIdInfo,
            (&raw mut info).cast(),
            size_of::<FILE_ID_INFO>() as u32,
        )
    };
    if read == 0 {
        return Err(io::Error::last_os_error());
    }
    let number = info.FileId.Identifier;
    // Deux façons de dire « je ne sais pas ».
    if number == [0; 16] || number == [0xff; 16] {
        return Err(io::ErrorKind::Unsupported.into());
    }
    Ok((info.VolumeSerialNumber, number))
}

/// La liste d'accès d'un fichier, telle quelle, héritages compris.
///
/// Elle se recopie sans que Windows la recalcule d'après le dossier : un fichier venu d'un dossier privé garde ainsi ses
/// droits étroits.
#[derive(Clone, Debug)]
struct Rights {
    /// Un descripteur de sécurité « relatif », aligné comme Windows le demande.
    descriptor: Vec<u32>,
}

/// Lit une partie du descripteur de sécurité d'un fichier : `what` dit laquelle.
fn descriptor(file: &File, what: u32) -> io::Result<Vec<u32>> {
    let handle = file.as_raw_handle();
    // La plupart tiennent dans 1 Ko. Sinon Windows dit la taille, qui peut encore changer avant l'appel suivant.
    let mut descriptor = vec![0u32; 256];
    for _ in 0..8 {
        let mut needed = 0;
        let size = u32::try_from(descriptor.len() * 4).unwrap_or(u32::MAX);
        // SAFETY: le fichier est ouvert pendant l'appel, et Windows écrit au plus `size` octets dans un tampon à nous qui en a
        // autant.
        let read = unsafe {
            GetKernelObjectSecurity(handle, what, descriptor.as_mut_ptr().cast(), size, &mut needed)
        };
        if read != 0 {
            return Ok(descriptor);
        }
        let error = io::Error::last_os_error();
        if error.raw_os_error() != Some(ERROR_INSUFFICIENT_BUFFER as i32) {
            return Err(error);
        }
        descriptor = vec![0u32; (needed as usize).div_ceil(4)];
    }
    Err(io::Error::other("les droits changent sans arrêt"))
}

impl Rights {
    fn of(file: &File) -> io::Result<Self> {
        let descriptor = descriptor(file, DACL_SECURITY_INFORMATION)?;
        Ok(Self { descriptor })
    }

    fn put_on(&self, file: &File) -> io::Result<()> {
        let mut descriptor = self.descriptor.clone();
        // Sans cette demande, Windows oublie que la liste suit celle du dossier. Le contrôle est dans les deux octets hauts du
        // premier mot.
        if self.control() & SE_DACL_AUTO_INHERITED != 0
            && let Some(first) = descriptor.first_mut()
        {
            *first |= u32::from(SE_DACL_AUTO_INHERIT_REQ) << 16;
        }
        // SAFETY: le fichier est ouvert pendant l'appel, avec le droit d'écrire sa liste d'accès ; sinon Windows refuse. Le
        // descripteur vient de Windows, entier et aligné, et l'appel ne fait que le lire.
        let set = unsafe {
            SetKernelObjectSecurity(
                file.as_raw_handle(),
                DACL_SECURITY_INFORMATION,
                descriptor.as_mut_ptr().cast(),
            )
        };
        if set == 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(())
        }
    }

    fn control(&self) -> u16 {
        self.descriptor.first().map_or(0, |first| (first >> 16) as u16)
    }

    /// Les entrées de la liste, sans la place vide qui peut la suivre. `None` : pas de liste, donc tout le monde.
    fn entries(&self) -> Option<Vec<u8>> {
        if self.control() & SE_DACL_PRESENT == 0 {
            return None;
        }
        // En-tête du descripteur : la place de la liste est son cinquième mot ; zéro veut dire « aucune ».
        let start = *self.descriptor.get(4)? as usize;
        if start == 0 {
            return None;
        }
        let bytes: Vec<u8> = self
            .descriptor
            .iter()
            .flat_map(|word| word.to_le_bytes())
            .collect();
        let short = |at: usize| {
            Some(usize::from(u16::from_le_bytes([
                *bytes.get(at)?,
                *bytes.get(at + 1)?,
            ])))
        };
        // En-tête de la liste : huit octets, avec le nombre d'entrées au cinquième. Chaque entrée dit sa taille.
        let count = short(start + 4)?;
        let first = start + 8;
        let mut end = first;
        for _ in 0..count {
            end += short(end + 2)?;
        }
        bytes.get(first..end).map(<[u8]>::to_vec)
    }
}

/// Mêmes entrées, dans le même ordre, et même lien avec le dossier.
impl PartialEq for Rights {
    fn eq(&self, other: &Self) -> bool {
        let tied = |rights: &Self| rights.control() & (SE_DACL_PRESENT | SE_DACL_PROTECTED);
        tied(self) == tied(other) && self.entries() == other.entries()
    }
}

impl Eq for Rights {}

/// Met un fichier à la place d'un autre du même disque, d'un seul coup, et attend que ce soit sur le disque. Le nom n'est jamais
/// absent.
///
/// Un programme qui lit l'ancien fichier et accepte qu'on le supprime ne gêne pas : il continue de lire l'ancien.
///
/// # Errors
/// Le code de Windows. Rien n'a bougé, sauf si le réseau s'est coupé pendant l'appel : on ne peut alors pas savoir. Les codes 1, 50,
/// 87 et 124 disent que ce disque, ou ce partage, ne connaît pas cette demande : reste [`replace_closed_file`].
pub fn replace_file(from: &Path, to: &Path) -> io::Result<()> {
    rename_over(from, to)
}

/// Le remplacement d'avant, pour les disques qui ne connaissent pas l'autre. L'ancien fichier ne doit être ouvert nulle part, pas même
/// par nous.
///
/// # Errors
/// Comme [`replace_file`].
pub fn replace_closed_file(from: &Path, to: &Path) -> io::Result<()> {
    move_file(from, to, MOVEFILE_REPLACE_EXISTING)
}

/// Donne un nom à un fichier, seulement si personne ne le porte (codes 80 ou 183 sinon), et attend que ce soit sur le disque.
///
/// # Errors
/// Comme [`replace_file`].
pub fn place_file(from: &Path, to: &Path) -> io::Result<()> {
    move_file(from, to, 0)
}

fn move_file(from: &Path, to: &Path, flags: u32) -> io::Result<()> {
    let (from, to) = (wide(from)?, wide(to)?);
    // SAFETY: les deux textes sont à nous pendant l'appel, et finissent par un zéro.
    let moved = unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), MOVEFILE_WRITE_THROUGH | flags) };
    if moved == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

/// Le remplacement « à la manière d'Unix » : `MoveFileExW` refuse, lui, un fichier que quelqu'un lit, même s'il le partage.
fn rename_over(from: &Path, to: &Path) -> io::Result<()> {
    const NAME: usize = std::mem::offset_of!(FILE_RENAME_INFO, FileName);
    const LENGTH: usize = std::mem::offset_of!(FILE_RENAME_INFO, FileNameLength);
    let name = wide(to)?;
    // La taille du nom ne compte pas le zéro final.
    let length = u32::try_from((name.len() - 1) * 2).map_err(|_| io::ErrorKind::InvalidInput)?;
    let mut bytes = vec![0u8; size_of::<FILE_RENAME_INFO>().max(NAME + name.len() * 2)];
    bytes[..4].copy_from_slice(&(REPLACE_IF_EXISTS | POSIX_SEMANTICS).to_le_bytes());
    bytes[LENGTH..LENGTH + 4].copy_from_slice(&length.to_le_bytes());
    for (place, unit) in bytes[NAME..].as_chunks_mut::<2>().0.iter_mut().zip(name) {
        *place = unit.to_le_bytes();
    }
    // La même chose, alignée comme Windows le demande.
    let info: Vec<u64> = bytes
        .chunks(8)
        .map(|chunk| {
            let mut word = [0; 8];
            word[..chunk.len()].copy_from_slice(chunk);
            u64::from_le_bytes(word)
        })
        .collect();
    let file = OpenOptions::new()
        .access_mode(DELETE | SYNCHRONIZE)
        // Le changement de nom part sur le disque avant que l'appel ne rende la main.
        .custom_flags(FILE_FLAG_WRITE_THROUGH)
        .open(from)?;
    // SAFETY: le fichier est ouvert pendant l'appel ; Windows lit une `FILE_RENAME_INFO` suivie de son nom, dans un tampon à
    // nous, aligné sur huit octets, dont la taille est au moins celle donnée.
    let moved = unsafe {
        SetFileInformationByHandle(
            file.as_raw_handle(),
            FileRenameInfoEx,
            info.as_ptr().cast(),
            bytes.len() as u32,
        )
    };
    if moved != 0 {
        return Ok(());
    }
    let error = io::Error::last_os_error();
    // Un disque peut comprendre la demande et refuser quand même un fichier ouvert, parce qu'il ne sait pas faire.
    if error.raw_os_error() == Some(ERROR_ACCESS_DENIED as i32) && !knows_open_rename(&file) {
        return Err(io::Error::from_raw_os_error(ERROR_NOT_SUPPORTED as i32));
    }
    Err(error)
}

/// Vrai si le disque de ce fichier dit savoir remplacer un fichier ouvert, ou ne répond pas.
fn knows_open_rename(file: &File) -> bool {
    let mut flags = 0;
    // SAFETY: le fichier est ouvert pendant l'appel ; Windows n'écrit que `flags`, à nous. Les autres places sont nulles, donc non
    // demandées, et leurs tailles sont zéro.
    let read = unsafe {
        GetVolumeInformationByHandleW(
            file.as_raw_handle(),
            std::ptr::null_mut(),
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut flags,
            std::ptr::null_mut(),
            0,
        )
    };
    read == 0 || flags & SUPPORTS_POSIX_RENAME != 0
}

/// Un chemin comme Windows le lit : entier, avec le préfixe qui lève la limite de 260 signes. Un zéro au milieu désignerait un autre
/// fichier : refusé.
fn wide(path: &Path) -> io::Result<Vec<u16>> {
    if path.as_os_str().encode_wide().any(|unit| unit == 0) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let whole = std::path::absolute(path)?;
    let (start, skipped) = match whole.components().next() {
        Some(Component::Prefix(prefix)) => match prefix.kind() {
            Prefix::Disk(_) => (r"\\?\", 0),
            // « \\serveur » devient « \\?\UNC\serveur ».
            Prefix::UNC(..) => (r"\\?\UNC", 1),
            // Il l'a déjà.
            _ => ("", 0),
        },
        _ => ("", 0),
    };
    let rest = whole.as_os_str().encode_wide().skip(skipped);
    Ok(start.encode_utf16().chain(rest).chain([0]).collect())
}

/// Remplace les attributs d'un fichier ouvert en écriture. Ses dates ne changent pas.
fn set_attributes(file: &File, attributes: u32) -> io::Result<()> {
    let info = FILE_BASIC_INFO {
        // Zéro : la date reste.
        CreationTime: 0,
        LastAccessTime: 0,
        LastWriteTime: 0,
        ChangeTime: 0,
        // Zéro voudrait dire « ne rien changer ».
        FileAttributes: if attributes == 0 {
            FILE_ATTRIBUTE_NORMAL
        } else {
            attributes
        },
    };
    // SAFETY: le fichier est ouvert pendant l'appel ; Windows lit une `FILE_BASIC_INFO` à nous, dont la taille est la bonne.
    let set = unsafe {
        SetFileInformationByHandle(
            file.as_raw_handle(),
            FileBasicInfo,
            (&raw const info).cast(),
            size_of::<FILE_BASIC_INFO>() as u32,
        )
    };
    if set == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

fn zone(path: &Path) -> OsString {
    let mut stream = path.as_os_str().to_owned();
    stream.push(ZONE);
    stream
}

/// La marque d'un fichier, s'il en a une et que son disque la connaît.
fn read_zone(path: &Path) -> Option<Vec<u8>> {
    let mut found = Vec::new();
    let file = File::open(zone(path)).ok()?;
    file.take(MAX_ZONE + 1).read_to_end(&mut found).ok()?;
    (found.len() as u64 <= MAX_ZONE).then_some(found)
}

fn write_zone(path: &Path, found: &[u8]) -> io::Result<()> {
    let mut file = File::create(zone(path))?;
    file.write_all(found)?;
    file.sync_all()
}

#[cfg(test)]
mod tests;
