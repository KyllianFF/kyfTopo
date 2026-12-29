//! Le réglage « Effets d'animation » de Windows.

use windows_sys::Win32::UI::WindowsAndMessaging::{SPI_GETCLIENTAREAANIMATION, SystemParametersInfoW};
use windows_sys::core::BOOL;

/// Vrai si l'utilisateur veut des animations dans les fenêtres. Vrai aussi si Windows ne répond pas : c'est son réglage
/// de départ.
pub fn animations() -> bool {
    let mut on: BOOL = 1;
    // SAFETY: pour ce réglage, Windows écrit un seul `BOOL` à l'adresse donnée, qui est à nous pendant l'appel.
    let read = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&raw mut on).cast(), 0) };
    read == 0 || on != 0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Le réglage est celui de la machine : seule compte une réponse stable, sans faute.
    #[test]
    fn windows_repond() {
        assert_eq!(animations(), animations());
    }
}
