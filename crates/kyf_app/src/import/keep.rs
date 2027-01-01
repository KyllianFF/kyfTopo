//! Ne garder d'un schéma que certaines de ses pages.

use kyf_exchange::drawio::Taken;
use kyf_model::{Device, Document, Link, ModelError, ObjectId, Presence, Trace};
use std::collections::{HashMap, HashSet};

/// Un schéma, vu par les pages que l'on en garde.
pub(super) struct Keep<'a> {
    document: &'a Document,
    /// Chaque page, dans l'ordre : vrai si elle est gardée.
    pages: &'a [bool],
    /// Les VLAN que les pages laissées sont seules à nommer.
    unnamed: HashSet<&'a ObjectId>,
}

/// Ce que devient un câble.
#[derive(Clone, Copy, PartialEq)]
enum Fate {
    Kept,
    /// Un seul de ses équipements est gardé.
    Cut,
    /// Aucun.
    Gone,
}

impl<'a> Keep<'a> {
    /// `vlans` : ceux que nomme chaque page. Un VLAN que personne ne nomme vaut pour toutes.
    pub fn new(document: &'a Document, pages: &'a [bool], vlans: &[&'a [ObjectId]]) -> Self {
        let named = |wanted: bool| {
            let pages = pages
                .iter()
                .zip(vlans)
                .filter(move |(is_kept, _)| **is_kept == wanted);
            pages.flat_map(|(_, vlans)| *vlans)
        };
        let kept: HashSet<&ObjectId> = named(true).collect();
        Self {
            document,
            pages,
            unnamed: named(false).filter(|vlan| !kept.contains(vlan)).collect(),
        }
    }

    fn holds(&self, page: Option<&ObjectId>) -> bool {
        let rank = self.document.page_rank(page);
        rank.and_then(|rank| self.pages.get(rank)) == Some(&true)
    }

    /// Chaque équipement, dans l'ordre : vrai s'il est sur une page gardée.
    fn devices(&self) -> Vec<bool> {
        let is_kept = |page: usize| self.pages.get(page) == Some(&true);
        let devices = self.document.devices().iter();
        devices
            .map(|device| self.document.pages_of(device).any(is_kept))
            .collect()
    }

    fn fate(&self, link: &Link, devices: &[bool]) -> Fate {
        let is_kept = |id: &ObjectId| {
            let rank = self.document.rank(id);
            rank.and_then(|rank| devices.get(rank)) == Some(&true)
        };
        match (is_kept(&link.a.device), is_kept(&link.b.device)) {
            (true, true) => Fate::Kept,
            (false, false) => Fate::Gone,
            _ => Fate::Cut,
        }
    }

    /// Ce qui est gardé, et combien de câbles perdent un seul de leurs bouts.
    pub fn count(&self) -> (Taken, usize) {
        let devices = self.devices();
        let mut taken = Taken::default();
        let kept = self.document.devices().iter().zip(&devices);
        let kept = kept.filter(|(_, is_kept)| **is_kept);
        taken.add_ports(kept.map(|(device, _)| device));
        taken.devices = devices.iter().filter(|is_kept| **is_kept).count();
        let mut cut = 0;
        for link in self.document.links() {
            let fate = self.fate(link, &devices);
            taken.links += usize::from(fate == Fate::Kept);
            cut += usize::from(fate == Fate::Cut);
        }
        let areas = self.document.areas().iter().map(|area| area.page.as_ref());
        taken.areas = areas.filter(|page| self.holds(*page)).count();
        let notes = self.document.notes().iter().map(|note| note.page.as_ref());
        taken.notes = notes.filter(|page| self.holds(*page)).count();
        if self.pages.contains(&true) {
            taken.vlans = self.document.vlans().len() - self.unnamed.len();
        }
        (taken, cut)
    }

    /// Le schéma de ces pages, sous ce titre, avec d'autres types là où `kinds` en donne un. Une page seule ne s'écrit plus.
    ///
    /// # Errors
    /// Un titre trop long, ou un type que le document refuse.
    pub fn build(
        &self,
        title: String,
        kinds: &HashMap<&ObjectId, &'static str>,
    ) -> Result<Document, ModelError> {
        let document = self.document;
        let are_kept = self.devices();
        let is_single = self.pages.iter().filter(|is_kept| **is_kept).count() < 2;
        let said = |page: Option<&ObjectId>| page.cloned().filter(|_| !is_single);
        let mut devices = Vec::new();
        for (device, _) in document
            .devices()
            .iter()
            .zip(&are_kept)
            .filter(|(_, kept)| **kept)
        {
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
            match self.fate(link, &are_kept) {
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
        let aggregates = document.aggregates().iter();
        let aggregates = aggregates.filter(|one| {
            let rank = document.rank(&one.device);
            rank.and_then(|rank| are_kept.get(rank)) == Some(&true)
        });
        let aggregates = aggregates.cloned().collect();
        let vlans = document
            .vlans()
            .iter()
            .filter(|vlan| !self.unnamed.contains(&vlan.id));
        let areas = document
            .areas()
            .iter()
            .filter(|area| self.holds(area.page.as_ref()));
        let areas = areas.map(|area| kyf_model::Area {
            page: said(area.page.as_ref()),
            ..area.clone()
        });
        let notes = document
            .notes()
            .iter()
            .filter(|note| self.holds(note.page.as_ref()));
        let notes = notes.map(|note| kyf_model::Note {
            page: said(note.page.as_ref()),
            ..note.clone()
        });
        let pages = document.pages().iter().zip(self.pages);
        let pages = pages.filter(|(_, is_kept)| **is_kept && !is_single);
        let pages = pages.map(|(page, _)| page.clone()).collect();
        let made = Document::paged(title, pages, devices, links)?;
        let made = made.with_aggregates(aggregates)?.with_cabling(document.cabling());
        let made = made
            .with_vlans(vlans.cloned().collect())?
            .with_labels(document.labels());
        let made = made.with_description(document.description())?;
        let made = made.with_areas(areas.collect())?.with_notes(notes.collect())?;
        Ok(made.with_view(document.view()))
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
