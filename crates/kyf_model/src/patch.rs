//! Une différence entre deux documents : ce qui part, ce qui arrive, et à quel rang.

use crate::{Aggregate, Device, Document, Interface, Link, ModelError, ObjectId, PortVlans};
use std::collections::BTreeMap;
use std::mem::size_of;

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

    /// L'objet avant et après, s'il est seulement remplacé.
    fn in_place(&self) -> Option<(usize, &T, &T)> {
        match (&self.before, &self.after) {
            (Some((rank, before)), Some((same, after))) if rank == same => Some((*rank, before, after)),
            _ => None,
        }
    }
}

/// Une différence entière. Elle s'applique avec [`Document::apply`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Patch {
    /// Les équipements qui changent.
    pub devices: Vec<Change<Device>>,
    /// Les câbles qui changent.
    pub links: Vec<Change<Link>>,
    /// Les agrégats qui changent.
    pub aggregates: Vec<Change<Aggregate>>,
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
            devices: all(&self.devices),
            links: all(&self.links),
            aggregates: all(&self.aggregates),
        }
    }

    /// Vrai si elle ne change rien.
    pub fn is_empty(&self) -> bool {
        fn none<T: PartialEq>(changes: &[Change<T>]) -> bool {
            changes.iter().all(|change| change.before == change.after)
        }
        none(&self.devices) && none(&self.links) && none(&self.aggregates)
    }

    /// Cette différence puis la suivante, en une seule. `None` si l'une ajoute, retire ou change un rang, ou si elles ne se
    /// suivent pas.
    pub fn then(&self, next: &Self) -> Option<Self> {
        fn all<T: Clone + PartialEq>(first: &[Change<T>], next: &[Change<T>]) -> Option<Vec<Change<T>>> {
            let mut joined: BTreeMap<usize, (&T, &T)> = BTreeMap::new();
            for change in first {
                let (rank, before, after) = change.in_place()?;
                joined.insert(rank, (before, after));
            }
            for change in next {
                let (rank, before, after) = change.in_place()?;
                let pair = joined.entry(rank).or_insert((before, before));
                if pair.1 != before {
                    return None;
                }
                pair.1 = after;
            }
            let changed = joined.into_iter().filter(|(_, (before, after))| before != after);
            Some(
                changed
                    .map(|(rank, (before, after))| Change::replaced(rank, before.clone(), after.clone()))
                    .collect(),
            )
        }
        Some(Self {
            devices: all(&self.devices, &next.devices)?,
            links: all(&self.links, &next.links)?,
            aggregates: all(&self.aggregates, &next.aggregates)?,
        })
    }

    /// Une estimation de la mémoire qu'elle occupe, en octets.
    pub fn weight(&self) -> usize {
        fn all<T: Weigh>(changes: &[Change<T>]) -> usize {
            let weight = |change: &Change<T>| match (&change.before, &change.after) {
                // Le texte des identifiants est partagé avec le document tant que l'objet y est.
                (Some((_, before)), Some((_, after))) => before.own() + after.own(),
                (Some((_, one)), None) | (None, Some((_, one))) => one.own() + one.shared(),
                (None, None) => 0,
            };
            block(size_of_val(changes)) + changes.iter().map(weight).sum::<usize>()
        }
        size_of::<Self>() + all(&self.devices) + all(&self.links) + all(&self.aggregates)
    }
}

impl Document {
    /// Le document après cette différence. Celui-ci ne change pas.
    ///
    /// # Errors
    /// [`ModelError::PatchMismatch`] si un objet d'avant n'est pas à sa place, égal, ou si un rang d'après n'existe pas ;
    /// sinon ce que [`Document::new`] refuse.
    pub fn apply(&self, patch: &Patch) -> Result<Self, ModelError> {
        let devices = replaced(&self.devices, &patch.devices, |device| &device.id)?;
        let links = replaced(&self.links, &patch.links, |link| &link.id)?;
        let aggregates = replaced(&self.aggregates, &patch.aggregates, |aggregate| &aggregate.id)?;
        Ok(Self::new(self.title.clone(), devices, links)?
            .with_aggregates(aggregates)?
            .with_vlans(self.vlans.clone())?
            .with_cabling(self.cabling)
            .with_labels(self.labels))
    }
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

impl Weigh for Device {
    fn own(&self) -> usize {
        let port = |port: &Interface| {
            text(Some(&port.name)) + text(port.address.as_ref()) + vlans(port.vlans.as_ref())
        };
        text(Some(&self.name))
            + text(self.address.as_ref())
            + block(size_of_val(self.interfaces.as_slice()))
            + self.interfaces.iter().map(port).sum::<usize>()
    }

    fn shared(&self) -> usize {
        id(&self.id) + self.interfaces.iter().map(|port| id(&port.id)).sum::<usize>()
    }
}

impl Weigh for Link {
    fn own(&self) -> usize {
        block(size_of_val(self.waypoints.as_slice()))
    }

    // Ses bouts citent les identifiants des équipements : seul le sien compte.
    fn shared(&self) -> usize {
        id(&self.id)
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

    #[test]
    fn deux_differences_qui_se_suivent_n_en_font_qu_une() {
        let at = |x: f64| Device {
            position: Position { x, y: 0.0 },
            ..device("a")
        };
        let step = |from: f64, to: f64| patch(vec![Change::replaced(0, at(from), at(to))]);
        assert_eq!(step(0.0, 20.0).then(&step(20.0, 40.0)), Some(step(0.0, 40.0)));
        assert_eq!(step(0.0, 20.0).then(&step(20.0, 0.0)), Some(Patch::default()));
        assert_eq!(step(0.0, 20.0).then(&step(30.0, 40.0)), None);
        let other = patch(vec![Change::replaced(
            1,
            device("b"),
            Device {
                name: "B".to_owned(),
                ..device("b")
            },
        )]);
        assert_eq!(step(0.0, 20.0).then(&other).unwrap().devices.len(), 2);
        assert_eq!(
            step(0.0, 20.0).then(&patch(vec![Change::removed(0, at(20.0))])),
            None
        );
    }

    #[test]
    fn une_difference_sans_effet_est_vide() {
        assert!(Patch::default().is_empty());
        assert!(patch(vec![change(Some((0, "a")), Some((0, "a")))]).is_empty());
        assert!(!patch(vec![change(Some((0, "a")), Some((1, "a")))]).is_empty());
        assert!(!patch(vec![change(Some((0, "a")), None)]).is_empty());
    }
}
