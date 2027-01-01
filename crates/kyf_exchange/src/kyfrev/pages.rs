//! Les pages d'un schéma de kyfRev, chacune devenue un schéma, avec le même compte rendu qu'un dessin de draw.io.
//!
//! Un équipement dessiné sur plusieurs pages est repris sur chacune, avec sa place d'ici. Un câble n'est repris que là où ses deux bouts
//! sont dessinés.

use super::raw::{Raw, RawPoint};
use super::unread::{self, Tables};
use super::{
    ImportError, Left, Losses, MAX_PAGES, Omission, Report, Shared, interface_id, object_id, parse,
    read_format_1, read_page, title,
};
use crate::drawio::{self, MAX_PAGE_NAME, Progress, Reason};
use kyf_catalog::GENERIC;
use kyf_model::{Document, MAX_OBJECTS, MAX_SIZE, ModelError, ObjectId, shorten};
use std::collections::{HashMap, HashSet};

/// Ce qui est dessiné sur chaque page.
#[derive(Default)]
pub struct Plan {
    /// Toujours au moins une.
    pub pages: Vec<Sheet>,
    /// Le rang de chaque équipement dans le fichier.
    pub ranks: HashMap<ObjectId, usize>,
    names: HashMap<String, usize>,
    /// Les pages de chaque équipement, dans l'ordre.
    spots: Vec<Vec<usize>>,
    /// Les équipements de chaque câble.
    ends: Vec<[Option<usize>; 2]>,
    /// Combien de câbles ne sont dessinés nulle part : leurs bouts n'ont pas de page en commun.
    crossing: usize,
    /// Les noms des pages au même identifiant qu'une autre : ce qu'elles portent est sur la première des deux.
    merged: Vec<String>,
    /// Ce qui ne se range pas : objets sans identifiant, câbles sans leurs deux bouts, places et tracés d'une page inconnue.
    pub report: Report,
}

/// Une page.
#[derive(Default)]
pub struct Sheet {
    name: String,
    /// Ses équipements, par leur rang dans le fichier, et leur place ici.
    pub devices: Vec<(usize, RawPoint)>,
    /// Ses câbles, et si le tracé noté dans le câble est celui d'ici.
    pub links: Vec<(usize, bool)>,
}

impl Plan {
    /// Range les équipements et les câbles par page. Comme dans kyfRev, un équipement sans page connue est sur la première.
    pub fn of(raw: &mut Raw) -> Result<Self, ImportError> {
        let mut plan = Self::default();
        for (listed, page) in std::mem::take(&mut raw.pages.items).into_iter().enumerate() {
            let rank = plan.pages.len();
            let mut losses = Losses::default();
            let name = page.nom.take(&mut losses.wrong).unwrap_or_default();
            plan.report.add_losses(losses);
            if plan.names.contains_key(&page.id) {
                plan.merged.push(Sheet::named(&name, listed).name);
                continue;
            }
            plan.names.insert(page.id, rank);
            plan.pages.push(Sheet::named(&name, rank));
        }
        if plan.pages.is_empty() {
            plan.pages.push(Sheet::named("", 0));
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
            places.sort_by_key(|(page, _)| *page);
            drawn += places.len();
            if drawn > MAX_OBJECTS {
                return Err(ImportError::TooManyObjects(drawn));
            }
            for (page, position) in &places {
                plan.pages[*page].devices.push((rank, *position));
            }
            plan.spots
                .push(places.into_iter().map(|(page, _)| page).collect());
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

        let mut drawn = 0;
        for (rank, link) in raw.liens.items.iter().enumerate() {
            let ranks = [&link.a, &link.b].map(|end| {
                let device = end.as_ref()?.equipement.as_deref()?;
                plan.ranks.get(&interface_id(device)?).copied()
            });
            // Comme au format 1, un câble sans ses deux équipements est laissé, et ne prend aucun port.
            let [Some(a), Some(b)] = ranks else {
                plan.ends.push([None; 2]);
                plan.report.add(Omission::BrokenLinks, 1);
                continue;
            };
            plan.ends.push(ranks);
            let (a, b) = (&plan.spots[a], &plan.spots[b]);
            let both = a.iter().filter(|page| b.binary_search(page).is_ok());
            let common: Vec<usize> = both.copied().collect();
            drawn += common.len();
            if drawn > MAX_OBJECTS {
                return Err(ImportError::TooManyObjects(drawn));
            }
            let own = link.page_du_trace.as_deref().and_then(|page| plan.page(page));
            let is_stray = own.is_none() && is_named(link.page_du_trace.as_deref());
            let own = own.filter(|page| common.contains(page));
            let own = own.or_else(|| common.first().copied());
            for page in &common {
                plan.pages[*page].links.push((rank, own == Some(*page)));
            }
            if common.is_empty() {
                plan.crossing += 1;
                continue;
            }
            // Chaque page prend le premier tracé qui la nomme ; les autres ne servent pas.
            let traces = link.ailleurs.items.iter();
            let named = traces.filter_map(|trace| plan.page(trace.page.as_deref()?));
            let (mut traced, undrawn): (Vec<usize>, Vec<usize>) =
                named.partition(|page| common.binary_search(page).is_ok());
            traced.retain(|page| own != Some(*page));
            traced.sort_unstable();
            traced.dedup();
            plan.report.add(Omission::StrayObjects, usize::from(is_stray));
            plan.report.add(Omission::StrayRoutes, undrawn.len());
            let stray = link.ailleurs.total - undrawn.len() - traced.len();
            plan.report.add(Omission::StrayPlaces, stray);
        }
        Ok(plan)
    }

    /// Le rang d'une page, par son identifiant.
    pub fn page(&self, id: &str) -> Option<usize> {
        self.names.get(id).copied()
    }

    /// Vrai si cet équipement n'est sur aucune page après celle-ci.
    pub fn is_last(&self, device: usize, here: usize) -> bool {
        let last = self.spots.get(device).and_then(|pages| pages.last());
        last.is_none_or(|last| *last <= here)
    }

    /// Les câbles qui ne sont pas dessinés ici, et dont un bout l'est.
    pub fn links_elsewhere(&self, here: usize) -> impl Iterator<Item = usize> {
        let is_here = move |device: &Option<usize>| {
            let pages = device.and_then(|device| self.spots.get(device));
            pages.is_some_and(|pages| pages.binary_search(&here).is_ok())
        };
        let ends = self.ends.iter().enumerate();
        ends.filter(move |(_, [a, b])| is_here(a) != is_here(b))
            .map(|(rank, _)| rank)
    }
}

/// Vrai si un objet nomme une page.
fn is_named(page: Option<&str>) -> bool {
    page.is_some_and(|page| !page.trim().is_empty())
}

impl Sheet {
    fn named(name: &str, rank: usize) -> Self {
        let (name, _) = shorten(name, MAX_PAGE_NAME);
        Self {
            name: if name.is_empty() {
                format!("Page {}", rank + 1)
            } else {
                name
            },
            ..Self::default()
        }
    }
}

/// Lit un schéma de kyfRev, chaque page devenue un schéma. `watch` est appelé avant chaque page ; s'il rend faux, la lecture s'arrête.
///
/// Un équipement dessiné sur deux pages a le même identifiant dans les deux schémas.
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
    apart.add(Omission::Relations, raw.relations.0);
    apart.add(Omission::HardwareModels, raw.modeles.0);
    apart.add(Omission::Groupings, raw.ensembles.0);
    let (plan, shared) = if first_format {
        let mut plan = Plan::default();
        plan.pages.push(Sheet::named("", 0));
        (plan, None)
    } else {
        let plan = Plan::of(&mut raw)?;
        let mut ids: HashSet<ObjectId> = plan.ranks.keys().cloned().collect();
        let links = raw.liens.items.iter().map(|link| link.id.as_deref());
        let aggregates = raw.agregats.items.iter().map(|one| one.id.as_deref());
        ids.extend(links.chain(aggregates).flatten().map(ObjectId::new));
        let shared = Shared::read(&mut raw, ids, &mut apart);
        (plan, Some(shared))
    };
    apart.join(&plan.report);
    apart.add(Omission::LinksToOtherPages, plan.crossing);
    let owners = raw.agregats.items.iter().map(|one| one.equipement.as_deref());
    let is_lost =
        |device: &Option<&str>| device.is_none_or(|device| !plan.ranks.contains_key(&ObjectId::new(device)));
    if !first_format {
        apart.add(Omission::Aggregates, owners.filter(is_lost).count());
    }

    let mut pages = Vec::with_capacity(plan.pages.len());
    let mut left = Left::default();
    let (mut shapes, mut size) = (0, 0);
    for (here, sheet) in plan.pages.iter().enumerate() {
        let progress = Progress {
            page: here + 1,
            pages: plan.pages.len(),
            name: sheet.name.clone(),
            shapes,
        };
        if !watch(&progress) {
            return Err(ImportError::Stopped);
        }
        let mut report = Report::default();
        let document = if let Some(shared) = &shared {
            let document = read_page(&mut raw, &plan, here, title.clone(), &mut left, &mut report)?;
            shared.put_on(document)?
        } else {
            let (devices, links) = read_format_1(&mut raw, &mut report)?;
            Document::new(title.clone(), devices, links).map_err(ImportError::Model)?
        };
        size += document.size();
        if size > MAX_SIZE {
            return Err(ImportError::Model(ModelError::TooLarge));
        }
        shapes += document.devices().len() + document.links().len();
        pages.push(drawio::Page {
            name: sheet.name.clone(),
            report: told(&document, &report),
            document,
        });
    }

    apart.add(Omission::Aggregates, left.empty.len());
    let mut told_apart = drawio::Report::default();
    tell(&apart, &mut told_apart);
    for name in &plan.merged {
        told_apart.add(Reason::MergedPage, || name.clone(), None, None);
    }
    // Les VLAN sont les mêmes partout : ils se comptent une fois.
    told_apart.taken.vlans = shared.map_or(0, |shared| shared.vlans.len());
    drop(raw);
    let reports = pages.iter_mut().map(|page| &mut page.report).collect();
    unread::read(
        bytes,
        Tables::new(&plan.names, &plan.spots, reports, &mut told_apart),
    )?;
    Ok(drawio::Import {
        pages,
        apart: told_apart,
    })
}

fn told(document: &Document, report: &Report) -> drawio::Report {
    let mut told = drawio::Report::default();
    told.taken.devices = document.devices().len();
    told.taken.links = document.links().len();
    told.taken.add_ports(document.devices());
    tell(report, &mut told);
    for device in document.devices() {
        // Un type que ce catalogue n'a pas encore.
        if kyf_catalog::find(&device.kind).is_none() {
            told.add_unsure(device.kind.to_string(), GENERIC, device.id.clone());
        }
    }
    told
}

fn tell(report: &Report, told: &mut drawio::Report) {
    for (omission, count) in report.entries() {
        if let Some(reason) = reason(*omission) {
            told.add_count(reason, *count);
        }
    }
}

/// Comment le compte rendu le dit. `None` : ce qui ne manque pas quand toutes les pages se lisent, ou que [`unread`] compte page par page.
fn reason(omission: Omission) -> Option<Reason> {
    Some(match omission {
        Omission::Pages | Omission::DevicesOnOtherPages | Omission::Zones | Omission::Annotations => {
            return None;
        }
        Omission::LinksToOtherPages => Reason::CableToOtherPage,
        Omission::BrokenLinks => Reason::LooseCable,
        Omission::LoopLinks => Reason::LoopCable,
        Omission::Ports => Reason::ExtraPort,
        Omission::Vlans => Reason::UnreadVlan,
        Omission::HalfReadVlans => Reason::HalfReadVlan,
        Omission::LabelDetails => Reason::UnreadValue,
        Omission::CableNames => Reason::CableName,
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
        Omission::ClampedPositions => Reason::MovedObject,
    })
}

#[cfg(test)]
mod tests;
