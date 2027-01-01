//! Un raccourci de Windows (`.lnk`) : l'écrire, et lire où il mène.

use crate::com::{Apartment, Object, Owned, Unknown, Unused, check, create};
use std::ffi::OsString;
use std::io;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::ptr::null_mut;
use windows_sys::Win32::UI::Shell::{SLGP_RAWPATH, ShellLink};
use windows_sys::core::{BOOL, GUID, HRESULT, PCWSTR, PWSTR};

const LINK: GUID = GUID::from_u128(0x000214f9_0000_0000_c000_000000000046);
const PERSIST: GUID = GUID::from_u128(0x0000010b_0000_0000_c000_000000000046);

/// `IShellLinkW`.
#[repr(C)]
struct Link {
    unknown: Unknown,
    get_path: unsafe extern "system" fn(Object, PWSTR, i32, Object, u32) -> HRESULT,
    /// De `GetIDList` à `GetWorkingDirectory`.
    others: [Unused; 5],
    set_folder: unsafe extern "system" fn(Object, PCWSTR) -> HRESULT,
    /// De `GetArguments` à `Resolve`.
    more: [Unused; 10],
    set_path: unsafe extern "system" fn(Object, PCWSTR) -> HRESULT,
}

/// `IPersistFile`.
#[repr(C)]
struct Persist {
    unknown: Unknown,
    /// `GetClassID`, `IsDirty`.
    others: [Unused; 2],
    load: unsafe extern "system" fn(Object, PCWSTR, u32) -> HRESULT,
    save: unsafe extern "system" fn(Object, PCWSTR, BOOL) -> HRESULT,
}

/// Écrit un raccourci vers ce programme. Un fichier de ce nom est remplacé : c'est à l'appelant de ne donner qu'un nom libre.
///
/// # Errors
/// Il n'est pas écrit, ou pas en entier.
pub fn write_shortcut(path: &Path, program: &Path) -> io::Result<()> {
    let _apartment = Apartment::enter();
    let link = link_to(program)?;
    let (file, path) = (persist(&link)?, text(path)?);
    // SAFETY: l'interface est vivante, et le texte, fini par un zéro, vit pendant l'appel. Zéro : l'objet ne retient pas ce nom.
    check(unsafe { (file.table().save)(file.object(), path.as_ptr(), 0) })
}

/// Où mène un raccourci, tel qu'il est écrit : rien n'est cherché, ni corrigé. `None` : il ne mène pas à un fichier.
///
/// # Errors
/// Il est absent, ou n'est pas un raccourci.
pub fn shortcut_target(path: &Path) -> io::Result<Option<PathBuf>> {
    let _apartment = Apartment::enter();
    let link = create::<Link>(&ShellLink, &LINK)?;
    let (file, path) = (persist(&link)?, text(path)?);
    // SAFETY: l'interface est vivante, et le texte, fini par un zéro, vit pendant l'appel. Zéro : en lecture.
    check(unsafe { (file.table().load)(file.object(), path.as_ptr(), 0) })?;
    target(&link)
}

/// Un raccourci qui n'est encore dans aucun fichier.
fn link_to(program: &Path) -> io::Result<Owned<Link>> {
    let link = create::<Link>(&ShellLink, &LINK)?;
    let target = text(program)?;
    // SAFETY: l'interface est vivante, et le texte, fini par un zéro, vit pendant l'appel.
    check(unsafe { (link.table().set_path)(link.object(), target.as_ptr()) })?;
    if let Some(folder) = program.parent() {
        let folder = text(folder)?;
        // SAFETY: comme au-dessus.
        check(unsafe { (link.table().set_folder)(link.object(), folder.as_ptr()) })?;
    }
    Ok(link)
}

fn target(link: &Owned<Link>) -> io::Result<Option<PathBuf>> {
    let mut target = [0u16; 1024];
    let size = target.len() as i32;
    // SAFETY: l'interface est vivante ; Windows écrit au plus `size` unités dans un tampon à nous qui en a autant. L'adresse nulle dit que
    // le reste n'intéresse pas.
    check(unsafe {
        (link.table().get_path)(
            link.object(),
            target.as_mut_ptr(),
            size,
            null_mut(),
            SLGP_RAWPATH as u32,
        )
    })?;
    let length = target.iter().position(|unit| *unit == 0).unwrap_or(0);
    let target = target.get(..length).filter(|target| !target.is_empty());
    Ok(target.map(|target| OsString::from_wide(target).into()))
}

/// Le même raccourci, du côté de son fichier.
fn persist(link: &Owned<Link>) -> io::Result<Owned<Persist>> {
    let mut file = null_mut();
    // SAFETY: l'interface est vivante, l'identifiant aussi ; Windows n'écrit que l'adresse d'une interface.
    let code = unsafe { (link.table().unknown.query)(link.object(), &PERSIST, &mut file) };
    Owned::take(code, file)
}

/// Un texte pour l'Explorateur, qui ne lit pas la marque `\\?\`.
fn text(path: &Path) -> io::Result<Vec<u16>> {
    if !path.is_absolute() || path.as_os_str().encode_wide().any(|unit| unit == 0) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    Ok(path.as_os_str().encode_wide().chain([0]).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sans fichier : ces essais tournent aussi sur le poste de quelqu'un.
    #[test]
    fn un_raccourci_mene_ou_on_l_a_dit() {
        let _apartment = Apartment::enter();
        // Le programme n'existe pas : rien ne le cherche.
        let program = std::env::temp_dir().join("à côté").join("kyftopo.exe");
        assert_eq!(target(&link_to(&program).unwrap()).unwrap(), Some(program));
        assert!(link_to(Path::new("kyftopo.exe")).is_err());
    }

    #[test]
    fn ce_qui_n_est_pas_un_raccourci_se_dit() {
        let folder = crate::install::tests::folder("raccourci");
        let file = folder.join("kyfTopo.lnk");
        assert!(shortcut_target(&file).is_err());
        std::fs::write(&file, b"pas un raccourci").unwrap();
        assert!(shortcut_target(&file).is_err());
        std::fs::remove_dir_all(folder).unwrap();
    }

    /// Chez GitHub seulement : il écrit un vrai raccourci, dans un dossier d'essai.
    #[test]
    #[ignore = "écrit un raccourci : machine jetable seulement"]
    fn un_raccourci_ecrit_se_relit() {
        let folder = crate::install::tests::folder("raccourci-ecrit");
        let (link, program) = (
            folder.join("kyfTopo é.lnk"),
            folder.join("à côté").join("kyftopo.exe"),
        );
        write_shortcut(&link, &program).unwrap();
        assert_eq!(shortcut_target(&link).unwrap(), Some(program));
        std::fs::remove_dir_all(folder).unwrap();
    }
}
