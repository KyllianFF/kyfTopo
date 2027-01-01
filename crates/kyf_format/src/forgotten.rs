//! Les mots inconnus qu'un choix de l'utilisateur remplace. Le document ne les connaît pas : c'est à [`Kept`] de les oublier, et de
//! les reprendre si le choix s'annule.

use crate::kept::{Extra, Kept};
use kyf_model::{Change, Device, Interface, Link, ObjectId, Patch};
use std::collections::HashMap;

/// Ce qu'une différence fait oublier : voir [`Kept::replaced_by`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Forgotten(Vec<Lost>);

#[derive(Clone, Debug, PartialEq, Eq)]
struct Lost {
    owner: Owner,
    key: &'static str,
    value: String,
}

/// L'objet qui portait un mot.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Owner {
    /// `None` : le document, et `within` dit lequel de ses réglages.
    object: Option<ObjectId>,
    /// Une de ses interfaces.
    port: Option<ObjectId>,
    /// Ce qu'il a sur cette autre page.
    page: Option<ObjectId>,
    /// Un objet qu'il contient, comme `vlans`.
    within: Option<&'static str>,
}

impl Forgotten {
    /// Vrai s'il n'y a rien à oublier.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Mémoire estimée, en octets.
    pub fn weight(&self) -> usize {
        let texts = self.0.iter().map(|lost| lost.value.len());
        size_of::<Lost>() * self.0.len() + texts.sum::<usize>()
    }
}

fn port<'a>(device: &'a Device, id: &ObjectId) -> Option<&'a Interface> {
    device.interfaces.iter().find(|port| port.id == *id)
}

/// Un objet dont le contenu change. Ce qui part garde ses mots : ils reviennent avec lui.
fn both<T>(changes: &[Change<T>]) -> impl Iterator<Item = (&T, &T)> {
    let changes = changes.iter();
    changes.filter_map(|change| Some((&change.before.as_ref()?.1, &change.after.as_ref()?.1)))
}

impl Kept {
    /// Les mots inconnus des champs que cette différence change.
    pub fn replaced_by(&self, patch: &Patch) -> Forgotten {
        let mut all = Forgotten::default();
        for (before, after) in both(&patch.devices) {
            self.device_words(before, after, &mut all);
        }
        for (before, after) in both(&patch.links) {
            self.link_words(before, after, &mut all);
        }
        for (before, after) in both(&patch.aggregates) {
            let mode = |vlans: &Option<_>| vlans.as_ref().map(|vlans: &kyf_model::PortVlans| vlans.mode);
            let owner = Owner {
                object: Some(before.id.clone()),
                port: None,
                page: None,
                within: Some("vlans"),
            };
            self.note(
                &owner,
                &[("mode", mode(&before.vlans) != mode(&after.vlans))],
                &mut all,
            );
        }
        if let Some((before, after)) = patch.settings.as_deref() {
            let (shape, vlans) = (
                before.cabling.shape != after.cabling.shape,
                before.labels.vlans != after.labels.vlans,
            );
            for (within, change) in [("cabling", ("shape", shape)), ("labels", ("vlans", vlans))] {
                let owner = Owner {
                    object: None,
                    port: None,
                    page: None,
                    within: Some(within),
                };
                self.note(&owner, &[change], &mut all);
            }
        }
        all
    }

    fn device_words(&self, before: &Device, after: &Device, all: &mut Forgotten) {
        let mut owner = Owner {
            object: Some(before.id.clone()),
            port: None,
            page: None,
            within: None,
        };
        self.note(&owner, &[("size", before.size != after.size)], all);
        let Some(ports) = self.ports.get(&before.id) else {
            return;
        };
        // Seules les interfaces qui ont de l'inconnu comptent.
        for id in ports.keys() {
            let (Some(before), Some(after)) = (port(before, id), port(after, id)) else {
                continue;
            };
            owner.port = Some(id.clone());
            owner.within = None;
            let changes = [
                ("kind", before.kind != after.kind),
                ("nature", before.nature != after.nature),
                ("role", before.role != after.role),
            ];
            self.note(&owner, &changes, all);
            let mode = |port: &Interface| port.vlans.as_ref().map(|vlans| vlans.mode);
            owner.within = Some("vlans");
            self.note(&owner, &[("mode", mode(before) != mode(after))], all);
        }
    }

    fn link_words(&self, before: &Link, after: &Link, all: &mut Forgotten) {
        let owner = Owner {
            object: Some(before.id.clone()),
            port: None,
            page: None,
            within: None,
        };
        let changes = [
            ("medium", before.medium != after.medium),
            ("style", before.style != after.style),
            ("shape", before.shape != after.shape),
            ("landing", before.landing != after.landing),
        ];
        self.note(&owner, &changes, all);
        // Ce qu'il a sur une autre page ne porte qu'un mot : la sorte de son palier.
        for page in self.elsewhere.get(&before.id).into_iter().flat_map(HashMap::keys) {
            let landing = |link: &Link| {
                let trace = link.elsewhere.iter().find(|trace| trace.page == *page);
                trace.and_then(|trace| trace.landing)
            };
            let owner = Owner {
                page: Some(page.clone()),
                ..owner.clone()
            };
            self.note(&owner, &[("landing", landing(before) != landing(after))], all);
        }
    }

    /// Ajoute à `all` les mots inconnus de ces champs, s'ils changent.
    fn note(&self, owner: &Owner, changes: &[(&'static str, bool)], all: &mut Forgotten) {
        let Some(extra) = self.extra(owner) else { return };
        let changed = changes.iter().filter(|(_, is_changed)| *is_changed);
        let words = changed.filter_map(|(key, _)| Some((*key, extra.unknown(key)?)));
        all.0.extend(words.map(|(key, value)| Lost {
            owner: owner.clone(),
            key,
            value: value.to_owned(),
        }));
    }

    /// Oublie ces mots.
    pub fn forget(&mut self, forgotten: &Forgotten) {
        for lost in &forgotten.0 {
            if let Some(extra) = self.extra_mut(&lost.owner) {
                extra.forget(lost.key);
            }
        }
    }

    /// Reprend ces mots, quand ce qui les avait fait oublier s'annule.
    pub fn give_back(&mut self, forgotten: &Forgotten) {
        for lost in &forgotten.0 {
            if let Some(extra) = self.extra_mut(&lost.owner) {
                extra.remember(lost.key, &lost.value);
            }
        }
    }

    fn extra(&self, owner: &Owner) -> Option<&Extra> {
        let Some(object) = &owner.object else {
            return match owner.within {
                Some("cabling") => Some(&self.cabling),
                Some("labels") => Some(&self.labels),
                _ => None,
            };
        };
        let extra = match (&owner.port, &owner.page) {
            (Some(port), _) => self.port(object, port),
            (None, Some(page)) => self.on_page(object, page),
            (None, None) => self.objects.get(object),
        }?;
        match owner.within {
            Some(key) => extra.nested(key),
            None => Some(extra),
        }
    }

    fn extra_mut(&mut self, owner: &Owner) -> Option<&mut Extra> {
        let Some(object) = &owner.object else {
            return match owner.within {
                Some("cabling") => Some(&mut self.cabling),
                Some("labels") => Some(&mut self.labels),
                _ => None,
            };
        };
        let extra = match (&owner.port, &owner.page) {
            (Some(port), _) => self.ports.get_mut(object)?.get_mut(port),
            (None, Some(page)) => self.elsewhere.get_mut(object)?.get_mut(page),
            (None, None) => self.objects.get_mut(object),
        }?;
        match owner.within {
            Some(key) => extra.nested_mut(key),
            None => Some(extra),
        }
    }
}
