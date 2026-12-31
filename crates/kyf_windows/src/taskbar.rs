//! La barre des tâches quand elle se cache : une fenêtre agrandie doit lui laisser son bord, sinon elle ne remonte plus sous la souris.

use crate::title_bar::Area;
use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONULL, MONITORINFO, MonitorFromRect,
};
use windows_sys::Win32::UI::Shell::{
    ABE_BOTTOM, ABE_LEFT, ABE_RIGHT, ABE_TOP, ABM_GETAUTOHIDEBAREX, ABM_GETSTATE, ABS_AUTOHIDE, APPBARDATA,
    SHAppBarMessage,
};

/// Ce qu'on laisse au bord, en pixels. Le même nombre que Terminal, de Microsoft.
const FREE: i32 = 2;

/// Un oui ou un non par bord d'un écran : gauche, haut, droite, bas.
pub(crate) type Edges = [bool; 4];

impl Area {
    /// Ce rectangle de Windows.
    pub(crate) fn of(rect: RECT) -> Self {
        Self {
            left: rect.left,
            top: rect.top,
            right: rect.right,
            bottom: rect.bottom,
        }
    }

    pub(crate) fn rect(self) -> RECT {
        RECT {
            left: self.left,
            top: self.top,
            right: self.right,
            bottom: self.bottom,
        }
    }
}

/// Ce contenu, moins une bande sur chaque bord où une barre se cache. Seulement s'il touche ce bord de l'écran.
pub(crate) fn spare(content: Area, screen: Area, [left, top, right, bottom]: Edges) -> Area {
    let mut kept = content;
    if left && content.left <= screen.left {
        kept.left = screen.left.saturating_add(FREE);
    }
    if top && content.top <= screen.top {
        kept.top = screen.top.saturating_add(FREE);
    }
    if right && content.right >= screen.right {
        kept.right = screen.right.saturating_sub(FREE);
    }
    if bottom && content.bottom >= screen.bottom {
        kept.bottom = screen.bottom.saturating_sub(FREE);
    }
    kept
}

/// L'écran où est ce rectangle, barre des tâches comprise. Rien s'il n'est sur aucun.
pub(crate) fn screen_of(area: Area) -> Option<Area> {
    let rect = area.rect();
    // SAFETY: `rect` est à nous pendant l'appel, qui ne fait que lire.
    let monitor = unsafe { MonitorFromRect(&rect, MONITOR_DEFAULTTONULL) };
    let mut known = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..MONITORINFO::default()
    };
    // SAFETY: `known` est à nous pendant l'appel, avec sa taille ; Windows refuse un écran nul ou parti.
    let is_known = unsafe { GetMonitorInfoW(monitor, &mut known) } != 0;
    is_known.then(|| Area::of(known.rcMonitor))
}

/// Les bords de cet écran où une barre se cache.
pub(crate) fn hidden(screen: Area) -> Edges {
    let mut asked = APPBARDATA {
        cbSize: size_of::<APPBARDATA>() as u32,
        rc: screen.rect(),
        ..APPBARDATA::default()
    };
    // SAFETY: `asked` est à nous pendant l'appel, avec sa taille.
    let state = unsafe { SHAppBarMessage(ABM_GETSTATE, &mut asked) };
    if state as u32 & ABS_AUTOHIDE == 0 {
        return Edges::default();
    }
    [ABE_LEFT, ABE_TOP, ABE_RIGHT, ABE_BOTTOM].map(|edge| {
        asked.uEdge = edge;
        // SAFETY: comme au-dessus. Windows rend la barre de ce bord, ou zéro.
        unsafe { SHAppBarMessage(ABM_GETAUTOHIDEBAREX, &mut asked) != 0 }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(left: i32, top: i32, right: i32, bottom: i32) -> Area {
        Area {
            left,
            top,
            right,
            bottom,
        }
    }

    #[test]
    fn seul_le_bord_de_la_barre_est_laisse() {
        // Le premier écran, un autre à droite, un autre à gauche et au-dessus.
        for (x, y) in [(0, 0), (2560, 0), (-1920, -700)] {
            let screen = area(x, y, x + 2560, y + 1440);
            for (edges, wanted) in [
                ([false; 4], screen),
                ([true, false, false, false], area(x + 2, y, x + 2560, y + 1440)),
                ([false, true, false, false], area(x, y + 2, x + 2560, y + 1440)),
                ([false, false, true, false], area(x, y, x + 2558, y + 1440)),
                ([false, false, false, true], area(x, y, x + 2560, y + 1438)),
                ([true, true, true, true], area(x + 2, y + 2, x + 2558, y + 1438)),
            ] {
                assert_eq!(spare(screen, screen, edges), wanted, "{x} {y} {edges:?}");
            }
        }
    }

    /// Une barre toujours visible tient déjà ce bord : le contenu ne le touche pas.
    #[test]
    fn un_bord_deja_libre_ne_change_pas() {
        let screen = area(0, 0, 2560, 1440);
        let content = area(60, 48, 2500, 1392);
        assert_eq!(spare(content, screen, [true; 4]), content);
        let content = area(0, 48, 2560, 1440);
        assert_eq!(
            spare(content, screen, [false, true, false, true]),
            area(0, 48, 2560, 1438)
        );
    }

    #[test]
    fn un_ecran_se_trouve_par_ce_qui_est_dessus() {
        assert_eq!(screen_of(area(200_000, 200_000, 200_100, 200_100)), None);
        let first = screen_of(area(10, 10, 20, 20)).unwrap();
        assert_eq!((first.left, first.top), (0, 0));
    }
}
