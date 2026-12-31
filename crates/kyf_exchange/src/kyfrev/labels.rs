//! Ce que les étiquettes d'un schéma demandent : interfaces, débits, VLAN, adresses et choix d'affichage.
//!
//! Rien ici ne fait refuser un fichier. Une valeur illisible manque, et elle est comptée. Une interface est réduite dès
//! sa lecture à ce que le document en garde : un fichier peut en porter des millions.

use super::raw::{List, Loose, RawPose};
use super::{interface_id, round};
use kyf_model::{
    Color, Document, Interface, LabelSettings, MAX_INTERFACES, MAX_SHORT_TEXT, MAX_VLANS, ObjectId, PortKind,
    PortMode, PortNature, PortRole, PortVlans, Speed, Vlan, VlanId, VlanLabels, VlanList, shorten,
};
use serde::de::{Deserialize, Deserializer, IgnoredAny, SeqAccess, Visitor};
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

    /// Les VLAN d'une interface ou d'un agrégat.
    pub fn port_vlans(&mut self, vlans: Loose<RawVlans>) -> Option<PortVlans> {
        let raw = vlans.take(&mut self.wrong)?;
        // Comme dans kyfRev, un mode inconnu est un accès.
        let mode = match raw.mode.take(&mut self.wrong).as_deref() {
            Some("trunk") => PortMode::Trunk,
            Some("hybride") => PortMode::Hybrid,
            _ => PortMode::Access,
        };
        let (access, native) = (self.vlan(raw.acces), self.vlan(raw.natif));
        let access_only = mode == PortMode::Access;
        let tagged = raw.tagues.take(&mut self.wrong);
        let tagged = tagged.filter(|text| !access_only && !text.trim().is_empty());
        let list = tagged.as_deref().map(VlanList::parse);
        self.wrong |= list == Some(None);
        Some(PortVlans {
            mode,
            untagged: if access_only { access } else { native.or(access) },
            tagged: list.flatten(),
        })
    }
}

#[derive(serde::Deserialize)]
pub struct RawVlans {
    #[serde(default)]
    mode: Loose<Box<str>>,
    #[serde(default)]
    acces: Loose<f64>,
    #[serde(default)]
    natif: Loose<f64>,
    #[serde(default)]
    tagues: Loose<Box<str>>,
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
}

impl RawInterface {
    /// L'interface, et ce qui n'en a pas été lu. `None` sans identifiant lisible.
    fn read(self) -> Option<(Interface, Losses)> {
        let mut losses = Losses::default();
        let id = interface_id(&self.id.take(&mut losses.wrong)?)?;
        let name = losses.short(self.nom);
        let speed = losses.speed(self.vitesse);
        let vlans = losses.port_vlans(self.vlan);
        let mut address = None;
        for one in self.adresses.take(&mut losses.wrong).unwrap_or_default().items {
            if address.is_none()
                && let Some(one) = one.take(&mut losses.wrong)
            {
                address = losses.address(one.adresse, one.prefixe);
            }
        }
        // Comme dans kyfRev, un mot inconnu vaut un mot absent.
        let kind = match self.genre.take(&mut losses.wrong).as_deref() {
            Some("fibre") => PortKind::Fiber,
            Some("radio") => PortKind::Radio,
            Some("virtuel") => PortKind::Virtual,
            Some("console") => PortKind::Console,
            Some("stockage") => PortKind::Storage,
            Some("usb") => PortKind::Usb,
            Some("autre") => PortKind::Other,
            _ => PortKind::Copper,
        };
        let nature = match self.nature.take(&mut losses.wrong).as_deref() {
            Some("sous-interface") => PortNature::SubInterface,
            Some("vlan") => PortNature::Vlan,
            Some("virtuelle") => PortNature::Virtual,
            Some("boucle") => PortNature::Loopback,
            _ => PortNature::Physical,
        };
        let role = match self.role.take(&mut losses.wrong).as_deref() {
            Some("acces") => Some(PortRole::Access),
            Some("uplink") => Some(PortRole::Uplink),
            Some("gestion") => Some(PortRole::Management),
            Some("wan") => Some(PortRole::Wan),
            Some("lan") => Some(PortRole::Lan),
            Some("stockage") => Some(PortRole::Storage),
            Some("console") => Some(PortRole::Console),
            _ => None,
        };
        let interface = Interface {
            kind,
            shared: self.shared.take(&mut losses.wrong) == Some(true),
            nature,
            role,
            disabled: self.admin.take(&mut losses.wrong).as_deref() == Some("desactive"),
            speed,
            vlans,
            address,
            ..Interface::new(id, name)
        };
        Some((interface, losses))
    }
}

/// Les interfaces d'un équipement.
#[derive(Default)]
pub struct Ports {
    /// Celles qui se lisent, chacune une fois.
    pub kept: Vec<Interface>,
    /// Combien il y en avait.
    pub total: usize,
    /// Combien ont une valeur illisible.
    pub wrong: usize,
    /// Textes coupés.
    pub cut: usize,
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
                while ports.kept.len() < MAX_INTERFACES {
                    let Some(item) = list.next_element::<Loose<RawInterface>>()? else {
                        break;
                    };
                    ports.total += 1;
                    let read = item.take(&mut false).and_then(RawInterface::read);
                    if let Some((interface, losses)) = read
                        && seen.insert(interface.id.clone())
                    {
                        ports.wrong += usize::from(losses.wrong);
                        ports.cut += losses.cut;
                        ports.kept.push(interface);
                    }
                }
                while list.next_element::<IgnoredAny>()?.is_some() {
                    ports.total += 1;
                }
                ports.kept.shrink_to_fit();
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
}

/// Les VLAN déclarés. Le second nombre compte ceux qui manquent, ou qui ne se lisent pas en entier. Un identifiant absent, ou déjà
/// pris dans `document`, est remplacé : rien ne le cite.
pub fn vlans(list: List<Loose<RawVlan>, MAX_VLANS>, document: &Document) -> (Vec<Vlan>, usize, usize) {
    let devices = document.devices().iter().map(|device| &device.id);
    let links = document.links().iter().map(|link| &link.id);
    let aggregates = document.aggregates().iter().map(|aggregate| &aggregate.id);
    let mut taken: HashSet<ObjectId> = devices.chain(links).chain(aggregates).cloned().collect();
    let mut free = (1..).map(|number: usize| ObjectId::new(format!("v_{number}")));
    let mut lost = list.total - list.items.len();
    let mut cut = 0;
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
            Some(Vlan {
                id,
                number,
                name,
                color: color.flatten(),
            })
        });
        lost += usize::from(losses.wrong || vlan.is_none());
        cut += losses.cut;
        vlans.extend(vlan);
    }
    (vlans, lost, cut)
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
    let view = view.take(wrong);
    let view = view.as_deref();
    let density = display.densite.take(wrong);
    let detailed = density.as_deref() == Some("detaille");
    let names_ports = !matches!(view, Some("logique" | "virtualisation" | "simplifiee"));
    LabelSettings {
        // « Détaillé » montre les interfaces dans toutes les vues.
        ports: display.ports.take(wrong).unwrap_or(names_ports || detailed),
        vlans: match display.vlans.take(wrong) {
            Some(false) => VlanLabels::Hidden,
            Some(true) => VlanLabels::All,
            None if view == Some("logique") => VlanLabels::All,
            None => VlanLabels::Modes,
        },
        addresses: display.adresses.take(wrong).unwrap_or(true),
        bundle_speeds: display.debit_faisceaux.take(wrong).unwrap_or(false),
        compact: density.as_deref() == Some("epure"),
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
