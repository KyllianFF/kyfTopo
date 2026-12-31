//! Une barre de titre à nous, dans une fenêtre sans décorations.
//!
//! Windows demande à la fenêtre ce qui est sous la souris. Répondre « un bord », « la barre » ou « Agrandir » suffit : il redimensionne,
//! déplace, range contre un bord et propose ses dispositions lui-même, comme pour une barre à lui.
//!
//! L'écouteur ne rappelle jamais l'application. Elle pose ses zones avec [`TitleBar::set`], il les lit ; il note ce qui arrive à Agrandir,
//! elle le relève à l'image suivante, qu'il demande à Windows.

use crate::background::handle;
use crate::taskbar::{self, Edges};
use raw_window_handle::HasWindowHandle;
use std::cell::{Cell, RefCell};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{ClientToScreen, RDW_INTERNALPAINT, RedrawWindow};
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, TME_LEAVE, TME_NONCLIENT, TRACKMOUSEEVENT, TrackMouseEvent, VK_LBUTTON,
};
use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SUBCLASSPROC, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnableMenuItem, GWL_STYLE, GetSystemMenu, GetWindowLongPtrW, GetWindowRect, GetWindowThreadProcessId,
    HMENU, HTBOTTOM, HTBOTTOMLEFT, HTBOTTOMRIGHT, HTCAPTION, HTCLIENT, HTLEFT, HTMAXBUTTON, HTRIGHT, HTTOP,
    HTTOPLEFT, HTTOPRIGHT, IsZoomed, MF_BYCOMMAND, MF_ENABLED, MF_GRAYED, NCCALCSIZE_PARAMS, PostMessageW,
    RegisterWindowMessageW, SC_CLOSE, SC_MAXIMIZE, SC_MINIMIZE, SC_MOVE, SC_RESTORE, SC_SIZE,
    SPI_SETWORKAREA, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
    SetMenuDefaultItem, SetWindowPos, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu, WM_CANCELMODE,
    WM_CAPTURECHANGED, WM_LBUTTONUP, WM_MOUSEMOVE, WM_NCCALCSIZE, WM_NCDESTROY, WM_NCHITTEST,
    WM_NCLBUTTONDBLCLK, WM_NCLBUTTONDOWN, WM_NCLBUTTONUP, WM_NCMOUSELEAVE, WM_NCMOUSEMOVE,
    WM_NCRBUTTONDBLCLK, WM_NCRBUTTONDOWN, WM_NCRBUTTONUP, WM_SETTINGCHANGE, WM_SYSCOMMAND, WS_MAXIMIZEBOX,
    WS_MINIMIZEBOX, WS_THICKFRAME,
};
use windows_sys::w;

/// Un rectangle, en pixels de l'écran. `right` et `bottom` sont juste après lui.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Area {
    /// Son bord gauche.
    pub left: i32,
    /// Son haut.
    pub top: i32,
    /// Juste après son bord droit.
    pub right: i32,
    /// Juste sous lui.
    pub bottom: i32,
}

impl Area {
    fn has(self, (x, y): (i32, i32)) -> bool {
        (self.left..self.right).contains(&x) && (self.top..self.bottom).contains(&y)
    }
}

/// Ce qui répond à Windows dans la fenêtre, en pixels depuis le coin de son contenu.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Zones {
    /// Où la fenêtre se prend pour la déplacer : la barre, sans ses boutons ni ses onglets.
    pub drag: Vec<Area>,
    /// Le bouton Agrandir. Windows y propose ses dispositions.
    pub maximize: Option<Area>,
    /// L'épaisseur des bords qui redimensionnent. Ils passent avant le reste, sauf si la fenêtre est agrandie.
    pub edge: i32,
}

/// Où en est la souris sur Agrandir. L'application ne la voit pas : pour Windows, ce bouton n'est pas dans le contenu.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Hover {
    /// Ailleurs.
    #[default]
    Away,
    /// Dessus.
    Over,
    /// Dessus, le bouton gauche enfoncé.
    Pressed,
}

/// L'écouteur posé sur une fenêtre. Le laisser tomber le retire : à faire avant qu'AccessKit retire le sien, donc dans `on_exit`.
pub struct TitleBar {
    state: Rc<State>,
}

impl TitleBar {
    /// Écoute cette fenêtre. À appeler depuis son fil, une fois AccessKit posé. `None` si Windows refuse, ou si elle est déjà écoutée.
    pub fn install(window: &impl HasWindowHandle) -> Option<Self> {
        Self::on(handle(window)?)
    }

    fn on(window: HWND) -> Option<Self> {
        // SAFETY: l'appel ne fait que lire, et rend 0 si la fenêtre n'existe pas ; le pointeur nul veut dire « sans le programme ».
        let owner = unsafe { GetWindowThreadProcessId(window, std::ptr::null_mut()) };
        // SAFETY: l'appel ne prend rien et ne fait que lire.
        if owner != unsafe { GetCurrentThreadId() } {
            return None;
        }
        // Le même écouteur posé deux fois remplacerait le premier, qui n'entendrait plus rien.
        if LISTENED.with_borrow(|known| known.contains(&window)) {
            return None;
        }
        // SAFETY: le texte est constant et se finit par un zéro.
        let menu = unsafe { RegisterWindowMessageW(w!("kyfTopo.TitleBar.Menu")) };
        // SAFETY: même chose.
        let frame = unsafe { RegisterWindowMessageW(w!("kyfTopo.TitleBar.Frame")) };
        let state = Rc::new(State {
            window,
            menu,
            frame,
            bars: Cell::new(taskbar::hidden),
            part: Cell::new(std::ptr::null()),
            is_heard: Cell::new(true),
            zones: RefCell::default(),
            hover: Cell::default(),
            is_clicked: Cell::default(),
            menu_at: Cell::default(),
        });
        // Windows garde sa part jusqu'à `State::leave`.
        let part = Rc::into_raw(Rc::clone(&state));
        state.part.set(part);
        // SAFETY: la fenêtre est à ce fil, et `part` reste valable tant que l'écouteur est posé.
        if unsafe { SetWindowSubclass(window, LISTEN, ID, part as usize) } == 0 {
            // SAFETY: Windows a refusé : la part est encore à nous, et n'est rendue qu'ici.
            drop(unsafe { Rc::from_raw(part) });
            return None;
        }
        LISTENED.with_borrow_mut(|known| known.push(window));
        Some(Self { state })
    }

    /// Ce qui répond à Windows, jusqu'au prochain appel. À poser à chaque image où la barre change.
    pub fn set(&self, zones: Zones) {
        if zones.maximize.is_none() {
            // Ni survol, ni clic d'un bouton qui n'est plus là.
            self.state.hover.set(Hover::Away);
            self.state.is_clicked.set(false);
        }
        self.state.zones.replace(zones);
    }

    /// Où en est la souris sur Agrandir.
    pub fn maximize(&self) -> Hover {
        self.state.forgets_lost_press();
        self.state.hover.get()
    }

    /// Vrai une seule fois après un clic sur Agrandir. L'application agrandit ou rétablit la fenêtre elle-même.
    pub fn take_maximize_click(&self) -> bool {
        self.state.is_clicked.take()
    }

    /// Ouvre le menu de la fenêtre (Restaurer, Déplacer, Fermer…) en ce point de son contenu. Il vient après l'image en cours : tant
    /// qu'il est ouvert, la fenêtre continue de se dessiner. Rend faux si Windows refuse.
    pub fn show_menu(&self, (x, y): (i32, i32)) -> bool {
        if !self.state.is_heard.get() {
            return false;
        }
        let mut at = POINT { x, y };
        // SAFETY: la fenêtre est vivante, sauf si AccessKit est parti le premier : Windows refuse alors l'appel. `at` est à nous pendant
        // l'appel.
        if unsafe { ClientToScreen(self.state.window, &mut at) } == 0 {
            return false;
        }
        self.state.asks_menu((at.x, at.y))
    }
}

impl Drop for TitleBar {
    fn drop(&mut self) {
        self.state.leave();
    }
}

/// Ce que l'écouteur et l'application partagent. Sur un seul fil : celui de la fenêtre.
struct State {
    window: HWND,
    /// Le message qui ouvre le menu, ou 0.
    menu: u32,
    /// Le message qui fait recompter la place du contenu, ou 0.
    frame: u32,
    /// Où les barres des tâches se cachent sur un écran. Les essais mettent les leurs.
    bars: Cell<fn(Area) -> Edges>,
    /// La part de Windows, telle que `Rc::into_raw` l'a donnée. Elle ne se rend que par ce pointeur : une adresse prise sur `&self` ne vaut
    /// que pour l'état, pas pour le compte rangé à côté.
    part: Cell<*const State>,
    /// Faux une fois l'écouteur retiré, ou la fenêtre détruite. Reste vrai si AccessKit part le premier : la fenêtre peut alors être
    /// détruite sans que l'écouteur l'entende.
    is_heard: Cell<bool>,
    zones: RefCell<Zones>,
    hover: Cell<Hover>,
    is_clicked: Cell<bool>,
    /// Où ouvrir le menu demandé, à l'écran.
    menu_at: Cell<Option<(i32, i32)>>,
}

/// Notre numéro parmi les écouteurs d'une fenêtre.
const ID: usize = 1;
/// Windows reconnaît l'écouteur à son adresse : la même partout, donc prise une seule fois.
static LISTEN: SUBCLASSPROC = Some(listen);

thread_local! {
    /// Les fenêtres écoutées sur ce fil. Windows sait le dire (`GetWindowSubclass`), mais pas dans la version de `comctl32` qu'il donne à
    /// un programme sans manifeste : nommer cette fonction empêcherait le nôtre de démarrer.
    static LISTENED: RefCell<Vec<HWND>> = const { RefCell::new(Vec::new()) };
}

/// Reçoit chaque message de la fenêtre avant elle.
unsafe extern "system" fn listen(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    part: usize,
) -> LRESULT {
    let part = part as *const State;
    // SAFETY: la part donnée à `SetWindowSubclass`, que seul `State::leave` rend, une fois l'écouteur retiré.
    unsafe { Rc::increment_strong_count(part) };
    // SAFETY: la part ajoutée juste au-dessus. Elle garde l'état en vie si l'écouteur se retire pendant ce message.
    let state = unsafe { Rc::from_raw(part) };
    if message == WM_NCDESTROY {
        state.leave();
    }
    // Une panique ne doit pas remonter dans Windows : le message passe alors à la suite, comme si l'on n'avait rien entendu.
    let heard = catch_unwind(AssertUnwindSafe(|| state.hears(message, wparam, lparam)));
    if let Ok(Some(answer)) = heard {
        return answer;
    }
    // SAFETY: le message tel que Windows vient de nous le donner, sur le fil de sa fenêtre.
    let answer = unsafe { DefSubclassProc(window, message, wparam, lparam) };
    if message == WM_NCCALCSIZE && wparam != 0 {
        // SAFETY: avec un `wparam` non nul, Windows donne cette structure, à nous pendant le message. La fenêtre vient d'y répondre et ne
        // s'en sert plus.
        let sizes = unsafe { &mut *(lparam as *mut NCCALCSIZE_PARAMS) };
        // Une panique laisse la place telle que la fenêtre l'a donnée.
        let spared = catch_unwind(AssertUnwindSafe(|| state.spares(Area::of(sizes.rgrc[0]))));
        if let Ok(Some(content)) = spared {
            sizes.rgrc[0] = content.rect();
        }
    }
    answer
}

impl State {
    /// La réponse à ce message, ou rien s'il va à la suite.
    fn hears(&self, message: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
        if !self.is_heard.get() {
            return None;
        }
        let (is_on_maximize, is_on_bar) = (wparam == HTMAXBUTTON as usize, wparam == HTCAPTION as usize);
        match message {
            WM_NCHITTEST => return self.hits(point(lparam)).map(|place| place as LRESULT),
            WM_NCMOUSEMOVE if is_on_maximize => {
                self.forgets_lost_press();
                if self.hover.get() == Hover::Away {
                    self.wait_leave();
                    self.moves(Hover::Over);
                }
            }
            // Windows ne reçoit pas l'appui : il dessinerait son propre bouton. Le second d'un double clic compte comme un autre.
            WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK if is_on_maximize => {
                self.wait_leave();
                self.moves(Hover::Pressed);
                return Some(0);
            }
            WM_NCLBUTTONUP if is_on_maximize => {
                if self.hover.get() == Hover::Pressed {
                    self.is_clicked.set(true);
                    self.moves(Hover::Over);
                }
                return Some(0);
            }
            // La souris est ailleurs : un appui commencé sur Agrandir ne compte plus.
            WM_NCMOUSEMOVE | WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK | WM_NCLBUTTONUP | WM_NCMOUSELEAVE
            | WM_MOUSEMOVE | WM_LBUTTONUP | WM_CAPTURECHANGED | WM_CANCELMODE => self.moves(Hover::Away),
            // Windows n'ouvre pas de lui-même le menu d'une barre qui n'est pas la sienne. Il ne reçoit pas l'appui non plus : aucune
            // version ne doit pouvoir garder le relâchement pour elle.
            WM_NCRBUTTONDOWN | WM_NCRBUTTONDBLCLK if is_on_bar || is_on_maximize => return Some(0),
            WM_NCRBUTTONUP if is_on_bar || is_on_maximize => {
                if is_on_bar {
                    self.asks_menu(point(lparam));
                }
                return Some(0);
            }
            // La barre des tâches vient de se cacher, ou de revenir. Après ce message : le bureau, qui l'envoie, doit pouvoir répondre.
            WM_SETTINGCHANGE
                if wparam == SPI_SETWORKAREA as usize && self.is_maximized() && self.frame != 0 =>
            {
                // SAFETY: la fenêtre reçoit ce message, donc elle vit ; celui-ci ne porte aucun pointeur.
                unsafe { PostMessageW(self.window, self.frame, 0, 0) };
            }
            message if message == self.frame && message != 0 => {
                self.recounts();
                return Some(0);
            }
            message if message == self.menu => {
                let at = self.menu_at.take()?;
                self.opens_menu(at);
                return Some(0);
            }
            #[cfg(test)]
            tests::PANICS => tests::panics(),
            _ => {}
        }
        None
    }

    fn moves(&self, hover: Hover) {
        if self.hover.replace(hover) != hover {
            // SAFETY: la fenêtre est vivante, sauf si AccessKit est parti le premier : Windows refuse alors l'appel. Les pointeurs nuls
            // veulent dire « toute la fenêtre ».
            unsafe {
                RedrawWindow(
                    self.window,
                    std::ptr::null(),
                    std::ptr::null_mut(),
                    RDW_INTERNALPAINT,
                )
            };
        }
    }

    /// Demande le menu en ce point de l'écran. Rend faux si Windows refuse.
    fn asks_menu(&self, at: (i32, i32)) -> bool {
        if self.menu == 0 {
            return false;
        }
        self.menu_at.set(Some(at));
        // SAFETY: la fenêtre est vivante, sauf si AccessKit est parti le premier : Windows refuse alors l'appel. Le message ne porte aucun
        // pointeur.
        let is_sent = unsafe { PostMessageW(self.window, self.menu, 0, 0) } != 0;
        if !is_sent {
            // Sans ce message, le menu ne doit pas s'ouvrir plus tard, sur un autre.
            self.menu_at.set(None);
        }
        is_sent
    }

    /// La place du contenu d'une fenêtre agrandie, si une barre des tâches se cache sur un de ses bords.
    fn spares(&self, content: Area) -> Option<Area> {
        if !self.is_heard.get() || !self.is_maximized() {
            return None;
        }
        let screen = taskbar::screen_of(content)?;
        let kept = taskbar::spare(content, screen, self.bars.get()(screen));
        (kept != content).then_some(kept)
    }

    /// Fait redemander à la fenêtre la place de son contenu, sans la bouger.
    fn recounts(&self) {
        let flags = SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
        // SAFETY: la fenêtre est vivante, sauf si AccessKit est parti le premier : Windows refuse alors l'appel. Le pointeur nul ne sert pas,
        // l'ordre des fenêtres ne change pas.
        unsafe { SetWindowPos(self.window, std::ptr::null_mut(), 0, 0, 0, 0, flags) };
    }

    /// Un appui dont le relâchement est allé ailleurs, dans un menu ou une autre fenêtre, ne compte plus.
    fn forgets_lost_press(&self) {
        // `GetKeyState` suit les messages que ce fil a lus. `GetAsyncKeyState` les devance : le bouton y serait déjà relâché alors que
        // `WM_NCLBUTTONUP` attend encore, et le clic se perdrait.
        // SAFETY: l'appel ne prend qu'un numéro de touche et ne fait que lire.
        let is_down = unsafe { GetKeyState(VK_LBUTTON.into()) } < 0;
        if self.hover.get() == Hover::Pressed && !is_down {
            self.moves(Hover::Over);
        }
    }

    /// Windows dira quand la souris quittera la barre pour une autre fenêtre.
    fn wait_leave(&self) {
        let mut asked = TRACKMOUSEEVENT {
            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
            dwFlags: TME_LEAVE | TME_NONCLIENT,
            hwndTrack: self.window,
            dwHoverTime: 0,
        };
        // SAFETY: la fenêtre est vivante, et `asked` est à nous pendant l'appel, avec sa taille.
        unsafe { TrackMouseEvent(&mut asked) };
    }

    /// Ce qui est à ce point de l'écran. Rien si la fenêtre n'y est pas.
    fn hits(&self, at: (i32, i32)) -> Option<u32> {
        let (window, mut whole, mut corner) = (self.window, RECT::default(), POINT::default());
        // SAFETY: la fenêtre est vivante, et `whole` est à nous pendant l'appel.
        if unsafe { GetWindowRect(window, &mut whole) } == 0 {
            return None;
        }
        // SAFETY: même fenêtre, et `corner` est à nous pendant l'appel.
        if unsafe { ClientToScreen(window, &mut corner) } == 0 {
            return None;
        }
        let whole = Area::of(whole);
        let can_resize = self.has_style(WS_THICKFRAME) && !self.is_maximized();
        let zones = self.zones.try_borrow().ok()?;
        whole
            .has(at)
            .then(|| zones.place(whole, (corner.x, corner.y), can_resize, at))
    }

    fn is_maximized(&self) -> bool {
        // SAFETY: la fenêtre est vivante ; l'appel ne fait que lire.
        unsafe { IsZoomed(self.window) != 0 }
    }

    fn has_style(&self, style: u32) -> bool {
        // SAFETY: la fenêtre est vivante ; l'appel ne fait que lire.
        let own = unsafe { GetWindowLongPtrW(self.window, GWL_STYLE) };
        own as u32 & style == style
    }

    /// Ouvre le menu, et envoie à la fenêtre ce qui y est choisi. Windows continue de lui donner ses messages pendant ce temps.
    fn opens_menu(&self, (x, y): (i32, i32)) {
        let Some(menu) = self.menu_ready() else {
            return;
        };
        let flags = TPM_RETURNCMD | TPM_RIGHTBUTTON;
        // SAFETY: le menu et la fenêtre sont vivants, sur leur fil ; le pointeur nul veut dire « sans zone à éviter ».
        let chosen = unsafe { TrackPopupMenu(menu, flags, x, y, 0, self.window, std::ptr::null()) };
        // La fenêtre a pu se fermer pendant qu'il était ouvert.
        if chosen != 0 && self.is_heard.get() {
            // SAFETY: la fenêtre est vivante, sauf si AccessKit est parti le premier : Windows refuse alors l'appel. Le message ne porte
            // aucun pointeur.
            unsafe { PostMessageW(self.window, WM_SYSCOMMAND, chosen as usize, 0) };
        }
    }

    /// Le menu de la fenêtre, avec ce qui se peut maintenant.
    fn menu_ready(&self) -> Option<HMENU> {
        // SAFETY: la fenêtre est vivante ; 0 demande son menu tel qu'il est. Il reste à elle.
        let menu = unsafe { GetSystemMenu(self.window, 0) };
        if menu.is_null() {
            return None;
        }
        let (is_whole, can_resize) = (self.is_maximized(), self.has_style(WS_THICKFRAME));
        for (line, is_on) in [
            (SC_RESTORE, is_whole),
            (SC_MOVE, !is_whole),
            (SC_SIZE, !is_whole && can_resize),
            (SC_MINIMIZE, self.has_style(WS_MINIMIZEBOX)),
            (SC_MAXIMIZE, !is_whole && self.has_style(WS_MAXIMIZEBOX)),
        ] {
            let state = if is_on { MF_ENABLED } else { MF_GRAYED };
            // SAFETY: le menu est vivant ; une ligne absente est sans effet.
            unsafe { EnableMenuItem(menu, line, MF_BYCOMMAND | state) };
        }
        // SAFETY: même menu ; une ligne absente est sans effet.
        unsafe { SetMenuDefaultItem(menu, SC_CLOSE, 0) };
        Some(menu)
    }

    /// Retire l'écouteur, une seule fois.
    fn leave(&self) {
        if !self.is_heard.replace(false) {
            return;
        }
        // Rien à retirer si le fil se termine déjà.
        let _ = LISTENED.try_with(|known| known.borrow_mut().retain(|window| *window != self.window));
        // SAFETY: la fenêtre est vivante, ou reçoit son dernier message, et l'écouteur posé par `on` y est encore ; sinon Windows refuse.
        if unsafe { RemoveWindowSubclass(self.window, LISTEN, ID) } != 0 {
            // SAFETY: `part` vient de `Rc::into_raw`, dans `on`. Windows ne s'en sert plus, et `is_heard` ne laisse passer ici qu'une fois.
            // L'appelant en tient une autre.
            unsafe { Rc::decrement_strong_count(self.part.get()) };
        }
    }
}

impl Zones {
    /// Ce qui est à ce point de l'écran. `whole` : la fenêtre à l'écran ; `corner` : le coin de son contenu, un pixel plus bas quand Windows
    /// lui laisse son ombre.
    fn place(&self, whole: Area, corner: (i32, i32), can_resize: bool, at: (i32, i32)) -> u32 {
        if can_resize && let Some(edge) = self.edge_at(whole, at) {
            return edge;
        }
        let mut inside = (at.0.saturating_sub(corner.0), at.1.saturating_sub(corner.1));
        if !can_resize {
            // Une barre des tâches cachée en haut ou à gauche a pris deux pixels : la nôtre répond encore dans ce bord.
            inside = (inside.0.max(0), inside.1.max(0));
        }
        if self.maximize.is_some_and(|button| button.has(inside)) {
            HTMAXBUTTON
        } else if self.drag.iter().any(|zone| zone.has(inside)) {
            HTCAPTION
        } else {
            HTCLIENT
        }
    }

    /// Le bord ou le coin. Un coin se prend aussi un peu plus loin le long de ses deux bords.
    fn edge_at(&self, whole: Area, (x, y): (i32, i32)) -> Option<u32> {
        let from = [
            x.saturating_sub(whole.left),
            y.saturating_sub(whole.top),
            whole.right.saturating_sub(1).saturating_sub(x),
            whole.bottom.saturating_sub(1).saturating_sub(y),
        ];
        let near = from.map(|far| far < self.edge);
        if !near.contains(&true) {
            return None;
        }
        let corner = self.edge.saturating_mul(2);
        let [left, top, right, bottom] = from.map(|far| far < corner);
        Some(match (left, top, right, bottom) {
            (true, true, ..) => HTTOPLEFT,
            (_, true, true, _) => HTTOPRIGHT,
            (true, _, _, true) => HTBOTTOMLEFT,
            (_, _, true, true) => HTBOTTOMRIGHT,
            _ if near[0] => HTLEFT,
            _ if near[1] => HTTOP,
            _ if near[2] => HTRIGHT,
            _ => HTBOTTOM,
        })
    }
}

/// Un point de l'écran dans un message : deux nombres de 16 bits, négatifs sur un écran à gauche ou au-dessus du premier.
fn point(lparam: LPARAM) -> (i32, i32) {
    let [x0, x1, y0, y1, ..] = lparam.to_le_bytes();
    (
        i16::from_le_bytes([x0, x1]).into(),
        i16::from_le_bytes([y0, y1]).into(),
    )
}

#[cfg(test)]
mod tests;
