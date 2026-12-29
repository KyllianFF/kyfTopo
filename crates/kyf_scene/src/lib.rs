//! La scène : ce qui se dessine, sans dire avec quoi.
//!
//! L'écran et les images lisent la même scène avec les mêmes règles de taille et de détail. Elle est exprimée
//! dans l'unité du plan (le pixel à 100 %) et ne dépend pas du zoom : [`View`] fait le passage à l'écran.

pub mod font;
pub mod path;
pub mod theme;

use path::{Ellipse, Path, Pen};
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
    /// Câble en cuivre, ou nommé par l'auteur du schéma.
    Copper,
    /// Fibre monomode ou multimode.
    Fiber,
    /// DAC et AOC : un câble qui a ses modules.
    Direct,
    /// Fibre Channel.
    FibreChannel,
    /// Liaison sans fil.
    Radio,
    /// Connexion virtuelle.
    Virtual,
    /// Liaison d'opérateur.
    Wan,
    /// Lien entre les deux membres d'une paire.
    HighAvailability,
    /// Console et USB.
    Console,
    /// Ce qui est choisi. Rien d'autre.
    Selection,
    /// VLAN bleu.
    VlanBlue,
    /// VLAN violet.
    VlanViolet,
    /// VLAN vert.
    VlanGreen,
    /// VLAN orange.
    VlanOrange,
    /// VLAN rouge.
    VlanRed,
    /// VLAN jaune ou vert olive.
    VlanOlive,
    /// VLAN rose ou prune : jamais le magenta de ce qui est choisi.
    VlanPlum,
    /// VLAN gris.
    VlanGray,
}

impl Token {
    /// Les couleurs des câbles, une par famille.
    pub const CABLES: [Self; 9] = [
        Self::Copper,
        Self::Fiber,
        Self::Direct,
        Self::FibreChannel,
        Self::Radio,
        Self::Virtual,
        Self::Wan,
        Self::HighAvailability,
        Self::Console,
    ];

    /// Les teintes des VLAN.
    pub const VLANS: [Self; 8] = [
        Self::VlanBlue,
        Self::VlanViolet,
        Self::VlanGreen,
        Self::VlanOrange,
        Self::VlanRed,
        Self::VlanOlive,
        Self::VlanPlum,
        Self::VlanGray,
    ];
}

/// Longueurs d'un plein, d'un vide, d'un plein et d'un vide, qui se répètent. Un bout rond s'ajoute à chaque plein, sauf
/// si [`Stroke::flat_dashes`].
pub type Dash = [f64; 4];

/// Les tirets d'un trait, en pixels. [`path::Path::dashes`] les pose.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dashing {
    /// Leurs longueurs.
    pub lengths: Dash,
    /// Leurs bouts sont-ils droits ? Sinon, ils sont ronds et dépassent d'une demi-épaisseur.
    pub flat: bool,
}

impl Dashing {
    /// Les mêmes, sur un écran à `density` pixels physiques par pixel.
    pub fn scaled(self, density: f64) -> Self {
        Self {
            lengths: self.lengths.map(|length| length * density),
            ..self
        }
    }
}

/// Le trait d'un tracé. Ses angles sont ronds, et ses bouts aussi, sauf si [`Stroke::flat_dashes`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stroke {
    /// Couleur.
    pub token: Token,
    /// Épaisseur dans l'unité du plan. À l'écran, elle ne descend pas sous [`MIN_STROKE`].
    pub width: f64,
    /// Ses tirets, dans l'unité du plan. `None` : trait continu.
    pub dash: Option<Dash>,
}

impl Stroke {
    /// Les tirets ont-ils des bouts droits ? Oui si leurs vides ne dépassent pas l'épaisseur du trait : des bouts ronds
    /// les boucheraient, et le câble ressemblerait à une corde.
    pub fn flat_dashes(&self) -> bool {
        self.dash.is_some_and(|dash| dash[1].min(dash[3]) <= self.width)
    }
}

/// Ce qu'un élément dessine.
#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    /// Un tracé ouvert.
    Path {
        /// Par où il passe.
        path: Path,
        /// Son trait.
        stroke: Stroke,
    },
    /// Une ellipse vide, en travers d'un câble.
    Ring {
        /// Sa place.
        ellipse: Ellipse,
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
        /// Sa largeur pour une taille de 1. [`Item::name`] la mesure.
        width: f64,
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

impl Item {
    /// Un tracé et son trait.
    pub fn path(object: Arc<str>, path: Path, stroke: Stroke) -> Self {
        Self {
            object,
            bounds: path.bounds().expand(stroke.width / 2.0),
            shape: Shape::Path { path, stroke },
        }
    }

    /// Une ellipse et son trait.
    pub fn ring(object: Arc<str>, ellipse: Ellipse, stroke: Stroke) -> Self {
        Self {
            object,
            bounds: ellipse.bounds().expand(stroke.width / 2.0),
            shape: Shape::Ring { ellipse, stroke },
        }
    }

    /// Un nom posé sous `top`, avec sa largeur lue dans la police.
    pub fn name(object: Arc<str>, top: Point, text: Arc<str>, size: f64, token: Token) -> Self {
        let width = font::width(&text);
        let place = View::default().name(top, width, size);
        Self {
            object,
            bounds: place.map_or(Rect::from_points(top, top), |name| name.place),
            shape: Shape::Label {
                top,
                text,
                width,
                size,
                token,
            },
        }
    }

    /// Place occupée à l'écran, ou `None` si ce zoom masque l'élément.
    pub fn on_screen(&self, view: &View) -> Option<Rect> {
        match &self.shape {
            // Un trait se cale sur les pixels : il peut bouger d'un demi.
            Shape::Path { .. } => Some(view.rect_to_screen(&self.bounds).expand(MIN_STROKE)),
            Shape::Ring { ellipse, .. } => (ellipse.radii.1 * view.zoom >= Ellipse::MIN)
                .then(|| view.rect_to_screen(&self.bounds).expand(MIN_STROKE)),
            Shape::Icon { rect, .. } => Some(view.rect_to_screen(rect)),
            Shape::Label { top, width, size, .. } => view.name(*top, *width, *size).map(|name| name.place),
        }
    }

    /// La plus grande place que l'élément prend dans le plan, tous zooms confondus.
    pub fn reach(&self) -> Rect {
        // Un nom ne rétrécit pas sous 12 pixels : c'est au plus petit zoom où il s'écrit qu'il couvre le plus.
        let view = View {
            zoom: NAMES_FROM,
            origin: Point::default(),
        };
        match self.shape {
            Shape::Label { .. } => self.on_screen(&view).map_or(self.bounds, |place| {
                Rect::from_points(view.to_plan(place.min), view.to_plan(place.max)).union(&self.bounds)
            }),
            Shape::Path { .. } | Shape::Ring { .. } | Shape::Icon { .. } => self.bounds,
        }
    }
}

/// Tout ce qui se dessine.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scene {
    /// Du fond vers l'avant.
    pub items: Vec<Item>,
}

impl Scene {
    /// Place occupée par tous les éléments à 100 % ; `None` si la scène est vide.
    pub fn bounds(&self) -> Option<Rect> {
        self.items
            .iter()
            .map(|item| item.bounds)
            .reduce(|all, one| all.union(&one))
    }

    /// Place occupée à l'écran par tous les éléments ; `None` si rien ne se voit.
    pub fn on_screen(&self, view: &View) -> Option<Rect> {
        self.items
            .iter()
            .filter_map(|item| item.on_screen(view))
            .reduce(|all, one| all.union(&one))
    }
}

/// Plus petite taille d'un texte du plan, en pixels d'écran.
pub const MIN_TEXT: f64 = 12.0;
/// Plus petite épaisseur d'un trait, en pixels d'écran.
pub const MIN_STROKE: f64 = 1.0;
/// Plus petit vide entre deux tirets, en pixels d'écran : plus court, le trait serait gris et non coupé.
pub const MIN_GAP: f64 = 2.0;
/// Zoom sous lequel aucun nom n'est écrit.
pub const NAMES_FROM: f64 = 0.34;
/// Plus petit zoom.
pub const MIN_ZOOM: f64 = 0.01;
/// Plus grand zoom.
pub const MAX_ZOOM: f64 = 4.0;
/// Côté à l'écran sous lequel un dessin n'est plus qu'un carré de sa couleur.
pub const SIMPLE_BELOW: f64 = 16.0;
/// Côté de ce carré, en part de celui du dessin : un peu plus petit, pour laisser voir les câbles.
const SQUARE: f64 = 0.8;
/// Plus petit côté de ce carré, en pixels d'écran.
const MIN_SQUARE: f64 = 2.0;
/// Hauteur du fond d'un nom, pour une taille de 1.
const NAME_HEIGHT: f64 = 1.4;
/// Place de la ligne d'écriture sous le haut du fond, pour une taille de 1.
const NAME_BASELINE: f64 = 1.05;
/// Marge du fond de chaque côté du texte, pour une taille de 1.
const NAME_MARGIN: f64 = 0.25;

/// La place d'un nom à l'écran. L'écran, les images et le clic suivent la même.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Name {
    /// Taille du texte.
    pub size: f64,
    /// Le fond, marges comprises. Le texte est centré dans sa largeur.
    pub place: Rect,
    /// Hauteur de la ligne d'écriture.
    pub baseline: f64,
}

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

    /// Un rectangle du plan, vu à l'écran.
    pub fn rect_to_screen(&self, rect: &Rect) -> Rect {
        Rect::from_points(self.to_screen(rect.min), self.to_screen(rect.max))
    }

    /// Côté du carré de couleur qui remplace un dessin de côté `side` ; `None` si le dessin se voit.
    pub fn square_side(&self, side: f64) -> Option<f64> {
        let side = side * self.zoom;
        (side < SIMPLE_BELOW).then(|| (side * SQUARE).max(MIN_SQUARE))
    }

    /// La place d'un nom, ou `None` si le zoom le masque. `width` : sa largeur pour une taille de 1.
    pub fn name(&self, top: Point, width: f64, size: f64) -> Option<Name> {
        let size = self.text_size(size)?;
        let top = self.to_screen(top);
        let half = (width / 2.0 + NAME_MARGIN) * size;
        Some(Name {
            size,
            place: Rect::from_points(
                Point::new(top.x - half, top.y),
                Point::new(top.x + half, top.y + NAME_HEIGHT * size),
            ),
            baseline: top.y + NAME_BASELINE * size,
        })
    }

    /// Les tirets d'un trait à l'écran ; `None` s'il est continu, ou si ses vides ne se verraient pas.
    pub fn dash(&self, stroke: &Stroke) -> Option<Dashing> {
        let floor = MIN_STROKE / stroke.width;
        let [_, gap, _, last] = stroke.dash?;
        if gap.max(last) * self.zoom.max(floor) < MIN_GAP {
            return None;
        }
        // De loin, l'épaisseur du trait ne diminue plus. Les tirets ne diminuent plus non plus, mais par doublements :
        // entre deux, ils suivent le zoom et restent collés au plan. Sinon, ils glisseraient à chaque image.
        let double = (floor / self.zoom).log2().ceil().max(0.0).exp2();
        Some(Dashing {
            lengths: stroke.dash?.map(|length| length * self.zoom * double),
            flat: stroke.flat_dashes(),
        })
    }

    /// Comment un trait de cette épaisseur se pose sur les pixels.
    pub fn pen(&self, width: f64) -> Pen {
        Pen {
            scale: self.zoom,
            offset: Point::new(self.origin.x * self.zoom, self.origin.y * self.zoom),
            width: self.stroke_width(width),
            extra: 0.0,
        }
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
    fn un_nom_a_sa_marge_et_sa_ligne_d_ecriture() {
        let view = |zoom| View {
            zoom,
            origin: Point::new(10.0, 20.0),
        };
        let name = view(2.0).name(Point::new(60.0, 70.0), 3.0, 14.0).unwrap();
        assert_eq!(name.size, 28.0);
        assert_eq!(name.place.center().x, 100.0);
        // La largeur du texte et un quart de sa taille de chaque côté.
        assert_eq!(name.place.width(), 28.0 * 3.5);
        assert!((name.place.height() - 28.0 * 1.4).abs() < 1e-9);
        assert!((name.baseline - name.place.min.y - 28.0 * 1.05).abs() < 1e-9);
        assert_eq!(view(0.3).name(Point::default(), 3.0, 14.0), None);
    }

    #[test]
    fn la_portee_d_un_nom_couvre_sa_place_a_tous_les_zooms() {
        let top = Point::new(300.0, 40.0);
        let item = Item::name("a".into(), top, "SW-Étage-1".into(), 14.0, Token::Text);
        let reach = item.reach().expand(1e-9);
        for zoom in [NAMES_FROM, 0.5, 0.86, 1.0, 4.0] {
            let view = View {
                zoom,
                origin: Point::default(),
            };
            let place = item.on_screen(&view).unwrap();
            assert!(reach.contains(view.to_plan(place.min)) && reach.contains(view.to_plan(place.max)));
        }
    }

    #[test]
    fn des_tirets_trop_serres_deviennent_un_trait_continu() {
        let dash = |zoom, width, dash| {
            let view = View {
                zoom,
                origin: Point::default(),
            };
            view.dash(&Stroke {
                token: Token::Fiber,
                width,
                dash: Some(dash),
            })
        };
        let rope = [14.0, 3.0, 14.0, 3.0];
        let dash = |zoom, width, lengths| dash(zoom, width, lengths).map(|dash| dash.lengths);
        assert_eq!(dash(1.0, 3.5, rope), Some(rope));
        assert_eq!(dash(0.5, 3.5, rope), None);
        // Des pointillés larges restent des pointillés, même de très loin.
        let dots = [1.0, 6.0, 1.0, 6.0];
        let scaled = |scale| Some(dots.map(|length| length * scale));
        assert_eq!(dash(0.5, 2.0, dots), scaled(0.5));
        // Ils y sont 64, 2 ou 1 fois plus longs que ne le voudrait le zoom : de quoi se lire, sans plus.
        assert_eq!(dash(0.01, 2.0, dots), scaled(0.64));
        assert_eq!(dash(0.3, 2.0, dots), scaled(0.6));
        assert_eq!(dash(0.7, 2.0, dots), scaled(0.7));
    }

    #[test]
    fn un_petit_dessin_devient_un_carre_qui_se_voit_toujours() {
        let side = |zoom| {
            View {
                zoom,
                origin: Point::default(),
            }
            .square_side(64.0)
        };
        assert_eq!(side(0.25), None);
        assert!((side(0.2).unwrap() - 10.24).abs() < 1e-9);
        assert_eq!(side(MIN_ZOOM), Some(MIN_SQUARE));
    }

    #[test]
    fn deux_rectangles_qui_se_touchent_se_croisent() {
        let a = Rect::square(Point::new(0.0, 0.0), 10.0);
        assert!(a.intersects(&Rect::square(Point::new(10.0, 0.0), 10.0)));
        assert!(!a.intersects(&Rect::square(Point::new(10.1, 0.0), 10.0)));
    }
}
