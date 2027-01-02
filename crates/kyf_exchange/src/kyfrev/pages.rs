//! Les pages d'un schéma de kyfRev, réunies en un seul schéma, avec le même compte rendu qu'un dessin de draw.io.
//!
//! Un équipement dessiné sur plusieurs pages n'est repris qu'une fois, avec sa place sur chacune. Un câble dont les bouts n'ont aucune page
//! en commun est repris aussi, sans tracé.

use super::drawn::{self, Drawn};
use super::labels::Ports;
use super::raw::{Loose, Raw, RawDevice, RawLink, RawManagement, RawPoint};
use super::relations::{self, Found};
use super::unread::{self, Tables};
use super::{
    ImportError, Left, Losses, MAX_PAGES, Omission, RawRoute, Report, Route, Shared, details, interface_id,
    known_ports, object_id, parse, position_of, read_aggregate, read_device, read_format_1, read_link, title,
};
use crate::drawio::{self, MAX_PAGE_NAME, Numbers, Progress, Reason, Taken};
use kyf_catalog::GENERIC;
use kyf_model::{
    Counted, Device, Document, MAX_LONG_DETAIL, MAX_PRESENCES, MAX_TRACES, ModelError, ObjectId, Page,
    Presence, Relation, Trace, shorten,
};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// Ce qui est dessiné sur chaque page.
#[derive(Default)]
pub struct Plan {
    /// Toujours au moins une.
    sheets: Vec<Sheet>,
    /// Le rang de chaque équipement dans le fichier.
    ranks: HashMap<ObjectId, usize>,
    names: HashMap<String, usize>,
    /// Les places de chaque équipement, la sienne d'abord.
    pub places: Vec<Vec<(usize, RawPoint)>>,
    /// Ses pages, dans l'ordre.
    spots: Vec<Vec<usize>>,
    pub links: Vec<Cable>,
    /// Les noms des pages au même identifiant qu'une autre : ce qu'elles portent est sur la première des deux.
    merged: Vec<String>,
    /// Ce qui ne se range pas : objets sans identifiant, câbles sans leurs deux bouts, places et tracés d'une page inconnue.
    pub report: Report,
}

/// Une page.
struct Sheet {
    name: String,
    id: Option<ObjectId>,
}

/// Où un câble est dessiné.
#[derive(Default)]
pub struct Cable {
    /// Les pages où ses deux équipements le sont, dans l'ordre. Aucune : il n'est dessiné nulle part.
    pub pages: Vec<usize>,
    /// La page du tracé écrit dans le câble lui-même.
    own: usize,
    /// Il lui manque un équipement.
    pub is_broken: bool,
}

impl Cable {
    /// Ses tracés, pris au câble : le sien d'abord, puis un par page où il est dessiné, le premier qui la nomme.
    pub fn take_routes(&self, link: &mut RawLink, plan: &Plan) -> Vec<(usize, RawRoute)> {
        let own = RawRoute {
            points: std::mem::take(&mut link.points),
            landing: link.palier,
            bend: link.courbure,
            placed: link.poses,
        };
        let mut all = vec![(self.own, own)];
        for trace in std::mem::take(&mut link.ailleurs.items) {
            let page = trace.page.as_deref().and_then(|page| plan.page(page));
            if let Some(page) = page
                && self.pages.binary_search(&page).is_ok()
                && all.iter().all(|(known, _)| *known != page)
            {
                all.push((page, RawRoute::from(trace)));
            }
        }
        all[1..].sort_by_key(|(page, _)| *page);
        all
    }
}

impl Plan {
    /// Le plan d'un schéma d'une seule page, sans rien dessus.
    fn single() -> Self {
        Self {
            sheets: vec![Sheet::named("", 0, None)],
            ..Self::default()
        }
    }

    /// Range les équipements et les câbles par page. Comme dans kyfRev, un équipement sans page connue est sur la première.
    pub fn of(raw: &mut Raw) -> Result<Self, ImportError> {
        let mut plan = Self::default();
        for (listed, page) in std::mem::take(&mut raw.pages.items).into_iter().enumerate() {
            let rank = plan.sheets.len();
            let mut losses = Losses::default();
            let name = page.nom.take(&mut losses.wrong).unwrap_or_default();
            plan.report.add_losses(losses);
            if plan.names.contains_key(&page.id) {
                plan.merged.push(Sheet::named(&name, listed, None).name);
                continue;
            }
            plan.sheets
                .push(Sheet::named(&name, rank, interface_id(&page.id)));
            plan.names.insert(page.id, rank);
        }
        if plan.sheets.is_empty() {
            plan.sheets = Self::single().sheets;
        }

        let mut drawn = 0;
        for (rank, device) in raw.equipements.items.iter().enumerate() {
            let id = object_id(device.id.as_deref())?;
            let home = device.page.as_deref().and_then(|page| plan.page(page));
            let is_stray = home.is_none() && is_named(device.page.as_deref());
            plan.report.add(Omission::StrayObjects, usize::from(is_stray));
            let mut places = vec![(home.unwrap_or(0), device.position)];
            for presence in &device.ailleurs.items {
                if let Some(page) = plan.page(&presence.page)
                    && places.iter().all(|(known, _)| *known != page)
                {
                    places.push((page, presence.position));
                }
            }
            plan.report
                .add(Omission::StrayPlaces, device.ailleurs.total + 1 - places.len());
            drawn += places.len();
            if drawn > MAX_PRESENCES {
                return Err(ImportError::Model(ModelError::TooMany(Counted::Presences)));
            }
            let mut spots: Vec<usize> = places.iter().map(|(page, _)| *page).collect();
            spots.sort_unstable();
            plan.spots.push(spots);
            plan.places.push(places);
            if plan.ranks.insert(id.clone(), rank).is_some() {
                return Err(ImportError::Model(ModelError::DuplicateId(id)));
            }
        }

        // Rien ne cite un câble ni un agrégat : sans identifiant valable, il est laissé, et le reste du schéma se lit.
        let has_id = |id: &Option<String>| id.as_deref().and_then(interface_id).is_some();
        let count = raw.liens.items.len() + raw.agregats.items.len();
        raw.liens.items.retain(|link| has_id(&link.id));
        raw.agregats.items.retain(|aggregate| has_id(&aggregate.id));
        let kept = raw.liens.items.len() + raw.agregats.items.len();
        plan.report.add(Omission::Nameless, count - kept);

        for link in &raw.liens.items {
            let ranks = [&link.a, &link.b].map(|end| {
                let device = end.as_ref()?.equipement.as_deref()?;
                plan.ranks.get(&interface_id(device)?).copied()
            });
            // Comme au format 1, un câble sans ses deux équipements est laissé, et ne prend aucun port.
            let [Some(a), Some(b)] = ranks else {
                plan.links.push(Cable {
                    is_broken: true,
                    ..Cable::default()
                });
                plan.report.add(Omission::BrokenLinks, 1);
                continue;
            };
            let home = plan.places[a][0].0;
            let (a, b) = (&plan.spots[a], &plan.spots[b]);
            let both = a.iter().filter(|page| b.binary_search(page).is_ok());
            let pages: Vec<usize> = both.copied().collect();
            let named = link.page_du_trace.as_deref().and_then(|page| plan.page(page));
            let is_stray = named.is_none() && is_named(link.page_du_trace.as_deref());
            plan.report.add(Omission::StrayObjects, usize::from(is_stray));
            let named = named.filter(|page| pages.is_empty() || pages.contains(page));
            let own = named.or_else(|| pages.first().copied()).unwrap_or(home);
            // Chaque page prend le premier tracé qui la nomme ; les autres ne servent pas.
            let traces = link.ailleurs.items.iter();
            let named = traces.filter_map(|trace| plan.page(trace.page.as_deref()?));
            let (mut traced, undrawn): (Vec<usize>, Vec<usize>) =
                named.partition(|page| pages.binary_search(page).is_ok());
            traced.retain(|page| own != *page);
            traced.sort_unstable();
            traced.dedup();
            plan.report.add(Omission::StrayRoutes, undrawn.len());
            let stray = link.ailleurs.total - undrawn.len() - traced.len();
            plan.report.add(Omission::StrayPlaces, stray);
            plan.links.push(Cable {
                pages,
                own,
                is_broken: false,
            });
        }
        Ok(plan)
    }

    /// Les pages où ces deux équipements sont ensemble, dans l'ordre. `None` s'il en manque un.
    pub fn common(&self, devices: [&ObjectId; 2]) -> Option<Vec<usize>> {
        let [a, b] = devices.map(|device| self.spots.get(*self.ranks.get(device)?));
        let (a, b) = (a?, b?);
        let both = a.iter().filter(|page| b.binary_search(page).is_ok());
        Some(both.copied().collect())
    }

    /// La page d'un équipement.
    pub fn home(&self, device: &ObjectId) -> usize {
        let places = self.ranks.get(device).and_then(|rank| self.places.get(*rank));
        places
            .and_then(|places| places.first())
            .map_or(0, |(page, _)| *page)
    }

    /// Le rang d'une page, par son identifiant.
    pub fn page(&self, id: &str) -> Option<usize> {
        self.names.get(id).copied()
    }
}

/// Vrai si un objet nomme une page.
pub fn is_named(page: Option<&str>) -> bool {
    page.is_some_and(|page| !page.trim().is_empty())
}

impl Sheet {
    fn named(name: &str, rank: usize, id: Option<ObjectId>) -> Self {
        let (name, _) = shorten(name, MAX_PAGE_NAME);
        let name = if name.is_empty() {
            format!("Page {}", rank + 1)
        } else {
            name
        };
        Self { name, id }
    }
}

/// Où se dit ce que perd un objet : dans le compte rendu de sa page, ou dans celui des objets qui sont sur les mêmes pages que lui.
struct Places {
    /// Combien de pages : leurs comptes rendus viennent d'abord.
    pages: usize,
    sets: Vec<Vec<usize>>,
    ranks: HashMap<Vec<usize>, usize>,
}

impl Places {
    fn rank(&mut self, pages: &[usize]) -> usize {
        if let [page] = pages {
            return *page;
        }
        if let Some(rank) = self.ranks.get(pages) {
            return *rank;
        }
        let rank = self.pages + self.sets.len();
        self.sets.push(pages.to_vec());
        self.ranks.insert(pages.to_vec(), rank);
        rank
    }
}

/// Lit un schéma de kyfRev, avec toutes ses pages. `watch` est appelé avant chaque page, puis de temps en temps ; s'il rend faux, la lecture
/// s'arrête.
///
/// # Errors
/// Les mêmes que [`super::read`], [`ImportError::TooManyPages`] et [`ImportError::Stopped`].
pub fn read_with(
    bytes: &[u8],
    mut watch: impl FnMut(&Progress) -> bool,
) -> Result<drawio::Import, ImportError> {
    let (mut raw, first_format) = parse(bytes)?;
    if raw.pages.total > MAX_PAGES {
        return Err(ImportError::TooManyPages(raw.pages.total));
    }
    let mut apart = Report::default();
    let title = title(&raw, &mut apart);
    let mut losses = Losses::default();
    let description = losses.long(std::mem::take(&mut raw.description), MAX_LONG_DETAIL);
    apart.add_losses(losses);
    apart.add(Omission::HardwareModels, raw.modeles.0);
    apart.add(Omission::Groupings, raw.ensembles.0);
    let plan = if first_format {
        Plan::single()
    } else {
        Plan::of(&mut raw)?
    };
    let mut reading = Reading::new(&plan);
    let (document, drawn, related) = if first_format {
        reading.go_on(0, &mut watch)?;
        let mut report = Report::default();
        report.add(Omission::Relations, drawn::count(&raw.relations));
        let (devices, links, relations) = read_format_1(&mut raw, &mut reading.left, &mut report)?;
        reading.reports[0].join(&report);
        reading.taken[0] = Taken {
            relations: relations.len(),
            ..taken_by(&devices, links.len())
        };
        let document = Document::new(title, devices, links);
        let document = document.and_then(|document| document.with_relations(relations));
        (
            document.map_err(ImportError::Model)?,
            Drawn::default(),
            Vec::new(),
        )
    } else {
        reading.whole(&mut raw, title, &mut apart, &mut watch)?
    };
    let document = document
        .with_description(description)
        .map_err(ImportError::Model)?;
    drop(raw);
    apart.join(&plan.report);

    let mut told_apart = drawio::Report::default();
    tell(&apart, &mut told_apart);
    for name in &plan.merged {
        told_apart.add(Reason::MergedPage, || name.clone(), None, None);
    }
    // Les VLAN sont les mêmes partout : ils se comptent une fois.
    told_apart.taken.vlans = document.vlans().len();
    let Reading {
        uses,
        reports,
        taken,
        places,
        device_ranks,
        ..
    } = reading;
    let mut told: Vec<drawio::Report> = Vec::with_capacity(reports.len());
    for report in &reports {
        let mut one = drawio::Report::default();
        tell(report, &mut one);
        told.push(one);
    }
    for (taken, report) in taken.into_iter().zip(&mut told) {
        report.taken = taken;
    }
    for (rank, device) in document.devices().iter().enumerate() {
        // Un type que ce catalogue n'a pas encore.
        if kyf_catalog::find(&device.kind).is_none()
            && let Some(report) = told.get_mut(device_ranks.get(rank).copied().unwrap_or(0))
        {
            report.add_unsure(device.kind.to_string(), GENERIC, device.id.clone());
        }
    }
    unread::read(
        bytes,
        Tables::new(
            &plan.names,
            &device_ranks,
            [&drawn.areas, &drawn.notes],
            &related,
            &mut told,
            &mut told_apart,
        ),
    )?;

    let shared = told.split_off(plan.sheets.len());
    let shared = places.sets.into_iter().zip(shared);
    let shared = shared.filter(|(_, report)| !report.notes().is_empty() || !report.unsure().is_empty());
    let pages = plan
        .sheets
        .into_iter()
        .zip(told.into_iter().zip(uses))
        .map(|(sheet, (report, uses))| drawio::Page {
            name: sheet.name,
            report,
            vlans: Vec::new(),
            uses,
        });
    Ok(drawio::Import {
        document: Arc::new(document),
        pages: pages.collect(),
        shared: shared
            .map(|(pages, report)| drawio::Shared { pages, report })
            .collect(),
        apart: told_apart,
    })
}

/// La lecture d'un schéma entier.
struct Reading<'p> {
    plan: &'p Plan,
    places: Places,
    /// Ce qui se dit de chaque page, puis de chaque ensemble de pages.
    reports: Vec<Report>,
    /// Ce qui est dessiné sur chaque page.
    taken: Vec<Taken>,
    /// Les VLAN dont se sert chaque page.
    uses: Vec<Numbers>,
    /// Le compte rendu de chaque équipement, par son rang dans `reports`.
    device_ranks: Vec<usize>,
    left: Left,
    shapes: usize,
}

impl<'p> Reading<'p> {
    fn new(plan: &'p Plan) -> Self {
        let pages = plan.sheets.len();
        Self {
            plan,
            places: Places {
                pages,
                sets: Vec::new(),
                ranks: HashMap::new(),
            },
            reports: vec![Report::default(); pages],
            taken: vec![Taken::default(); pages],
            uses: vec![Numbers::default(); pages],
            device_ranks: Vec::new(),
            left: Left {
                with_details: true,
                ..Left::default()
            },
            shapes: 0,
        }
    }

    fn go_on(&self, page: usize, watch: &mut dyn FnMut(&Progress) -> bool) -> Result<(), ImportError> {
        let progress = Progress {
            page: page + 1,
            pages: self.plan.sheets.len(),
            name: self
                .plan
                .sheets
                .get(page)
                .map(|sheet| sheet.name.clone())
                .unwrap_or_default(),
            shapes: self.shapes,
        };
        watch(&progress).then_some(()).ok_or(ImportError::Stopped)
    }

    /// Le rang du compte rendu d'un objet qui est sur ces pages.
    fn rank(&mut self, pages: &[usize]) -> usize {
        let rank = self.places.rank(pages);
        if rank >= self.reports.len() {
            self.reports.resize(rank + 1, Report::default());
        }
        rank
    }

    /// Les formats 2 à 4.
    fn whole(
        &mut self,
        raw: &mut Raw,
        title: String,
        apart: &mut Report,
        watch: &mut dyn FnMut(&Progress) -> bool,
    ) -> Result<(Document, Drawn, Vec<Option<usize>>), ImportError> {
        let plan = self.plan;
        let mut ids: HashSet<ObjectId> = plan.ranks.keys().cloned().collect();
        let links = raw.liens.items.iter().map(|link| link.id.as_deref());
        let aggregates = raw.agregats.items.iter().map(|one| one.id.as_deref());
        ids.extend(links.chain(aggregates).flatten().map(ObjectId::new));
        let sheets = self.sheets(&mut ids);

        let devices = self.devices(raw, &sheets, watch)?;
        let known = known_ports(&devices);
        let mut links = Vec::new();
        let mut traces_left = MAX_TRACES;
        for (rank, (cable, link)) in plan.links.iter().zip(&mut raw.liens.items).enumerate() {
            if rank % 512 == 0 {
                self.go_on(plan.sheets.len() - 1, watch)?;
            }
            if cable.is_broken {
                continue;
            }
            let (pages, routes): (Vec<usize>, Vec<RawRoute>) =
                cable.take_routes(link, plan).into_iter().unzip();
            let routes: Vec<_> = routes.into_iter().map(Some).collect();
            // Dessiné nulle part, il se dit sur la page de son tracé.
            let spots = if cable.pages.is_empty() {
                &[cable.own][..]
            } else {
                &cable.pages
            };
            let report = self.rank(spots);
            let report = &mut self.reports[report];
            let Some((mut link, others)) = read_link(link, &routes, &known, &mut self.left, report)? else {
                continue;
            };
            link.page = sheets.get(cable.own).map(|sheet| sheet.id.clone());
            for (page, route) in pages.iter().skip(1).zip(others) {
                let Route {
                    waypoints,
                    landing,
                    bend,
                } = route;
                let Some(sheet) = sheets.get(*page) else { continue };
                let trace = Trace {
                    page: sheet.id.clone(),
                    waypoints,
                    landing,
                    bend,
                };
                if trace.is_empty() {
                    continue;
                }
                if traces_left == 0 {
                    report.add(Omission::ShortenedRoutes, 1);
                    break;
                }
                traces_left -= 1;
                link.elsewhere.push(trace);
            }
            for page in &cable.pages {
                self.taken[*page].links += 1;
            }
            links.push(link);
        }

        let mut aggregates = Vec::new();
        for aggregate in std::mem::take(&mut raw.agregats.items) {
            let device = aggregate.equipement.as_deref().and_then(interface_id);
            let rank = device.as_ref().and_then(|device| plan.ranks.get(device));
            if let (Loose::Read(vlans), Some(rank)) = (&aggregate.vlan, rank) {
                let mut own = Numbers::default();
                vlans.tell(&mut own);
                for page in &plan.spots[*rank] {
                    self.uses[*page].join(&own);
                }
            }
            let read = device.as_ref().zip(rank).and_then(|(device, rank)| {
                let (read, lost) = read_aggregate(aggregate, device, &known, &self.left)?;
                Some((read, lost, self.device_ranks[*rank]))
            });
            match read {
                Some((aggregate, lost, rank)) => {
                    self.reports[rank].join(&lost);
                    aggregates.push(aggregate);
                }
                None => apart.add(Omission::Aggregates, 1),
            }
        }
        drop(known);

        let shared = Shared::read(raw, ids.clone(), true, apart);
        ids.extend(shared.vlans.iter().map(|vlan| vlan.id.clone()));
        let (mut areas, mut notes) = (Vec::new(), Vec::new());
        let drawn = drawn::read(
            raw,
            plan,
            &mut ids,
            &mut self.reports,
            apart,
            &mut areas,
            &mut notes,
        );
        let mut left = self.left.points;
        let (found, related) = relations::read(
            std::mem::take(&mut raw.relations),
            plan,
            &mut ids,
            &mut left,
            apart,
            |pages, report| {
                let rank = self.rank(pages);
                self.reports[rank].join(report);
                rank
            },
        );
        let home = |rank: usize| sheets.get(rank).map(|sheet| sheet.id.clone());
        let found = found.into_iter().map(
            |Found {
                 relation,
                 page,
                 pages,
             }| {
                for page in pages {
                    self.taken[page].relations += 1;
                }
                Relation {
                    page: home(page),
                    ..relation
                }
            },
        );
        let found: Vec<_> = found.collect();
        let areas = areas.into_iter().map(|(rank, mut area)| {
            self.taken[rank].areas += 1;
            area.page = home(rank);
            area
        });
        let areas = areas.collect();
        let notes = notes.into_iter().map(|(rank, mut note)| {
            self.taken[rank].notes += 1;
            note.page = home(rank);
            note
        });
        let notes = notes.collect();
        let document = Document::paged(title, sheets, devices, links)
            .and_then(|document| document.with_aggregates(aggregates))
            .map_err(ImportError::Model)?;
        let document = shared.put_on(document)?;
        let document = document
            .with_areas(areas)
            .and_then(|document| document.with_notes(notes))
            .and_then(|document| document.with_relations(found));
        Ok((document.map_err(ImportError::Model)?, drawn, related))
    }

    /// Les pages du schéma. Une seule ne s'écrit pas. Un identifiant illisible, ou déjà celui d'un autre objet, est remplacé.
    fn sheets(&self, ids: &mut HashSet<ObjectId>) -> Vec<Page> {
        if self.plan.sheets.len() < 2 {
            return Vec::new();
        }
        let mut next = 0;
        let sheets = self.plan.sheets.iter().map(|sheet| {
            let id = sheet.id.clone().filter(|id| !ids.contains(id));
            let id = id.unwrap_or_else(|| details::fresh("page-", ids, &mut next));
            ids.insert(id.clone());
            Page {
                id,
                name: sheet.name.clone(),
            }
        });
        sheets.collect()
    }

    /// Les équipements, dans l'ordre du fichier, mais lus page après page.
    fn devices(
        &mut self,
        raw: &mut Raw,
        sheets: &[Page],
        watch: &mut dyn FnMut(&Progress) -> bool,
    ) -> Result<Vec<Device>, ImportError> {
        let plan = self.plan;
        self.device_ranks = plan.spots.iter().map(|pages| self.places.rank(pages)).collect();
        self.reports
            .resize(self.places.pages + self.places.sets.len(), Report::default());
        let mut by_page = vec![Vec::new(); plan.sheets.len()];
        for (rank, places) in plan.places.iter().enumerate() {
            by_page[places[0].0].push(rank);
        }
        let mut devices: Vec<Option<Device>> = Vec::new();
        devices.resize_with(plan.places.len(), || None);
        for (page, ranks) in by_page.into_iter().enumerate() {
            self.go_on(page, watch)?;
            self.shapes += ranks.len();
            for rank in ranks {
                let report = &mut self.reports[self.device_ranks[rank]];
                let (places, raw) = (&plan.places[rank], &mut raw.equipements.items[rank]);
                let own = uses_of(raw);
                for (page, _) in places.iter().filter(|_| own != Numbers::default()) {
                    self.uses[*page].join(&own);
                }
                let mut device = read_device(raw, places[0].1, &mut self.left, report)?;
                let position = |place: &RawPoint, report: &mut Report| position_of(place, 1e6, report);
                for (page, place) in &places[1..] {
                    device.elsewhere.push(Presence {
                        page: sheets[*page].id.clone(),
                        position: position(place, report),
                    });
                }
                device.page = sheets.get(places[0].0).map(|sheet| sheet.id.clone());
                let own = taken_by(std::slice::from_ref(&device), 0);
                for (page, _) in places {
                    self.taken[*page].add(own);
                }
                devices[rank] = Some(device);
            }
        }
        Ok(devices.into_iter().flatten().collect())
    }
}

/// Les VLAN que dit un équipement : ceux de ses ports, et celui de sa gestion.
fn uses_of(device: &RawDevice) -> Numbers {
    let mut own = Numbers::default();
    if let Loose::Read(Ports { uses: Some(uses), .. }) = &device.interfaces {
        own.join(uses);
    }
    if let Loose::Read(RawManagement {
        vlan: Loose::Read(words),
        ..
    }) = &device.gestion
    {
        own.read(&words.0);
    }
    own
}

fn taken_by(devices: &[Device], links: usize) -> Taken {
    let mut taken = Taken {
        devices: devices.len(),
        links,
        ..Taken::default()
    };
    taken.add_ports(devices);
    taken
}

fn tell(report: &Report, told: &mut drawio::Report) {
    for (omission, count) in report.entries() {
        if let Some(reason) = reason(*omission) {
            told.add_count(reason, *count);
        }
    }
}

/// Comment le compte rendu le dit. `None` : ce qui ne manque pas à un schéma lu en entier, ou que [`unread`] compte page par page.
fn reason(omission: Omission) -> Option<Reason> {
    Some(match omission {
        Omission::Pages
        | Omission::DevicesOnOtherPages
        | Omission::LinksToOtherPages
        | Omission::CableNames
        | Omission::Zones
        | Omission::Annotations => return None,
        Omission::BrokenLinks => Reason::LooseCable,
        Omission::LoopLinks => Reason::LoopCable,
        Omission::Ports => Reason::ExtraPort,
        Omission::Vlans => Reason::UnreadVlan,
        Omission::HalfReadVlans => Reason::HalfReadVlan,
        Omission::LabelDetails => Reason::UnreadValue,
        Omission::PlacedLabels => Reason::PlacedLabel,
        Omission::PlacedNames => Reason::PlacedName,
        Omission::Relations => Reason::Relation,
        Omission::Aggregates => Reason::EmptyAggregate,
        Omission::ShortenedAggregates => Reason::ShortenedAggregate,
        Omission::GuessedNegotiations => Reason::GuessedNegotiation,
        Omission::UnsaidNegotiations => Reason::UnsaidNegotiation,
        Omission::LostMembers => Reason::LostMember,
        Omission::UnknownMedia => Reason::UnknownMedium,
        Omission::StrayObjects => Reason::StrayObject,
        Omission::StrayPlaces => Reason::StrayPlace,
        Omission::StrayRoutes => Reason::StrayRoute,
        Omission::Nameless => Reason::Nameless,
        Omission::HardwareModels => Reason::HardwareModel,
        Omission::Groupings => Reason::Grouping,
        Omission::ShortenedRoutes => Reason::ShortenedRoute,
        Omission::CableColors => Reason::CableColor,
        Omission::ShortenedTexts => Reason::ShortenedText,
        Omission::ShortenedLists => Reason::ShortenedList,
        Omission::ClampedPositions => Reason::MovedObject,
    })
}

#[cfg(test)]
mod tests;
