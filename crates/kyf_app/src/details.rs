//! Ce que montre le tiroir des propriétés, ce que vaut une saisie, et ses phrases. Aucune bibliothèque d'interface ici.
//!
//! Lire un équipement parcourt ses ports, lire un câble parcourt le schéma : la fenêtre garde le résultat tant que l'objet choisi et
//! [`crate::session::Session::version`] ne changent pas.

mod aggregate;
mod agreement;
mod bundle;
mod cable;
mod device;
mod front;
mod grant;
mod inventory;
mod network;
mod port_list;
mod ports;
mod socket;
mod subnets;
mod typed;
mod vlans;
mod voice;
mod wires;

pub use aggregate::port_notes;
pub use agreement::{Agreement, agreements};
pub use bundle::{
    BUNDLE_NAME, BUNDLES, BundleLine, CableLine, Cables, MEMBERS, Member, NEGOTIATION, NEGOTIATIONS,
    NEW_NEGOTIATIONS, NEWER_NEGOTIATION, NOT_NOW, UNBUNDLE, UNITE, UNITE_NOW, Union, UnionEnd, United,
    already, bundles, cables, entry_notice, members, turn_member, unbundled, unite_cables, unite_ports,
    united,
};
pub use cable::{
    CableDetails, CableEnd, CableVlans, NamedVlan, PortSpeed, Shared, WRITES_BOTH, cable, more_vlans,
};
pub use device::{DeviceDetails, MainAddress, PortAddress, address_doubt, device};
pub use front::{Column, Front, Series, Socket, front};
pub use grant::{
    GRANT, GRANT_EXAMPLE, GRANT_HOW, GRANT_MOST, GRANT_NO_VLAN, GRANT_PORTS, GRANT_VLAN, GRANT_WAYS, Grant,
    PortsError, grant, read_ports,
};
pub use inventory::{
    CRITICALITIES, CRITICALITY, DIFFERENT, Day, EMPTY, HARDWARE, Known, ONE_BY_ONE, PLACE, STATUS, STATUSES,
    TOGETHER, Together, also_numbered, common, criticality_name, criticality_of, empty_all, ended, for_all,
    gateway_hint, hint, known, proposals_said, proposed, proposes, status_name, status_of, text_of, together,
};
pub use kyf_edit::{Detail, DeviceText};
pub use network::{
    MOST_PORT_VLANS, NO_PORT_VLAN, PORT_VLANS, PortVlan, PortsVlans, gateway_doubt, mask_note, port_vlans,
};
pub use port_list::{
    ABSENT, ACCESS_EXAMPLE, ACCESS_FOR, ADD_PORT, ALL_PORTS, APPLY, COLOR, COLORS, DECLARE, DISABLE,
    DISABLED, ENABLE, FRONT, LEGEND, MODE, NO_FRONT, PortDetails, PortLine, PortList, REMOVE_PORT,
    SHOWN_PORTS, Shown, TAGGED_EXAMPLE, TOO_MANY_PORTS, TRUNK_FOR, Towards, UNCHECK, UnknownVlans, WIRED,
    WITH_VOICE, checked, checked_short, declared, drop_vlan, mode_notice, next_color, port_added,
    port_details, port_list, port_removed, shade, untagged_notice, vlan_shown,
};
pub use ports::{BarePort, bare_ports};
pub use subnets::{
    MOST_SUBNETS, SUBNETS, SubnetField, first_to_note, pasted_subnets, subnets, subnets_change,
};
pub use typed::{Field, FieldError};
pub use vlans::{
    ADD_VLAN, CARRIED, CLOSE_VLANS, EMPTY_VLANS, FEW_VLANS, FIND_VLAN, NO_VLAN_FOUND, NOWHERE, NUMBER,
    OPEN_VLANS, REMOVE_VLAN, SCHEMA_VLANS, SEE_VLAN, VLAN_NAME, VlanLine, Vlans, declare_all, new_number,
    vlan_declared, vlan_place, vlan_removed, vlans, vlans_declared,
};
pub use voice::{
    CableVoice, EMPTY_KEEPS, FOR_A_PHONE, PortEnd, SET, UNCHANGED, VOICE, VOICE_EXAMPLE, proposed_voices,
    voice_place, voices, voices_said,
};

pub use wires::{ADD_CABLE, BARE_END, CABLES, MOST_CABLES, NO_CABLE, Wire, Wires, wires};

use crate::texts::{count, elements, named};
use kyf_edit::Refusal;
use kyf_model::{CableShape, DeviceSize, MAX_SHORT_TEXT, MAX_SUBNETS, MAX_VLANS, PortMode, shorten};

/// Une valeur citée dans une phrase a tant de caractères au plus.
const MOST_QUOTED: usize = 40;

/// Les tailles, dans l'ordre du choix.
pub const SIZES: [(DeviceSize, &str); 3] = [
    (DeviceSize::Small, "Petit"),
    (DeviceSize::Normal, "Normal"),
    (DeviceSize::Large, "Grand"),
];

/// Les formes d'un câble, dans l'ordre du choix. `None` : il suit le schéma.
pub const SHAPES: [(Option<CableShape>, &str); 4] = [
    (None, "Du schéma"),
    (Some(CableShape::Straight), "Droit"),
    (Some(CableShape::Angled), "À angle"),
    (Some(CableShape::Curved), "Courbe"),
];

/// Les modes d'un port, dans l'ordre du choix. `None` : ni mode ni VLAN.
pub const MODES: [(Option<PortMode>, &str); 4] = [
    (None, "Aucun"),
    (Some(PortMode::Access), "Accès"),
    (Some(PortMode::Trunk), "Trunk"),
    (Some(PortMode::Hybrid), "Hybride"),
];

/// Le titre du tiroir d'un câble.
pub const CABLE: &str = "Câble";
/// Le bouton « ··· » de ce tiroir.
pub const CABLE_ACTIONS: &str = "Actions sur le câble";
/// À la place d'un port, à un bout qui n'en a pas.
pub const CHOOSE_PORT: &str = "Choisir…";
/// La rubrique des VLAN d'un câble.
pub const VLANS: &str = "VLAN";
/// Le choix de la taille.
pub const SIZE: &str = "Taille sur le plan";
/// Le choix de la forme.
pub const SHAPE: &str = "Tracé";
/// Le choix du support.
pub const MEDIUM: &str = "Support physique";
/// L'exemple en gris d'une adresse.
pub const ADDRESS_EXAMPLE: &str = "Exemple : 10.0.99.1/24";
/// À la place de cet exemple, en lecture seule : rien ne s'y écrira.
pub const NO_ADDRESS: &str = "Aucune";
/// Les adresses des ports, sous l'adresse de gestion.
pub const PORT_ADDRESSES: &str = "Adresses des ports";
/// Le bouton qui en ajoute une.
pub const ADD_PORT_ADDRESS: &str = "Donner une adresse à un port…";
/// À la place des adresses des ports, quand aucun n'en a.
pub const NO_PORT_ADDRESS: &str = "Aucun port n'a d'adresse.";
/// La même chose, pour un équipement sans port.
pub const NO_PORTS: &str = "Cet équipement n'a pas de port.";
/// Pourquoi le bouton qui ajoute une adresse est éteint.
pub const ALL_ADDRESSED: &str = "Tous les ports ont déjà une adresse.";
/// Le champ de la liste des ports.
pub const FILTER_PORTS: &str = "Filtrer les ports";
/// Ce qui s'y lit en gris, à côté du choix des ports à montrer.
pub const FILTER_HINT: &str = "Filtrer";
/// À la place de la description d'un port qui n'en a pas, en lecture seule.
pub const NO_NOTE: &str = "Aucune";
/// Quand rien ne répond au filtre.
pub const NO_PORT_FOUND: &str = "Aucun port ne correspond.";
/// Un champ de VLAN vide, en gris.
pub const NONE: &str = "Aucun";
/// En tête d'un schéma que l'on ne peut que lire.
pub const READ_ONLY: &str = "Lecture seule : rien ne se change ici.";
/// À la place des champs, quand plusieurs objets sont choisis.
pub const CHOOSE_ONE: &str = "Choisissez-en un seul pour le régler.";
/// À la place des VLAN d'un câble dont un bout n'a pas de port.
pub const NO_PORT: &str = "Choisissez d'abord un port à chaque bout.";

/// Le titre de plusieurs objets choisis : « 3 équipements », « 2 câbles », « 5 éléments ».
pub fn several(devices: usize, cables: usize) -> String {
    match (devices, cables) {
        (2.., 0) => format!("{} équipements", count(devices)),
        (0, 2..) => format!("{} câbles", count(cables)),
        _ => elements(devices + cables),
    }
}

/// Qui d'autre a l'adresse que l'on vient d'écrire : « Aussi sur PC-101 et 2 autres. », en trois morceaux. Celui du milieu, le nom du
/// premier, mène à lui.
pub fn also_on(first: &str, more: usize) -> [String; 3] {
    let after = match more {
        0 => ".".to_owned(),
        1 => " et 1 autre.".to_owned(),
        more => format!(" et {} autres.", count(more)),
    };
    ["Aussi sur ".to_owned(), quoted(named(first)), after]
}

/// Un autre port du même équipement a déjà cette adresse.
pub fn also_on_port(name: &str) -> String {
    format!("Aussi sur le port {}.", port_named(name))
}

/// Le nom du champ où s'écrit l'adresse d'un port, pour le lecteur d'écran.
pub fn address_of_port(name: &str) -> String {
    format!("Adresse du port {}", whole_port_name(name))
}

/// Ce que dit la liste des ports au lecteur d'écran : combien répondent, et celui qu'Entrée prendra.
pub fn ports_found(found: usize, first: Option<&BarePort>) -> String {
    match (found, first) {
        (_, None) => NO_PORT_FOUND.to_owned(),
        (1, Some(port)) => format!("1 port, {}, {}", port.name, port.state),
        (found, Some(port)) => format!("{} ports, {}, {}", count(found), port.name, port.state),
    }
}

/// Après la croix d'une rangée, pour le lecteur d'écran.
pub fn address_removed(port: &str) -> String {
    format!("Adresse du port {} retirée.", port_named(port))
}

/// Ce que dit le tiroir au lecteur d'écran.
pub fn properties_of(title: &str) -> String {
    format!("Propriétés de {title}")
}

/// Le nom du bouton qui retire l'adresse d'un port.
pub fn remove_address(port: &str) -> String {
    format!("Retirer l'adresse de {}", whole_port_name(port))
}

/// Une saisie refusée, quand on quitte son champ.
pub fn not_kept(text: &str) -> String {
    format!("« {} » n'a pas été gardé.", quoted(text))
}

/// Une saisie faite pendant que le schéma passait en lecture seule.
pub fn not_kept_read_only(text: &str) -> String {
    format!("« {} » n'a pas été gardé : lecture seule.", quoted(text))
}

/// Un réglage tapé pour plusieurs ports, et jamais validé : on est allé ailleurs, ou le schéma est passé en lecture seule.
pub fn not_applied(ports: usize, is_read_only: bool) -> String {
    let what = match ports {
        1 => "d'un port".to_owned(),
        ports => format!("de {} ports", crate::texts::count(ports)),
    };
    let why = if is_read_only { " : lecture seule" } else { "" };
    format!("Le réglage {what} n'a pas été appliqué{why}.")
}

/// Pourquoi un réglage est refusé. `None` : ce refus n'est pas d'ici.
pub fn refusal(refusal: &Refusal) -> Option<String> {
    Some(match refusal {
        Refusal::AddressTooLong => at_most(MAX_SHORT_TEXT),
        Refusal::DetailTooLong { most } => at_most(*most),
        Refusal::AddressTaken { port: Some(port) } => {
            format!("Le port {} a déjà une adresse.", port_named(port))
        }
        Refusal::AddressTaken { port: None } => "Il y a déjà une adresse de gestion.".to_owned(),
        Refusal::EmptyPortName => "Un port doit avoir un nom.".to_owned(),
        Refusal::PortNameTooLong => format!("Un nom de port a {MAX_SHORT_TEXT} caractères au plus."),
        Refusal::NoPort { .. } => NO_PORT.to_owned(),
        Refusal::PortInUse { by, .. } => port_list::stays(by),
        Refusal::VlanNameTooLong => format!("Un nom de VLAN a {MAX_SHORT_TEXT} caractères au plus."),
        Refusal::TooManySubnets => format!("{MAX_SUBNETS} sous-réseaux au plus."),
        Refusal::SubnetTooLong => format!("Un sous-réseau a {MAX_SHORT_TEXT} caractères au plus."),
        Refusal::UnknownVlan(number) => format!("Le VLAN {number} n'est plus dans la liste."),
        Refusal::TooManyVlans => format!("Un schéma déclare {} VLAN au plus.", count(MAX_VLANS)),
        Refusal::TooManyIgnored => crate::review::ignored::too_many(),
        other => return bundle::refusal(other),
    })
}

fn at_most(characters: usize) -> String {
    format!("{} caractères au plus.", count(characters))
}

/// Un texte cité dans une phrase : sur une ligne, sans signe invisible, coupé.
pub(crate) fn quoted(text: &str) -> String {
    cut(text, MOST_QUOTED)
}

/// La même chose, avec tant de caractères au plus.
fn cut(text: &str, most: usize) -> String {
    let (line, is_cut) = shorten(text, most);
    if is_cut {
        // Coupé de nouveau, et non raccourci d'un signe : un emoji en tient parfois plusieurs.
        shorten(text, most - 1).0 + "…"
    } else {
        line
    }
}

/// Le nom entier d'un port, ou ce qui en tient lieu : pour sa rangée et le lecteur d'écran.
pub fn whole_port_name(name: &str) -> String {
    let name = kyf_model::one_line(name);
    if name.is_empty() { port_named("") } else { name }
}

/// Le nom d'un port cité dans une phrase, ou ce qui en tient lieu.
fn port_named(name: &str) -> String {
    let name = quoted(name);
    if name.is_empty() {
        "sans nom".to_owned()
    } else {
        name
    }
}

/// Le nom d'un équipement tel qu'il se montre : sur une ligne, sans signe invisible. Le fichier garde le sien.
pub fn device_named(name: &str) -> String {
    named(&kyf_model::one_line(name)).to_owned()
}
