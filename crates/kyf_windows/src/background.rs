//! La couleur de fond de la fenêtre.

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::ffi::c_void;
use windows_sys::Win32::Foundation::{COLORREF, HWND};
use windows_sys::Win32::Graphics::Gdi::{CreateSolidBrush, DeleteObject};
use windows_sys::Win32::UI::WindowsAndMessaging::{GCLP_HBRBACKGROUND, GetClassLongPtrW, SetClassLongPtrW};

/// Donne la couleur que Windows pose lui-même sur la fenêtre là où rien n'est encore dessiné.
///
/// Quand la fenêtre s'agrandit, la partie découverte se voit avant l'image suivante. winit n'y met aucune couleur :
/// elle reste noire. À rappeler quand la couleur change. Rend faux si Windows refuse ; rien n'a alors changé.
pub fn set_background(window: &impl HasWindowHandle, rgb: [u8; 3]) -> bool {
    let Some(window) = handle(window) else {
        return false;
    };
    // SAFETY: l'appel ne prend qu'une couleur, et rend une brosse à nous ou un pointeur nul.
    let brush = unsafe { CreateSolidBrush(colorref(rgb)) };
    if brush.is_null() {
        return false;
    }
    // SAFETY: `window` vient d'un emprunt de la fenêtre, encore vivante. La brosse est valable, et n'est libérée que
    // lorsqu'une autre l'a remplacée.
    let old = unsafe { SetClassLongPtrW(window, GCLP_HBRBACKGROUND, brush as isize) };
    // SAFETY: même fenêtre ; l'appel ne fait que lire.
    let now = unsafe { GetClassLongPtrW(window, GCLP_HBRBACKGROUND) };
    let set = now == brush as usize;
    // La brosse à rendre : l'ancienne si la nouvelle a pris sa place, sinon la nouvelle. winit crée sa classe sans
    // brosse, donc une ancienne brosse vient toujours d'ici. La dernière est rendue par Windows à la fermeture.
    let unused = if set { old as *mut c_void } else { brush };
    if !unused.is_null() {
        // SAFETY: créée par cette fonction, plus rien ne s'en sert, et elle n'est libérée qu'une fois.
        unsafe { DeleteObject(unused) };
    }
    set
}

/// La fenêtre, telle que Windows la nomme.
pub(crate) fn handle(window: &impl HasWindowHandle) -> Option<HWND> {
    match window.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(window) => Some(window.hwnd.get() as HWND),
        _ => None,
    }
}

/// Windows range les couleurs dans l'autre sens : le rouge dans l'octet le plus bas.
pub(crate) const fn colorref([red, green, blue]: [u8; 3]) -> COLORREF {
    u32::from_le_bytes([red, green, blue, 0])
}

#[cfg(test)]
mod tests {
    use super::*;
    use raw_window_handle::{HandleError, WindowHandle};
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::Graphics::Gdi::{
        CreateBitmap, CreateCompatibleDC, DeleteDC, FillRect, GetPixel, SelectObject,
    };

    #[test]
    fn le_rouge_va_dans_l_octet_le_plus_bas() {
        assert_eq!(colorref([0x12, 0x34, 0x56]), 0x0056_3412);
        assert_eq!(colorref([0xff, 0, 0]), 0xff);
    }

    /// Windows peint dans une image en mémoire : aucune fenêtre, rien à l'écran.
    #[test]
    fn la_brosse_peint_la_couleur_demandee() {
        for rgb in [[0x12, 0x34, 0x56], [0xff, 0xff, 0xff], [0x23, 0x23, 0x23]] {
            // SAFETY: sans contexte donné, Windows en crée un à nous, compatible avec l'écran.
            let context = unsafe { CreateCompatibleDC(std::ptr::null_mut()) };
            // SAFETY: une image vide de 4 sur 4, en 32 bits ; le pointeur nul veut dire « sans contenu ».
            let bitmap = unsafe { CreateBitmap(4, 4, 1, 32, std::ptr::null()) };
            // SAFETY: les deux objets viennent d'être créés.
            let before = unsafe { SelectObject(context, bitmap) };
            // SAFETY: l'appel ne prend qu'une couleur.
            let brush = unsafe { CreateSolidBrush(colorref(rgb)) };
            let area = RECT {
                left: 0,
                top: 0,
                right: 4,
                bottom: 4,
            };
            // SAFETY: contexte et brosse valables, et le rectangle vit pendant l'appel.
            assert_ne!(unsafe { FillRect(context, &area, brush) }, 0);
            // SAFETY: contexte valable ; un point hors de l'image rendrait une valeur, pas une faute.
            assert_eq!(unsafe { GetPixel(context, 2, 2) }, colorref(rgb));
            // SAFETY: l'image est sortie du contexte, puis chaque objet est libéré une fois.
            unsafe { SelectObject(context, before) };
            // SAFETY: plus rien ne s'en sert.
            unsafe { DeleteObject(brush) };
            // SAFETY: plus rien ne s'en sert.
            unsafe { DeleteObject(bitmap) };
            // SAFETY: plus rien ne s'en sert.
            unsafe { DeleteDC(context) };
        }
    }

    #[test]
    fn sans_fenetre_rien_n_est_fait() {
        struct Nowhere;
        impl HasWindowHandle for Nowhere {
            fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
                Err(HandleError::Unavailable)
            }
        }
        assert!(!set_background(&Nowhere, [0, 0, 0]));
    }
}
