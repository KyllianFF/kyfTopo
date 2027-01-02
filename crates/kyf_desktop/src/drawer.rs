//! La place du tiroir, à droite ou en bas du plan, et le plan qui glisse pour lui. Il montre [`crate::properties`] ou [`crate::review`],
//! jamais les deux : c'est l'application qui décide.
//!
//! Trois choses déplacent la vue sans que l'utilisateur l'ait demandé, l'une dans l'autre : le bandeau, puis le tiroir, puis le menu des
//! ports. Au début de chaque image, on retire les deux dernières, la fenêtre et le bandeau déplacent la vue nue, et on les repose dans
//! l'autre sens. Chacune revient donc à son départ, quel que soit l'ordre où elles partent.

use crate::bar::{BETWEEN, Bars, EDGE, MEDIUM};
use crate::ports::glide::{self, Glide};
use eframe::egui::{Rect, Ui, Vec2, pos2};
use kyf_app::files::Work;
use kyf_app::session::Session;

/// Sa largeur, de côté.
pub const WIDTH: f32 = 340.0;
/// Sa largeur pour une liste à plusieurs colonnes, au plus, et ce qu'il laisse alors à côté de lui.
const WIDER: (f32, f32) = (460.0, 452.0);
/// Sa hauteur, au plus, de côté : plus haut, il cacherait un plan pour rien.
const TALLEST: f32 = 860.0;
/// Sa hauteur, en bas : la part de la fenêtre, puis au moins et au plus.
const LOW: (f32, f32, f32) = (0.52, 240.0, 420.0);

/// Où il tient dans cette fenêtre.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Room {
    /// Tout ce qu'il couvre.
    pub rect: Rect,
    /// En bas, sur toute la largeur.
    pub is_below: bool,
    /// Il y a la place du tiroir et de la barre du bas côte à côte : un clic l'ouvre.
    pub opens_alone: bool,
}

/// Sa largeur pour une liste à plusieurs colonnes, dans une fenêtre de cette largeur. Il ne prend jamais la place de la barre du bas.
pub fn wide(window: f32) -> f32 {
    (window - WIDER.1).clamp(WIDTH, WIDER.0)
}

/// Ce qu'il prend en bas de cette fenêtre, sur toute la largeur.
pub fn low(all: Rect) -> Rect {
    let (share, least, most) = LOW;
    let height = (share * all.height()).round().clamp(least, most);
    all.with_min_y(all.bottom() - height)
}

impl Room {
    /// `bars` : les barres sans le tiroir, avec leur bandeau. `width` : sa largeur, de côté. `low` : sa hauteur s'il est en bas, au lieu de
    /// celle d'habitude.
    pub fn new(ui: &Ui, bars: &Bars, width: f32, low: Option<f32>) -> Self {
        let all = ui.max_rect();
        if all.width() < MEDIUM {
            return Self {
                rect: low.map_or_else(|| self::low(all), |height| all.with_min_y(all.bottom() - height)),
                is_below: true,
                opens_alone: false,
            };
        }
        let gives_way = bars.with_drawer(ui, width).gives_way();
        // Sans la place d'aller à côté, la barre du bas reste au milieu : il s'arrête au-dessus d'elle.
        let bottom = if gives_way {
            EDGE
        } else {
            bars.bottom() - EDGE + BETWEEN
        };
        let (right, top) = (all.right() - EDGE, all.top() + bars.top() - EDGE + BETWEEN);
        let bottom = (all.bottom() - bottom).min(top + TALLEST);
        Self {
            rect: Rect::from_min_max(pos2(right - width, top), pos2(right, bottom)),
            is_below: false,
            opens_alone: gives_way,
        }
    }
}

/// La place du tiroir. Fermé, il n'en prend pas.
#[derive(Default)]
pub struct Drawer {
    width: f32,
    /// Sa hauteur, s'il est en bas.
    height: f32,
    /// De combien le plan doit encore glisser, et si c'est d'un coup.
    wants: Option<(Vec2, bool)>,
    /// Le glissement du plan, même nul : il garde la vue d'avant le tiroir.
    glide: Option<Glide>,
    /// Quand il a commencé à monter du bas.
    opened: Option<f64>,
}

impl Drawer {
    /// L'ouvre à cette largeur, ou change sa largeur. Les barres et le plan lui font place à l'image suivante.
    pub fn open(&mut self, width: f32) {
        self.place(width, 0.0);
    }

    /// La même chose, en bas de la fenêtre et sur toute sa largeur.
    pub fn open_below(&mut self, height: f32) {
        self.place(0.0, height);
    }

    /// L'ouvre à cette place, ou le ferme.
    pub fn fill(&mut self, room: Option<Room>) {
        match room {
            None => self.close(),
            Some(room) if room.is_below => self.open_below(room.rect.height()),
            Some(room) => self.open(room.rect.width()),
        }
    }

    /// De combien il est encore sous sa place, à cette image : il monte du bas, ou se pose d'un coup si les animations sont réduites.
    pub fn rises(&mut self, ui: &Ui) -> f32 {
        let (now, lasts) = (ui.input(|input| input.time), ui.global_style().animation_time);
        let since = now - *self.opened.get_or_insert(now);
        if lasts <= 0.0 || since as f32 >= lasts {
            return 0.0;
        }
        ui.ctx().request_repaint();
        (self.height * (1.0 - since as f32 / lasts).powi(3)).round()
    }

    fn place(&mut self, width: f32, height: f32) {
        if !self.is_open() {
            self.opened = None;
            // Rouvert pendant que le plan revient : il finit de revenir, sauf si [`Drawer::slide`] demande autre chose.
            self.wants = Some((-self.slid().0, false));
        }
        (self.width, self.height) = (width, height);
    }

    fn is_open(&self) -> bool {
        self.width > 0.0 || self.height > 0.0
    }

    /// Le ferme. Le plan revient d'où il a glissé, sauf si l'utilisateur l'a bougé.
    pub fn close(&mut self) {
        (self.width, self.height, self.wants) = (0.0, 0.0, None);
        if let Some(glide) = &mut self.glide {
            glide.go_back(kyf_scene::Point::default());
        }
    }

    /// Sa hauteur, s'il est en bas. Zéro sinon.
    pub fn height(&self) -> f32 {
        self.height
    }

    /// Sa largeur, sans ses marges. Zéro : il est fermé, ou en bas.
    pub fn width(&self) -> f32 {
        self.width
    }

    /// Fait glisser le plan de `by` pixels de plus à partir d'où il est, d'un coup si `at_once`. Sans effet s'il est fermé.
    pub fn slide(&mut self, by: Vec2, at_once: bool) {
        if self.is_open() {
            self.wants = Some((by, at_once));
        }
    }

    /// De combien le plan a glissé pour lui, puis ce qu'il lui reste à faire. Rien si l'utilisateur a bougé le plan depuis.
    pub fn slid(&self) -> (Vec2, Vec2) {
        self.glide.as_ref().map_or((Vec2::ZERO, Vec2::ZERO), Glide::steps)
    }

    /// Avant que la fenêtre ne change la vue : lui rend celle d'avant le tiroir. Vrai si c'est elle ; faux si la vue a été choisie avec
    /// le tiroir ouvert, ou s'il est fermé. Le menu des ports doit déjà avoir retiré son glissement.
    pub(crate) fn lift(&mut self, work: Option<Work>, session: &mut Session) -> bool {
        if let Some((by, work)) = self.wants.take().zip(work) {
            self.glide = Some(Glide::new(work, session.view(), by, self.glide.take()));
        }
        glide::lift(&mut self.glide, work, session);
        self.glide.is_some()
    }

    /// Repose le glissement, et l'avance d'une image. Vrai si le plan a bougé pour lui. Le menu des ports repose le sien ensuite.
    pub(crate) fn lay(&mut self, ui: &Ui, work: Option<Work>, session: &mut Session) -> bool {
        if let Some(glide) = &mut self.glide {
            glide.lay(session);
        }
        glide::turn(&mut self.glide, ui, work, session)
    }

    /// Le plan montre une autre page : il ne revient pas. Le tiroir peut rester ouvert.
    pub(crate) fn stay(&mut self) {
        self.glide = None;
        self.wants = self.is_open().then_some((Vec2::ZERO, true));
    }

    /// On quitte ce schéma : le plan revient d'un coup. Le tiroir peut rester ouvert, pour le schéma suivant.
    pub(crate) fn give_back(&mut self, work: Option<Work>, session: &mut Session) {
        glide::lift(&mut self.glide, work, session);
        self.glide = None;
        self.wants = self.is_open().then_some((Vec2::ZERO, true));
    }
}
