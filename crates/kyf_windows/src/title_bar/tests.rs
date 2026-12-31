//! Une fenêtre jamais montrée, et des messages envoyés : ni souris, ni rien à l'écran. La vraie fenêtre est dans `bureau`.

use super::*;
use raw_window_handle::{HandleError, RawWindowHandle, Win32WindowHandle, WindowHandle};
use std::num::NonZeroIsize;
use std::rc::Weak;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallWindowProcW, CreateWindowExW, DefWindowProcW, DestroyWindow, GWLP_WNDPROC, GetMenuState, IsWindow,
    IsWindowVisible, MSG, NCCALCSIZE_PARAMS, PM_NOREMOVE, PeekMessageW, RegisterClassW, SWP_FRAMECHANGED,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SendMessageW, SetWindowLongPtrW, SetWindowPos,
    WM_APP, WM_LBUTTONDOWN, WM_NCCALCSIZE, WNDCLASSW, WNDPROC, WS_MAXIMIZE, WS_OVERLAPPEDWINDOW,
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

/// La fenêtre, comme winit la fait sans décorations : tout est contenu, sauf une ligne en haut. Rien de la souris ne va à Windows : il
/// attendrait la vraie.
unsafe extern "system" fn base(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    HEARD.with_borrow_mut(|heard| heard.push(message));
    match message {
        WM_NCCALCSIZE if wparam != 0 => {
            // SAFETY: avec un `wparam` non nul, Windows donne cette structure, à nous pendant le message.
            let sizes = unsafe { &mut *(lparam as *mut NCCALCSIZE_PARAMS) };
            sizes.rgrc[0].top += 1;
            sizes.rgrc[0].bottom += 1;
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
        let flags = SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
        // SAFETY: la fenêtre est à nous. Elle recompte son contenu, sans se montrer.
        assert_ne!(unsafe { SetWindowPos(window, null(), 0, 0, 0, 0, flags) }, 0);
        // SAFETY: même fenêtre ; l'appel ne fait que lire.
        assert_eq!(unsafe { IsWindowVisible(window) }, 0);
        Self(window)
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

    fn mouse(&self, message: u32, place: u32) -> isize {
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

#[test]
fn sans_fenetre_rien_n_est_fait() {
    assert!(TitleBar::install(&Hidden(std::ptr::null_mut())).is_none());
}
