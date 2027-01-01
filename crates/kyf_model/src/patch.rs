//! Une différence entre deux documents : ce qui part, ce qui arrive, et à quel rang.

use crate::{
    Aggregate, Area, Cabling, Cited, Detail, Device, DeviceDetails, Document, Ignored, Interface,
    LabelSettings, Link, LinkDetails, Member, ModelError, Note, ObjectId, Page, PortDetails, PortVlans,
    Property, Relation, View, Vlan, VlanDetails,
};
use std::collections::HashMap;
use std::mem::size_of;
use std::sync::Arc;

/// Un objet qui change, avec son rang dans le document d'avant et dans celui d'après.
///
/// Sans `before`, il est ajouté. Sans `after`, il est retiré. Avec les deux, il est remplacé.
#[derive(Clone, Debug, PartialEq)]
pub struct Change<T> {
    /// Son rang et son contenu, avant.
    pub before: Option<(usize, T)>,
    /// Son rang et son contenu, après.
    pub after: Option<(usize, T)>,
}

impl<T> Change<T> {
    /// Un objet ajouté.
    pub fn added(rank: usize, after: T) -> Self {
        Self {
            before: None,
            after: Some((rank, after)),
        }
    }

    /// Un objet retiré.
    pub fn removed(rank: usize, before: T) -> Self {
        Self {
            before: Some((rank, before)),
            after: None,
        }
    }

    /// Un objet remplacé, au même rang.
    pub fn replaced(rank: usize, before: T, after: T) -> Self {
        Self {
            before: Some((rank, before)),
            after: Some((rank, after)),
        }
    }
}

/// Ce qu'un document a en plus de ses objets.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// Son titre.
    pub title: String,
    /// Ses VLAN déclarés.
    pub vlans: Vec<Vlan>,
    /// L'aspect de ses câbles.
    pub cabling: Cabling,
    /// Ce qui s'écrit sur le plan.
    pub labels: LabelSettings,
    /// Ce qu'il dit de lui-même.
    pub description: String,
    /// Comment il se regarde.
    pub view: View,
    /// Les points de la revue à ne plus montrer.
    pub ignored: Vec<Ignored>,
}

impl Settings {
    /// Ceux d'un document.
    pub fn of(document: &Document) -> Self {
        Self {
            title: document.title.clone(),
            vlans: document.vlans.clone(),
            cabling: document.cabling,
            labels: document.labels,
            description: document.description.clone(),
            view: document.view,
            ignored: document.ignored.clone(),
        }
    }

    fn weight(&self) -> usize {
        let names = self.vlans.iter().map(|vlan| {
            let details = vlan.details.as_deref().map_or(0, vlan_details);
            block(vlan.name.len()) + id(&vlan.id) + details
        });
        let cited = |own: &Cited| id(&own.object) + own.port.as_ref().map_or(0, id);
        let ignored = self.ignored.iter().map(|own| {
            let objects = own.objects.iter().map(cited).sum::<usize>();
            block(own.rule.len()) + block(size_of_val(own.objects.as_slice())) + objects
        });
        size_of::<Self>()
            + block(self.description.len())
            + block(size_of_val(self.ignored.as_slice()))
            + ignored.sum::<usize>()
            + block(self.title.len())
            + block(size_of_val(self.vlans.as_slice()))
            + names.sum::<usize>()
    }
}

/// Une différence entière. Elle s'applique avec [`Document::apply`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Patch {
    /// Les pages qui changent. Changer la première a une suite : voir [`crate::Page`].
    pub pages: Vec<Change<Page>>,
    /// Les équipements qui changent.
    pub devices: Vec<Change<Device>>,
    /// Les câbles qui changent.
    pub links: Vec<Change<Link>>,
    /// Les agrégats qui changent.
    pub aggregates: Vec<Change<Aggregate>>,
    /// Les zones qui changent.
    pub areas: Vec<Change<Area>>,
    /// Les notes qui changent.
    pub notes: Vec<Change<Note>>,
    /// Les relations qui changent. Retirer un équipement demande de retirer les siennes.
    pub relations: Vec<Change<Relation>>,
    /// Le reste du document, avant et après. `None` : il ne change pas.
    pub settings: Option<Box<(Settings, Settings)>>,
}

impl Patch {
    /// La différence qui ramène au document d'avant.
    #[must_use]
    pub fn reversed(&self) -> Self {
        fn all<T: Clone>(changes: &[Change<T>]) -> Vec<Change<T>> {
            let turned = |change: &Change<T>| Change {
                before: change.after.clone(),
                after: change.before.clone(),
            };
            changes.iter().map(turned).collect()
        }
        Self {
            pages: all(&self.pages),
            devices: all(&self.devices),
            links: all(&self.links),
            aggregates: all(&self.aggregates),
            areas: all(&self.areas),
            notes: all(&self.notes),
            relations: all(&self.relations),
            settings: self
                .settings
                .as_deref()
                .map(|(before, after)| Box::new((after.clone(), before.clone()))),
        }
    }

    /// Vrai si elle ne change rien.
    pub fn is_empty(&self) -> bool {
        fn none<T: PartialEq>(changes: &[Change<T>]) -> bool {
            changes.iter().all(|change| change.before == change.after)
        }
        let is_same = self
            .settings
            .as_deref()
            .is_none_or(|(before, after)| before == after);
        is_same
            && none(&self.pages)
            && none(&self.devices)
            && none(&self.links)
            && none(&self.aggregates)
            && none(&self.areas)
            && none(&self.notes)
            && none(&self.relations)
    }

    /// Une estimation de la mémoire qu'elle occupe, en octets.
    pub fn weight(&self) -> usize {
        fn all<T: Weigh>(changes: &[Change<T>]) -> usize {
            let weight = |change: &Change<T>| match (&change.before, &change.after) {
                // Le texte des identifiants est partagé avec le document tant que l'objet y est.
                (Some((_, before)), Some((_, after))) => before.own() + after.own() + changed(before, after),
                (Some((_, one)), None) | (None, Some((_, one))) => {
                    let mut details = 0;
                    one.details(&mut |_, weight| details += weight);
                    one.own() + one.shared() + details
                }
                (None, None) => 0,
            };
            block(size_of_val(changes)) + changes.iter().map(weight).sum::<usize>()
        }
        let settings = self.settings.as_deref();
        let settings = settings.map_or(0, |(before, after)| before.weight() + after.weight());
        let objects = all(&self.devices) + all(&self.links) + all(&self.aggregates);
        let drawn = all(&self.areas) + all(&self.notes) + all(&self.relations);
        size_of::<Self>() + settings + all(&self.pages) + objects + drawn
    }
}

impl Document {
    /// La différence qui mène de ce document à `other`, quels qu'ils soient. Un objet qui reste le même n'y est pas.
    #[must_use]
    pub fn changes_to(&self, other: &Self) -> Patch {
        let (before, after) = (Settings::of(self), Settings::of(other));
        Patch {
            pages: between(&self.pages, &other.pages, |page| &page.id),
            devices: between(&self.devices, &other.devices, |device| &device.id),
            links: between(&self.links, &other.links, |link| &link.id),
            aggregates: between(&self.aggregates, &other.aggregates, |aggregate| &aggregate.id),
            areas: between(&self.areas, &other.areas, |area| &area.id),
            notes: between(&self.notes, &other.notes, |note| &note.id),
            relations: between(&self.relations, &other.relations, |relation| &relation.id),
            settings: (before != after).then(|| Box::new((before, after))),
        }
    }

    /// Le document après cette différence. Celui-ci ne change pas.
    ///
    /// # Errors
    /// [`ModelError::PatchMismatch`] si un objet d'avant n'est pas à sa place, égal, ou si un rang d'après n'existe pas, ou si le
    /// reste du document n'est pas celui d'avant ;
    /// sinon ce que [`Document::paged`] refuse.
    pub fn apply(&self, patch: &Patch) -> Result<Self, ModelError> {
        let pages = replaced(&self.pages, &patch.pages, |page| &page.id)?;
        let devices = replaced(&self.devices, &patch.devices, |device| &device.id)?;
        let links = replaced(&self.links, &patch.links, |link| &link.id)?;
        let aggregates = replaced(&self.aggregates, &patch.aggregates, |aggregate| &aggregate.id)?;
        let areas = replaced(&self.areas, &patch.areas, |area| &area.id)?;
        let notes = replaced(&self.notes, &patch.notes, |note| &note.id)?;
        let relations = replaced(&self.relations, &patch.relations, |relation| &relation.id)?;
        let own = Settings::of(self);
        let settings = match patch.settings.as_deref() {
            Some((before, _)) if *before != own => {
                return Err(ModelError::PatchMismatch(ObjectId::new("document")));
            }
            Some((_, after)) => after.clone(),
            None => own,
        };
        Ok(Self::paged(settings.title, pages, devices, links)?
            .with_aggregates(aggregates)?
            .with_vlans(settings.vlans)?
            .with_areas(areas)?
            .with_notes(notes)?
            .with_relations(relations)?
            .with_description(settings.description)?
            .with_ignored(settings.ignored)?
            .with_cabling(settings.cabling)
            .with_labels(settings.labels)
            .with_view(settings.view))
    }
}

/// Ce qui change d'une liste à l'autre. Un objet égal des deux côtés n'y est pas, tant que ceux-là gardent leur ordre.
fn between<T: Clone + PartialEq>(before: &[T], after: &[T], id: fn(&T) -> &ObjectId) -> Vec<Change<T>> {
    let mut ranks: HashMap<&ObjectId, usize> = before
        .iter()
        .enumerate()
        .map(|(rank, object)| (id(object), rank))
        .collect();
    let mut changes = Vec::new();
    let mut last = None;
    for (rank, object) in after.iter().enumerate() {
        let old = ranks.remove(id(object));
        let is_same = old.is_some_and(|old| last < Some(old) && before[old] == *object);
        if is_same {
            last = old;
            continue;
        }
        changes.push(Change {
            before: old.map(|old| (old, before[old].clone())),
            after: Some((rank, object.clone())),
        });
    }
    let mut gone: Vec<usize> = ranks.into_values().collect();
    gone.sort_unstable();
    changes.extend(
        gone.into_iter()
            .map(|rank| Change::removed(rank, before[rank].clone())),
    );
    changes
}

/// La liste, sans les objets d'avant, puis avec ceux d'après, chacun à son rang.
fn replaced<T: Clone + PartialEq>(
    list: &[T],
    changes: &[Change<T>],
    id: fn(&T) -> &ObjectId,
) -> Result<Vec<T>, ModelError> {
    let wrong = |object: &T| Err(ModelError::PatchMismatch(id(object).clone()));
    let mut gone = vec![false; list.len()];
    for (rank, object) in changes.iter().filter_map(|change| change.before.as_ref()) {
        if list.get(*rank) != Some(object) || std::mem::replace(&mut gone[*rank], true) {
            return wrong(object);
        }
    }
    let mut arrived: Vec<&(usize, T)> = changes
        .iter()
        .filter_map(|change| change.after.as_ref())
        .collect();
    arrived.sort_by_key(|(rank, _)| *rank);
    let mut kept = list
        .iter()
        .zip(&gone)
        .filter_map(|(object, gone)| (!gone).then_some(object));
    let mut result = Vec::with_capacity(list.len() + arrived.len());
    for (rank, object) in arrived {
        result.extend(kept.by_ref().take(rank.saturating_sub(result.len())).cloned());
        // Deux objets au même rang, ou un rang après la fin.
        if result.len() != *rank {
            return wrong(object);
        }
        result.push(object.clone());
    }
    result.extend(kept.cloned());
    Ok(result)
}

/// Ce qu'une réserve de mémoire coûte en plus de son contenu.
const BLOCK: usize = 16;

fn block(content: usize) -> usize {
    if content == 0 { 0 } else { content + BLOCK }
}

/// Le poids d'un objet hors de sa propre structure.
trait Weigh {
    /// Ce qui n'est qu'à lui.
    fn own(&self) -> usize;
    /// Les textes d'identifiants, que ses copies partagent.
    fn shared(&self) -> usize;
    /// L'adresse et le poids de chacun de ses détails. Deux copies partagent ceux qui ne changent pas.
    fn details(&self, _: &mut dyn FnMut(usize, usize)) {}
}

/// Ce que pèsent les détails que l'un de ces objets a et que l'autre n'a pas.
fn changed<T: Weigh>(before: &T, after: &T) -> usize {
    let mut old = HashMap::new();
    before.details(&mut |at, weight| _ = old.insert(at, weight));
    let mut new = 0;
    after.details(&mut |at, weight| {
        if old.remove(&at).is_none() {
            new += weight;
        }
    });
    new + old.into_values().sum::<usize>()
}

/// Donne l'adresse de ces détails et leur poids.
fn weighed<T>(details: Option<&Arc<T>>, weight: fn(&T) -> usize, tell: &mut dyn FnMut(usize, usize)) {
    if let Some(own) = details {
        tell(Arc::as_ptr(own).addr(), block(size_of::<T>()) + weight(own));
    }
}

fn texts<const COUNT: usize>(all: [Detail<'_>; COUNT]) -> usize {
    all.into_iter().map(|(_, _, text)| block(text.len())).sum()
}

fn strings(all: &[String]) -> usize {
    block(size_of_val(all)) + all.iter().map(|text| block(text.len())).sum::<usize>()
}

fn device_details(own: &DeviceDetails) -> usize {
    let members = own.members.iter().map(|one| texts(one.texts()));
    let properties = own.properties.iter().map(|one| texts(one.texts()));
    texts(own.texts())
        + strings(&own.tags)
        + block(size_of_val::<[Member]>(&own.members))
        + block(size_of_val::<[Property]>(&own.properties))
        + members.chain(properties).sum::<usize>()
}

fn port_details(own: &PortDetails) -> usize {
    texts(own.texts()) + strings(&own.macs) + strings(&own.more_addresses) + own.parent.as_ref().map_or(0, id)
}

fn link_details(own: &LinkDetails) -> usize {
    texts(own.texts())
}

fn vlan_details(own: &VlanDetails) -> usize {
    block(size_of::<VlanDetails>()) + texts(own.texts()) + strings(&own.subnets)
}

fn id(id: &ObjectId) -> usize {
    block(id.as_str().len() + 2 * size_of::<usize>())
}

fn text(text: Option<&String>) -> usize {
    text.map_or(0, |text| block(text.len()))
}

fn vlans(vlans: Option<&PortVlans>) -> usize {
    vlans
        .and_then(|vlans| vlans.tagged.as_ref())
        .map_or(0, |list| block(list.size()))
}

// Les pages que citent un équipement ou un câble partagent le texte de leur identifiant avec celles du document.
impl Weigh for Page {
    fn own(&self) -> usize {
        text(Some(&self.name))
    }

    fn shared(&self) -> usize {
        id(&self.id)
    }
}

impl Weigh for Device {
    fn own(&self) -> usize {
        let port = |port: &Interface| {
            text(Some(&port.name)) + text(port.address.as_ref()) + vlans(port.vlans.as_ref())
        };
        text(Some(&self.name))
            + text(self.address.as_ref())
            + self.group.as_ref().map_or(0, id)
            + block(size_of_val(self.elsewhere.as_slice()))
            + block(size_of_val(self.interfaces.as_slice()))
            + self.interfaces.iter().map(port).sum::<usize>()
    }

    fn shared(&self) -> usize {
        id(&self.id) + self.interfaces.iter().map(|port| id(&port.id)).sum::<usize>()
    }

    fn details(&self, tell: &mut dyn FnMut(usize, usize)) {
        weighed(self.details.as_ref(), device_details, tell);
        for port in &self.interfaces {
            weighed(port.details.as_ref(), port_details, tell);
        }
    }
}

impl Weigh for Link {
    fn own(&self) -> usize {
        let others = self.elsewhere.iter();
        let others = others.map(|trace| block(size_of_val(trace.waypoints.as_slice())));
        block(size_of_val(self.waypoints.as_slice()))
            + block(size_of_val(self.elsewhere.as_slice()))
            + others.sum::<usize>()
    }

    // Ses bouts citent les identifiants des équipements : seul le sien compte.
    fn shared(&self) -> usize {
        id(&self.id)
    }

    fn details(&self, tell: &mut dyn FnMut(usize, usize)) {
        weighed(self.details.as_ref(), link_details, tell);
    }
}

impl Weigh for Aggregate {
    fn own(&self) -> usize {
        text(Some(&self.name)) + block(size_of_val(self.members.as_slice())) + vlans(self.vlans.as_ref())
    }

    fn shared(&self) -> usize {
        id(&self.id)
    }
}

// Son groupe n'est partagé avec personne de sûr : il compte pour elle.
impl Weigh for Area {
    fn own(&self) -> usize {
        text(Some(&self.name)) + self.group.as_ref().map_or(0, id)
    }

    fn shared(&self) -> usize {
        id(&self.id)
    }
}

impl Weigh for Note {
    fn own(&self) -> usize {
        text(Some(&self.text)) + self.group.as_ref().map_or(0, id)
    }

    fn shared(&self) -> usize {
        id(&self.id)
    }
}

impl Weigh for Relation {
    fn own(&self) -> usize {
        let others = self.elsewhere.iter();
        let others = others.map(|course| block(size_of_val(course.waypoints.as_slice())));
        text(Some(&self.name))
            + block(size_of_val(self.waypoints.as_slice()))
            + block(size_of_val(self.elsewhere.as_slice()))
            + others.sum::<usize>()
    }

    fn shared(&self) -> usize {
        id(&self.id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Position;

    fn device(id: &str) -> Device {
        Device::new(ObjectId::new(id), "switch", id, Position::default())
    }

    fn document(ids: &str) -> Document {
        let devices = ids.chars().map(|id| device(&id.to_string())).collect();
        Document::new("Essai", devices, vec![]).unwrap()
    }

    fn order(document: &Document) -> String {
        document
            .devices()
            .iter()
            .map(|device| device.id.as_str())
            .collect()
    }

    fn change(before: Option<(usize, &str)>, after: Option<(usize, &str)>) -> Change<Device> {
        let side = |side: Option<(usize, &str)>| side.map(|(rank, id)| (rank, device(id)));
        Change {
            before: side(before),
            after: side(after),
        }
    }

    fn patch(devices: Vec<Change<Device>>) -> Patch {
        Patch {
            devices,
            ..Patch::default()
        }
    }

    #[test]
    fn les_rangs_d_apres_comptent_dans_le_document_d_apres() {
        let start = document("abcde");
        for (changes, expected) in [
            (
                vec![change(Some((1, "b")), None), change(Some((3, "d")), None)],
                "ace",
            ),
            (vec![change(None, Some((5, "f")))], "abcdef"),
            // Donnés dans le désordre.
            (
                vec![change(None, Some((6, "g"))), change(None, Some((0, "f")))],
                "fabcdeg",
            ),
            (vec![change(Some((0, "a")), Some((4, "a")))], "bcdea"),
            (vec![change(Some((2, "c")), Some((2, "z")))], "abzde"),
            (
                "abcde"
                    .char_indices()
                    .map(|(rank, id)| Change::removed(rank, device(&id.to_string())))
                    .collect(),
                "",
            ),
        ] {
            let patch = patch(changes);
            let next = start.apply(&patch).unwrap();
            assert_eq!(order(&next), expected);
            assert_eq!(next.apply(&patch.reversed()).unwrap(), start, "{expected}");
        }
    }

    #[test]
    fn une_difference_au_mauvais_document_est_refusee() {
        let start = document("abc");
        for changes in [
            vec![change(Some((0, "b")), None)],
            vec![change(Some((3, "d")), None)],
            vec![change(Some((0, "a")), None), change(Some((0, "a")), None)],
            vec![change(None, Some((4, "d")))],
            vec![change(None, Some((1, "d"))), change(None, Some((1, "e")))],
            vec![change(None, Some((usize::MAX, "d")))],
        ] {
            let error = start.apply(&patch(changes)).unwrap_err();
            assert_eq!(error.code(), "MDL-008", "{error}");
        }
        // Le même équipement, déplacé depuis.
        let mut moved = device("a");
        moved.position.x = 20.0;
        let error = start.apply(&patch(vec![Change::removed(0, moved)])).unwrap_err();
        assert_eq!(error, ModelError::PatchMismatch(ObjectId::new("a")));
    }

    #[test]
    fn une_difference_passe_par_les_memes_controles_que_la_lecture() {
        let start = document("abc");
        let twice = patch(vec![change(None, Some((3, "a")))]);
        assert_eq!(start.apply(&twice).unwrap_err().code(), "MDL-001");
        let mut far = device("a");
        far.position.x = f64::NAN;
        let far = patch(vec![Change::replaced(0, device("a"), far)]);
        assert_eq!(start.apply(&far).unwrap_err().code(), "MDL-003");
    }

    /// De n'importe quel document à n'importe quel autre, et retour.
    #[test]
    fn la_difference_entre_deux_documents_mene_de_l_un_a_l_autre() {
        let named = |ids: &str, title: &str| {
            let devices = ids.chars().map(|id| device(&id.to_string())).collect();
            Document::new(title, devices, vec![]).unwrap()
        };
        let all = [
            "", "a", "abc", "cba", "bxd", "abcdef", "fabcde", "acebdf", "xyz", "fxbya",
        ];
        for from in all {
            for to in all {
                for title in ["Essai", "Autre"] {
                    let (start, end) = (named(from, "Essai"), named(to, title));
                    let patch = start.changes_to(&end);
                    assert_eq!(patch.is_empty(), start == end);
                    assert_eq!(start.apply(&patch).unwrap(), end, "{from} {to}");
                    assert_eq!(end.apply(&patch.reversed()).unwrap(), start, "{from} {to}");
                }
            }
        }
        // Un seul ajout ne compte qu'un objet.
        assert_eq!(document("abcd").changes_to(&document("xabcd")).devices.len(), 1);
        // Le même équipement, ailleurs.
        let mut moved = device("b");
        moved.position.x = 20.0;
        let end = Document::new("Essai", vec![device("a"), moved, device("c")], vec![]).unwrap();
        let patch = document("abc").changes_to(&end);
        assert_eq!(patch.devices.len(), 1);
        assert_eq!(document("abc").apply(&patch).unwrap(), end);
        // Le reste du document n'est pas celui d'avant.
        let patch = named("a", "Un").changes_to(&named("a", "Deux"));
        assert_eq!(named("a", "Trois").apply(&patch).unwrap_err().code(), "MDL-008");
    }

    /// Un équipement déplacé garde ses détails : « Annuler » ne les compte pas. Changés, ils comptent deux fois.
    #[test]
    fn les_details_partages_ne_pesent_rien() {
        use crate::{DeviceDetails, noted};
        let told = |notes: &str| {
            noted(DeviceDetails {
                notes: notes.repeat(4_000),
                ..DeviceDetails::default()
            })
        };
        let mut before = device("a");
        before.details = told("a");
        let start = Document::new("", vec![before.clone()], vec![]).unwrap();
        let weight = |after: Device| {
            let end = Document::new("", vec![after], vec![]).unwrap();
            start.changes_to(&end).weight()
        };
        let moved = weight(Device {
            position: crate::Position { x: 9.0, y: 0.0 },
            ..before.clone()
        });
        let changed = weight(Device {
            details: told("b"),
            ..before
        });
        assert!(moved < 4_000, "{moved}");
        assert!(changed > 8_000, "{changed}");
    }

    #[test]
    fn une_difference_sans_effet_est_vide() {
        assert!(Patch::default().is_empty());
        assert!(patch(vec![change(Some((0, "a")), Some((0, "a")))]).is_empty());
        assert!(!patch(vec![change(Some((0, "a")), Some((1, "a")))]).is_empty());
        assert!(!patch(vec![change(Some((0, "a")), None)]).is_empty());
    }
}
