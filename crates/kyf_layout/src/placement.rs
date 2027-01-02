//! La place de chaque texte du plan, choisie une fois pour tous les zooms.
//!
//! Une étiquette a une ancre fixe et une plage de zoom. De plus près, sa place dans le plan rétrécit vers son ancre :
//! il suffit donc de contrôler deux étiquettes au zoom où la seconde apparaît. On les pose palier après palier, du plus
//! loin au plus près : ce qui est posé reste, ce qui attend réessaie. Aucun texte n'en touche un autre.
//!
//! Les noms passent d'abord, puis les adresses, les VLAN et les ports : une étiquette évite aussi celles d'un rang plus
//! haut qui n'apparaissent que de plus près. Ce qui n'a pas trouvé sa place se lit au survol : [`Labels::reveal`].

mod along;
mod board;
mod cables;
mod curve;
mod names;

#[cfg(test)]
mod tests;

pub(crate) use board::{Board, crosses, touch};

use crate::Layout;
use crate::areas::Grounds;
use crate::labels::{Signs, cable_labels_of, device_label};
use board::MAX_WORK;
use cables::CableText;
use kyf_model::{Document, ObjectId};
use kyf_scene::exit::Exit;
use kyf_scene::label::{Label, Owner, Side};
use kyf_scene::{NAMES_FROM, Token};
use names::Name;
use std::collections::HashSet;
use std::sync::Arc;

/// Les zooms où ce qui attend réessaie.
pub(crate) const STEPS: [f64; 12] = [0.34, 0.40, 0.47, 0.55, 0.64, 0.74, 0.85, 1.0, 1.22, 1.5, 2.0, 2.8];
/// Zoom à partir duquel les adresses s'écrivent sans leur masque, et les VLAN sans leur mode.
pub const ADDRESSES_FROM: f64 = 0.55;
/// Zoom à partir duquel ils s'écrivent en entier.
pub const DETAILS_FROM: f64 = 0.85;
/// Zoom à partir duquel les ports et les débits s'écrivent.
pub const PORTS_FROM: f64 = 1.5;
/// Étiquettes révélées à la fois, au plus.
const MAX_REVEALED: usize = 64;

/// Les textes à écrire. Ce qui manque ne s'écrit pas ; les noms s'écrivent toujours.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Texts {
    /// L'adresse de chaque équipement, avec son masque : « 10.0.99.12/24 ». Même ordre que [`Document::devices`].
    pub addresses: Vec<Option<Arc<str>>>,
    /// Vrai si les câbles disent leurs VLAN, leurs ports et leurs débits.
    pub cables: bool,
    /// Ce que chaque câble dit du VLAN que l'on suit, à la place de tous ses VLAN. `None` : on n'en suit aucun.
    pub signs: Option<Arc<Signs>>,
    /// Les relations dont le fichier dit une sorte que cette version ne connaît pas : leur mot le dit, et elles n'ont pas de flèche.
    pub newer: Arc<HashSet<ObjectId>>,
}

impl Texts {
    /// Tous ceux que donne le document.
    pub fn of(document: &Document) -> Self {
        let address = |device| device_label(document, device).address.map(Arc::from);
        Self {
            addresses: document.devices().iter().map(address).collect(),
            cables: true,
            signs: None,
            newer: Arc::default(),
        }
    }
}

/// Ce dont parle une étiquette.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Speaker {
    /// Un équipement, par son rang dans [`Document::devices`].
    Device(usize),
    /// Un câble, par son rang dans [`Document::links`] ; le premier de son agrégat.
    Cable(usize),
    /// Plusieurs câbles parallèles, par leur rang dans [`Labels::sets`].
    Cables(usize),
}

/// Ce qu'il faut révéler.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Wanted {
    /// L'équipement choisi. Son nom passe avant tout le reste et n'en dépend pas : il ne bouge pas quand le survol change.
    pub chosen: Option<usize>,
    /// Le côté et le décalage où ce nom est déjà révélé.
    pub held: Option<(Side, f64)>,
    /// Des équipements, par leur rang. Seul leur nom se révèle, avec son adresse.
    pub devices: Vec<usize>,
    /// Combien des premiers s'écrivent quoi qu'il arrive, même par-dessus un autre, comme l'équipement choisi.
    pub always: usize,
    /// Des câbles, par leur rang dans [`Document::links`].
    pub cables: Vec<usize>,
}

/// Les étiquettes d'un document : celles qui ont leur place, et celles qui attendent.
pub struct Labels {
    board: Board,
    /// Ce qu'écrit chaque équipement.
    names: Vec<Option<Name>>,
    texts: Vec<CableText>,
    /// Pour chaque câble, les textes qui parlent de lui : rang du câble dans le document, rang du texte. Triés.
    speaks: Vec<(usize, usize)>,
    sets: Vec<Vec<usize>>,
    grounds: Grounds,
}

impl Labels {
    /// Les zones qui sont dessous.
    pub(crate) fn lies_on(&mut self, grounds: Grounds) {
        self.grounds = grounds;
    }

    /// Les couleurs des zones sous cette étiquette.
    pub(crate) fn under(&mut self, label: &Label) -> Arc<[Token]> {
        self.grounds.under(label)
    }

    /// Des câbles parallèles qui partagent une étiquette : leurs rangs dans [`Document::links`]. Voir
    /// [`Speaker::Cables`].
    pub fn sets(&self) -> &[Vec<usize>] {
        &self.sets
    }

    /// Ce qu'une relation doit éviter.
    pub(crate) fn board(&self) -> &Board {
        &self.board
    }

    pub(crate) fn board_mut(&mut self) -> &mut Board {
        &mut self.board
    }

    /// L'identifiant de ce dont parle une étiquette ; celui du premier, pour plusieurs câbles.
    pub fn object<'a>(&self, speaker: Speaker, document: &'a Document) -> Option<&'a str> {
        let cable = |rank: usize| document.links().get(rank).map(|link| link.id.as_str());
        match speaker {
            Speaker::Device(rank) => document.devices().get(rank).map(|device| device.id.as_str()),
            Speaker::Cable(rank) => cable(rank),
            Speaker::Cables(set) => cable(*self.sets.get(set)?.first()?),
        }
    }

    /// Vrai si un titre qui prend cette place du plan, à ce zoom, y cacherait un équipement, un renvoi ou une étiquette.
    pub(crate) fn hides(&mut self, zone: &kyf_scene::Rect, zoom: f64) -> bool {
        self.board.on_any_device(zone, zoom) || self.board.on_written(zone, zoom, |_, _| true)
    }

    /// Vrai si des textes n'ont pas été essayés à tous les zooms, faute de temps : ils ne se lisent qu'au survol.
    pub fn is_partial(&self) -> bool {
        self.board.skipped()
    }

    /// Toutes les étiquettes qui ont leur place. Celles d'un même texte ont des plages de zoom qui se suivent.
    pub fn placed(&self) -> impl Iterator<Item = (Speaker, &Label)> {
        let names = self.names.iter().flatten().flat_map(|name| {
            let speaker = Speaker::Device(name.device());
            name.placed().map(move |number| (number, speaker))
        });
        let texts = self.texts.iter().flat_map(|text| text.placed.iter().copied());
        names
            .chain(texts)
            .map(|(number, speaker)| (speaker, self.board.label(number)))
            .filter(|(_, label)| label.from < label.until)
    }

    /// Les étiquettes de ces équipements et de ces câbles qui ne s'écrivent pas à ce zoom, à une place qui ne touche ni
    /// équipement, ni nom, ni étiquette de ces mêmes câbles. Une étiquette qui n'en a aucune manque.
    ///
    /// Elles valent pour ce zoom et de plus près, jusqu'à la prochaine demande.
    pub fn reveal(&mut self, wanted: &Wanted, zoom: f64) -> Vec<(Label, Speaker)> {
        let mut found = Vec::new();
        if zoom < NAMES_FROM {
            return found;
        }
        let texts = self.texts_of(&wanted.cables);
        // Les étiquettes déjà écrites de ce qui est montré : elles restent.
        let mut kept: Vec<usize> = texts
            .iter()
            .flat_map(|text| self.texts[*text].placed.iter().map(|(number, _)| *number))
            .collect();
        kept.sort_unstable();
        let devices = wanted.devices.iter().enumerate();
        let devices = devices.map(|(order, rank)| (*rank, order < wanted.always, None, kept.as_slice()));
        // Le nom choisi peut couvrir une étiquette de câble : sinon, il dépendrait de ce qui est survolé.
        let chosen = wanted.chosen.map(|rank| (rank, true, wanted.held, &[][..]));
        for (rank, always, held, kept) in chosen.into_iter().chain(devices) {
            if let Some(Some(name)) = self.names.get(rank)
                && found.len() < MAX_REVEALED
                && let Some(label) = name.reveal(
                    &mut self.board,
                    zoom,
                    always,
                    held,
                    |back| touches(&found, back, zoom),
                    kept,
                )
            {
                found.push((label, Speaker::Device(rank)));
            }
        }
        for text in texts {
            if found.len() >= MAX_REVEALED {
                break;
            }
            self.texts[text].reveal(&mut self.board, zoom, &mut found, |board, back, found| {
                !touches(found, back, zoom)
                    && !board.on_written(back, zoom, |number, label| {
                        label.owner == Owner::Device || kept.binary_search(&number).is_ok()
                    })
            });
        }
        found.truncate(MAX_REVEALED);
        for (label, _) in &mut found {
            label.ground = self.grounds.under(label);
        }
        found
    }

    /// Les textes qui parlent de ces câbles, chacun une fois, dans l'ordre du document.
    fn texts_of(&self, cables: &[usize]) -> Vec<usize> {
        let mut texts: Vec<usize> = cables
            .iter()
            .flat_map(|cable| {
                let start = self.speaks.partition_point(|(other, _)| other < cable);
                let own = self.speaks[start..].iter();
                own.take_while(move |(other, _)| other == cable)
                    .map(|(_, text)| *text)
            })
            .collect();
        texts.sort_unstable();
        texts.dedup();
        texts
    }
}

/// Vrai si ce fond touche une étiquette déjà révélée.
fn touches(found: &[(Label, Speaker)], back: &kyf_scene::Rect, zoom: f64) -> bool {
    let back = back.expand(1.0 / zoom);
    found.iter().any(|(label, _)| label.area(zoom).intersects(&back))
}

/// Place les étiquettes d'un document tracé. `exits` : ses renvois, qu'aucune ne touche.
pub fn place(document: &Document, layout: &Layout, exits: &[Exit], texts: &Texts) -> Labels {
    place_with(document, layout, exits, texts, MAX_WORK)
}

/// Câbles à partir desquels les textes se préparent à côté, pendant que les noms trouvent leur place.
const MANY: usize = 400;

/// Fait les deux à la fois. Sans second fil, l'un après l'autre.
fn together<A: Send, B>(aside: &(impl Fn() -> A + Sync), here: impl FnOnce() -> B) -> (A, B) {
    std::thread::scope(|scope| {
        let thread = std::thread::Builder::new().spawn_scoped(scope, aside);
        let here = here();
        let done = thread.ok().and_then(|thread| thread.join().ok());
        (done.unwrap_or_else(aside), here)
    })
}

fn place_with(document: &Document, layout: &Layout, exits: &[Exit], texts: &Texts, work: usize) -> Labels {
    let names = || {
        let mut board = Board::new(document, &layout.cables, exits, work);
        (names::place(document, texts, &mut board), board)
    };
    let written = || {
        if texts.cables {
            written(document, layout, texts.signs.as_deref())
        } else {
            Written::default()
        }
    };
    let (written, (names, mut board)) = if layout.cables.len() < MANY {
        (written(), names())
    } else {
        together(&written, names)
    };
    let Written {
        mut texts,
        sets,
        family,
    } = written;
    board.share(family);
    cables::place(&mut texts, &mut board);
    let mut speaks: Vec<(usize, usize)> = Vec::new();
    for (rank, text) in texts.iter().enumerate() {
        for speaker in text.speakers() {
            match speaker {
                Speaker::Cable(cable) => speaks.push((cable, rank)),
                Speaker::Cables(set) => speaks.extend(sets[set].iter().map(|cable| (*cable, rank))),
                Speaker::Device(_) => {}
            }
        }
    }
    speaks.sort_unstable();
    speaks.dedup();
    Labels {
        board,
        names,
        texts,
        speaks,
        sets,
        grounds: Grounds::default(),
    }
}

/// Ce qu'écrivent les câbles.
#[derive(Default)]
struct Written {
    texts: Vec<CableText>,
    /// Les câbles qui partagent une étiquette.
    sets: Vec<Vec<usize>>,
    /// À qui est chaque câble : [`Board::share`].
    family: Vec<u32>,
}

fn written(document: &Document, layout: &Layout, signs: Option<&Signs>) -> Written {
    let mut sets: Vec<Vec<usize>> = Vec::new();
    let labels = cable_labels_of(document, layout, signs);
    let texts = cables::texts(layout, &labels, |cable, others| {
        if others.len() < 2 {
            return Speaker::Cable(layout.cables[cable].bundle);
        }
        let set: Vec<usize> = others.iter().map(|other| layout.cables[*other].link).collect();
        // Les deux bouts d'un groupe, et souvent ses VLAN, parlent des mêmes câbles.
        let last = sets.len().saturating_sub(3);
        let known = sets.iter().skip(last).position(|other| *other == set);
        Speaker::Cables(known.map_or_else(
            || {
                sets.push(set);
                sets.len() - 1
            },
            |rank| last + rank,
        ))
    });
    Written {
        texts,
        sets,
        family: cables::families(layout, &labels),
    }
}
