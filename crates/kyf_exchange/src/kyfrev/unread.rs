//! Ce qu'un schéma de kyfRev dit et que [`super`] ne reprend pas : des zones, des notes, et une partie de ce qui est noté sur chaque objet.
//!
//! Le fichier est relu d'un bout à l'autre sans rien garder d'autre que des comptes. Une information que ce programme ne connaît pas se
//! compte aussi. Les noms des informations se disent, jamais leurs valeurs : l'une d'elles peut être un secret.

use super::{ImportError, unreadable, without_mark};
use crate::drawio::{Detailed, Reason, Report};
use serde::de::{DeserializeSeed, Deserializer, Error, IgnoredAny, MapAccess, SeqAccess, Visitor};
use std::collections::HashMap;
use std::fmt;

/// Une information d'un objet.
struct Field {
    key: &'static str,
    rule: Rule,
    /// Comment elle se dit.
    word: &'static str,
}

enum Rule {
    /// Reprise, comptée ailleurs, ou sans intérêt hors de kyfRev.
    Known,
    /// Perdue, si elle est remplie et n'est pas ce mot, que kyfRev écrit d'office.
    Unless(&'static str),
    /// Un objet, ou une liste d'objets, d'après leur table. Perdu si l'une de leurs informations l'est, ou s'il y en a plusieurs et que
    /// cela compte.
    Part(&'static [Field], bool),
    /// Ses interfaces, comptées à part.
    Ports,
    Page,
    Form,
    Name,
}

const fn known(key: &'static str) -> Field {
    Field {
        key,
        rule: Rule::Known,
        word: "",
    }
}

const fn field(key: &'static str, word: &'static str) -> Field {
    unless(key, "", word)
}

const fn unless(key: &'static str, usual: &'static str, word: &'static str) -> Field {
    Field {
        key,
        rule: Rule::Unless(usual),
        word,
    }
}

const fn part(key: &'static str, table: &'static [Field], several: bool, word: &'static str) -> Field {
    Field {
        key,
        rule: Rule::Part(table, several),
        word,
    }
}

/// Un objet dont tout ce qui est connu est repris : seule une information inconnue s'y perd.
const fn whole(key: &'static str, table: &'static [Field]) -> Field {
    part(key, table, false, "")
}

const fn special(key: &'static str, rule: Rule) -> Field {
    Field { key, rule, word: "" }
}

const POINT: &[Field] = &[known("x"), known("y")];
const END: &[Field] = &[known("equipement"), known("interface")];
const LANDING: &[Field] = &[known("axe"), known("position")];
const PLACE: &[Field] = &[known("t"), known("x"), known("y")];
const POSE: &[Field] = &[whole("place", PLACE), known("angle")];
/// La place d'un renvoi ne se compte pas : son câble, laissé, l'est déjà.
const POSES: &[Field] = &[
    whole("port-a", POSE),
    whole("port-b", POSE),
    whole("nom", POSE),
    whole("vlan", POSE),
    whole("renvoi-a", POSE),
    whole("renvoi-b", POSE),
];
const PRESENCE: &[Field] = &[known("page"), whole("position", POINT)];
const TRACE: &[Field] = &[
    known("page"),
    whole("points", POINT),
    whole("palier", LANDING),
    known("courbure"),
    whole("poses", POSES),
];
const MANAGEMENT: &[Field] = &[known("adresse"), field("interface", ""), field("vlan", "")];
const ADDRESS: &[Field] = &[known("adresse"), known("prefixe")];
const PORT_VLANS: &[Field] = &[
    known("mode"),
    known("acces"),
    known("natif"),
    known("tagues"),
    known("voix"),
    field("pvid", ""),
];
/// Les groupes de ports ne se comptent pas : les ports qu'ils ont donnés sont repris.
const MEMBER: &[Field] = &[
    known("numero"),
    known("groupes"),
    known("nom"),
    known("modele"),
    known("serie"),
];
/// Les quatre derniers montrent ou cachent des choses comptées pour elles-mêmes.
const DISPLAY: &[Field] = &[
    known("ports"),
    known("vlans"),
    known("adresses"),
    known("debitFaisceaux"),
    known("densite"),
    known("nomsCables"),
    known("annotations"),
    known("zones"),
    known("flux"),
];
const PAGE: &[Field] = &[known("id"), known("nom")];

const DEVICE: &[Field] = &[
    special("interfaces", Rule::Ports),
    known("page"),
    known("id"),
    known("type"),
    known("nom"),
    whole("position", POINT),
    known("x"),
    known("y"),
    known("taille"),
    whole("pose", POSE),
    known("verrou"),
    whole("ailleurs", PRESENCE),
    field("replie", "hôte replié"),
    known("description"),
    field("detail", "description"),
    known("nomHote"),
    known("fabricant"),
    known("reference"),
    known("serie"),
    known("inventaire"),
    known("role"),
    known("site"),
    known("salle"),
    known("baie"),
    known("positionRack"),
    known("statut"),
    known("criticite"),
    known("systeme"),
    known("contact"),
    known("tags"),
    known("notes"),
    known("documentation"),
    known("garantie"),
    // Jamais reprise : le schéma se partage.
    field("referenceSecret", "référence d'un secret"),
    part("gestion", MANAGEMENT, false, "accès de gestion"),
    known("passerelle"),
    known("dns"),
    known("vrf"),
    field("poeBudgetW", "budget PoE"),
    known("proprietes"),
    whole("membres", MEMBER),
];

const PORT: &[Field] = &[
    known("id"),
    known("nom"),
    known("vitesse"),
    known("genre"),
    known("nature"),
    known("role"),
    known("admin"),
    known("multiConnexion"),
    // De quoi refaire son nom, qui est repris.
    known("membre"),
    known("numero"),
    known("origine"),
    known("nomAuto"),
    field("module", "module"),
    known("description"),
    known("macs"),
    whole("adresses", ADDRESS),
    part("vlan", PORT_VLANS, false, "PVID"),
    unless("oper", "inconnu", "état"),
    known("parent"),
    known("poe"),
    field("connecteur", "connecteur"),
];

const LINK: &[Field] = &[
    known("id"),
    whole("a", END),
    whole("b", END),
    known("support"),
    known("debit"),
    known("couleur"),
    known("nom"),
    known("trait"),
    known("libelles"),
    known("forme"),
    known("courbure"),
    whole("points", POINT),
    whole("palier", LANDING),
    whole("poses", POSES),
    known("pageDuTrace"),
    whole("ailleurs", TRACE),
    known("de"),
    known("vers"),
    known("style"),
    known("portDe"),
    known("portVers"),
    known("libelle"),
    whole("coude", POINT),
    field("etiquette", "étiquette"),
    known("longueurM"),
    known("categorie"),
    known("technologie"),
    known("supportPerso"),
    known("description"),
    known("statut"),
    field("optique", "optiques"),
    field("mesure", "mesure"),
    known("notes"),
];

const VLAN: &[Field] = &[
    known("id"),
    known("numero"),
    known("nom"),
    known("couleur"),
    known("usage"),
    known("sousReseaux"),
    field("perimetre", "périmètre"),
    known("description"),
];

const AGGREGATE: &[Field] = &[
    known("id"),
    known("equipement"),
    known("nom"),
    known("membres"),
    field("condense", "représentation condensée"),
    known("mode"),
    known("lacp"),
    part("vlan", PORT_VLANS, false, "PVID"),
];

const RELATION: &[Field] = &[
    known("id"),
    known("genre"),
    known("de"),
    known("vers"),
    known("nom"),
    known("statut"),
    whole("points", POINT),
    known("pageDuTrace"),
    field("proprietes", "champs ajoutés"),
    field("description", "description"),
    field("notes", "notes"),
];

/// Une zone, une note, une forme. Laissée, seul son nombre se dit, et le nom d'une zone.
const DRAWN: &[Field] = &[
    special("page", Rule::Page),
    special("forme", Rule::Form),
    special("nom", Rule::Name),
    known("id"),
    known("genre"),
    known("texte"),
    whole("position", POINT),
    known("largeur"),
    known("hauteur"),
    known("angle"),
    known("couleur"),
    known("verrou"),
];

/// Le schéma lui-même. Ses listes d'objets sont lues à part.
const SCHEMA: &[Field] = &[
    known("format"),
    known("version"),
    known("id"),
    known("titre"),
    known("modeles"),
    known("ensembles"),
    known("vue"),
    whole("affichage", DISPLAY),
    known("cablesCoudes"),
    known("cablesCourbes"),
    known("cablesEnPeigne"),
    // Sa place sur l'accueil de kyfRev.
    known("epingle"),
    known("description"),
    field("etiquettes", "étiquettes"),
    field("revision", "révision"),
    field("marquage", "marquage des fiches"),
    field("revueIgnores", "points de revue ignorés"),
];

/// Une information que ce programme ne connaît pas.
const OTHER: &str = "autre information";
/// Dans un ensemble d'informations, le rang de celle-là.
const OTHER_BIT: u64 = 1 << 63;
const _: () = assert!(DEVICE.len() < 63 && PORT.len() < 63 && LINK.len() < 63);

/// Combien d'objets ont des informations perdues, et lesquelles, un bit par rang.
#[derive(Clone, Copy, Default)]
struct Tally {
    count: usize,
    lost: u64,
}

impl Tally {
    fn add(&mut self, lost: u64) {
        self.count += usize::from(lost != 0);
        self.lost |= lost;
    }

    fn join(&mut self, other: Self) {
        self.count += other.count;
        self.lost |= other.lost;
    }

    fn tell(self, detailed: Detailed, table: &[Field], report: &mut Report) {
        let fields = table.iter().enumerate();
        let words = fields.filter(|(rank, _)| self.lost & (1 << rank) != 0);
        let mut words: Vec<&str> = words.map(|(_, field)| field.word).collect();
        if self.lost & OTHER_BIT != 0 {
            words.push(OTHER);
        }
        words.dedup();
        report.add_named(Reason::Details(detailed), self.count, &words);
    }
}

/// Où se compte ce qui est lu.
pub struct Tables<'a> {
    names: &'a HashMap<String, usize>,
    ranks: &'a [usize],
    drawn: [&'a [bool]; 2],
    /// Pour chaque relation, le compte rendu où elle se dit, si elle est reprise.
    related: &'a [Option<usize>],
    relations: usize,
    /// Combien d'équipements, de zones et de notes sont déjà lus.
    devices: usize,
    areas: usize,
    notes: usize,
    reports: &'a mut [Report],
    apart: &'a mut Report,
    /// Ce que perdent les équipements, les interfaces, les zones les notes et les relations de chaque compte rendu.
    details: Vec<[Tally; 5]>,
}

impl<'a> Tables<'a> {
    /// `names` : le rang de chaque page, qui est aussi celui de son compte rendu. `ranks` : le compte rendu de chaque équipement, dans
    /// l'ordre du fichier. `drawn` : les zones, puis les notes, reprises ou non. `related` : où se dit chaque relation reprise. `apart` : ce qui n'est à
    /// aucune page.
    pub fn new(
        names: &'a HashMap<String, usize>,
        ranks: &'a [usize],
        drawn: [&'a [bool]; 2],
        related: &'a [Option<usize>],
        reports: &'a mut [Report],
        apart: &'a mut Report,
    ) -> Self {
        Self {
            names,
            ranks,
            drawn,
            related,
            relations: 0,
            devices: 0,
            areas: 0,
            notes: 0,
            details: vec![<[Tally; 5]>::default(); reports.len()],
            reports,
            apart,
        }
    }

    /// Comme dans kyfRev, ce qui n'a pas de page connue est sur la première.
    fn page(&self, thing: &Thing) -> usize {
        let page = thing.page.as_deref().and_then(|page| self.names.get(page));
        page.copied().unwrap_or(0)
    }

    fn device(&mut self, thing: &Thing) {
        let rank = self.ranks.get(self.devices).copied().unwrap_or(0);
        self.devices += 1;
        if let Some([devices, ports, ..]) = self.details.get_mut(rank) {
            devices.add(thing.lost);
            ports.join(thing.ports);
        }
    }

    fn relation(&mut self, thing: &Thing) {
        let rank = self.related.get(self.relations).copied().flatten();
        self.relations += 1;
        if let Some([.., relations]) = rank.and_then(|rank| self.details.get_mut(rank)) {
            relations.add(thing.lost);
        }
    }

    fn drawn(&mut self, thing: Thing, is_zone: bool) {
        let page = self.page(&thing);
        let (rank, taken) = if is_zone {
            (&mut self.areas, self.drawn[0])
        } else {
            (&mut self.notes, self.drawn[1])
        };
        let is_taken = taken.get(*rank) == Some(&true);
        *rank += 1;
        if is_taken {
            if let Some([.., areas, notes, _]) = self.details.get_mut(page) {
                let tally = if is_zone { areas } else { notes };
                tally.add(thing.lost);
            }
            return;
        }
        let reason = match thing.form.as_deref() {
            _ if is_zone => Reason::Zone,
            Some("rectangle" | "ellipse" | "fleche" | "boite" | "ovale" | "nuage" | "cylindre") => {
                Reason::Drawing
            }
            Some("image") => Reason::Picture,
            _ => Reason::FreeText,
        };
        if let Some(report) = self.reports.get_mut(page) {
            report.add(
                reason,
                || thing.name.map(String::from).unwrap_or_default(),
                None,
                None,
            );
        }
    }
}

/// Relit le fichier, et complète les comptes rendus.
pub fn read(bytes: &[u8], mut tables: Tables<'_>) -> Result<(), ImportError> {
    let mut json = serde_json::Deserializer::from_slice(without_mark(bytes));
    // Le fichier s'est déjà lu une fois : seule une imbrication étrange peut encore échouer.
    let read = Schema(&mut tables).deserialize(&mut json);
    read.map_err(|error| unreadable(&error))?;
    for (report, [devices, ports, areas, notes, relations]) in tables.reports.iter_mut().zip(&tables.details)
    {
        devices.tell(Detailed::Devices, DEVICE, report);
        ports.tell(Detailed::Ports, PORT, report);
        areas.tell(Detailed::Areas, DRAWN, report);
        notes.tell(Detailed::Notes, DRAWN, report);
        relations.tell(Detailed::Relations, RELATION, report);
    }
    Ok(())
}

/// Les valeurs simples dont un lecteur ne fait rien. La première est celle d'une absence.
macro_rules! ignore {
    ($none:expr, $value:expr => $($visit:ident: $kind:ty),+) => {
        fn visit_unit<E: Error>(self) -> Result<Self::Value, E> {
            Ok($none)
        }
        $(fn $visit<E: Error>(self, _: $kind) -> Result<Self::Value, E> {
            Ok($value)
        })+
    };
}

/// Le schéma entier.
struct Schema<'t, 'a>(&'t mut Tables<'a>);

impl<'de> DeserializeSeed<'de> for Schema<'_, '_> {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        deserializer.deserialize_map(self)
    }
}

impl<'de> Visitor<'de> for Schema<'_, '_> {
    type Value = ();

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("an object")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        enum List {
            Devices,
            Links,
            Vlans,
            Aggregates,
            Pages,
            Zones,
            Notes,
            Relations,
        }
        let list = |key: &str| {
            Some(match key {
                "equipements" => List::Devices,
                "liens" => List::Links,
                "vlans" => List::Vlans,
                "agregats" => List::Aggregates,
                "pages" => List::Pages,
                "groupes" | "zones" => List::Zones,
                "annotations" | "notes" => List::Notes,
                "relations" => List::Relations,
                _ => return None,
            })
        };
        let tables = self.0;
        let mut schema = Thing::default();
        while let Some((list, rank)) = map.next_key_seed(Key(|key: &str| (list(key), rank(SCHEMA, key))))? {
            let mut tally = Tally::default();
            let (table, detailed) = match list {
                Some(List::Devices) => {
                    map.next_value_seed(Things(DEVICE, |thing: Thing| tables.device(&thing)))?;
                    continue;
                }
                Some(List::Zones) => {
                    map.next_value_seed(Things(DRAWN, |thing| tables.drawn(thing, true)))?;
                    continue;
                }
                Some(List::Notes) => {
                    map.next_value_seed(Things(DRAWN, |thing| tables.drawn(thing, false)))?;
                    continue;
                }
                Some(List::Relations) => {
                    map.next_value_seed(Things(RELATION, |thing: Thing| tables.relation(&thing)))?;
                    continue;
                }
                None => {
                    schema.take(SCHEMA, rank, &mut map)?;
                    continue;
                }
                Some(List::Links) => (LINK, Detailed::Links),
                Some(List::Vlans) => (VLAN, Detailed::Vlans),
                Some(List::Aggregates) => (AGGREGATE, Detailed::Aggregates),
                Some(List::Pages) => (PAGE, Detailed::Pages),
            };
            map.next_value_seed(Things(table, |thing: Thing| tally.add(thing.lost)))?;
            tally.tell(detailed, table, tables.apart);
        }
        let mut tally = Tally::default();
        tally.add(schema.lost);
        tally.tell(Detailed::Schema, SCHEMA, tables.apart);
        Ok(())
    }
}

fn rank(table: &[Field], key: &str) -> Option<usize> {
    table.iter().position(|field| field.key == key)
}

/// Une clé, dont il ne reste que ce qu'elle veut dire.
struct Key<F>(F);

impl<'de, T, F: FnOnce(&str) -> T> DeserializeSeed<'de> for Key<F> {
    type Value = T;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<T, D::Error> {
        deserializer.deserialize_str(self)
    }
}

impl<T, F: FnOnce(&str) -> T> Visitor<'_> for Key<F> {
    type Value = T;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a key")
    }

    fn visit_str<E: Error>(self, key: &str) -> Result<T, E> {
        Ok((self.0)(key))
    }
}

/// Une liste d'objets, donnés l'un après l'autre.
struct Things<F>(&'static [Field], F);

impl<'de, F: FnMut(Thing)> DeserializeSeed<'de> for Things<F> {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        deserializer.deserialize_any(self)
    }
}

impl<'de, F: FnMut(Thing)> Visitor<'de> for Things<F> {
    type Value = ();

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a list")
    }

    ignore!((), () => visit_bool: bool, visit_i64: i64, visit_u64: u64, visit_f64: f64, visit_str: &str);

    fn visit_seq<A: SeqAccess<'de>>(mut self, mut list: A) -> Result<(), A::Error> {
        while let Some(thing) = list.next_element_seed(One(self.0))? {
            (self.1)(thing);
        }
        Ok(())
    }

    fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<(), A::Error> {
        skip(map)
    }
}

fn skip<'de, A: MapAccess<'de>>(mut map: A) -> Result<(), A::Error> {
    while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
    Ok(())
}

/// Ce qui est retenu d'un objet.
#[derive(Default)]
struct Thing {
    page: Option<Box<str>>,
    form: Option<Box<str>>,
    name: Option<Box<str>>,
    lost: u64,
    ports: Tally,
}

impl Thing {
    /// Lit la valeur de la clé qui vient d'être lue, à ce rang de la table.
    fn take<'de, A: MapAccess<'de>>(
        &mut self,
        table: &'static [Field],
        rank: Option<usize>,
        map: &mut A,
    ) -> Result<(), A::Error> {
        let Some((rank, field)) = rank.and_then(|rank| Some((rank, table.get(rank)?))) else {
            if map.next_value_seed(Filled(""))? {
                self.lost |= OTHER_BIT;
            }
            return Ok(());
        };
        let is_lost = match field.rule {
            Rule::Known => {
                map.next_value::<IgnoredAny>()?;
                false
            }
            Rule::Unless(usual) => map.next_value_seed(Filled(usual))?,
            Rule::Part(table, several) => {
                let lost = map.next_value_seed(Part(table, several))?;
                self.lost |= lost & OTHER_BIT;
                lost & !OTHER_BIT != 0
            }
            Rule::Ports => {
                let ports = &mut self.ports;
                map.next_value_seed(Things(PORT, |port: Thing| ports.add(port.lost)))?;
                false
            }
            Rule::Page | Rule::Form | Rule::Name => {
                let text = map.next_value_seed(Text)?;
                match field.rule {
                    Rule::Page => self.page = text,
                    Rule::Form => self.form = text,
                    _ => self.name = text,
                }
                false
            }
        };
        self.lost |= u64::from(is_lost) << rank;
        Ok(())
    }
}

/// Un objet, d'après sa table. Ce qui n'en est pas un ne perd rien ici : [`super`] le compte ou le refuse.
struct One(&'static [Field]);

impl<'de> DeserializeSeed<'de> for One {
    type Value = Thing;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Thing, D::Error> {
        deserializer.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for One {
    type Value = Thing;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("an object")
    }

    ignore!(Thing::default(), Thing::default() => visit_bool: bool, visit_i64: i64, visit_u64: u64, visit_f64: f64, visit_str: &str);

    fn visit_seq<A: SeqAccess<'de>>(self, mut list: A) -> Result<Thing, A::Error> {
        while list.next_element::<IgnoredAny>()?.is_some() {}
        Ok(Thing::default())
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Thing, A::Error> {
        let mut thing = Thing::default();
        while let Some(rank) = map.next_key_seed(Key(|key: &str| rank(self.0, key)))? {
            thing.take(self.0, rank, &mut map)?;
        }
        Ok(thing)
    }
}

/// Vrai si une valeur dit quelque chose d'autre que ce mot : ni vide, ni faux, ni une liste ou un objet qui n'ont que cela.
#[derive(Clone, Copy)]
struct Filled(&'static str);

impl<'de> DeserializeSeed<'de> for Filled {
    type Value = bool;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<bool, D::Error> {
        deserializer.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Filled {
    type Value = bool;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a value")
    }

    ignore!(false, true => visit_i64: i64, visit_u64: u64, visit_f64: f64);

    fn visit_bool<E: Error>(self, value: bool) -> Result<bool, E> {
        Ok(value)
    }

    fn visit_str<E: Error>(self, value: &str) -> Result<bool, E> {
        let value = value.trim();
        Ok(!value.is_empty() && value != self.0)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut list: A) -> Result<bool, A::Error> {
        let mut is_filled = false;
        while let Some(one) = list.next_element_seed(self)? {
            is_filled |= one;
        }
        Ok(is_filled)
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<bool, A::Error> {
        let mut is_filled = false;
        while map.next_key::<IgnoredAny>()?.is_some() {
            is_filled |= map.next_value_seed(self)?;
        }
        Ok(is_filled)
    }
}

/// Ce que perd un objet, ou une liste d'objets, d'après leur table. Le premier bit est aussi mis si la liste a plusieurs objets et que cela
/// compte.
struct Part(&'static [Field], bool);

impl<'de> DeserializeSeed<'de> for Part {
    type Value = u64;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<u64, D::Error> {
        deserializer.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Part {
    type Value = u64;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("an object or a list")
    }

    ignore!(0, 0 => visit_bool: bool, visit_i64: i64, visit_u64: u64, visit_f64: f64, visit_str: &str);

    fn visit_seq<A: SeqAccess<'de>>(self, mut list: A) -> Result<u64, A::Error> {
        let (mut lost, mut count) = (0, 0_usize);
        while let Some(one) = list.next_element_seed(Part(self.0, false))? {
            lost |= one;
            count += 1;
        }
        Ok(lost | u64::from(self.1 && count > 1))
    }

    fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<u64, A::Error> {
        One(self.0).visit_map(map).map(|thing| thing.lost)
    }
}

/// Un texte court, ou rien.
struct Text;

/// Octets d'un texte retenu, au plus : le compte rendu en montre moins, et l'identifiant d'une page n'est jamais si long.
const MAX_TEXT: usize = 1024;

impl<'de> DeserializeSeed<'de> for Text {
    type Value = Option<Box<str>>;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        deserializer.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Text {
    type Value = Option<Box<str>>;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a text")
    }

    ignore!(None, None => visit_bool: bool, visit_i64: i64, visit_u64: u64, visit_f64: f64);

    fn visit_str<E: Error>(self, value: &str) -> Result<Self::Value, E> {
        let end = value.floor_char_boundary(MAX_TEXT);
        Ok(Some(value[..end].into()))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut list: A) -> Result<Self::Value, A::Error> {
        while list.next_element::<IgnoredAny>()?.is_some() {}
        Ok(None)
    }

    fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
        skip(map).map(|()| None)
    }
}
