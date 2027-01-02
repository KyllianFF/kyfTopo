//! Le compte rendu d'une page : ce qui est repris, ce qui l'est à peu près, ce qui reste dans le fichier.

use super::cells::{Area, Cell};
use kyf_model::{Device, Document, ObjectId, shorten};
use std::collections::HashMap;

/// Objets montrés pour une même raison, au plus. Le compte, lui, est toujours entier.
pub const MAX_ITEMS: usize = 1_000;
/// Caractères d'un texte cité, au plus.
const MAX_TEXT: usize = 200;

/// Jusqu'où une chose est reprise.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Level {
    /// Reprise, mais pas telle quelle.
    Approximate,
    /// Laissée dans le fichier.
    Left,
}

/// Pourquoi une chose n'est pas reprise, ou pas telle quelle.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Reason {
    /// Câble posé sans être collé : relié à l'équipement que son bout touche.
    TouchingCable,
    /// Câble collé à un groupe : relié au seul équipement qui est dedans.
    GroupedCable,
    /// Câble avec une flèche : le plan n'en dessine pas.
    Arrow,
    /// Câble d'une couleur choisie : le plan garde celle du support.
    CableColor,
    /// Câble dont le tracé est coupé : trop de points de passage.
    ShortenedRoute,
    /// « Fibre » sans dire laquelle : multimode.
    GuessedFiber,
    /// Port écrit au bout de plusieurs câbles : ils le partagent.
    SharedPort,
    /// Équipement sans nom : il prend celui de son type.
    UnnamedDevice,
    /// Texte trop long, coupé.
    ShortenedText,
    /// Place illisible, ou trop loin, ramenée dans le plan.
    MovedObject,
    /// Groupe replié : son contenu est repris, déplié.
    FoldedGroup,
    /// Liste trop longue, comme les adresses d'un port : seules les premières sont reprises.
    ShortenedList,
    /// VLAN qu'une autre page nomme autrement : le premier nom reste.
    OtherVlanName,
    /// Numéro que plusieurs VLAN du fichier portent, alors qu'une page laissée s'en sert aussi : tous restent.
    TwinVlan,
    /// VLAN du fichier qui ne sert à aucune page, alors que l'on en laisse : il reste.
    UnusedVlan,

    /// Câble dont un bout n'est sur rien.
    LooseCable,
    /// Câble qui mène à une zone, à un texte, à un autre câble ou à un trait.
    CableToDrawing,
    /// Câble d'un équipement à lui-même, sans point de passage : il serait invisible.
    LoopCable,
    /// Relation entre deux équipements, et non un câble, dont la sorte ou un bout n'est pas connu.
    Relation,
    /// Texte d'un câble dont le sens n'est pas certain.
    CableText,
    /// Texte en trop sur un équipement.
    DeviceText,
    /// Zone ou cadre dont la place ou la forme n'est pas sûre.
    Zone,
    /// Texte libre qui n'a pas de place dans un schéma.
    FreeText,
    /// Dessin : rectangle, ellipse, symbole, trait.
    Drawing,
    /// Image.
    Picture,
    /// Ce qui est caché, ou sur un calque caché.
    Hidden,
    /// Rangement en calques, ou en groupes sans cadre. Leur contenu est repris.
    Grouping,
    /// Données ajoutées à une forme. Leurs noms sont cités, jamais leurs valeurs.
    Properties,
    /// Lien vers une adresse ou une autre page. Il n'est jamais suivi, et son adresse n'est pas citée.
    Hyperlink,
    /// Forme dont les parents tournent en rond.
    LostShape,
    /// Ce que cette version ne connaît pas.
    Unknown,
    /// Port de trop pour un équipement ; dans kyfRev, aussi un port en double ou illisible.
    ExtraPort,
    /// Étiquettes et renvois que kyfRev et kyfTopo ajoutent à leur export, et le schéma que kyfRev y joint.
    KyfrevExtra,
    /// Page d'arrière-plan de Visio.
    BackgroundPage,
    /// Document d'un autre logiciel, posé dans un dessin de Visio. Il n'est jamais ouvert.
    EmbeddedObject,
    /// Connexion d'un dessin de Visio à des données. Elle n'est jamais ouverte, ni lue : elle peut porter un mot de passe.
    DataConnection,

    /// Étiquette de câble placée à la main dans kyfRev : le plan lui trouve une place.
    PlacedLabel,
    /// Nom d'équipement placé à la main dans kyfRev : il reste sous son équipement.
    PlacedName,
    /// Agrégat de trop de ports : seuls les premiers sont repris.
    ShortenedAggregate,
    /// Agrégat de kyfRev en LACP dont le sens ne se lit pas : noté actif.
    GuessedNegotiation,
    /// Agrégat « statique » de kyfRev, qui l'écrit d'office : sa négociation n'est pas dite.
    UnsaidNegotiation,
    /// Câble de kyfRev d'un support inconnu, repris en cuivre.
    UnknownMedium,
    /// Objet d'une page que le schéma de kyfRev n'a pas, posé sur la première.
    StrayObject,
    /// Page de kyfRev au même identifiant qu'une autre : ce qu'elle porte est avec le contenu de l'autre.
    MergedPage,
    /// VLAN de kyfRev repris, dont le nom ou la couleur ne se lit pas.
    HalfReadVlan,
    /// Câble d'un équipement gardé, qui mène à une page laissée ou n'est dessiné que sur elle.
    CableToOtherPage,
    /// Relation d'un équipement gardé vers un autre qui ne l'est pas, ou dessinée sur des pages laissées.
    RelationToOtherPage,
    /// VLAN du fichier qui ne sert qu'à des pages laissées.
    VlanOfOtherPage,
    /// Page qui ne se lit pas. Les autres sont reprises.
    UnreadPage,
    /// Agrégat sans équipement, ou dont aucun port n'existe.
    EmptyAggregate,
    /// Port d'un agrégat repris, en double ou que son équipement n'a pas.
    LostMember,
    /// Place d'un équipement ou tracé d'un câble de kyfRev, sans page connue ou en double.
    StrayPlace,
    /// Tracé d'un câble de kyfRev, sur une page où ses deux équipements ne sont pas dessinés.
    StrayRoute,
    /// Câble ou agrégat de kyfRev sans identifiant valable.
    Nameless,
    /// VLAN de trop, ou sans numéro lisible.
    UnreadVlan,
    /// Objet dont une valeur ne se lit pas : une adresse, un débit, un VLAN.
    UnreadValue,
    /// Modèle de matériel de kyfRev.
    HardwareModel,
    /// Objets repris de kyfRev, avec des informations qui n'ont pas de place ici. Leurs noms sont cités, jamais leurs valeurs.
    Details(Detailed),
}

/// Ce qui porte des informations non reprises.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Detailed {
    /// Des équipements.
    Devices,
    /// Leurs ports.
    Ports,
    /// Des câbles.
    Links,
    /// Des VLAN.
    Vlans,
    /// Des agrégats.
    Aggregates,
    /// Des zones.
    Areas,
    /// Des notes.
    Notes,
    /// Des relations.
    Relations,
    /// Des pages.
    Pages,
    /// Le schéma lui-même.
    Schema,
}

impl Reason {
    /// Repris à peu près, ou laissé.
    pub fn level(self) -> Level {
        match self {
            Self::TouchingCable
            | Self::GroupedCable
            | Self::Arrow
            | Self::CableColor
            | Self::ShortenedRoute
            | Self::GuessedFiber
            | Self::SharedPort
            | Self::UnnamedDevice
            | Self::ShortenedText
            | Self::MovedObject
            | Self::FoldedGroup
            | Self::ShortenedList
            | Self::OtherVlanName
            | Self::TwinVlan
            | Self::UnusedVlan
            | Self::PlacedLabel
            | Self::PlacedName
            | Self::ShortenedAggregate
            | Self::GuessedNegotiation
            | Self::UnsaidNegotiation
            | Self::UnknownMedium
            | Self::StrayObject
            | Self::MergedPage
            | Self::HalfReadVlan => Level::Approximate,
            Self::LooseCable
            | Self::CableToDrawing
            | Self::LoopCable
            | Self::Relation
            | Self::CableText
            | Self::DeviceText
            | Self::Zone
            | Self::FreeText
            | Self::Drawing
            | Self::Picture
            | Self::Hidden
            | Self::Grouping
            | Self::Properties
            | Self::Hyperlink
            | Self::LostShape
            | Self::Unknown
            | Self::ExtraPort
            | Self::KyfrevExtra
            | Self::BackgroundPage
            | Self::EmbeddedObject
            | Self::DataConnection
            | Self::CableToOtherPage
            | Self::RelationToOtherPage
            | Self::VlanOfOtherPage
            | Self::UnreadPage
            | Self::EmptyAggregate
            | Self::LostMember
            | Self::StrayPlace
            | Self::StrayRoute
            | Self::Nameless
            | Self::UnreadVlan
            | Self::UnreadValue
            | Self::HardwareModel
            | Self::Details(_) => Level::Left,
        }
    }
}

/// Un objet cité par le compte rendu, de quoi le montrer sur le plan.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Item {
    /// Ce qui est écrit dessus, ou ce qui n'a pas été repris.
    pub text: String,
    /// L'objet du schéma, s'il y est.
    pub object: Option<ObjectId>,
    /// Sa place dans le dessin d'origine.
    pub area: Option<Area>,
}

/// Une raison, et tout ce qu'elle concerne.
#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    /// La raison.
    pub reason: Reason,
    /// Combien d'objets, toujours au moins un.
    pub count: usize,
    /// Les premiers, [`MAX_ITEMS`] au plus.
    pub items: Vec<Item>,
}

/// Une forme dont le type n'est pas certain : à choisir.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnsureShape {
    /// Son nom dans le fichier : « router icon », « rectangle ».
    pub name: String,
    /// Le type posé, proposé d'après un mot de la forme ou de l'étiquette ; sinon le type générique.
    pub kind: &'static str,
    /// Les équipements posés pour elle.
    pub devices: Vec<ObjectId>,
}

/// Ce qui est repris.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Taken {
    /// Équipements.
    pub devices: usize,
    /// Câbles.
    pub links: usize,
    /// Ports nommés par le dessin.
    pub ports: usize,
    /// Adresses d'équipements et de ports.
    pub addresses: usize,
    /// Ports dont les VLAN sont écrits.
    pub port_vlans: usize,
    /// VLAN nommés.
    pub vlans: usize,
    /// Zones.
    pub areas: usize,
    /// Textes, notes et formes.
    pub notes: usize,
    /// Relations.
    pub relations: usize,
}

impl Taken {
    /// Ce que porte un document entier.
    pub fn of(document: &Document) -> Self {
        let mut all = Self {
            devices: document.devices().len(),
            links: document.links().len(),
            vlans: document.vlans().len(),
            areas: document.areas().len(),
            notes: document.notes().len(),
            relations: document.relations().len(),
            ..Self::default()
        };
        all.add_ports(document.devices());
        all
    }

    /// Ajoute un autre compte à celui-ci.
    pub fn add(&mut self, other: Self) {
        self.devices += other.devices;
        self.links += other.links;
        self.ports += other.ports;
        self.addresses += other.addresses;
        self.port_vlans += other.port_vlans;
        self.vlans += other.vlans;
        self.areas += other.areas;
        self.notes += other.notes;
        self.relations += other.relations;
    }

    /// Compte les ports, leurs VLAN, et toutes les adresses.
    pub fn add_ports<'a>(&mut self, devices: impl IntoIterator<Item = &'a Device>) {
        for device in devices {
            self.addresses += usize::from(device.address.is_some());
            for port in &device.interfaces {
                self.ports += usize::from(!port.name.is_empty());
                self.addresses += usize::from(port.address.is_some());
                self.port_vlans += usize::from(port.vlans.is_some());
            }
        }
    }
}

/// Le compte rendu d'une page. Ne sont jamais repris, et n'y figurent pas : les couleurs, les polices, les épaisseurs et l'ordre des
/// formes, ni le quadrillage et la taille de la page.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    /// Ce qui est repris.
    pub taken: Taken,
    unsure: Vec<UnsureShape>,
    /// Où est chaque forme dans la liste.
    ranks: HashMap<(String, &'static str), usize>,
    notes: Vec<Note>,
}

impl Report {
    /// Les formes dont le type est à choisir, dans l'ordre du dessin.
    pub fn unsure(&self) -> &[UnsureShape] {
        &self.unsure
    }

    /// Ce qui est repris à peu près, ou laissé, dans l'ordre où cela s'est vu.
    pub fn notes(&self) -> &[Note] {
        &self.notes
    }

    /// Combien d'objets pour une raison.
    pub fn count(&self, reason: Reason) -> usize {
        self.note(reason).map_or(0, |note| note.count)
    }

    /// Une raison, si elle a servi.
    pub fn note(&self, reason: Reason) -> Option<&Note> {
        self.notes.iter().find(|note| note.reason == reason)
    }

    pub(crate) fn add_unsure(&mut self, name: String, kind: &'static str, device: ObjectId) {
        let unsure = &mut self.unsure;
        let rank = *self.ranks.entry((name.clone(), kind)).or_insert_with(|| {
            unsure.push(UnsureShape {
                name,
                kind,
                devices: Vec::new(),
            });
            unsure.len() - 1
        });
        if let Some(shape) = unsure.get_mut(rank) {
            shape.devices.push(device);
        }
    }

    pub(crate) fn add_count(&mut self, reason: Reason, count: usize) {
        if count > 0 {
            self.entry(reason).count += count;
        }
    }

    /// Des objets comptés ensemble, et ce qu'ils ont en commun.
    pub(crate) fn add_named(&mut self, reason: Reason, count: usize, names: &[&str]) {
        if count > 0 {
            let note = self.entry(reason);
            note.count += count;
            note.items.push(Item {
                text: names.join(", "),
                ..Item::default()
            });
        }
    }

    /// `text` ne se fabrique que s'il est gardé.
    pub(crate) fn add(
        &mut self,
        reason: Reason,
        text: impl FnOnce() -> String,
        object: Option<&ObjectId>,
        area: Option<Area>,
    ) {
        let note = self.entry(reason);
        note.count += 1;
        if note.items.len() < MAX_ITEMS {
            note.items.push(Item {
                text: shorten(&text(), MAX_TEXT).0,
                object: object.cloned(),
                area,
            });
        }
    }

    /// Les données et le lien d'une forme : leurs noms seulement, car une valeur peut être un mot de passe.
    pub(crate) fn add_data(&mut self, cell: &Cell, used: &[&str], area: Option<Area>) {
        let names = || cell.data.iter().map(|(name, _)| *name);
        if names().any(|name| name == "link" || name == "linkTarget") {
            self.add(Reason::Hyperlink, String::new, None, area);
        }
        if names().any(|name| name == "kyfrev") {
            self.add_count(Reason::KyfrevExtra, 1);
        }
        let is_left = |name: &&str| {
            !["link", "linkTarget", "kyfrev", "kyfrevPage"].contains(name) && !used.contains(name)
        };
        let given = cell.given.iter().flat_map(|given| given.data);
        let left: Vec<&str> = names().filter(is_left).chain(given.map(String::as_str)).collect();
        if !left.is_empty() {
            self.add(Reason::Properties, || left.join(", "), None, area);
        }
    }

    fn entry(&mut self, reason: Reason) -> &mut Note {
        let rank = self.notes.iter().position(|note| note.reason == reason);
        let rank = rank.unwrap_or_else(|| {
            self.notes.push(Note {
                reason,
                count: 0,
                items: Vec::new(),
            });
            self.notes.len() - 1
        });
        &mut self.notes[rank]
    }
}
