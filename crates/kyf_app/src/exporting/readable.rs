//! Ce que l'on note des objets, et qui se lit encore dans un fichier masqué. La phrase sous les cases ne nomme que ce que ce schéma a et que
//! ce format écrit.

use kyf_model::{DeviceDetails, Document, Ignored, LinkDetails, Member, PortDetails, Property, VlanDetails};

/// Ce qui s'y lit, sorte par sorte.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Readable {
    descriptions: bool,
    places: bool,
    models: bool,
    systems: bool,
    serials: bool,
    asset_tags: bool,
    others: bool,
    /// Vrai si les numéros de série et d'inventaire sont masqués.
    pub hides_numbers: bool,
}

impl Readable {
    /// Ce que porte un fichier de kyfTopo : tout.
    pub fn in_file(document: &Document) -> Self {
        let mut own = Self {
            descriptions: has([document.description()]),
            ..Self::default()
        };
        for device in document.devices() {
            if let Some(details) = device.details.as_deref() {
                own.device(details);
                own.device_more(details);
            }
            for port in device
                .interfaces
                .iter()
                .filter_map(|port| port.details.as_deref())
            {
                // Les adresses ont leur case.
                let PortDetails {
                    description,
                    poe,
                    macs: _,
                    more_addresses: _,
                    parent: _,
                } = port;
                own.descriptions |= has([description]);
                own.others |= has([poe]);
            }
        }
        for link in document.links().iter().filter_map(|link| link.details.as_deref()) {
            let LinkDetails {
                name,
                category,
                technology,
                medium,
                description,
                notes,
                status: _,
                length: _,
            } = link;
            own.descriptions |= has([description]);
            own.others |= has([name, category, technology, medium, notes]);
        }
        for vlan in document.vlans().iter().filter_map(|vlan| vlan.details.as_deref()) {
            let VlanDetails {
                usage,
                description,
                subnets: _,
            } = vlan;
            own.descriptions |= has([description]);
            own.others |= has([usage]);
        }
        let mut ignored = document.ignored().iter();
        own.others |= ignored.any(|Ignored { rule, objects: _ }| has([rule]));
        own
    }

    /// Ce qu'écrivent les colonnes d'un tableau.
    pub fn in_table(document: &Document) -> Self {
        let mut own = Self::default();
        let mut devices = document.devices().iter();
        devices
            .by_ref()
            .filter_map(|device| device.details.as_deref())
            .for_each(|details| own.device(details));
        own
    }

    /// Ce que les deux portent d'un équipement. Chaque champ est nommé : un nouveau ne se compile pas sans que l'on dise où il va.
    fn device(&mut self, details: &DeviceDetails) {
        let DeviceDetails {
            // Il a la case des noms, et les adresses ont la leur.
            hostname: _,
            gateway: _,
            dns: _,
            role,
            status: _,
            criticality: _,
            vendor,
            model,
            serial,
            asset_tag,
            site,
            room,
            rack,
            rack_unit,
            warranty,
            description,
            // Voir `device_more`.
            system: _,
            contact: _,
            documentation: _,
            vrf: _,
            notes: _,
            tags: _,
            members: _,
            properties: _,
        } = details;
        self.descriptions |= has([description]);
        self.places |= has([site, room, rack, rack_unit]);
        self.models |= has([vendor, model]);
        self.serials |= has([serial]);
        self.asset_tags |= has([asset_tag]);
        self.others |= has([role, warranty]);
    }

    /// Ce que le tableau ne porte pas.
    fn device_more(&mut self, details: &DeviceDetails) {
        self.systems |= has([&details.system]);
        self.others |= has([
            &details.contact,
            &details.documentation,
            &details.vrf,
            &details.notes,
        ]);
        self.others |= has(&details.tags);
        for Member {
            name: _,
            model,
            serial,
        } in &details.members
        {
            self.models |= has([model]);
            self.serials |= has([serial]);
        }
        for Property { name, value } in &details.properties {
            self.others |= has([name, value]);
        }
    }

    /// « les descriptions », « les lieux »…
    pub fn said(&self) -> impl Iterator<Item = &'static str> {
        let shows_numbers = !self.hides_numbers;
        [
            (self.descriptions, "les descriptions"),
            (self.places, "les lieux"),
            (self.models, "les modèles"),
            (self.systems, "les systèmes"),
            (self.systems, "leurs versions"),
            (self.serials && shows_numbers, "les numéros de série"),
            (self.asset_tags && shows_numbers, "les numéros d'inventaire"),
            (self.others, "les autres détails"),
        ]
        .into_iter()
        .filter(|(is, _)| *is)
        .map(|(_, name)| name)
    }
}

/// Vrai si l'un de ces textes dit quelque chose.
fn has(texts: impl IntoIterator<Item = impl AsRef<str>>) -> bool {
    texts.into_iter().any(|text| !text.as_ref().trim().is_empty())
}
