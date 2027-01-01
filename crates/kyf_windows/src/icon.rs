//! L'icône de la fenêtre, prise dans le programme.

use crate::background::handle;
use raw_window_handle::HasWindowHandle;
use std::ptr::null;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, ICON_BIG, ICON_SMALL, IMAGE_ICON, LoadImageW, SM_CXICON, SM_CXSMICON, SendMessageW,
    WM_SETICON,
};

/// Le numéro de l'icône dans le programme.
const NUMBER: u16 = 1;

/// Donne à la fenêtre l'icône du programme, dans le dessin fait pour chaque taille : la grande pour la barre des tâches et Alt+Tab, la petite
/// pour les listes. Faux si le programme n'en a pas, comme un essai. À appeler une seule fois : Windows les rend à la fin du programme.
pub fn set_icon(window: &impl HasWindowHandle) -> bool {
    let Some(window) = handle(window) else {
        return false;
    };
    // SAFETY: le pointeur nul veut dire « ce programme ». Rien n'est à rendre.
    let program = unsafe { GetModuleHandleW(null()) };
    let sizes = [(ICON_BIG, SM_CXICON), (ICON_SMALL, SM_CXSMICON)];
    sizes.into_iter().all(|(kind, metric)| {
        // SAFETY: l'appel ne prend qu'un numéro.
        let side = unsafe { GetSystemMetrics(metric) };
        // SAFETY: un « nom » plus petit que 65 536 est un numéro, que Windows ne lit pas comme une adresse.
        let icon = unsafe { LoadImageW(program, NUMBER as usize as *const u16, IMAGE_ICON, side, side, 0) };
        if icon.is_null() {
            return false;
        }
        // SAFETY: la fenêtre est vivante et à ce fil ; l'icône le reste jusqu'à la fin du programme.
        unsafe { SendMessageW(window, WM_SETICON, kind as usize, icon as isize) };
        true
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use raw_window_handle::{HandleError, WindowHandle};

    #[test]
    fn sans_fenetre_rien_n_est_fait() {
        struct Nowhere;
        impl HasWindowHandle for Nowhere {
            fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
                Err(HandleError::Unavailable)
            }
        }
        assert!(!set_icon(&Nowhere));
    }
}
