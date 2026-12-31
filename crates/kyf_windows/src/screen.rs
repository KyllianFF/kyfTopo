//! Lire l'écran tel qu'on le voit, et demander à une fenêtre ce que Windows lui demande. Pour les essais seulement.

use crate::background::handle;
use raw_window_handle::HasWindowHandle;
use windows_sys::Win32::Foundation::{COLORREF, HWND, POINT};
use windows_sys::Win32::Graphics::Gdi::{CLR_INVALID, ClientToScreen, GetDC, GetPixel, ReleaseDC};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    HTBOTTOM, HTCAPTION, HTCLIENT, HTLEFT, HTMAXBUTTON, HTRIGHT, HTTOP, HTTOPLEFT, SendMessageW,
    WM_NCHITTEST, WM_NCLBUTTONDOWN, WM_NCLBUTTONUP,
};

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

/// Ce qu'une fenêtre répond quand Windows demande ce qui est sous la souris.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// Le contenu.
    Content,
    /// La barre : la fenêtre s'y prend.
    Bar,
    /// Le bouton Agrandir.
    Maximize,
    /// Le bord gauche.
    Left,
    /// Le bord droit.
    Right,
    /// Le bord du haut.
    Top,
    /// Le bord du bas.
    Bottom,
    /// Le coin en haut à gauche.
    TopLeft,
    /// Une autre réponse de Windows.
    Other(isize),
}

/// Une fenêtre à qui l'essai parle comme Windows, sans souris. Elle peut servir après la fermeture : Windows refuse alors l'appel.
pub struct Probe(HWND);

impl Probe {
    /// Pour cette fenêtre. À garder sur son fil.
    pub fn new(window: &impl HasWindowHandle) -> Option<Self> {
        handle(window).map(Self)
    }

    /// Ce qu'elle répond pour ce point, en pixels depuis le coin de son contenu. `None` si elle n'existe plus.
    pub fn place(&self, x: i32, y: i32) -> Option<Place> {
        let at = self.at(x, y)?;
        Some(match self.send(WM_NCHITTEST, 0, at) {
            place if place == HTCLIENT as isize => Place::Content,
            place if place == HTCAPTION as isize => Place::Bar,
            place if place == HTMAXBUTTON as isize => Place::Maximize,
            place if place == HTLEFT as isize => Place::Left,
            place if place == HTRIGHT as isize => Place::Right,
            place if place == HTTOP as isize => Place::Top,
            place if place == HTBOTTOM as isize => Place::Bottom,
            place if place == HTTOPLEFT as isize => Place::TopLeft,
            other => Place::Other(other),
        })
    }

    /// Appuie sur Agrandir, puis relâche. Faux, sans rien faire, si ce point n'est pas Agrandir : Windows prendrait l'appui pour lui et
    /// attendrait la vraie souris.
    pub fn click_maximize(&self, x: i32, y: i32) -> bool {
        let Some(at) = self
            .at(x, y)
            .filter(|_| self.place(x, y) == Some(Place::Maximize))
        else {
            return false;
        };
        for message in [WM_NCLBUTTONDOWN, WM_NCLBUTTONUP] {
            self.send(message, HTMAXBUTTON as usize, at);
        }
        true
    }

    /// Ce point à l'écran, comme Windows le range dans un message.
    fn at(&self, x: i32, y: i32) -> Option<isize> {
        let mut point = POINT { x, y };
        // SAFETY: `point` est à nous pendant l'appel ; Windows refuse une fenêtre qui n'existe plus.
        if unsafe { ClientToScreen(self.0, &mut point) } == 0 {
            return None;
        }
        let ([x0, x1, ..], [y0, y1, ..]) = (point.x.to_le_bytes(), point.y.to_le_bytes());
        Some(i32::from_le_bytes([x0, x1, y0, y1]) as isize)
    }

    /// Privée : un message quelconque peut porter un pointeur, pas ceux d'ici.
    fn send(&self, message: u32, wparam: usize, lparam: isize) -> isize {
        // SAFETY: les trois messages envoyés plus haut ne portent que des nombres ; Windows refuse une fenêtre qui n'existe plus.
        unsafe { SendMessageW(self.0, message, wparam, lparam) }
    }
}
