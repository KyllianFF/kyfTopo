//! Ce qu'un remplacement de fichier perdrait : les droits, quelques attributs, la marque « venu d'Internet ».

use std::ffi::OsString;
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::os::windows::io::AsRawHandle;
use std::path::Path;
use windows_sys::Win32::Foundation::{
    ERROR_INSUFFICIENT_BUFFER, ERROR_INVALID_FUNCTION, ERROR_INVALID_LEVEL, ERROR_INVALID_PARAMETER,
    ERROR_NOT_SUPPORTED,
};
use windows_sys::Win32::Security::{
    DACL_SECURITY_INFORMATION, GetKernelObjectSecurity, SE_DACL_AUTO_INHERIT_REQ, SE_DACL_AUTO_INHERITED,
    SE_DACL_PRESENT, SE_DACL_PROTECTED, SetKernelObjectSecurity,
};
use windows_sys::Win32::Storage::FileSystem::{
    DELETE, FILE_ATTRIBUTE_ARCHIVE, FILE_ATTRIBUTE_ENCRYPTED, FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_NORMAL,
    FILE_ATTRIBUTE_NOT_CONTENT_INDEXED, FILE_ATTRIBUTE_PINNED, FILE_ATTRIBUTE_READONLY,
    FILE_ATTRIBUTE_SYSTEM, FILE_ATTRIBUTE_TEMPORARY, FILE_ATTRIBUTE_UNPINNED, FILE_BASIC_INFO,
    FILE_FLAG_WRITE_THROUGH, FILE_READ_ATTRIBUTES, FILE_RENAME_INFO, FileBasicInfo, FileRenameInfoEx,
    MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW, READ_CONTROL, SYNCHRONIZE,
    SetFileInformationByHandle, WRITE_DAC,
};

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

/// Ce qu'un fichier porte en plus de son contenu, et que son remplaçant doit reprendre.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dress {
    rights: Rights,
    attributes: u32,
    zone: Option<Vec<u8>>,
}

impl Dress {
    /// Lit ce que porte ce fichier.
    ///
    /// L'ouverture demande aussi le droit de le supprimer, sans s'en servir : le remplacement en aura besoin. Un fichier tenu
    /// ou interdit se voit ainsi avant que rien ne soit écrit.
    ///
    /// # Errors
    /// Le fichier est absent, tenu ou interdit.
    pub fn of(path: &Path) -> io::Result<Self> {
        let file = OpenOptions::new()
            .access_mode(READ_CONTROL | DELETE | FILE_READ_ATTRIBUTES)
            .open(path)?;
        Ok(Self {
            rights: Rights::of(&file)?,
            attributes: file.metadata()?.file_attributes(),
            zone: read_zone(path),
        })
    }

    /// Vrai si le fichier est en lecture seule.
    pub fn read_only(&self) -> bool {
        self.attributes & FILE_ATTRIBUTE_READONLY != 0
    }

    /// Les attributs à demander dès la création du remplaçant : le chiffrement de Windows ne s'ajoute pas après coup sans
    /// laisser de trace en clair.
    pub fn at_creation(&self) -> u32 {
        self.attributes & FILE_ATTRIBUTE_ENCRYPTED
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
        if (now ^ self.attributes) & self.at_creation() != 0 {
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

/// La liste d'accès d'un fichier, telle quelle, héritages compris.
///
/// Elle se recopie sans que Windows la recalcule d'après le dossier : un fichier venu d'un dossier privé garde ainsi ses
/// droits étroits.
#[derive(Clone, Debug)]
struct Rights {
    /// Un descripteur de sécurité « relatif », aligné comme Windows le demande.
    descriptor: Vec<u32>,
}

impl Rights {
    fn of(file: &File) -> io::Result<Self> {
        let handle = file.as_raw_handle();
        // La plupart tiennent dans 1 Ko. Sinon Windows dit la taille, qui peut encore changer avant l'appel suivant.
        let mut descriptor = vec![0u32; 256];
        for _ in 0..8 {
            let mut needed = 0;
            let size = u32::try_from(descriptor.len() * 4).unwrap_or(u32::MAX);
            // SAFETY: le fichier est ouvert pendant l'appel, et Windows écrit au plus `size` octets dans un tampon à nous qui
            // en a autant.
            let read = unsafe {
                GetKernelObjectSecurity(
                    handle,
                    DACL_SECURITY_INFORMATION,
                    descriptor.as_mut_ptr().cast(),
                    size,
                    &mut needed,
                )
            };
            if read != 0 {
                return Ok(Self { descriptor });
            }
            let error = io::Error::last_os_error();
            if error.raw_os_error() != Some(ERROR_INSUFFICIENT_BUFFER as i32) {
                return Err(error);
            }
            descriptor = vec![0u32; (needed as usize).div_ceil(4)];
        }
        Err(io::Error::other("les droits changent sans arrêt"))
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
/// Un programme qui lit l'ancien fichier et accepte qu'on le supprime ne gêne pas : il continue de lire l'ancien. Tous les
/// disques ne le permettent pas ; sur les autres, l'ancien ne doit être ouvert nulle part, pas même par nous.
///
/// # Errors
/// Le code de Windows. Rien n'a bougé, sauf si le réseau s'est coupé pendant l'appel : on ne peut alors pas savoir.
pub fn replace_file(from: &Path, to: &Path) -> io::Result<()> {
    match rename_over(from, to) {
        // Un disque ou un partage qui ne connaît pas cette demande.
        Err(error)
            if matches!(
                error.raw_os_error().map(|code| code as u32),
                Some(
                    ERROR_INVALID_FUNCTION
                        | ERROR_NOT_SUPPORTED
                        | ERROR_INVALID_PARAMETER
                        | ERROR_INVALID_LEVEL
                )
            ) =>
        {
            move_file(from, to, MOVEFILE_REPLACE_EXISTING)
        }
        done => done,
    }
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
    if moved == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

/// Un chemin comme Windows le lit. Un zéro au milieu désignerait un autre fichier : refusé.
fn wide(path: &Path) -> io::Result<Vec<u16>> {
    let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    if wide.contains(&0) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    wide.push(0);
    Ok(wide)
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
