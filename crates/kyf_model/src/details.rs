//! Ce que l'on note d'un équipement, d'une interface, d'un câble ou d'un VLAN, et qui ne change rien au dessin.
//!
//! La plupart des schémas n'en ont pas : chaque objet tient les siens derrière un pointeur partagé, `None` s'il n'y a rien à dire. Un
//! document en est donc copié sans recopier leurs textes.

use crate::{MAX_SHORT_TEXT, ObjectId, Status, is_within};
use std::sync::Arc;

/// Caractères d'un texte court, au plus : un modèle, une salle, la description d'une interface ou d'un VLAN.
pub const MAX_DETAIL: usize = 300;
/// Caractères d'un texte long, au plus : la description d'un équipement, ses notes, celles d'un câble, la description du schéma.
pub const MAX_LONG_DETAIL: usize = 4_000;
/// Étiquettes d'un équipement, au plus.
pub const MAX_TAGS: usize = 20;
/// Caractères d'une étiquette, au plus.
pub const MAX_TAG: usize = 40;
/// Membres d'une pile, au plus.
pub const MAX_STACK: usize = 16;
/// Champs nommés par l'utilisateur, au plus.
pub const MAX_PROPERTIES: usize = 100;
/// Caractères du nom d'un de ces champs, au plus.
pub const MAX_PROPERTY_NAME: usize = 80;
/// Adresses MAC d'une interface, au plus ; autant d'autres adresses.
pub const MAX_PORT_ADDRESSES: usize = 16;
/// Sous-réseaux d'un VLAN, au plus.
pub const MAX_SUBNETS: usize = 16;
/// Caractères de l'usage d'un VLAN, au plus.
pub const MAX_USAGE: usize = 40;
/// Longueur d'un câble, au plus, en mètres.
pub const MAX_LENGTH: f64 = 10_000_000.0;
/// Points de la revue que l'on ne veut plus voir, au plus.
pub const MAX_IGNORED: usize = 200;
/// Objets dont parle un de ces points, au plus.
pub const MAX_CITED: usize = 64;
/// Caractères du nom d'une règle de la revue, au plus.
pub const MAX_RULE: usize = 64;

/// Les usages d'un VLAN que nous connaissons. Un autre mot est permis, et se montre tel quel.
pub const USAGES: [&str; 10] = [
    "servers",
    "users",
    "voice",
    "wifi",
    "guests",
    "management",
    "storage",
    "dmz",
    "security",
    "interconnect",
];

/// Un texte : le nom de son champ, ses caractères au plus, et ce qu'il dit.
pub type Detail<'a> = (&'static str, usize, &'a String);
/// Le même, à changer.
pub type DetailMut<'a> = (&'static str, usize, &'a mut String);

/// Les textes d'une structure. Un champ ajouté et oublié ici ne compile plus : il échapperait à sa borne, au fichier et au masque.
macro_rules! texts {
    ($type:ident: $count:literal { $($field:ident = $key:literal, $most:expr;)* } $($rest:ident)*) => {
        impl $type {
            /// Ses textes. Le nom de chacun est celui de son champ dans un fichier ; vide, il ne s'y écrit pas.
            pub fn texts(&self) -> [Detail<'_>; $count] {
                let Self { $($field,)* $($rest: _,)* } = self;
                [$(($key, $most, $field),)*]
            }

            /// Les mêmes, à changer.
            pub fn texts_mut(&mut self) -> [DetailMut<'_>; $count] {
                let Self { $($field,)* $($rest: _,)* } = self;
                [$(($key, $most, $field),)*]
            }
        }
    };
}

/// Ces détails, s'ils disent quelque chose. Un document refuse ceux qui ne disent rien.
pub fn noted<T: Default + PartialEq>(details: T) -> Option<Arc<T>> {
    (details != T::default()).then(|| Arc::new(details))
}

/// L'importance d'un équipement.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Criticality {
    /// Ordinaire.
    Normal,
    /// Son arrêt gêne.
    Important,
    /// Son arrêt bloque.
    Critical,
}

/// Ce que l'on note d'un équipement.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DeviceDetails {
    /// Son nom sur le réseau.
    pub hostname: String,
    /// Ce qu'il fait.
    pub role: String,
    /// Son état.
    pub status: Status,
    /// Son importance, si elle est dite.
    pub criticality: Option<Criticality>,
    /// Son constructeur.
    pub vendor: String,
    /// Son modèle.
    pub model: String,
    /// Son numéro de série.
    pub serial: String,
    /// Son numéro d'inventaire.
    pub asset_tag: String,
    /// Son site.
    pub site: String,
    /// Sa salle.
    pub room: String,
    /// Sa baie.
    pub rack: String,
    /// Sa place dans la baie.
    pub rack_unit: String,
    /// Son système et sa version.
    pub system: String,
    /// Qui le suit.
    pub contact: String,
    /// Où lire ce qui le concerne.
    pub documentation: String,
    /// La fin de sa garantie.
    pub warranty: String,
    /// Sa passerelle.
    pub gateway: String,
    /// Ses serveurs DNS.
    pub dns: String,
    /// Sa table de routage.
    pub vrf: String,
    /// Ce qu'il est, [`MAX_LONG_DETAIL`] caractères au plus.
    pub description: String,
    /// Des notes, [`MAX_LONG_DETAIL`] caractères au plus.
    pub notes: String,
    /// Ses étiquettes, [`MAX_TAGS`] au plus, de [`MAX_TAG`] caractères.
    pub tags: Vec<String>,
    /// Les membres de sa pile, [`MAX_STACK`] au plus.
    pub members: Vec<Member>,
    /// D'autres champs, nommés par l'utilisateur, [`MAX_PROPERTIES`] au plus.
    pub properties: Vec<Property>,
}

texts!(DeviceDetails: 19 {
    hostname = "hostname", MAX_DETAIL;
    role = "role", MAX_DETAIL;
    vendor = "vendor", MAX_DETAIL;
    model = "model", MAX_DETAIL;
    serial = "serial", MAX_DETAIL;
    asset_tag = "assetTag", MAX_DETAIL;
    site = "site", MAX_DETAIL;
    room = "room", MAX_DETAIL;
    rack = "rack", MAX_DETAIL;
    rack_unit = "rackUnit", MAX_DETAIL;
    system = "system", MAX_DETAIL;
    contact = "contact", MAX_DETAIL;
    documentation = "documentation", MAX_DETAIL;
    warranty = "warranty", MAX_DETAIL;
    gateway = "gateway", MAX_DETAIL;
    dns = "dns", MAX_DETAIL;
    vrf = "vrf", MAX_DETAIL;
    description = "description", MAX_LONG_DETAIL;
    notes = "notes", MAX_LONG_DETAIL;
} status criticality tags members properties);

/// Un membre d'une pile.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Member {
    /// Son nom.
    pub name: String,
    /// Son modèle.
    pub model: String,
    /// Son numéro de série.
    pub serial: String,
}

texts!(Member: 3 {
    name = "name", MAX_DETAIL;
    model = "model", MAX_DETAIL;
    serial = "serial", MAX_DETAIL;
});

/// Un champ nommé par l'utilisateur.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Property {
    /// Son nom, de 1 à [`MAX_PROPERTY_NAME`] caractères. Deux champs peuvent porter le même.
    pub name: String,
    /// Sa valeur.
    pub value: String,
}

texts!(Property: 2 {
    name = "name", MAX_PROPERTY_NAME;
    value = "value", MAX_DETAIL;
});

/// Ce que l'on note d'une interface.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PortDetails {
    /// Ce qu'elle est.
    pub description: String,
    /// L'alimentation par le câble, en texte libre : « PoE+, 30 W ».
    pub poe: String,
    /// Ses adresses MAC, [`MAX_PORT_ADDRESSES`] au plus.
    pub macs: Vec<String>,
    /// D'autres adresses que la première, [`MAX_PORT_ADDRESSES`] au plus.
    pub more_addresses: Vec<String>,
    /// L'interface du même équipement dont elle est une part. Elle peut manquer.
    pub parent: Option<ObjectId>,
}

texts!(PortDetails: 2 {
    description = "description", MAX_DETAIL;
    poe = "poe", MAX_SHORT_TEXT;
} macs more_addresses parent);

/// Ce que l'on note d'un câble.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LinkDetails {
    /// Son nom.
    pub name: String,
    /// Sa catégorie : « Cat 6A ».
    pub category: String,
    /// Sa technologie : « 10GBASE-LR ».
    pub technology: String,
    /// Son support, en texte libre.
    pub medium: String,
    /// Ce qu'il est.
    pub description: String,
    /// Des notes, [`MAX_LONG_DETAIL`] caractères au plus.
    pub notes: String,
    /// Son état.
    pub status: Status,
    /// Sa longueur en mètres, de 0 à [`MAX_LENGTH`].
    pub length: Option<f64>,
}

texts!(LinkDetails: 6 {
    name = "name", MAX_DETAIL;
    category = "category", MAX_DETAIL;
    technology = "technology", MAX_DETAIL;
    medium = "medium", MAX_DETAIL;
    description = "description", MAX_DETAIL;
    notes = "notes", MAX_LONG_DETAIL;
} status length);

/// Ce que l'on note d'un VLAN.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VlanDetails {
    /// À quoi il sert : un mot de [`USAGES`], ou un autre.
    pub usage: String,
    /// Ce qu'il est.
    pub description: String,
    /// Ses sous-réseaux, [`MAX_SUBNETS`] au plus.
    pub subnets: Vec<String>,
}

texts!(VlanDetails: 2 {
    usage = "usage", MAX_USAGE;
    description = "description", MAX_DETAIL;
} subnets);

/// Comment un agrégat se négocie. Sans ce choix, on ne sait pas : rien ne dit qu'il est statique.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Lacp {
    /// Il propose.
    Active,
    /// Il attend que l'autre bout propose.
    Passive,
    /// Il ne négocie rien : ses ports sont réunis d'office.
    Static,
}

/// La façon de regarder un schéma.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum View {
    /// Tout.
    #[default]
    Physical,
    /// Les VLAN et les adresses.
    Logical,
    /// Les machines virtuelles et leurs hôtes.
    Virtualization,
    /// Le stockage.
    Storage,
    /// Le strict nécessaire.
    Simple,
}

/// Un point de la revue que l'on ne veut plus voir.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Ignored {
    /// La règle, de 1 à [`MAX_RULE`] caractères. Elle peut être inconnue.
    pub rule: String,
    /// Ce dont elle parle, [`MAX_CITED`] au plus.
    pub objects: Vec<Cited>,
}

/// Un objet, ou une interface d'un équipement. Il peut manquer : le point ne s'applique plus.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Cited {
    /// L'objet.
    pub object: ObjectId,
    /// Son interface.
    pub port: Option<ObjectId>,
}

/// Le premier de ces textes qui dépasse sa borne.
fn too_long<const COUNT: usize>(texts: [Detail<'_>; COUNT]) -> Option<&'static str> {
    texts
        .into_iter()
        .find_map(|(key, most, text)| (!is_within(text, most)).then_some(key))
}

/// Vrai pour une liste de `count` textes au plus, de `most` caractères.
fn is_list(list: &[String], count: usize, most: usize) -> bool {
    list.len() <= count && list.iter().all(|text| is_within(text, most))
}

/// Le premier de ces champs qui sort de ses bornes.
fn first_wrong<const COUNT: usize>(checks: [(&'static str, bool); COUNT]) -> Option<&'static str> {
    checks
        .into_iter()
        .find_map(|(key, is_right)| (!is_right).then_some(key))
}

/// Des détails qui se contrôlent.
pub(crate) trait Checked: Default + PartialEq {
    /// Le champ qui sort de ses bornes.
    fn wrong(&self) -> Option<&'static str>;

    /// Le même ; `details` s'ils ne disent rien.
    fn wrong_or_empty(&self) -> Option<&'static str> {
        self.wrong()
            .or_else(|| (*self == Self::default()).then_some("details"))
    }
}

impl Checked for DeviceDetails {
    fn wrong(&self) -> Option<&'static str> {
        let is_named = |own: &Property| !own.name.is_empty() && too_long(own.texts()).is_none();
        let members = self.members.len() <= MAX_STACK;
        let properties = self.properties.len() <= MAX_PROPERTIES;
        too_long(self.texts()).or_else(|| {
            first_wrong([
                ("tags", is_list(&self.tags, MAX_TAGS, MAX_TAG)),
                (
                    "members",
                    members && self.members.iter().all(|own| too_long(own.texts()).is_none()),
                ),
                ("properties", properties && self.properties.iter().all(is_named)),
            ])
        })
    }
}

impl Checked for PortDetails {
    fn wrong(&self) -> Option<&'static str> {
        let is_addresses = |list: &[String]| is_list(list, MAX_PORT_ADDRESSES, MAX_SHORT_TEXT);
        too_long(self.texts()).or_else(|| {
            first_wrong([
                ("macs", is_addresses(&self.macs)),
                ("moreAddresses", is_addresses(&self.more_addresses)),
                ("parent", self.parent.as_ref().is_none_or(ObjectId::is_valid)),
            ])
        })
    }
}

impl Checked for LinkDetails {
    fn wrong(&self) -> Option<&'static str> {
        // Un nombre illisible n'est dans aucune plage.
        let is_length = |length: f64| (0.0..=MAX_LENGTH).contains(&length);
        too_long(self.texts()).or_else(|| first_wrong([("lengthM", self.length.is_none_or(is_length))]))
    }
}

impl Checked for VlanDetails {
    fn wrong(&self) -> Option<&'static str> {
        let is_right = is_list(&self.subnets, MAX_SUBNETS, MAX_SHORT_TEXT);
        too_long(self.texts()).or_else(|| first_wrong([("subnets", is_right)]))
    }
}

impl Ignored {
    pub(crate) fn is_valid(&self) -> bool {
        let is_valid =
            |own: &Cited| own.object.is_valid() && own.port.as_ref().is_none_or(ObjectId::is_valid);
        !self.rule.is_empty()
            && is_within(&self.rule, MAX_RULE)
            && self.objects.len() <= MAX_CITED
            && self.objects.iter().all(is_valid)
    }
}
