//! Ce que le menu « Affichage » dit et propose : trois niveaux de texte sur le plan, et la forme des câbles. Aucune bibliothèque
//! d'interface ici.

use kyf_edit::{Command, ViewSetting};
use kyf_model::{CableShape, Document, LabelSettings, Link, VlanLabels};

/// Le nom du menu.
pub const NAME: &str = "Affichage";
/// Au-dessus des niveaux.
pub const WRITTEN: &str = "Ce qui s'écrit";
/// La ligne d'un réglage qui n'est aucun des trois niveaux.
pub const FROM_FILE: &str = "Réglé dans le fichier";
/// Sous les niveaux : cacher n'est pas masquer.
pub const PLAN_ONLY: &str = "Change le plan, pas ce que le fichier contient.";
/// Au-dessus des formes.
pub const SHAPE: &str = "Forme des câbles";
/// Sous les formes.
pub const OWN_SHAPE: &str = "Un câble réglé à part garde la sienne.";
/// Quand le schéma ne se modifie pas.
pub const LOCKED: &str = "Lecture seule\u{a0}: ces réglages ne changent pas.";
/// Les formes, dans l'ordre.
pub const SHAPES: [(CableShape, &str); 3] = [
    (CableShape::Straight, "Droits"),
    (CableShape::Angled, "À angle"),
    (CableShape::Curved, "Courbes"),
];

/// Ce qui s'écrit au plus : de loin, le plan allège encore.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    /// Les noms.
    Names,
    /// Les noms, les adresses et les VLAN.
    Addresses,
    /// Les ports et les débits aussi. C'est le réglage d'un schéma neuf.
    All,
}

impl Level {
    /// Dans l'ordre du menu.
    pub const ALL: [Self; 3] = [Self::Names, Self::Addresses, Self::All];

    /// Sa ligne.
    pub fn name(self) -> &'static str {
        match self {
            Self::Names => "Noms",
            Self::Addresses => "Adresses et VLAN",
            Self::All => "Tout",
        }
    }

    /// Ce qui se dit à droite de sa ligne.
    pub fn note(self) -> &'static str {
        match self {
            Self::All => "ports dès 150\u{a0}%",
            _ => "",
        }
    }

    /// Le niveau de ces réglages. `None` : un mélange qui vient d'un fichier.
    pub fn of(labels: LabelSettings) -> Option<Self> {
        Self::ALL.into_iter().find(|level| level.over(labels) == labels)
    }

    /// Ces réglages, à ce niveau. Le débit des faisceaux n'est pas de son ressort ; les étiquettes courtes cacheraient ce qu'il promet.
    pub fn over(self, labels: LabelSettings) -> LabelSettings {
        LabelSettings {
            ports: self == Self::All,
            vlans: match self {
                Self::Names => VlanLabels::Hidden,
                _ => VlanLabels::Modes,
            },
            addresses: self != Self::Names,
            compact: false,
            ..labels
        }
    }

    /// La commande qui met le plan de ce document à ce niveau.
    pub fn command(self, document: &Document) -> Command {
        Command::SetView(ViewSetting::Labels(self.over(document.labels())))
    }
}

/// La commande qui donne cette forme aux câbles qui n'ont pas la leur.
pub fn shape_command(shape: CableShape) -> Command {
    Command::SetView(ViewSetting::Shape(shape))
}

/// Un mélange, par ce qui le distingue de « Tout ».
pub fn mixed(labels: LabelSettings) -> String {
    let mut shown = "";
    let mut missing = Vec::new();
    if !labels.addresses {
        missing.push("les adresses");
    }
    if labels.compact {
        // Elles ne disent déjà plus ni port ni VLAN.
        shown = "Étiquettes courtes";
    } else {
        match labels.vlans {
            VlanLabels::Hidden => missing.push("les VLAN"),
            VlanLabels::Modes => {}
            VlanLabels::All => shown = "Tous les VLAN",
        }
        if !labels.ports {
            missing.push("les ports");
        }
    }
    let missing = match &*missing {
        [] => return shown.to_owned(),
        [one] => (*one).to_owned(),
        [all @ .., last] => format!("{} ni {last}", all.join(", ")),
    };
    if shown.is_empty() {
        format!("Sans {missing}")
    } else {
        format!("{shown}, sans {missing}")
    }
}

/// Combien de câbles montrent leurs ports par leur propre réglage, alors que le plan n'en montre pas.
fn apart(document: &Document) -> usize {
    let labels = document.labels();
    if labels.ports && !labels.compact {
        return 0;
    }
    let has_port = |link: &&Link| link.a.interface.is_some() || link.b.interface.is_some();
    let links = document.links().iter();
    let links = links.filter(|link| link.shows_ports == Some(true));
    links.filter(has_port).count()
}

/// Ce que les niveaux ne taisent pas, s'il y en a.
pub fn still_shown(document: &Document) -> Option<String> {
    match apart(document) {
        0 => None,
        1 => Some("1 câble montre encore ses ports.".to_owned()),
        more => Some(format!("{more} câbles montrent encore leurs ports.")),
    }
}

/// Ce que le lecteur d'écran dit quand ce qui s'écrit vient de changer.
pub fn says(labels: LabelSettings) -> String {
    match Level::of(labels) {
        Some(Level::Names) => "Le plan montre les noms.".to_owned(),
        Some(Level::Addresses) => "Le plan montre les adresses et les VLAN.".to_owned(),
        Some(Level::All) => "Le plan montre tout.".to_owned(),
        None => format!("{FROM_FILE}\u{a0}: {}.", mixed(labels)),
    }
}

/// Ce qu'il dit quand la forme des câbles vient de changer.
pub fn says_shape(shape: CableShape) -> &'static str {
    match shape {
        CableShape::Straight => "Les câbles sont droits.",
        CableShape::Angled => "Les câbles sont à angle.",
        CableShape::Curved => "Les câbles sont courbes.",
    }
}

#[cfg(test)]
mod tests;
