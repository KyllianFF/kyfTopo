//! Les cellules d'une page : ce que le fichier dit de chaque forme et de chaque trait, et où elles sont vraiment.

use super::shapes::Look;
use kyf_model::Position;
use roxmltree::Node;
use std::collections::HashMap;

/// Au-delà, un nombre est ramené ici : aucune somme ne déborde.
const FAR: f64 = 10_000_000.0;

/// Un style draw.io : `shape=image;html=1;`. Le dernier écrit l'emporte.
#[derive(Clone, Debug, Default)]
pub struct Style<'a>(pub &'a str);

impl<'a> Style<'a> {
    /// La valeur d'une clé.
    pub fn get(&self, key: &str) -> Option<&'a str> {
        let mut parts = self.0.split(';').filter_map(|part| part.split_once('='));
        let own = parts.rfind(|(own, _)| own.trim() == key);
        own.map(|(_, value)| value.trim())
    }

    /// Vrai si la clé vaut 1.
    pub fn is_on(&self, key: &str) -> bool {
        self.get(key) == Some("1")
    }

    /// Les mots sans valeur, comme `text` ou `ellipse`.
    pub fn words(&self) -> impl Iterator<Item = &'a str> {
        let words = self.0.split(';').filter(|part| !part.contains('='));
        words.map(str::trim).filter(|word| !word.is_empty())
    }

    /// Vrai si ce mot y est.
    pub fn has(&self, word: &str) -> bool {
        self.words().any(|own| own == word)
    }
}

/// Un rectangle du plan : son coin, puis sa taille.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Area {
    /// Son coin en haut à gauche.
    pub corner: Position,
    /// Sa largeur.
    pub width: f64,
    /// Sa hauteur.
    pub height: f64,
}

impl Area {
    pub(super) fn center(&self) -> Position {
        Position {
            x: self.corner.x + self.width / 2.0,
            y: self.corner.y + self.height / 2.0,
        }
    }

    /// Vrai si `other` tient tout entier dedans, et n'est pas le même.
    pub(super) fn encloses(&self, other: &Self) -> bool {
        self != other
            && self.corner.x <= other.corner.x
            && self.corner.y <= other.corner.y
            && self.corner.x + self.width >= other.corner.x + other.width
            && self.corner.y + self.height >= other.corner.y + other.height
    }

    /// Vrai si le point est dedans, ou à moins de `margin`.
    pub(super) fn has(&self, point: Position, margin: f64) -> bool {
        (self.corner.x - margin..=self.corner.x + self.width + margin).contains(&point.x)
            && (self.corner.y - margin..=self.corner.y + self.height + margin).contains(&point.y)
    }
}

/// Ce qu'est une cellule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sort {
    /// Une forme.
    Vertex,
    /// Un trait.
    Edge,
    /// Un calque, ou la racine.
    Layer,
}

/// Ce qu'est une forme, quand un autre lecteur l'a déjà décidé.
#[derive(Clone, Debug)]
pub struct Given<'a> {
    pub look: Look,
    /// Le nom de la forme, pour le compte rendu.
    pub name: &'a str,
    /// Les noms des données à citer. Aucune n'a de sens pour ce lecteur, même si elle s'appelle « type ».
    pub data: &'a [String],
    /// Une image, un objet ou une plaque dont seul le texte sert : il peut nommer l'équipement où elle est. Elle n'en est jamais un.
    pub is_label: bool,
}

/// Une cellule, telle qu'elle est écrite.
#[derive(Clone, Debug)]
pub struct Cell<'a> {
    pub id: &'a str,
    parent: &'a str,
    pub sort: Sort,
    pub label: &'a str,
    pub style: Style<'a>,
    /// Les cellules où un trait est collé.
    pub ends: [Option<&'a str>; 2],
    /// Les bouts d'un trait qui ne sont pas collés.
    pub points: [Option<Position>; 2],
    pub waypoints: Vec<Position>,
    pub x: f64,
    y: f64,
    width: f64,
    height: f64,
    /// Sa place est une part de son parent.
    pub is_relative: bool,
    offset: Position,
    pub is_visible: bool,
    pub is_collapsed: bool,
    /// Les données ajoutées par l'auteur, et le lien.
    pub data: Vec<(&'a str, &'a str)>,
    /// Son étiquette peut citer ses données, comme `%nom%`.
    pub has_placeholders: bool,
    /// Un de ses nombres ne se lit pas, ou est démesuré.
    pub is_wrong: bool,
    /// `None` pour draw.io. Sinon, sa place et ses points sont déjà ceux du plan, quel que soit son parent.
    pub given: Option<Given<'a>>,
}

/// Un nombre du fichier. Absent, il vaut zéro.
fn number(node: Option<Node>, name: &str, is_wrong: &mut bool) -> f64 {
    let Some(text) = node.and_then(|node| node.attribute(name)) else {
        return 0.0;
    };
    let read = text.trim().parse::<f64>().ok().filter(|value| value.is_finite());
    let kept = read.unwrap_or_default().clamp(-FAR, FAR);
    *is_wrong |= read != Some(kept);
    kept
}

impl<'a> Cell<'a> {
    /// Lit un enfant de `root` : une cellule, ou l'objet qui en enveloppe une. `None` si ce n'est ni l'un ni l'autre.
    fn read(node: Node<'a, '_>) -> Option<Self> {
        let is_cell = |node: &Node| node.has_tag_name("mxCell");
        let (cell, wrap) = if is_cell(&node) {
            (node, None)
        } else {
            (node.children().find(is_cell)?, Some(node))
        };
        let text = |name: &str| cell.attribute(name).unwrap_or_default();
        let geometry = cell.children().find(|node| node.has_tag_name("mxGeometry"));
        let mut is_wrong = false;
        let mut place = |node: Option<Node>| Position {
            x: number(node, "x", &mut is_wrong),
            y: number(node, "y", &mut is_wrong),
        };
        let inside = || geometry.into_iter().flat_map(|geometry| geometry.children());
        let named = |role: &str| inside().find(|node| node.attribute("as") == Some(role));
        let waypoints = named("points").into_iter().flat_map(|list| list.children());
        let waypoints = waypoints.filter(|node| node.has_tag_name("mxPoint"));
        let waypoints = waypoints.map(|node| place(Some(node))).collect();
        let points = ["sourcePoint", "targetPoint"].map(|role| named(role).map(|node| place(Some(node))));
        let offset = place(named("offset"));
        let Position { x, y } = place(geometry);
        let [width, height] = ["width", "height"].map(|name| number(geometry, name, &mut is_wrong).max(0.0));
        // Le nom, l'identifiant et le réglage des repères ne sont pas des données.
        let own = ["id", "label", "placeholders"];
        let data = wrap.into_iter().flat_map(|node| node.attributes());
        let data = data.map(|one| (one.name(), one.value()));
        let end = |name: &str| cell.attribute(name).filter(|id| !id.is_empty());
        Some(Self {
            id: wrap.and_then(|node| node.attribute("id")).unwrap_or(text("id")),
            parent: text("parent"),
            sort: if text("edge") == "1" {
                Sort::Edge
            } else if text("vertex") == "1" {
                Sort::Vertex
            } else {
                Sort::Layer
            },
            label: match wrap {
                Some(node) => node.attribute("label").unwrap_or_default(),
                None => text("value"),
            },
            style: Style(text("style")),
            ends: [end("source"), end("target")],
            points,
            waypoints,
            x,
            y,
            width,
            height,
            is_relative: geometry.and_then(|node| node.attribute("relative")) == Some("1"),
            offset,
            is_visible: text("visible") != "0",
            is_collapsed: text("collapsed") == "1",
            has_placeholders: wrap.and_then(|node| node.attribute("placeholders")) == Some("1"),
            data: data.filter(|(name, _)| !own.contains(name)).collect(),
            is_wrong,
            given: None,
        })
    }

    /// Une forme ou un trait d'un autre logiciel, à sa place sur le plan.
    pub fn given(id: &'a str, parent: &'a str, sort: Sort, area: Area, given: Given<'a>) -> Self {
        Self {
            id,
            parent,
            sort,
            label: "",
            style: Style::default(),
            ends: [None; 2],
            points: [None; 2],
            waypoints: Vec::new(),
            x: area.corner.x,
            y: area.corner.y,
            width: area.width,
            height: area.height,
            is_relative: false,
            offset: Position::default(),
            is_visible: true,
            is_collapsed: false,
            data: Vec::new(),
            has_placeholders: false,
            is_wrong: false,
            given: Some(given),
        }
    }

    /// La valeur d'une donnée.
    pub fn data(&self, name: &str) -> Option<&'a str> {
        let own = self.data.iter().find(|(own, _)| own.eq_ignore_ascii_case(name));
        own.map(|(_, value)| value.trim())
            .filter(|value| !value.is_empty())
    }
}

/// Ce que les parents d'une cellule disent d'elle.
#[derive(Clone, Copy, Debug, Default)]
pub struct Placed {
    /// Le rang de son parent.
    pub parent: Option<usize>,
    /// La place d'une forme sur le plan. Pour un trait : le point d'où se comptent les siens, sans taille.
    pub area: Area,
    /// Elle ou un de ses parents est caché.
    pub is_hidden: bool,
    /// Ses parents tournent en rond.
    pub is_lost: bool,
}

/// Les cellules d'une page.
pub struct Cells<'a> {
    pub all: Vec<Cell<'a>>,
    pub placed: Vec<Placed>,
    /// Les rangs, un parent toujours avant ses enfants.
    pub order: Vec<usize>,
    index: HashMap<&'a str, usize>,
    /// Ce qui n'est pas une cellule.
    pub strangers: usize,
}

impl<'a> Cells<'a> {
    pub fn read(root: Node<'a, '_>) -> Self {
        let nodes = root.children().filter(Node::is_element);
        let mut strangers = 0;
        let mut all = Vec::new();
        for node in nodes {
            match Cell::read(node) {
                Some(cell) => all.push(cell),
                None => strangers += 1,
            }
        }
        Self::new(all, strangers)
    }

    /// Range des cellules. `strangers` : ce qui n'en est pas.
    pub fn new(all: Vec<Cell<'a>>, strangers: usize) -> Self {
        let mut index = HashMap::with_capacity(all.len());
        for (rank, cell) in all.iter().enumerate() {
            // Un identifiant en double désigne la première. Les autres restent sur le plan. Une cellule sans identifiant n'est le parent
            // de personne : sans quoi toutes celles qui n'ont pas de parent, dont la racine, seraient rangées dedans.
            if !cell.id.is_empty() {
                index.entry(cell.id).or_insert(rank);
            }
        }
        let mut cells = Self {
            placed: vec![Placed::default(); all.len()],
            order: Vec::with_capacity(all.len()),
            all,
            index,
            strangers,
        };
        cells.place();
        cells
    }

    pub fn find(&self, id: &str) -> Option<usize> {
        self.index.get(id).copied()
    }

    /// Range chaque cellule après son parent, sans récursion : une chaîne de parents peut avoir la longueur du fichier.
    fn place(&mut self) {
        #[derive(Clone, Copy, PartialEq)]
        enum Step {
            New,
            Climbing,
            Done,
        }
        let mut steps = vec![Step::New; self.all.len()];
        let mut climb = Vec::new();
        for start in 0..self.all.len() {
            let mut next = Some(start);
            let mut is_loop = false;
            while let Some(rank) = next.filter(|rank| steps[*rank] != Step::Done) {
                if steps[rank] == Step::Climbing {
                    is_loop = true;
                    break;
                }
                steps[rank] = Step::Climbing;
                climb.push(rank);
                next = self.find(self.all[rank].parent);
            }
            while let Some(rank) = climb.pop() {
                self.placed[rank] = self.place_one(rank, is_loop);
                steps[rank] = Step::Done;
                self.order.push(rank);
            }
        }
    }

    fn place_one(&self, rank: usize, is_loop: bool) -> Placed {
        let cell = &self.all[rank];
        let parent = self.find(cell.parent).filter(|_| !is_loop);
        let above = parent.map(|parent| (&self.all[parent], self.placed[parent]));
        let mut corner = Position { x: cell.x, y: cell.y };
        let (mut is_hidden, mut is_lost) = (!cell.is_visible, is_loop);
        if let Some((parent, placed)) = above {
            is_hidden |= placed.is_hidden;
            is_lost |= placed.is_lost;
            if cell.is_relative && parent.sort == Sort::Vertex {
                corner.x = cell.x * placed.area.width + cell.offset.x;
                corner.y = cell.y * placed.area.height + cell.offset.y;
            }
            if cell.sort == Sort::Edge {
                corner = Position::default();
            }
            if cell.given.is_none() {
                corner.x += placed.area.corner.x;
                corner.y += placed.area.corner.y;
            }
        } else if cell.sort == Sort::Edge {
            corner = Position::default();
        }
        Placed {
            parent,
            area: match cell.sort {
                Sort::Layer => Area::default(),
                Sort::Edge => Area {
                    corner,
                    ..Area::default()
                },
                Sort::Vertex => Area {
                    corner,
                    width: cell.width,
                    height: cell.height,
                },
            },
            is_hidden,
            is_lost,
        }
    }
}
