//! Le registre. Tout peut s'y lire ; on n'y écrit que pour ce compte (`HKEY_CURRENT_USER`).
//!
//! Quelles valeurs, c'est `kyf_install` qui le dit. Ici, une seule est lue, écrite ou retirée à la fois, et une clé n'est retirée que vide.

use std::io;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, ERROR_PATH_NOT_FOUND};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, RRF_NOEXPAND, RRF_RT_ANY, RegCloseKey,
    RegDeleteKeyExW, RegDeleteKeyValueW, RegGetValueW, RegOpenKeyExW, RegQueryInfoKeyW, RegSetKeyValueW,
};
use windows_sys::Win32::UI::Shell::{SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify};

/// Bien plus que tout ce que l'on y lit. Une valeur plus longue n'est pas à nous.
const LONGEST: u32 = 1 << 20;

/// Quelle partie du registre.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hive {
    /// Celle de ce compte.
    User,
    /// Celle du poste. Elle se lit seulement.
    Machine,
}

impl Hive {
    fn key(self) -> HKEY {
        match self {
            Self::User => HKEY_CURRENT_USER,
            Self::Machine => HKEY_LOCAL_MACHINE,
        }
    }
}

/// Une valeur telle quelle : sa nature (`REG_SZ`, `REG_DWORD`…) et ses octets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Raw {
    /// Sa nature, en nombre.
    pub kind: u32,
    /// Ses octets.
    pub bytes: Vec<u8>,
}

/// Lit une valeur ; un nom vide est celle par défaut. `None` : elle n'y est pas, ou sa clé non plus.
///
/// # Errors
/// Le registre refuse, ou elle est démesurée.
pub fn value(hive: Hive, key: &str, name: &str) -> io::Result<Option<Raw>> {
    let (key, name) = (text(key)?, text(name)?);
    let mut bytes = vec![0u8; 1024];
    for _ in 0..8 {
        let mut kind = 0;
        let mut size = u32::try_from(bytes.len()).unwrap_or(u32::MAX);
        // SAFETY: les deux textes finissent par un zéro ; Windows écrit au plus `size` octets dans un tampon à nous qui en a autant, puis
        // deux nombres à nous.
        let code = unsafe {
            RegGetValueW(
                hive.key(),
                key.as_ptr(),
                name.as_ptr(),
                RRF_RT_ANY | RRF_NOEXPAND,
                &raw mut kind,
                bytes.as_mut_ptr().cast(),
                &raw mut size,
            )
        };
        match code {
            0 => {
                bytes.truncate(size as usize);
                return Ok(Some(Raw { kind, bytes }));
            }
            ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND => return Ok(None),
            ERROR_MORE_DATA if size <= LONGEST => bytes = vec![0; size as usize + 2],
            code => return Err(io::Error::from_raw_os_error(code as i32)),
        }
    }
    Err(io::Error::other("la valeur grandit sans arrêt"))
}

/// Écrit une valeur de ce compte, et crée sa clé s'il le faut.
///
/// # Errors
/// Elle n'est pas écrite.
pub fn set_user_value(key: &str, name: &str, value: &Raw) -> io::Result<()> {
    let (key, name) = (text(key)?, text(name)?);
    let size = u32::try_from(value.bytes.len()).map_err(|_| io::ErrorKind::InvalidInput)?;
    let bytes = if size == 0 {
        null()
    } else {
        value.bytes.as_ptr().cast()
    };
    // SAFETY: les deux textes finissent par un zéro, et Windows lit `size` octets d'un tampon à nous qui en a autant.
    let code = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            value.kind,
            bytes,
            size,
        )
    };
    done(code)
}

/// Retire une valeur de ce compte. Absente, il n'y a rien à faire.
///
/// # Errors
/// Elle y est toujours.
pub fn remove_user_value(key: &str, name: &str) -> io::Result<()> {
    let (key, name) = (text(key)?, text(name)?);
    // SAFETY: les deux textes finissent par un zéro et vivent pendant l'appel.
    absent_is_done(unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr()) })
}

/// Vrai si cette clé existe.
///
/// # Errors
/// Le registre refuse.
pub fn has_key(hive: Hive, key: &str) -> io::Result<bool> {
    Ok(Key::open(hive, key)?.is_some())
}

/// Retire une clé de ce compte, si elle n'a plus ni valeur ni sous-clé. Faux si elle reste.
///
/// # Errors
/// Le registre refuse.
pub fn remove_empty_user_key(key: &str) -> io::Result<bool> {
    let Some(open) = Key::open(Hive::User, key)? else {
        return Ok(true);
    };
    if !open.is_empty()? {
        return Ok(false);
    }
    drop(open);
    let key = text(key)?;
    // SAFETY: le texte finit par un zéro et vit pendant l'appel. Windows refuse de lui-même une clé qui a des sous-clés.
    absent_is_done(unsafe { RegDeleteKeyExW(HKEY_CURRENT_USER, key.as_ptr(), 0, 0) })?;
    Ok(true)
}

/// Dit à l'Explorateur que les fichiers ne s'ouvrent plus avec les mêmes programmes.
pub fn announce_associations() {
    // SAFETY: pour cette annonce, les deux dernières adresses ne servent pas.
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED as i32, SHCNF_IDLIST, null(), null()) };
}

/// Une clé ouverte pour la lire.
struct Key(HKEY);

impl Key {
    fn open(hive: Hive, key: &str) -> io::Result<Option<Self>> {
        let key = text(key)?;
        let mut open = null_mut();
        // SAFETY: le texte finit par un zéro et vit pendant l'appel ; Windows écrit une poignée à nous.
        let code = unsafe { RegOpenKeyExW(hive.key(), key.as_ptr(), 0, KEY_READ, &raw mut open) };
        match code {
            0 => Ok(Some(Self(open))),
            ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND => Ok(None),
            code => Err(io::Error::from_raw_os_error(code as i32)),
        }
    }

    fn is_empty(&self) -> io::Result<bool> {
        let (mut keys, mut values) = (0, 0);
        let nothing = null_mut::<u32>();
        // SAFETY: la clé est ouverte ; Windows écrit deux nombres à nous, et rien là où l'adresse est nulle.
        let code = unsafe {
            RegQueryInfoKeyW(
                self.0,
                null_mut(),
                nothing,
                null(),
                &raw mut keys,
                nothing,
                nothing,
                &raw mut values,
                nothing,
                nothing,
                nothing,
                null_mut(),
            )
        };
        done(code)?;
        Ok(keys == 0 && values == 0)
    }
}

impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: cette poignée vient d'un appel réussi, et n'est rendue qu'ici.
        unsafe { RegCloseKey(self.0) };
    }
}

fn done(code: u32) -> io::Result<()> {
    if code == 0 {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(code as i32))
    }
}

fn absent_is_done(code: u32) -> io::Result<()> {
    match code {
        ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND => Ok(()),
        code => done(code),
    }
}

/// Un zéro au milieu désignerait autre chose : refusé.
fn text(text: &str) -> io::Result<Vec<u16>> {
    if text.contains('\0') {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    Ok(text.encode_utf16().chain([0]).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lire seulement : ces essais tournent aussi sur le poste de quelqu'un. Écrire s'essaie chez GitHub, avec tout l'installateur.
    #[test]
    fn une_valeur_se_lit_et_une_absente_se_dit() {
        let key = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
        let found = value(Hive::Machine, key, "CurrentBuildNumber").unwrap().unwrap();
        assert!(found.kind == 1 && found.bytes.len() > 4);
        assert_eq!(value(Hive::Machine, key, "kyfTopo absent").unwrap(), None);
        assert_eq!(value(Hive::User, r"Software\kyfTopo absent", "").unwrap(), None);
        assert!(has_key(Hive::Machine, key).unwrap());
        assert!(!has_key(Hive::User, r"Software\kyfTopo absent").unwrap());
        assert!(value(Hive::User, "a\0b", "").is_err());
    }

    /// Plus longue que le premier tampon.
    #[test]
    fn une_longue_valeur_se_lit_en_entier() {
        let key = r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment";
        let path = value(Hive::Machine, key, "Path").unwrap().unwrap();
        assert!(path.bytes.len().is_multiple_of(2) && path.bytes.ends_with(&[0, 0]));
    }
}
