//! Ce que l'on note d'un équipement (planche 2N) : son statut, son importance, ce qu'il est et où il est. Rien n'y est bloqué : un
//! numéro en double ou une garantie finie se disent, et s'écrivent quand même.

use super::{also_on, quoted};
use crate::addresses::read;
use crate::texts::count;
use kyf_edit::DeviceText;
use kyf_model::{Criticality, Device, Document, ObjectId, Status, fold, one_line};
use std::collections::{HashMap, HashSet};

/// Le choix du statut.
pub const STATUS: &str = "Statut";
/// Les statuts, dans l'ordre du choix.
pub const STATUSES: [(Status, &str); 4] = [
    (Status::Active, "En service"),
    (Status::Planned, "Prévu"),
    (Status::Maintenance, "En maintenance"),
    (Status::Down, "Hors service"),
];
/// Le choix de l'importance.
pub const CRITICALITY: &str = "Criticité";
/// Les importances, dans l'ordre du choix. `None` : elle n'est pas dite.
pub const CRITICALITIES: [(Option<Criticality>, &str); 4] = [
    (None, "Non précisée"),
    (Some(Criticality::Normal), "Normale"),
    (Some(Criticality::Important), "Importante"),
    (Some(Criticality::Critical), "Critique"),
];
/// Le titre des champs qui disent où il est.
pub const PLACE: &str = "Emplacement";
/// Le titre de ceux qui disent ce qu'il est.
pub const HARDWARE: &str = "Matériel";
/// À la place d'une valeur, quand ceux que l'on règle ensemble n'ont pas la même.
pub const DIFFERENT: &str = "Différents";
/// À la place d'un champ vide, en lecture seule.
pub const EMPTY: &str = "—";
/// Sous les champs de plusieurs équipements.
pub const ONE_BY_ONE: &str = "Le nom, les adresses, les numéros et la garantie se règlent un par un.";
/// Ce qui se règle pour plusieurs équipements à la fois.
pub const TOGETHER: [DeviceText; 4] = [
    DeviceText::Vendor,
    DeviceText::Site,
    DeviceText::Room,
    DeviceText::Rack,
];

/// Les valeurs proposées sous un champ, au plus.
const MOST_PROPOSED: usize = 6;
/// Les valeurs différentes citées dans une phrase, au plus.
const MOST_CITED: usize = 3;

/// En tête du tiroir de plusieurs équipements.
pub fn for_all(devices: usize) -> String {
    format!("Ce qui s'écrit ici vaut pour les {}.", count(devices))
}

/// Le bouton qui efface une valeur pour tous ceux que l'on règle : laisser le champ vide n'efface rien.
pub fn empty_all(devices: usize) -> String {
    format!("Vider pour les {}", count(devices))
}

/// Le nom d'un statut.
pub fn status_name(status: Status) -> &'static str {
    let mut all = STATUSES.iter();
    all.find(|(own, _)| *own == status).map_or("", |(_, name)| name)
}

/// Le nom d'une importance.
pub fn criticality_name(criticality: Option<Criticality>) -> &'static str {
    let mut all = CRITICALITIES.iter();
    all.find(|(own, _)| *own == criticality)
        .map_or("", |(_, name)| name)
}

/// Le libellé d'un texte.
pub(super) fn label(text: DeviceText) -> &'static str {
    match text {
        DeviceText::Description => "Description",
        DeviceText::Vendor => "Fabricant",
        DeviceText::Model => "Modèle",
        DeviceText::Serial => "Numéro de série",
        DeviceText::AssetTag => "Numéro d'inventaire",
        DeviceText::Site => "Site",
        DeviceText::Room => "Salle",
        DeviceText::Rack => "Baie",
        DeviceText::RackUnit => "Place dans la baie",
        DeviceText::Warranty => "Fin de garantie",
        DeviceText::Gateway => "Passerelle par défaut",
        DeviceText::Dns => "Serveurs DNS",
        DeviceText::Notes => "Notes techniques",
    }
}

/// Ce qui se lit dans un champ vide. `changes` : il peut s'écrire.
pub fn hint(text: DeviceText, changes: bool) -> &'static str {
    match text {
        DeviceText::Description | DeviceText::Notes => "Aucune",
        DeviceText::Gateway if !changes => "Aucune",
        DeviceText::Dns if !changes => "Aucun",
        _ if !changes => EMPTY,
        DeviceText::Vendor => "Exemple : Cisco",
        DeviceText::RackUnit => "Exemple : U12",
        DeviceText::Warranty => "jj/mm/aaaa",
        DeviceText::Gateway => "Exemple : 10.0.99.1",
        DeviceText::Dns => "Exemple : 10.0.20.10, 10.0.20.11",
        _ => "",
    }
}

/// Ce qui se lit dans la passerelle vide de cet équipement : jamais sa propre adresse en exemple.
pub fn gateway_hint(device: &Device, changes: bool) -> &'static str {
    let usual = hint(DeviceText::Gateway, changes);
    let own = device
        .address
        .as_deref()
        .and_then(|text| read(&one_line(text)).ok());
    let is_own = own.is_some_and(|own| usual.ends_with(&format!(" {}", own.address)));
    if is_own { "Exemple : 10.0.99.254" } else { usual }
}

/// Un texte d'un équipement tel qu'il se montre. Le fichier garde le sien.
pub fn text_of(device: &Device, text: DeviceText) -> String {
    let details = device.details.as_deref();
    details.map_or_else(String::new, |details| text.clean(text.of(details)))
}

/// Son statut. Sans rien de noté, il est en service.
pub fn status_of(device: &Device) -> Status {
    device.details.as_deref().map_or(Status::Active, |own| own.status)
}

/// Son importance, si elle est dite.
pub fn criticality_of(device: &Device) -> Option<Criticality> {
    device.details.as_deref().and_then(|own| own.criticality)
}

/// Une valeur déjà écrite ailleurs dans le schéma.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Known {
    /// La valeur, telle qu'elle s'écrit dans le champ.
    pub value: String,
    /// Comment elle se montre dans la liste.
    pub name: String,
    /// « 6 fois ».
    pub times: String,
    count: usize,
}

impl Known {
    pub(super) fn new(value: String, name: String, times: String, count: usize) -> Self {
        Self {
            value,
            name,
            times,
            count,
        }
    }

    pub(super) fn count(&self) -> usize {
        self.count
    }
}

/// Vrai si ce champ propose ce qui est déjà écrit ailleurs. Un numéro n'est qu'à un équipement : il n'y a rien à reprendre.
pub fn proposes(text: DeviceText) -> bool {
    use DeviceText::{Model, Rack, Room, Site, Vendor};
    matches!(text, Vendor | Model | Site | Room | Rack)
}

/// Les valeurs de ce texte dans le schéma, la plus fréquente d'abord. `besides` : ceux que l'on règle n'y comptent pas.
pub fn known(document: &Document, text: DeviceText, besides: &[ObjectId]) -> Vec<Known> {
    let besides: HashSet<&ObjectId> = besides.iter().collect();
    // Chaque texte écrit ne se nettoie qu'une fois : des milliers d'équipements se partagent quelques valeurs.
    let mut written: HashMap<&str, usize> = HashMap::new();
    for device in document.devices().iter().filter(|own| !besides.contains(&own.id)) {
        let own = device.details.as_deref().map_or("", |details| text.of(details));
        if !own.is_empty() {
            *written.entry(own).or_default() += 1;
        }
    }
    let mut counts: HashMap<String, usize> = HashMap::new();
    for (own, count) in written {
        let value = text.clean(own);
        if !value.is_empty() {
            *counts.entry(value).or_default() += count;
        }
    }
    let known = counts.into_iter().map(|(value, count)| Known {
        times: format!("{} fois", crate::texts::count(count)),
        name: value.clone(),
        value,
        count,
    });
    let mut all: Vec<Known> = known.collect();
    all.sort_by_cached_key(|one| (std::cmp::Reverse(one.count), fold(&one.value), one.value.clone()));
    all
}

/// Ceux dont un mot commence par ce qui est tapé, tous si rien ne l'est. Aucun s'il ne reste qu'à lire ce qui est déjà écrit.
pub fn proposed<'a>(known: &'a [Known], typed: &str) -> Vec<&'a Known> {
    let typed = kyf_model::one_line(typed);
    let wanted = fold(&typed);
    let answers = |one: &&Known| {
        let value = fold(&one.value);
        value.starts_with(&wanted) || value.split([' ', '-', '/']).any(|word| word.starts_with(&wanted))
    };
    let found: Vec<&Known> = known.iter().filter(answers).take(MOST_PROPOSED).collect();
    match found.as_slice() {
        [only] if only.value == typed => Vec::new(),
        _ => found,
    }
}

/// Ce que dit la liste au lecteur d'écran : combien de valeurs, et celle qu'Entrée prendra.
pub fn proposals_said(found: usize, chosen: Option<&Known>) -> String {
    let all = match found {
        0 => return String::new(),
        1 => "1 valeur déjà écrite".to_owned(),
        found => format!("{} valeurs déjà écrites", count(found)),
    };
    match chosen {
        Some(one) => format!("{all}, {}, {}", one.value, one.times),
        None => all,
    }
}

/// Qui d'autre a ce numéro de série ou d'inventaire : le premier, et la phrase. Sans chiffre, ce n'est pas un numéro : « N/A » ou
/// « inconnu » reviennent partout.
pub fn also_numbered(
    document: &Document,
    device: &ObjectId,
    text: DeviceText,
) -> Option<(ObjectId, [String; 3])> {
    if !matches!(text, DeviceText::Serial | DeviceText::AssetTag) {
        return None;
    }
    let own = fold(&text_of(document.device(device)?, text));
    if !own.chars().any(char::is_numeric) {
        return None;
    }
    let same = |other: &&Device| other.id != *device && fold(&text_of(other, text)) == own;
    let mut others = document.devices().iter().filter(same);
    let first = others.next()?;
    Some((first.id.clone(), also_on(&first.name, others.count())))
}

/// Ce que plusieurs équipements ont en commun. `None` : ils diffèrent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Together {
    /// Leur statut.
    pub status: Option<Status>,
    /// Leur importance.
    pub criticality: Option<Option<Criticality>>,
    /// Leurs textes, dans l'ordre de [`TOGETHER`], et la phrase qui cite ceux qui diffèrent.
    pub texts: [(Option<String>, Option<String>); 4],
}

/// Ce que ces équipements ont en commun.
pub fn together(document: &Document, devices: &[ObjectId]) -> Together {
    let all: Vec<&Device> = devices.iter().filter_map(|id| document.device(id)).collect();
    Together {
        status: same(all.iter().map(|device| status_of(device))),
        criticality: same(all.iter().map(|device| criticality_of(device))),
        texts: TOGETHER.map(|text| {
            let values: Vec<String> = all.iter().map(|device| text_of(device, text)).collect();
            let common = same(values.iter().cloned());
            let note = common.is_none().then(|| differing(label(text), &values));
            (common, note)
        }),
    }
}

/// Ce texte, s'ils ont tous le même.
pub fn common(document: &Document, devices: &[ObjectId], text: DeviceText) -> Option<String> {
    let all = devices.iter().filter_map(|id| document.device(id));
    same(all.map(|device| text_of(device, text)))
}

fn same<T: PartialEq>(mut values: impl Iterator<Item = T>) -> Option<T> {
    let first = values.next()?;
    values.all(|value| value == first).then_some(first)
}

/// « Salle : Local serveurs, Local du 1er et 2 autres. », dans l'ordre du choix.
fn differing(label: &str, values: &[String]) -> String {
    let mut each: Vec<&String> = Vec::new();
    for value in values.iter().filter(|value| !value.is_empty()) {
        if !each.contains(&value) {
            each.push(value);
        }
    }
    let cited: Vec<String> = each.iter().take(MOST_CITED).map(|value| quoted(value)).collect();
    let more = match each.len().saturating_sub(MOST_CITED) {
        0 => String::new(),
        1 => " et 1 autre".to_owned(),
        more => format!(" et {} autres", count(more)),
    };
    let bare = match values.iter().filter(|value| value.is_empty()).count() {
        0 => String::new(),
        bare => format!(" ; vide pour {}", count(bare)),
    };
    format!("{label} : {}{more}{bare}.", cited.join(", "))
}

/// Un jour.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Day {
    year: u16,
    month: u8,
    day: u8,
}

/// Pourquoi un texte n'est pas un jour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NoDay {
    /// Il n'y ressemble pas.
    Unread,
    /// Il n'existe pas : le 31 février.
    Impossible,
}

impl Day {
    /// Ce jour, s'il existe.
    pub fn new(year: u16, month: u8, day: u8) -> Option<Self> {
        let is_leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
        let most = match month {
            2 if is_leap => 29,
            2 => 28,
            4 | 6 | 9 | 11 => 30,
            1..=12 => 31,
            _ => return None,
        };
        (1900..=9999).contains(&year).then_some(())?;
        (1..=most).contains(&day).then_some(Self { year, month, day })
    }

    /// « 30/09/2028 », ou « 2028-09-30 » comme l'écrivent d'autres logiciels. Une année de deux chiffres est de ce siècle.
    pub(super) fn read(text: &str) -> Result<Self, NoDay> {
        let line = kyf_model::one_line(text);
        let parts: Vec<&str> = line.split(['/', '.', '-', ' ']).collect();
        let [first, second, third] = parts.as_slice() else {
            return Err(NoDay::Unread);
        };
        let number = |part: &str, most: usize| {
            let is_number =
                (1..=most).contains(&part.len()) && part.bytes().all(|sign| sign.is_ascii_digit());
            let number = is_number.then(|| part.parse::<u16>().ok()).flatten();
            number.ok_or(NoDay::Unread)
        };
        let (year, month, day) = match (first.len(), third.len()) {
            (4, _) => (number(first, 4)?, second, third),
            (_, 4) => (number(third, 4)?, second, first),
            (_, 2) => (2000 + number(third, 2)?, second, first),
            _ => return Err(NoDay::Unread),
        };
        let small = |part: &str| number(part, 2).map(|number| u8::try_from(number).unwrap_or(0));
        Self::new(year, small(month)?, small(day)?).ok_or(NoDay::Impossible)
    }

    /// « 30/09/2028 ».
    pub(super) fn written(self) -> String {
        format!("{:02}/{:02}/{}", self.day, self.month, self.year)
    }

    /// Les jours depuis une date fixe.
    fn rank(self) -> i32 {
        // L'année commence en mars : le 29 février en est le dernier jour.
        let (month, year) = (i32::from(self.month), i32::from(self.year));
        let (month, year) = if month > 2 {
            (month - 3, year)
        } else {
            (month + 9, year - 1)
        };
        365 * year + year / 4 - year / 100 + year / 400 + (153 * month + 2) / 5 + i32::from(self.day)
    }
}

/// « Terminée depuis 3 mois. », si cette garantie est finie. Le dernier jour compte encore, et un texte qui n'est pas une date ne dit
/// rien.
pub fn ended(warranty: &str, today: Day) -> Option<String> {
    let end = Day::read(warranty).ok().filter(|end| *end < today)?;
    let months = 12 * (i32::from(today.year) - i32::from(end.year)) + i32::from(today.month)
        - i32::from(end.month)
        - i32::from(today.day < end.day);
    let since = match (today.rank() - end.rank(), months) {
        (1, _) => "hier".to_owned(),
        (days, 0) => format!("{days} jours"),
        (_, months @ 1..12) => format!("{months} mois"),
        (_, 12..24) => "1 an".to_owned(),
        (_, months) => format!("{} ans", months / 12),
    };
    Some(format!("Terminée depuis {since}."))
}

#[cfg(test)]
mod tests;
