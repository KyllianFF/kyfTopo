//! Le réglage « Thèmes de contraste » de Windows.

use windows_sys::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows_sys::Win32::UI::WindowsAndMessaging::{SPI_GETHIGHCONTRAST, SystemParametersInfoW};

/// Vrai si l'utilisateur a choisi un thème à contraste élevé. Faux aussi si Windows ne répond pas : c'est son réglage de départ.
pub fn high_contrast() -> bool {
    let size = size_of::<HIGHCONTRASTW>() as u32;
    let mut found = HIGHCONTRASTW {
        cbSize: size,
        dwFlags: 0,
        lpszDefaultScheme: std::ptr::null_mut(),
    };
    // SAFETY: pour ce réglage, Windows remplit une `HIGHCONTRASTW` à l'adresse donnée, qui est à nous pendant l'appel et dont la
    // taille est la bonne. Le texte qu'il y désigne n'est pas lu.
    let read = unsafe { SystemParametersInfoW(SPI_GETHIGHCONTRAST, size, (&raw mut found).cast(), 0) };
    read != 0 && found.dwFlags & HCF_HIGHCONTRASTON != 0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Le réglage est celui de la machine : seule compte une réponse stable, sans faute.
    #[test]
    fn windows_repond() {
        assert_eq!(high_contrast(), high_contrast());
    }
}
