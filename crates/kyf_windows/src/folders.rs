//! Les dossiers de l'utilisateur, là où il les a mis.

use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;
use std::ptr::{null_mut, slice_from_raw_parts};
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::UI::Shell::{
    FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_LocalAppData, FOLDERID_Profile, FOLDERID_Programs,
    FOLDERID_Windows, KF_FLAG_DONT_VERIFY, SHGetKnownFolderPath,
};
use windows_sys::core::GUID;

/// Bien plus long que tout chemin de Windows.
const LONGEST: usize = 40_000;

/// Le dossier « Documents ». `None` si Windows ne sait pas le dire. Rien n'est créé, ni même cherché sur le disque.
pub fn documents() -> Option<PathBuf> {
    folder(FOLDERID_Documents)
}

/// Le Bureau.
pub fn desktop() -> Option<PathBuf> {
    folder(FOLDERID_Desktop)
}

/// Les programmes du menu Démarrer de ce compte.
pub fn start_menu() -> Option<PathBuf> {
    folder(FOLDERID_Programs)
}

/// Les données locales de ce compte (`%LOCALAPPDATA%`).
pub fn local_data() -> Option<PathBuf> {
    folder(FOLDERID_LocalAppData)
}

/// Le dossier de ce compte.
pub fn profile() -> Option<PathBuf> {
    folder(FOLDERID_Profile)
}

/// Le dossier de Windows.
pub fn windows() -> Option<PathBuf> {
    folder(FOLDERID_Windows)
}

fn folder(folder: GUID) -> Option<PathBuf> {
    let mut text = null_mut();
    let flags = KF_FLAG_DONT_VERIFY as u32;
    // SAFETY: les deux adresses sont à nous pendant l'appel ; Windows lit la première et écrit la seconde.
    let result = unsafe { SHGetKnownFolderPath(&raw const folder, flags, null_mut(), &raw mut text) };
    if text.is_null() {
        return None;
    }
    let length = (0..LONGEST).position(|rank| {
        let sign = text.wrapping_add(rank);
        // SAFETY: Windows vient de rendre un texte qui finit par un zéro ; on s'arrête à ce zéro.
        let sign = unsafe { *sign };
        sign == 0
    });
    let path = length.map(|length| {
        let signs = slice_from_raw_parts(text, length);
        // SAFETY: ces `length` signes viennent d'être lus un par un, et le texte n'est rendu qu'après.
        let signs = unsafe { &*signs };
        PathBuf::from(OsString::from_wide(signs))
    });
    // SAFETY: le texte vient de Windows, qui demande de le rendre ainsi, même après un échec ; il ne sert plus.
    unsafe { CoTaskMemFree(text.cast()) };
    path.filter(|path| result == 0 && path.is_absolute())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Une machine sans profil n'en a pas ; sinon, le chemin est entier.
    #[test]
    fn les_dossiers_sont_des_chemins_entiers() {
        for path in [documents(), desktop(), start_menu(), local_data(), profile()] {
            assert!(path.is_none_or(|path| path.is_absolute()));
        }
        assert!(windows().unwrap().join("System32").is_dir());
    }
}
