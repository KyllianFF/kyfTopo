//! Les interfaces d'un équipement, leur débit et leurs VLAN.

use crate::{ObjectId, PortDetails, VlanDetails};
use std::fmt;
use std::num::{NonZeroU16, NonZeroU32};
use std::sync::Arc;

/// Interfaces d'un équipement, au plus : seize membres de 256 ports.
pub const MAX_INTERFACES: usize = 4_096;
/// Interfaces d'un document, au plus.
pub const MAX_ALL_INTERFACES: usize = 500_000;
/// VLAN d'un document, au plus : autant que de numéros.
pub const MAX_VLANS: usize = VlanId::MAX as usize;
/// Morceaux d'une liste de VLAN, au plus.
pub const MAX_VLAN_RANGES: usize = 500;
/// Caractères du nom d'une interface, d'un agrégat ou d'un VLAN, et d'une adresse, au plus.
pub const MAX_SHORT_TEXT: usize = 80;

/// Un débit, en Mbit/s.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Speed(NonZeroU32);

impl Speed {
    /// Le plus grand, en Mbit/s.
    pub const MAX: u32 = 10_000_000;

    /// Un débit de 1 à [`Speed::MAX`] Mbit/s ; `None` en dehors.
    pub fn from_mbits(mbits: u32) -> Option<Self> {
        NonZeroU32::new(mbits).filter(|_| mbits <= Self::MAX).map(Self)
    }

    /// En Mbit/s.
    pub fn mbits(self) -> u32 {
        self.0.get()
    }
}

/// Le numéro d'un VLAN.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct VlanId(NonZeroU16);

impl VlanId {
    /// Le plus petit.
    pub const MIN: Self = Self(NonZeroU16::MIN);
    /// Le plus grand numéro.
    pub const MAX: u16 = 4_094;

    /// Un numéro de 1 à [`VlanId::MAX`] ; `None` en dehors.
    pub fn new(number: u16) -> Option<Self> {
        NonZeroU16::new(number).filter(|_| number <= Self::MAX).map(Self)
    }

    /// Le numéro.
    pub fn number(self) -> u16 {
        self.0.get()
    }
}

impl fmt::Display for VlanId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// Une liste de VLAN, comme on l'écrit : `10,20,30-40`. Elle garde l'ordre choisi, et n'est jamais vide.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct VlanList(Box<[(VlanId, VlanId)]>);

impl VlanList {
    /// Lit une liste : des numéros ou des plages, séparés par une virgule, un point-virgule ou une espace. `None` si un
    /// seul morceau ne se lit pas, si la liste est vide, ou s'il y en a plus de [`MAX_VLAN_RANGES`].
    pub fn parse(text: &str) -> Option<Self> {
        let number = |text: &str| VlanId::new(text.parse().ok()?);
        let mut ranges = Vec::new();
        for part in text.split(|c: char| c.is_whitespace() || c == ',' || c == ';') {
            if part.is_empty() {
                continue;
            }
            let (first, last) = part.split_once('-').unwrap_or((part, part));
            let range = (number(first)?, number(last)?);
            if range.1 < range.0 || ranges.len() == MAX_VLAN_RANGES {
                return None;
            }
            ranges.push(range);
        }
        (!ranges.is_empty()).then(|| Self(ranges.into()))
    }

    /// Ce que la liste occupe, en octets.
    pub(crate) fn size(&self) -> usize {
        size_of_val(&*self.0)
    }

    /// Le premier et le dernier numéro de chaque morceau.
    pub(crate) fn ranges(&self) -> impl Iterator<Item = (u16, u16)> {
        self.0.iter().map(|(first, last)| (first.number(), last.number()))
    }
}

impl fmt::Display for VlanList {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (rank, (first, last)) in self.0.iter().enumerate() {
            let comma = if rank > 0 { "," } else { "" };
            write!(f, "{comma}{first}")?;
            if last > first {
                write!(f, "-{last}")?;
            }
        }
        Ok(())
    }
}

/// Le mode d'une interface.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PortMode {
    /// Un seul VLAN, non tagué.
    #[default]
    Access,
    /// Plusieurs VLAN tagués, et parfois un non tagué.
    Trunk,
    /// Les deux à la fois.
    Hybrid,
}

/// Les VLAN d'une interface ou d'un agrégat.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct PortVlans {
    /// Son mode.
    pub mode: PortMode,
    /// Le VLAN non tagué. C'est le VLAN natif d'un trunk.
    pub untagged: Option<VlanId>,
    /// Les VLAN tagués. Ils ne comptent pas en accès.
    pub tagged: Option<VlanList>,
    /// Le VLAN de la voix.
    pub voice: Option<VlanId>,
}

/// Le genre d'une interface : ce qui s'y branche.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PortKind {
    /// Une prise de cuivre. Un genre absent d'un fichier en est aussi, comme dans kyfRev.
    #[default]
    Copper,
    /// Un logement de fibre.
    Fiber,
    /// Wi-Fi ou cellulaire.
    Radio,
    /// Aucune prise : une carte de machine virtuelle, l'accès à un nuage.
    Virtual,
    /// Un port console.
    Console,
    /// Fibre Channel ou SAS.
    Storage,
    /// Un port USB.
    Usb,
    /// Autre chose.
    Other,
}

/// Ce qu'est une interface : une prise, ou un réglage qui n'existe pas dans le monde réel.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PortNature {
    /// Un vrai port.
    #[default]
    Physical,
    /// Une part d'un port, avec son VLAN.
    SubInterface,
    /// L'adresse d'un équipement dans un VLAN.
    Vlan,
    /// La carte d'une machine virtuelle, l'accès à un nuage.
    Virtual,
    /// Une boucle locale.
    Loopback,
}

/// À quoi sert une interface.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PortRole {
    /// Vers les postes.
    Access,
    /// Vers un autre switch.
    Uplink,
    /// La gestion de l'équipement.
    Management,
    /// Vers l'extérieur.
    Wan,
    /// Vers l'intérieur.
    Lan,
    /// Vers le stockage.
    Storage,
    /// La console.
    Console,
}

/// Une interface d'un équipement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Interface {
    /// Son identifiant, unique dans l'équipement.
    pub id: ObjectId,
    /// Son nom, [`MAX_SHORT_TEXT`] caractères au plus.
    pub name: String,
    /// Son genre.
    pub kind: PortKind,
    /// Vrai si elle accepte plusieurs câbles : Internet, un panneau de brassage.
    pub shared: bool,
    /// Sa nature.
    pub nature: PortNature,
    /// Son rôle, s'il est dit.
    pub role: Option<PortRole>,
    /// Vrai si elle a été coupée à la main.
    pub disabled: bool,
    /// Vrai si un câble qui n'est pas dans ce document l'occupe : il va vers une autre page du fichier lu.
    pub wired_elsewhere: bool,
    /// Son débit.
    pub speed: Option<Speed>,
    /// Ses VLAN, si elle en a.
    pub vlans: Option<PortVlans>,
    /// Sa première adresse, avec son préfixe : `10.0.20.11/24`.
    pub address: Option<String>,
    /// Ce que l'on en note, jamais vide : voir [`crate::noted`].
    pub details: Option<Arc<PortDetails>>,
}

impl Interface {
    /// Une interface en cuivre qui n'a que son nom.
    pub fn new(id: ObjectId, name: impl Into<String>) -> Self {
        Self {
            id,
            name: name.into(),
            kind: PortKind::Copper,
            shared: false,
            nature: PortNature::Physical,
            role: None,
            disabled: false,
            wired_elsewhere: false,
            speed: None,
            vlans: None,
            address: None,
            details: None,
        }
    }

    pub(crate) fn is_valid(&self) -> bool {
        is_short(&self.name) && self.address.as_deref().is_none_or(is_short)
    }
}

/// Une couleur choisie par l'auteur d'un schéma : rouge, vert, bleu.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Color(pub [u8; 3]);

impl Color {
    /// Lit `#rrggbb`.
    pub fn parse(text: &str) -> Option<Self> {
        let digits = text.strip_prefix('#')?;
        // `from_str_radix` accepte un signe.
        if digits.len() != 6 || !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return None;
        }
        let [_, red, green, blue] = u32::from_str_radix(digits, 16).ok()?.to_be_bytes();
        Some(Self([red, green, blue]))
    }
}

impl fmt::Display for Color {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [red, green, blue] = self.0;
        write!(f, "#{red:02x}{green:02x}{blue:02x}")
    }
}

/// Un VLAN déclaré dans le schéma.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Vlan {
    /// Identifiant unique dans le document.
    pub id: ObjectId,
    /// Son numéro. Deux VLAN peuvent avoir le même, dans deux périmètres : le premier donne sa couleur.
    pub number: VlanId,
    /// Son nom.
    pub name: String,
    /// Sa couleur, telle qu'elle a été choisie.
    pub color: Option<Color>,
    /// Ce que l'on en note, jamais vide : voir [`crate::noted`].
    pub details: Option<Arc<VlanDetails>>,
}

impl Vlan {
    /// Un VLAN sans couleur ni détail.
    pub fn new(id: ObjectId, number: VlanId, name: impl Into<String>) -> Self {
        Self {
            id,
            number,
            name: name.into(),
            color: None,
            details: None,
        }
    }
}

/// Ce que les câbles disent de leurs VLAN.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum VlanLabels {
    /// Rien.
    Hidden,
    /// Les trunks, et les câbles en accès qui ont leur VLAN.
    #[default]
    Modes,
    /// Tous les câbles dont une interface a un VLAN.
    All,
}

/// Ce qui s'écrit sur le plan.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct LabelSettings {
    /// Les interfaces, au bout des câbles.
    pub ports: bool,
    /// Les VLAN des câbles.
    pub vlans: VlanLabels,
    /// L'adresse, sous le nom d'un équipement.
    pub addresses: bool,
    /// Le débit d'un agrégat et de câbles parallèles : `4×10G`.
    pub bundle_speeds: bool,
    /// Le strict nécessaire : ni interface ni VLAN, seulement le nom des agrégats et le mot « Trunk ».
    pub compact: bool,
}

impl Default for LabelSettings {
    fn default() -> Self {
        Self {
            ports: true,
            vlans: VlanLabels::default(),
            addresses: true,
            bundle_speeds: false,
            compact: false,
        }
    }
}

/// Vrai pour un texte de [`MAX_SHORT_TEXT`] caractères au plus.
pub(crate) fn is_short(text: &str) -> bool {
    text.chars().nth(MAX_SHORT_TEXT).is_none()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_numero_ou_un_debit_hors_des_bornes_n_existe_pas() {
        assert!(VlanId::new(0).is_none() && VlanId::new(4_095).is_none());
        assert_eq!(VlanId::new(4_094).unwrap().number(), 4_094);
        assert!(Speed::from_mbits(0).is_none() && Speed::from_mbits(Speed::MAX + 1).is_none());
        assert_eq!(Speed::from_mbits(2_500).unwrap().mbits(), 2_500);
    }

    #[test]
    fn une_liste_de_vlan_se_lit_et_s_ecrit() {
        let read = |text: &str| VlanList::parse(text).map(|list| list.to_string());
        assert_eq!(read("10,20,30-40").as_deref(), Some("10,20,30-40"));
        // L'ordre est gardé, les séparateurs sont remis au propre.
        assert_eq!(read(" 99; 10  20,,7-7 ").as_deref(), Some("99,10,20,7"));
        for wrong in [
            "",
            " , ",
            "tous",
            "10,x",
            "0",
            "4095",
            "40-30",
            "10-",
            "-10",
            "1-2-3",
            "99999999999",
        ] {
            assert_eq!(read(wrong), None, "{wrong}");
        }
        let long = |count: usize| "7,".repeat(count);
        assert!(VlanList::parse(&long(MAX_VLAN_RANGES)).is_some());
        assert!(VlanList::parse(&long(MAX_VLAN_RANGES + 1)).is_none());
    }

    #[test]
    fn une_couleur_se_lit() {
        let color = Color([0x1f, 0x62, 0xb0]);
        assert_eq!(Color::parse("#1f62B0"), Some(color));
        assert_eq!(color.to_string(), "#1f62b0");
        for wrong in [
            "", "#", "1f62b0", "#1f62b", "#1f62b00", "#+f62b0", "rouge", "#é62b0",
        ] {
            assert_eq!(Color::parse(wrong), None, "{wrong}");
        }
    }
}
