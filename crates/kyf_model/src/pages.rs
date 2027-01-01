//! Les pages d'un document, et ce qu'un équipement ou un câble a sur chacune.
//!
//! Un équipement n'existe qu'une fois : ses réglages sont les mêmes partout, seule sa place change d'une page à l'autre. Un câble se
//! dessine là où ses deux bouts sont posés, avec un tracé par page.
//!
//! Une page se désigne par son rang dans [`Document::pages`]. Un document sans aucune page écrite en a une, de rang 0 et sans nom.

use crate::{
    Area, Device, Document, Landing, Link, ModelError, Note, ObjectId, Position, Relation, Sizes,
    has_valid_id, is_valid_trace, is_within, size,
};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// Pages d'un document, au plus.
pub const MAX_PAGES: usize = 200;
/// Caractères du nom d'une page, au plus.
pub const MAX_PAGE_NAME: usize = 80;
/// Places d'équipements d'un document, au plus : une par équipement et par page où il est.
pub const MAX_PRESENCES: usize = 100_000;
/// Tracés de câbles hors de leur propre page, au plus ; autant de routes retenues hors de celle-ci.
pub const MAX_TRACES: usize = 100_000;

/// Une page.
///
/// **Un objet qui ne dit pas sa page est sur la première.** Avant de changer la première page, déplacée ou retirée, il faut donc donner
/// la leur aux équipements, aux câbles, aux zones, aux notes et aux relations qui n'en disent pas : sinon ils passeraient sur la nouvelle
/// première. Un fichier de plusieurs pages, lui, l'écrit toujours : voir [`Document::explicit`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page {
    /// Identifiant unique dans le document.
    pub id: ObjectId,
    /// Son nom, [`MAX_PAGE_NAME`] caractères au plus. Il peut être vide.
    pub name: String,
}

/// La place d'un équipement sur une autre page que la sienne.
#[derive(Clone, Debug, PartialEq)]
pub struct Presence {
    /// La page.
    pub page: ObjectId,
    /// Son centre, sur cette page.
    pub position: Position,
}

/// Le tracé d'un câble sur une autre page que la sienne. Un document n'en accepte pas de vide : sans rien à dire, il n'y est pas.
#[derive(Clone, Debug, PartialEq)]
pub struct Trace {
    /// La page.
    pub page: ObjectId,
    /// Comme [`Link::waypoints`], sur cette page.
    pub waypoints: Vec<Position>,
    /// Comme [`Link::landing`].
    pub landing: Option<Landing>,
    /// Comme [`Link::bend`].
    pub bend: Option<f64>,
}

impl Trace {
    /// Vrai si le câble n'a aucun réglage à la main sur cette page.
    pub fn is_empty(&self) -> bool {
        self.waypoints.is_empty() && self.landing.is_none() && self.bend.is_none()
    }
}

/// Un ensemble de pages, par leurs rangs.
#[derive(Clone, Copy, Default)]
pub(crate) struct PageSet([u64; MAX_PAGES.div_ceil(64)]);

impl PageSet {
    /// Faux si elle y était déjà.
    fn insert(&mut self, page: usize) -> bool {
        let bit = 1 << (page % 64);
        let Some(word) = self.0.get_mut(page / 64) else {
            return false;
        };
        let is_new = *word & bit == 0;
        *word |= bit;
        is_new
    }

    /// Combien de pages sont dans `self` et dans `other`, sans être dans `but`.
    fn common(&self, other: &Self, but: &Self) -> usize {
        let words = self.0.iter().zip(&other.0).zip(&but.0);
        words
            .map(|((own, other), but)| (own & other & !but).count_ones() as usize)
            .sum()
    }
}

/// Contrôle les pages, et rend leurs rangs.
pub(crate) fn index(pages: &[Page]) -> Result<HashMap<ObjectId, usize>, ModelError> {
    let mut ranks = HashMap::with_capacity(pages.len());
    for (rank, page) in pages.iter().enumerate() {
        has_valid_id(&page.id)?;
        if !is_within(&page.name, MAX_PAGE_NAME) {
            return Err(ModelError::InvalidPageName(page.id.clone()));
        }
        if ranks.insert(page.id.clone(), rank).is_some() {
            return Err(ModelError::DuplicateId(page.id.clone()));
        }
    }
    Ok(ranks)
}

/// Le rang d'une page ; sans page, la première.
fn rank_in(ranks: &HashMap<ObjectId, usize>, page: Option<&ObjectId>) -> Option<usize> {
    page.map_or(Some(0), |page| ranks.get(page).copied())
}

/// Les pages d'un objet : la sienne, puis les autres. Refuse une page absente, ou citée deux fois.
fn pages_of<'a>(
    ranks: &HashMap<ObjectId, usize>,
    object: &ObjectId,
    own: Option<&'a ObjectId>,
    others: impl Iterator<Item = &'a ObjectId>,
) -> Result<PageSet, ModelError> {
    let mut all = PageSet::default();
    for page in [own].into_iter().chain(others.map(Some)) {
        let Some(rank) = rank_in(ranks, page) else {
            return Err(ModelError::MissingPage {
                object: object.clone(),
                page: page.cloned().unwrap_or_else(|| ObjectId::new("")),
            });
        };
        if !all.insert(rank) {
            return Err(ModelError::InvalidPresence(object.clone()));
        }
    }
    Ok(all)
}

/// Les pages de cet équipement. Refuse une place hors du plan.
pub(crate) fn of_device(ranks: &HashMap<ObjectId, usize>, device: &Device) -> Result<PageSet, ModelError> {
    if device.elsewhere.iter().any(|place| !place.position.is_valid()) {
        return Err(ModelError::InvalidPosition(device.id.clone()));
    }
    let others = device.elsewhere.iter().map(|place| &place.page);
    pages_of(ranks, &device.id, device.page.as_ref(), others)
}

/// Les pages où ce câble a un tracé, la sienne comprise. Refuse un tracé hors des bornes, ou vide.
pub(crate) fn of_link(ranks: &HashMap<ObjectId, usize>, link: &Link) -> Result<PageSet, ModelError> {
    for trace in &link.elsewhere {
        if !is_valid_trace(&trace.waypoints, trace.landing, trace.bend) {
            return Err(ModelError::InvalidRoute(link.id.clone()));
        }
        if trace.is_empty() {
            return Err(ModelError::InvalidPresence(link.id.clone()));
        }
    }
    let others = link.elsewhere.iter().map(|trace| &trace.page);
    pages_of(ranks, &link.id, link.page.as_ref(), others)
}

/// Refuse une relation qui cite une page absente, deux fois la même, ou qui a un tracé vide.
pub(crate) fn of_relation(ranks: &HashMap<ObjectId, usize>, relation: &Relation) -> Result<(), ModelError> {
    if relation.elsewhere.iter().any(|own| own.waypoints.is_empty()) {
        return Err(ModelError::InvalidPresence(relation.id.clone()));
    }
    let others = relation.elsewhere.iter().map(|own| &own.page);
    pages_of(ranks, &relation.id, relation.page.as_ref(), others).map(|_| ())
}

/// Les routes qu'un fichier peut retenir en plus : celles des câbles dessinés sur une page où ils n'ont pas de tracé à eux.
#[derive(Default)]
pub(crate) struct Recalled {
    devices: Vec<PageSet>,
    count: usize,
}

impl Recalled {
    pub fn device(&mut self, pages: PageSet) {
        self.devices.push(pages);
    }

    /// Un câble entre ces deux équipements, qui a déjà un tracé sur ces pages.
    pub fn link(&mut self, ends: [usize; 2], traced: &PageSet) {
        if let [Some(a), Some(b)] = ends.map(|rank| self.devices.get(rank)) {
            self.count += a.common(b, traced);
        }
    }

    /// Ce qu'elles prennent toutes, une fois écrites.
    pub fn size(&self, pages: &[Page]) -> usize {
        let longest = pages.iter().map(|page| size::text(page.id.as_str())).max();
        self.count.min(MAX_TRACES) * size::recalled(longest.unwrap_or_default())
    }
}

impl Document {
    /// Les pages, dans l'ordre. Vide pour un document d'une seule page sans nom : voir [`Document::page_count`].
    pub fn pages(&self) -> &[Page] {
        &self.pages
    }

    /// La page que le fichier écrit pour un objet qui n'en dit rien : la première, dès qu'il y en a deux.
    fn said_page(&self) -> Option<&ObjectId> {
        let first = self.pages.first().filter(|_| self.pages.len() > 1);
        first.map(|page| &page.id)
    }

    /// Ce qu'elle prend, une fois écrite.
    pub(crate) fn unsaid(&self) -> usize {
        size::own_page(self.said_page())
    }

    /// Le même schéma, tel qu'un fichier le rend : dès deux pages, chaque équipement, chaque câble, chaque zone, chaque note et chaque
    /// relation y dit la sienne.
    pub fn explicit(&self) -> Cow<'_, Self> {
        let Some(first) = self.said_page() else {
            return Cow::Borrowed(self);
        };
        let devices = self.devices.iter().map(|device| &device.page);
        let links = self.links.iter().map(|link| &link.page);
        let areas = self.areas.iter().map(|area| &area.page);
        let notes = self.notes.iter().map(|note| &note.page);
        let relations = self.relations.iter().map(|relation| &relation.page);
        let drawn = areas.chain(notes).chain(relations);
        if devices.chain(links).chain(drawn).all(Option::is_some) {
            return Cow::Borrowed(self);
        }
        let mut said = self.clone();
        let devices = said.devices.iter_mut().map(|device| &mut device.page);
        let links = said.links.iter_mut().map(|link| &mut link.page);
        let areas = said.areas.iter_mut().map(|area| &mut area.page);
        let notes = said.notes.iter_mut().map(|note| &mut note.page);
        let relations = said.relations.iter_mut().map(|relation| &mut relation.page);
        for page in devices.chain(links).chain(areas).chain(notes).chain(relations) {
            page.get_or_insert_with(|| first.clone());
        }
        // Sa taille comptait déjà ces pages.
        Cow::Owned(said)
    }

    /// Combien de pages il a : au moins une.
    pub fn page_count(&self) -> usize {
        self.pages.len().max(1)
    }

    /// Le rang d'une page. `None` : la page d'un objet qui n'en dit rien, donc la première.
    pub fn page_rank(&self, page: Option<&ObjectId>) -> Option<usize> {
        rank_in(&self.page_index, page)
    }

    /// Où est cet équipement sur la page de ce rang. `None` s'il n'y est pas.
    pub fn place_on(&self, device: &Device, page: usize) -> Option<Position> {
        if self.page_rank(device.page.as_ref()) == Some(page) {
            return Some(device.position);
        }
        let id = &self.pages.get(page)?.id;
        let mut others = device.elsewhere.iter();
        others.find_map(|place| (place.page == *id).then_some(place.position))
    }

    /// Les rangs des pages où est cet équipement : la sienne d'abord, puis les autres, dans l'ordre où il les dit.
    pub fn pages_of<'a>(&'a self, device: &'a Device) -> impl Iterator<Item = usize> + 'a {
        let others = device.elsewhere.iter().map(|place| Some(&place.page));
        [device.page.as_ref()]
            .into_iter()
            .chain(others)
            .filter_map(|page| self.page_rank(page))
    }

    /// Vrai si ce câble se dessine sur la page de ce rang : ses deux bouts y sont.
    pub fn shows(&self, link: &Link, page: usize) -> bool {
        let is_here = |id: &ObjectId| {
            let device = self.device(id);
            device.is_some_and(|device| self.place_on(device, page).is_some())
        };
        is_here(&link.a.device) && is_here(&link.b.device)
    }

    /// Ce câble avec le tracé qu'il a sur la page de ce rang, et rien d'une autre page.
    fn traced_on(&self, link: &Link, page: usize) -> Link {
        let is_own = self.page_rank(link.page.as_ref()) == Some(page);
        let id = self.pages.get(page).map(|page| &page.id);
        let mut others = link.elsewhere.iter();
        let trace = others.find(|trace| !is_own && Some(&trace.page) == id);
        let (waypoints, landing, bend) = match trace {
            _ if is_own => (link.waypoints.clone(), link.landing, link.bend),
            Some(trace) => (trace.waypoints.clone(), trace.landing, trace.bend),
            None => (Vec::new(), None, None),
        };
        Link {
            id: link.id.clone(),
            a: link.a.clone(),
            b: link.b.clone(),
            page: None,
            waypoints,
            landing,
            bend,
            elsewhere: Vec::new(),
            details: link.details.clone(),
            ..*link
        }
    }

    /// Ce que montre la page de ce rang : un document d'une seule page, aux mêmes identifiants et dans le même ordre. Un rang qui n'existe
    /// pas vaut la première. Un document qui n'a qu'une page est rendu tel quel, sans copie.
    ///
    /// Un port qu'un câble prend, sans que ce câble se dessine ici, y est marqué « câblé ailleurs ». Ce document sert à dessiner et à
    /// exporter ; **les commandes se donnent au document entier**, et rien d'ici n'y retourne.
    #[must_use]
    pub fn on_page(self: &Arc<Self>, page: usize) -> Arc<Self> {
        if self.pages.len() < 2 {
            return Arc::clone(self);
        }
        let page = if page < self.pages.len() { page } else { 0 };
        let mut index = HashMap::new();
        let mut devices: Vec<Device> = Vec::new();
        for device in &self.devices {
            let Some(position) = self.place_on(device, page) else {
                continue;
            };
            index.insert(device.id.clone(), devices.len());
            devices.push(Device {
                position,
                page: None,
                elsewhere: Vec::new(),
                ..device.clone()
            });
        }
        let mut links = Vec::new();
        let mut leaving = Vec::new();
        let mut taken: HashMap<usize, HashSet<&ObjectId>> = HashMap::new();
        for link in &self.links {
            let ends = [&link.a, &link.b].map(|end| (index.get(&end.device), end.interface.as_ref()));
            if let [(Some(_), _), (Some(_), _)] = ends {
                links.push(self.traced_on(link, page));
                continue;
            }
            if ends.iter().any(|(device, _)| device.is_some()) {
                leaving.push(link);
            }
            for (device, port) in ends {
                if let (Some(device), Some(port)) = (device, port) {
                    taken.entry(*device).or_default().insert(port);
                }
            }
        }
        for (device, ids) in taken {
            let ports = devices.get_mut(device).map(|device| &mut device.interfaces);
            for port in ports.into_iter().flatten() {
                port.wired_elsewhere |= ids.contains(&port.id);
            }
        }
        let aggregates = self.aggregates.iter();
        let aggregates: Vec<_> = aggregates
            .filter(|aggregate| index.contains_key(&aggregate.device))
            .cloned()
            .collect();
        let here = |own: Option<&ObjectId>| self.page_rank(own) == Some(page);
        let areas = self.areas.iter().filter(|area| here(area.page.as_ref()));
        let areas = areas.map(|area| Area {
            page: None,
            ..area.clone()
        });
        let notes = self.notes.iter().filter(|note| here(note.page.as_ref()));
        let notes = notes.map(|note| Note {
            page: None,
            ..note.clone()
        });
        let relations = self.relations.iter();
        let relations = relations.filter(|own| index.contains_key(&own.a) && index.contains_key(&own.b));
        let id = self.pages.get(page).map(|page| &page.id);
        let relations = relations.map(|own| {
            let mut others = own.elsewhere.iter();
            let waypoints = if here(own.page.as_ref()) {
                own.waypoints.clone()
            } else {
                let course = others.find(|course| Some(&course.page) == id);
                course.map_or_else(Vec::new, |course| course.waypoints.clone())
            };
            Relation {
                id: own.id.clone(),
                a: own.a.clone(),
                b: own.b.clone(),
                name: own.name.clone(),
                page: None,
                waypoints,
                elsewhere: Vec::new(),
                ..*own
            }
        });
        let (areas, notes): (Vec<_>, Vec<_>) = (areas.collect(), notes.collect());
        let beyond = self.leaving(&leaving, &index);
        let relations: Vec<Relation> = relations.collect();
        let sizes = Sizes {
            areas: size::lines("areas", &areas, size::area),
            notes: size::lines("notes", &notes, size::note),
            relations: size::lines("relations", &relations, size::relation),
            objects: size::text(&self.title)
                + devices.iter().map(size::device).sum::<usize>()
                + links.iter().map(size::link).sum::<usize>(),
            aggregates: aggregates.iter().map(size::aggregate).sum(),
            ..self.sizes
        };
        Arc::new(Self {
            title: self.title.clone(),
            pages: Vec::new(),
            page_index: HashMap::new(),
            devices,
            links,
            aggregates,
            cabling: self.cabling,
            vlans: self.vlans.clone(),
            labels: self.labels,
            areas,
            notes,
            relations,
            description: self.description.clone(),
            view: self.view,
            ignored: self.ignored.clone(),
            beyond,
            index,
            sizes,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Aggregate, Counted, Course, End, Extent, Interface, MAX_COORDINATE, MAX_WAYPOINTS, Medium, NoteKind,
        RelationKind, Vlan, VlanId,
    };

    fn id(text: impl AsRef<str>) -> ObjectId {
        ObjectId::new(text)
    }

    fn at(x: f64) -> Position {
        Position { x, y: -x }
    }

    fn page(name: &str) -> Page {
        Page {
            id: id(name),
            name: format!("Page {name}"),
        }
    }

    fn device(name: &str, home: Option<&str>, others: &[(&str, f64)]) -> Device {
        let places = others.iter().map(|(page, x)| Presence {
            page: id(page),
            position: at(*x),
        });
        Device {
            page: home.map(id),
            elsewhere: places.collect(),
            interfaces: ["1", "2"].map(|port| Interface::new(id(port), port)).to_vec(),
            ..Device::new(id(name), "switch", name, at(1.0))
        }
    }

    fn link(name: &str, [a, b]: [&str; 2], home: Option<&str>) -> Link {
        let end = |device: &str| End {
            device: id(device),
            interface: Some(id("1")),
        };
        Link {
            page: home.map(id),
            ..Link::new(id(name), end(a), end(b), Medium::Dac)
        }
    }

    fn trace(page: &str, points: usize) -> Trace {
        Trace {
            page: id(page),
            waypoints: vec![at(3.0); points],
            landing: None,
            bend: None,
        }
    }

    /// Trois pages : `a` partout, `b` sur les deux premières, `c` sur la troisième, `d` sur la deuxième.
    fn three() -> Arc<Document> {
        let devices = vec![
            device("a", None, &[("p2", 20.0), ("p3", 30.0)]),
            device("b", Some("p2"), &[("p1", 21.0)]),
            device("c", Some("p3"), &[]),
            device("d", Some("p2"), &[]),
        ];
        let mut both = link("ab", ["a", "b"], None);
        both.bend = Some(5.0);
        both.elsewhere = vec![trace("p2", 2)];
        let links = vec![
            both,
            link("ac", ["a", "c"], Some("p3")),
            link("dc", ["d", "c"], None),
        ];
        let pages = ["p1", "p2", "p3"].map(page).to_vec();
        let members = || vec![id("1"), id("2")];
        let document = Document::paged("Trois pages", pages, devices, links).unwrap();
        let aggregates = vec![
            Aggregate::new(id("x"), id("a"), "Po1", members()),
            Aggregate::new(id("y"), id("c"), "Po2", members()),
        ];
        let vlan = Vlan {
            id: id("v"),
            number: VlanId::MIN,
            name: "Voix".to_owned(),
            color: None,
            details: None,
        };
        let document = document.with_aggregates(aggregates).unwrap();
        let document = document.with_vlans(vec![vlan]).unwrap();
        let size = Extent {
            width: 90.0,
            height: 40.0,
        };
        let area = |name: &str, home: Option<&str>| Area {
            page: home.map(id),
            ..Area::new(id(name), at(0.0), size)
        };
        let note = |name: &str, home: Option<&str>| Note {
            page: home.map(id),
            ..Note::new(id(name), NoteKind::Info, name, at(0.0))
        };
        let relation = |name: &str, [a, b]: [&str; 2], home: Option<&str>| Relation {
            page: home.map(id),
            ..Relation::new(id(name), RelationKind::Hosting, id(a), id(b))
        };
        let mut hosting = relation("r1", ["a", "b"], None);
        hosting.waypoints = vec![at(3.0)];
        hosting.elsewhere = vec![Course {
            page: id("p2"),
            waypoints: vec![at(4.0); 2],
        }];
        let relations = vec![hosting, relation("r2", ["a", "c"], Some("p3"))];
        let areas = vec![area("z1", None), area("z2", Some("p2"))];
        let notes = vec![note("n1", Some("p3")), note("n2", None)];
        let document = document.with_areas(areas).unwrap().with_notes(notes).unwrap();
        Arc::new(document.with_relations(relations).unwrap())
    }

    /// Le même document, construit d'un coup : ses tailles sont refaites.
    fn rebuilt(own: &Document) -> Document {
        let (devices, links) = (own.devices().to_vec(), own.links().to_vec());
        let new = Document::paged(own.title(), own.pages().to_vec(), devices, links)
            .and_then(|new| new.with_aggregates(own.aggregates().to_vec()))
            .and_then(|new| new.with_vlans(own.vlans().to_vec()))
            .and_then(|new| new.with_areas(own.areas().to_vec()))
            .and_then(|new| new.with_notes(own.notes().to_vec()))
            .and_then(|new| new.with_relations(own.relations().to_vec()))
            .unwrap();
        // Ce qu'une page laisse voir des autres ne se construit pas à part, et ne pèse rien.
        let beyond = own.beyond.clone();
        Document { beyond, ..new }
    }

    fn names<'a>(ids: impl Iterator<Item = &'a ObjectId>) -> String {
        ids.map(ObjectId::as_str).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn une_page_montre_ce_qui_y_est_pose() {
        let document = three();
        for (rank, devices, links, aggregates, drawn) in [
            (0, "a b", "ab", "x", "z1 n2 r1"),
            (1, "a b d", "ab", "x", "z2 r1"),
            (2, "a c", "ac", "x y", "n1 r2"),
            // Une page qui n'existe pas vaut la première.
            (9, "a b", "ab", "x", "z1 n2 r1"),
        ] {
            let shown = document.on_page(rank);
            assert_eq!(names(shown.devices().iter().map(|device| &device.id)), devices);
            assert_eq!(names(shown.links().iter().map(|link| &link.id)), links);
            assert_eq!(names(shown.aggregates().iter().map(|own| &own.id)), aggregates);
            let areas = shown.areas().iter().map(|own| &own.id);
            let notes = shown.notes().iter().map(|own| &own.id);
            let relations = shown.relations().iter().map(|own| &own.id);
            assert_eq!(names(areas.chain(notes).chain(relations)), drawn);
            assert_eq!((shown.title(), shown.vlans().len()), ("Trois pages", 1));
            assert!(shown.pages().is_empty() && shown.page_count() == 1);
            // Le même document que s'il avait été construit ainsi : rien ne parle plus d'une page, et sa taille est juste.
            let again = rebuilt(&shown);
            assert_eq!(*shown, again);
            assert_eq!(shown.size(), again.size());
        }
    }

    #[test]
    fn chaque_page_a_ses_places_et_ses_traces() {
        let document = three();
        let places = |rank: usize| {
            let shown = document.on_page(rank);
            let places = shown.devices().iter().map(|device| device.position.x);
            places.collect::<Vec<f64>>()
        };
        assert_eq!(places(0), [1.0, 21.0]);
        assert_eq!(places(1), [20.0, 1.0, 1.0]);
        assert_eq!(places(2), [30.0, 1.0]);
        let traced = |rank: usize| {
            let shown = document.on_page(rank);
            let link = &shown.links()[0];
            (link.waypoints.len(), link.bend)
        };
        assert_eq!(traced(0), (0, Some(5.0)));
        assert_eq!(traced(1), (2, None));
        let course = |rank: usize| document.on_page(rank).relations()[0].waypoints.clone();
        assert_eq!(
            [course(0), course(1), course(2)],
            [vec![at(3.0)], vec![at(4.0); 2], vec![]]
        );
        assert_eq!((document.trace_count(), document.waypoint_count()), (2, 5));

        let (a, b) = (&document.devices()[0], &document.devices()[1]);
        assert_eq!(document.place_on(a, 2), Some(at(30.0)));
        assert_eq!(document.place_on(b, 2), None);
        assert_eq!(document.place_on(b, 7), None);
        assert_eq!(document.pages_of(b).collect::<Vec<_>>(), [1, 0]);
        let shows = |link: usize| [0, 1, 2].map(|page| document.shows(&document.links()[link], page));
        assert_eq!(shows(0), [true, true, false]);
        // Ses deux bouts n'ont pas de page en commun.
        assert_eq!(shows(2), [false; 3]);
    }

    #[test]
    fn un_port_cable_sur_une_autre_page_y_est_pris() {
        let document = three();
        let wired = |rank: usize| {
            let shown = document.on_page(rank);
            let devices = shown.devices().iter();
            let ports = devices.map(|device| {
                let ports = device.interfaces.iter().filter(|port| port.wired_elsewhere);
                format!(
                    "{}{}",
                    device.id,
                    ports.map(|port| &*port.name).collect::<String>()
                )
            });
            ports.collect::<Vec<_>>().join(" ")
        };
        // Le câble « ac » part de la troisième page, « dc » n'est dessiné nulle part.
        assert_eq!(wired(0), "a1 b");
        assert_eq!(wired(1), "a1 b d1");
        assert_eq!(wired(2), "a1 c1");
        assert!(!document.devices()[0].interfaces[0].wired_elsewhere);
    }

    #[test]
    fn une_seule_page_ne_se_copie_pas() {
        let bare = Arc::new(Document::new("", vec![device("a", None, &[])], vec![]).unwrap());
        assert!(Arc::ptr_eq(&bare.on_page(0), &bare));
        assert_eq!((bare.page_count(), bare.page_rank(None)), (1, Some(0)));
        assert_eq!(bare.place_on(&bare.devices()[0], 0), Some(at(1.0)));
        assert_eq!(bare.place_on(&bare.devices()[0], 1), None);
        let named = Document::paged("", vec![page("p")], vec![device("a", Some("p"), &[])], vec![]);
        let named = Arc::new(named.unwrap());
        assert!(Arc::ptr_eq(&named.on_page(0), &named));
        assert_eq!(named.place_on(&named.devices()[0], 0), Some(at(1.0)));
    }

    #[test]
    fn dire_la_page_de_chacun_ne_change_ni_le_schema_ni_sa_taille() {
        let document = three();
        let said = document.explicit();
        let devices = said.devices().iter().map(|device| &device.page);
        let links = said.links().iter().map(|link| &link.page);
        let areas = said.areas().iter().map(|area| &area.page);
        let notes = said.notes().iter().map(|note| &note.page);
        let relations = said.relations().iter().map(|relation| &relation.page);
        let drawn = areas.chain(notes).chain(relations);
        assert!(devices.chain(links).chain(drawn).all(Option::is_some));
        assert!(matches!(said, Cow::Owned(_)));
        assert_eq!(said.size(), document.size());
        let said = Arc::new(said.into_owned());
        for page in 0..3 {
            assert_eq!(said.on_page(page), document.on_page(page));
        }
        assert!(matches!(said.explicit(), Cow::Borrowed(_)));
        assert_eq!(rebuilt(&said), *said);
        assert!(matches!(document.on_page(1).explicit(), Cow::Borrowed(_)));
    }

    #[test]
    fn un_message_ne_rend_pas_un_identifiant_tel_quel() {
        let trap = format!("\u{202e}{}", "x".repeat(300));
        for broken in [
            device(&trap, Some("z"), &[]),
            device(&trap, Some("z\u{202e}"), &[]),
            device(&trap[..40], None, &[("p1", 0.0)]),
        ] {
            let pages = ["p1", "p2"].map(page).to_vec();
            let text = Document::paged("", pages, vec![broken], vec![]);
            let text = text.unwrap_err().to_string();
            assert!(!text.contains('\u{202e}') && text.len() < 200, "{text}");
        }
    }

    #[test]
    fn une_page_absente_ou_citee_deux_fois_est_refusee() {
        let pages = || ["p1", "p2"].map(page).to_vec();
        let of_device = |home, others: &[(&str, f64)]| {
            let refused = Document::paged("", pages(), vec![device("a", home, others)], vec![]);
            refused.map_or_else(|error| error.code(), |_| "")
        };
        assert_eq!(of_device(Some("p2"), &[("p1", 0.0)]), "");
        assert_eq!(of_device(Some("z"), &[]), "MDL-015");
        assert_eq!(of_device(None, &[("z", 0.0)]), "MDL-015");
        // Sans page, il est déjà sur la première.
        assert_eq!(of_device(None, &[("p1", 0.0)]), "MDL-017");
        assert_eq!(of_device(Some("p1"), &[("p2", 0.0), ("p2", 1.0)]), "MDL-017");
        assert_eq!(of_device(None, &[("p2", MAX_COORDINATE + 1.0)]), "MDL-003");
        assert_eq!(of_device(None, &[("p2", f64::NAN)]), "MDL-003");
        let of_link = |home, elsewhere: Vec<Trace>| {
            let link = Link {
                elsewhere,
                ..link("l", ["a", "a"], home)
            };
            let refused = Document::paged("", pages(), vec![device("a", None, &[])], vec![link]);
            refused.map_or_else(|error| error.code(), |_| "")
        };
        assert_eq!(of_link(Some("p2"), vec![trace("p1", 1)]), "");
        assert_eq!(of_link(Some("z"), vec![]), "MDL-015");
        assert_eq!(of_link(None, vec![trace("z", 1)]), "MDL-015");
        assert_eq!(of_link(None, vec![trace("p1", 1)]), "MDL-017");
        assert_eq!(of_link(None, vec![trace("p2", 0)]), "MDL-017");
        assert_eq!(of_link(None, vec![trace("p2", MAX_WAYPOINTS + 1)]), "MDL-004");
        // Un schéma sans page écrite n'en a aucune à citer.
        let refused = Document::new("", vec![device("a", Some("p1"), &[])], vec![]).unwrap_err();
        let text = refused.to_string();
        assert!(text.starts_with("MDL-015") && text.contains("p1"), "{text}");
    }

    #[test]
    fn une_page_partage_les_identifiants_des_autres_objets() {
        let named = |page_id: &str| {
            let devices = vec![device("a", None, &[]), device("b", None, &[])];
            Document::paged(
                "",
                vec![page(page_id)],
                devices,
                vec![link("l", ["a", "b"], None)],
            )
        };
        for taken in ["a", "l"] {
            assert_eq!(named(taken).unwrap_err(), ModelError::DuplicateId(id(taken)));
        }
        let twice = Document::paged("", vec![page("p"), page("p")], vec![], vec![]);
        assert_eq!(twice.unwrap_err().code(), "MDL-001");
        assert_eq!(named("").unwrap_err().code(), "MDL-011");
        let document = named("p").unwrap();
        let aggregate = Aggregate::new(id("p"), id("a"), "", vec![id("1")]);
        assert_eq!(
            document
                .clone()
                .with_aggregates(vec![aggregate])
                .unwrap_err()
                .code(),
            "MDL-001"
        );
        let vlan = Vlan {
            id: id("p"),
            number: VlanId::MIN,
            name: String::new(),
            color: None,
            details: None,
        };
        assert_eq!(document.with_vlans(vec![vlan]).unwrap_err().code(), "MDL-001");
    }

    #[test]
    fn les_pages_ont_leurs_bornes() {
        let pages = |count: usize| {
            (0..count)
                .map(|rank| page(&format!("p{rank}")))
                .collect::<Vec<_>>()
        };
        let many = |count| Document::paged("", pages(count), vec![], vec![]);
        assert_eq!(many(MAX_PAGES).unwrap().pages().len(), MAX_PAGES);
        assert_eq!(
            many(MAX_PAGES + 1).unwrap_err(),
            ModelError::TooMany(Counted::Pages)
        );
        let named = |count: usize| Page {
            name: "é".repeat(count),
            ..page("p")
        };
        let one = |page| Document::paged("", vec![page], vec![], vec![]);
        assert!(one(named(MAX_PAGE_NAME)).is_ok());
        assert_eq!(one(named(MAX_PAGE_NAME + 1)).unwrap_err().code(), "MDL-016");

        // Chaque équipement sur toutes les pages, chaque câble avec un tracé sur chacune.
        let everywhere = |count: usize| {
            let others: Vec<String> = (1..MAX_PAGES).map(|rank| format!("p{rank}")).collect();
            let others: Vec<(&str, f64)> = others.iter().map(|page| (&**page, 0.0)).collect();
            let all = (0..count).map(|rank| device(&format!("d{rank}"), None, &others));
            all.collect::<Vec<_>>()
        };
        let full = MAX_PRESENCES / MAX_PAGES;
        let spread = |count| Document::paged("", pages(MAX_PAGES), everywhere(count), vec![]);
        assert!(spread(full).is_ok());
        assert_eq!(
            spread(full + 1).unwrap_err(),
            ModelError::TooMany(Counted::Presences)
        );
        let traced = |count: usize, points: usize| {
            let links = (0..count).map(|rank| Link {
                elsewhere: (1..MAX_PAGES)
                    .map(|page| Trace {
                        bend: Some(1.0),
                        ..trace(&format!("p{page}"), points)
                    })
                    .collect(),
                ..link(&format!("l{rank}"), ["d0", "d0"], None)
            });
            Document::paged("", pages(MAX_PAGES), everywhere(1), links.collect())
        };
        let full = MAX_TRACES / (MAX_PAGES - 1);
        assert!(traced(full, 0).is_ok());
        assert_eq!(
            traced(full + 1, 0).unwrap_err(),
            ModelError::TooMany(Counted::Traces)
        );
        // Les points de toutes les pages comptent ensemble.
        assert_eq!(
            traced(16, MAX_WAYPOINTS).unwrap_err(),
            ModelError::TooMany(Counted::Waypoints)
        );
    }

    #[test]
    fn changer_de_pages_s_annule() {
        let start = three();
        // La première page change de rang : ce qui ne disait pas la sienne la dit d'abord.
        let mut turned = start.explicit().into_owned();
        turned.pages.rotate_left(1);
        turned.pages[0].name = "Étage".to_owned();
        let turned = Arc::new(rebuilt(&turned));
        let patch = start.changes_to(&turned);
        assert!(!patch.is_empty() && !patch.pages.is_empty() && patch.weight() > 0);
        assert_eq!(start.apply(&patch).unwrap(), *turned);
        assert_eq!(turned.apply(&patch.reversed()).unwrap(), *start);
        // Chaque page montre la même chose qu'avant, à un autre rang. Ses renvois, eux, peuvent mener ailleurs.
        let own = |document: &Arc<Document>, page: usize| Document {
            beyond: None,
            ..Document::clone(&document.on_page(page))
        };
        for (before, after) in [(0, 2), (1, 0), (2, 1)] {
            assert_eq!(own(&start, before), own(&turned, after));
        }
        // Une page retirée avec ce qui la cite encore : refus, rien ne change.
        let gone = crate::Patch {
            pages: vec![crate::Change::removed(2, start.pages()[2].clone())],
            ..crate::Patch::default()
        };
        assert_eq!(start.apply(&gone).unwrap_err().code(), "MDL-015");
    }
}
