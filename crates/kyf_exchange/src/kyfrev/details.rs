//! Ce que kyfRev note sur chaque objet, et qui ne change rien au dessin : l'inventaire, les adresses, les notes.
//!
//! Rien ici ne fait refuser un fichier. Une valeur illisible manque, un texte trop long est coupé, et les deux sont comptés. Une référence de
//! secret ne se lit pas : elle reste dans le fichier de kyfRev, et se compte.

use super::labels::Losses;
use super::raw::{List, Loose, RawDevice, RawLink};
use kyf_model::{
    Criticality, DeviceDetails, LinkDetails, MAX_DETAIL, MAX_LENGTH, MAX_LONG_DETAIL, MAX_NOTE,
    MAX_PORT_ADDRESSES, MAX_PROPERTIES, MAX_PROPERTY_NAME, MAX_SHORT_TEXT, MAX_STACK, MAX_SUBNETS, MAX_TAG,
    MAX_USAGE, Member, ObjectId, PortDetails, Property, Status, USAGES, VlanDetails, many_lines, noted,
    shorten,
};
use serde::de::{Deserialize, Deserializer, Error, IgnoredAny, MapAccess, SeqAccess, Visitor};
use std::fmt;
use std::sync::Arc;

/// Une valeur écrite en texte, en nombre, en « vrai », ou en liste de textes et de nombres, telle qu'elle se lit.
pub struct Words(pub Box<str>);

/// Ce que le fichier dit d'un texte ou d'une valeur simple.
pub type Said = Loose<Words>;
/// Une liste de textes, bornée.
pub type SaidList<const MAX: usize> = Loose<List<Said, MAX>>;

impl<'de> Deserialize<'de> for Words {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Reader;
        impl<'de> Visitor<'de> for Reader {
            type Value = Words;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a text or a number")
            }

            /// « PoE : oui » se dit ainsi, et « non » ne dit rien.
            fn visit_bool<E: Error>(self, value: bool) -> Result<Words, E> {
                Ok(Words(if value { "oui" } else { "" }.into()))
            }

            fn visit_i64<E: Error>(self, value: i64) -> Result<Words, E> {
                Ok(Words(value.to_string().into()))
            }

            fn visit_u64<E: Error>(self, value: u64) -> Result<Words, E> {
                Ok(Words(value.to_string().into()))
            }

            fn visit_f64<E: Error>(self, value: f64) -> Result<Words, E> {
                Ok(Words(value.to_string().into()))
            }

            fn visit_str<E: Error>(self, value: &str) -> Result<Words, E> {
                Ok(Words(value.into()))
            }

            /// Deux serveurs DNS, par exemple.
            fn visit_seq<A: SeqAccess<'de>>(self, mut list: A) -> Result<Words, A::Error> {
                let mut all = String::new();
                while let Some(one) = list.next_element::<Said>()? {
                    let Loose::Read(Words(one)) = one else {
                        return Err(A::Error::custom("a list of texts"));
                    };
                    if !one.trim().is_empty() {
                        let gap = if all.is_empty() { "" } else { ", " };
                        all.push_str(gap);
                        all.push_str(&one);
                    }
                }
                Ok(Words(all.into()))
            }
        }
        deserializer.deserialize_any(Reader)
    }
}

/// Les champs qu'un utilisateur de kyfRev a nommés lui-même, dans l'ordre du fichier.
#[derive(Default)]
pub struct Properties {
    first: Vec<(Box<str>, Said)>,
    is_longer: bool,
}

impl<'de> Deserialize<'de> for Properties {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Reader;
        impl<'de> Visitor<'de> for Reader {
            type Value = Properties;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("an object")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Properties, A::Error> {
                let mut all = Properties::default();
                while all.first.len() < MAX_PROPERTIES {
                    let Some(one) = map.next_entry()? else {
                        return Ok(all);
                    };
                    all.first.push(one);
                }
                while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {
                    all.is_longer = true;
                }
                Ok(all)
            }
        }
        deserializer.deserialize_map(Reader)
    }
}

/// Un membre d'une pile.
#[derive(serde::Deserialize)]
pub struct RawMember {
    #[serde(default)]
    numero: Said,
    #[serde(default)]
    nom: Said,
    #[serde(default)]
    modele: Said,
    #[serde(default)]
    serie: Said,
}

/// Les mots de kyfRev pour un état.
const STATUSES: [(&str, Status); 6] = [
    ("actif", Status::Active),
    ("prevu", Status::Planned),
    ("maintenance", Status::Maintenance),
    ("hors-service", Status::Down),
    ("indisponible", Status::Down),
    ("inactif", Status::Down),
];
const CRITICALITIES: [(&str, Criticality); 3] = [
    ("normale", Criticality::Normal),
    ("importante", Criticality::Important),
    ("critique", Criticality::Critical),
];
/// Les usages d'un VLAN dans kyfRev, et leur rang dans [`USAGES`]. Un autre mot se garde tel quel.
const KYFREV_USAGES: [(&str, usize); 12] = [
    ("serveurs", 0),
    ("utilisateurs", 1),
    ("postes", 1),
    ("voix", 2),
    ("telephonie", 2),
    ("wifi", 3),
    ("invites", 4),
    ("gestion", 5),
    ("administration", 5),
    ("stockage", 6),
    ("securite", 8),
    ("interconnexion", 9),
];

impl Losses {
    /// Un texte sur une seule ligne.
    pub fn said(&mut self, text: Said, most: usize) -> String {
        let text = text.take(&mut self.wrong);
        text.map_or_else(String::new, |Words(text)| self.line(&text, most))
    }

    /// Un texte long, avec ses lignes.
    pub fn long(&mut self, text: Said, most: usize) -> String {
        let Some(Words(text)) = text.take(&mut self.wrong) else {
            return String::new();
        };
        // Chaque ligne perd ses signes cachés, comme un texte court.
        let mut all = String::new();
        for line in text.trim().lines() {
            if !all.is_empty() {
                all.push('\n');
            }
            all.push_str(&shorten(line, usize::MAX).0);
        }
        if let Some((end, _)) = all.char_indices().nth(most) {
            all.truncate(end);
            self.cut += 1;
        }
        all.trim_end().to_owned()
    }

    /// Le texte d'une note : ses espaces restent, car ils alignent les colonnes d'une table de routage.
    pub fn note(&mut self, text: Said) -> String {
        let Some(Words(text)) = text.take(&mut self.wrong) else {
            return String::new();
        };
        let mut all = many_lines(&text);
        if let Some((end, _)) = all.char_indices().nth(MAX_NOTE) {
            all.truncate(end);
            self.cut += 1;
        }
        all.trim_end().to_owned()
    }

    /// Une liste de textes courts. Un texte vide n'y est pas.
    fn list<const MAX: usize>(&mut self, list: SaidList<MAX>, most: usize) -> Vec<String> {
        let list = list.take(&mut self.wrong).unwrap_or_default();
        self.short_lists += usize::from(list.total > list.items.len());
        let texts = list.items.into_iter().map(|one| self.said(one, most));
        texts.filter(|text| !text.is_empty()).collect()
    }

    pub fn status(&mut self, word: Loose<Box<str>>) -> Status {
        self.read_word(word, &STATUSES).unwrap_or_default()
    }
}

/// Ce qui est noté sur cet équipement.
pub fn of_device(raw: RawDevice, losses: &mut Losses) -> Option<Arc<DeviceDetails>> {
    let properties = raw.proprietes.take(&mut losses.wrong).unwrap_or_default();
    losses.short_lists += usize::from(properties.is_longer);
    let mut named = Vec::new();
    for (name, value) in properties.first {
        let value = losses.said(value, MAX_DETAIL);
        let name = losses.line(&name, MAX_PROPERTY_NAME);
        if name.is_empty() {
            losses.wrong |= !value.is_empty();
        } else if !value.is_empty() {
            named.push(Property { name, value });
        }
    }
    noted(DeviceDetails {
        hostname: losses.said(raw.hostname, MAX_DETAIL),
        role: losses.said(raw.role, MAX_DETAIL),
        status: losses.status(raw.statut),
        criticality: losses.read_word(raw.criticite, &CRITICALITIES),
        vendor: losses.said(raw.fabricant, MAX_DETAIL),
        model: losses.said(raw.reference, MAX_DETAIL),
        serial: losses.said(raw.serie, MAX_DETAIL),
        asset_tag: losses.said(raw.inventaire, MAX_DETAIL),
        site: losses.said(raw.site, MAX_DETAIL),
        room: losses.said(raw.salle, MAX_DETAIL),
        rack: losses.said(raw.baie, MAX_DETAIL),
        rack_unit: losses.said(raw.rack_unit, MAX_DETAIL),
        system: losses.said(raw.systeme, MAX_DETAIL),
        contact: losses.said(raw.contact, MAX_DETAIL),
        documentation: losses.said(raw.documentation, MAX_DETAIL),
        warranty: losses.said(raw.garantie, MAX_DETAIL),
        gateway: losses.said(raw.passerelle, MAX_DETAIL),
        dns: losses.said(raw.dns, MAX_DETAIL),
        vrf: losses.said(raw.vrf, MAX_DETAIL),
        description: losses.long(raw.description, MAX_LONG_DETAIL),
        notes: losses.long(raw.notes, MAX_LONG_DETAIL),
        tags: losses.list(raw.tags, MAX_TAG),
        members: members(raw.membres, losses),
        properties: named,
    })
}

/// Les membres d'une pile. kyfRev en écrit un d'office, sans rien en dire : ce n'est pas une pile.
fn members(list: Loose<List<Loose<RawMember>, MAX_STACK>>, losses: &mut Losses) -> Vec<Member> {
    let list = list.take(&mut losses.wrong).unwrap_or_default();
    losses.short_lists += usize::from(list.total > list.items.len());
    let is_stack = list.total > 1;
    let mut members = Vec::new();
    for raw in list.items {
        let Some(raw) = raw.take(&mut losses.wrong) else {
            continue;
        };
        let number = losses.said(raw.numero, MAX_SHORT_TEXT);
        let mut member = Member {
            name: losses.said(raw.nom, MAX_DETAIL),
            model: losses.said(raw.modele, MAX_DETAIL),
            serial: losses.said(raw.serie, MAX_DETAIL),
        };
        if is_stack && member.name.is_empty() && !number.is_empty() {
            member.name = format!("Membre {number}");
        }
        if is_stack || member != Member::default() {
            members.push(member);
        }
    }
    members
}

/// Ce qui est noté sur ce câble, son nom compris.
pub fn of_link(raw: RawLink, losses: &mut Losses) -> Option<Arc<LinkDetails>> {
    // Au format 1, le nom s'appelle « libelle ».
    let names = [raw.nom, raw.libelle];
    let mut names = names.map(|name| {
        let name = name.take(&mut losses.wrong).unwrap_or_default();
        losses.line(&name, MAX_DETAIL)
    });
    let name = names.iter_mut().find(|name| !name.is_empty()).map(std::mem::take);
    let length = raw.length.take(&mut losses.wrong);
    let is_length = |length: &f64| (0.0..=MAX_LENGTH).contains(length);
    losses.wrong |= length.is_some_and(|length| !is_length(&length));
    noted(LinkDetails {
        name: name.unwrap_or_default(),
        category: losses.said(raw.categorie, MAX_DETAIL),
        technology: losses.said(raw.technologie, MAX_DETAIL),
        medium: losses.said(raw.medium, MAX_DETAIL),
        description: losses.said(raw.description, MAX_DETAIL),
        notes: losses.long(raw.notes, MAX_LONG_DETAIL),
        status: losses.status(raw.statut),
        length: length.filter(is_length),
    })
}

/// Ce qui est noté sur une interface. `more` : ses adresses après la première.
pub fn of_port(
    [description, poe, parent]: [Said; 3],
    macs: SaidList<MAX_PORT_ADDRESSES>,
    mut more: Vec<String>,
    losses: &mut Losses,
) -> Option<Arc<PortDetails>> {
    losses.short_lists += usize::from(more.len() > MAX_PORT_ADDRESSES);
    more.truncate(MAX_PORT_ADDRESSES);
    let parent = parent.take(&mut losses.wrong);
    let parent = parent.filter(|Words(id)| !id.trim().is_empty());
    let id = parent.as_ref().and_then(|Words(id)| super::interface_id(id));
    losses.wrong |= parent.is_some() && id.is_none();
    noted(PortDetails {
        description: losses.said(description, MAX_DETAIL),
        poe: losses.said(poe, MAX_SHORT_TEXT),
        macs: losses.list(macs, MAX_SHORT_TEXT),
        more_addresses: more,
        parent: id,
    })
}

/// Ce qui est noté sur un VLAN.
pub fn of_vlan(
    usage: Said,
    description: Said,
    subnets: SaidList<MAX_SUBNETS>,
    losses: &mut Losses,
) -> Option<Arc<VlanDetails>> {
    let usage = losses.said(usage, MAX_USAGE);
    let known = KYFREV_USAGES.iter().find(|(word, _)| *word == usage);
    let known = known.and_then(|(_, rank)| USAGES.get(*rank));
    noted(VlanDetails {
        usage: known.map_or(usage, |word| (*word).to_owned()),
        description: losses.said(description, MAX_DETAIL),
        subnets: losses.list(subnets, MAX_SHORT_TEXT),
    })
}

/// Un identifiant qui n'est à aucun autre objet.
pub fn fresh(start: &str, taken: &std::collections::HashSet<ObjectId>, next: &mut usize) -> ObjectId {
    loop {
        *next += 1;
        let id = ObjectId::new(format!("{start}{next}"));
        if !taken.contains(&id) {
            return id;
        }
    }
}
