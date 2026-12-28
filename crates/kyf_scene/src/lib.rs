//! La scène : ce qui se dessine, sans dire avec quoi.
//!
//! L'écran et les images lisent la même scène avec les mêmes règles de taille et de détail. Elle est exprimée
//! dans l'unité du plan (le pixel à 100 %) et ne dépend pas du zoom : [`View`] fait le passage à l'écran.

use std::sync::Arc;

/// Un point du plan ou de l'écran.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    /// Vers la droite.
    pub x: f64,
    /// Vers le bas.
    pub y: f64,
}

impl Point {
    /// Crée un point.
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }
}

/// Un rectangle droit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    /// Coin en haut à gauche.
    pub min: Point,
    /// Coin en bas à droite.
    pub max: Point,
}

impl Rect {
    /// Rectangle contenant deux points, dans n'importe quel ordre.
    pub fn from_points(a: Point, b: Point) -> Self {
        Self {
            min: Point::new(a.x.min(b.x), a.y.min(b.y)),
            max: Point::new(a.x.max(b.x), a.y.max(b.y)),
        }
    }

    /// Carré donné par son centre et son côté.
    pub fn square(center: Point, side: f64) -> Self {
        let half = side / 2.0;
        Self {
            min: Point::new(center.x - half, center.y - half),
            max: Point::new(center.x + half, center.y + half),
        }
    }

    /// Largeur.
    pub fn width(&self) -> f64 {
        self.max.x - self.min.x
    }

    /// Hauteur.
    pub fn height(&self) -> f64 {
        self.max.y - self.min.y
    }

    /// Centre.
    pub fn center(&self) -> Point {
        Point::new((self.min.x + self.max.x) / 2.0, (self.min.y + self.max.y) / 2.0)
    }

    /// Le plus petit rectangle qui contient les deux.
    pub fn union(&self, other: &Self) -> Self {
        Self {
            min: Point::new(self.min.x.min(other.min.x), self.min.y.min(other.min.y)),
            max: Point::new(self.max.x.max(other.max.x), self.max.y.max(other.max.y)),
        }
    }

    /// Le rectangle agrandi de `margin` de chaque côté.
    pub fn expand(&self, margin: f64) -> Self {
        Self {
            min: Point::new(self.min.x - margin, self.min.y - margin),
            max: Point::new(self.max.x + margin, self.max.y + margin),
        }
    }

    /// Vrai si les deux se touchent.
    pub fn intersects(&self, other: &Self) -> bool {
        self.min.x <= other.max.x
            && other.min.x <= self.max.x
            && self.min.y <= other.max.y
            && other.min.y <= self.max.y
    }

    /// Vrai si le point est dedans ou au bord.
    pub fn contains(&self, point: Point) -> bool {
        point.x >= self.min.x && point.x <= self.max.x && point.y >= self.min.y && point.y <= self.max.y
    }
}

/// Une couleur nommée. Le thème lui donne sa valeur ; la scène n'en contient aucune en dur.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Token {
    /// Fond du plan.
    Plan,
    /// Quadrillage.
    Grid,
    /// Texte principal.
    Text,
    /// Câble en cuivre, ou sans support connu.
    Cable,
    /// Fibre.
    Fiber,
    /// Liaison d'opérateur.
    Wan,
    /// Ce qui est choisi. Rien d'autre.
    Selection,
}

/// Le trait d'un tracé.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stroke {
    /// Couleur.
    pub token: Token,
    /// Épaisseur dans l'unité du plan. À l'écran, elle ne descend pas sous [`MIN_STROKE`].
    pub width: f64,
    /// Longueurs du plein et du vide, dans l'unité du plan. `None` : trait continu.
    pub dash: Option<(f64, f64)>,
}

/// Ce qu'un élément dessine.
#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    /// Une ligne brisée ouverte.
    Line {
        /// Au moins deux points.
        points: Vec<Point>,
        /// Son trait.
        stroke: Stroke,
    },
    /// Un dessin du catalogue, dans un rectangle.
    Icon {
        /// Clé du type d'équipement.
        kind: Arc<str>,
        /// Où le poser.
        rect: Rect,
    },
    /// Une ligne de texte centrée, posée sous un point, sur un fond de la couleur du plan : aucun câble ne la traverse.
    Label {
        /// Milieu du haut du texte.
        top: Point,
        /// Le texte, sur une seule ligne.
        text: Arc<str>,
        /// Taille dans l'unité du plan. À l'écran, elle ne descend pas sous [`MIN_TEXT`].
        size: f64,
        /// Couleur.
        token: Token,
    },
}

/// Un élément de la scène. L'ordre de la liste est celui du dessin, du fond vers l'avant.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    /// Identifiant de l'objet du document que l'élément représente.
    pub object: Arc<str>,
    /// Place occupée à 100 %, trait compris.
    pub bounds: Rect,
    /// Le dessin.
    pub shape: Shape,
}

/// Tout ce qui se dessine.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scene {
    /// Du fond vers l'avant.
    pub items: Vec<Item>,
}

impl Scene {
    /// Place occupée par tous les éléments ; `None` si la scène est vide.
    pub fn bounds(&self) -> Option<Rect> {
        self.items
            .iter()
            .map(|item| item.bounds)
            .reduce(|all, one| all.union(&one))
    }
}

/// Plus petite taille d'un texte du plan, en pixels d'écran.
pub const MIN_TEXT: f64 = 12.0;
/// Plus petite épaisseur d'un trait, en pixels d'écran.
pub const MIN_STROKE: f64 = 1.0;
/// Zoom sous lequel aucun nom n'est écrit.
pub const NAMES_FROM: f64 = 0.34;
/// Plus petit zoom.
pub const MIN_ZOOM: f64 = 0.05;
/// Plus grand zoom.
pub const MAX_ZOOM: f64 = 4.0;

/// Le passage du plan à l'écran.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    /// 1 pour 100 %. Toujours entre [`MIN_ZOOM`] et [`MAX_ZOOM`].
    pub zoom: f64,
    /// Point du plan affiché en haut à gauche de la zone de dessin.
    pub origin: Point,
}

impl Default for View {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            origin: Point::default(),
        }
    }
}

impl View {
    /// Du plan vers l'écran.
    pub fn to_screen(&self, point: Point) -> Point {
        Point::new(
            (point.x - self.origin.x) * self.zoom,
            (point.y - self.origin.y) * self.zoom,
        )
    }

    /// De l'écran vers le plan.
    pub fn to_plan(&self, point: Point) -> Point {
        Point::new(
            point.x / self.zoom + self.origin.x,
            point.y / self.zoom + self.origin.y,
        )
    }

    /// La partie du plan visible dans une zone de `width` sur `height` pixels.
    pub fn visible(&self, width: f64, height: f64) -> Rect {
        Rect::from_points(self.origin, self.to_plan(Point::new(width, height)))
    }

    /// Taille d'un texte à l'écran, ou `None` si le zoom le masque.
    pub fn text_size(&self, size: f64) -> Option<f64> {
        (self.zoom >= NAMES_FROM).then(|| (size * self.zoom).max(MIN_TEXT))
    }

    /// Épaisseur d'un trait à l'écran.
    pub fn stroke_width(&self, width: f64) -> f64 {
        (width * self.zoom).max(MIN_STROKE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aller_a_l_ecran_et_revenir_rend_le_meme_point() {
        let view = View {
            zoom: 0.37,
            origin: Point::new(-120.0, 48.5),
        };
        let back = view.to_plan(view.to_screen(Point::new(310.25, -77.0)));
        assert!((back.x - 310.25).abs() < 1e-9 && (back.y + 77.0).abs() < 1e-9);
    }

    #[test]
    fn un_texte_ne_descend_jamais_sous_douze_pixels() {
        let view = |zoom| View {
            zoom,
            origin: Point::default(),
        };
        assert_eq!(view(0.2).text_size(14.0), None);
        assert_eq!(view(0.5).text_size(14.0), Some(MIN_TEXT));
        assert_eq!(view(2.0).text_size(14.0), Some(28.0));
    }

    #[test]
    fn deux_rectangles_qui_se_touchent_se_croisent() {
        let a = Rect::square(Point::new(0.0, 0.0), 10.0);
        assert!(a.intersects(&Rect::square(Point::new(10.0, 0.0), 10.0)));
        assert!(!a.intersects(&Rect::square(Point::new(10.1, 0.0), 10.0)));
    }
}
