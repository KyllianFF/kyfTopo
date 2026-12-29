//! Lire l'écran tel qu'on le voit. Pour les essais seulement.

use crate::background::handle;
use raw_window_handle::HasWindowHandle;
use windows_sys::Win32::Foundation::{COLORREF, POINT};
use windows_sys::Win32::Graphics::Gdi::{CLR_INVALID, ClientToScreen, GetDC, GetPixel, ReleaseDC};

/// La couleur montrée à l'écran en un point de la fenêtre, en pixels depuis le coin de son contenu.
/// `None` si le point est hors de l'écran.
pub fn pixel(window: &impl HasWindowHandle, x: i32, y: i32) -> Option<[u8; 3]> {
    let window = handle(window)?;
    let mut point = POINT { x, y };
    // SAFETY: la fenêtre est vivante, et `point` est à nous pendant l'appel.
    if unsafe { ClientToScreen(window, &mut point) } == 0 {
        return None;
    }
    // SAFETY: sans fenêtre, Windows rend le contexte de tout l'écran, ou un pointeur nul.
    let screen = unsafe { GetDC(std::ptr::null_mut()) };
    if screen.is_null() {
        return None;
    }
    // SAFETY: contexte valable, rendu juste après ; un point hors de l'écran donne `CLR_INVALID`.
    let color: COLORREF = unsafe { GetPixel(screen, point.x, point.y) };
    // SAFETY: contexte pris plus haut, rendu une seule fois.
    unsafe { ReleaseDC(std::ptr::null_mut(), screen) };
    let [red, green, blue, _] = color.to_le_bytes();
    (color != CLR_INVALID).then_some([red, green, blue])
}
