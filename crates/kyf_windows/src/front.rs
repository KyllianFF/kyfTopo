//! Passer devant. Windows ne le permet qu'au programme que l'utilisateur vient d'utiliser, ou à celui à qui ce programme cède ce droit.

use crate::background::handle;
use crate::owner::is_companion;
use raw_window_handle::HasWindowHandle;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, GetForegroundWindow, IsIconic, SW_RESTORE, SetForegroundWindow, ShowWindow,
};

/// Cède à un autre programme le droit de passer devant, que l'on a si l'utilisateur vient de nous lancer. Seulement à un programme
/// vivant de la même séance et du même compte. Rend faux si ce n'en est pas un, ou si Windows refuse : rien n'a alors changé.
pub fn give_front(process: u32) -> bool {
    // SAFETY: l'appel ne prend qu'un nombre. Ce n'est pas celui qui veut dire « n'importe qui » : aucun programme ne le porte.
    is_companion(process) && unsafe { AllowSetForegroundWindow(process) } != 0
}

/// Fait passer cette fenêtre devant les autres, et la rétablit si elle est réduite. À appeler depuis son fil. Rend faux si Windows
/// refuse : c'est à l'appelant de la signaler autrement. Aucune touche n'est simulée pour l'y forcer.
pub fn come_front(window: &impl HasWindowHandle) -> bool {
    let Some(window) = handle(window) else {
        return false;
    };
    // SAFETY: `window` vient d'un emprunt de la fenêtre, encore vivante ; l'appel ne fait que lire.
    if unsafe { IsIconic(window) } != 0 {
        // SAFETY: même fenêtre.
        unsafe { ShowWindow(window, SW_RESTORE) };
    }
    // SAFETY: même fenêtre.
    let is_done = unsafe { SetForegroundWindow(window) } != 0;
    // Windows dit parfois oui, et ne fait que clignoter dans la barre des tâches.
    // SAFETY: l'appel ne prend rien, et rend une fenêtre que l'on ne fait que comparer.
    is_done && unsafe { GetForegroundWindow() } == window
}

#[cfg(test)]
mod tests {
    use super::*;
    use raw_window_handle::{HandleError, WindowHandle};

    #[test]
    fn sans_programme_ni_fenetre_rien_n_est_fait() {
        struct Nowhere;
        impl HasWindowHandle for Nowhere {
            fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
                Err(HandleError::Unavailable)
            }
        }
        assert!(!come_front(&Nowhere));
        assert!(!give_front(0) && !give_front(u32::MAX));
    }
}
