//! Ce que montre le tiroir des propriétés, ce que vaut une saisie, et ses phrases. Aucune bibliothèque d'interface ici.
//!
//! Lire un équipement parcourt ses ports, lire un câble parcourt le schéma : la fenêtre garde le résultat tant que l'objet choisi et
//! [`crate::session::Session::version`] ne changent pas.

mod aggregate;
mod cable;
mod device;
mod typed;

pub use aggregate::port_notes;
pub use cable::{CableDetails, CableEnd, CableVlans, PortSpeed, Shared, cable};
pub use device::{DeviceDetails, PortAddress, address_doubt, device};
pub use typed::{Field, FieldError};

use crate::texts::{count, elements, named};
use kyf_edit::Refusal;
use kyf_model::{CableShape, DeviceSize, MAX_SHORT_TEXT, PortMode, shorten};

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

/// Le choix de la taille.
pub const SIZE: &str = "Taille sur le plan";
/// Le choix de la forme.
pub const SHAPE: &str = "Tracé";
/// Le choix du support.
pub const MEDIUM: &str = "Support physique";
/// L'exemple en gris d'une adresse.
pub const ADDRESS_EXAMPLE: &str = "Exemple : 10.0.99.1/24";
/// Les adresses des ports, sous l'adresse de gestion.
pub const PORT_ADDRESSES: &str = "Adresses des ports";
/// Le bouton qui en ajoute une.
pub const ADD_PORT_ADDRESS: &str = "Donner une adresse à un port…";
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

/// Ce que dit le tiroir au lecteur d'écran.
pub fn properties_of(title: &str) -> String {
    format!("Propriétés de {title}")
}

/// Le nom du bouton qui retire l'adresse d'un port.
pub fn remove_address(port: &str) -> String {
    format!("Retirer l'adresse de {}", port_named(port))
}

/// Une saisie refusée, quand on quitte son champ.
pub fn not_kept(text: &str) -> String {
    format!("« {} » n'a pas été gardé.", quoted(text))
}

/// Une saisie faite pendant que le schéma passait en lecture seule.
pub fn not_kept_read_only(text: &str) -> String {
    format!("« {} » n'a pas été gardé : lecture seule.", quoted(text))
}

/// Pourquoi un réglage est refusé. `None` : ce refus n'est pas d'ici.
pub fn refusal(refusal: &Refusal) -> Option<String> {
    Some(match refusal {
        Refusal::AddressTooLong => at_most(MAX_SHORT_TEXT),
        Refusal::AddressTaken { port: Some(port) } => {
            format!("Le port {} a déjà une adresse.", port_named(port))
        }
        Refusal::AddressTaken { port: None } => "Il y a déjà une adresse de gestion.".to_owned(),
        Refusal::EmptyPortName => "Un port doit avoir un nom.".to_owned(),
        Refusal::PortNameTooLong => format!("Un nom de port a {MAX_SHORT_TEXT} caractères au plus."),
        Refusal::NoPort { .. } => NO_PORT.to_owned(),
        _ => return None,
    })
}

fn at_most(characters: usize) -> String {
    format!("{} caractères au plus.", count(characters))
}

/// Un texte cité dans une phrase : sur une ligne, sans signe invisible, coupé.
pub(crate) fn quoted(text: &str) -> String {
    let (line, is_cut) = shorten(text, MOST_QUOTED);
    if is_cut {
        // Coupé de nouveau, et non raccourci d'un signe : un emoji en tient parfois plusieurs.
        shorten(text, MOST_QUOTED - 1).0 + "…"
    } else {
        line
    }
}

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
