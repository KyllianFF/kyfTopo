//! Masquer ce que l'on note des objets. Un numéro de série, une salle ou une description peuvent nommer un client : tout ce qui n'est pas
//! un mot connu, un nombre ou un identifiant passe par le masque.

use super::written::Plain;
use super::{Mask, Reading, Relief, Stand, plain};
use kyf_exchange::to_drawio::Place;
use kyf_model::{
    DeviceDetails, Document, Ignored, Interface, LinkDetails, MAX_DETAIL, MAX_PROPERTY_NAME, MAX_RULE,
    MAX_SHORT_TEXT, MAX_TAG, MAX_USAGE, Member, ObjectId, PortDetails, Property, VlanDetails, one_line,
};
use std::collections::HashMap;
use std::sync::Arc;

/// Ces mots, même suivis d'un numéro, ne disent pas de quelle pile il s'agit.
const STACK: [&str; 7] = ["membre", "member", "noeud", "node", "pile", "stack", "unit"];

/// Les champs qui ne sont qu'une adresse : ils se remplacent en entier.
pub fn addresses(document: &Document) -> impl Iterator<Item = &String> {
    let devices = document.devices().iter().flat_map(|device| {
        let ports = device.interfaces.iter().flat_map(|port| &port.address);
        let own = device.details.iter().flat_map(|own| [&own.gateway, &own.dns]);
        let more = device.interfaces.iter().flat_map(|port| &port.details);
        let more = more.flat_map(|own| own.more_addresses.iter().chain(&own.macs));
        device.address.iter().chain(ports).chain(own).chain(more)
    });
    let vlans = document.vlans().iter().flat_map(|vlan| &vlan.details);
    devices.chain(vlans.flat_map(|own| &own.subnets))
}

/// Vrai si le schéma a une adresse que son plan ne montre jamais.
pub fn has_unseen_address(document: &Document) -> bool {
    let shown = document.devices().iter().map(|device| {
        let ports = device.interfaces.iter().flat_map(|port| &port.address);
        device.address.iter().chain(ports).count()
    });
    addresses(document).count() > shown.sum()
}

fn detail(text: &str) -> (Place, &str) {
    (Place::Details, text)
}

/// Les autres textes, et où ils sont. Un nom d'hôte ou de membre vaut celui d'un équipement.
pub fn texts(document: &Document) -> impl Iterator<Item = (Place, &str)> {
    let devices = document.devices().iter().flat_map(|device| {
        let own = device.details.iter().flat_map(|own| {
            let texts = own.texts().into_iter().filter_map(|(key, _, text)| match key {
                "gateway" | "dns" => None,
                "hostname" => Some((Place::DeviceName, text.as_str())),
                _ => Some(detail(text)),
            });
            let members = own.members.iter().flat_map(|one| {
                let place = |key| {
                    if key == "name" {
                        Place::DeviceName
                    } else {
                        Place::Details
                    }
                };
                one.texts().map(|(key, _, text)| (place(key), text.as_str()))
            });
            let properties = own.properties.iter().flat_map(|one| one.texts());
            let properties = properties.map(|(_, _, text)| detail(text));
            let tags = own.tags.iter().map(|text| detail(text));
            texts.chain(members).chain(properties).chain(tags)
        });
        let ports = device.interfaces.iter().flat_map(|port| &port.details);
        own.chain(ports.flat_map(|own| own.texts()).map(|(_, _, text)| detail(text)))
    });
    let links = document.links().iter().flat_map(|link| &link.details);
    let links = links.flat_map(|own| own.texts());
    let vlans = document.vlans().iter().flat_map(|vlan| &vlan.details);
    let vlans = vlans.flat_map(|own| own.texts());
    let rules = document.ignored().iter().map(|own| detail(&own.rule));
    [(Place::Details, document.description())]
        .into_iter()
        .chain(devices)
        .chain(links.chain(vlans).map(|(_, _, text)| detail(text)))
        .chain(rules)
}

impl Mask {
    /// Relève les noms d'hôte et ceux des membres : ils disent l'équipement autant que le sien. Ceux des équipements d'abord.
    pub(super) fn aliases(&mut self, document: &Document, relief: &mut Relief) {
        let mut ranks = self.names.values().copied().max().unwrap_or(0);
        for device in document.devices() {
            let Some(own) = &device.details else { continue };
            let read = |text: &str| Some(Plain::new(&one_line(text))).filter(|own| !own.signs.is_empty());
            let host = read(&own.hostname);
            let members: Vec<Plain> = own.members.iter().filter_map(|one| read(&one.name)).collect();
            if host.is_none() && members.is_empty() {
                continue;
            }
            let known = self.names.get(&plain(&device.name));
            let known = known.or_else(|| self.names.get(&host.as_ref()?.text()));
            let rank = known.copied().unwrap_or_else(|| {
                ranks += 1;
                ranks
            });
            if let Some(host) = host.filter(|host| !self.names.contains_key(&host.text())) {
                relief.name(&host, Stand::Device(rank));
                self.names.insert(host.text(), rank);
            }
            for member in members {
                let text = member.text();
                let mut words = text
                    .split(|sign: char| !sign.is_alphanumeric())
                    .filter(|word| !word.is_empty());
                // « Membre 2 » se lit dans bien des textes, et ne nomme personne.
                let is_dull = words.all(|word| {
                    let word = word.trim_end_matches(|sign: char| sign.is_ascii_digit());
                    word.is_empty() || STACK.contains(&word) || relief.common.contains(word)
                });
                if is_dull {
                    // Un long nombre, lui, dit de qui l'on parle : trop courant pour être remplacé ailleurs, il se signale.
                    relief.numbers_of(&text);
                } else {
                    relief.name(&member, Stand::Device(rank));
                }
            }
        }
    }

    /// Un texte libre, d'une ou de plusieurs lignes.
    fn free(&mut self, text: &mut String, max: usize) {
        *text = self.lines(text, max);
    }

    /// Une description ou une note : un numéro s'y remplace aussi.
    fn prose(&mut self, text: &mut String, max: usize) {
        self.replacing(|own| own.free(text, max));
    }

    fn address_field(&mut self, text: &mut String, max: usize) {
        if self.hidden.addresses && !plain(text).is_empty() {
            let rank = self.address(text);
            *text = self.written(Stand::Address(rank));
        } else {
            self.free(text, max);
        }
    }

    fn number_field(&mut self, text: &mut String, max: usize) {
        match self.serials.as_ref().and_then(|own| own.stand(text)) {
            Some(stand) => *text = stand.text(),
            None => self.free(text, max),
        }
    }

    pub(super) fn device_details(&mut self, details: &mut Arc<DeviceDetails>) {
        let own = Arc::make_mut(details);
        for (key, max, text) in own.texts_mut() {
            match key {
                "hostname" => match self.names.get(&plain(text)) {
                    Some(rank) => *text = Stand::Device(*rank).text(),
                    None => self.free(text, max),
                },
                "gateway" | "dns" => self.address_field(text, max),
                "serial" | "assetTag" => self.number_field(text, max),
                "description" | "notes" => self.prose(text, max),
                "warranty" => {
                    self.reads(Reading::Dated);
                    self.free(text, max);
                    self.reads(Reading::Told);
                }
                _ => self.free(text, max),
            }
        }
        // Chaque champ est nommé : un nouveau ne se compile pas sans que l'on décide ici de ce qu'il devient.
        let DeviceDetails {
            hostname: _,
            role: _,
            status: _,
            criticality: _,
            vendor: _,
            model: _,
            serial: _,
            asset_tag: _,
            site: _,
            room: _,
            rack: _,
            rack_unit: _,
            system: _,
            contact: _,
            documentation: _,
            warranty: _,
            gateway: _,
            dns: _,
            vrf: _,
            description: _,
            notes: _,
            tags,
            members,
            properties,
        } = own;
        for tag in tags {
            self.free(tag, MAX_TAG);
        }
        for (rank, Member { name, model, serial }) in members.iter_mut().enumerate() {
            if self.hidden.names && !plain(name).is_empty() {
                *name = format!("Membre {}", rank + 1);
            } else {
                self.free(name, MAX_DETAIL);
            }
            self.free(model, MAX_DETAIL);
            self.number_field(serial, MAX_DETAIL);
        }
        for Property { name, value } in properties {
            self.free(name, MAX_PROPERTY_NAME);
            self.prose(value, MAX_DETAIL);
        }
    }

    pub(super) fn port_details(&mut self, details: &mut Arc<PortDetails>) {
        let PortDetails {
            description,
            poe,
            macs,
            more_addresses,
            parent: _,
        } = Arc::make_mut(details);
        self.prose(description, MAX_DETAIL);
        self.free(poe, MAX_SHORT_TEXT);
        for address in macs.iter_mut().chain(more_addresses) {
            self.address_field(address, MAX_SHORT_TEXT);
        }
    }

    pub(super) fn link_details(&mut self, details: &mut Arc<LinkDetails>) {
        let own = Arc::make_mut(details);
        for (key, max, text) in own.texts_mut() {
            match key {
                "description" | "notes" => self.prose(text, max),
                _ => self.free(text, max),
            }
        }
        let LinkDetails {
            name: _,
            category: _,
            technology: _,
            medium: _,
            description: _,
            notes: _,
            status: _,
            length: _,
        } = own;
    }

    pub(super) fn vlan_details(&mut self, details: &mut Arc<VlanDetails>) {
        let VlanDetails {
            usage,
            description,
            subnets,
        } = Arc::make_mut(details);
        self.free(usage, MAX_USAGE);
        self.prose(description, MAX_DETAIL);
        for subnet in subnets {
            self.address_field(subnet, MAX_SHORT_TEXT);
        }
    }

    pub(super) fn ignored(&mut self, all: &mut Vec<Ignored>) {
        // L'empreinte d'une adresse la dirait à qui les essaierait toutes, et sans elle un point ne se tait plus : il ne sort pas.
        all.retain(|own| !crate::review::ignored::is_known(&own.rule));
        for Ignored { rule, objects: _ } in all {
            *rule = crate::review::ignored::bare(rule).to_owned();
            self.free(rule, MAX_RULE);
        }
    }
}

/// Le port dont chacun de ceux-ci est une part, aux identifiants d'après. `before` : les mêmes, avant.
pub fn rename_parents(rank: usize, before: &[Interface], after: &mut [Interface]) {
    let ids: HashMap<&ObjectId, ObjectId> = before
        .iter()
        .zip(after.iter())
        .map(|(old, new)| (&old.id, new.id.clone()))
        .collect();
    for (place, port) in after.iter_mut().enumerate() {
        let Some(details) = &mut port.details else {
            continue;
        };
        if details.parent.is_none() {
            continue;
        }
        if let Some(parent) = &mut Arc::make_mut(details).parent {
            let own = ids.get(parent).cloned();
            // Il n'est plus là : son identifiant ne doit pas partir non plus.
            *parent = own.unwrap_or_else(|| ObjectId::new(format!("py{}-{}", rank + 1, place + 1)));
        }
    }
}

/// Ce que citent les points ignorés, aux identifiants d'après. `before` et `after` : le même schéma, objet pour objet.
pub fn rename_cited(before: &Document, after: &Document) -> Vec<Ignored> {
    let mut all = before.ignored().to_vec();
    if all.is_empty() {
        return all;
    }
    fn ids<'a, T>(old: &'a [T], new: &'a [T], id: fn(&T) -> &ObjectId) -> Vec<(&'a ObjectId, &'a ObjectId)> {
        old.iter().zip(new).map(|(old, new)| (id(old), id(new))).collect()
    }
    let pairs = [
        ids(before.devices(), after.devices(), |own| &own.id),
        ids(before.links(), after.links(), |own| &own.id),
        ids(before.aggregates(), after.aggregates(), |own| &own.id),
        ids(before.vlans(), after.vlans(), |own| &own.id),
        ids(before.pages(), after.pages(), |own| &own.id),
        ids(before.areas(), after.areas(), |own| &own.id),
        ids(before.notes(), after.notes(), |own| &own.id),
        ids(before.relations(), after.relations(), |own| &own.id),
    ];
    let names: HashMap<&ObjectId, &ObjectId> = pairs.into_iter().flatten().collect();
    let devices = before.devices().iter().zip(after.devices());
    let ports: HashMap<(&ObjectId, &ObjectId), &ObjectId> = devices
        .flat_map(|(old, new)| {
            let ports = ids(&old.interfaces, &new.interfaces, |own| &own.id);
            ports.into_iter().map(|(port, own)| ((&old.id, port), own))
        })
        .collect();
    for (rank, own) in all.iter_mut().enumerate() {
        for (place, cited) in own.objects.iter_mut().enumerate() {
            let gone = |kind: &str| ObjectId::new(format!("{kind}{}-{}", rank + 1, place + 1));
            if let Some(port) = &mut cited.port {
                let known = ports.get(&(&cited.object, port)).copied();
                *port = known.cloned().unwrap_or_else(|| gone("pz"));
            }
            let known = names.get(&cited.object).copied();
            cited.object = known.cloned().unwrap_or_else(|| gone("oz"));
        }
    }
    all
}
