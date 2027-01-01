//! Ce que les étiquettes d'un schéma demandent : interfaces, débits, VLAN, adresses et choix d'affichage.
//!
//! Rien ici ne fait refuser un fichier. Une valeur illisible manque, et elle est comptée. Une interface est réduite dès
//! sa lecture à ce que le document en garde : un fichier peut en porter des millions.

use super::details::{self, Said, SaidList};
use super::raw::{List, Loose, RawPose};
use super::{Omission, Report, interface_id, round};
use crate::vlans::Numbers;
use kyf_model::{
    Color, Interface, LabelSettings, Lacp, MAX_ALL_INTERFACES, MAX_INTERFACES, MAX_PORT_ADDRESSES,
    MAX_SHORT_TEXT, MAX_SUBNETS, MAX_VLANS, ObjectId, PortKind, PortMode, PortNature, PortRole, PortVlans,
    Speed, Vlan, VlanId, VlanLabels, VlanList, shorten,
};
use serde::de::{Deserialize, Deserializer, IgnoredAny, SeqAccess, Visitor};
use std::cell::Cell;
use std::collections::HashSet;
use std::fmt;

/// Adresses d'une interface, au plus. C'est la limite de kyfRev.
const MAX_ADDRESSES: usize = 32;
/// Le plus long préfixe d'une adresse.
const MAX_PREFIX: f64 = 128.0;

/// Ce qui ne se lit pas, ou pas en entier.
#[derive(Clone, Copy, Default)]
pub struct Losses {
    /// Une valeur illisible.
    pub wrong: bool,
    /// Textes trop longs, coupés.
    pub cut: usize,
    /// Listes trop longues, dont seuls les premiers éléments sont repris.
    pub short_lists: usize,
    /// Un agrégat en LACP, noté actif faute de mieux.
    pub guessed: bool,
    /// Un agrégat « statique », qui ne veut rien dire.
    pub unsaid: bool,
}

impl Losses {
    /// Un texte sur une seule ligne, coupé à `max` caractères : voir [`kyf_model::shorten`].
    pub fn line(&mut self, text: &str, max: usize) -> String {
        let (line, is_cut) = shorten(text, max);
        self.cut += usize::from(is_cut);
        line
    }

    fn short(&mut self, text: Loose<Box<str>>) -> String {
        let text = text.take(&mut self.wrong).unwrap_or_default();
        self.line(&text, MAX_SHORT_TEXT)
    }

    /// Une adresse et son préfixe : `10.0.0.1/24`. `None` si elle est vide. Celle qui porte déjà son masque le garde seul,
    /// là où kyfRev en écrit un second.
    pub fn address(&mut self, address: Loose<Box<str>>, prefix: Loose<f64>) -> Option<String> {
        let mut text = self.short(address);
        if text.is_empty() {
            return None;
        }
        if let Some(prefix) = prefix.take(&mut self.wrong) {
            if text.contains('/') {
                return Some(text);
            }
            // Coupée, elle est déjà fausse : la longueur ne compte plus.
            if (0.0..=MAX_PREFIX).contains(&prefix)
                && prefix.fract() == 0.0
                && text.len() + 4 <= MAX_SHORT_TEXT
            {
                text.push_str(&format!("/{prefix}"));
            } else {
                self.wrong = true;
            }
        }
        Some(text)
    }

    /// Ce que veut dire un mot de kyfRev. Comme chez lui, un mot inconnu vaut un mot absent ; ici, il est compté.
    pub fn word<T: Copy>(&mut self, word: Option<&str>, known: &[(&str, T)]) -> Option<T> {
        let word = word?;
        let found = known.iter().find(|(one, _)| *one == word);
        self.wrong |= found.is_none() && !word.trim().is_empty();
        found.map(|(_, value)| *value)
    }

    /// Le même, pour une valeur lue.
    pub fn read_word<T: Copy>(&mut self, word: Loose<Box<str>>, known: &[(&str, T)]) -> Option<T> {
        let word = word.take(&mut self.wrong);
        self.word(word.as_deref(), known)
    }

    /// Un débit en Mbit/s. Hors des bornes, il manque : kyfRev l'y ramène, ce qui en inventerait un.
    pub fn speed(&mut self, value: Loose<f64>) -> Option<Speed> {
        let value = round(value.take(&mut self.wrong)?, 1.0);
        // Un nombre trop grand ou négatif devient le plus grand ou zéro, tous deux refusés.
        let speed = Speed::from_mbits(value as u32);
        self.wrong |= speed.is_none();
        speed
    }

    /// Un numéro de VLAN. Hors des bornes, il manque : l'y ramener donnerait un autre VLAN.
    fn vlan(&mut self, value: Loose<f64>) -> Option<VlanId> {
        let value = value.take(&mut self.wrong)?;
        let id = VlanId::new(value as u16).filter(|_| value.fract() == 0.0);
        self.wrong |= id.is_none();
        id
    }

    /// Comment un agrégat se négocie, si le fichier le dit. kyfRev écrit « statique » d'office : ce n'est pas un choix, et rien ne s'en
    /// déduit. « lacp » sans son sens vaut actif, comme pour un agrégat que l'on fait ici : l'essentiel, LACP, est gardé. Les deux se
    /// disent.
    pub fn negotiation(&mut self, mode: Loose<Box<str>>, lacp: Loose<Box<str>>) -> Option<Lacp> {
        let way = self.read_word(lacp, &[("actif", Lacp::Active), ("passif", Lacp::Passive)]);
        match mode.take(&mut self.wrong).as_deref() {
            Some("lacp") => {
                self.guessed = way.is_none();
                way.or(Some(Lacp::Active))
            }
            Some("statique") => {
                self.unsaid = true;
                None
            }
            Some(other) if !other.trim().is_empty() => {
                self.wrong = true;
                None
            }
            _ => way,
        }
    }

    /// Les VLAN d'une interface ou d'un agrégat.
    pub fn port_vlans(&mut self, vlans: Loose<RawVlans>) -> Option<PortVlans> {
        let raw = vlans.take(&mut self.wrong)?;
        // Comme dans kyfRev, un mode inconnu est un accès.
        let modes = [
            ("acces", PortMode::Access),
            ("trunk", PortMode::Trunk),
            ("hybride", PortMode::Hybrid),
        ];
        let mode = self.read_word(raw.mode, &modes).unwrap_or(PortMode::Access);
        let (access, native) = (self.vlan(raw.acces), self.vlan(raw.natif));
        let access_only = mode == PortMode::Access;
        let tagged = raw.tagues.take(&mut self.wrong);
        let tagged = tagged.filter(|text| !access_only && !text.trim().is_empty());
        let list = tagged.as_deref().map(VlanList::parse);
        self.wrong |= list == Some(None);
        let voice = self.vlan(raw.voix);
        Some(PortVlans {
            mode,
            untagged: if access_only { access } else { native.or(access) },
            tagged: list.flatten(),
            voice,
        })
    }
}

#[derive(Clone, serde::Deserialize)]
pub struct RawVlans {
    #[serde(default)]
    mode: Loose<Box<str>>,
    #[serde(default)]
    acces: Loose<f64>,
    #[serde(default)]
    natif: Loose<f64>,
    #[serde(default)]
    tagues: Loose<Box<str>>,
    #[serde(default)]
    voix: Loose<f64>,
    /// Le schéma ne le porte pas.
    #[serde(default)]
    pvid: Loose<f64>,
}

impl RawVlans {
    /// Tous les numéros qu'il dit, même ceux que son mode ne regarde pas.
    pub fn tell(&self, numbers: &mut Numbers) {
        for value in [self.acces, self.natif, self.voix, self.pvid] {
            if let Loose::Read(value) = value {
                numbers.number(value);
            }
        }
        if let Loose::Read(text) = &self.tagues {
            numbers.read(text);
        }
    }
}

#[derive(serde::Deserialize)]
struct RawAddress {
    #[serde(default)]
    adresse: Loose<Box<str>>,
    #[serde(default)]
    prefixe: Loose<f64>,
}

#[derive(serde::Deserialize)]
struct RawInterface {
    #[serde(default)]
    id: Loose<Box<str>>,
    #[serde(default)]
    nom: Loose<Box<str>>,
    #[serde(default)]
    vitesse: Loose<f64>,
    #[serde(default)]
    genre: Loose<Box<str>>,
    #[serde(default)]
    nature: Loose<Box<str>>,
    #[serde(default)]
    role: Loose<Box<str>>,
    #[serde(default)]
    admin: Loose<Box<str>>,
    #[serde(default, rename = "multiConnexion")]
    shared: Loose<bool>,
    #[serde(default)]
    vlan: Loose<RawVlans>,
    #[serde(default)]
    adresses: Loose<List<Loose<RawAddress>, MAX_ADDRESSES>>,
    #[serde(default)]
    description: Said,
    #[serde(default)]
    poe: Said,
    #[serde(default)]
    parent: Said,
    #[serde(default)]
    macs: SaidList<MAX_PORT_ADDRESSES>,
}

impl RawInterface {
    /// L'interface, et ce qui n'en a pas été lu. `None` sans identifiant lisible.
    fn read(self) -> Option<(Interface, Losses)> {
        let mut losses = Losses::default();
        let id = interface_id(&self.id.take(&mut losses.wrong)?)?;
        let name = losses.short(self.nom);
        let speed = losses.speed(self.vitesse);
        let vlans = losses.port_vlans(self.vlan);
        let addresses = self.adresses.take(&mut losses.wrong).unwrap_or_default();
        losses.short_lists += usize::from(addresses.total > addresses.items.len());
        let mut more = Vec::new();
        for one in addresses.items {
            if let Some(one) = one.take(&mut losses.wrong) {
                more.extend(losses.address(one.adresse, one.prefixe));
            }
        }
        let address = (!more.is_empty()).then(|| more.remove(0));
        let details = [self.description, self.poe, self.parent];
        let details = details::of_port(details, self.macs, more, &mut losses);
        let kinds = [
            ("cuivre", PortKind::Copper),
            ("fibre", PortKind::Fiber),
            ("radio", PortKind::Radio),
            ("virtuel", PortKind::Virtual),
            ("console", PortKind::Console),
            ("stockage", PortKind::Storage),
            ("usb", PortKind::Usb),
            ("autre", PortKind::Other),
        ];
        let natures = [
            ("physique", PortNature::Physical),
            ("sous-interface", PortNature::SubInterface),
            ("vlan", PortNature::Vlan),
            ("virtuelle", PortNature::Virtual),
            ("boucle", PortNature::Loopback),
        ];
        let roles = [
            ("acces", PortRole::Access),
            ("uplink", PortRole::Uplink),
            ("gestion", PortRole::Management),
            ("wan", PortRole::Wan),
            ("lan", PortRole::Lan),
            ("stockage", PortRole::Storage),
            ("console", PortRole::Console),
        ];
        let kind = losses.read_word(self.genre, &kinds).unwrap_or(PortKind::Copper);
        let nature = losses.read_word(self.nature, &natures);
        let role = losses.read_word(self.role, &roles);
        let disabled = losses.read_word(self.admin, &[("actif", false), ("desactive", true)]);
        let interface = Interface {
            kind,
            shared: self.shared.take(&mut losses.wrong) == Some(true),
            nature: nature.unwrap_or(PortNature::Physical),
            role,
            disabled: disabled == Some(true),
            speed,
            vlans,
            address,
            details,
            ..Interface::new(id, name)
        };
        Some((interface, losses))
    }
}

/// Les interfaces d'un équipement.
#[derive(Clone, Default)]
pub struct Ports {
    /// Celles qui se lisent, chacune une fois.
    pub kept: Vec<Interface>,
    /// Combien il y en avait.
    pub total: usize,
    /// Combien ont une valeur illisible.
    pub wrong: usize,
    /// Textes coupés.
    pub cut: usize,
    /// Listes coupées.
    pub short_lists: usize,
    /// Les VLAN qu'elles disent.
    pub uses: Option<Box<Numbers>>,
}

thread_local! {
    /// Combien d'interfaces le fichier en cours de lecture peut encore garder. Serde n'a pas d'endroit où le tenir, et un fichier de
    /// 32 Mo en porterait des millions avant que rien ne les compte.
    static ROOM: Cell<usize> = const { Cell::new(0) };
}

/// Rend à un fichier que l'on va lire, sur ce fil, toutes ses interfaces.
pub fn make_room() {
    ROOM.set(MAX_ALL_INTERFACES);
}

impl<'de> Deserialize<'de> for Ports {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Reader;
        impl<'de> Visitor<'de> for Reader {
            type Value = Ports;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a list")
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut list: A) -> Result<Ports, A::Error> {
                let mut ports = Ports::default();
                let mut seen = HashSet::new();
                while ports.kept.len() < MAX_INTERFACES.min(ROOM.get()) {
                    let Some(item) = list.next_element::<Loose<RawInterface>>()? else {
                        break;
                    };
                    ports.total += 1;
                    if let Loose::Read(RawInterface {
                        vlan: Loose::Read(vlans),
                        ..
                    }) = &item
                    {
                        vlans.tell(ports.uses.get_or_insert_default());
                    }
                    let read = item.take(&mut false).and_then(RawInterface::read);
                    if let Some((interface, losses)) = read
                        && seen.insert(interface.id.clone())
                    {
                        ports.wrong += usize::from(losses.wrong);
                        ports.cut += losses.cut;
                        ports.short_lists += losses.short_lists;
                        ports.kept.push(interface);
                    }
                }
                while list.next_element::<IgnoredAny>()?.is_some() {
                    ports.total += 1;
                }
                ports.kept.shrink_to_fit();
                ROOM.set(ROOM.get().saturating_sub(ports.kept.len()));
                Ok(ports)
            }
        }
        deserializer.deserialize_seq(Reader)
    }
}

#[derive(serde::Deserialize)]
pub struct RawVlan {
    #[serde(default)]
    id: Loose<Box<str>>,
    #[serde(default)]
    numero: Loose<f64>,
    #[serde(default)]
    nom: Loose<Box<str>>,
    #[serde(default)]
    couleur: Loose<Box<str>>,
    #[serde(default)]
    usage: Said,
    #[serde(default)]
    description: Said,
    #[serde(default, rename = "sousReseaux")]
    subnets: SaidList<MAX_SUBNETS>,
}

/// Les VLAN déclarés. Un identifiant absent, ou déjà dans `taken`, est remplacé : rien ne le cite.
pub fn vlans(
    list: List<Loose<RawVlan>, MAX_VLANS>,
    mut taken: HashSet<ObjectId>,
    report: &mut Report,
) -> Vec<Vlan> {
    let mut free = (1..).map(|number: usize| ObjectId::new(format!("v_{number}")));
    report.add(Omission::Vlans, list.total - list.items.len());
    let mut vlans = Vec::with_capacity(list.items.len());
    for item in list.items {
        let mut losses = Losses::default();
        let raw = item.take(&mut losses.wrong);
        let vlan = raw.and_then(|raw| {
            let color = raw.couleur.take(&mut losses.wrong);
            let color = color
                .filter(|text| !text.is_empty())
                .map(|text| Color::parse(&text));
            losses.wrong |= color == Some(None);
            let name = losses.short(raw.nom);
            let number = losses.vlan(raw.numero)?;
            let id = raw.id.take(&mut false).and_then(|id| interface_id(&id));
            let id = id.filter(|id| !taken.contains(id));
            let id = id.or_else(|| free.find(|id| !taken.contains(id)))?;
            taken.insert(id.clone());
            let details = details::of_vlan(raw.usage, raw.description, raw.subnets, &mut losses);
            Some(Vlan {
                id,
                number,
                name,
                color: color.flatten(),
                details,
            })
        });
        if vlan.is_none() {
            report.add(Omission::Vlans, 1);
        } else {
            report.add(Omission::HalfReadVlans, usize::from(losses.wrong));
        }
        report.add(Omission::ShortenedTexts, losses.cut);
        report.add(Omission::ShortenedLists, losses.short_lists);
        vlans.extend(vlan);
    }
    vlans
}

#[derive(Default, serde::Deserialize)]
pub struct RawDisplay {
    #[serde(default)]
    ports: Loose<bool>,
    #[serde(default)]
    vlans: Loose<bool>,
    #[serde(default)]
    adresses: Loose<bool>,
    #[serde(rename = "debitFaisceaux", default)]
    debit_faisceaux: Loose<bool>,
    #[serde(default)]
    densite: Loose<Box<str>>,
}

/// Ce qui s'écrit sur le plan : les choix du schéma, sinon ceux de la vue où kyfRev l'ouvre.
pub fn settings(display: Loose<RawDisplay>, view: Loose<Box<str>>, wrong: &mut bool) -> LabelSettings {
    let display = display.take(wrong).unwrap_or_default();
    #[derive(Clone, Copy, PartialEq)]
    enum View {
        /// Les ports s'écrivent.
        Ports,
        /// Tous les VLAN s'écrivent.
        Logical,
        Plain,
    }
    let mut losses = Losses::default();
    let views = [
        ("physique", View::Ports),
        ("stockage", View::Ports),
        ("logique", View::Logical),
        ("virtualisation", View::Plain),
        ("simplifiee", View::Plain),
    ];
    let view = losses.read_word(view, &views).unwrap_or(View::Ports);
    // Vrai : tout s'écrit. Faux : le moins possible.
    let densities = [
        ("detaille", Some(true)),
        ("epure", Some(false)),
        ("equilibre", None),
    ];
    let density = losses.read_word(display.densite, &densities).flatten();
    *wrong |= losses.wrong;
    let detailed = density == Some(true);
    let names_ports = view == View::Ports;
    LabelSettings {
        // « Détaillé » montre les interfaces dans toutes les vues.
        ports: display.ports.take(wrong).unwrap_or(names_ports || detailed),
        vlans: match display.vlans.take(wrong) {
            Some(false) => VlanLabels::Hidden,
            Some(true) => VlanLabels::All,
            None if view == View::Logical => VlanLabels::All,
            None => VlanLabels::Modes,
        },
        addresses: display.adresses.take(wrong).unwrap_or(true),
        bundle_speeds: display.debit_faisceaux.take(wrong).unwrap_or(false),
        compact: density == Some(false),
    }
}

/// Combien d'étiquettes d'un câble sont placées ou tournées à la main.
pub fn placed<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u8, D::Error> {
    #[derive(Default, serde::Deserialize)]
    struct Poses {
        #[serde(rename = "port-a", default)]
        port_a: Loose<RawPose>,
        #[serde(rename = "port-b", default)]
        port_b: Loose<RawPose>,
        #[serde(default)]
        nom: Loose<RawPose>,
        #[serde(default)]
        vlan: Loose<RawPose>,
    }
    let poses = Loose::<Poses>::deserialize(deserializer)?;
    let poses = poses.take(&mut false).unwrap_or_default();
    let all = [poses.port_a, poses.port_b, poses.nom, poses.vlan];
    Ok(all.into_iter().map(|pose| u8::from(pose.is_set(true))).sum())
}
