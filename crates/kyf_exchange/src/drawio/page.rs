//! Une page, traduite en objets d'un schéma.
//!
//! D'abord ce qu'est chaque forme, puis où mènent les traits, puis les équipements, les câbles, les zones, les textes, et le compte de tout
//! ce qui reste.

use super::ImportError;
use super::cells::{Area, Cell, Cells, Sort};
use super::report::{Reason, Report};
use super::shapes::{self, Look};
use super::text::{self, CableText};
use crate::kyfrev::{known_medium, round};
use crate::to_drawio::{RELATIONS_LAYER, ZONES_LAYER, dash_pattern, legend_text};
use kyf_model::{
    Area as Zone, AreaShape, CableShape, Color, Counted, Device, DeviceSize, End, Extent, Interface,
    LineStyle, Link, MAX_ALL_INTERFACES, MAX_ALL_WAYPOINTS, MAX_AREA_NAME, MAX_COORDINATE, MAX_INTERFACES,
    MAX_NAME, MAX_NOTE, MAX_OBJECTS, MAX_SHORT_TEXT, MAX_VLANS, MAX_WAYPOINTS, Medium, Note, NoteKind,
    ObjectId, PortKind, PortNature, PortVlans, Position, Speed, Vlan, VlanId, fold, one_line, shorten,
};
use std::cell::{Cell as Remaining, RefCell};
use std::collections::{HashMap, HashSet};

/// À quelle distance d'une forme un bout de câble la touche.
const TOUCH: f64 = 5.0;
/// De combien une plaque dépasse, de chaque côté, l'équipement qu'elle entoure.
const PLATE: f64 = 1.0;
/// Une part de la longueur d'un câble, depuis son milieu, où une étiquette ne dit pas de quel bout elle parle.
const MIDDLE: f64 = 0.1;
/// Les formes de draw.io et de Visio qui sont un simple rectangle.
const RECTANGLES: [&str; 4] = ["rectangle", "rounded rectangle", "rectangle arrondi", "square"];
/// Les données où draw.io, kyfRev ou un auteur écrivent l'adresse d'un équipement.
const ADDRESS_DATA: [&str; 6] = [
    "ip",
    "adresse",
    "address",
    "ip_address",
    "management_ip",
    "mgmt_ip",
];
/// Celles où ils écrivent son nom, quand l'étiquette est vide.
const NAME_DATA: [&str; 3] = ["nom", "name", "hostname"];

/// Combien d'objets le fichier peut encore donner, toutes pages réunies.
pub struct Left {
    devices: usize,
    links: usize,
    areas: usize,
    notes: usize,
    ports: usize,
    points: usize,
    /// Comparaisons entre deux formes. Un vrai dessin en demande cent fois moins : ses formes ne sont pas toutes l'une sur l'autre.
    pub(super) compared: usize,
    /// Octets que les repères comme `%nom%` peuvent ajouter aux étiquettes : une donnée citée partout multiplierait le fichier par cent.
    replaced: usize,
    /// Lignes de toutes les étiquettes. Un vrai dessin en a cent fois moins.
    lines: usize,
}

impl Default for Left {
    fn default() -> Self {
        Self {
            devices: MAX_OBJECTS,
            links: MAX_OBJECTS,
            areas: MAX_OBJECTS,
            notes: MAX_OBJECTS,
            ports: MAX_ALL_INTERFACES,
            points: MAX_ALL_WAYPOINTS,
            compared: 1_000_000_000,
            replaced: 8 * 1024 * 1024,
            lines: 1_000_000,
        }
    }
}

/// Comparaisons entre deux questions à qui peut arrêter la lecture : une ou deux millisecondes.
const WATCH_EVERY: usize = 1_000_000;

/// Ce que coûte une ligne d'étiquette, en comparaisons.
const LINE: usize = 50;

/// Les comparaisons d'une page. Les compter les borne, et laisse l'utilisateur arrêter une page trop longue.
struct Work<'w> {
    left: Remaining<usize>,
    before_watch: Remaining<usize>,
    /// Rend faux pour arrêter.
    watch: RefCell<&'w mut dyn FnMut() -> bool>,
    is_stopped: Remaining<bool>,
}

impl Work<'_> {
    /// Vrai s'il reste de quoi comparer. Sinon la page sera refusée : inutile de continuer à chercher.
    fn goes_on(&self) -> bool {
        self.left.get() > 0
    }

    /// Retire des comparaisons à ce qui reste.
    fn spend(&self, count: usize) -> bool {
        self.left.set(self.left.get().saturating_sub(count));
        self.tell(count)
    }

    /// Demande de temps en temps s'il faut s'arrêter, d'après le travail fait.
    fn tell(&self, count: usize) -> bool {
        match self.before_watch.get().checked_sub(count) {
            Some(left) => self.before_watch.set(left),
            None if self.goes_on() => {
                self.before_watch.set(WATCH_EVERY);
                if !(self.watch.borrow_mut())() {
                    self.is_stopped.set(true);
                    self.left.set(0);
                }
            }
            None => {}
        }
        self.goes_on()
    }
}

/// Le type d'un équipement, et s'il est à confirmer.
#[derive(Clone, Copy)]
struct Kind {
    key: &'static str,
    is_unsure: bool,
}

/// Où mène un bout de câble.
#[derive(Clone)]
struct Reached {
    /// Le rang de la forme.
    shape: usize,
    /// Le port où il est collé, s'il se nomme.
    port: Option<String>,
    /// Ce qu'il a fallu supposer.
    doubt: Option<Reason>,
}

/// Ce qu'on sait d'un bout de câble.
#[derive(Default)]
struct Plug {
    port: Option<String>,
    address: Option<String>,
    vlans: Option<PortVlans>,
}

/// Un câble dont les deux bouts mènent quelque part.
struct Cable {
    cell: usize,
    ends: [Reached; 2],
}

/// Une page lue. Ses objets ne disent pas encore leur page, et chaque câble dit sa forme.
pub struct Read {
    pub name: String,
    pub devices: Vec<Device>,
    pub links: Vec<Link>,
    pub vlans: Vec<Vlan>,
    pub areas: Vec<Zone>,
    pub notes: Vec<Note>,
    pub report: Report,
}

/// Traduit une page. `number` : son rang dans le fichier, à partir de 1. `shapes` compte ce qui est lu. `watch` est appelé pendant les
/// longues comparaisons ; s'il rend faux, la lecture s'arrête.
pub fn read(
    model: roxmltree::Node,
    number: usize,
    name: String,
    left: &mut Left,
    shapes: &mut usize,
    watch: &mut dyn FnMut() -> bool,
) -> Result<Read, ImportError> {
    let cells = super::cells(model).ok_or(ImportError::BrokenPage(number))?;
    let background = model.attribute("backgroundImage");
    let has_background = background.is_some_and(|image| !image.is_empty());
    let count = |report: &mut Report| report.add_count(Reason::Picture, usize::from(has_background));
    read_cells(cells, number, name, count, left, shapes, watch)
}

/// Traduit les cellules d'une page, de draw.io ou d'un autre logiciel. `count` ajoute au compte rendu ce qu'elles ne disent pas.
pub fn read_cells(
    cells: Cells,
    number: usize,
    name: String,
    count: impl FnOnce(&mut Report),
    left: &mut Left,
    shapes: &mut usize,
    watch: &mut dyn FnMut() -> bool,
) -> Result<Read, ImportError> {
    *shapes += cells.all.iter().filter(|cell| cell.sort != Sort::Layer).count();
    let work = Work {
        left: Remaining::new(left.compared),
        before_watch: Remaining::new(WATCH_EVERY),
        watch: RefCell::new(watch),
        is_stopped: Remaining::new(false),
    };
    let mut reader = Reader::new(cells, number, work, left)?;
    count(&mut reader.report);
    reader.find_devices();
    let cables = reader.follow_cables(left)?;
    let mut devices = reader.build_devices(left)?;
    let links = reader.build_links(&cables, &mut devices, left);
    reader.take_the_rest(left);
    reader.report.taken.add_ports(&devices);
    if reader.work.is_stopped.get() {
        return Err(ImportError::Stopped);
    }
    if !reader.work.goes_on() {
        return Err(ImportError::TooComplex);
    }
    left.compared = reader.work.left.get();

    let mut report = reader.report;
    report.taken.devices = devices.len();
    report.taken.links = links.len();
    report.taken.vlans = reader.vlans.len();
    report.taken.areas = reader.zones.len();
    report.taken.notes = reader.texts.len();
    Ok(Read {
        name,
        devices,
        links,
        vlans: reader.vlans,
        areas: reader.zones,
        notes: reader.texts,
        report,
    })
}

struct Reader<'a, 'w> {
    number: usize,
    cells: Cells<'a>,
    /// Le texte de chaque cellule, ligne par ligne.
    lines: Vec<Vec<String>>,
    /// Ce qu'est chaque forme, d'après son style. Celles qui ne sont pas à lire n'en ont pas.
    looks: Vec<Option<Look>>,
    /// Les formes qui deviennent un équipement.
    kinds: Vec<Option<Kind>>,
    /// L'équipement dont chaque forme fait partie, elle-même comprise.
    owners: Vec<Option<usize>>,
    /// Combien d'équipements sont rangés dans chaque forme, et l'un d'eux.
    inside: Vec<(usize, usize)>,
    /// Les formes qui en contiennent d'autres, sans compter leurs textes et leurs ports.
    has_shapes: Vec<bool>,
    /// Les formes et les textes déjà repris.
    used: Vec<bool>,
    /// Les dessins dont le texte est le nom d'un équipement.
    names: Vec<bool>,
    /// Le rang de chaque équipement dans le schéma.
    ranks: HashMap<usize, usize>,
    vlans: Vec<Vlan>,
    vlan_names: HashMap<VlanId, String>,
    /// Les cadres et les textes libres repris.
    zones: Vec<Zone>,
    texts: Vec<Note>,
    work: Work<'w>,
    report: Report,
}

impl<'a, 'w> Reader<'a, 'w> {
    fn new(cells: Cells<'a>, number: usize, work: Work<'w>, left: &mut Left) -> Result<Self, ImportError> {
        let count = cells.all.len();
        let (replaced, room) = (Remaining::new(left.replaced), Remaining::new(left.lines));
        let mut lines = Vec::with_capacity(count);
        for cell in &cells.all {
            let before = room.get();
            lines.push(lines_of(cell, &replaced, &room));
            if replaced.get() == 0 || room.get() == 0 {
                return Err(ImportError::TooComplex);
            }
            work.tell(cell.label.len() + (before - room.get()) * LINE);
            if work.is_stopped.get() {
                return Err(ImportError::Stopped);
            }
        }
        (left.replaced, left.lines) = (replaced.get(), room.get());
        let mut report = Report::default();
        report.add_count(Reason::Unknown, cells.strangers);
        let mut reader = Self {
            number,
            lines,
            looks: vec![None; count],
            kinds: vec![None; count],
            owners: vec![None; count],
            inside: vec![(0, 0); count],
            has_shapes: vec![false; count],
            used: vec![false; count],
            names: vec![false; count],
            ranks: HashMap::new(),
            vlans: Vec::new(),
            vlan_names: HashMap::new(),
            zones: Vec::new(),
            texts: Vec::new(),
            work,
            report,
            cells,
        };
        reader.sort_cells();
        Ok(reader)
    }

    fn cell(&self, rank: usize) -> &Cell<'a> {
        &self.cells.all[rank]
    }

    fn area(&self, rank: usize) -> Area {
        self.cells.placed[rank].area
    }

    fn parent(&self, rank: usize) -> Option<usize> {
        self.cells.placed[rank].parent
    }

    fn note(&mut self, reason: Reason, rank: usize) {
        // L'étiquette d'un câble se place le long de lui : elle n'a pas de place à elle.
        let is_shape = self.cell(rank).sort == Sort::Vertex && self.cable_of(rank).is_none();
        let area = is_shape.then(|| self.area(rank));
        let lines = &self.lines[rank];
        self.report.add(reason, || lines.join(" / "), None, area);
    }

    /// Le port que nomme une forme : son texte entier, sur une ligne.
    fn port_text(&self, rank: usize) -> Option<&str> {
        let is_plain = matches!(self.looks[rank], Some(Look::Drawing | Look::Text));
        match self.lines[rank].as_slice() {
            [line] if is_plain && text::is_port(line) => Some(line),
            _ => None,
        }
    }

    /// Met de côté ce qui est caché, perdu, ou ajouté par kyfRev ; donne son allure au reste.
    fn sort_cells(&mut self) {
        let mut layers = 0_usize;
        for rank in 0..self.cells.all.len() {
            let cell = &self.cells.all[rank];
            let placed = self.cells.placed[rank];
            let is_layer = cell.sort == Sort::Layer;
            // Les étiquettes, les brins d'un agrégat et les renvois de kyfRev répètent ce que disent ses câbles.
            let is_extra = |cell: &Cell| cell.data("decor").is_some() || cell.data("renvoi").is_some();
            let leads_to_extra = || {
                let ends = cell.ends.iter().flatten();
                let mut ends = ends.filter_map(|id| self.cells.find(id));
                ends.any(|end| is_extra(&self.cells.all[end]))
            };
            if placed.is_lost {
                self.note(Reason::LostShape, rank);
            } else if cell.data("decor") == Some("zone") {
                // Une zone de kyfTopo : elle n'est pas reprise, et cela se dit. Son titre est une forme à part.
                let name = || cell.data("nom").unwrap_or_default().to_owned();
                self.report.add(Reason::Zone, name, None, Some(self.area(rank)));
            } else if cell.data("decor") == Some("note") {
                // Un texte ou une note, de même. Son signe est une image à part.
                self.note(Reason::FreeText, rank);
            } else if is_extra(cell) || leads_to_extra() {
                self.report.add_count(Reason::KyfrevExtra, 1);
                if cell.given.is_some() {
                    // Dans Visio, un décor peut porter un lien ou une donnée que quelqu'un y a mis.
                    self.report.add_data(cell, &["decor"], None);
                }
            } else if is_layer {
                // Ceux de nos zones et de nos relations ne rangent rien que leur compte ne dise déjà.
                layers += usize::from(cell.id != RELATIONS_LAYER && cell.id != ZONES_LAYER);
                self.report.add_data(cell, &[], None);
            } else if placed.is_hidden {
                self.note(Reason::Hidden, rank);
            } else {
                let label = self.lines[rank].join(" ");
                self.looks[rank] = Some(shapes::look(cell, &label));
            }
        }
        // La racine et le premier calque n'ont rien rangé.
        self.report.add_count(Reason::Grouping, layers.saturating_sub(2));
    }

    /// Vrai pour une forme à lire : ni un trait, ni l'étiquette d'un trait.
    fn is_shape(&self, rank: usize) -> bool {
        self.looks[rank].is_some() && self.cell(rank).sort == Sort::Vertex && self.cable_of(rank).is_none()
    }

    /// Le trait dont cette forme est une étiquette.
    fn cable_of(&self, rank: usize) -> Option<usize> {
        self.parent(rank)
            .filter(|parent| self.cell(*parent).sort == Sort::Edge)
    }

    fn is_cable(&self, rank: usize) -> bool {
        self.looks[rank].is_some() && self.cell(rank).sort == Sort::Edge
    }

    fn all(&self) -> std::ops::Range<usize> {
        0..self.cells.all.len()
    }

    /// Met à jour à qui appartient chaque forme, et ce que chacune contient.
    fn update_owners(&mut self) {
        self.inside = vec![(0, 0); self.cells.all.len()];
        for at in 0..self.cells.order.len() {
            let rank = self.cells.order[at];
            self.owners[rank] = match self.kinds[rank] {
                Some(_) => Some(rank),
                None => self.parent(rank).and_then(|parent| self.owners[parent]),
            };
        }
        for at in (0..self.cells.order.len()).rev() {
            let rank = self.cells.order[at];
            let Some(parent) = self.parent(rank) else { continue };
            let (mut count, mut one) = self.inside[rank];
            if self.kinds[rank].is_some() {
                (count, one) = (count + 1, rank);
            }
            if count > 0 {
                self.inside[parent] = (self.inside[parent].0 + count, one);
            }
        }
    }

    /// Les équipements que le style ou les câbles désignent.
    fn find_devices(&mut self) {
        let mut glued = Vec::new();
        for rank in self.all().filter(|rank| self.is_cable(*rank)) {
            let ends = self.cell(rank).ends.iter().flatten();
            glued.extend(ends.filter_map(|id| self.cells.find(id)));
        }
        glued.sort_unstable();
        glued.dedup();
        glued.retain(|rank| self.is_shape(*rank));
        let shapes: Vec<usize> = self.all().filter(|rank| self.is_shape(*rank)).collect();

        // Par leur style.
        for &rank in &shapes {
            if let Some(Look::Device(kind, is_guess)) = self.looks[rank] {
                let label = || shapes::label_kind(&self.lines[rank].join(" "));
                self.kinds[rank] = Some(Kind {
                    key: shapes::or_generic(kind.or_else(label)),
                    is_unsure: is_guess || kind.is_none(),
                });
            }
        }
        self.update_owners();
        // Une icône qui range des équipements est un cadre, sauf si un câble y mène : une baie, un site.
        for rank in self.all() {
            if self.kinds[rank].is_some() && self.inside[rank].0 > 0 && glued.binary_search(&rank).is_err() {
                self.kinds[rank] = None;
                self.looks[rank] = Some(Look::Frame(false));
            }
        }
        self.update_owners();

        // Un cadre sans équipement, mais avec des ports : c'est l'équipement.
        for &rank in &shapes {
            let Some(parent) = self.parent(rank).filter(|parent| self.is_shape(*parent)) else {
                continue;
            };
            let is_port = self.port_text(rank).is_some();
            self.has_shapes[parent] |=
                !is_port && !self.is_label(rank) && self.looks[rank] != Some(Look::Text);
            if is_port && self.owners[parent].is_none() && self.inside[parent].0 == 0 {
                self.kinds[parent] = Some(self.kind_by_label(parent));
                self.owners[parent] = Some(parent);
            }
        }
        self.update_owners();

        // Une forme simple où un câble est collé.
        let is_end = |rank: &usize| self.owners[*rank].is_none() && self.is_plain(*rank);
        let ends: Vec<usize> = glued.iter().copied().filter(is_end).collect();
        let known = self.all().filter(|rank| self.kinds[*rank].is_some());
        let areas = Areas::new(
            known
                .chain(ends.iter().copied())
                .map(|rank| (rank, self.area(rank))),
        );
        for rank in glued {
            let is_named = || shapes::label_kind(&self.lines[rank].join(" ")).is_some();
            let is_device = match self.looks[rank] {
                _ if self.owners[rank].is_some() => false,
                Some(Look::Text) => self.port_text(rank).is_none() && is_named(),
                _ => self.is_plain(rank) && !areas.has_one_inside(self.area(rank), &self.work),
            };
            if is_device {
                self.kinds[rank] = Some(self.kind_by_label(rank));
            }
        }
        self.update_owners();
    }

    /// Vrai pour un dessin ou une image qui ne range rien, et n'est pas un port : au bout d'un câble, c'est un équipement.
    fn is_plain(&self, rank: usize) -> bool {
        let looks = [Some(Look::Drawing), Some(Look::Picture), Some(Look::Frame(false))];
        self.is_shape(rank)
            && looks.contains(&self.looks[rank])
            && !self.has_shapes[rank]
            && !self.is_label(rank)
            && self.port_text(rank).is_none()
    }

    /// Vrai pour une forme dont seul le texte sert : il peut nommer l'équipement où elle est.
    fn is_label(&self, rank: usize) -> bool {
        self.cell(rank).given.as_ref().is_some_and(|given| given.is_label)
    }

    /// Ce qu'une forme entoure. Une plaque a souvent la taille de l'icône faite à la main où elle est, aux arrondis près : elle ne
    /// l'entoure que si elle la dépasse.
    fn frame(&self, rank: usize) -> Area {
        let mut area = self.area(rank);
        if self.is_label(rank) {
            area.corner.x += PLATE;
            area.corner.y += PLATE;
            area.width -= 2.0 * PLATE;
            area.height -= 2.0 * PLATE;
        }
        area
    }

    fn kind_by_label(&self, rank: usize) -> Kind {
        Kind {
            key: shapes::or_generic(shapes::label_kind(&self.lines[rank].join(" "))),
            is_unsure: true,
        }
    }

    /// Les câbles dont les deux bouts mènent à un équipement. Les autres sont comptés.
    fn follow_cables(&mut self, left: &mut Left) -> Result<Vec<Cable>, ImportError> {
        let edges: Vec<usize> = self.all().filter(|rank| self.is_cable(*rank)).collect();
        // Ce qu'un bout libre peut toucher : les équipements, et les formes simples qui portent un texte.
        let plain = |rank: &usize| {
            self.kinds[*rank].is_some()
                || (self.owners[*rank].is_none() && self.is_plain(*rank) && !self.lines[*rank].is_empty())
        };
        let mut touched: Vec<usize> = self.all().filter(plain).collect();
        if touched.len() > MAX_OBJECTS {
            touched.retain(|rank| self.kinds[*rank].is_some());
        }
        let areas = Areas::new(touched.into_iter().map(|rank| (rank, self.area(rank))));

        let mut cables = Vec::new();
        for edge in edges {
            let cell = self.cell(edge);
            if cell.data("genre").is_some() && cell.data("support").is_none() {
                self.note(Reason::Relation, edge);
                continue;
            }
            let ends = [0, 1].map(|side| self.reach(edge, side, &areas));
            match ends {
                [Ok(a), Ok(b)] => {
                    let is_loop = a.shape == b.shape && self.cell(edge).waypoints.is_empty();
                    if is_loop {
                        self.note(Reason::LoopCable, edge);
                        continue;
                    }
                    left.links = left
                        .links
                        .checked_sub(1)
                        .ok_or(ImportError::TooMany(Counted::Links))?;
                    cables.push(Cable {
                        cell: edge,
                        ends: [a, b],
                    });
                }
                // Le bout le plus parlant : ce qu'il touche, plutôt que rien.
                [Err(Reason::CableToDrawing), _] | [_, Err(Reason::CableToDrawing)] => {
                    self.note(Reason::CableToDrawing, edge);
                }
                _ => self.note(Reason::LooseCable, edge),
            }
        }
        // Une forme simple touchée par un câble entier devient un équipement, comme si le câble y était collé.
        for end in cables.iter().flat_map(|cable| &cable.ends) {
            if self.kinds[end.shape].is_none() {
                self.kinds[end.shape] = Some(self.kind_by_label(end.shape));
            }
        }
        self.update_owners();
        Ok(cables)
    }

    /// L'équipement où mène un bout de câble, ou pourquoi il n'y en a pas.
    fn reach(&self, edge: usize, side: usize, areas: &Areas) -> Result<Reached, Reason> {
        let cell = self.cell(edge);
        let touch = |point: Position, port: Option<String>| {
            let shape = areas.innermost_at(point, &self.work).ok_or(Reason::LooseCable)?;
            if self.kinds[shape].is_none() && areas.has_one_inside(self.area(shape), &self.work) {
                // Une zone dessinée à la main.
                return Err(Reason::CableToDrawing);
            }
            Ok(Reached {
                shape,
                port,
                doubt: Some(Reason::TouchingCable),
            })
        };
        let Some(end) = cell.ends[side].and_then(|id| self.cells.find(id)) else {
            let point = cell.points[side].ok_or(Reason::LooseCable)?;
            let from = self.area(edge).corner;
            let point = Position {
                x: point.x + from.x,
                y: point.y + from.y,
            };
            return touch(point, None);
        };
        if !self.is_shape(end) {
            return Err(Reason::CableToDrawing);
        }
        let port = self.port_text(end).map(str::to_owned);
        if let Some(shape) = self.owners[end] {
            return Ok(Reached {
                shape,
                port: port.filter(|_| shape != end),
                doubt: None,
            });
        }
        let is_group = |rank: usize| self.looks[rank] == Some(Look::Frame(true));
        // Le groupe où est collé le câble, ou celui où est rangé le port.
        let group = if port.is_some() {
            self.parent(end)
        } else {
            Some(end)
        };
        let group = group.filter(|group| is_group(*group));
        match group.map(|group| self.inside[group]) {
            Some((1, shape)) => Ok(Reached {
                shape,
                port,
                doubt: Some(Reason::GroupedCable),
            }),
            // Un port dessiné à côté de son équipement, sans y être rangé.
            _ if port.is_some() => touch(self.area(end).center(), port).map_err(|_| Reason::CableToDrawing),
            _ => Err(Reason::CableToDrawing),
        }
    }

    fn build_devices(&mut self, left: &mut Left) -> Result<Vec<Device>, ImportError> {
        // Les textes rangés avec un équipement, ou dans le même groupe s'il y est seul.
        let mut captions: HashMap<usize, Vec<usize>> = HashMap::new();
        for rank in self.all().filter(|rank| self.is_shape(*rank)) {
            let is_caption =
                matches!(self.looks[rank], Some(Look::Text | Look::Drawing)) || self.is_label(rank);
            if self.kinds[rank].is_some() || !is_caption || self.lines[rank].is_empty() {
                continue;
            }
            let group = self.parent(rank);
            let group = group.filter(|group| self.looks[*group] == Some(Look::Frame(true)));
            let alone = group.map(|group| self.inside[group]);
            let alone = alone.and_then(|(count, device)| (count == 1).then_some(device));
            if let Some(device) = self.owners[rank].or(alone) {
                captions.entry(device).or_default().push(rank);
            }
        }
        // Un vrai texte dit mieux le nom qu'un dessin posé dessus.
        for captions in captions.values_mut() {
            captions.sort_by_key(|rank| self.looks[*rank] != Some(Look::Text));
        }

        let shapes: Vec<usize> = self.all().filter(|rank| self.kinds[*rank].is_some()).collect();
        left.devices = left
            .devices
            .checked_sub(shapes.len())
            .ok_or(ImportError::TooMany(Counted::Devices))?;
        let mut sides: Vec<f64> = shapes.iter().map(|rank| self.side(*rank)).collect();
        sides.sort_by(f64::total_cmp);
        let usual = sides.get(sides.len() / 2).copied().unwrap_or_default();

        let mut devices = Vec::with_capacity(shapes.len());
        for shape in shapes {
            let id = ObjectId::new(format!("d{}-{}", self.number, devices.len() + 1));
            self.ranks.insert(shape, devices.len());
            let captions = captions.remove(&shape).unwrap_or_default();
            devices.push(self.device(shape, id, &captions, usual, &mut left.ports));
        }
        Ok(devices)
    }

    /// Le côté d'un carré de même surface.
    fn side(&self, rank: usize) -> f64 {
        let area = self.area(rank);
        (area.width * area.height).sqrt()
    }

    fn device(
        &mut self,
        shape: usize,
        id: ObjectId,
        captions: &[usize],
        usual: f64,
        ports_left: &mut usize,
    ) -> Device {
        self.used[shape] = true;
        let area = self.area(shape);
        let kind = self.kinds[shape].map_or(kyf_catalog::GENERIC, |kind| kind.key);
        if self.kinds[shape].is_some_and(|kind| kind.is_unsure) {
            let name = shapes::name(self.cell(shape));
            self.report.add_unsure(name, kind, id.clone());
        }

        // Une donnée n'est dite reprise que si sa valeur est dans l'équipement. Sinon, son nom est cité.
        let mut taken_data = Vec::new();
        let cell = &self.cells.all[shape];
        if shapes::given_kind(cell).is_some() {
            taken_data.push("type");
        }
        let data = |names: &[&'static str]| names.iter().find_map(|name| Some((*name, cell.data(name)?)));
        let own_name = data(&NAME_DATA).map(|(key, name)| (key, one_line(name)));
        let mut address = data(&ADDRESS_DATA).and_then(|(key, text)| {
            let (rest, address) = text::split_address(text);
            let address = address.filter(|_| rest.is_empty())?;
            taken_data.push(key);
            Some(address)
        });
        // Ce que ces données disent, quel que soit leur genre. Si l'étiquette le répète, il n'y a pas à deviner : « 10.0.0.1 » peut être un
        // nom, et « DHCP » une adresse.
        let sure_name = own_name.as_ref().map(|(_, name)| name.clone());
        let sure_address = data(&ADDRESS_DATA).map(|(key, text)| (key, one_line(text)));
        let mut lines = self.lines[shape].clone();
        let mut repeated = None;
        if let Some((key, own)) = sure_address.filter(|(_, own)| lines.contains(own)) {
            taken_data.push(key);
            address = Some(own.clone());
            repeated = Some(own);
        }
        if lines.is_empty() {
            lines.extend(sure_name.clone().filter(|name| !name.is_empty()));
        }

        let mut interfaces: Vec<Interface> = Vec::new();
        let mut known = HashSet::new();
        for caption in captions {
            if let Some(port) = self.port_text(*caption).map(str::to_owned) {
                if self.owners[*caption] != Some(shape) {
                    continue;
                }
                self.used[*caption] = true;
                if interfaces.len() >= MAX_INTERFACES || *ports_left == 0 {
                    self.note(Reason::ExtraPort, *caption);
                } else if known.insert(fold(&port)) {
                    *ports_left -= 1;
                    let id = ObjectId::new(format!("p{}", interfaces.len() + 1));
                    interfaces.push(Interface::new(id, port));
                }
            } else if lines.is_empty() {
                self.used[*caption] = self.looks[*caption] == Some(Look::Text);
                // Ce nom dit la plaque qui le porte, mais pas un cadre, ni ce qu'une image ou un objet montre.
                self.names[*caption] = self.looks[*caption] == Some(Look::Drawing);
                lines.clone_from(&self.lines[*caption]);
            }
        }

        let mut name = String::new();
        for line in lines {
            if name.is_empty() && sure_name.as_ref() == Some(&line) {
                name = line;
                continue;
            }
            if repeated.as_ref() == Some(&line) {
                continue;
            }
            let (rest, found) = text::split_address(&line);
            let is_new = address.is_none() || found.is_none() || address == found;
            // Une deuxième adresse, seule sur sa ligne, n'est pas un nom.
            let is_other = !is_new && rest.is_empty();
            let rest = if is_new { rest } else { line };
            address = address.or(found);
            if name.is_empty() && !is_other {
                name = rest;
            } else if !rest.is_empty() {
                self.report
                    .add(Reason::DeviceText, || rest, Some(&id), Some(area));
            }
        }
        if name.is_empty() {
            name = kyf_catalog::find_or_generic(kind).short.to_owned();
            self.report
                .add(Reason::UnnamedDevice, || name.clone(), Some(&id), Some(area));
        }
        if let Some((key, _)) = own_name.filter(|(_, own)| *own == name) {
            taken_data.push(key);
        }
        let (short, is_cut) = shorten(&name, MAX_NAME);
        if is_cut {
            self.report
                .add(Reason::ShortenedText, || name, Some(&id), Some(area));
        }

        let mut is_moved = self.cell(shape).is_wrong;
        let position = placed(area.center(), &mut is_moved);
        if is_moved {
            self.report
                .add(Reason::MovedObject, || short.clone(), Some(&id), Some(area));
        }
        self.report
            .add_data(&self.cells.all[shape], &taken_data, Some(area));
        let address = address.map(|address| shorten(&address, MAX_SHORT_TEXT).0);
        let side = self.side(shape);
        // kyfTopo et kyfRev dessinent chaque taille au même côté.
        let is_ours = shapes::given_kind(&self.cells.all[shape]).is_some();
        let same = [DeviceSize::Small, DeviceSize::Normal, DeviceSize::Large]
            .into_iter()
            .find(|size| is_ours && (kyf_layout::side(*size) - side).abs() < 0.01);
        Device {
            size: if let Some(size) = same {
                size
            } else if side < usual * 0.6 {
                DeviceSize::Small
            } else if side > usual * 1.6 {
                DeviceSize::Large
            } else {
                DeviceSize::Normal
            },
            address,
            interfaces,
            ..Device::new(id, kind, short, position)
        }
    }

    fn build_links(&mut self, cables: &[Cable], devices: &mut [Device], left: &mut Left) -> Vec<Link> {
        let mut labels: HashMap<usize, Vec<usize>> = HashMap::new();
        for rank in self.all().filter(|rank| self.looks[*rank].is_some()) {
            if let Some(cable) = self.cable_of(rank) {
                labels.entry(cable).or_default().push(rank);
            }
        }
        let mut ports = Ports::new(devices, left.ports);
        let mut links = Vec::with_capacity(cables.len());
        for cable in cables {
            let labels = labels.remove(&cable.cell).unwrap_or_default();
            let id = ObjectId::new(format!("c{}-{}", self.number, links.len() + 1));
            let (text, plugs) = self.cable_text(cable, &labels, &id);
            let medium = text.medium.unwrap_or_default();
            let mut ends = Vec::with_capacity(2);
            for (end, plug) in cable.ends.iter().zip(plugs) {
                // Chaque forme d'un câble a son équipement : ils viennent d'être faits.
                let rank = self.ranks.get(&end.shape).copied().unwrap_or_default();
                let interface = self.plug(rank, plug, medium, &id, devices, &mut ports);
                ends.push(End {
                    device: devices[rank].id.clone(),
                    interface,
                });
            }
            let Ok([a, b]) = <[End; 2]>::try_from(ends) else {
                continue;
            };
            let link = Link {
                speed: text.speed,
                ..Link::new(id, a, b, medium)
            };
            let link = self.with_route(link, cable.cell, left.points);
            self.count_doubts(&link, cable);
            left.points -= link.waypoints.len();
            links.push(link);
        }
        left.ports = ports.left;
        links
    }

    /// Ce que disent les étiquettes d'un câble : lui-même, puis chacun de ses bouts. Le reste est compté.
    fn cable_text(&mut self, cable: &Cable, labels: &[usize], id: &ObjectId) -> (CableText, [Plug; 2]) {
        let cell = &self.cells.all[cable.cell];
        let mut read = CableText {
            medium: given_medium(cell),
            speed: given_speed(cell),
            ..CableText::default()
        };
        let mut plugs = [("portA", "vlanA"), ("portB", "vlanB")].map(|(port, vlans)| Plug {
            port: cell.data(port).map(one_line).filter(|name| !name.is_empty()),
            vlans: given_vlans(cell, vlans),
            ..Plug::default()
        });
        for (plug, end) in plugs.iter_mut().zip(&cable.ends) {
            plug.port = plug.port.take().or_else(|| end.port.clone());
        }
        let side_of = |label: &usize| {
            let cell = &self.cells.all[*label];
            match cell.x {
                x if cell.is_relative && x < -MIDDLE => Some(0),
                x if cell.is_relative && x > MIDDLE => Some(1),
                _ => None,
            }
        };
        let mut texts: Vec<(Option<usize>, String)> = Vec::new();
        for label in std::iter::once(&cable.cell).chain(labels) {
            let side = side_of(label);
            self.used[*label] = true;
            texts.extend(self.lines[*label].iter().map(|line| (side, line.clone())));
        }
        for (side, line) in texts {
            let is_read = match side {
                Some(side) => plugs[side].read(&line),
                None => false,
            };
            if is_read {
                continue;
            }
            // Au milieu, un VLAN vaut pour les deux bouts ; à un bout, pour lui seul.
            if let Some(found) = text::vlans(&line) {
                let targets = match side {
                    Some(side) => &mut plugs[side..=side],
                    None => &mut plugs[..],
                };
                let is_same = |plug: &Plug| plug.vlans.as_ref().is_none_or(|own| *own == found.vlans);
                if targets.iter().all(is_same) {
                    for plug in targets {
                        plug.vlans = Some(found.vlans.clone());
                    }
                    if self.name_vlan(found.name) {
                        continue;
                    }
                }
            } else if let Some(found) = text::cable(&line) {
                let is_same =
                    |own: Option<Medium>| own.is_none() || found.medium.is_none() || own == found.medium;
                let is_new = read.speed.is_none() || found.speed.is_none() || read.speed == found.speed;
                if is_same(read.medium) && is_new {
                    if found.is_any_fiber {
                        self.report.add(Reason::GuessedFiber, || line, Some(id), None);
                    }
                    read.medium = read.medium.or(found.medium);
                    read.speed = read.speed.or(found.speed);
                    continue;
                }
            }
            self.report.add(Reason::CableText, || line, Some(id), None);
        }
        (read, plugs)
    }

    /// Retient le nom d'un VLAN. Faux si un autre nom est déjà pris.
    fn name_vlan(&mut self, name: Option<(VlanId, String)>) -> bool {
        let Some((number, name)) = name else { return true };
        if let Some(own) = self.vlan_names.get(&number) {
            return *own == name;
        }
        if self.vlans.len() >= MAX_VLANS {
            return false;
        }
        let id = ObjectId::new(format!("v{}-{}", self.number, self.vlans.len() + 1));
        let (short, is_cut) = shorten(&name, MAX_SHORT_TEXT);
        if is_cut {
            self.report
                .add(Reason::ShortenedText, || name.clone(), Some(&id), None);
        }
        self.vlan_names.insert(number, name);
        self.vlans.push(Vlan {
            id,
            number,
            name: short,
            color: None,
            details: None,
        });
        true
    }

    /// Une ligne de la légende de kyfTopo : ses données disent le VLAN, son nom et sa couleur, et son texte les répète. Faux si elle n'en est
    /// pas une, si elle a été retouchée, ou si ce VLAN a déjà un autre nom.
    fn name_given_vlan(&mut self, rank: usize) -> bool {
        let cell = &self.cells.all[rank];
        let Some(number) = cell.data("vlan").and_then(|text| VlanId::new(text.parse().ok()?)) else {
            return false;
        };
        let name = cell.data("nom").map(one_line).unwrap_or_default();
        if self.lines[rank] != [legend_text(number, &name)] {
            return false;
        }
        let color = cell.data("couleur").and_then(Color::parse);
        let count = self.vlans.len();
        let is_named = self.name_vlan(Some((number, name)));
        if let Some(vlan) = self.vlans.get_mut(count) {
            vlan.color = color;
        }
        is_named
    }

    /// Branche un bout de câble sur le port que le texte nomme. Sans rien de sûr, le câble tient à l'équipement.
    fn plug(
        &mut self,
        rank: usize,
        plug: Plug,
        medium: Medium,
        cable: &ObjectId,
        devices: &mut [Device],
        ports: &mut Ports,
    ) -> Option<ObjectId> {
        if plug.port.is_none() && plug.address.is_none() && plug.vlans.is_none() {
            return None;
        }
        let device = &mut devices[rank];
        let text = plug.port.unwrap_or_default();
        let (name, is_cut) = shorten(&text, MAX_SHORT_TEXT);
        if is_cut {
            self.report
                .add(Reason::ShortenedText, || text, Some(&device.id), None);
        }
        let key = (rank, fold(&name));
        let known = ports.known.get_mut(&key).filter(|_| !name.is_empty());
        let at = if let Some((at, cables)) = known {
            *cables += 1;
            if *cables == 2 {
                // Le dessin le dit deux fois : c'est un seul port, pas deux du même nom.
                self.report
                    .add(Reason::SharedPort, || name.clone(), Some(&device.id), None);
            }
            *at
        } else {
            if device.interfaces.len() >= MAX_INTERFACES || ports.left == 0 {
                self.report
                    .add(Reason::ExtraPort, || name, Some(&device.id), None);
                return None;
            }
            ports.left -= 1;
            let at = device.interfaces.len();
            let (kind, nature) = port_sort(medium);
            device.interfaces.push(Interface {
                kind,
                nature,
                ..Interface::new(ObjectId::new(format!("p{}", at + 1)), name.clone())
            });
            if !name.is_empty() {
                ports.known.insert(key, (at, 1));
            }
            at
        };
        let port = &mut device.interfaces[at];
        // Un port partagé garde ce que le premier câble en a dit.
        if let Some(address) = plug.address {
            if port.address.as_ref().is_none_or(|own| *own == address) {
                port.address = Some(address);
            } else {
                self.report.add(Reason::CableText, || address, Some(cable), None);
            }
        }
        match (&port.vlans, plug.vlans) {
            (None, vlans) => port.vlans = vlans,
            (Some(own), Some(vlans)) if *own != vlans => {
                self.report
                    .add(Reason::CableText, || format!("VLAN, {name}"), Some(cable), None);
            }
            _ => {}
        }
        Some(port.id.clone())
    }

    /// Le trait et le tracé d'un câble.
    fn with_route(&mut self, link: Link, rank: usize, points_left: usize) -> Link {
        let cell = &self.cells.all[rank];
        let style = &cell.style;
        let edge_style = fold(style.get("edgeStyle").unwrap_or_default());
        let is_angled = ["orthogonal", "elbow", "entityrelation", "isometric", "segment"];
        let shape = if style.is_on("curved") {
            CableShape::Curved
        } else if is_angled.iter().any(|name| edge_style.contains(name)) {
            CableShape::Angled
        } else {
            CableShape::Straight
        };
        let line = style.is_on("dashed").then(|| {
            let dashes = style.get("dashPattern").unwrap_or_default();
            if dashes.starts_with("1 ") {
                LineStyle::Dotted
            } else {
                LineStyle::Dashed
            }
        });
        // Les tirets habituels de son support ne sont pas un choix de l'auteur.
        let usual = given_medium(cell).and_then(|medium| kyf_layout::medium_stroke(Some(medium)).dash);
        let is_usual = usual.is_some_and(|dash| style.get("dashPattern") == Some(&dash_pattern(dash)));
        let line = line.filter(|_| !is_usual);
        let from = self.cells.placed[rank].area.corner;
        let mut is_moved = cell.is_wrong;
        let points = cell.waypoints.iter().take(MAX_WAYPOINTS.min(points_left));
        let points = points.map(|point| {
            let point = Position {
                x: point.x + from.x,
                y: point.y + from.y,
            };
            placed(point, &mut is_moved)
        });
        let waypoints: Vec<Position> = points.collect();
        if waypoints.len() < cell.waypoints.len() {
            self.report
                .add(Reason::ShortenedRoute, String::new, Some(&link.id), None);
        }
        if is_moved {
            self.report
                .add(Reason::MovedObject, String::new, Some(&link.id), None);
        }
        Link {
            style: line,
            shape: Some(shape),
            waypoints,
            ..link
        }
    }

    /// Ce qu'un câble repris perd ou suppose, et ses données.
    fn count_doubts(&mut self, link: &Link, cable: &Cable) {
        let cell = &self.cells.all[cable.cell];
        let is_arrow = |key: &str, usual: &str| {
            let end = cell.style.get(key).unwrap_or(usual);
            !end.is_empty() && end != "none"
        };
        // Sans réglage, draw.io dessine une flèche à l'arrivée.
        let has_arrow = is_arrow("endArrow", "classic") || is_arrow("startArrow", "none");
        let color = cell.style.get("strokeColor").unwrap_or("default");
        let has_color = !["default", "none"].contains(&color);
        let [a, b] = [0, 1].map(|side| cable.ends[side].doubt);
        let doubts = [
            a,
            b.filter(|_| a != b),
            has_arrow.then_some(Reason::Arrow),
            has_color.then_some(Reason::CableColor),
        ];
        for reason in doubts.into_iter().flatten() {
            self.report.add(reason, String::new, Some(&link.id), None);
        }
        let mut taken_data = vec!["portA", "portB"];
        let is_taken = [
            ("support", given_medium(cell).is_some()),
            ("debit", given_speed(cell).is_some()),
            ("vlanA", given_vlans(cell, "vlanA").is_some()),
            ("vlanB", given_vlans(cell, "vlanB").is_some()),
        ];
        taken_data.extend(
            is_taken
                .iter()
                .filter(|(_, is_taken)| *is_taken)
                .map(|(name, _)| name),
        );
        self.report.add_data(cell, &taken_data, None);
    }

    /// Les zones et les textes libres, puis le compte de ce que le schéma ne porte pas : dessins, images, et le reste.
    fn take_the_rest(&mut self, left: &mut Left) {
        let known = self.all().filter(|rank| self.kinds[*rank].is_some());
        let areas = Areas::new(known.map(|rank| (rank, self.area(rank))));
        for rank in self.all() {
            let Some(look) = self.looks[rank] else { continue };
            let is_edge = self.cell(rank).sort == Sort::Edge;
            if self.cell(rank).is_collapsed && !is_edge {
                self.note(Reason::FoldedGroup, rank);
            }
            if self.used[rank] {
                // Un équipement et un câble ont déjà donné les leurs.
                if self.kinds[rank].is_none() && !is_edge {
                    self.report.add_data(&self.cells.all[rank], &[], None);
                }
                continue;
            }
            let area = (!is_edge && self.cable_of(rank).is_none()).then(|| self.area(rank));
            let is_legend = self.name_given_vlan(rank);
            let taken: &[&str] = if is_legend {
                &["vlan", "nom", "couleur"]
            } else {
                &[]
            };
            self.report.add_data(&self.cells.all[rank], taken, area);
            if is_legend {
                continue;
            }
            if area.is_none() {
                // Un câble laissé est déjà compté. Reste son étiquette, si elle est à part.
                if !is_edge && !self.lines[rank].is_empty() {
                    self.note(Reason::CableText, rank);
                }
                continue;
            }
            // « VLAN 10 : Voix » dans une légende nomme un VLAN.
            let lines = std::mem::take(&mut self.lines[rank]);
            for line in &lines {
                self.name_vlan(text::vlans(line).and_then(|found| found.name));
            }
            self.lines[rank] = lines;
            let has_own_reason = matches!(look, Look::Frame(_) | Look::Text | Look::Picture | Look::Object);
            let is_around = !has_own_reason
                && (self.has_shapes[rank] || areas.has_one_inside(self.frame(rank), &self.work));
            let is_taken = match look {
                Look::Frame(false) => self.take_zone(rank, left),
                Look::Text if self.owners[rank].is_none() => self.take_text(rank, left),
                Look::Drawing if is_around && self.is_rectangle(rank) => self.take_zone(rank, left),
                _ => false,
            };
            if is_taken {
                continue;
            }
            let reason = match look {
                Look::Frame(true) => Reason::Grouping,
                Look::Frame(false) => Reason::Zone,
                Look::Text if self.lines[rank].is_empty() => continue,
                Look::Text if self.owners[rank].is_some() => Reason::DeviceText,
                Look::Text => Reason::FreeText,
                Look::Picture => Reason::Picture,
                Look::Object => Reason::EmbeddedObject,
                _ if is_around => Reason::Zone,
                _ if self.names[rank] => continue,
                _ => Reason::Drawing,
            };
            self.note(reason, rank);
        }
    }

    /// Vrai pour un rectangle dessiné à la main, sans autre tracé.
    fn is_rectangle(&self, rank: usize) -> bool {
        let cell = self.cell(rank);
        if let Some(given) = &cell.given {
            return !given.is_label && RECTANGLES.contains(&fold(given.name).as_str());
        }
        // Une autre forme se nomme toujours : par « shape= », ou par un mot seul au début du style.
        let named = cell
            .style
            .get("shape")
            .is_none_or(|shape| shape == "rect" || shape == "rectangle");
        let other = cell
            .style
            .words()
            .find(|word| !["rounded", "whitespace", "html"].contains(&fold(word).as_str()));
        named && other.is_none()
    }

    /// Vrai pour une forme tournée. Un quart de tour, lui, échangerait ses côtés.
    fn is_turned(&self, rank: usize) -> bool {
        let angle = self.cell(rank).style.get("rotation");
        angle.is_some_and(|angle| {
            angle
                .trim()
                .parse::<f64>()
                .is_ok_and(|angle| angle % 360.0 != 0.0)
        })
    }

    /// Le coin et la taille d'une forme droite qui tient dans le plan.
    fn extent(&self, rank: usize) -> Option<(Area, Extent)> {
        let area = self.area(rank);
        let sides = [area.width, area.height].map(|side| round(side, 100.0));
        let size = Extent {
            width: sides[0],
            height: sides[1],
        };
        let mut is_moved = self.cell(rank).is_wrong;
        placed(area.corner, &mut is_moved);
        placed(area.center(), &mut is_moved);
        (!is_moved && size.is_valid() && !self.is_turned(rank)).then_some((area, size))
    }

    /// Un cadre devient une zone. Faux s'il n'a pas de place sûre.
    fn take_zone(&mut self, rank: usize, left: &mut Left) -> bool {
        let Some((area, size)) = self.extent(rank).filter(|_| left.areas > 0) else {
            return false;
        };
        left.areas -= 1;
        let id = ObjectId::new(format!("z{}-{}", self.number, self.zones.len() + 1));
        let text = self.lines[rank].join(" ");
        let (name, is_cut) = shorten(&text, MAX_AREA_NAME);
        if is_cut {
            self.report.add(Reason::ShortenedText, || text, None, Some(area));
        }
        let is_round = self.cell(rank).style.is_on("rounded");
        self.zones.push(Zone {
            name,
            shape: if is_round {
                AreaShape::Rounded
            } else {
                AreaShape::Rectangle
            },
            ..Zone::new(id, placed(area.center(), &mut false), size)
        });
        true
    }

    /// Un texte que rien ne range avec un équipement ni un câble. Faux s'il est vide, ou sans place sûre.
    fn take_text(&mut self, rank: usize, left: &mut Left) -> bool {
        let lines = &self.lines[rank];
        if lines.is_empty() || left.notes == 0 || self.is_turned(rank) {
            return false;
        }
        let area = self.area(rank);
        let mut is_moved = self.cell(rank).is_wrong;
        let corner = placed(area.corner, &mut is_moved);
        if is_moved {
            return false;
        }
        left.notes -= 1;
        let id = ObjectId::new(format!("n{}-{}", self.number, self.texts.len() + 1));
        let text = lines.join("\n");
        let end = text.char_indices().nth(MAX_NOTE).map(|(end, _)| end);
        let kept = end.and_then(|end| text.get(..end)).unwrap_or(&text).to_owned();
        if end.is_some() {
            self.report.add(Reason::ShortenedText, || text, None, Some(area));
        }
        let size = self.extent(rank).map(|(_, size)| size);
        self.texts.push(Note {
            size,
            ..Note::new(id, NoteKind::Text, kept, corner)
        });
        true
    }
}

/// Les ports déjà nommés d'une page.
struct Ports {
    /// Par équipement et par nom : le rang du port, et combien de câbles y mènent.
    known: HashMap<(usize, String), (usize, usize)>,
    /// Combien peuvent encore s'ajouter.
    left: usize,
}

impl Ports {
    fn new(devices: &[Device], left: usize) -> Self {
        let mut known = HashMap::new();
        for (rank, device) in devices.iter().enumerate() {
            for (at, port) in device.interfaces.iter().enumerate() {
                known.insert((rank, fold(&port.name)), (at, 0));
            }
        }
        Self { known, left }
    }
}

/// Le support que kyfRev écrit dans les données d'un câble.
fn given_medium(cell: &Cell) -> Option<Medium> {
    // Un mot inconnu reste une donnée.
    known_medium(cell.data("support")?)
}

/// Le débit que kyfTopo écrit dans les données d'un câble.
fn given_speed(cell: &Cell) -> Option<Speed> {
    let read = text::cable(cell.data("debit")?)?;
    read.speed.filter(|_| read.medium.is_none() && !read.is_any_fiber)
}

/// Les VLAN d'un de ses bouts.
fn given_vlans(cell: &Cell, name: &str) -> Option<PortVlans> {
    let read = text::vlans(cell.data(name)?)?;
    read.name.is_none().then_some(read.vlans)
}

/// Ce qu'est le port d'un câble de ce support.
fn port_sort(medium: Medium) -> (PortKind, PortNature) {
    let kind = match medium {
        Medium::SingleModeFiber | Medium::MultiModeFiber | Medium::Aoc => PortKind::Fiber,
        Medium::Radio | Medium::Cellular => PortKind::Radio,
        Medium::Virtual => return (PortKind::Virtual, PortNature::Virtual),
        Medium::FibreChannel => PortKind::Storage,
        Medium::Usb => PortKind::Usb,
        Medium::Console => PortKind::Console,
        _ => PortKind::Copper,
    };
    (kind, PortNature::Physical)
}

impl Plug {
    /// Lit une ligne écrite à ce bout : un port, une adresse, ou un port suivi de ses VLAN. Faux si elle dit autre chose, ou le
    /// contraire de ce qui est déjà lu.
    fn read(&mut self, line: &str) -> bool {
        let (rest, address) = text::split_address(line);
        if address.is_some() && self.address.is_some() {
            return false;
        }
        let (port, vlans) = if rest.is_empty() {
            (None, None)
        } else if text::is_port(&rest) {
            (Some(rest.as_str()), None)
        } else {
            let split = rest.split_once(' ');
            let split = split.and_then(|(port, rest)| Some((port, text::vlans(rest)?)));
            match split {
                Some((port, vlans)) if text::is_port(port) && vlans.name.is_none() => {
                    (Some(port), Some(vlans.vlans))
                }
                _ => return false,
            }
        };
        let is_same = |own: &str| port.is_none_or(|port| fold(port) == fold(own));
        if !self.port.as_deref().is_none_or(is_same) || (vlans.is_some() && self.vlans.is_some()) {
            return false;
        }
        self.port = self.port.take().or_else(|| port.map(str::to_owned));
        self.address = self.address.take().or(address);
        self.vlans = self.vlans.take().or(vlans);
        true
    }
}

/// Le texte d'une cellule, repères remplacés par ses propres données.
fn lines_of(cell: &Cell, left: &Remaining<usize>, room: &Remaining<usize>) -> Vec<String> {
    if cell.sort == Sort::Layer {
        return Vec::new();
    }
    let value = |name: &str| cell.data(name).filter(|_| cell.has_placeholders);
    text::lines(cell.label, cell.style.is_on("html"), value, left, room)
}

/// Un point ramené dans le plan, au centième. `is_moved` passe à vrai s'il en sortait.
fn placed(point: Position, is_moved: &mut bool) -> Position {
    let mut place = |value: f64| {
        let kept = value.clamp(-MAX_COORDINATE, MAX_COORDINATE);
        *is_moved |= kept != value;
        round(kept, 100.0)
    };
    Position {
        x: place(point.x),
        y: place(point.y),
    }
}

/// Des rectangles rangés de gauche à droite, pour ne pas les comparer tous.
struct Areas {
    all: Vec<(usize, Area)>,
    /// La plus grande largeur.
    widest: f64,
}

impl Areas {
    fn new(areas: impl Iterator<Item = (usize, Area)>) -> Self {
        let mut all: Vec<(usize, Area)> = areas.collect();
        all.sort_by(|(_, a), (_, b)| a.corner.x.total_cmp(&b.corner.x));
        let widest = all.iter().map(|(_, area)| area.width).fold(0.0, f64::max);
        Self { all, widest }
    }

    /// Ceux dont le bord gauche est entre ces deux abscisses.
    fn between(&self, from: f64, to: f64) -> &[(usize, Area)] {
        let start = self.all.partition_point(|(_, area)| area.corner.x < from);
        let end = self.all.partition_point(|(_, area)| area.corner.x <= to);
        self.all.get(start..end).unwrap_or_default()
    }

    /// Vrai si l'un d'eux tient tout entier dans `area`.
    fn has_one_inside(&self, area: Area, work: &Work) -> bool {
        if !work.goes_on() {
            return false;
        }
        let near = self.between(area.corner.x, area.corner.x + area.width);
        let found = near.iter().position(|(_, other)| area.encloses(other));
        work.spend(found.unwrap_or(near.len())) && found.is_some()
    }

    /// Celui où est ce point. S'il y en a plusieurs, celui qui est dans tous les autres ; sinon aucun.
    fn innermost_at(&self, point: Position, work: &Work) -> Option<usize> {
        let near = self.between(point.x - TOUCH - self.widest, point.x + TOUCH);
        if !work.spend(near.len()) {
            return None;
        }
        let found = || near.iter().filter(|(_, area)| area.has(point, TOUCH));
        let size = |area: &Area| area.width * area.height;
        let (rank, smallest) = found().min_by(|(_, a), (_, b)| size(a).total_cmp(&size(b)))?;
        let is_inside = |(other, area): &(usize, Area)| other == rank || area.encloses(smallest);
        found().all(is_inside).then_some(*rank)
    }
}
