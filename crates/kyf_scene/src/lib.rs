//! La scène : ce qui se dessine, sans dire avec quoi.
//!
//! L'écran et les images lisent la même scène avec les mêmes règles de taille et de détail. Elle est exprimée
//! dans l'unité du plan (le pixel à 100 %) et ne dépend pas du zoom : [`View`] fait le passage à l'écran.

pub mod area;
pub mod exit;
pub mod font;
pub mod label;
pub mod note;
pub mod pale;
pub mod path;
pub mod relation;
pub mod sign;
pub mod theme;

use area::{AreaFrame, AreaTitle};
use exit::Exit;
use label::Label;
use note::NoteFrame;
use path::{Ellipse, Path, Pen};
use sign::Mark;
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
    /// Fond d'une note.
    Surface,
    /// Son bord.
    Border,
    /// Fond d'une note où l'on s'arrête.
    Notice,
    /// Quadrillage.
    Grid,
    /// Texte principal.
    Text,
    /// Texte second : les adresses.
    Second,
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
    /// Ce qui demande que l'on s'y arrête : un équipement en maintenance, le bord d'une étiquette et son triangle.
    Warning,
    /// Ne marche pas : hors service.
    Alert,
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
        /// Le signe de son statut, s'il en a un.
        mark: Option<Mark>,
    },
    /// Un texte et son fond de la couleur du plan : aucun câble ne le traverse.
    Label(Label),
    /// Un câble qui continue sur une autre page : son trait, et le cadre qui dit où.
    Exit(Box<Exit>),
    /// Le cadre d'une zone, derrière tout le reste.
    Area(AreaFrame),
    /// Le titre d'une zone : aucun câble ne le traverse, et il ne cache aucun nom.
    Title(Box<AreaTitle>),
    /// Un texte ou une note, au-dessus des câbles et sous les équipements.
    Note(Box<NoteFrame>),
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

    /// Une étiquette. Si elle ne s'écrit pas à 100 %, sa place est celle du zoom le plus proche où elle s'écrit.
    pub fn label(object: Arc<str>, label: Label) -> Self {
        let zoom = label.from.max(label.until.min(1.0));
        Self {
            object,
            bounds: label.zone(zoom),
            shape: Shape::Label(label),
        }
    }

    /// Un renvoi, et l'équipement d'où il part.
    pub fn exit(device: Arc<str>, exit: Exit) -> Self {
        Self {
            object: device,
            bounds: View::default().exit(&exit, true).bounds(&View::default()),
            shape: Shape::Exit(Box::new(exit)),
        }
    }

    /// Le cadre d'une zone.
    pub fn area(object: Arc<str>, frame: AreaFrame) -> Self {
        Self {
            object,
            bounds: frame.rect.expand(area::LINE / 2.0),
            shape: Shape::Area(frame),
        }
    }

    /// Le titre d'une zone.
    pub fn title(object: Arc<str>, title: AreaTitle) -> Self {
        let zoom = title.from.clamp(1.0, MAX_ZOOM);
        Self {
            object,
            bounds: title.zone(zoom, title.is_inside(zoom)),
            shape: Shape::Title(Box::new(title)),
        }
    }

    /// Un texte ou une note.
    pub fn note(object: Arc<str>, note: NoteFrame) -> Self {
        Self {
            object,
            bounds: note.rect,
            shape: Shape::Note(Box::new(note)),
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
            Shape::Label(label) => view
                .label(label)
                .map(|placed| placed.stack.unwrap_or(placed.place)),
            Shape::Exit(exit) => Some(view.exit(exit, true).bounds(view)),
            Shape::Area(frame) => Some(view.area(frame).0.expand(area::LINE)),
            Shape::Title(title) => view.title(title, true).map(|placed| placed.place),
            Shape::Note(note) => Some(view.rect_to_screen(&note.rect)),
        }
    }

    /// La même, avec le signe d'un équipement. Un clic ne le compte pas.
    pub fn painted(&self, view: &View) -> Option<Rect> {
        let place = self.on_screen(view)?;
        let Shape::Icon {
            rect,
            mark: Some(mark),
            ..
        } = &self.shape
        else {
            return Some(place);
        };
        let mark = view.mark(mark, rect).and_then(|drawn| drawn.bounds());
        Some(mark.map_or(place, |mark| mark.union(&place)))
    }

    /// La plus grande place que l'élément prend dans le plan, tous zooms confondus.
    pub fn reach(&self) -> Rect {
        match &self.shape {
            // De plus près, elle reste dans la place qu'elle prend au premier zoom où elle s'écrit.
            Shape::Label(label) => label.zone(label.from.max(NAMES_FROM)).union(&self.bounds),
            Shape::Exit(exit) => exit.reach(0.0).union(&self.bounds),
            Shape::Title(title) => title.reach().union(&self.bounds),
            // De loin, son trait d'un pixel compte davantage dans le plan : les zones se cherchent à part.
            Shape::Path { .. }
            | Shape::Ring { .. }
            | Shape::Icon { .. }
            | Shape::Area(_)
            | Shape::Note(_) => self.bounds,
        }
    }
}

/// Tout ce qui se dessine.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scene {
    /// Du fond vers l'avant.
    pub items: Vec<Item>,
    /// Les relations, dans l'ordre du document. Elles se dessinent sur les zones, et sous tout le reste ; leurs mots, les derniers.
    pub relations: Vec<relation::Relation>,
}

impl Scene {
    /// Place occupée par tous les éléments à 100 % ; `None` si la scène est vide.
    pub fn bounds(&self) -> Option<Rect> {
        let relations = self.relations.iter().map(relation::Relation::bounds);
        self.items
            .iter()
            .map(|item| item.bounds)
            .chain(relations)
            .reduce(|all, one| all.union(&one))
    }

    /// Place occupée à l'écran par tous les éléments ; `None` si rien ne se voit.
    pub fn on_screen(&self, view: &View) -> Option<Rect> {
        let relations = self.relations.iter().flat_map(|own| {
            let word = own.word.as_ref().and_then(|word| view.label(word));
            let arc = view.relation(own).map(|placed| placed.bounds());
            arc.into_iter().chain(word.map(|word| word.place))
        });
        self.items
            .iter()
            .filter_map(|item| item.painted(view))
            .chain(relations)
            .reduce(|all, one| all.union(&one))
    }
}

/// Plus petite épaisseur d'un trait, en pixels d'écran.
pub const MIN_STROKE: f64 = 1.0;
/// Plus petit vide entre deux tirets, en pixels d'écran : plus court, le trait serait gris et non coupé.
pub const MIN_GAP: f64 = 2.0;
/// Zoom sous lequel aucun texte n'est écrit.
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
