//! Lire l'écran tel qu'on le voit, et demander à une fenêtre ce que Windows lui demande. Pour les essais seulement.

use crate::background::{colorref, handle};
use raw_window_handle::HasWindowHandle;
use windows_sys::Win32::Foundation::{COLORREF, HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    CLR_INVALID, ClientToScreen, CreateSolidBrush, GetDC, GetPixel, ReleaseDC, UpdateWindow,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetSystemMetrics, GetWindowRect, HTBOTTOM, HTCAPTION,
    HTCLIENT, HTLEFT, HTMAXBUTTON, HTRIGHT, HTTOP, HTTOPLEFT, RegisterClassW, SM_CXSCREEN, SM_CYSCREEN,
    SW_SHOWNOACTIVATE, SendMessageW, ShowWindow, UnregisterClassW, WM_NCHITTEST, WM_NCLBUTTONDOWN,
    WM_NCLBUTTONUP, WNDCLASSW, WS_EX_TOOLWINDOW, WS_POPUP,
};
use windows_sys::core::PCWSTR;
use windows_sys::w;

/// La couleur montrée à l'écran en un point de la fenêtre, en pixels depuis le coin de son contenu.
/// `None` si le point est hors de l'écran.
pub fn pixel(window: &impl HasWindowHandle, x: i32, y: i32) -> Option<[u8; 3]> {
    let window = handle(window)?;
    let mut point = POINT { x, y };
    // SAFETY: la fenêtre est vivante, et `point` est à nous pendant l'appel.
    if unsafe { ClientToScreen(window, &mut point) } == 0 {
        return None;
    }
    color_at(point)
}

/// La couleur de la toute première ligne de la fenêtre, son contour compris, à cette distance de son bord gauche.
/// `None` si le point est hors de l'écran.
pub fn rim(window: &impl HasWindowHandle, x: i32) -> Option<[u8; 3]> {
    let window = handle(window)?;
    let mut whole = RECT::default();
    // SAFETY: la fenêtre est vivante, et `whole` est à nous pendant l'appel.
    if unsafe { GetWindowRect(window, &mut whole) } == 0 {
        return None;
    }
    let x = whole.left.checked_add(x)?;
    color_at(POINT { x, y: whole.top })
}

/// Combien de lignes séparent le haut de la fenêtre du haut de son contenu.
pub fn above(window: &impl HasWindowHandle) -> Option<i32> {
    let window = handle(window)?;
    let (mut whole, mut content) = (RECT::default(), POINT::default());
    // SAFETY: la fenêtre est vivante, et `whole` est à nous pendant l'appel.
    let is_known = unsafe { GetWindowRect(window, &mut whole) } != 0;
    // SAFETY: même fenêtre, et `content` est à nous pendant l'appel.
    let is_known = is_known && unsafe { ClientToScreen(window, &mut content) } != 0;
    is_known.then(|| content.y.saturating_sub(whole.top))
}

/// La couleur d'un point de l'écran.
fn color_at(point: POINT) -> Option<[u8; 3]> {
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

const BACKDROP: PCWSTR = w!("kyfTopo.fond");

/// Une fenêtre unie, grande comme l'écran, à laisser derrière celle que l'on regarde : le contour d'une fenêtre est translucide.
pub struct Backdrop(HWND);

impl Backdrop {
    /// De cette couleur, sans prendre le clavier. Une à la fois, à garder sur le fil qui l'a faite. `None` si Windows refuse.
    pub fn new(rgb: [u8; 3]) -> Option<Self> {
        let class = WNDCLASSW {
            lpfnWndProc: Some(DefWindowProcW),
            lpszClassName: BACKDROP,
            // SAFETY: l'appel ne prend qu'une couleur. La brosse est à la classe, et part avec elle.
            hbrBackground: unsafe { CreateSolidBrush(colorref(rgb)) },
            ..WNDCLASSW::default()
        };
        // SAFETY: la structure vit pendant l'appel.
        if unsafe { RegisterClassW(&class) } == 0 {
            return None;
        }
        // SAFETY: l'appel ne prend qu'un numéro.
        let width = unsafe { GetSystemMetrics(SM_CXSCREEN) };
        // SAFETY: l'appel ne prend qu'un numéro.
        let height = unsafe { GetSystemMetrics(SM_CYSCREEN) };
        let none = std::ptr::null_mut;
        let (kind, style) = (WS_EX_TOOLWINDOW, WS_POPUP);
        // SAFETY: la classe existe ; les pointeurs nuls veulent dire « rien ».
        let window = unsafe {
            CreateWindowExW(
                kind,
                BACKDROP,
                BACKDROP,
                style,
                0,
                0,
                width,
                height,
                none(),
                none(),
                none(),
                none(),
            )
        };
        if window.is_null() {
            return None;
        }
        let own = Self(window);
        // SAFETY: la fenêtre est à nous.
        unsafe { ShowWindow(window, SW_SHOWNOACTIVATE) };
        // SAFETY: même fenêtre. Windows y pose la couleur avant de rendre la main.
        unsafe { UpdateWindow(window) };
        Some(own)
    }
}

impl Drop for Backdrop {
    fn drop(&mut self) {
        // SAFETY: elle est à ce fil ; Windows refuse si elle n'existe plus.
        unsafe { DestroyWindow(self.0) };
        // SAFETY: plus aucune fenêtre n'a cette classe ; la prochaine aura sa propre couleur.
        unsafe { UnregisterClassW(BACKDROP, std::ptr::null_mut()) };
    }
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
