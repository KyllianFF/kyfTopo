//! Ce que montre le survol ou le choix d'un équipement : lui, ses câbles, ses voisins, et le reste qui pâlit.

use kyf_layout::{Drawing, Layout, Speaker, Wanted};
use kyf_model::{Document, ObjectId};
use kyf_scene::Shape;
use std::collections::{HashMap, HashSet};

/// Ce qu'on peut survoler.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Target {
    /// Un équipement, par son rang dans [`Document::devices`].
    Device(usize),
    /// Un câble, par son rang dans [`Document::links`]. Un agrégat est désigné par le premier de ses câbles.
    Cable(usize),
    /// Des câbles parallèles, par l'étiquette qui parle d'eux tous. Son numéro est celui de [`Speaker::Cables`].
    Cables(usize),
    /// Un câble, ou plusieurs, qui continuent sur une autre page : par le rang de ce renvoi dans [`kyf_model::Beyond::leads`].
    Exit(usize),
    /// Une relation, par son rang dans [`Document::relations`]. Un arc qui en réunit plusieurs est désigné par la première.
    Relation(usize),
    /// Une zone, par son rang dans [`Document::areas`] : on la prend par son bord ou par son titre.
    Area(usize),
    /// Un texte ou une note, par son rang dans [`Document::notes`].
    Note(usize),
}

impl From<Speaker> for Target {
    fn from(speaker: Speaker) -> Self {
        match speaker {
            Speaker::Device(rank) => Self::Device(rank),
            Speaker::Cable(rank) => Self::Cable(rank),
            Speaker::Cables(set) => Self::Cables(set),
        }
    }
}

/// La marque d'un équipement.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mark {
    /// Au bout d'un câble de ce qui est survolé.
    Neighbour,
    /// Survolé.
    Hovered,
    /// Choisi.
    Selected,
    /// Au bout du câble en main : le port s'y choisit, y est choisi, ou s'y choisirait d'un clic.
    Plugged,
}

impl Mark {
    /// Toutes, dans l'ordre où elles se dessinent.
    pub const ALL: [Self; 4] = [Self::Neighbour, Self::Hovered, Self::Selected, Self::Plugged];
}

/// Ce qui est choisi, par ses rangs dans un plan.
#[derive(Debug, Default)]
pub(crate) struct Chosen {
    pub(crate) devices: HashSet<usize>,
    /// Le premier câble de chaque agrégat.
    pub(crate) cables: HashSet<usize>,
    /// Les renvois dont tous les câbles sont choisis.
    pub(crate) exits: HashSet<usize>,
    /// La première relation de chaque arc dont une au moins est choisie.
    pub(crate) relations: HashSet<usize>,
    pub(crate) areas: HashSet<usize>,
    pub(crate) notes: HashSet<usize>,
}

impl Chosen {
    /// L'objet choisi, s'il est seul.
    pub(crate) fn alone(&self) -> Option<Target> {
        let devices = self.devices.iter().copied().map(Target::Device);
        let cables = self.cables.iter().copied().map(Target::Cable);
        let exits = self.exits.iter().copied().map(Target::Exit);
        let relations = self.relations.iter().copied().map(Target::Relation);
        let areas = self.areas.iter().copied().map(Target::Area);
        let notes = self.notes.iter().copied().map(Target::Note);
        let lines = cables.chain(exits).chain(relations);
        let mut all = devices.chain(lines).chain(areas).chain(notes);
        let first = all.next();
        first.filter(|_| all.next().is_none())
    }

    /// L'équipement choisi, s'il est seul.
    pub(crate) fn device(&self) -> Option<usize> {
        match self.alone()? {
            Target::Device(rank) => Some(rank),
            Target::Cable(_)
            | Target::Cables(_)
            | Target::Exit(_)
            | Target::Relation(_)
            | Target::Area(_)
            | Target::Note(_) => None,
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        let has_lines = !self.cables.is_empty() || !self.exits.is_empty() || !self.relations.is_empty();
        self.devices.is_empty() && !has_lines && self.areas.is_empty() && self.notes.is_empty()
    }
}

/// Ce qui ressort du plan en ce moment.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Focus {
    devices: HashMap<usize, Mark>,
    cables: HashSet<usize>,
    chosen: HashSet<usize>,
    /// Les renvois qui ressortent, et ceux qui sont choisis.
    exits: HashSet<usize>,
    chosen_exits: HashSet<usize>,
    /// L'arc survolé et ceux qui sont choisis.
    relations: HashSet<usize>,
    /// Les étiquettes partagées qui parlent de l'un de ces câbles.
    sets: HashSet<usize>,
    fades: bool,
}

impl Focus {
    /// Les équipements marqués, dans un ordre quelconque.
    pub fn devices(&self) -> impl Iterator<Item = (usize, Mark)> {
        self.devices.iter().map(|(rank, mark)| (*rank, *mark))
    }

    /// La marque d'un équipement.
    pub fn mark(&self, device: usize) -> Option<Mark> {
        self.devices.get(&device).copied()
    }

    /// Les câbles épaissis, dans un ordre quelconque. Un agrégat y est une fois.
    pub fn cables(&self) -> impl Iterator<Item = usize> {
        self.cables.iter().copied()
    }

    /// Les câbles choisis, dans un ordre quelconque. Ils sont aussi parmi les câbles épaissis.
    pub fn chosen_cables(&self) -> impl Iterator<Item = usize> {
        self.chosen.iter().copied()
    }

    /// Vrai si ce câble est choisi.
    pub fn is_chosen_cable(&self, cable: usize) -> bool {
        self.chosen.contains(&cable)
    }

    /// Vrai si ce renvoi est choisi.
    pub fn is_chosen_exit(&self, exit: usize) -> bool {
        self.chosen_exits.contains(&exit)
    }

    /// Vrai si le reste du plan pâlit : au survol seulement. Survoler ce qui est déjà choisi n'y change rien, et rien ne pâlit
    /// quand plusieurs objets sont choisis.
    pub fn fades(&self) -> bool {
        self.fades
    }

    /// Vrai si un élément ressort. Il ne pâlit alors jamais.
    pub fn keeps(&self, target: Target) -> bool {
        match target {
            Target::Device(rank) => self.devices.contains_key(&rank),
            Target::Cable(rank) => self.cables.contains(&rank),
            Target::Cables(set) => self.sets.contains(&set),
            Target::Exit(rank) => self.exits.contains(&rank),
            Target::Relation(rank) => self.relations.contains(&rank),
            // Une zone est un fond : elle ne pâlit jamais.
            Target::Area(_) | Target::Note(_) => true,
        }
    }

    /// Tout ce qui ressort.
    pub fn kept(&self) -> impl Iterator<Item = Target> {
        let devices = self.devices.keys().copied().map(Target::Device);
        let sets = self.sets.iter().copied().map(Target::Cables);
        let exits = self.exits.iter().copied().map(Target::Exit);
        let cables = self.cables().map(Target::Cable);
        let relations = self.relations.iter().copied().map(Target::Relation);
        devices.chain(cables).chain(sets).chain(exits).chain(relations)
    }
}

/// Qui tient à qui dans un schéma. Calculé une fois par plan.
pub(crate) struct Ties {
    /// Ce que représente chaque élément de la scène.
    owners: Vec<Option<Target>>,
    /// Pour chaque câble, le premier de son agrégat : le sien s'il n'en a pas.
    bundles: Vec<usize>,
    /// Les câbles de chaque équipement.
    cables: Vec<Vec<usize>>,
    /// Les deux équipements de chaque câble.
    ends: Vec<Option<(usize, usize)>>,
    /// Les câbles dont parle chaque étiquette partagée.
    sets: Vec<Vec<usize>>,
    /// Pour chaque câble, les étiquettes partagées qui parlent de lui. Triés.
    sets_of: Vec<(usize, usize)>,
    /// Ce qui s'écrit à côté de chaque équipement, dans la scène.
    written: Vec<Vec<usize>>,
    /// Pour chaque renvoi, son élément dans la scène et son équipement ; et ceux de chaque équipement.
    exits: Vec<(usize, usize)>,
    exits_of: HashMap<usize, Vec<usize>>,
    /// Pour la première relation de chaque arc, sa place parmi ceux de la scène et ses deux équipements.
    arcs: HashMap<usize, (usize, [usize; 2])>,
}

impl Ties {
    /// Le premier câble de l'agrégat de chaque câble. À lire avant d'écrire les étiquettes, pour [`Ties::new`].
    pub(crate) fn bundles(document: &Document, layout: &Layout) -> Vec<usize> {
        let mut bundles: Vec<usize> = (0..document.links().len()).collect();
        for cable in &layout.cables {
            if let Some(bundle) = bundles.get_mut(cable.link) {
                *bundle = cable.bundle;
            }
        }
        bundles
    }

    pub(crate) fn new(document: &Document, drawing: &Drawing, bundles: Vec<usize>) -> Self {
        let links = document.links();
        let ends: Vec<_> = links
            .iter()
            .map(|link| Some((document.rank(&link.a.device)?, document.rank(&link.b.device)?)))
            .collect();
        let mut cables = vec![Vec::new(); document.devices().len()];
        // Les câbles d'un agrégat ont les mêmes bouts : le premier suffit.
        let first = |(rank, bundle): &(usize, &usize)| rank == *bundle;
        for (rank, _) in bundles.iter().enumerate().filter(first) {
            for device in ends[rank].iter().flat_map(|(a, b)| [*a, *b]) {
                if let Some(cables) = cables.get_mut(device) {
                    cables.push(rank);
                }
            }
        }
        let areas = document.areas().iter().enumerate();
        let areas: HashMap<&str, usize> = areas.map(|(rank, area)| (area.id.as_str(), rank)).collect();
        let area = |object: &str| areas.get(object).copied().map(Target::Area);
        let notes = document.notes().iter().enumerate();
        let notes: HashMap<&str, usize> = notes.map(|(rank, note)| (note.id.as_str(), rank)).collect();
        let ranks: HashMap<&str, usize> = links
            .iter()
            .zip(&bundles)
            .map(|(link, bundle)| (link.id.as_str(), *bundle))
            .collect();
        let cable = |object: &str| ranks.get(object).copied().map(Target::Cable);
        let device = |object: &str| document.rank(&ObjectId::new(object)).map(Target::Device);
        let items = &drawing.scene.items;
        // Les étiquettes sont à la fin, et disent elles-mêmes de quoi elles parlent.
        let drawn = items.len() - drawing.speakers.len().min(items.len());
        let mut exits: Vec<(usize, usize)> = Vec::new();
        let mut exits_of: HashMap<usize, Vec<usize>> = HashMap::new();
        let owners = items[..drawn].iter().enumerate();
        let owners = owners.map(|(place, item)| match item.shape {
            Shape::Exit(_) => {
                let rank = exits.len();
                let device = document.rank(&ObjectId::new(&*item.object))?;
                exits.push((place, device));
                exits_of.entry(device).or_default().push(rank);
                Some(Target::Exit(rank))
            }
            Shape::Path { .. } | Shape::Ring { .. } => cable(&item.object),
            Shape::Icon { .. } | Shape::Label { .. } => device(&item.object),
            Shape::Area(_) | Shape::Title(_) => area(&item.object),
            Shape::Note(_) => notes.get(&*item.object).copied().map(Target::Note),
        });
        let speakers = drawing
            .speakers
            .iter()
            .map(|speaker| Some(Target::from(*speaker)));
        let mut owners: Vec<Option<Target>> = owners.collect();
        owners.extend(speakers);
        let mut written = vec![Vec::new(); document.devices().len()];
        let labels = items.iter().zip(&owners).enumerate().rev();
        for (item, (_, owner)) in labels.take_while(|(_, (item, _))| matches!(item.shape, Shape::Label(_))) {
            if let Some(Target::Device(rank)) = owner
                && let Some(own) = written.get_mut(*rank)
            {
                own.push(item);
            }
        }
        let sets = drawing.labels.sets().to_vec();
        let mut sets_of: Vec<(usize, usize)> = sets
            .iter()
            .enumerate()
            .flat_map(|(set, cables)| cables.iter().map(move |cable| (*cable, set)))
            .collect();
        sets_of.sort_unstable();
        Self {
            owners,
            bundles,
            cables,
            ends,
            sets,
            sets_of,
            written,
            exits,
            exits_of,
            arcs: drawing
                .scene
                .relations
                .iter()
                .enumerate()
                .filter_map(|(place, arc)| Some((*arc.relations.first()?, (place, arc.ends))))
                .collect(),
        }
    }

    /// La place, parmi ceux de la scène, de l'arc dont c'est la première relation, et ses deux équipements.
    pub(crate) fn arc(&self, first: usize) -> Option<(usize, [usize; 2])> {
        self.arcs.get(&first).copied()
    }

    /// La première relation de chaque arc dessiné, et ses deux équipements, dans un ordre quelconque.
    pub(crate) fn drawn_relations(&self) -> impl Iterator<Item = (usize, [usize; 2])> {
        self.arcs.iter().map(|(first, (_, ends))| (*first, *ends))
    }

    /// L'élément d'un renvoi dans la scène, et l'équipement d'où il part.
    pub(crate) fn exit(&self, rank: usize) -> Option<(usize, usize)> {
        self.exits.get(rank).copied()
    }

    /// Les renvois d'un équipement, dans l'ordre.
    pub(crate) fn exits_of(&self, device: usize) -> &[usize] {
        self.exits_of.get(&device).map_or(&[], Vec::as_slice)
    }

    /// Ce qui s'écrit à côté de cet équipement : ses éléments dans la scène.
    pub(crate) fn written(&self, device: usize) -> &[usize] {
        self.written.get(device).map_or(&[], Vec::as_slice)
    }

    /// Ce que représente un élément de la scène.
    pub(crate) fn owner(&self, item: usize) -> Option<Target> {
        self.owners.get(item).copied().flatten()
    }

    /// Les câbles dessinés, chaque agrégat une fois.
    pub(crate) fn drawn_cables(&self) -> HashSet<usize> {
        let owners = self.owners.iter().flatten();
        let cables = owners.filter_map(|target| match target {
            Target::Cable(rank) => Some(*rank),
            Target::Device(_)
            | Target::Cables(_)
            | Target::Exit(_)
            | Target::Relation(_)
            | Target::Area(_)
            | Target::Note(_) => None,
        });
        cables.collect()
    }

    /// Le premier câble de l'agrégat de celui-ci.
    pub(crate) fn bundle(&self, cable: usize) -> Option<usize> {
        self.bundles.get(cable).copied()
    }

    /// Les câbles dont parle chaque étiquette partagée.
    pub(crate) fn sets(&self) -> &[Vec<usize>] {
        &self.sets
    }

    /// Les câbles dont parle une étiquette partagée.
    pub(crate) fn set(&self, set: usize) -> &[usize] {
        self.sets.get(set).map_or(&[], Vec::as_slice)
    }

    /// L'étiquette partagée qui parle exactement de ces câbles.
    pub(crate) fn set_of(&self, cables: &[usize]) -> Option<usize> {
        self.sets_with(*cables.first()?)
            .find(|set| self.set(*set) == cables)
    }

    /// Ce qui ressort pour ce survol et ce choix. Un équipement choisi seul montre ses câbles ; choisi avec d'autres, il n'a que sa
    /// marque.
    pub(crate) fn focus(&self, hovered: Option<Target>, chosen: &Chosen) -> Focus {
        // Rester sur l'objet qu'on vient de choisir ne doit pas pâlir le plan : on continue à travailler.
        let hovered = hovered.filter(|target| !self.is_chosen(*target, chosen));
        // Une zone survolée ne fait rien ressortir, et rien ne pâlit autour d'elle.
        let hovered = hovered.filter(|target| !matches!(target, Target::Area(_) | Target::Note(_)));
        let is_several = !chosen.is_empty() && chosen.alone().is_none();
        let mut focus = Focus {
            fades: hovered.is_some() && !is_several,
            chosen: chosen.cables.clone(),
            cables: chosen.cables.clone(),
            exits: chosen.exits.clone(),
            chosen_exits: chosen.exits.clone(),
            relations: chosen.relations.clone(),
            ..Focus::default()
        };
        let marked = chosen.devices.iter().map(|rank| (*rank, Mark::Selected));
        focus.devices.extend(marked);
        if let Some(rank) = chosen.device() {
            focus.cables.extend(self.cables_of(rank));
            focus.exits.extend(self.exits_of(rank));
        }
        let shown = match hovered {
            Some(Target::Device(rank)) => {
                focus.devices.insert(rank, Mark::Hovered);
                focus.exits.extend(self.exits_of(rank));
                self.cables_of(rank)
            }
            Some(Target::Exit(rank)) => {
                focus.exits.insert(rank);
                if let Some((_, device)) = self.exit(rank) {
                    focus.devices.entry(device).or_insert(Mark::Neighbour);
                }
                &[]
            }
            Some(Target::Relation(rank)) => {
                focus.relations.insert(rank);
                for device in self.arc(rank).into_iter().flat_map(|(_, ends)| ends) {
                    focus.devices.entry(device).or_insert(Mark::Neighbour);
                }
                &[]
            }
            Some(Target::Cable(ref rank)) => std::slice::from_ref(rank),
            Some(Target::Cables(set)) => self.set(set),
            Some(Target::Area(_) | Target::Note(_)) | None => &[],
        };
        for cable in shown {
            focus.cables.insert(*cable);
            for device in self
                .ends
                .get(*cable)
                .copied()
                .flatten()
                .into_iter()
                .flat_map(|(a, b)| [a, b])
            {
                focus.devices.entry(device).or_insert(Mark::Neighbour);
            }
        }
        for cable in &focus.cables {
            focus.sets.extend(self.sets_with(*cable));
        }
        focus
    }

    /// Ce qui ressort tant qu'un câble est en main : ce qui est choisi, et les équipements où il va. Rien ne pâlit, et aucun câble ne
    /// s'épaissit pour eux : on voit où l'on branche.
    pub(crate) fn plugging(&self, ends: &[usize], chosen: &Chosen) -> Focus {
        let mut focus = self.focus(None, chosen);
        focus
            .devices
            .extend(ends.iter().map(|rank| (*rank, Mark::Plugged)));
        focus
    }

    /// La même chose, avec ce qu'emporte une zone que l'on déplace : ses équipements ont le relief d'un voisin.
    pub(crate) fn carrying(&self, carried: impl Iterator<Item = usize>, chosen: &Chosen) -> Focus {
        let mut focus = self.focus(None, chosen);
        for rank in carried {
            focus.devices.entry(rank).or_insert(Mark::Neighbour);
        }
        focus
    }

    fn is_chosen(&self, target: Target, chosen: &Chosen) -> bool {
        match target {
            Target::Device(rank) => chosen.devices.contains(&rank),
            Target::Cable(rank) => chosen.cables.contains(&rank),
            Target::Cables(set) => self.set(set).iter().all(|cable| chosen.cables.contains(cable)),
            Target::Exit(rank) => chosen.exits.contains(&rank),
            Target::Relation(rank) => chosen.relations.contains(&rank),
            Target::Area(rank) => chosen.areas.contains(&rank),
            Target::Note(rank) => chosen.notes.contains(&rank),
        }
    }

    /// Les câbles de la page que désigne une cible : tous ceux d'un agrégat, tous ceux dont parle une étiquette.
    pub(crate) fn links_of(&self, target: Target) -> Vec<usize> {
        let firsts = match &target {
            Target::Device(_) | Target::Exit(_) | Target::Relation(_) | Target::Area(_) | Target::Note(_) => {
                &[]
            }
            Target::Cable(rank) => std::slice::from_ref(rank),
            Target::Cables(set) => self.set(*set),
        };
        let all = self.bundles.iter().enumerate();
        all.filter(|(_, bundle)| firsts.contains(bundle))
            .map(|(rank, _)| rank)
            .collect()
    }

    /// Les deux équipements d'un câble.
    pub(crate) fn ends(&self, cable: usize) -> Option<(usize, usize)> {
        self.ends.get(cable).copied().flatten()
    }

    /// Les étiquettes partagées qui parlent de ce câble.
    fn sets_with(&self, cable: usize) -> impl Iterator<Item = usize> {
        let start = self.sets_of.partition_point(|(other, _)| *other < cable);
        let own = self.sets_of[start..].iter();
        own.take_while(move |(other, _)| *other == cable)
            .map(|(_, set)| *set)
    }

    /// Les étiquettes à révéler : le nom de l'équipement ou les textes du câble choisi seul, et tout ce que montre le survol.
    pub(crate) fn wanted(&self, focus: &Focus, hovered: Option<Target>, chosen: &Chosen) -> Wanted {
        let selected = chosen.device();
        let own = match chosen.alone() {
            Some(Target::Cable(rank)) => Some(rank),
            _ => None,
        };
        let first = match hovered {
            Some(Target::Device(rank)) if !chosen.devices.contains(&rank) => Some(rank),
            _ => None,
        };
        let mut devices: Vec<usize> = first.into_iter().collect();
        // Le nom de ce que l'on branche se lit toujours.
        let plugged = focus.devices().filter(|(_, mark)| *mark == Mark::Plugged);
        let plugged = plugged.map(|(rank, _)| rank);
        devices.extend(plugged.filter(|rank| first != Some(*rank) && selected != Some(*rank)));
        devices.sort_unstable();
        let always = devices.len();
        if !focus.fades {
            return Wanted {
                chosen: selected,
                devices,
                always,
                cables: own.into_iter().collect(),
                ..Wanted::default()
            };
        }
        let mut others: Vec<usize> = focus
            .devices()
            .map(|(rank, _)| rank)
            .filter(|rank| first != Some(*rank) && selected != Some(*rank))
            .collect();
        others.sort_unstable();
        devices.append(&mut others);
        // Pas les câbles d'un équipement choisi : ils ressortent déjà.
        let mut cables = match hovered {
            Some(Target::Device(rank)) => self.cables_of(rank).to_vec(),
            Some(Target::Cable(rank)) => vec![rank],
            Some(Target::Cables(set)) => self.set(set).to_vec(),
            Some(Target::Exit(_) | Target::Relation(_) | Target::Area(_) | Target::Note(_)) | None => {
                Vec::new()
            }
        };
        cables.extend(own);
        cables.sort_unstable();
        cables.dedup();
        Wanted {
            chosen: selected,
            devices,
            always,
            cables,
            ..Wanted::default()
        }
    }

    fn cables_of(&self, device: usize) -> &[usize] {
        self.cables.get(device).map_or(&[], Vec::as_slice)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::{Session, Shown};
    use kyf_model::{Aggregate, CableShape, Cabling, Device, End, Link, Medium, Position};
    use kyf_scene::{Point, View};
    use std::sync::Arc;

    fn device(id: &str, x: f64, y: f64) -> Device {
        Device::new(ObjectId::new(id), "switch", id, Position { x, y })
    }

    fn link(id: &str, a: &str, b: &str) -> Link {
        let [id, a, b] = [id, a, b].map(ObjectId::new);
        Link::new(id, a, b, Medium::MultiModeFiber)
    }

    fn session(devices: Vec<Device>, links: Vec<Link>) -> Session {
        let mut session = Session::new(Document::new("Essai", devices, links).unwrap());
        session.resize(2000.0, 2000.0);
        session
    }

    fn look(session: &mut Session, zoom: f64) {
        session.set_view(View {
            zoom,
            origin: Point::new(-300.0, -300.0),
        });
    }

    /// Des points de chaque trait dessiné, avec la direction du trait et sa demi-épaisseur, en pixels.
    fn along(session: &Session) -> Vec<(Point, Point, f64)> {
        let view = session.view();
        let mut found = Vec::new();
        for item in &session.scene().items {
            let Shape::Path { path, stroke } = &item.shape else {
                continue;
            };
            let pen = view.pen(stroke.width);
            let mut points = Vec::new();
            let start = path.draw(&pen, |step| {
                let from = points.last().copied().unwrap_or(view.to_screen(path.start()));
                step.flatten(from, |point| points.push(point));
            });
            points.insert(0, start);
            for ends in points.windows(2) {
                let (dx, dy) = (ends[1].x - ends[0].x, ends[1].y - ends[0].y);
                let length = dx.hypot(dy);
                if length > 1e-6 {
                    let middle = Point::new((ends[0].x + ends[1].x) / 2.0, (ends[0].y + ends[1].y) / 2.0);
                    found.push((middle, Point::new(dx / length, dy / length), pen.width / 2.0));
                }
            }
        }
        found
    }

    #[test]
    fn un_cable_se_prend_a_six_pixels_de_son_trait_quelle_que_soit_sa_forme() {
        for shape in [CableShape::Straight, CableShape::Angled, CableShape::Curved] {
            let mut cable = link("c", "a", "b");
            cable.shape = Some(shape);
            let mut session = session(
                vec![device("a", 0.0, 0.0), device("b", 400.0, 260.0)],
                vec![cable],
            );
            for zoom in [0.4, 1.0, 4.0] {
                look(&mut session, zoom);
                let places = along(&session);
                // Un câble à angle et une courbe ont plus d'un segment : leurs coins et leur ventre y sont.
                assert!(shape == CableShape::Straight || zoom < 1.0 || places.len() > 5);
                for (at, way, half) in places {
                    let beside =
                        |away: f64| session.target_at(Point::new(at.x - way.y * away, at.y + way.x * away));
                    for side in [1.0, -1.0] {
                        let near = beside(side * (half + 5.5));
                        assert!(near.is_some(), "{shape:?} à {zoom} en {at:?}");
                    }
                    // Loin des coins et des équipements, un pixel de plus et il échappe.
                    if shape == CableShape::Straight {
                        assert_eq!(beside(0.0), Some(Target::Cable(0)));
                        assert_eq!(beside(half + 7.0), None);
                        assert_eq!(beside(-half - 7.0), None);
                    }
                }
            }
        }
    }

    #[test]
    fn un_equipement_passe_avant_un_cable_et_le_cable_le_plus_proche_gagne() {
        let devices = vec![
            device("a", 0.0, 0.0),
            device("b", 800.0, 0.0),
            device("devant", 400.0, 0.0),
            device("c", 0.0, 140.0),
            device("d", 800.0, 140.0),
        ];
        let mut session = session(devices, vec![link("haut", "a", "b"), link("bas", "c", "d")]);
        let at =
            |session: &Session, x: f64, y: f64| session.target_at(session.view().to_screen(Point::new(x, y)));
        look(&mut session, 1.0);
        // Le câble du haut passe derrière cet équipement.
        assert_eq!(at(&session, 400.0, 0.0), Some(Target::Device(2)));
        assert_eq!(at(&session, 200.0, 3.0), Some(Target::Cable(0)));
        assert_eq!(at(&session, 200.0, 70.0), None);
        // De loin, les deux zones de prise se touchent, et un équipement garde ses seize pixels.
        look(&mut session, 0.07);
        assert_eq!(at(&session, 220.0, 60.0), Some(Target::Cable(0)));
        assert_eq!(at(&session, 220.0, 80.0), Some(Target::Cable(1)));
        assert_eq!(at(&session, 100.0, 0.0), Some(Target::Device(0)));
    }

    /// Un agrégat de quatre ports : un seul câble dans le document, ou un par port.
    fn bundle(cables: usize) -> Session {
        let port = |rank: usize| ObjectId::new(format!("p{rank}"));
        let end = |device: &str, rank| End {
            device: ObjectId::new(device),
            interface: Some(port(rank)),
        };
        let mut links = vec![link("seul", "a", "c")];
        for rank in 0..cables {
            let id = ObjectId::new(format!("g{rank}"));
            links.push(Link::new(id, end("a", rank), end("b", rank), Medium::Dac));
        }
        let aggregate = |id: &str, device: &str| {
            Aggregate::new(
                ObjectId::new(id),
                ObjectId::new(device),
                "Po1",
                (0..4).map(port).collect(),
            )
        };
        let devices = vec![
            device("a", 0.0, 0.0),
            device("b", 500.0, 0.0),
            device("c", 0.0, 500.0),
        ];
        let document = Document::new("Essai", devices, links)
            .and_then(|document| document.with_aggregates(vec![aggregate("x", "a"), aggregate("y", "b")]))
            .unwrap()
            .with_cabling(Cabling::default());
        let mut session = Session::new(document);
        session.resize(4000.0, 4000.0);
        session
    }

    #[test]
    fn un_agregat_se_survole_d_un_bloc() {
        for cables in [1, 4] {
            let mut session = bundle(cables);
            let ring = session.scene().items.iter().find_map(|item| match item.shape {
                Shape::Ring { ellipse, .. } => Some(ellipse),
                _ => None,
            });
            let ring = ring.unwrap();
            for zoom in [0.3, 1.0, 4.0] {
                look(&mut session, zoom);
                let at = |x: f64, y: f64| session.target_at(session.view().to_screen(Point::new(x, y)));
                // Les traits et ce qui est entre eux, d'un bord à l'autre.
                for step in 0..=48 {
                    let y = ring.center.y - 12.0 + f64::from(step) / 2.0;
                    assert_eq!(
                        at(150.0, y),
                        Some(Target::Cable(1)),
                        "{cables} câbles, {y} à {zoom}"
                    );
                }
                // Le haut de l'ellipse dépasse des traits.
                let top = ring.center.y - ring.radii.0;
                assert_eq!(at(ring.center.x, top), Some(Target::Cable(1)));
                assert_eq!(at(150.0, ring.center.y - 12.0 - 12.0 / zoom), None);
            }
            session.hover_at(Some(session.view().to_screen(ring.center)));
            let focus = session.focus();
            assert_eq!(focus.cables().collect::<Vec<_>>(), [1]);
            assert_eq!(
                [0, 1, 2].map(|rank| focus.mark(rank)),
                [Some(Mark::Neighbour), Some(Mark::Neighbour), None]
            );
            // Tous les éléments de l'agrégat, ellipse et textes de ses deux bouts compris, tiennent au même.
            let kept = session
                .shown(0.0, 0.0, |_| false)
                .filter(|shown| shown.target == Some(Target::Cable(1)));
            assert_eq!(kept.count(), 7);
        }
    }

    #[test]
    fn les_cables_et_les_voisins_sont_ceux_du_document() {
        let mut session = Session::new(crate::samples::generated(500).unwrap());
        session.resize(1000.0, 1000.0);
        let document = session.document().clone();
        let ends = |link: &Link| [&link.a.device, &link.b.device].map(|id| document.rank(id).unwrap());
        for (rank, device) in document.devices().iter().enumerate().step_by(7) {
            session.reveal(&device.id);
            session.select(None);
            session.hover_at(Some(Point::new(500.0, 500.0)));
            assert_eq!(session.hovered(), Some(Target::Device(rank)));
            let focus = session.focus();
            assert!(focus.fades());
            let own = document.links().iter().filter(|link| ends(link).contains(&rank));
            let mut near: HashSet<usize> = own.flat_map(ends).collect();
            near.remove(&rank);
            assert_eq!(focus.mark(rank), Some(Mark::Hovered));
            let marked: HashSet<usize> = focus
                .devices()
                .filter_map(|(device, mark)| (mark == Mark::Neighbour).then_some(device))
                .collect();
            assert_eq!(marked, near, "{}", device.name);
            // Chaque élément de la scène ressort si son câble touche l'équipement, et pas autrement.
            for Shown { item, target, .. } in session.shown(1e9, 1e9, |_| false) {
                if let Some(Target::Cable(_)) = target {
                    let link = document
                        .links()
                        .iter()
                        .find(|link| link.id.as_str() == &*item.object);
                    let touches = ends(link.unwrap()).contains(&rank);
                    assert_eq!(target.is_some_and(|target| focus.keeps(target)), touches);
                }
            }
        }
    }

    #[test]
    fn rien_ne_palit_une_fois_choisi() {
        let devices = vec![
            device("a", 0.0, 0.0),
            device("b", 400.0, 0.0),
            device("c", 0.0, 400.0),
        ];
        let mut session = session(devices, vec![link("ab", "a", "b")]);
        look(&mut session, 1.0);
        let at = |session: &Session, x: f64, y: f64| Some(session.view().to_screen(Point::new(x, y)));
        let over = at(&session, 0.0, 0.0);
        session.hover_at(over);
        assert!(session.focus().fades());
        session.select(Some(ObjectId::new("a")));
        // Le pointeur n'a pas bougé : l'équipement est survolé et choisi.
        let focus = session.focus();
        assert!(!focus.fades() && focus.keeps(Target::Cable(0)));
        assert_eq!([0, 1].map(|rank| focus.mark(rank)), [Some(Mark::Selected), None]);
        // Survoler autre chose pâlit le reste, jamais ce qui est choisi.
        let over = at(&session, 0.0, 400.0);
        session.hover_at(over);
        let focus = session.focus();
        assert!(focus.fades() && focus.keeps(Target::Device(0)) && focus.keeps(Target::Cable(0)));
        assert_eq!(
            [0, 2].map(|rank| focus.mark(rank)),
            [Some(Mark::Selected), Some(Mark::Hovered)]
        );
        // Il reste choisi au bout d'un câble survolé.
        let over = at(&session, 200.0, 0.0);
        session.hover_at(over);
        let focus = session.focus();
        assert_eq!(
            [0, 1].map(|rank| focus.mark(rank)),
            [Some(Mark::Selected), Some(Mark::Neighbour)]
        );
        session.hover_at(None);
        assert!(!session.focus().fades());
    }

    #[test]
    fn bouger_sur_la_meme_cible_ne_recalcule_rien() {
        let mut session = session(
            vec![device("a", 0.0, 0.0), device("b", 400.0, 0.0)],
            vec![link("ab", "a", "b")],
        );
        look(&mut session, 1.0);
        session.hover_at(Some(Point::new(300.0, 300.0)));
        let before = Arc::clone(session.focus());
        for step in 0..20 {
            session.hover_at(Some(Point::new(290.0 + f64::from(step), 300.0)));
            session.select(None);
        }
        assert!(Arc::ptr_eq(&before, session.focus()));
    }
}
