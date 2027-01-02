//! Ne garder d'un schéma que certaines de ses pages. Rien de ce qui ne vient que d'une page laissée n'y reste.

use kyf_exchange::drawio::{Taken, main_shape};
use kyf_model::{
    Cabling, Device, Document, Link, MAX_PAGES, ModelError, ObjectId, Presence, Relation, Trace, Vlan,
};
use std::collections::{HashMap, HashSet};

/// Des pages, par leurs rangs : un bit pour chacune.
type Pages = [u64; MAX_PAGES.div_ceil(64)];

fn mark(bits: &mut [u64], at: usize) {
    if let Some(word) = bits.get_mut(at / 64) {
        *word |= 1 << (at % 64);
    }
}

fn both(a: Pages, b: Pages) -> Pages {
    std::array::from_fn(|at| a[at] & b[at])
}

fn is_empty(pages: Pages) -> bool {
    pages == Pages::default()
}

/// Un schéma, vu par les pages que l'on en garde.
pub(super) struct Keep<'a> {
    pub document: &'a Document,
    /// Chaque page, dans l'ordre : vrai si elle est gardée.
    pub pages: &'a [bool],
    /// Les VLAN que l'on garde.
    pub vlans: &'a [Vlan],
    /// Vrai si la forme des câbles se décide d'après les pages, et non d'après le fichier.
    pub is_by_page: bool,
}

/// Ce que devient un câble ou une relation.
#[derive(Clone, Copy, PartialEq)]
enum Fate {
    Kept,
    /// Il mène à un équipement laissé, ou n'est dessiné que sur des pages laissées.
    Cut,
    /// Aucun de ses équipements n'est gardé.
    Gone,
}

impl Keep<'_> {
    fn holds(&self, page: Option<&ObjectId>) -> bool {
        let rank = self.document.page_rank(page);
        rank.and_then(|rank| self.pages.get(rank)) == Some(&true)
    }

    fn kept(&self) -> Pages {
        let mut kept = Pages::default();
        for (rank, _) in self.pages.iter().enumerate().filter(|(_, is_kept)| **is_kept) {
            mark(&mut kept, rank);
        }
        kept
    }

    /// Les pages de chaque équipement, dans l'ordre.
    fn places(&self) -> Vec<Pages> {
        let devices = self.document.devices().iter();
        let places = devices.map(|device| {
            let mut pages = Pages::default();
            for page in self.document.pages_of(device) {
                mark(&mut pages, page);
            }
            pages
        });
        places.collect()
    }

    fn fate(&self, ends: [&ObjectId; 2], places: &[Pages], kept: Pages) -> Fate {
        let pages = |id: &ObjectId| {
            let rank = self.document.rank(id);
            rank.and_then(|rank| places.get(rank))
                .copied()
                .unwrap_or_default()
        };
        let [a, b] = ends.map(pages);
        match (is_empty(both(a, kept)), is_empty(both(b, kept))) {
            (true, true) => Fate::Gone,
            (false, false) => {
                let shown = both(a, b);
                // Un câble sans page en commun n'est dessiné nulle part : il reste, entre deux équipements gardés.
                if is_empty(shown) || !is_empty(both(shown, kept)) {
                    Fate::Kept
                } else {
                    Fate::Cut
                }
            }
            _ => Fate::Cut,
        }
    }

    /// Ce qui est gardé, et combien de câbles, puis de relations, d'un équipement gardé ne le sont pas.
    pub fn count(&self) -> (Taken, [usize; 2]) {
        let (places, kept) = (self.places(), self.kept());
        let mut taken = Taken::default();
        let devices = self.document.devices().iter().zip(&places);
        let devices: Vec<&Device> = devices
            .filter(|(_, pages)| !is_empty(both(**pages, kept)))
            .map(|(device, _)| device)
            .collect();
        taken.devices = devices.len();
        taken.add_ports(devices);
        let mut cut = [0; 2];
        let mut add = |ends, rank: usize, taken: &mut usize| match self.fate(ends, &places, kept) {
            Fate::Kept => *taken += 1,
            Fate::Cut => cut[rank] += 1,
            Fate::Gone => {}
        };
        for link in self.document.links() {
            add([&link.a.device, &link.b.device], 0, &mut taken.links);
        }
        for own in self.document.relations() {
            add([&own.a, &own.b], 1, &mut taken.relations);
        }
        let areas = self.document.areas().iter().map(|area| area.page.as_ref());
        taken.areas = areas.filter(|page| self.holds(*page)).count();
        let notes = self.document.notes().iter().map(|note| note.page.as_ref());
        taken.notes = notes.filter(|page| self.holds(*page)).count();
        taken.vlans = self.vlans.len();
        (taken, cut)
    }

    /// Le schéma de ces pages, sous ce titre, avec d'autres types là où `kinds` en donne un. Une page seule ne s'écrit plus.
    ///
    /// # Errors
    /// Un titre trop long, ou un type que le document refuse.
    pub fn build(
        &self,
        title: String,
        kinds: &HashMap<ObjectId, &'static str>,
    ) -> Result<Document, ModelError> {
        let document = self.document;
        let (places, kept) = (self.places(), self.kept());
        let is_single = self.pages.iter().filter(|is_kept| **is_kept).count() < 2;
        let said = |page: Option<&ObjectId>| page.cloned().filter(|_| !is_single);
        let mut devices = Vec::new();
        for (device, pages) in document.devices().iter().zip(&places) {
            if is_empty(both(*pages, kept)) {
                continue;
            }
            let mut device = self.device(device, is_single);
            if let Some(kind) = kinds.get(&device.id) {
                device.kind = (*kind).into();
            }
            devices.push(device);
        }
        let homes: HashMap<ObjectId, Option<ObjectId>> = if is_single {
            HashMap::new()
        } else {
            let homes = devices
                .iter()
                .map(|device| (device.id.clone(), device.page.clone()));
            homes.collect()
        };
        let mut links = Vec::new();
        // Les ports des câbles laissés restent pris : ils le sont dans le vrai réseau.
        let mut wired: HashSet<(&ObjectId, &ObjectId)> = HashSet::new();
        for link in document.links() {
            match self.fate([&link.a.device, &link.b.device], &places, kept) {
                Fate::Kept => {
                    let home = homes.get(&link.a.device).cloned().flatten();
                    links.push(self.link(link, is_single, home));
                }
                Fate::Cut => {
                    let ends = [&link.a, &link.b].into_iter();
                    wired.extend(ends.filter_map(|end| Some((&end.device, end.interface.as_ref()?))));
                }
                Fate::Gone => {}
            }
        }
        for device in &mut devices {
            for port in &mut device.interfaces {
                port.wired_elsewhere |= wired.contains(&(&device.id, &port.id));
            }
        }
        let relations = document.relations().iter();
        let relations = relations.filter(|own| self.fate([&own.a, &own.b], &places, kept) == Fate::Kept);
        let relations = relations.map(|own| {
            let home = homes.get(&own.a).cloned().flatten();
            self.relation(own, is_single, home)
        });
        let relations = relations.collect();
        let cabling = self.cabling(&mut links);
        let aggregates = document.aggregates().iter();
        let aggregates = aggregates.filter(|one| {
            let pages = document.rank(&one.device).and_then(|rank| places.get(rank));
            pages.is_some_and(|pages| !is_empty(both(*pages, kept)))
        });
        let aggregates = aggregates.cloned().collect();
        let areas = document.areas().iter();
        let areas = areas.filter(|area| self.holds(area.page.as_ref()));
        let areas = areas.map(|area| kyf_model::Area {
            page: said(area.page.as_ref()),
            ..area.clone()
        });
        let notes = document.notes().iter();
        let notes = notes.filter(|note| self.holds(note.page.as_ref()));
        let notes = notes.map(|note| kyf_model::Note {
            page: said(note.page.as_ref()),
            ..note.clone()
        });
        let pages = document.pages().iter().zip(self.pages);
        let pages = pages.filter(|(_, is_kept)| **is_kept && !is_single);
        let pages = pages.map(|(page, _)| page.clone()).collect();
        let made = Document::paged(title, pages, devices, links)?;
        let made = made.with_aggregates(aggregates)?.with_cabling(cabling);
        let made = made
            .with_vlans(self.vlans.to_vec())?
            .with_labels(document.labels());
        let made = made.with_description(document.description())?;
        let made = made.with_areas(areas.collect())?.with_notes(notes.collect())?;
        let made = made.with_relations(relations)?;
        Ok(made.with_view(document.view()))
    }

    /// Les choix de câblage. La forme la plus fréquente ne se compte que sur les câbles gardés.
    fn cabling(&self, links: &mut [Link]) -> Cabling {
        let whole = self.document.cabling();
        if !self.is_by_page {
            return whole;
        }
        for link in &mut *links {
            link.shape = link.shape.or(Some(whole.shape));
        }
        let shape = main_shape(links);
        for link in links {
            link.shape = link.shape.filter(|own| *own != shape);
        }
        Cabling { shape, ..whole }
    }

    /// L'équipement sur ces pages. Si la sienne est laissée, la première des autres devient la sienne.
    fn device(&self, device: &Device, is_single: bool) -> Device {
        let mut made = device.clone();
        made.elsewhere.retain(|place| self.holds(Some(&place.page)));
        if !self.holds(device.page.as_ref()) && !made.elsewhere.is_empty() {
            let Presence { page, position } = made.elsewhere.remove(0);
            made.page = Some(page);
            made.position = position;
        }
        if is_single {
            made.page = None;
            made.elsewhere = Vec::new();
        }
        made
    }

    /// La relation sur ces pages, comme un câble.
    fn relation(&self, own: &Relation, is_single: bool, home: Option<ObjectId>) -> Relation {
        let mut made = own.clone();
        made.elsewhere.retain(|course| self.holds(Some(&course.page)));
        if !self.holds(own.page.as_ref()) {
            let next = (!made.elsewhere.is_empty()).then(|| made.elsewhere.remove(0));
            (made.page, made.waypoints) = match next {
                Some(next) => (Some(next.page), next.waypoints),
                None => (home, Vec::new()),
            };
        }
        if is_single {
            made.page = None;
            made.elsewhere = Vec::new();
        }
        made
    }

    /// Le câble sur ces pages. Si la sienne est laissée, son tracé part avec elle. `home` : la page de son premier équipement.
    fn link(&self, link: &Link, is_single: bool, home: Option<ObjectId>) -> Link {
        let mut made = link.clone();
        made.elsewhere.retain(|trace| self.holds(Some(&trace.page)));
        if !self.holds(link.page.as_ref()) {
            let next = (!made.elsewhere.is_empty()).then(|| made.elsewhere.remove(0));
            let next = next.unwrap_or(Trace {
                page: home.unwrap_or_else(|| ObjectId::new("page")),
                waypoints: Vec::new(),
                landing: None,
                bend: None,
            });
            made.page = Some(next.page);
            made.waypoints = next.waypoints;
            made.landing = next.landing;
            made.bend = next.bend;
        }
        if is_single {
            made.page = None;
            made.elsewhere = Vec::new();
        }
        made
    }
}
