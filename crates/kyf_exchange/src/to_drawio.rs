//! Écrire un schéma dans un fichier draw.io, tel qu'il se voit sur le plan.
//!
//! Le schéma n'est pas joint, et ce que le plan cache n'y est pas : un port, un VLAN ou une adresse que le schéma ne montre pas est absent
//! du fichier. Les données attachées à une forme (son type, son nom, les deux ports d'un câble) disent en clair ce qui est dessiné ;
//! draw.io les montre au survol, et la lecture s'en sert. Ce qui n'est pas écrit est dans un [`Report`].
//!
//! Le tracé est donné tout fait : c'est celui de l'écran. draw.io ne le recalcule pas.

pub(crate) mod cells;
mod ink;
mod leaks;
pub(crate) mod pages;
mod said;
pub(crate) mod xml;

pub(crate) use cells::{legend_text, medium_word};
pub(crate) use ink::{RELATIONS_LAYER, ZONES_LAYER, dash_pattern};
pub use pages::{Look, Sheet, texts_of};

use crate::drawio::MAX_BYTES;
use kyf_layout::{Drawing, Layout, Texts};
use kyf_model::{Document, ModelError, one_line};
use kyf_scene::theme::Theme;
use std::borrow::Cow;
use std::fmt;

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
    /// Bouts de câble dont le schéma ne montre pas les VLAN, ou pas tous : une étiquette trop longue est coupée. Et VLAN d'une légende que
    /// le fichier n'a pas.
    VlanOff,
    /// Bouts de câble dont le schéma montre les VLAN, mais pas le mode.
    ModeOff,
    /// Câbles dont le schéma ne montre pas le débit.
    SpeedOff,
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
    /// Agrégats dont la négociation est dite : elle n'est pas dans le texte.
    Negotiation,
    /// Étiquettes de câble qui n'ont pas trouvé leur place.
    WaitingLabel,
    /// Câbles qu'aucune page du fichier ne dessine en entier : il n'en reste qu'un renvoi.
    Exit,
    /// Renvois vers une page qui n'est pas dans le fichier : leur texte y est, sans lien.
    DeadExit,
    /// Équipements dessinés sur plusieurs pages : relus, il y en aura un par page.
    SharedDevice,
    /// Le titre du schéma, quand chaque page porte son propre nom.
    TitleOff,
    /// Noms de pages que le format n'accepte pas tels quels : trop longs, ou pris deux fois.
    PageName,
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
    /// Étiquettes de câble posées sur la page : dans Visio, elles ne suivent pas leur câble.
    LooseLabel,
    /// Câbles en tirets : Visio a les siens, un peu différents.
    Dash,
    /// Titre coupé : une page de Visio n'a que 31 caractères pour son nom.
    Title,
    /// VLAN absents de la légende : un autre a le même numéro.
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
    /// Textes qui disent un numéro de VLAN : ces bouts de câble, sauf un « Trunk » seul, et la légende.
    pub numbers: usize,
    /// Étiquettes de câble, celles des renvois comprises, qui disent un VLAN voix. Aucune donnée ne le porte.
    pub voices: usize,
}

/// Où est un texte resté en clair malgré les masques.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Place {
    /// Le titre.
    Title,
    /// Le nom d'un équipement, quand seules les adresses sont masquées.
    DeviceName,
    /// L'adresse d'un équipement, quand seuls les noms sont masqués.
    DeviceAddress,
    /// Le nom d'un port.
    PortName,
    /// Le nom d'un agrégat.
    AggregateName,
    /// Le nom d'un VLAN, dans la légende.
    VlanName,
    /// Le nom d'une page.
    PageName,
    /// Le nom d'une zone.
    AreaName,
    /// Le texte d'une note.
    NoteText,
    /// Le nom d'une relation.
    RelationName,
    /// Ce que l'on note d'un objet ou du schéma. Un dessin n'en porte pas.
    Details,
}

/// Un texte resté en clair. Il est là pour l'écran d'export seulement : ni journal, ni erreur. `Debug` ne le montre donc pas.
#[derive(Clone, PartialEq, Eq)]
pub struct Leak {
    /// Où il est.
    pub place: Place,
    /// Le texte, sur une ligne.
    pub text: String,
}

impl fmt::Debug for Leak {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}", self.place)
    }
}

/// Textes restés en clair que l'on rend, au plus. Le compte, lui, est toujours entier.
pub const MAX_LEAKS: usize = 200;

/// Les textes du fichier qui répètent un nom masqué, une adresse masquée, ou qui contiennent une adresse. Ils restent en clair : c'est à
/// leur auteur de les changer. Toujours vide quand rien n'est masqué.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Leaks {
    counts: Vec<(Place, usize)>,
    texts: Vec<Leak>,
}

impl Leaks {
    /// Combien, dans une sorte de texte.
    pub fn count(&self, place: Place) -> usize {
        let own = self.counts.iter().find(|(own, _)| *own == place);
        own.map_or(0, |(_, count)| *count)
    }

    /// Combien en tout.
    pub fn total(&self) -> usize {
        self.counts.iter().map(|(_, count)| count).sum()
    }

    /// Les premiers, [`MAX_LEAKS`] au plus, dans l'ordre du schéma. À ne montrer qu'à l'écran.
    pub fn texts(&self) -> &[Leak] {
        &self.texts
    }

    fn add(&mut self, place: Place, text: &str) {
        match self.counts.iter_mut().find(|(own, _)| *own == place) {
            Some((_, count)) => *count += 1,
            None => self.counts.push((place, 1)),
        }
        if self.texts.len() < MAX_LEAKS {
            let text = one_line(text);
            self.texts.push(Leak { place, text });
        }
    }
}

/// Le compte rendu d'un export.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// Ce que le fichier montre.
    pub shown: Shown,
    /// Ce qu'il laisse en clair malgré les masques.
    pub leaks: Leaks,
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

    pub(crate) fn add(&mut self, loss: Loss, count: usize) {
        if count == 0 {
            return;
        }
        match self.losses.iter_mut().find(|(own, _)| *own == loss) {
            Some((_, own)) => *own += count,
            None => self.losses.push((loss, count)),
        }
    }
}

/// Un schéma écrit. `Debug` ne montre que sa taille : un journal ne doit rien citer du schéma.
#[derive(Clone)]
pub struct Export {
    /// Le fichier `.drawio`, en UTF-8.
    pub text: String,
    /// Ce qu'il montre, et ce qu'il ne porte pas.
    pub report: Report,
}

impl fmt::Debug for Export {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut shown = f.debug_struct("Export");
        shown.field("bytes", &self.text.len());
        shown.field("report", &self.report).finish()
    }
}

/// Pourquoi un schéma ne s'écrit pas.
#[derive(Clone, Debug, PartialEq)]
pub enum WriteError {
    /// Le fichier passerait [`crate::drawio::MAX_BYTES`], ou aurait trop d'éléments : kyfTopo ne saurait plus le relire.
    TooLarge,
    /// Une fois masqué, le schéma sort des bornes d'un document : seulement s'il y était déjà presque.
    Model(ModelError),
}

impl WriteError {
    /// Code stable, à traduire par l'interface.
    pub fn code(&self) -> &'static str {
        match self {
            Self::TooLarge => "XCH-014",
            Self::Model(error) => error.code(),
        }
    }
}

impl fmt::Display for WriteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLarge => write!(
                f,
                "{} : le fichier serait trop gros pour se relire (plus de {} Mo, ou trop d'objets)",
                self.code(),
                MAX_BYTES / 1024 / 1024
            ),
            Self::Model(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for WriteError {}

impl From<ModelError> for WriteError {
    fn from(error: ModelError) -> Self {
        Self::Model(error)
    }
}

/// Ce que ces masques laisseraient en clair, avant d'écrire. `layout` est le tracé de l'écran, comme pour [`write`].
pub fn leaks(document: &Document, layout: &Layout, options: &Options) -> Leaks {
    leaks::leaks(document, layout, options)
}

/// Les textes libres que le fichier montrera, et où ; les mêmes dans un dessin Visio. `layout` est le tracé de l'écran, comme pour
/// [`write`].
pub fn texts<'a>(document: &'a Document, layout: &Layout, options: &Options) -> Vec<(Place, &'a str)> {
    leaks::texts(document, layout, options)
}

/// Écrit un schéma. `layout` est son tracé, celui de l'écran.
///
/// # Errors
/// Voir [`WriteError`].
pub fn write(document: &Document, layout: &Layout, options: &Options) -> Result<Export, WriteError> {
    let (text, report) = write_masked(document, layout, options, ink::write)?;
    Ok(Export { text, report })
}

/// Écrit ces pages dans un même fichier. Un renvoi mène à sa page d'un clic, si elle y est.
///
/// # Errors
/// Voir [`WriteError`].
pub fn write_pages(sheets: &[Sheet], look: Look) -> Result<Export, WriteError> {
    let (text, report) = ink::write_pages(sheets, look).ok_or(WriteError::TooLarge)?;
    Ok(Export { text, report })
}

/// Masque, puis écrit avec `write`, qui ne voit rien de l'original. Le compte rendu dit ce qui reste en clair.
pub(crate) fn write_masked<T>(
    document: &Document,
    layout: &Layout,
    options: &Options,
    write: impl FnOnce(&Document, &Layout, &Drawing, &Options) -> Option<(T, Report)>,
) -> Result<(T, Report), WriteError> {
    let masked = masked(document, options)?;
    // Les étiquettes se placent d'après leur texte : une valeur masquée ne laisse pas deviner sa longueur.
    let drawing = layout.clone().write(&masked, &Texts::of(&masked));
    let (written, mut report) = write(&masked, layout, &drawing, options).ok_or(WriteError::TooLarge)?;
    report.leaks = leaks(document, layout, options);
    Ok((written, report))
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
    let (pages, links) = (document.pages().to_vec(), document.links().to_vec());
    let masked = Document::paged(document.title(), pages, devices, links)?
        .with_aggregates(document.aggregates().to_vec())?
        .with_vlans(document.vlans().to_vec())?
        .with_relations(document.relations().to_vec())?
        .with_areas(document.areas().to_vec())?
        .with_notes(document.notes().to_vec())?
        .with_cabling(document.cabling())
        .with_labels(document.labels());
    Ok(Cow::Owned(masked))
}

#[cfg(test)]
pub(crate) mod tests;
