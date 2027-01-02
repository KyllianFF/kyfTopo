//! Les éléments de l'interface : îlots, boutons, lignes de menu et petits dessins au trait.

use crate::theme::{Palette, RADIUS_PANEL, RADIUS_TOUCH, SMALL, TEXT, regular, strong};
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, Event, EventFilter, FocusDirection, FontId, Frame, Galley,
    Id, InnerResponse, Key, Margin, Pos2, Rect, RectAlign, Response, RichText, Sense, Shape, Stroke,
    StrokeKind, SurrenderFocusOn, TextBuffer, Tooltip, Ui, UiBuilder, Vec2, WidgetInfo,
    accesskit::{self, Live, Role},
    pos2,
    text::{CCursor, CCursorRange, LayoutJob, TextFormat, TextWrapping},
    text_edit::TextEditState,
    vec2,
};
use kyf_scene::theme::Theme as Scene;
use std::sync::Arc;

/// Hauteur d'un bouton.
pub const HEIGHT: f32 = 34.0;
/// Hauteur d'un petit bouton, dans un message ou une question.
pub const SMALL_HEIGHT: f32 = 28.0;
/// Marge et tour d'un îlot, de chaque côté.
pub const ISLAND_PAD: f32 = 5.0;
/// Entre deux boutons d'un îlot.
pub const GAP: f32 = 1.0;
/// Côté d'un petit dessin.
pub const GLYPH: f32 = 16.0;
/// Côté du chevron d'une liste.
pub const CHEVRON: f32 = 14.0;
/// Une flèche dans le nom d'une touche.
const ARROW: f32 = 12.0;
/// Entre le dessin, le texte et le chevron d'un bouton.
const INNER_GAP: f32 = 6.0;
/// Entre le texte d'un bouton et sa touche.
const KEY_GAP: f32 = 5.0;
/// Ce que gardent de leur encre le texte et le dessin de ce qui est inactif.
const FAINT: (f32, f32) = (0.8, 0.55);
/// Autour du nom d'une touche.
const KEY_PAD: Vec2 = vec2(4.0, 0.0);
/// Entre un menu et la bulle d'une de ses lignes.
const BUBBLE_GAP: f32 = 4.0;

/// Un dessin au trait, posé sur une grille de 24.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Glyph {
    /// Moins.
    Minus,
    /// Plus.
    Plus,
    /// Loupe et moins.
    ZoomOut,
    /// Loupe et plus.
    ZoomIn,
    /// Tout voir.
    Fit,
    /// Prendre toute la place : quatre flèches vers les coins.
    Expand,
    /// Loupe.
    Search,
    /// Ouvre une liste.
    Down,
    /// Fait, ou retenu.
    Check,
    /// Fermer.
    Close,
    /// Agrandir la fenêtre.
    Maximize,
    /// Rétablir la fenêtre.
    Restore,
    /// Annuler.
    Undo,
    /// Rétablir.
    Redo,
    /// La flèche qui choisit.
    Select,
    /// La main qui déplace le plan.
    Hand,
    /// Ranger le plan.
    Arrange,
    /// Ce qui se voit.
    Eye,
    /// Les autres commandes.
    More,
    /// Retirer.
    Trash,
    /// Relier deux équipements.
    Cable,
    /// Un câble coudé à angle droit.
    Angle,
    /// La flèche du haut, et celle du bas : la police ne les a pas.
    Up,
    /// Vers le bas.
    ArrowDown,
    /// Vers la droite.
    Right,
    /// Quelque chose ne va pas.
    Warning,
    /// Six points : ce que l'on tire.
    Grip,
    /// Ne se modifie pas.
    Lock,
    /// Se déplace : le même cadenas, ouvert.
    Unlock,
    /// Un cadre en tirets, autour de ce qui est choisi.
    Frame,
    /// Enregistrer.
    Save,
    /// Écrire.
    Pen,
    /// Prendre ce qui est ailleurs.
    Take,
    /// Ouvrir un fichier.
    Folder,
    /// Mène plus loin.
    Next,
    /// Revient à ce qui est avant.
    Back,
    /// Un fichier.
    File,
    /// Une question : à choisir.
    Question,
    /// Gardé en haut.
    Pin,
    /// Un schéma dans son fichier.
    Diagram,
    /// Un dossier partagé.
    Network,
    /// Un disque.
    Drive,
    /// Rien à montrer.
    EyeOff,
    /// Des modèles côte à côte.
    Grid,
    /// D'un bout à l'autre.
    Both,
    /// Sur une même ligne.
    AlignRow,
    /// Réunir plusieurs objets.
    Group,
    /// Un agrégat : deux câbles dans un anneau.
    Bundle,
    /// Sur une même colonne.
    AlignColumn,
    /// À écarts égaux.
    Spread,
    /// Vers la gauche.
    Left,
    /// L'apparence.
    Sun,
    /// Ce qui est protégé.
    Shield,
    /// Les touches.
    Keyboard,
    /// À propos.
    Info,
    /// Les paramètres.
    Gear,
    /// Copier.
    Copy,
    /// Une liste de signes : la légende.
    List,
    /// On attend.
    Clock,
    /// Une fenêtre ouverte, à l'écran.
    Screen,
    /// Un échec.
    Alert,
    /// Tout est revenu comme avant.
    Reset,
    /// La liste des schémas.
    House,
    /// Donner le schéma à un autre programme.
    Out,
    /// Montrer le plan seul.
    Play,
    /// Un trait courbe entre deux bouts : une relation.
    Curve,
    /// La lettre T : écrire sur le plan.
    Letter,
}

/// Les points d'un arc de cercle, en degrés, dans le sens des aiguilles d'une montre.
fn arc(x: f32, y: f32, radius: f32, from: f32, to: f32) -> impl Iterator<Item = (f32, f32)> {
    (0..=12).map(move |step| {
        let angle = (from + (to - from) * step as f32 / 12.0).to_radians();
        (x + radius * angle.cos(), y + radius * angle.sin())
    })
}

impl Glyph {
    /// Peint le dessin dans un carré de 16 pixels.
    pub fn paint(self, painter: &egui::Painter, center: Pos2, color: Color32) {
        self.paint_in(painter, center, GLYPH, color);
    }

    /// Le même, dans un carré de `side` pixels.
    pub fn paint_in(self, painter: &egui::Painter, center: Pos2, side: f32, color: Color32) {
        let scale = side / 24.0;
        let at = |(x, y): (f32, f32)| center + vec2(x - 12.0, y - 12.0) * scale;
        let stroke = Stroke::new(1.4, color);
        let trace = |points: &mut dyn Iterator<Item = (f32, f32)>| {
            painter.add(Shape::line(points.map(at).collect(), stroke));
        };
        let line = |points: &[(f32, f32)]| trace(&mut points.iter().copied());
        let ring = |x: f32, y: f32, radius: f32| {
            painter.circle_stroke(at((x, y)), radius * scale, stroke);
        };
        let boxes = |all: &[(f32, f32, f32, f32)]| {
            for &(x, y, width, height) in all {
                let place = Rect::from_min_max(at((x, y)), at((x + width, y + height)));
                painter.rect_stroke(place, 0, stroke, StrokeKind::Middle);
            }
        };
        // Un trait qui continue par un arc : d'un seul tenant, sans joint.
        let mirror = |(x, y): (f32, f32)| (24.0 - x, y);
        let back = || {
            [(4.0, 9.0)]
                .into_iter()
                .chain(arc(14.5, 14.5, 5.5, -90.0, 90.0))
                .chain([(11.0, 20.0)])
        };
        match self {
            Self::Minus => line(&[(5.0, 12.0), (19.0, 12.0)]),
            Self::Plus => {
                line(&[(5.0, 12.0), (19.0, 12.0)]);
                line(&[(12.0, 5.0), (12.0, 19.0)]);
            }
            Self::Fit => {
                line(&[(4.0, 9.0), (4.0, 4.0), (9.0, 4.0)]);
                line(&[(15.0, 4.0), (20.0, 4.0), (20.0, 9.0)]);
                line(&[(20.0, 15.0), (20.0, 20.0), (15.0, 20.0)]);
                line(&[(9.0, 20.0), (4.0, 20.0), (4.0, 15.0)]);
            }
            Self::Expand => {
                for (x, y, across, down) in [
                    (4.0, 4.0, 1.0, 1.0),
                    (20.0, 4.0, -1.0, 1.0),
                    (20.0, 20.0, -1.0, -1.0),
                    (4.0, 20.0, 1.0, -1.0),
                ] {
                    line(&[(x, y + 5.0 * down), (x, y), (x + 5.0 * across, y)]);
                    line(&[(x, y), (x + 6.0 * across, y + 6.0 * down)]);
                }
            }
            Self::Search | Self::ZoomIn | Self::ZoomOut => {
                ring(11.0, 11.0, 7.5);
                line(&[(16.5, 16.5), (21.0, 21.0)]);
                if self != Self::Search {
                    line(&[(8.0, 11.0), (14.0, 11.0)]);
                }
                if self == Self::ZoomIn {
                    line(&[(11.0, 8.0), (11.0, 14.0)]);
                }
            }
            Self::Down => line(&[(6.0, 9.5), (12.0, 15.5), (18.0, 9.5)]),
            Self::Check => line(&[(5.0, 12.5), (10.0, 17.5), (19.0, 7.0)]),
            Self::Close => {
                line(&[(6.0, 6.0), (18.0, 18.0)]);
                line(&[(18.0, 6.0), (6.0, 18.0)]);
            }
            Self::Maximize => {
                let place = Rect::from_min_max(at((3.0, 3.0)), at((21.0, 21.0)));
                painter.rect_stroke(place, 0, stroke, StrokeKind::Middle);
            }
            Self::Restore => {
                let place = Rect::from_min_max(at((3.0, 7.0)), at((17.0, 21.0)));
                painter.rect_stroke(place, 0, stroke, StrokeKind::Middle);
                line(&[(7.0, 7.0), (7.0, 3.0), (21.0, 3.0), (21.0, 17.0), (17.0, 17.0)]);
            }
            Self::Undo => {
                line(&[(9.0, 14.0), (4.0, 9.0), (9.0, 4.0)]);
                trace(&mut back());
            }
            Self::Redo => {
                line(&[(15.0, 14.0), (20.0, 9.0), (15.0, 4.0)]);
                trace(&mut back().map(mirror));
            }
            Self::Select => {
                let points = [(4.2, 4.2), (20.8, 11.0), (14.3, 13.0), (13.0, 14.3), (11.0, 20.8)];
                painter.add(Shape::closed_line(points.map(at).to_vec(), stroke));
            }
            Self::Hand => {
                // Trois doigts, puis le petit doigt, la paume et le pouce.
                for (x, top, low, foot) in [
                    (18.0, 6.0, 11.0, 6.0),
                    (14.0, 4.0, 10.0, 6.0),
                    (10.0, 6.0, 10.5, 14.0),
                ] {
                    let finger = arc(x - 2.0, top, 2.0, 0.0, -180.0);
                    trace(&mut [(x, low)].into_iter().chain(finger).chain([(x - 4.0, foot)]));
                }
                let palm = arc(20.0, 8.0, 2.0, 180.0, 360.0).chain(arc(14.0, 14.0, 8.0, 0.0, 90.0));
                let thumb = [(12.0, 22.0), (9.0, 21.5), (6.0, 19.7), (2.4, 16.1)];
                let tip = arc(3.8, 14.6, 2.0, 135.0, 315.0);
                trace(&mut palm.chain(thumb).chain(tip).chain([(7.0, 15.0)]));
            }
            Self::Arrange => boxes(&[
                (3.0, 3.0, 7.0, 9.0),
                (14.0, 3.0, 7.0, 5.0),
                (14.0, 12.0, 7.0, 9.0),
                (3.0, 16.0, 7.0, 5.0),
            ]),
            Self::AlignRow => {
                line(&[(2.0, 12.0), (5.0, 12.0)]);
                line(&[(10.0, 12.0), (14.0, 12.0)]);
                line(&[(19.0, 12.0), (22.0, 12.0)]);
                boxes(&[(5.0, 4.0, 5.0, 16.0), (14.0, 8.0, 5.0, 8.0)]);
            }
            Self::AlignColumn => {
                line(&[(12.0, 2.0), (12.0, 5.0)]);
                line(&[(12.0, 10.0), (12.0, 14.0)]);
                line(&[(12.0, 19.0), (12.0, 22.0)]);
                boxes(&[(4.0, 5.0, 16.0, 5.0), (8.0, 14.0, 8.0, 5.0)]);
            }
            Self::Spread => {
                for x in [3.0, 12.0, 21.0] {
                    line(&[(x, 5.0), (x, 19.0)]);
                }
            }
            Self::Eye => {
                let lids = arc(12.0, 15.5, 10.5, 199.5, 340.5).chain(arc(12.0, 8.5, 10.5, 19.5, 160.5));
                painter.add(Shape::closed_line(lids.map(at).collect(), stroke));
                ring(12.0, 12.0, 3.0);
            }
            Self::More => {
                for x in [5.0, 12.0, 19.0] {
                    painter.circle_filled(at((x, 12.0)), 1.9 * scale, color);
                }
            }
            Self::Grip => {
                for (x, y) in [9.0, 15.0]
                    .into_iter()
                    .flat_map(|x| [5.0, 12.0, 19.0].map(|y| (x, y)))
                {
                    painter.circle_filled(at((x, y)), 1.9 * scale, color);
                }
            }
            Self::Trash => {
                line(&[(3.0, 6.0), (21.0, 6.0)]);
                line(&[(19.0, 6.0), (18.5, 22.0), (5.5, 22.0), (5.0, 6.0)]);
                line(&[(8.0, 6.0), (8.0, 2.5), (16.0, 2.5), (16.0, 6.0)]);
                line(&[(10.0, 11.0), (10.0, 17.0)]);
                line(&[(14.0, 11.0), (14.0, 17.0)]);
            }
            Self::Up => {
                line(&[(12.0, 20.0), (12.0, 4.0)]);
                line(&[(7.0, 9.0), (12.0, 4.0), (17.0, 9.0)]);
            }
            Self::Right => {
                line(&[(3.0, 12.0), (21.0, 12.0)]);
                line(&[(14.0, 5.0), (21.0, 12.0), (14.0, 19.0)]);
            }
            Self::Left => {
                line(&[(21.0, 12.0), (3.0, 12.0)]);
                line(&[(10.0, 5.0), (3.0, 12.0), (10.0, 19.0)]);
            }
            Self::Sun => {
                ring(12.0, 12.0, 4.2);
                for rank in 0..8 {
                    let (sin, cos) = (rank as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
                    line(&[
                        (12.0 + 7.8 * cos, 12.0 + 7.8 * sin),
                        (12.0 + 10.4 * cos, 12.0 + 10.4 * sin),
                    ]);
                }
            }
            Self::Shield => {
                let edge = [
                    (12.0, 2.5),
                    (20.0, 5.5),
                    (20.0, 12.0),
                    (18.0, 17.0),
                    (12.0, 21.5),
                    (6.0, 17.0),
                    (4.0, 12.0),
                    (4.0, 5.5),
                ];
                painter.add(Shape::closed_line(edge.map(at).to_vec(), stroke));
                line(&[(8.5, 11.5), (11.2, 14.2), (15.5, 9.0)]);
            }
            Self::Keyboard => {
                boxes(&[(2.5, 5.5, 19.0, 13.0)]);
                for x in [6.5, 10.2, 13.8, 17.5] {
                    painter.circle_filled(at((x, 10.0)), 1.1 * scale.max(0.6), color);
                }
                line(&[(7.5, 14.8), (16.5, 14.8)]);
            }
            Self::Info => {
                ring(12.0, 12.0, 9.5);
                line(&[(12.0, 11.0), (12.0, 16.5)]);
                painter.circle_filled(at((12.0, 7.7)), 1.2 * scale.max(0.6), color);
            }
            Self::Gear => {
                // Huit dents, du même trait que le reste.
                let teeth = (0..8).flat_map(|rank| {
                    let middle = rank as f32 * 45.0;
                    [(-13.0, 7.2), (-8.5, 9.8), (8.5, 9.8), (13.0, 7.2)].map(|(turn, radius)| {
                        let (sin, cos) = f32::to_radians(middle + turn).sin_cos();
                        (12.0 + radius * cos, 12.0 + radius * sin)
                    })
                });
                painter.add(Shape::closed_line(teeth.map(at).collect(), stroke));
                ring(12.0, 12.0, 3.2);
            }
            Self::Copy => {
                boxes(&[(9.0, 9.0, 12.0, 12.0)]);
                line(&[(5.5, 15.0), (3.0, 15.0), (3.0, 3.0), (15.0, 3.0), (15.0, 5.5)]);
            }
            Self::List => {
                for y in [6.0, 12.0, 18.0] {
                    line(&[(9.0, y), (21.0, y)]);
                    line(&[(3.0, y), (5.5, y)]);
                }
            }
            Self::ArrowDown => {
                line(&[(12.0, 4.0), (12.0, 20.0)]);
                line(&[(7.0, 15.0), (12.0, 20.0), (17.0, 15.0)]);
            }
            Self::Warning => {
                let points = [(12.0, 3.5), (22.0, 20.5), (2.0, 20.5)];
                painter.add(Shape::closed_line(points.map(at).to_vec(), stroke));
                line(&[(12.0, 10.0), (12.0, 14.5)]);
                painter.circle_filled(at((12.0, 17.5)), 1.1 * scale.max(0.6), color);
            }
            Self::Clock => {
                ring(12.0, 12.0, 9.0);
                line(&[(12.0, 7.0), (12.0, 12.0), (15.5, 14.0)]);
            }
            Self::Screen => {
                boxes(&[(2.5, 4.0, 19.0, 13.0)]);
                line(&[(12.0, 17.0), (12.0, 21.0)]);
                line(&[(8.0, 21.0), (16.0, 21.0)]);
            }
            Self::Alert => {
                ring(12.0, 12.0, 9.0);
                line(&[(12.0, 7.0), (12.0, 12.5)]);
                painter.circle_filled(at((12.0, 16.0)), 1.1 * scale.max(0.6), color);
            }
            Self::Reset => {
                trace(&mut arc(12.0, 12.0, 9.0, 180.0, -137.0).chain([(3.0, 8.0)]));
                line(&[(3.0, 3.0), (3.0, 8.0), (8.0, 8.0)]);
            }
            Self::Lock => {
                let place = Rect::from_min_max(at((4.5, 11.0)), at((19.5, 21.0)));
                painter.rect_stroke(place, 0, stroke, StrokeKind::Middle);
                let bow = arc(12.0, 7.5, 4.5, 180.0, 360.0);
                trace(&mut [(7.5, 11.0)].into_iter().chain(bow).chain([(16.5, 11.0)]));
            }
            Self::Unlock => {
                let place = Rect::from_min_max(at((4.5, 11.0)), at((19.5, 21.0)));
                painter.rect_stroke(place, 0, stroke, StrokeKind::Middle);
                let bow = arc(12.0, 7.5, 4.5, 180.0, 340.0);
                trace(&mut [(7.5, 11.0)].into_iter().chain(bow));
            }
            Self::Frame => {
                let edge = [(3.0, 3.0), (21.0, 3.0), (21.0, 21.0), (3.0, 21.0), (3.0, 3.0)];
                let (full, hole) = (3.6 * scale, 2.4 * scale);
                painter.extend(Shape::dashed_line(&edge.map(at), stroke, full, hole));
            }
            Self::Save => {
                let edge = [(4.0, 4.0), (16.0, 4.0), (20.0, 8.0), (20.0, 20.0), (4.0, 20.0)];
                painter.add(Shape::closed_line(edge.map(at).to_vec(), stroke));
                line(&[(8.0, 4.0), (8.0, 9.0), (15.0, 9.0), (15.0, 4.0)]);
                line(&[(7.0, 20.0), (7.0, 13.5), (17.0, 13.5), (17.0, 20.0)]);
            }
            Self::Pen => {
                let edge = [(3.5, 20.5), (4.5, 16.0), (16.5, 4.0), (20.0, 7.5), (8.0, 19.5)];
                painter.add(Shape::closed_line(edge.map(at).to_vec(), stroke));
                line(&[(14.0, 20.5), (21.0, 20.5)]);
            }
            Self::Take => {
                line(&[(12.0, 3.0), (12.0, 15.0)]);
                line(&[(7.0, 10.0), (12.0, 15.0), (17.0, 10.0)]);
                line(&[(4.0, 15.5), (4.0, 20.5), (20.0, 20.5), (20.0, 15.5)]);
            }
            Self::Folder => {
                line(&[
                    (6.0, 19.5),
                    (3.0, 19.5),
                    (3.0, 4.5),
                    (9.0, 4.5),
                    (11.0, 7.0),
                    (18.5, 7.0),
                    (18.5, 10.5),
                ]);
                let front = [(6.5, 10.5), (22.0, 10.5), (18.5, 19.5), (3.0, 19.5)];
                painter.add(Shape::closed_line(front.map(at).to_vec(), stroke));
            }
            Self::Question => {
                ring(12.0, 12.0, 9.5);
                let hook = arc(12.0, 9.8, 2.8, 180.0, 405.0);
                trace(&mut hook.chain([(12.0, 13.6), (12.0, 14.2)]));
                painter.circle_filled(at((12.0, 17.2)), 1.2 * scale, color);
            }
            Self::File => {
                let edge = [(5.0, 2.5), (14.0, 2.5), (19.0, 7.5), (19.0, 21.5), (5.0, 21.5)];
                painter.add(Shape::closed_line(edge.map(at).to_vec(), stroke));
                line(&[(14.0, 2.5), (14.0, 7.5), (19.0, 7.5)]);
            }
            Self::Pin => {
                let body = [
                    (9.0, 6.5),
                    (9.0, 11.5),
                    (5.0, 15.0),
                    (5.0, 17.0),
                    (19.0, 17.0),
                    (19.0, 15.0),
                    (15.0, 11.5),
                    (15.0, 6.5),
                ];
                line(&body);
                let head = [(9.0, 6.5), (7.5, 2.5), (16.5, 2.5), (15.0, 6.5)];
                line(&head);
                line(&[(12.0, 17.0), (12.0, 22.0)]);
            }
            Self::Diagram => {
                for corner in [3.0, 13.0] {
                    let place = Rect::from_min_max(at((corner, corner)), at((corner + 8.0, corner + 8.0)));
                    painter.rect_stroke(place, 0, stroke, StrokeKind::Middle);
                }
                line(&[(7.0, 11.0), (7.0, 17.0), (13.0, 17.0)]);
            }
            Self::Network => {
                for (x, y) in [(9.0, 2.0), (2.0, 16.0), (16.0, 16.0)] {
                    let place = Rect::from_min_max(at((x, y)), at((x + 6.0, y + 6.0)));
                    painter.rect_stroke(place, 0, stroke, StrokeKind::Middle);
                }
                line(&[(5.0, 16.0), (5.0, 12.0), (19.0, 12.0), (19.0, 16.0)]);
                line(&[(12.0, 12.0), (12.0, 8.0)]);
            }
            Self::Drive => {
                let edge = [
                    (6.5, 4.0),
                    (17.5, 4.0),
                    (22.0, 12.0),
                    (22.0, 20.0),
                    (2.0, 20.0),
                    (2.0, 12.0),
                ];
                painter.add(Shape::closed_line(edge.map(at).to_vec(), stroke));
                line(&[(2.0, 12.0), (22.0, 12.0)]);
                line(&[(6.0, 16.0), (10.0, 16.0)]);
            }
            Self::EyeOff => {
                Self::Eye.paint_in(painter, center, side, color);
                line(&[(3.5, 3.5), (20.5, 20.5)]);
            }
            Self::Grid => {
                for (x, y) in [(3.0, 3.0), (14.0, 3.0), (3.0, 14.0), (14.0, 14.0)] {
                    let place = Rect::from_min_max(at((x, y)), at((x + 7.0, y + 7.0)));
                    painter.rect_stroke(place, 0, stroke, StrokeKind::Middle);
                }
            }
            Self::Both => {
                line(&[(3.0, 12.0), (21.0, 12.0)]);
                line(&[(8.0, 7.0), (3.0, 12.0), (8.0, 17.0)]);
                line(&[(16.0, 7.0), (21.0, 12.0), (16.0, 17.0)]);
            }
            Self::Next => line(&[(9.5, 6.0), (15.5, 12.0), (9.5, 18.0)]),
            Self::Back => line(&[(14.5, 6.0), (8.5, 12.0), (14.5, 18.0)]),
            Self::Group => {
                line(&[(3.0, 7.0), (3.0, 3.0), (7.0, 3.0)]);
                line(&[(17.0, 3.0), (21.0, 3.0), (21.0, 7.0)]);
                line(&[(21.0, 17.0), (21.0, 21.0), (17.0, 21.0)]);
                line(&[(7.0, 21.0), (3.0, 21.0), (3.0, 17.0)]);
                boxes(&[(7.0, 7.0, 7.0, 5.0), (10.0, 12.0, 7.0, 5.0)]);
            }
            Self::Bundle => {
                line(&[(0.0, 8.5), (7.5, 8.5)]);
                line(&[(0.0, 15.5), (7.5, 15.5)]);
                line(&[(16.5, 8.5), (24.0, 8.5)]);
                line(&[(16.5, 15.5), (24.0, 15.5)]);
                trace(&mut arc(0.0, 0.0, 1.0, 0.0, 360.0).map(|(x, y)| (12.0 + 4.5 * x, 12.0 + 9.0 * y)));
            }
            Self::House => {
                let edge = [(4.0, 10.5), (12.0, 3.5), (20.0, 10.5), (20.0, 20.5), (4.0, 20.5)];
                painter.add(Shape::closed_line(edge.map(at).to_vec(), stroke));
                line(&[(9.5, 20.5), (9.5, 14.0), (14.5, 14.0), (14.5, 20.5)]);
            }
            Self::Out => {
                line(&[(12.0, 15.0), (12.0, 3.0)]);
                line(&[(7.0, 8.0), (12.0, 3.0), (17.0, 8.0)]);
                line(&[(4.0, 15.5), (4.0, 20.5), (20.0, 20.5), (20.0, 15.5)]);
            }
            Self::Play => {
                let points = [(6.5, 4.0), (19.0, 12.0), (6.5, 20.0)];
                painter.add(Shape::closed_line(points.map(at).to_vec(), stroke));
            }
            Self::Curve => {
                ring(5.0, 18.5, 2.5);
                ring(19.0, 5.5, 2.5);
                trace(&mut arc(16.5, 16.5, 11.0, 184.0, 264.0));
            }
            Self::Letter => {
                line(&[(5.5, 8.0), (5.5, 5.0), (18.5, 5.0), (18.5, 8.0)]);
                line(&[(12.0, 5.0), (12.0, 19.5)]);
                line(&[(9.0, 19.5), (15.0, 19.5)]);
            }
            Self::Angle => {
                ring(5.0, 18.5, 2.5);
                ring(19.0, 5.5, 2.5);
                line(&[(7.5, 18.5), (19.0, 18.5), (19.0, 8.0)]);
            }
            Self::Cable => {
                ring(5.0, 18.5, 2.5);
                ring(19.0, 5.5, 2.5);
                let up = arc(8.5, 7.0, 3.5, 180.0, 360.0);
                let down = arc(15.5, 17.0, 3.5, 180.0, 0.0);
                let ends = [(5.0, 16.0), (19.0, 8.0)];
                trace(
                    &mut ends[..1]
                        .iter()
                        .copied()
                        .chain(up)
                        .chain(down)
                        .chain(ends[1..].iter().copied()),
                );
            }
        }
    }
}

/// Aspect d'un bouton.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    /// Sans tour, dans un îlot.
    Bare,
    /// Avec un tour.
    Framed,
    /// Plein, à l'encre. Un seul par écran.
    Primary,
    /// Avec un tour de la couleur d'alerte : ce qui perd quelque chose.
    Danger,
}

/// L'encre du texte, puis celle du dessin, de ce qui est inactif.
pub fn faint(palette: &Palette) -> (Color32, Color32) {
    let faint = |share| palette.surface.lerp_to_gamma(palette.second, share);
    (faint(FAINT.0), faint(FAINT.1))
}

/// Le bord gauche d'un contenu mis au début : le dessin tombe sous celui d'un champ de recherche.
const AT_START: f32 = 8.0;

/// Un bouton.
#[derive(Clone, Debug)]
pub struct Button<'a> {
    name: &'a str,
    expands: Option<bool>,
    text: Option<&'a str>,
    glyph: Option<Glyph>,
    look: Look,
    tip: Option<&'a str>,
    key: Option<&'a str>,
    opens_list: bool,
    held: Option<bool>,
    width: Option<f32>,
    height: f32,
    tight: bool,
    enabled: bool,
    rests: bool,
    rings: bool,
    strong: bool,
    is_open: bool,
    boxed: bool,
    dashes: bool,
    note: Option<&'a str>,
    most: f32,
    indent: f32,
    soft: bool,
    size: f32,
    badge: Option<&'a str>,
    is_old: bool,
    lit: bool,
    at_start: bool,
    why: Option<&'a str>,
}

impl<'a> Button<'a> {
    /// Un bouton dont le texte est aussi le nom lu.
    pub fn text(name: &'a str, look: Look) -> Self {
        Self {
            name,
            expands: None,
            text: Some(name),
            glyph: None,
            look,
            tip: None,
            key: None,
            opens_list: false,
            held: None,
            width: None,
            height: HEIGHT,
            tight: false,
            enabled: true,
            rests: false,
            rings: true,
            strong: false,
            is_open: false,
            boxed: false,
            dashes: false,
            note: None,
            most: f32::INFINITY,
            indent: 0.0,
            soft: false,
            size: TEXT,
            badge: None,
            is_old: false,
            lit: false,
            at_start: false,
            why: None,
        }
    }

    /// Un bouton sans texte. Son nom est lu, et montré au survol s'il n'a pas de bulle.
    pub fn glyph(name: &'a str, glyph: Glyph) -> Self {
        Self {
            text: None,
            glyph: Some(glyph),
            tip: Some(name),
            ..Self::text(name, Look::Bare)
        }
    }

    /// Affiche un autre texte que le nom lu.
    pub fn shows(mut self, text: &'a str) -> Self {
        self.text = Some(text);
        self
    }

    /// Ajoute un dessin devant le texte.
    pub fn with(mut self, glyph: Glyph) -> Self {
        self.glyph = Some(glyph);
        self
    }

    /// La bulle : montrée au survol, et quand le clavier s'arrête dessus.
    pub fn tip(mut self, tip: &'a str) -> Self {
        self.tip = Some(tip);
        self
    }

    /// Écrit sa touche après le texte, plus pâle.
    pub fn key(mut self, key: &'a str) -> Self {
        self.key = Some(key);
        self
    }

    /// Écrit sa touche après le texte, entourée.
    pub fn boxed_key(mut self, key: &'a str) -> Self {
        self.boxed = true;
        self.key(key)
    }

    /// Inactif, le bouton principal garde un tour en tirets. En contraste élevé, il l'a toujours.
    pub fn dashes(mut self) -> Self {
        self.dashes = true;
        self
    }

    /// Ajoute le chevron d'une liste.
    pub fn opens_list(mut self) -> Self {
        self.opens_list = true;
        self
    }

    /// Un outil : retenu ou non.
    pub fn held(mut self, held: bool) -> Self {
        self.held = Some(held);
        self
    }

    /// Lui donne un tour : un bouton sans texte, hors d'un îlot.
    pub fn framed(mut self) -> Self {
        self.look = Look::Framed;
        self
    }

    /// Fixe la largeur.
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    /// Un petit bouton, dans un message ou une question.
    pub fn small(self) -> Self {
        self.height(SMALL_HEIGHT)
    }

    /// Fixe la hauteur.
    pub fn height(mut self, height: f32) -> Self {
        self.height = height;
        self
    }

    /// Des marges plus étroites, quand la fenêtre l'est.
    pub fn tight(mut self, tight: bool) -> Self {
        self.tight = tight;
        self
    }

    /// Rend le bouton inactif si `enabled` est faux. Le clavier s'y arrête quand même : on l'entend, et sa bulle dit pourquoi.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Un bouton inactif, qui dit pourquoi au survol et au lecteur d'écran. Il garde sa largeur : rien ne bouge autour de lui.
    pub fn because(mut self, ui: &Ui, why: &'a str) -> Self {
        self.width = Some(self.needs(ui));
        self.enabled = false;
        self.held = None;
        self.why = Some(why);
        self.tip(why)
    }

    /// Le bouton principal perd son fond si `rests` est vrai, sans changer de largeur : un autre outil est en main.
    pub fn rests(mut self, rests: bool) -> Self {
        self.rests = rests;
        self
    }

    /// Le cadre du clavier ne se voit pas si `rings` est faux.
    pub fn rings(mut self, rings: bool) -> Self {
        self.rings = rings;
        self
    }

    /// Dit autre chose après son texte, en plus petit.
    pub fn note(mut self, note: &'a str) -> Self {
        self.note = Some(note);
        self
    }

    /// Coupe son texte à cette largeur, par des points.
    pub fn most(mut self, most: f32) -> Self {
        self.most = most;
        self
    }

    /// Laisse cette place devant son texte, pour un dessin à lui.
    pub fn indent(mut self, indent: f32) -> Self {
        self.indent = indent;
        self
    }

    /// Met son contenu à gauche, là où un champ de recherche met le sien.
    pub fn at_start(mut self) -> Self {
        self.at_start = true;
        self
    }

    /// Écrit son texte en gras.
    pub fn strong(mut self) -> Self {
        self.strong = true;
        self
    }

    /// Ce qu'il ouvre est ouvert : son tour est épais.
    pub fn open(mut self, is_open: bool) -> Self {
        self.is_open = is_open;
        self
    }

    /// Dit au lecteur d'écran si ce qu'il ouvre est développé ou réduit.
    pub fn expands(mut self, is_open: bool) -> Self {
        self.expands = Some(is_open);
        self
    }

    /// Son texte tient lieu d'une valeur qui manque : il se lit comme celui d'un champ vide.
    pub fn soft(mut self, soft: bool) -> Self {
        self.soft = soft;
        self
    }

    /// Écrit son texte à cette taille.
    pub fn size(mut self, size: f32) -> Self {
        self.size = size;
        self
    }

    /// Un nombre, en clair sur un carré d'encre, après son texte.
    pub fn badge(mut self, badge: Option<&'a str>) -> Self {
        self.badge = badge;
        self
    }

    /// Ce nombre n'est plus sûr : il reste à sa place, en gris, sans son carré plein.
    pub fn old_badge(mut self, is_old: bool) -> Self {
        self.is_old = is_old;
        self
    }

    /// Ce qu'il ouvre est ouvert : il a l'aspect d'un outil retenu, sans se lire comme tel.
    pub fn lit(mut self, lit: bool) -> Self {
        self.lit = lit;
        self
    }

    fn pad(&self) -> f32 {
        if self.tight { 6.0 } else { 10.0 }
    }

    fn lettering(&self, ui: &Ui) -> Option<Arc<Galley>> {
        let font = if self.strong || self.look == Look::Primary && self.enabled {
            strong(self.size)
        } else {
            regular(self.size)
        };
        let lay = |text: &str| {
            let mut job = LayoutJob::simple_singleline(text.to_owned(), font, Color32::PLACEHOLDER);
            if self.most.is_finite() {
                job.wrap = TextWrapping::truncate_at_width(self.most);
            }
            ui.painter().layout_job(job)
        };
        self.text.map(lay)
    }

    fn noted(&self, ui: &Ui) -> Option<Arc<Galley>> {
        let lay = |note: &str| {
            ui.painter()
                .layout_no_wrap(note.to_owned(), regular(SMALL), Color32::PLACEHOLDER)
        };
        self.note.map(lay)
    }

    fn key_lettering(&self, ui: &Ui) -> Option<Arc<Galley>> {
        let size = if self.boxed { SMALL } else { TEXT };
        let lay = |text: &str| {
            let text = text.to_owned();
            ui.painter()
                .layout_no_wrap(text, regular(size), Color32::PLACEHOLDER)
        };
        self.key.map(lay)
    }

    fn badge_lettering(&self, ui: &Ui) -> Option<Arc<Galley>> {
        let lay = |text: &str| {
            let text = text.to_owned();
            ui.painter()
                .layout_no_wrap(text, strong(SMALL), Color32::PLACEHOLDER)
        };
        self.badge.map(lay)
    }

    /// La largeur de ce que le bouton contient, sans ses marges.
    fn content(&self, text: Option<f32>, note: Option<f32>, badge: Option<f32>) -> f32 {
        let parts = [
            self.glyph.map(|_| GLYPH),
            text,
            note,
            badge.map(badge_width),
            self.opens_list.then_some(CHEVRON),
        ];
        let count = parts.iter().flatten().count().max(1) as f32;
        self.indent + parts.iter().flatten().sum::<f32>() + (count - 1.0) * INNER_GAP
    }

    /// Ce que sa touche prend en plus, avec le vide qui la précède.
    fn key_room(&self, key: Option<&Arc<Galley>>) -> f32 {
        let around = if self.boxed {
            INNER_GAP + 2.0 * KEY_PAD.x
        } else {
            KEY_GAP
        };
        key.map_or(0.0, |key| key.size().x + around)
    }

    /// La largeur que prendra le bouton.
    pub fn needs(&self, ui: &Ui) -> f32 {
        self.width.unwrap_or_else(|| {
            let text = self.lettering(ui).map(|galley| galley.size().x);
            let note = self.noted(ui).map(|galley| galley.size().x);
            let badge = self.badge_lettering(ui).map(|galley| galley.size().x);
            let key = self.key_lettering(ui);
            (self.content(text, note, badge) + self.key_room(key.as_ref()) + 2.0 * self.pad())
                .ceil()
                .max(self.height)
        })
    }

    /// Pose le bouton.
    pub fn show(self, ui: &mut Ui, palette: &Palette) -> Response {
        let size = vec2(self.needs(ui), self.height);
        let sense = if self.enabled {
            Sense::click()
        } else {
            Sense::focusable_noninteractive()
        };
        let (rect, response) = ui.allocate_exact_size(size, sense);
        response.widget_info(|| match self.held {
            Some(held) => WidgetInfo::selected(Role::Button, self.enabled, held, self.name),
            None => WidgetInfo::labeled(Role::Button, self.enabled, self.name),
        });
        if let Some(is_open) = self.expands {
            ui.ctx()
                .accesskit_node_builder(response.id, |node| node.set_expanded(is_open));
        }
        if let Some(why) = self.why.filter(|_| !self.enabled) {
            ui.ctx()
                .accesskit_node_builder(response.id, |node| node.set_description(why.to_owned()));
        }

        let is_contrast = palette.scene == Scene::Contrast;
        let is_held = self.held == Some(true) || self.lit;
        let lit = self.enabled && (response.hovered() || is_held);
        // En contraste élevé, le survol est plein et blanc comme le bouton principal : celui d'un bouton cerné épaissit son tour.
        let is_ringed = is_contrast && lit && self.look == Look::Framed && self.held.is_none();
        let lit = lit && !is_ringed;
        let (fill, ink) = match self.look {
            Look::Primary if self.enabled && !self.rests => (palette.ink, palette.on_ink),
            _ if lit => (palette.active, palette.on_active),
            Look::Danger => (palette.surface, palette.alert),
            Look::Framed => (palette.field, palette.ink),
            Look::Bare | Look::Primary => (Color32::TRANSPARENT, palette.ink),
        };
        let (ink, drawn) = if self.enabled { (ink, ink) } else { faint(palette) };
        let painter = ui.painter();
        let corner = CornerRadius::same(RADIUS_TOUCH);
        painter.rect_filled(rect, corner, fill);
        let edge = match self.look {
            Look::Framed => Some(palette.border),
            Look::Danger => Some(palette.alert),
            Look::Bare | Look::Primary => None,
        };
        if let Some(edge) = edge {
            let edge = if self.is_open { palette.ink } else { edge };
            let width = match (is_ringed, self.is_open) {
                (true, _) => 3.0,
                (false, true) => 2.0,
                (false, false) => 1.0,
            };
            painter.rect_stroke(rect, corner, Stroke::new(width, edge), StrokeKind::Inside);
        } else if (is_contrast || self.dashes) && self.look == Look::Primary && !self.enabled {
            // Grisé, il n'a plus son fond : des pointillés gardent sa place.
            let edge = rect.shrink(0.5);
            let corners = [
                edge.left_top(),
                edge.right_top(),
                edge.right_bottom(),
                edge.left_bottom(),
                edge.left_top(),
            ];
            painter.extend(Shape::dashed_line(&corners, Stroke::new(1.0, drawn), 3.0, 3.0));
        }
        if is_held {
            let mark = Rect::from_min_max(pos2(rect.left(), rect.bottom() - 2.0), rect.max);
            painter.rect_filled(mark, 0, palette.ink);
        }
        let galley = self.lettering(ui);
        let (note, key) = (self.noted(ui), self.key_lettering(ui));
        let badge = self.badge_lettering(ui);
        let [text, noted, counted] =
            [&galley, &note, &badge].map(|galley| galley.as_ref().map(|galley| galley.size().x));
        let content = self.content(text, noted, counted) + self.key_room(key.as_ref());
        // Le chevron d'un bouton élargi va au bord, son texte reste à gauche.
        let spread = self.opens_list && self.width.is_some();
        let mut left = if spread {
            rect.left() + self.pad()
        } else if self.at_start {
            rect.left() + AT_START
        } else {
            rect.center().x - content / 2.0
        };
        if let Some(glyph) = self.glyph {
            glyph.paint(painter, pos2(left + GLYPH / 2.0, rect.center().y), drawn);
            left += GLYPH + INNER_GAP;
        }
        left += self.indent;
        for galley in [galley, note].into_iter().flatten() {
            let top = rect.center().y - galley.size().y / 2.0;
            let next = left + galley.size().x + INNER_GAP;
            let ink = if self.soft && self.enabled && !lit {
                palette.second
            } else {
                ink
            };
            painter.galley(pos2(left, top), galley, ink);
            left = next;
        }
        if let Some(badge) = badge {
            let size = vec2(badge_width(badge.size().x), BADGE);
            let place = Rect::from_min_size(pos2(left, rect.center().y - BADGE / 2.0), size);
            // Sur un fond blanc de contraste élevé, le carré prend l'encre de ce fond.
            let (ground, sign) = if !self.enabled {
                (drawn, palette.surface)
            } else if is_contrast && lit {
                (ink, fill)
            } else {
                (palette.ink, palette.on_ink)
            };
            let at = place.center() - badge.size() / 2.0;
            if self.is_old && self.enabled {
                let grey = if is_contrast && lit { ink } else { palette.second };
                painter.rect_stroke(place, corner, Stroke::new(1.0, grey), StrokeKind::Inside);
                painter.galley(at, badge, grey);
            } else {
                painter.rect_filled(place, corner, ground);
                painter.galley(at, badge, sign);
            }
            left = place.right() + INNER_GAP;
        }
        if let Some(key) = key {
            let middle = rect.center().y - key.size().y / 2.0;
            if self.boxed {
                let at = pos2(left + KEY_PAD.x, middle);
                let place = Rect::from_min_size(at, key.size()).expand2(KEY_PAD);
                painter.rect_stroke(place, RADIUS_TOUCH, Stroke::new(1.0, ink), StrokeKind::Inside);
                painter.galley(at, key, ink);
                left = place.right() + INNER_GAP;
            } else {
                let pale = if lit { ink } else { palette.second };
                let next = left + KEY_GAP + key.size().x;
                painter.galley(pos2(left - INNER_GAP + KEY_GAP, middle), key, pale);
                left = next;
            }
        }
        if self.opens_list {
            let left = if spread {
                rect.right() - self.pad() - CHEVRON
            } else {
                left
            };
            let place = pos2(left + CHEVRON / 2.0, rect.center().y);
            Glyph::Down.paint_in(painter, place, CHEVRON, drawn);
        }
        if self.rings {
            focus_ring(ui, &response, rect, palette);
        }
        match self.tip {
            Some(text) => tip(ui, response, text),
            None => response,
        }
    }
}

/// Hauteur du carré d'un nombre, et sa largeur au moins.
const BADGE: f32 = 18.0;

/// La largeur du carré d'un nombre de cette largeur.
fn badge_width(text: f32) -> f32 {
    (text + 8.0).ceil().max(BADGE)
}

/// La bulle d'un bouton : au survol, et quand le clavier s'arrête dessus.
pub fn tip(ui: &Ui, response: Response, text: &str) -> Response {
    // Entrée ouvre un menu dans cette même image : egui n'admet pas la bulle avec lui.
    if response.clicked() {
        return response;
    }
    let keyed = ui.memory(|memory| memory.focused_via());
    let by_key = matches!(keyed, Some(FocusDirection::Next | FocusDirection::Previous));
    if response.has_focus() && by_key && !egui::Popup::is_any_open(ui.ctx()) {
        response.show_tooltip_text(text);
        response
    } else {
        response.on_hover_text(text)
    }
}

/// Ce que prend au bord la barre de [`scroll_aside`].
const ASIDE: f32 = 7.0;

/// Une ligne de menu ou de liste.
pub struct Line<'a> {
    role: Role,
    text: &'a str,
    key: Option<&'a str>,
    note: Option<&'a str>,
    under: Option<&'a str>,
    on: bool,
    enabled: bool,
    why: Option<&'a str>,
    alert: bool,
    width: f32,
    indent: f32,
    glyph: Option<Glyph>,
    beside: bool,
    stays: bool,
    leads: bool,
    lit: bool,
    aside: f32,
}

impl<'a> Line<'a> {
    /// Une ligne qui fait quelque chose.
    pub fn new(role: Role, text: &'a str, width: f32) -> Self {
        Self {
            role,
            text,
            key: None,
            note: None,
            under: None,
            on: false,
            enabled: true,
            why: None,
            alert: false,
            width,
            indent: 0.0,
            glyph: None,
            beside: false,
            stays: false,
            leads: false,
            lit: false,
            aside: 0.0,
        }
    }

    /// Son texte finit avant la barre de [`scroll_aside`], qui se pose sur elle.
    pub fn aside(mut self) -> Self {
        self.aside = ASIDE;
        self
    }

    /// Choisie, elle ne ferme pas son menu.
    pub fn stays(mut self) -> Self {
        self.stays = true;
        self
    }

    /// Elle mène à une autre liste : un chevron le dit, et son menu reste ouvert.
    pub fn leads(mut self) -> Self {
        self.leads = true;
        self.stays()
    }

    /// La marque comme sous la souris si c'est vrai : ce qu'elle ouvre est ouvert.
    pub fn lit(mut self, lit: bool) -> Self {
        self.lit = lit;
        self
    }

    /// La marque si `on` est vrai : ligne retenue, au gras et au trait.
    pub fn on(mut self, on: bool) -> Self {
        self.on = on;
        self
    }

    /// Montre sa touche à droite.
    pub fn key(mut self, key: &'a str) -> Self {
        self.key = Some(key);
        self
    }

    /// Dit autre chose à droite, lu après le texte.
    pub fn note(mut self, note: &'a str) -> Self {
        self.note = Some(note);
        self
    }

    /// Dit dessous ce qu'elle fait : la ligne est plus haute.
    pub fn under(mut self, under: &'a str) -> Self {
        self.under = Some(under);
        self
    }

    /// Une ligne qui retire quelque chose.
    pub fn alert(mut self) -> Self {
        self.alert = true;
        self
    }

    /// Rend la ligne inactive si `enabled` est faux : rien, pour l'instant, à faire de ce qui est choisi.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Une ligne inactive, qui dit pourquoi.
    pub fn because(mut self, why: &'a str) -> Self {
        self.enabled = false;
        self.why = Some(why);
        self
    }

    /// Sa bulle se pose hors du menu, et non sur la ligne suivante.
    pub fn beside(mut self) -> Self {
        self.beside = true;
        self
    }

    /// Garde de la place avant le texte, pour un dessin.
    pub fn indent(mut self, indent: f32) -> Self {
        self.indent = indent;
        self
    }

    /// Pose ce dessin avant le texte.
    pub fn with(mut self, glyph: Glyph) -> Self {
        self.glyph = Some(glyph);
        self.indent(GLYPH + INNER_GAP)
    }

    /// Pose la ligne.
    pub fn show(self, ui: &mut Ui, palette: &Palette) -> Response {
        let sense = if self.enabled {
            Sense::click()
        } else {
            Sense::focusable_noninteractive()
        };
        let height = if self.under.is_some() { 46.0 } else { 30.0 };
        let (rect, response) = ui.allocate_exact_size(vec2(self.width, height), sense);
        let spoken = match self.note {
            Some(note) => format!("{}, {note}", self.text),
            None => self.text.to_owned(),
        };
        response.widget_info(|| match self.role {
            Role::MenuItem => WidgetInfo::labeled(self.role, self.enabled, &spoken),
            _ => WidgetInfo::selected(self.role, self.enabled, self.on, &spoken),
        });
        ui.ctx().accesskit_node_builder(response.id, |node| {
            if self.role == Role::ListBoxOption {
                // egui décrit une case cochée ou non ; une ligne de liste est retenue ou non.
                node.clear_toggled();
                node.set_selected(self.on);
            }
            if let Some(key) = self.key {
                node.set_keyboard_shortcut(key.to_owned());
            }
            if let Some(why) = self.why.or(self.under) {
                node.set_description(why.to_owned());
            }
        });
        clip_node(ui, &response);
        let lit = self.on || self.enabled && (self.lit || response.hovered() || response.has_focus());
        let painter = ui.painter();
        if lit {
            painter.rect_filled(rect, CornerRadius::same(RADIUS_TOUCH), palette.active);
        }
        let ink = match (self.enabled, lit, self.alert) {
            (false, _, _) => palette.surface.lerp_to_gamma(palette.second, FAINT.0),
            (true, true, false) => palette.on_active,
            // En contraste élevé, le fond du survol est blanc : l'alerte n'y tranche plus.
            (true, true, true) if palette.scene == Scene::Contrast => palette.on_active,
            (true, _, true) => palette.alert,
            (true, false, false) => palette.ink,
        };
        if self.on {
            let mark = Rect::from_min_size(rect.min, vec2(2.0, rect.height()));
            painter.rect_filled(mark, 0, palette.ink);
        }
        let font = if self.on { strong(TEXT) } else { regular(TEXT) };
        let right = rect.right() - self.aside;
        let mut end = right - 8.0;
        if let Some(key) = self.key.or(self.note) {
            let color = if lit || !self.enabled { ink } else { palette.second };
            let mut place = pos2(right - 10.0, rect.center().y);
            // La police n'a pas de flèches : elles se dessinent.
            let (mut key, mut arrow) = (key, None);
            for (sign, glyph) in [("↑", Glyph::Up), ("↓", Glyph::ArrowDown)] {
                if let Some(before) = key.strip_suffix(sign) {
                    (key, arrow) = (before, Some(glyph));
                }
            }
            if let Some(arrow) = arrow {
                place.x -= ARROW;
                arrow.paint_in(painter, place + vec2(ARROW / 2.0, 0.0), ARROW, color);
            }
            let place = painter.text(place, Align2::RIGHT_CENTER, key, regular(SMALL), color);
            end = place.left() - 8.0;
        }
        if self.leads {
            let place = pos2(rect.right() - 10.0 - CHEVRON / 2.0, rect.center().y);
            Glyph::Next.paint_in(painter, place, CHEVRON, ink);
            end = place.x - CHEVRON / 2.0 - 8.0;
        }
        if let Some(glyph) = self.glyph {
            let place = pos2(rect.left() + 10.0 + GLYPH / 2.0, rect.center().y);
            glyph.paint(painter, place, ink);
        }
        // Un nom trop long est coupé au bord de la ligne.
        let room = Rect::from_min_max(rect.min + vec2(8.0 + self.indent, 0.0), pos2(end, rect.bottom()));
        let painter = painter.with_clip_rect(room.intersect(ui.clip_rect()));
        let at = pos2(rect.left() + 10.0 + self.indent, rect.center().y);
        let Some(under) = self.under else {
            painter.text(at, Align2::LEFT_CENTER, self.text, font, ink);
            return self.answer(ui, palette, response, rect);
        };
        painter.text(at - vec2(0.0, 9.0), Align2::LEFT_CENTER, self.text, font, ink);
        let second = if lit || !self.enabled { ink } else { palette.second };
        let place = at + vec2(0.0, 10.0);
        painter.text(place, Align2::LEFT_CENTER, under, regular(SMALL), second);
        self.answer(ui, palette, response, rect)
    }

    /// Ce que la ligne répond, une fois peinte.
    fn answer(self, ui: &Ui, palette: &Palette, response: Response, rect: Rect) -> Response {
        focus_ring(ui, &response, rect, palette);
        if self.enabled {
            // Choisie avec Entrée, une ligne ferme son menu comme au clic.
            if self.role != Role::ListBoxOption && !self.stays && response.clicked() {
                ui.close();
            }
            response
        } else if let Some(why) = self.why {
            if self.beside {
                bubble_beside(ui, &response, why);
                return response;
            }
            response.on_hover_text(why)
        } else {
            response
        }
    }
}

/// Une bulle à droite du menu de cette ligne si elle y tient, sinon dessous, ou dessus.
fn bubble_beside(ui: &Ui, line: &Response, text: &str) {
    let menu = ui.ctx().memory(|memory| memory.area_rect(ui.layer_id().id));
    let menu = menu.unwrap_or(line.rect);
    let style = ui.style();
    let galley = ui.painter().layout_no_wrap(
        text.to_owned(),
        egui::TextStyle::Body.resolve(style),
        Color32::PLACEHOLDER,
    );
    let most = galley.size().x.min(style.spacing.tooltip_width);
    let frame = Frame::popup(style).total_margin().sum().x;
    let fits = menu.right() + BUBBLE_GAP + most + frame <= ui.ctx().content_rect().right();
    let (anchor, align) = if fits {
        (
            Rect::from_x_y_ranges(menu.x_range(), line.rect.y_range()),
            RectAlign::RIGHT,
        )
    } else {
        (menu, RectAlign::BOTTOM_START)
    };
    let mut bubble = Tooltip::for_enabled(line).gap(BUBBLE_GAP);
    bubble.popup = bubble
        .popup
        .anchor(anchor)
        .align(align)
        .align_alternatives(&[RectAlign::TOP_START]);
    bubble.show(|ui| {
        ui.set_max_width(ui.spacing().tooltip_width);
        ui.label(text);
    });
}

/// Les signes que prend le champ d'un filtre, au plus : un texte énorme collé là figerait la fenêtre.
pub const MOST_SEARCHED: usize = 80;

/// Un champ d'une ligne.
pub struct Field<'a> {
    id: Id,
    name: &'a str,
    hint: &'a str,
    font: FontId,
    /// Ce que le contenu laisse à gauche et à droite.
    room: (f32, f32),
    most: usize,
    keeps_tab: bool,
    is_wrong: bool,
    arrives: bool,
    is_long: bool,
}

impl<'a> Field<'a> {
    /// Un champ. `name` : ce que dit le lecteur d'écran.
    pub fn new(id: Id, name: &'a str) -> Self {
        Self {
            id,
            name,
            hint: "",
            font: regular(TEXT),
            room: (8.0, 8.0),
            most: usize::MAX,
            keeps_tab: false,
            is_wrong: false,
            arrives: false,
            is_long: false,
        }
    }

    /// Ce qui se lit tant qu'il est vide.
    pub fn hint(mut self, hint: &'a str) -> Self {
        self.hint = hint;
        self
    }

    /// La police de ce qu'on y écrit.
    pub fn font(mut self, font: FontId) -> Self {
        self.font = font;
        self
    }

    /// La place à laisser à gauche et à droite du texte.
    pub fn room(mut self, left: f32, right: f32) -> Self {
        self.room = (left, right);
        self
    }

    /// Le nombre de signes, au plus.
    pub fn most(mut self, most: usize) -> Self {
        self.most = most;
        self
    }

    /// Tab ne le quitte pas : celui qui pose le champ s'en sert.
    pub fn keeps_tab(mut self) -> Self {
        self.keeps_tab = true;
        self
    }

    /// Plusieurs lignes, qui défilent s'il y en a trop. Entrée en ajoute une.
    pub fn long(mut self, is_long: bool) -> Self {
        self.is_long = is_long;
        self
    }

    /// La hauteur de ce champ pour ce texte, de `range`, s'il a plusieurs lignes.
    pub fn height(ui: &Ui, text: &str, width: f32, range: std::ops::RangeInclusive<f32>) -> f32 {
        let (text, font) = (text.to_owned(), regular(TEXT));
        let galley = ui
            .painter()
            .layout(text, font, Color32::PLACEHOLDER, width - 16.0);
        (galley.size().y + 2.0 * LONG_PAD)
            .ceil()
            .clamp(*range.start(), *range.end())
    }

    /// Ce qui est écrit est refusé.
    pub fn wrong(mut self, wrong: bool) -> Self {
        self.is_wrong = wrong;
        self
    }

    /// Il vient de s'ouvrir et a le clavier : le clic qui l'ouvre, en se relâchant hors de lui, ne le lui retire pas.
    pub fn arrives(mut self, arrives: bool) -> Self {
        self.arrives = arrives;
        self
    }

    /// Pose le champ à cette place.
    pub fn show(self, ui: &mut Ui, palette: &Palette, rect: Rect, text: &mut String) -> Response {
        self.pose(ui, palette, rect, text)
    }

    /// La même chose, en lecture seule : le texte se choisit et se copie, rien ne s'y écrit.
    pub fn read(self, ui: &mut Ui, palette: &Palette, rect: Rect, mut text: &str) -> Response {
        let response = self.pose(ui, palette, rect, &mut text);
        ui.ctx()
            .accesskit_node_builder(response.id, |node| node.set_read_only());
        response
    }

    fn pose(self, ui: &mut Ui, palette: &Palette, rect: Rect, text: &mut dyn TextBuffer) -> Response {
        let (edge, fill) = match (text.is_mutable(), self.is_wrong) {
            (false, _) => (palette.rule, palette.surface),
            (true, true) => (palette.alert, palette.field),
            (true, false) => (palette.border, palette.field),
        };
        let line = Stroke::new(1.0, edge);
        let corner = CornerRadius::same(RADIUS_TOUCH);
        ui.painter().rect(rect, corner, fill, line, StrokeKind::Inside);
        let (left, right) = self.room;
        let inside = Rect::from_min_max(rect.min + vec2(left, 0.0), rect.max - vec2(right, 0.0));
        let inside = if self.is_long {
            inside.shrink2(vec2(0.0, LONG_PAD))
        } else {
            inside
        };
        let filter = EventFilter {
            tab: self.keeps_tab,
            horizontal_arrows: true,
            vertical_arrows: true,
            ..EventFilter::default()
        };
        let (field, align) = if self.is_long {
            (egui::TextEdit::multiline(text), Align2::LEFT_TOP)
        } else {
            (egui::TextEdit::singleline(text), Align2::LEFT_CENTER)
        };
        let field = field
            .id(self.id)
            .hint_text(RichText::new(self.hint).color(palette.second))
            .font(self.font)
            .frame(Frame::NONE)
            .margin(Margin::ZERO)
            .align(align)
            .min_size(inside.size())
            .desired_width(inside.width())
            .char_limit(self.most)
            .event_filter(filter);
        let usual = ui
            .ctx()
            .options(|options| options.input_options.surrender_focus_on);
        let set = |ui: &Ui, when| {
            let options = |options: &mut egui::Options| options.input_options.surrender_focus_on = when;
            ui.ctx().options_mut(options);
        };
        if self.arrives {
            set(ui, SurrenderFocusOn::Never);
        }
        let response = if self.is_long {
            let mut child = ui.new_child(UiBuilder::new().max_rect(inside).id_salt(self.id));
            let zone = egui::ScrollArea::vertical().auto_shrink([false, false]);
            let mut response = zone.show(&mut child, |ui| ui.add(field.desired_rows(1))).inner;
            // Ce qui défile dans le champ n'en agrandit pas la place.
            response.rect = rect;
            ui.ctx()
                .accesskit_node_builder(response.id, |node| node.set_bounds(bounds(rect)));
            response
        } else {
            ui.put(inside, field)
        };
        set(ui, usual);
        ui.ctx()
            .accesskit_node_builder(self.id, |node| node.set_label(self.name.to_owned()));
        focus_ring(ui, &response, rect, palette);
        response
    }
}

/// Donne le clavier à un champ, le curseur après son texte ; ou tout le texte choisi, si `all` est vrai.
pub fn enter_field(ui: &Ui, id: Id, text: &str, all: bool) {
    enter_field_in(ui.ctx(), id, text, all);
}

/// La même chose, avant que rien ne se dessine.
pub fn enter_field_in(ctx: &egui::Context, id: Id, text: &str, all: bool) {
    let end = CCursor::new(text.chars().count());
    let start = if all { CCursor::new(0) } else { end };
    let mut state = TextEditState::default();
    state.cursor.set_char_range(Some(CCursorRange::two(start, end)));
    state.store(ctx, id);
    ctx.memory_mut(|memory| memory.request_focus(id));
}

/// Ce que laisse un champ de plusieurs lignes, en haut et en bas.
const LONG_PAD: f32 = 6.0;

/// Écrit dans `text` ce qui est tapé dans ces événements, que le champ ne verra pas. `chosen` : ce qui y est choisi ; `None`, comme à
/// l'écran. `most` : le nombre de signes, au plus. Vrai si quelque chose est tapé.
pub fn catch_up(
    ctx: &egui::Context,
    id: Id,
    text: &mut String,
    chosen: Option<CCursorRange>,
    most: usize,
    events: &[Event],
) -> bool {
    catch_up_in(ctx, (id, false), text, chosen, most, events)
}

/// La même chose. `is_long` : le champ a plusieurs lignes, et les garde.
pub fn catch_up_in(
    ctx: &egui::Context,
    (id, is_long): (Id, bool),
    text: &mut String,
    chosen: Option<CCursorRange>,
    most: usize,
    events: &[Event],
) -> bool {
    let mut chosen = chosen.unwrap_or_else(|| {
        let state = TextEditState::load(ctx, id);
        let chosen = state.and_then(|state| state.cursor.char_range());
        chosen.unwrap_or_else(|| CCursorRange::one(CCursor::new(text.chars().count())))
    });
    let mut is_typed = false;
    for event in events {
        let at = match event {
            Event::Text(added) | Event::Paste(added) => {
                let mut at = text.delete_selected(&chosen);
                let added = if is_long {
                    added.clone()
                } else {
                    added.replace(['\r', '\n'], " ")
                };
                text.insert_text_at(&mut at, &added, most);
                at
            }
            Event::Key {
                key: Key::Backspace,
                pressed: true,
                ..
            } if chosen.is_empty() => text.delete_previous_char(chosen.primary),
            Event::Key {
                key: Key::Backspace | Key::Delete,
                pressed: true,
                ..
            } if !chosen.is_empty() => text.delete_selected(&chosen),
            Event::Key {
                key: Key::Enter,
                pressed: true,
                ..
            } if is_long => {
                let mut at = text.delete_selected(&chosen);
                text.insert_text_at(&mut at, "\n", most);
                at
            }
            _ => continue,
        };
        chosen = CCursorRange::one(at);
        is_typed = true;
    }
    is_typed
}

/// Un texte dont les touches sont entourées : elles s'écrivent entre accents graves, « `Maj` pose tout de suite ».
pub struct Keyed {
    galley: Arc<Galley>,
    keys: Vec<Rect>,
}

impl Keyed {
    /// Met le texte en page, sur cette largeur au plus.
    pub fn new(painter: &egui::Painter, text: &str, size: f32, width: f32, align: Align) -> Self {
        let mut job = LayoutJob::default();
        job.wrap.max_width = width;
        job.halign = align;
        let mut spans = Vec::new();
        let mut count = 0;
        for (rank, part) in text.split('`').enumerate() {
            // Un saut de ligne n'a pas de signe dans le texte mis en page.
            let end = count + part.chars().filter(|sign| *sign != '\n').count();
            if rank % 2 == 1 {
                spans.push(count..end);
            }
            count = end;
            let space = if rank == 0 { 0.0 } else { KEY_PAD.x };
            job.append(
                part,
                space,
                TextFormat::simple(regular(size), Color32::PLACEHOLDER),
            );
        }
        let galley = painter.layout_job(job);
        let glyphs = galley.rows.iter().flat_map(|row| {
            let glyphs = row.glyphs.iter();
            glyphs.map(|glyph| glyph.logical_rect().translate(row.pos.to_vec2()))
        });
        let places: Vec<Rect> = glyphs.collect();
        let keys = spans.into_iter().filter_map(|span| {
            let place = places.get(span)?.iter().copied().reduce(Rect::union)?;
            Some(place.expand2(KEY_PAD))
        });
        let keys = keys.collect();
        Self { galley, keys }
    }

    /// Sa taille.
    pub fn size(&self) -> Vec2 {
        self.galley.size()
    }

    /// Le peint. `at` : son coin en haut à gauche, ou le milieu de son bord haut s'il est centré.
    pub fn paint(self, painter: &egui::Painter, palette: &Palette, at: Pos2, color: Color32) {
        for key in self.keys {
            painter.rect(
                key.translate(at.to_vec2()),
                RADIUS_TOUCH,
                palette.field,
                Stroke::new(1.0, palette.border),
                StrokeKind::Outside,
            );
        }
        painter.galley(at, self.galley, color);
    }
}

/// Le nom d'un menu, en tête. Trop long, il est coupé par des points.
pub fn menu_title(ui: &mut Ui, palette: &Palette, text: &str, width: f32) {
    let (rect, response) = ui.allocate_exact_size(vec2(width, 24.0), Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, text));
    let mut job = LayoutJob::simple_singleline(text.to_owned(), strong(SMALL), palette.second);
    job.wrap = TextWrapping::truncate_at_width(width - 20.0);
    let galley = ui.painter().layout_job(job);
    let top = rect.center().y - galley.size().y / 2.0;
    ui.painter()
        .galley(pos2(rect.left() + 10.0, top), galley, palette.second);
}

/// Une phrase en tête d'un menu. Trop longue, elle passe sur une seconde ligne.
pub fn menu_state(ui: &mut Ui, palette: &Palette, text: &str, width: f32) {
    let mut job = LayoutJob::simple(text.to_owned(), strong(SMALL), palette.second, width - 20.0);
    job.wrap.max_rows = 2;
    let galley = ui.painter().layout_job(job);
    let size = vec2(width, (galley.size().y + 8.0).max(24.0));
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, text));
    let top = rect.center().y - galley.size().y / 2.0;
    ui.painter()
        .galley(pos2(rect.left() + 10.0, top), galley, palette.second);
}

/// Un texte d'une ligne, au milieu de sa hauteur. Trop long, il finit par des points.
pub fn written(ui: &Ui, text: &str, font: FontId, color: Color32, at: Pos2, room: Vec2) {
    let mut job = LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = TextWrapping::truncate_at_width(room.x);
    job.halign = Align::Min;
    let galley = ui.painter().layout_job(job);
    let top = at.y + (room.y - galley.size().y) / 2.0;
    ui.painter().galley(pos2(at.x, top), galley, color);
}

/// Un filet entre deux groupes de lignes.
pub fn menu_rule(ui: &mut Ui, palette: &Palette, width: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, 7.0), Sense::hover());
    let line = Rect::from_center_size(rect.center(), vec2(width + 8.0, 1.0));
    ui.painter().rect_filled(line, 0, palette.rule);
}

/// Un filet sur toute la largeur, au-dessus des boutons d'une fenêtre.
pub fn rule_across(ui: &mut Ui, palette: &Palette) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    let line = Stroke::new(1.0, palette.rule);
    ui.painter().hline(rect.x_range(), rect.center().y, line);
}

/// Un filet entre deux groupes de boutons.
pub fn rule(ui: &mut Ui, palette: &Palette) {
    let (rect, _) = ui.allocate_exact_size(vec2(RULE, HEIGHT), Sense::hover());
    let line = Rect::from_center_size(rect.center(), vec2(1.0, HEIGHT - 12.0));
    ui.painter().rect_filled(line, 0, palette.rule);
}

/// La place que prend un filet entre deux boutons.
pub const RULE: f32 = 9.0;

/// La largeur d'un îlot qui contient ces boutons, et un filet à la place de chaque `None`.
pub fn strip_width<'a>(ui: &Ui, buttons: impl Iterator<Item = Option<&'a Button<'a>>>) -> f32 {
    let widths = buttons.map(|button| GAP + button.map_or(RULE, |button| button.needs(ui)));
    (widths.sum::<f32>() - GAP).max(0.0) + 2.0 * ISLAND_PAD
}

/// Met les boutons d'un îlot sur une ligne.
pub fn strip<R>(ui: &mut Ui, content: impl FnOnce(&mut Ui) -> R) -> R {
    ui.spacing_mut().item_spacing.x = GAP;
    ui.horizontal(content).inner
}

/// Le cadre magenta du clavier : 2 pixels, à 1 pixel du bord.
pub fn focus_ring(ui: &Ui, response: &Response, rect: Rect, palette: &Palette) {
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect.expand(1.0),
            CornerRadius::same(RADIUS_TOUCH + 1),
            Stroke::new(2.0, palette.focus),
            StrokeKind::Outside,
        );
    }
}

/// Le cadre d'un panneau.
pub fn panel_frame(palette: &Palette) -> Frame {
    Frame::new()
        .fill(palette.surface)
        .stroke(Stroke::new(1.0, palette.outline))
        .corner_radius(CornerRadius::same(RADIUS_PANEL))
        .inner_margin(4.0)
}

/// Un îlot posé sur le plan, accroché à un bord.
pub fn island<R>(
    ui: &Ui,
    palette: &Palette,
    name: &'static str,
    anchor: Align2,
    offset: Vec2,
    content: impl FnOnce(&mut Ui) -> R,
) -> InnerResponse<R> {
    egui::Area::new(egui::Id::unique(name))
        .accessible_name(name)
        .role(Role::Group)
        .anchor(anchor, offset)
        // La barre des outils change de largeur : egui la pousserait d'après l'ancienne.
        .constrain(anchor != Align2::LEFT_BOTTOM)
        .fade_in(false)
        .show(ui.ctx(), |ui| {
            let inner = panel_frame(palette).show(ui, content).inner;
            bound(ui);
            inner
        })
}

/// La barre de défilement d'un panneau : fine, à côté de ce qui défile, et bien visible.
pub fn scroll_style(ui: &mut Ui, palette: &Palette, width: f32) {
    let gap = 6.0;
    let scroll = &mut ui.spacing_mut().scroll;
    *scroll = egui::style::ScrollStyle::solid();
    (scroll.bar_width, scroll.bar_inner_margin, scroll.bar_outer_margin) = (width, gap, 0.0);
    scroll.fade.strength = 0.0;
    // En contraste élevé, le trait et la bordure sont blancs tous les deux : le fond de la barre reste noir.
    ui.visuals_mut().extreme_bg_color = if palette.scene == Scene::Contrast {
        palette.surface
    } else {
        palette.rule
    };
    let visuals = &mut ui.visuals_mut().widgets;
    visuals.inactive.bg_fill = palette.border;
    for own in [&mut visuals.hovered, &mut visuals.active] {
        own.bg_fill = palette.ink;
        own.fg_stroke.color = palette.ink;
    }
    visuals.inactive.fg_stroke.color = palette.border;
}

/// La même, posée dans la marge de droite, à 1 px du bord : ce qui défile garde toute sa largeur, qu'elle y soit ou non. La marge fait au
/// moins 8 px.
pub fn scroll_aside(ui: &mut Ui, palette: &Palette) {
    scroll_style(ui, palette, 6.0);
    let scroll = &mut ui.spacing_mut().scroll;
    // Chez egui, une barre flottante ne prend pas de place. Celle-ci ne s'élargit ni ne s'efface pour autant.
    (scroll.floating, scroll.floating_allocated_width) = (true, 0.0);
    (scroll.floating_width, scroll.bar_outer_margin) = (scroll.bar_width, 1.0);
    for opacity in [
        &mut scroll.dormant_background_opacity,
        &mut scroll.active_background_opacity,
        &mut scroll.interact_background_opacity,
        &mut scroll.dormant_handle_opacity,
        &mut scroll.active_handle_opacity,
        &mut scroll.interact_handle_opacity,
    ] {
        *opacity = 1.0;
    }
}

/// En contraste élevé, cerne la barre de ce panneau : son fond a la couleur de celui du panneau. À poser après lui.
pub fn scroll_edge<R>(ui: &Ui, palette: &Palette, shown: &egui::scroll_area::ScrollAreaOutput<R>) {
    let inner = shown.inner_rect;
    if palette.scene != Scene::Contrast || shown.content_size.y <= inner.height() + 0.5 {
        return;
    }
    let scroll = &ui.spacing().scroll;
    let left = if scroll.floating {
        inner.right() - scroll.bar_outer_margin - scroll.bar_width
    } else {
        inner.right() + scroll.bar_inner_margin
    };
    let bar = Rect::from_x_y_ranges(left..=left + scroll.bar_width, inner.y_range());
    let line = Stroke::new(1.0, palette.border);
    ui.painter()
        .rect_stroke(bar.expand(1.0), RADIUS_TOUCH, line, StrokeKind::Outside);
}

/// Ce qui a défilé hors de son panneau n'a pas de place pour le lecteur d'écran, et ce qui en dépasse n'a que la partie qui se voit :
/// sinon, il cacherait ce qui est à côté du panneau.
pub fn clip_node(ui: &Ui, response: &Response) {
    let shown = response.rect.intersect(ui.clip_rect());
    if shown == response.rect {
        return;
    }
    ui.ctx().accesskit_node_builder(response.id, |node| {
        if shown.is_positive() {
            node.set_bounds(bounds(shown));
        } else {
            node.clear_bounds();
        }
    });
}

fn bounds(place: Rect) -> accesskit::Rect {
    accesskit::Rect {
        x0: place.min.x.into(),
        y0: place.min.y.into(),
        x1: place.max.x.into(),
        y1: place.max.y.into(),
    }
}

/// Donne au lecteur d'écran la place d'un panneau, une fois rempli. egui ne la dit pas : entre deux boutons, le doigt trouverait le
/// plan, qui est derrière.
pub fn bound(ui: &Ui) {
    bound_to(ui, ui.min_rect());
}

/// La même chose, pour un panneau de cette place, rempli ou non.
pub fn bound_to(ui: &Ui, place: Rect) {
    ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
        node.set_bounds(bounds(place));
    });
}

/// Fait dire un texte par le lecteur d'écran, sans couper ce qu'il dit. Le nœud existe toujours : seul son
/// changement est annoncé.
pub fn announce(ui: &Ui, name: &str, corner: Pos2, text: &str) {
    let rect = Rect::from_min_size(corner, vec2(1.0, 1.0));
    let node = ui.interact(rect, ui.scope_id().with(name), Sense::hover());
    node.widget_info(|| WidgetInfo::labeled(Role::Status, true, text));
    ui.ctx().accesskit_node_builder(node.id, |node| {
        node.set_live(Live::Polite);
    });
}
