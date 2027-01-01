//! La place du tiroir des propriétés, à droite ou en bas du plan, et le plan qui glisse pour lui. Ce que le tiroir montre est dans
//! [`crate::properties`].
//!
//! Trois choses déplacent la vue sans que l'utilisateur l'ait demandé, l'une dans l'autre : le bandeau, puis le tiroir, puis le menu des
//! ports. Au début de chaque image, on retire les deux dernières, la fenêtre et le bandeau déplacent la vue nue, et on les repose dans
//! l'autre sens. Chacune revient donc à son départ, quel que soit l'ordre où elles partent.

use crate::ports::glide::{self, Glide};
use eframe::egui::{Ui, Vec2};
use kyf_app::files::Work;
use kyf_app::session::Session;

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

    fn place(&mut self, width: f32, height: f32) {
        if !self.is_open() {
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

    /// On quitte ce schéma : le plan revient d'un coup. Le tiroir peut rester ouvert, pour le schéma suivant.
    pub(crate) fn give_back(&mut self, work: Option<Work>, session: &mut Session) {
        glide::lift(&mut self.glide, work, session);
        self.glide = None;
        self.wants = self.is_open().then_some((Vec2::ZERO, true));
    }
}
