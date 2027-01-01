//! L'arrêt de Windows, pour un programme qui n'a plus de fenêtre et n'en est donc plus prévenu.

use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_SHUTTINGDOWN};

/// Vrai si la séance est en train de se fermer.
pub fn is_ending() -> bool {
    // SAFETY: la fonction prend un entier, rend un entier, et ne touche à aucune mémoire.
    let ending = unsafe { GetSystemMetrics(SM_SHUTTINGDOWN) };
    ending != 0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Les essais tournent dans une séance ouverte.
    #[test]
    fn la_seance_est_ouverte() {
        assert!(!is_ending());
    }
}
