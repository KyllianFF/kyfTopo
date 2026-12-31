//! Écrire un schéma dans un fichier draw.io, tel qu'il se voit sur le plan.
//!
//! Le schéma n'est pas joint, et ce que le plan cache n'y est pas : un port, un VLAN ou une adresse que le schéma ne montre pas est absent
//! du fichier. Les données attachées à une forme (son type, son nom, les deux ports d'un câble) disent en clair ce qui est dessiné ;
//! draw.io les montre au survol, et la lecture s'en sert. Ce qui n'est pas écrit est dans un [`Report`].
//!
//! Le tracé est donné tout fait : c'est celui de l'écran. draw.io ne le recalcule pas.

mod cells;
mod xml;

pub(crate) use cells::{dash_pattern, legend_text};

use kyf_layout::{Layout, Texts};
use kyf_model::{Document, ModelError};
use kyf_scene::theme::Theme;
use std::borrow::Cow;

/// Ce qui remplace une valeur masquée. Toujours la même longueur : elle ne dit rien de l'original.
pub const MASK: &str = "██████";

/// Les choix d'un export. Le titre, les ports et les VLAN montrés ne se masquent pas ici : un réglage du schéma les cache.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    /// Les couleurs, fond compris.
    pub theme: Theme,
    /// Remplace le nom de chaque équipement par [`MASK`].
    pub hide_names: bool,
    /// Remplace chaque adresse par [`MASK`].
    pub hide_addresses: bool,
    /// Écrit les VLAN et leurs noms sous le plan.
    pub legend: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            theme: Theme::Light,
            hide_names: false,
            hide_addresses: false,
            legend: true,
        }
    }
}

/// Ce qu'un export ne porte pas, ou pas tel quel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Loss {
    /// Adresses que le schéma ne montre pas.
    AddressOff,
    /// Bouts de câble dont le schéma ne montre pas le port.
    PortOff,
    /// Bouts de câble dont le schéma ne montre pas les VLAN.
    VlanOff,
    /// Adresses des ports : le plan ne les montre pas.
    PortAddress,
    /// Ports sans câble : le plan ne les dessine pas.
    SparePort,
    /// Réglages d'un port écrit : rôle, genre, coupé à la main.
    PortDetail,
    /// Ports de même nom sur un même équipement : relus, ils n'en feront qu'un.
    TwinPort,
    /// Agrégats : il en reste l'ellipse et le texte.
    Aggregate,
    /// Étiquettes de câble qui n'ont pas trouvé leur place.
    WaitingLabel,
    /// Types que cette version ne connaît pas : ils ont le dessin du type générique.
    UnknownKind,
    /// Câbles d'un équipement à lui-même, sans point de passage hors de lui : ils ne se voient pas.
    LoopCable,
    /// Câbles au tracé automatique : leurs coudes sont maintenant posés.
    FixedRoute,
    /// Équipements verrouillés : ils ne le sont plus.
    Lock,
    /// Équipements dessinés par un carré de couleur : avec tant d'images, le fichier serait trop gros.
    PlainIcon,
    /// VLAN absents de la légende : un autre a le même numéro, ou elle n'est pas demandée.
    Vlan,
}

/// Ce que le fichier montre. Une valeur masquée compte aussi : c'est ce que l'on propose de masquer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Shown {
    /// Équipements, donc noms.
    pub devices: usize,
    /// Adresses d'équipement.
    pub addresses: usize,
    /// Câbles.
    pub links: usize,
    /// Bouts de câble qui disent leur port.
    pub ports: usize,
    /// Bouts de câble qui disent leurs VLAN.
    pub port_vlans: usize,
    /// VLAN de la légende.
    pub vlans: usize,
}

/// Le compte rendu d'un export.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// Ce que le fichier montre.
    pub shown: Shown,
    losses: Vec<(Loss, usize)>,
}

impl Report {
    /// Ce qui ne passe pas, et combien de fois.
    pub fn losses(&self) -> &[(Loss, usize)] {
        &self.losses
    }

    /// Combien de fois pour cette raison.
    pub fn count(&self, loss: Loss) -> usize {
        let own = self.losses.iter().find(|(own, _)| *own == loss);
        own.map_or(0, |(_, count)| *count)
    }

    fn add(&mut self, loss: Loss, count: usize) {
        if count == 0 {
            return;
        }
        match self.losses.iter_mut().find(|(own, _)| *own == loss) {
            Some((_, own)) => *own += count,
            None => self.losses.push((loss, count)),
        }
    }
}

/// Un schéma écrit.
#[derive(Clone, Debug)]
pub struct Export {
    /// Le fichier `.drawio`, en UTF-8.
    pub text: String,
    /// Ce qu'il montre, et ce qu'il ne porte pas.
    pub report: Report,
}

/// Écrit un schéma. `layout` est son tracé, celui de l'écran.
///
/// # Errors
/// Une fois masqué, le schéma sort des bornes d'un document : seulement s'il y était déjà presque.
pub fn write(document: &Document, layout: &Layout, options: &Options) -> Result<Export, ModelError> {
    let masked = masked(document, options)?;
    // Les étiquettes se placent d'après leur texte : une valeur masquée ne laisse pas deviner sa longueur.
    let drawing = layout.clone().write(&masked, &Texts::of(&masked));
    let (text, report) = cells::write(&masked, layout, &drawing, options);
    Ok(Export { text, report })
}

/// Le schéma, valeurs masquées déjà remplacées : rien de ce qui suit ne voit l'original.
fn masked<'a>(document: &'a Document, options: &Options) -> Result<Cow<'a, Document>, ModelError> {
    if !options.hide_names && !options.hide_addresses {
        return Ok(Cow::Borrowed(document));
    }
    let mut devices = document.devices().to_vec();
    for device in &mut devices {
        if options.hide_names {
            MASK.clone_into(&mut device.name);
        }
        if options.hide_addresses {
            device.address = device.shown_address().map(|_| MASK.to_owned());
            for port in &mut device.interfaces {
                port.address = port.address.take().map(|_| MASK.to_owned());
            }
        }
    }
    let masked = Document::new(document.title(), devices, document.links().to_vec())?
        .with_aggregates(document.aggregates().to_vec())?
        .with_vlans(document.vlans().to_vec())?
        .with_cabling(document.cabling())
        .with_labels(document.labels());
    Ok(Cow::Owned(masked))
}

#[cfg(test)]
mod tests;
