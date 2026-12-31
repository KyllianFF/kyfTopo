//! Une fenêtre jamais montrée, et des messages envoyés : ni souris, ni rien à l'écran. La vraie fenêtre est dans `bureau`.

use super::*;
use raw_window_handle::{HandleError, RawWindowHandle, Win32WindowHandle, WindowHandle};
use std::num::NonZeroIsize;
use std::rc::Weak;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::SetKeyboardState;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallWindowProcW, CreateWindowExW, DefWindowProcW, DestroyWindow, GWLP_WNDPROC, GetClientRect,
    GetMenuState, IsWindow, IsWindowVisible, MSG, PM_NOREMOVE, PM_REMOVE, PeekMessageW, RegisterClassW,
    SendMessageW, SetWindowLongPtrW, WM_APP, WM_LBUTTONDOWN, WNDCLASSW, WNDPROC, WS_MAXIMIZE,
    WS_OVERLAPPEDWINDOW,
};

/// Ce message fait paniquer l'écouteur.
pub(super) const PANICS: u32 = WM_APP + 7;
/// Ce que répond la fenêtre elle-même : aucune place de Windows.
const BELOW: isize = 77;
const CLASS: *const u16 = w!("kyfTopo.essai");

pub(super) fn panics() {
    panic!("une panique voulue, dans l'écouteur");
}

thread_local! {
    /// Ce que la fenêtre a reçu.
    static HEARD: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) };
    /// Ce qu'a reçu l'autre écouteur, et ce qu'il y avait avant lui.
    static OTHER: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) };
    static BEFORE: Cell<WNDPROC> = const { Cell::new(None) };
}

/// La fenêtre, comme winit la fait sans décorations : tout est contenu, sauf une ligne en haut ; agrandie, elle prend tout l'écran. Rien de la souris ne va à Windows : il
/// attendrait la vraie.
unsafe extern "system" fn base(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    HEARD.with_borrow_mut(|heard| heard.push(message));
    match message {
        WM_NCCALCSIZE if wparam != 0 => {
            // SAFETY: avec un `wparam` non nul, Windows donne cette structure, à nous pendant le message.
            let sizes = unsafe { &mut *(lparam as *mut NCCALCSIZE_PARAMS) };
            // SAFETY: la fenêtre reçoit ce message ; l'appel ne fait que lire.
            if unsafe { IsZoomed(window) } == 0 {
                sizes.rgrc[0].top += 1;
                sizes.rgrc[0].bottom += 1;
            } else if let Some(screen) = taskbar::screen_of(Area::of(sizes.rgrc[0])) {
                sizes.rgrc[0] = screen.rect();
            }
            0
        }
        WM_NCHITTEST => BELOW,
        WM_NCMOUSEMOVE..=WM_NCLBUTTONDBLCLK | WM_MOUSEMOVE..=WM_LBUTTONUP | WM_NCMOUSELEAVE => 0,
        // SAFETY: le message tel que Windows vient de le donner.
        _ => unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
}

/// Un écouteur posé comme celui d'AccessKit : à la place de la fenêtre, qu'il rappelle.
unsafe extern "system" fn other(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    OTHER.with_borrow_mut(|heard| heard.push(message));
    // SAFETY: ce qui était là avant lui, encore valable.
    unsafe { CallWindowProcW(BEFORE.get(), window, message, wparam, lparam) }
}

struct Hidden(HWND);

impl HasWindowHandle for Hidden {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let own = NonZeroIsize::new(self.0 as isize).ok_or(HandleError::Unavailable)?;
        let raw = RawWindowHandle::Win32(Win32WindowHandle::new(own));
        // SAFETY: la fenêtre vit autant que `self`, ou `install` la refuse.
        Ok(unsafe { WindowHandle::borrow_raw(raw) })
    }
}

impl Drop for Hidden {
    fn drop(&mut self) {
        self.destroy();
    }
}

impl Hidden {
    /// 800 sur 600, à cette place de l'écran.
    fn new(x: i32, y: i32) -> Self {
        let class = WNDCLASSW {
            lpfnWndProc: Some(base),
            lpszClassName: CLASS,
            ..WNDCLASSW::default()
        };
        // Déjà connue si un autre essai l'a créée : Windows refuse, et l'on s'en sert.
        // SAFETY: la structure et le nom de la classe vivent pendant l'appel.
        unsafe { RegisterClassW(&class) };
        let null = std::ptr::null_mut;
        // SAFETY: la classe existe ; sans `WS_VISIBLE`, la fenêtre ne se montre pas.
        let window = unsafe {
            CreateWindowExW(
                0,
                CLASS,
                CLASS,
                WS_OVERLAPPEDWINDOW,
                x,
                y,
                800,
                600,
                null(),
                null(),
                null(),
                null(),
            )
        };
        assert!(!window.is_null());
        let own = Self(window);
        own.recounts();
        own
    }

    /// Lui fait recompter la place de son contenu, sans se montrer.
    fn recounts(&self) {
        let flags = SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
        // SAFETY: la fenêtre est à nous ; le pointeur nul ne sert pas.
        let is_done = unsafe { SetWindowPos(self.0, std::ptr::null_mut(), 0, 0, 0, 0, flags) };
        assert_ne!(is_done, 0);
        // SAFETY: même fenêtre ; l'appel ne fait que lire.
        assert_eq!(unsafe { IsWindowVisible(self.0) }, 0);
    }

    /// Son contenu, à l'écran.
    fn content(&self) -> Area {
        let (mut corner, mut size) = (POINT::default(), RECT::default());
        // SAFETY: la fenêtre est à nous, et `corner` aussi pendant l'appel.
        assert_ne!(unsafe { ClientToScreen(self.0, &mut corner) }, 0);
        // SAFETY: même fenêtre, et `size` est à nous pendant l'appel.
        assert_ne!(unsafe { GetClientRect(self.0, &mut size) }, 0);
        area(corner.x, corner.y, corner.x + size.right, corner.y + size.bottom)
    }

    /// Le message de ce numéro qui attend dans la file, retiré.
    fn waiting(&self, message: u32) -> Option<MSG> {
        let mut found = MSG::default();
        // SAFETY: la fenêtre est à ce fil, et `found` est à nous pendant l'appel.
        let is_found = unsafe { PeekMessageW(&mut found, self.0, message, message, PM_REMOVE) } != 0;
        is_found.then_some(found)
    }

    fn destroy(&self) {
        // SAFETY: l'appel ne fait que lire, même si la fenêtre n'existe plus.
        if unsafe { IsWindow(self.0) } != 0 {
            // SAFETY: elle est à ce fil.
            unsafe { DestroyWindow(self.0) };
        }
    }

    fn send(&self, message: u32, wparam: usize, lparam: isize) -> isize {
        // SAFETY: la fenêtre est à ce fil ; aucun des messages envoyés ici ne porte de pointeur.
        unsafe { SendMessageW(self.0, message, wparam, lparam) }
    }

    /// Ce que répond la fenêtre pour ce point de l'écran.
    fn hit(&self, x: i32, y: i32) -> isize {
        self.send(WM_NCHITTEST, 0, packed(x, y))
    }

    /// Comme Windows : le bouton change en même temps que le message arrive.
    fn mouse(&self, message: u32, place: u32) -> isize {
        match message {
            WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK => holds(true),
            WM_NCLBUTTONUP | WM_LBUTTONUP => holds(false),
            _ => {}
        }
        self.send(message, place as usize, 0)
    }

    /// Lui donne ce style, ou le lui retire. Ne montre rien.
    fn styles(&self, style: u32, is_on: bool) {
        // SAFETY: la fenêtre est à nous ; l'appel ne fait que lire.
        let now = unsafe { GetWindowLongPtrW(self.0, GWL_STYLE) } as u32;
        let next = if is_on { now | style } else { now & !style };
        // SAFETY: même fenêtre ; seul son style change.
        unsafe { SetWindowLongPtrW(self.0, GWL_STYLE, next as isize) };
    }

    /// Ce qui reçoit ses messages en premier.
    fn first(&self) -> isize {
        // SAFETY: la fenêtre est à nous ; l'appel ne fait que lire.
        unsafe { GetWindowLongPtrW(self.0, GWLP_WNDPROC) }
    }

    fn add_other(&self) {
        // SAFETY: la fenêtre est à nous, et `other` rappelle ce qu'il remplace.
        let before = unsafe { SetWindowLongPtrW(self.0, GWLP_WNDPROC, other as *const () as isize) };
        // SAFETY: Windows vient de rendre l'adresse d'une fonction de ce type.
        BEFORE.set(unsafe { std::mem::transmute::<isize, WNDPROC>(before) });
    }

    fn remove_other(&self) {
        let before = BEFORE.take().map_or(0, |before| before as *const () as isize);
        // SAFETY: la fenêtre est à nous ; ce qu'il y avait avant l'autre écouteur y revient.
        unsafe { SetWindowLongPtrW(self.0, GWLP_WNDPROC, before) };
    }
}

/// Le bouton gauche, pour ce fil seulement : la souris du poste ne bouge pas, et les autres programmes n'en savent rien.
fn holds(is_down: bool) {
    let mut keys = [0_u8; 256];
    keys[usize::from(VK_LBUTTON)] = if is_down { 0x80 } else { 0 };
    // SAFETY: l'appel lit 256 octets, à nous pendant ce temps.
    assert_ne!(unsafe { SetKeyboardState(keys.as_ptr()) }, 0);
}

fn packed(x: i32, y: i32) -> isize {
    let ([x0, x1, ..], [y0, y1, ..]) = (x.to_le_bytes(), y.to_le_bytes());
    // Windows laisse n'importe quoi au-dessus des deux nombres.
    isize::from_le_bytes([x0, x1, y0, y1, 0xff, 0xff, 0xff, 0xff])
}

fn area(left: i32, top: i32, right: i32, bottom: i32) -> Area {
    Area {
        left,
        top,
        right,
        bottom,
    }
}

/// Une barre de 40, des onglets de 100 à 400, puis Réduire, Agrandir et Fermer.
fn zones() -> Zones {
    Zones {
        drag: vec![area(0, 0, 100, 40), area(400, 0, 650, 40)],
        maximize: Some(area(700, 0, 750, 40)),
        edge: 6,
    }
}

/// À droite de l'origine, puis sur un écran à gauche et au-dessus du premier.
const PLACES: [(i32, i32); 2] = [(60, 80), (-1900, -700)];

#[test]
fn chaque_zone_repond() {
    for (x, y) in PLACES {
        let window = Hidden::new(x, y);
        let bar = TitleBar::install(&window).unwrap();
        bar.set(zones());
        // Le contenu commence une ligne sous le haut de la fenêtre.
        for (at, wanted) in [
            ((50, 20), HTCAPTION),
            ((99, 40), HTCAPTION),
            ((100, 20), HTCLIENT),
            ((250, 20), HTCLIENT),
            ((500, 20), HTCAPTION),
            ((500, 41), HTCLIENT),
            ((700, 20), HTMAXBUTTON),
            ((749, 40), HTMAXBUTTON),
            ((750, 20), HTCLIENT),
            ((670, 20), HTCLIENT),
            ((400, 300), HTCLIENT),
            // Les bords, avant les onglets et les boutons.
            ((250, 0), HTTOP),
            ((250, 5), HTTOP),
            ((250, 6), HTCLIENT),
            ((720, 3), HTTOP),
            ((0, 300), HTLEFT),
            ((5, 300), HTLEFT),
            ((6, 300), HTCLIENT),
            ((799, 300), HTRIGHT),
            ((794, 300), HTRIGHT),
            ((793, 300), HTCLIENT),
            ((400, 599), HTBOTTOM),
            ((400, 593), HTCLIENT),
            // Les coins, un peu plus loin le long de leurs bords.
            ((0, 0), HTTOPLEFT),
            ((11, 2), HTTOPLEFT),
            ((12, 2), HTTOP),
            ((2, 11), HTTOPLEFT),
            ((799, 0), HTTOPRIGHT),
            ((788, 2), HTTOPRIGHT),
            ((0, 599), HTBOTTOMLEFT),
            ((799, 599), HTBOTTOMRIGHT),
            ((10, 10), HTCAPTION),
        ] {
            assert_eq!(window.hit(x + at.0, y + at.1), wanted as isize, "{x} {y} {at:?}");
        }
        // Hors de la fenêtre, Windows garde sa réponse.
        for at in [(-1, 20), (800, 20), (50, -1), (50, 600)] {
            assert_eq!(window.hit(x + at.0, y + at.1), BELOW, "{x} {y} {at:?}");
        }
    }
}

#[test]
fn agrandie_ou_de_taille_fixe_elle_n_a_pas_de_bord() {
    for (x, y) in PLACES {
        let window = Hidden::new(x, y);
        let bar = TitleBar::install(&window).unwrap();
        bar.set(zones());
        for (style, is_on) in [(WS_MAXIMIZE, true), (WS_THICKFRAME, false)] {
            assert_eq!(window.hit(x + 50, y + 2), HTTOP as isize);
            window.styles(style, is_on);
            for (at, wanted) in [
                ((0, 1), HTCAPTION),
                ((50, 2), HTCAPTION),
                ((720, 2), HTMAXBUTTON),
                ((799, 1), HTCLIENT),
                ((0, 300), HTCLIENT),
                ((799, 599), HTCLIENT),
            ] {
                assert_eq!(
                    window.hit(x + at.0, y + at.1),
                    wanted as isize,
                    "{style:x} {at:?}"
                );
            }
            window.styles(style, !is_on);
        }
    }
}

#[test]
fn un_clic_sur_agrandir_se_dit_une_fois() {
    let window = Hidden::new(60, 80);
    let bar = TitleBar::install(&window).unwrap();
    bar.set(zones());
    HEARD.take();
    assert_eq!(bar.maximize(), Hover::Away);
    window.mouse(WM_NCMOUSEMOVE, HTMAXBUTTON);
    assert_eq!(bar.maximize(), Hover::Over);
    assert_eq!(window.mouse(WM_NCLBUTTONDOWN, HTMAXBUTTON), 0);
    assert_eq!(bar.maximize(), Hover::Pressed);
    // Bouger dessus garde l'appui.
    window.mouse(WM_NCMOUSEMOVE, HTMAXBUTTON);
    assert_eq!(bar.maximize(), Hover::Pressed);
    assert!(!bar.take_maximize_click());
    assert_eq!(window.mouse(WM_NCLBUTTONUP, HTMAXBUTTON), 0);
    assert_eq!(bar.maximize(), Hover::Over);
    assert!(bar.take_maximize_click());
    assert!(!bar.take_maximize_click());
    // Le second appui d'un double clic compte aussi.
    window.mouse(WM_NCLBUTTONDBLCLK, HTMAXBUTTON);
    window.mouse(WM_NCLBUTTONUP, HTMAXBUTTON);
    assert!(bar.take_maximize_click());
    // Windows n'a vu ni les appuis ni les relâchements : il dessinerait son propre bouton.
    let heard = HEARD.take();
    let is_press = |message: &u32| (WM_NCLBUTTONDOWN..=WM_NCLBUTTONDBLCLK).contains(message);
    assert!(!heard.iter().any(is_press), "{heard:?}");
    window.mouse(WM_NCMOUSELEAVE, 0);
    assert_eq!(bar.maximize(), Hover::Away);
    // Le bouton disparaît sous la souris.
    window.mouse(WM_NCMOUSEMOVE, HTMAXBUTTON);
    bar.set(Zones::default());
    assert_eq!(bar.maximize(), Hover::Away);
}

#[test]
fn un_appui_sorti_d_agrandir_ne_fait_rien() {
    let window = Hidden::new(60, 80);
    let bar = TitleBar::install(&window).unwrap();
    bar.set(zones());
    for (message, place) in [
        (WM_NCLBUTTONUP, HTCAPTION),
        (WM_NCMOUSEMOVE, HTCAPTION),
        (WM_NCLBUTTONUP, HTTOP),
        (WM_NCMOUSELEAVE, 0),
        (WM_MOUSEMOVE, 0),
        (WM_LBUTTONUP, 0),
        (WM_CAPTURECHANGED, 0),
        (WM_CANCELMODE, 0),
    ] {
        window.mouse(WM_NCLBUTTONDOWN, HTMAXBUTTON);
        window.mouse(message, place);
        assert_eq!(bar.maximize(), Hover::Away, "{message:x}");
        assert!(!bar.take_maximize_click(), "{message:x}");
        // Il revient, et se relâche là : l'appui ne compte plus.
        window.mouse(WM_NCMOUSEMOVE, HTMAXBUTTON);
        window.mouse(WM_NCLBUTTONUP, HTMAXBUTTON);
        assert!(!bar.take_maximize_click(), "{message:x}");
    }
    // Un appui venu d'ailleurs non plus.
    window.mouse(WM_NCLBUTTONDOWN, HTCAPTION);
    window.mouse(WM_NCLBUTTONUP, HTMAXBUTTON);
    assert!(!bar.take_maximize_click());
}

/// Le menu ouvert ou une autre fenêtre a pris le relâchement : aucun message ne l'a dit.
#[test]
fn un_relachement_perdu_se_voit_quand_meme() {
    let window = Hidden::new(60, 80);
    let bar = TitleBar::install(&window).unwrap();
    bar.set(zones());
    for is_moved in [true, false] {
        window.mouse(WM_NCMOUSEMOVE, HTMAXBUTTON);
        window.mouse(WM_NCLBUTTONDOWN, HTMAXBUTTON);
        assert_eq!(bar.maximize(), Hover::Pressed);
        holds(false);
        // La souris revient, ou l'application regarde seulement.
        if is_moved {
            window.mouse(WM_NCMOUSEMOVE, HTMAXBUTTON);
            assert_eq!(bar.state.hover.get(), Hover::Over);
        }
        assert_eq!(bar.maximize(), Hover::Over);
        window.mouse(WM_NCLBUTTONUP, HTMAXBUTTON);
        assert!(!bar.take_maximize_click(), "{is_moved}");
    }
}

/// L'application n'a pas encore relevé le clic, et le bouton n'est plus là : le clic part avec lui.
#[test]
fn un_clic_ne_survit_pas_a_son_bouton() {
    let window = Hidden::new(60, 80);
    let bar = TitleBar::install(&window).unwrap();
    bar.set(zones());
    let click = || {
        window.mouse(WM_NCLBUTTONDOWN, HTMAXBUTTON);
        window.mouse(WM_NCLBUTTONUP, HTMAXBUTTON);
    };
    click();
    bar.set(Zones::default());
    bar.set(zones());
    assert!(!bar.take_maximize_click());
    // Une image de plus avec le bouton n'efface rien.
    click();
    bar.set(zones());
    assert!(bar.take_maximize_click());
}

#[test]
fn des_nombres_extremes_ne_debordent_pas() {
    let (min, max) = (i32::MIN, i32::MAX);
    let whole = area(0, 0, 800, 600);
    let zones = |edge| Zones {
        edge,
        ..Zones::default()
    };
    // Un bord si épais que son double ne tient plus dans le nombre : tout est coin.
    for edge in [max / 2 + 1, max] {
        assert_eq!(zones(edge).edge_at(whole, (0, 0)), Some(HTTOPLEFT), "{edge}");
    }
    for edge in [min, -1, 0] {
        assert_eq!(zones(edge).edge_at(whole, (0, 0)), None, "{edge}");
    }
    let all = Zones {
        drag: vec![area(min, min, max, max)],
        maximize: None,
        edge: 6,
    };
    for at in [(min, min), (max, max), (0, 0)] {
        for corner in [(min, min), (max, max)] {
            all.place(area(min, min, max, max), corner, false, at);
            all.place(area(max, max, min, min), corner, true, at);
        }
    }
    assert_eq!(
        all.place(area(min, min, max, max), (0, 0), true, (min, 0)),
        HTLEFT
    );
    assert_eq!(
        all.place(area(min, min, max, max), (min, min), true, (0, 0)),
        HTCLIENT
    );
}

#[test]
fn le_reste_va_a_la_fenetre() {
    let window = Hidden::new(60, 80);
    let _bar = TitleBar::install(&window).unwrap();
    HEARD.take();
    let all = [
        WM_LBUTTONDOWN,
        WM_MOUSEMOVE,
        WM_NCMOUSEMOVE,
        WM_NCLBUTTONDOWN,
        WM_APP,
    ];
    for message in all {
        window.mouse(message, HTCAPTION);
    }
    assert_eq!(HEARD.take(), all);
}

#[test]
fn le_retrait_rend_la_fenetre_comme_avant() {
    let window = Hidden::new(60, 80);
    let before = window.first();
    let bar = TitleBar::install(&window).unwrap();
    bar.set(zones());
    let state = Rc::downgrade(&bar.state);
    assert_eq!(Weak::strong_count(&state), 2);
    // Un seul à la fois.
    assert!(TitleBar::install(&window).is_none());
    assert_eq!(window.hit(110, 100), HTCAPTION as isize);
    drop(bar);
    assert_eq!(Weak::strong_count(&state), 0);
    assert_eq!(window.first(), before);
    assert_eq!(window.hit(110, 100), BELOW);
    // Et l'on peut recommencer.
    let bar = TitleBar::install(&window).unwrap();
    bar.set(zones());
    assert_eq!(window.hit(110, 100), HTCAPTION as isize);
}

#[test]
fn un_autre_ecouteur_reste() {
    let window = Hidden::new(60, 80);
    window.add_other();
    let theirs = window.first();
    let bar = TitleBar::install(&window).unwrap();
    bar.set(zones());
    OTHER.take();
    HEARD.take();
    window.send(WM_APP, 0, 0);
    assert_eq!(OTHER.take(), [WM_APP]);
    assert_eq!(HEARD.take(), [WM_APP]);
    assert_eq!(window.hit(110, 100), HTCAPTION as isize);
    // Dans l'ordre : nous, puis lui.
    drop(bar);
    assert_eq!(window.first(), theirs);
    window.send(WM_APP, 0, 0);
    assert_eq!(OTHER.take(), [WM_APP]);
    window.remove_other();
    window.send(WM_APP, 0, 0);
    assert_eq!(OTHER.take(), [0; 0]);
}

/// L'ordre à ne pas suivre : rien ne casse, l'écouteur n'entend simplement plus.
#[test]
fn un_autre_ecouteur_parti_avant_nous_ne_casse_rien() {
    let window = Hidden::new(60, 80);
    window.add_other();
    let bar = TitleBar::install(&window).unwrap();
    bar.set(zones());
    window.remove_other();
    assert_eq!(window.hit(110, 100), BELOW);
    drop(bar);
    assert_eq!(window.hit(110, 100), BELOW);
    window.destroy();
}

#[test]
fn la_fenetre_peut_partir_avant_l_ecouteur() {
    let window = Hidden::new(60, 80);
    let bar = TitleBar::install(&window).unwrap();
    bar.set(zones());
    HEARD.take();
    window.destroy();
    assert_eq!(HEARD.take().last(), Some(&WM_NCDESTROY));
    // Windows a rendu sa part.
    assert_eq!(Rc::strong_count(&bar.state), 1);
    assert!(!bar.show_menu((10, 10)));
    assert_eq!(bar.maximize(), Hover::Away);
    bar.set(zones());
    drop(bar);
    // Une fenêtre partie, ou d'un autre fil, ne s'écoute pas.
    assert!(TitleBar::install(&window).is_none());
    let window = Hidden::new(60, 80);
    let place = window.0 as usize;
    let is_none = std::thread::spawn(move || TitleBar::install(&Hidden(place as HWND)).is_none());
    assert!(is_none.join().unwrap());
    assert_eq!(window.hit(110, 100), BELOW);
}

#[test]
fn une_panique_ne_sort_pas() {
    let window = Hidden::new(60, 80);
    let bar = TitleBar::install(&window).unwrap();
    bar.set(zones());
    HEARD.take();
    window.send(PANICS, 0, 0);
    // Le message est allé à la suite, et l'écouteur entend encore.
    assert_eq!(HEARD.take(), [PANICS]);
    assert_eq!(window.hit(110, 100), HTCAPTION as isize);
    assert_eq!(Rc::strong_count(&bar.state), 2);
}

/// Le menu lui-même n'est jamais ouvert ici : il se verrait.
#[test]
fn le_menu_suit_la_fenetre_et_attend_son_tour() {
    let window = Hidden::new(60, 80);
    let bar = TitleBar::install(&window).unwrap();
    let grayed = || {
        let menu = bar.state.menu_ready().unwrap();
        [SC_RESTORE, SC_MOVE, SC_SIZE, SC_MINIMIZE, SC_MAXIMIZE, SC_CLOSE].map(|line| {
            // SAFETY: le menu de la fenêtre, encore vivante ; l'appel ne fait que lire.
            let state = unsafe { GetMenuState(menu, line, MF_BYCOMMAND) };
            assert_ne!(state, u32::MAX);
            state & MF_GRAYED != 0
        })
    };
    assert_eq!(grayed(), [true, false, false, false, false, false]);
    window.styles(WS_MAXIMIZE, true);
    assert_eq!(grayed(), [false, true, true, false, true, false]);
    window.styles(WS_MAXIMIZE | WS_THICKFRAME | WS_MINIMIZEBOX, false);
    assert_eq!(grayed(), [true, false, true, true, false, false]);

    assert!(bar.show_menu((10, 20)));
    assert_eq!(bar.state.menu_at.get(), Some((70, 101)));
    let mut waiting = MSG::default();
    let own = bar.state.menu;
    // SAFETY: la fenêtre est à ce fil, et `waiting` est à nous pendant l'appel. Le message reste où il est.
    let found = unsafe { PeekMessageW(&mut waiting, window.0, own, own, PM_NOREMOVE) };
    assert_ne!(found, 0);
    // Un message pareil, venu d'ailleurs, n'ouvre rien : aucun menu n'est demandé.
    bar.state.menu_at.take();
    HEARD.take();
    window.send(own, 0, 0);
    assert_eq!(HEARD.take(), [own]);
}

/// La file de ce fil est pleine : Windows refuse un message de plus, et la demande ne doit pas rester pour un autre.
#[test]
fn un_menu_refuse_ne_s_ouvre_pas_plus_tard() {
    let window = Hidden::new(60, 80);
    let bar = TitleBar::install(&window).unwrap();
    // Windows en garde dix mille, sauf réglage du poste.
    let is_full = (0..200_000).any(|_| {
        // SAFETY: la fenêtre est à ce fil ; le message ne porte aucun pointeur.
        unsafe { PostMessageW(window.0, WM_APP, 0, 0) == 0 }
    });
    assert!(is_full);
    assert!(!bar.show_menu((10, 20)));
    assert_eq!(bar.state.menu_at.get(), None);
    let mut waiting = MSG::default();
    // SAFETY: la fenêtre est à ce fil, et `waiting` est à nous pendant l'appel.
    while unsafe { PeekMessageW(&mut waiting, window.0, WM_APP, WM_APP, PM_REMOVE) } != 0 {}
    assert!(bar.show_menu((10, 20)));
}

/// Un clic droit dans le vide demande le menu où est la souris, même sur un écran à gauche. Le menu lui-même n'est jamais ouvert ici.
#[test]
fn un_clic_droit_dans_le_vide_demande_le_menu() {
    let window = Hidden::new(60, 80);
    let bar = TitleBar::install(&window).unwrap();
    bar.set(zones());
    let own = bar.state.menu;
    let elsewhere = [HTCLIENT, HTTOP, HTRIGHT];
    for (x, y) in [(110, 100), (-1800, -650)] {
        let press = |message: u32, place: u32| window.send(message, place as usize, packed(x, y));
        HEARD.take();
        for down in [WM_NCRBUTTONDOWN, WM_NCRBUTTONDBLCLK] {
            assert_eq!(press(down, HTCAPTION), 0);
            // Pas à l'appui.
            assert_eq!(bar.state.menu_at.get(), None);
            assert_eq!(press(WM_NCRBUTTONUP, HTCAPTION), 0);
            assert_eq!(bar.state.menu_at.take(), Some((x, y)));
            assert!(window.waiting(own).is_some());
            assert!(window.waiting(own).is_none());
        }
        assert_eq!(HEARD.take(), [0; 0]);
        // Agrandir garde ce clic, et n'en fait rien.
        for message in [WM_NCRBUTTONDOWN, WM_NCRBUTTONUP] {
            assert_eq!(press(message, HTMAXBUTTON), 0);
        }
        assert_eq!(HEARD.take(), [0; 0]);
        // Un onglet ou un bouton est du contenu. Les bords n'ont pas de menu.
        for place in elsewhere {
            press(WM_NCRBUTTONDOWN, place);
            press(WM_NCRBUTTONUP, place);
            assert_eq!(bar.state.menu_at.get(), None, "{place}");
        }
        assert!(window.waiting(own).is_none());
        assert_eq!(
            HEARD.take(),
            [WM_NCRBUTTONDOWN, WM_NCRBUTTONUP].repeat(elsewhere.len())
        );
    }
}

#[test]
fn agrandie_elle_laisse_son_bord_a_une_barre_cachee() {
    let window = Hidden::new(60, 80);
    let bar = TitleBar::install(&window).unwrap();
    bar.set(zones());
    let before = window.content();
    let screen = taskbar::screen_of(before).unwrap();
    let hides: [fn(Area) -> Edges; 5] = [
        |_| [false; 4],
        |_| [true, false, false, false],
        |_| [false, true, false, false],
        |_| [false, false, true, false],
        |_| [false, false, false, true],
    ];
    for bars in hides {
        let edges = bars(screen);
        bar.state.bars.set(bars);
        window.recounts();
        // Pas agrandie : rien ne change.
        assert_eq!(window.content(), before, "{edges:?}");
        window.styles(WS_MAXIMIZE, true);
        window.recounts();
        assert_eq!(
            window.content(),
            taskbar::spare(screen, screen, edges),
            "{edges:?}"
        );
        window.styles(WS_MAXIMIZE, false);
        window.recounts();
        assert_eq!(window.content(), before, "{edges:?}");
    }
}

/// Le réglage de Windows change pendant qu'elle est agrandie : elle recompte, une fois ce message rendu.
#[test]
fn elle_suit_la_barre_qui_se_cache_puis_revient() {
    const HIDDEN: [bool; 4] = [false, false, false, true];
    let window = Hidden::new(60, 80);
    let bar = TitleBar::install(&window).unwrap();
    let screen = taskbar::screen_of(window.content()).unwrap();
    let frame = bar.state.frame;
    let changes = |what: u32| window.send(WM_SETTINGCHANGE, what as usize, 0);
    bar.state.bars.set(|_| [false; 4]);
    changes(SPI_SETWORKAREA);
    assert!(window.waiting(frame).is_none());
    window.styles(WS_MAXIMIZE, true);
    window.recounts();
    assert_eq!(window.content(), screen);
    let turns: [fn(Area) -> Edges; 2] = [|_| HIDDEN, |_| [false; 4]];
    for bars in turns {
        let wanted = taskbar::spare(screen, screen, bars(screen));
        bar.state.bars.set(bars);
        let old = window.content();
        // Un autre réglage ne la concerne pas.
        changes(0);
        assert!(window.waiting(frame).is_none());
        changes(SPI_SETWORKAREA);
        assert_eq!(window.content(), old);
        assert!(window.waiting(frame).is_some());
        window.send(frame, 0, 0);
        assert_eq!(window.content(), wanted);
    }
}

/// Une barre cachée en haut ou à gauche prend deux pixels : la nôtre y répond encore, et le coin reste à qui il était.
#[test]
fn le_bord_laisse_repond_comme_le_contenu() {
    let whole = area(-8, -8, 2568, 1448);
    for (x, y) in [(0, 0), (2, 0), (0, 2)] {
        for (at, wanted) in [
            ((0, 0), HTCAPTION),
            ((50, 0), HTCAPTION),
            ((0, 20), HTCAPTION),
            ((720, 0), HTMAXBUTTON),
            ((780, 0), HTCLIENT),
            ((0, 300), HTCLIENT),
        ] {
            assert_eq!(zones().place(whole, (x, y), false, at), wanted, "{x} {y} {at:?}");
        }
    }
}

#[test]
fn sans_fenetre_rien_n_est_fait() {
    assert!(TitleBar::install(&Hidden(std::ptr::null_mut())).is_none());
}

/// Ce que `bureau` demande à la vraie fenêtre.
#[cfg(feature = "screen")]
#[test]
fn la_sonde_dit_ce_que_repond_la_fenetre() {
    use crate::screen::{Place, Probe, above};
    for (x, y) in PLACES {
        let window = Hidden::new(x, y);
        assert_eq!(above(&window), Some(1));
        let probe = Probe::new(&window).unwrap();
        // Sans écouteur, elle n'appuie pas.
        assert_eq!(probe.place(720, 20), Some(Place::Other(BELOW)));
        HEARD.take();
        assert!(!probe.click_maximize(720, 20));
        assert_eq!(HEARD.take(), [WM_NCHITTEST]);
        let bar = TitleBar::install(&window).unwrap();
        bar.set(zones());
        for (at, wanted) in [
            ((50, 20), Place::Bar),
            ((720, 20), Place::Maximize),
            ((400, 300), Place::Content),
            ((1, 1), Place::TopLeft),
            ((250, 1), Place::Top),
            ((1, 300), Place::Left),
            ((798, 300), Place::Right),
            ((400, 597), Place::Bottom),
        ] {
            assert_eq!(probe.place(at.0, at.1), Some(wanted), "{at:?}");
        }
        assert!(!probe.click_maximize(50, 20));
        assert!(!bar.take_maximize_click());
        assert!(probe.click_maximize(720, 20));
        assert!(bar.take_maximize_click());
        drop(bar);
        assert_eq!(probe.place(720, 20), Some(Place::Other(BELOW)));
        window.destroy();
        assert_eq!(probe.place(720, 20), None);
        assert_eq!(above(&window), None);
    }
}
