//! Les pages qu'un export laisse, et ce qui s'en va avec elles.
//!
//! Règle : rien de ce qui ne vient que d'une page laissée n'entre dans le fichier. Le schéma est donc réduit avant que quoi que ce soit ne
//! s'écrive, ne se compte ou ne se dise. Une seule exception : un renvoi d'une page qui sort garde le nom de l'équipement d'en face et
//! celui de sa page, comme à l'écran ; l'avertissement le dit, et « Masquer les noms » les remplace. Voir l'ADR 0013.

use super::{Format, Wish, mask};
use crate::following::Passing;
use crate::review::{VlanSet, voice};
use kyf_model::{
    Aggregate, Device, Document, Interface, Link, ModelError, ObjectId, Page, PortVlans, Presence, Vlan,
    VlanId, VlanList,
};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt::Write as _;
use std::sync::Arc;

/// Les rangs des pages que cet export laisse. Vide pour un format qui les a toutes, et pour un schéma d'une page. `page` : celle que l'on
/// regarde, la seule d'une image.
pub(super) fn left(document: &Document, wish: &Wish, page: usize) -> BTreeSet<usize> {
    let all = || (0..document.page_count()).collect::<BTreeSet<_>>();
    if wish.format.is_picture() {
        return all().into_iter().filter(|own| *own != page).collect();
    }
    if !wish.format.has_pages() {
        return BTreeSet::new();
    }
    let left: BTreeSet<usize> = all().intersection(&wish.sheets.apart).copied().collect();
    // Toutes laissées, un dessin montre celle que l'on regarde.
    if left.len() == document.page_count() && wish.format != Format::Pdf {
        return left.into_iter().filter(|own| *own != page).collect();
    }
    left
}

/// Ce schéma sans ce qui n'est que sur les pages `left`. Ses pages gardent leur rang et leur identifiant. Le même, sans copie, si rien
/// n'est laissé.
///
/// # Errors
/// Un schéma déjà presque trop gros, que le nom de remplacement d'une page ferait déborder.
pub(super) fn reduced(
    document: &Arc<Document>,
    left: &BTreeSet<usize>,
    wish: &Wish,
) -> Result<Arc<Document>, ModelError> {
    if left.is_empty() {
        return Ok(Arc::clone(document));
    }
    let stays = |page: Option<&ObjectId>| document.page_rank(page).is_some_and(|rank| !left.contains(&rank));
    let devices = document.devices().iter();
    let kept: HashSet<&ObjectId> = devices
        .filter(|device| document.pages_of(device).any(|page| !left.contains(&page)))
        .map(|device| &device.id)
        .collect();
    let is_kept = |id: &ObjectId| kept.contains(id);
    // Un câble d'une page qui sort garde ses deux bouts : il y est un renvoi.
    let links = document.links().iter();
    let links = links.filter(|link| is_kept(&link.a.device) || is_kept(&link.b.device));
    let links: Vec<_> = links.cloned().collect();
    let ends = links.iter().flat_map(|link| [&link.a.device, &link.b.device]);
    let faced: HashSet<&ObjectId> = ends.filter(|id| !is_kept(id)).collect();
    let told = told(document, &links, &faced);

    let (mut own, mut apart) = (VlanSet::default(), VlanSet::default());
    for (device, vlans) in written(document) {
        note(if is_kept(device) { &mut own } else { &mut apart }, vlans);
    }
    // Un plan qui suit un VLAN n'écrit que celui-là : il lui faut ceux des deux bouts pour dire où il s'arrête.
    let follows = wish.format.is_picture() || wish.format == Format::Pdf;
    let followed = wish.following.filter(|_| follows);
    let followed = followed.filter(|vlan| Passing::of(document, document, *vlan).is_some());

    let groups = document.aggregates().iter();
    let mut loose: HashMap<(&ObjectId, &ObjectId), Option<PortVlans>> = HashMap::new();
    let groups = groups.filter_map(|group| {
        if is_kept(&group.device) {
            return Some(group.clone());
        }
        if !faced.contains(&group.device) {
            return None;
        }
        if followed.is_some() {
            return Some(Aggregate {
                name: String::new(),
                ..group.clone()
            });
        }
        // Son nom se lirait sur un plan compact : ses ports prennent ses VLAN, et il s'en va.
        let members = group.members.iter().map(|member| (&group.device, member));
        loose.extend(members.map(|member| (member, group.vlans.clone())));
        None
    });
    let groups: Vec<Aggregate> = groups.collect();
    let vlans = |device: &ObjectId, port: &Interface| {
        let vlans = loose.get(&(device, &port.id)).unwrap_or(&port.vlans);
        vlans.as_ref().map(|vlans| match followed {
            Some(_) => vlans.clone(),
            None => within(vlans, &own),
        })
    };
    let devices = document.devices().iter().filter_map(|device| {
        if is_kept(&device.id) {
            // Un renvoi mène ainsi à une page qui sort, dès qu'il y en a une.
            let pages = document.pages_of(device).filter(|page| !left.contains(page));
            return Some(placed(document, device, pages));
        }
        let ports = device.interfaces.iter().map(|port| Interface {
            name: String::new(),
            address: None,
            details: None,
            vlans: vlans(&device.id, port),
            ..port.clone()
        });
        let pages = told.get(&device.id)?.iter().copied();
        Some(Device {
            address: None,
            details: None,
            interfaces: ports.collect(),
            ..placed(document, device, pages)
        })
    });
    let devices = devices.collect();

    let declared = document.vlans().iter().filter_map(|vlan| {
        if own.has(vlan.number) || !apart.has(vlan.number) {
            return Some(vlan.clone());
        }
        // On a demandé à le suivre : son numéro et sa couleur restent, pas son nom.
        (followed == Some(vlan.number)).then(|| Vlan {
            name: String::new(),
            details: None,
            ..vlan.clone()
        })
    });
    let mut declared: Vec<Vlan> = declared.collect();
    // Suivi sans être déclaré, et sur une page laissée seulement : sans lui, le plan ne pâlirait plus.
    let unknown = followed.filter(|vlan| !own.has(*vlan) && declared.iter().all(|own| own.number != *vlan));
    if let Some(vlan) = unknown {
        let mut id = "suivi".to_owned();
        while declared.iter().any(|own| own.id.as_str() == id) {
            id.push('-');
        }
        declared.push(Vlan::new(ObjectId::new(id), vlan, ""));
    }
    let pages = document.pages().iter().enumerate().map(|(rank, page)| {
        let hides = wish.hidden.names && left.contains(&rank) && !page.name.trim().is_empty();
        Page {
            id: page.id.clone(),
            name: if hides {
                format!("Page {}", rank + 1)
            } else {
                page.name.clone()
            },
        }
    });
    let areas = document.areas().iter().filter(|own| stays(own.page.as_ref()));
    let notes = document.notes().iter().filter(|own| stays(own.page.as_ref()));
    let relations = document.relations().iter();
    let relations = relations.filter(|own| is_kept(&own.a) && is_kept(&own.b));
    let drawn = (
        areas.cloned().collect(),
        notes.cloned().collect(),
        relations.cloned().collect(),
    );
    let objects = (devices, links);
    let made = mask::rebuilt(document, pages.collect(), objects, groups, declared, drawn)?;
    Ok(Arc::new(made))
}

/// Les pages que nomment à l'écran les renvois vers ces équipements : voir [`kyf_model::Lead::page`]. Le fichier n'en nomme pas d'autres.
fn told<'a>(
    document: &Document,
    links: &[Link],
    faced: &HashSet<&'a ObjectId>,
) -> HashMap<&'a ObjectId, BTreeSet<usize>> {
    let mut all: HashMap<&ObjectId, BTreeSet<usize>> = HashMap::new();
    for link in links {
        for (to, from) in [(&link.a, &link.b), (&link.b, &link.a)] {
            let (Some(id), Some(from)) = (faced.get(&to.device), document.device(&from.device)) else {
                continue;
            };
            let Some(to) = document.device(id) else { continue };
            let both = document.pages_of(to);
            let both = both.filter(|page| document.place_on(from, *page).is_some());
            let page = both.min().or_else(|| document.pages_of(to).min());
            all.entry(id).or_default().extend(page);
        }
    }
    all
}

/// Cet équipement sur ces seules pages, à sa place sur chacune.
fn placed(document: &Document, device: &Device, pages: impl Iterator<Item = usize>) -> Device {
    let places = pages.filter_map(|rank| {
        Some(Presence {
            page: document.pages().get(rank)?.id.clone(),
            position: document.place_on(device, rank)?,
        })
    });
    let mut places = places.collect::<Vec<_>>().into_iter();
    let Some(first) = places.next() else {
        return device.clone();
    };
    Device {
        position: first.position,
        page: Some(first.page),
        elsewhere: places.collect(),
        ..device.clone()
    }
}

/// Ce que note chaque port et chaque agrégat, et l'équipement qui le porte.
fn written(document: &Document) -> impl Iterator<Item = (&ObjectId, &PortVlans)> {
    let ports = document.devices().iter().flat_map(|device| {
        let ports = device.interfaces.iter();
        ports.filter_map(|port| Some((&device.id, port.vlans.as_ref()?)))
    });
    let groups = document.aggregates().iter();
    ports.chain(groups.filter_map(|group| Some((&group.device, group.vlans.as_ref()?))))
}

/// Ajoute les VLAN que ceci nomme. « Tous » n'en nomme aucun.
fn note(all: &mut VlanSet, vlans: &PortVlans) {
    let list = vlans.tagged.as_ref().map(VlanSet::new);
    if let Some(list) = list.filter(|list| !list.is_all()) {
        all.add(&list);
    }
    for vlan in [vlans.untagged, vlans.voice].into_iter().flatten() {
        all.put(vlan);
    }
}

/// Le même réglage, sans les numéros qu'aucune page qui sort ne nomme.
fn within(vlans: &PortVlans, own: &VlanSet) -> PortVlans {
    let named = |vlan: Option<VlanId>| vlan.filter(|vlan| own.has(*vlan));
    let tagged = vlans.tagged.as_ref();
    PortVlans {
        mode: vlans.mode,
        untagged: named(vlans.untagged),
        tagged: tagged.and_then(|list| {
            if VlanSet::new(list).is_all() {
                Some(list.clone())
            } else {
                shared(list, own)
            }
        }),
        voice: named(voice(vlans)),
    }
}

/// Ce que cette liste a de commun avec ces VLAN, dans le même ordre. `None` s'il n'en reste rien.
fn shared(list: &VlanList, own: &VlanSet) -> Option<VlanList> {
    let mut text = String::new();
    for part in list.to_string().split(',') {
        let (first, last) = part.split_once('-').unwrap_or((part, part));
        let (first, last): (u16, u16) = (first.parse().ok()?, last.parse().ok()?);
        let mut start = None;
        for number in first..=last {
            let is_named = VlanId::new(number).is_some_and(|vlan| own.has(vlan));
            if is_named && start.is_none() {
                start = Some(number);
            }
            let ends = !is_named || number == last;
            if let Some(from) = start.take_if(|_| ends) {
                let to = if is_named { number } else { number - 1 };
                // Écrire dans un texte n'échoue pas.
                let _ = write!(text, "{from}-{to},");
            }
        }
    }
    VlanList::parse(&text)
}
