//! Ce que l'on note des objets, et qui se lit encore dans un fichier masqué. La phrase sous les cases ne nomme que ce que ce schéma a et que
//! ce format écrit.

use crate::review::ignored::is_known;
use crate::texts::count;
use kyf_model::{
    Criticality, DeviceDetails, Document, Ignored, LinkDetails, Member, PortDetails, Property, Status,
    VlanDetails,
};
use std::collections::BTreeSet;

/// Les sortes que la phrase cite d'abord, au plus. Le reste se compte, et se lit en entier au survol.
const MOST: usize = 4;

/// Une sorte de détail. Dans l'ordre : ce qui dit le plus de chez qui l'on est passe en premier.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Sort {
    Contact,
    Place,
    Link,
    Serial,
    AssetTag,
    Notes,
    Description,
    Model,
    System,
    Tags,
    Status,
    Criticality,
    Length,
    Own,
    Other,
}

impl Sort {
    fn name(self) -> &'static str {
        match self {
            Self::Contact => "les contacts",
            Self::Place => "les lieux",
            Self::Link => "les liens",
            Self::Serial => "les numéros de série",
            Self::AssetTag => "les numéros d'inventaire",
            Self::Notes => "les notes d'équipements et de câbles",
            Self::Description => "les descriptions",
            Self::Model => "les fabricants et modèles",
            Self::System => "les systèmes et leurs versions",
            Self::Tags => "les étiquettes d'équipements",
            Self::Status => "les statuts",
            Self::Criticality => "les criticités",
            Self::Length => "les longueurs de câbles",
            Self::Own => "les champs ajoutés",
            Self::Other => "les autres détails",
        }
    }
}

/// Ce qui s'y lit, sorte par sorte.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Readable {
    sorts: BTreeSet<Sort>,
    /// Vrai si les numéros de série et d'inventaire sont masqués.
    pub hides_numbers: bool,
}

impl Readable {
    /// Ce que porte un fichier de kyfTopo : tout.
    pub fn in_file(document: &Document) -> Self {
        let mut own = Self::default();
        own.add(Sort::Description, [document.description()]);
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
                own.add(Sort::Description, [description]);
                own.add(Sort::Other, [poe]);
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
                status,
                length,
            } = link;
            own.add(Sort::Description, [description]);
            own.add(Sort::Notes, [notes]);
            own.add(Sort::Other, [name, category, technology, medium]);
            own.status(*status);
            own.sorts.extend(length.map(|_| Sort::Length));
        }
        for relation in document.relations() {
            own.status(relation.status);
        }
        for vlan in document.vlans().iter().filter_map(|vlan| vlan.details.as_deref()) {
            let VlanDetails {
                usage,
                description,
                subnets: _,
            } = vlan;
            own.add(Sort::Description, [description]);
            own.add(Sort::Other, [usage]);
        }
        for Ignored { rule, objects: _ } in document.ignored() {
            // Celles de la revue sont des mots de kyfTopo : elles ne disent rien du réseau.
            if !is_known(rule) {
                own.add(Sort::Other, [rule]);
            }
        }
        own
    }

    /// Ce qu'écrivent les colonnes d'un tableau.
    pub fn in_table(document: &Document) -> Self {
        let mut own = Self::default();
        let details = document
            .devices()
            .iter()
            .filter_map(|device| device.details.as_deref());
        details.for_each(|details| own.device(details));
        own
    }

    /// Cette sorte, si l'un de ces textes dit quelque chose.
    fn add(&mut self, sort: Sort, texts: impl IntoIterator<Item = impl AsRef<str>>) {
        if texts.into_iter().any(|text| !text.as_ref().trim().is_empty()) {
            self.sorts.insert(sort);
        }
    }

    /// « En service » est ce que tout est sans qu'on le dise.
    fn status(&mut self, status: Status) {
        if status != Status::Active {
            self.sorts.insert(Sort::Status);
        }
    }

    /// Ce que les deux portent d'un équipement. Chaque champ est nommé : un nouveau ne se compile pas sans que l'on dise où il va.
    fn device(&mut self, details: &DeviceDetails) {
        let DeviceDetails {
            // Il a la case des noms, et les adresses ont la leur.
            hostname: _,
            gateway: _,
            dns: _,
            role,
            status,
            criticality,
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
        self.add(Sort::Description, [description]);
        self.add(Sort::Place, [site, room, rack, rack_unit]);
        self.add(Sort::Model, [vendor, model]);
        self.add(Sort::Serial, [serial]);
        self.add(Sort::AssetTag, [asset_tag]);
        self.add(Sort::Other, [role, warranty]);
        self.status(*status);
        self.sorts
            .extend(criticality.map(|_: Criticality| Sort::Criticality));
    }

    /// Ce que le tableau ne porte pas.
    fn device_more(&mut self, details: &DeviceDetails) {
        self.add(Sort::System, [&details.system]);
        self.add(Sort::Contact, [&details.contact]);
        self.add(Sort::Link, [&details.documentation]);
        self.add(Sort::Notes, [&details.notes]);
        self.add(Sort::Tags, &details.tags);
        self.add(Sort::Other, [&details.vrf]);
        for Member {
            // Son nom vaut celui d'un équipement.
            name: _,
            model,
            serial,
        } in &details.members
        {
            self.add(Sort::Model, [model]);
            self.add(Sort::Serial, [serial]);
        }
        for Property { name, value } in &details.properties {
            self.add(Sort::Own, [name, value]);
        }
    }

    /// « les contacts », « les lieux »…
    pub fn said(&self) -> Vec<&'static str> {
        let is_hidden = |sort: &Sort| self.hides_numbers && matches!(sort, Sort::Serial | Sort::AssetTag);
        let shown = self.sorts.iter().filter(|sort| !is_hidden(sort));
        shown.map(|sort| sort.name()).collect()
    }
}

/// Les mêmes, en plus court s'il y en a trop : « 3 autres sortes de détails » pour finir.
pub(super) fn shortened(all: &[&str]) -> Vec<String> {
    let most = if all.len() > MOST + 1 { MOST } else { all.len() };
    let mut short: Vec<String> = all.iter().take(most).map(|one| (*one).to_owned()).collect();
    if most < all.len() {
        short.push(format!("{} autres sortes de détails", count(all.len() - most)));
    }
    short
}
