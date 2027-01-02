//! Modifier un schéma. Une commande dit ce qui est voulu ; [`plan`] en tire une différence, que le document applique.
//!
//! Rien ici ne change un document en place, et rien n'écrit de phrase : un refus est un code et ses paramètres, un compte
//! rendu des noms à compter.

mod add;
mod areas;
mod arrange;
mod attach;
mod bundle;
mod connect;
mod delete;
mod detail;
mod device;
mod history;
mod ids;
mod ignore;
mod notes;
mod pages;
mod paste;
mod place;
mod port;
mod ports;
mod relation;
mod rename;
mod setting;
mod shift;
mod view;
mod voice;

pub use areas::{AreaCommand, AreaSetting, SMALLEST_AREA, held, inside, middle, surface};
pub use arrange::{Arrange, side};
pub use attach::{Junction, junction};
pub use bundle::{
    BundleEnd, MIN_MEMBERS, MemberChoice, bundle_ends, bundle_ports, far_end, free_bundle_name,
    member_choices,
};
pub use connect::{Plug, PlugPort, free_name};
pub use history::{Extra, History, MAX_STEPS, MAX_WEIGHT, Restored};
pub use ids::Ids;
pub use kyf_model::Counted;
pub use notes::{NOTE_WIDTHS, NoteCommand, is_written};
pub use pages::{PageCommand, Paged, page_name, plan_on};
pub use paste::{Clip, Unique};
pub use port::{port_use, vlan_owner, vlans_after};
pub use ports::{
    PortBlock, PortChoice, PortMenu, aggregate_of, bundle_of, medium_between, port_changes, port_of, ports,
    reconnect_ports,
};
pub use relation::{Related, relation_refusal};
pub use shift::reach;

use kyf_model::{
    CableShape, Color, Criticality, Device, DeviceSize, Document, Extent, Ignored, LabelSettings, Lacp,
    MAX_AREA_NAME, MAX_IGNORED, MAX_MEMBERS, MAX_NAME, MAX_NOTE, MAX_PAGE_NAME, MAX_RELATION_NAME,
    MAX_SHORT_TEXT, MAX_SUBNETS, MAX_VLANS, Medium, ObjectId, Patch, PortMode, Position, RelationKind, Speed,
    Status, VlanId, VlanList,
};
use std::collections::HashSet;
use std::fmt;
use std::sync::Arc;

/// Ce qui est voulu. Une sélection se donne telle quelle, câbles compris, dans n'importe quel ordre.
#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    /// Décale des équipements, des zones et des notes, avec le tracé des câbles dont les deux bouts bougent. Un câble choisi seul ne bouge
    /// pas, ce qui est verrouillé non plus. Une zone n'emporte pas d'elle-même ce qu'elle contient : voir [`inside`].
    Move {
        /// Les objets choisis.
        objects: Vec<ObjectId>,
        /// Le décalage voulu. Au bord du plan, le groupe s'arrête d'un bloc : voir [`reach`].
        by: Position,
    },
    /// Aligne des équipements, ou les espace également ; sans équipement choisi, des zones et leur contenu. Un verrouillé ne bouge jamais, et rien ne se pose sur un autre : sinon, rien ne
    /// change. Un câble plié à la main suit si ses deux bouts bougent d'autant.
    Arrange {
        /// Les objets choisis. Les câbles ne comptent pas.
        objects: Vec<ObjectId>,
        /// Comment.
        how: Arrange,
    },
    /// Pose des équipements à des places déjà calculées, sur une seule page : rien ne bouge ailleurs. Un verrouillé reste où il est, et une
    /// zone suit ce qu'elle contient. Un câble plié à la main suit si ses deux bouts bougent d'autant ; sinon il se retrace, et le compte
    /// rendu le compte. Une note ne bouge que si on le dit ici.
    Place {
        /// La page ; `None` : la première.
        page: Option<ObjectId>,
        /// La nouvelle place de chacun. Hors du plan, elle est ramenée au bord.
        places: Vec<(ObjectId, Position)>,
        /// Le milieu et les côtés de zones de cette page, déjà calculés. Une verrouillée reste ; les autres suivent ce qu'elles contiennent.
        areas: Vec<(ObjectId, Position, Extent)>,
        /// De combien bougent des notes de cette page, déjà calculé. Celles qui n'y sont pas restent.
        notes: Vec<(ObjectId, Position)>,
        /// La forme des câbles du plan, changée du même pas ; `None` : elle reste.
        shape: Option<CableShape>,
    },
    /// Retire des équipements, avec leurs câbles, leurs agrégats et leurs relations ; des câbles, des relations, des zones et des notes. Ce
    /// qui est verrouillé reste, ce que contenait une zone aussi.
    Delete {
        /// Les objets choisis.
        objects: Vec<ObjectId>,
    },
    /// Pose un équipement neuf, avec les interfaces de son type et un nom libre : « SW 3 ».
    Add {
        /// La clé de son type dans le catalogue.
        kind: String,
        /// Son centre. Hors du plan, il est ramené au bord.
        at: Position,
    },
    /// Pose un équipement neuf et le relie à un autre, d'un seul pas. Les ports sont ceux que dit [`junction`] : si celui de départ
    /// manque, il arrive avec le reste.
    Attach {
        /// La clé de son type dans le catalogue.
        kind: String,
        /// Son centre. Hors du plan, il est ramené au bord.
        at: Position,
        /// L'équipement à qui le relier.
        from: ObjectId,
    },
    /// Colle une copie, d'ici ou d'un autre schéma. Au bord du plan, elle s'arrête d'un bloc.
    Paste {
        /// La copie.
        clip: Arc<Clip>,
        /// Le décalage depuis la place d'origine : voir [`Clip::shift`].
        by: Position,
    },
    /// Copie et colle d'un coup, à la place libre la plus proche. Avec des câbles seuls, rien ne se passe.
    Duplicate {
        /// Les objets choisis.
        objects: Vec<ObjectId>,
    },
    /// Change le nom d'un équipement, même verrouillé : le verrou ne tient que sa place.
    Rename {
        /// L'équipement.
        device: ObjectId,
        /// Le nom voulu. Il est mis sur une ligne, sans signe invisible.
        name: String,
    },
    /// Relie deux équipements. Un port ajouté pour ce câble arrive avec lui, en un seul pas.
    Connect {
        /// Le premier bout.
        a: Plug,
        /// Le second.
        b: Plug,
        /// Le support voulu, même s'il ne va pas à un port ; `None` : d'après les deux ports.
        medium: Option<Medium>,
    },
    /// Branche un bout d'un câble ailleurs. Son identifiant, l'autre bout et son tracé restent.
    Reconnect {
        /// Le câble.
        link: ObjectId,
        /// Le bout détaché.
        side: Side,
        /// Où le brancher.
        to: Plug,
    },
    /// Change le port d'un bout de câble, sur le même équipement. Un câble n'entre pas dans un agrégat et n'en sort pas : si son port est
    /// dans un agrégat, le nouveau y prend sa place, en un seul pas.
    ChangePort {
        /// Le câble.
        link: ObjectId,
        /// Le bout.
        side: Side,
        /// Le nouveau port.
        port: PlugPort,
    },
    /// Règle des câbles : tous ceux d'un agrégat, d'un seul pas.
    SetLink {
        /// Les objets choisis. Les équipements ne changent pas.
        objects: Vec<ObjectId>,
        /// Le réglage.
        setting: LinkSetting,
    },
    /// Règle des équipements, même verrouillés : le verrou ne tient que leur place.
    SetDevice {
        /// Les objets choisis. Les câbles ne changent pas.
        objects: Vec<ObjectId>,
        /// Le réglage.
        setting: DeviceSetting,
    },
    /// Écrit ce que l'on note d'équipements, même verrouillés : la même chose pour tous, d'un seul pas.
    SetDetail {
        /// Les objets choisis. Les câbles ne changent pas.
        objects: Vec<ObjectId>,
        /// Ce qui s'écrit.
        detail: Detail,
    },
    /// Écrit une adresse : l'ajoute, la change ou la retire. Son VLAN est celui de son port : voir [`Command::SetPorts`].
    SetAddress {
        /// L'équipement.
        device: ObjectId,
        /// Le port qui la porte ; `None` : l'adresse de gestion, celle de l'équipement.
        port: Option<ObjectId>,
        /// L'adresse voulue. Elle est mise sur une ligne, sans signe invisible ; vide, elle s'en va.
        address: String,
    },
    /// Donne une adresse à un autre port du même équipement. `None` : l'équipement lui-même.
    MoveAddress {
        /// L'équipement.
        device: ObjectId,
        /// Le port qui la porte. S'il n'en a pas, rien ne change.
        from: Option<ObjectId>,
        /// Le port qui la reçoit. Il ne doit pas en avoir.
        to: Option<ObjectId>,
    },
    /// Change le nom d'un port. Deux ports peuvent avoir le même.
    RenamePort {
        /// L'équipement.
        device: ObjectId,
        /// Le port.
        port: ObjectId,
        /// Le nom voulu. Il est mis sur une ligne, sans signe invisible.
        name: String,
    },
    /// Règle des ports d'un équipement, d'un seul pas. Leurs câbles restent.
    SetPorts {
        /// L'équipement.
        device: ObjectId,
        /// Les ports, dans n'importe quel ordre.
        ports: Vec<ObjectId>,
        /// Le réglage.
        setting: PortSetting,
    },
    /// Ajoute un port libre à la fin de ceux de l'équipement, avec un nom libre : voir [`free_name`]. Il est du genre le plus courant
    /// chez lui.
    AddPort {
        /// L'équipement.
        device: ObjectId,
    },
    /// Retire un port. S'il sert encore, il reste : voir [`port_use`].
    RemovePort {
        /// L'équipement.
        device: ObjectId,
        /// Le port.
        port: ObjectId,
    },
    /// Ajoute un VLAN à ceux du schéma, à la suite. Un numéro déjà là ne change pas.
    DeclareVlan {
        /// Son numéro.
        number: VlanId,
        /// Son nom, qui peut être vide. Il est mis sur une ligne, sans signe invisible.
        name: String,
        /// Sa couleur.
        color: Option<Color>,
    },
    /// Ajoute des VLAN sans nom à ceux du schéma, d'un seul pas. Un numéro déjà là ne change pas.
    DeclareVlans {
        /// Leurs numéros, et leurs couleurs.
        vlans: Vec<(VlanId, Option<Color>)>,
    },
    /// Change un VLAN déclaré. Son numéro reste : des câbles le portent, parfois dans une plage.
    SetVlan {
        /// Son numéro.
        number: VlanId,
        /// Ce qui change.
        change: VlanChange,
    },
    /// Retire un VLAN de ceux du schéma. Les câbles et les ports qui le portent ne changent pas.
    RemoveVlan {
        /// Son numéro.
        number: VlanId,
    },
    /// Règle les VLAN de câbles : ceux des ports, ou de leurs agrégats, aux deux bouts, d'un seul pas.
    SetLinkVlans {
        /// Les objets choisis. Les équipements choisis ne changent pas pour autant.
        objects: Vec<ObjectId>,
        /// Le réglage.
        setting: VlanSetting,
    },
    /// Le VLAN voix de ports, chacun de son équipement, d'un seul pas. Leur mode ne change pas.
    SetVoice {
        /// L'équipement et son port.
        ends: Vec<(ObjectId, ObjectId)>,
        /// Le VLAN ; `None` : aucun.
        voice: Option<VlanId>,
    },
    /// Réunit des ports en agrégat, à un bout ou à plusieurs, d'un seul pas. Leurs câbles restent. L'agrégat prend les VLAN du premier
    /// de ses ports qui en a, et ils n'en gardent aucun.
    Bundle {
        /// Les agrégats à faire : voir [`bundle_ends`], [`bundle_ports`] et [`far_end`].
        ends: Vec<BundleEnd>,
        /// Comment ils se négocient, le même choix à tous les bouts. `None` : ce n'est pas dit.
        lacp: Option<Lacp>,
    },
    /// Change le nom d'un agrégat. Deux agrégats d'un équipement n'ont pas le même.
    RenameBundle {
        /// L'agrégat.
        bundle: ObjectId,
        /// Le nom voulu. Il est mis sur une ligne, sans signe invisible.
        name: String,
    },
    /// Change les ports d'un agrégat. Un port qui entre perd ses VLAN, un port qui sort prend ceux de l'agrégat.
    SetMembers {
        /// L'agrégat.
        bundle: ObjectId,
        /// Tous ses ports.
        ports: Vec<ObjectId>,
    },
    /// Change la façon dont un agrégat se négocie. Celui d'en face garde la sienne.
    SetLacp {
        /// L'agrégat.
        bundle: ObjectId,
        /// Ce qu'il fait. `None` : ce n'est pas dit.
        lacp: Option<Lacp>,
    },
    /// Défait un agrégat : ses VLAN s'écrivent sur ses ports, qui gardent leurs câbles.
    Unbundle {
        /// L'agrégat.
        bundle: ObjectId,
    },
    /// Note une relation entre deux équipements. Ce n'est pas un câble : elle ne prend aucun port.
    Relate {
        /// Le premier équipement.
        a: ObjectId,
        /// Le second.
        b: ObjectId,
        /// Ce qui les lie, lu du premier au second.
        kind: RelationKind,
        /// Son nom, qui peut être vide. Il est mis sur une ligne, sans signe invisible.
        name: String,
    },
    /// Change une relation.
    SetRelation {
        /// La relation.
        relation: ObjectId,
        /// Le réglage.
        setting: RelationSetting,
    },
    /// Pose une zone, ou en règle.
    Areas(AreaCommand),
    /// Pose un texte ou une note, ou en change.
    Notes(NoteCommand),
    /// Règle le plan entier, d'un seul pas.
    SetView(ViewSetting),
    /// Remplace les points de la revue que l'on ne veut plus voir.
    SetIgnored(Vec<Ignored>),
    /// Ajoute, range ou retire des pages, ou ce qu'elles montrent.
    Pages(PageCommand),
}

/// Un réglage d'une relation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RelationSetting {
    /// Ce qui lie les deux équipements.
    Kind(RelationKind),
    /// Son nom, qui peut être vide. Il est mis sur une ligne, sans signe invisible.
    Name(String),
    /// Si elle est en service.
    Status(Status),
    /// Dans l'autre sens : le second équipement devient le premier.
    Turned,
}

/// Ce qui change d'un VLAN déclaré.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VlanChange {
    /// Son nom, qui peut être vide. Il est mis sur une ligne, sans signe invisible.
    Name(String),
    /// Sa couleur.
    Color(Option<Color>),
    /// Ses sous-réseaux, tels qu'ils sont écrits : ce qui ne se lit pas se garde aussi. Chacun est mis sur une ligne ; vide, il s'en va.
    Subnets(Vec<String>),
}

/// Un réglage du plan.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewSetting {
    /// Ce qui s'y écrit. Un câble qui a son propre réglage le garde.
    Labels(LabelSettings),
    /// La forme des câbles qui n'ont pas la leur.
    Shape(CableShape),
}

/// Un réglage d'un équipement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceSetting {
    /// La taille de son dessin.
    Size(DeviceSize),
    /// Vrai : il ne se déplace ni ne se supprime plus.
    Locked(bool),
}

/// Ce qui s'écrit d'un équipement, sans rien changer à son réseau.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Detail {
    /// Son état.
    Status(Status),
    /// Son importance ; `None` : elle n'est plus dite.
    Criticality(Option<Criticality>),
    /// Un texte ; vide, il s'en va.
    Text(DeviceText, String),
}

/// Un texte que l'on note d'un équipement.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DeviceText {
    /// Ce qu'il est, sur plusieurs lignes.
    Description,
    /// Son constructeur.
    Vendor,
    /// Son modèle.
    Model,
    /// Son numéro de série.
    Serial,
    /// Son numéro d'inventaire.
    AssetTag,
    /// Son site.
    Site,
    /// Sa salle.
    Room,
    /// Sa baie.
    Rack,
    /// Sa place dans la baie.
    RackUnit,
    /// La fin de sa garantie.
    Warranty,
    /// Sa passerelle par défaut.
    Gateway,
    /// Ses serveurs DNS, en texte libre.
    Dns,
    /// Ce qu'il faut savoir de lui, sur plusieurs lignes.
    Notes,
}

/// Un réglage d'un port.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PortSetting {
    /// Vrai : il est coupé.
    Disabled(bool),
    /// Son débit ; `None` : il n'en dit plus.
    Speed(Option<Speed>),
    /// Ce que l'on en note, sur une ligne ; vide : rien.
    Description(String),
    /// Ses VLAN. Dans un agrégat, c'est l'agrégat qui change, pour tous ses ports : voir [`vlan_owner`].
    Vlans(VlanSetting),
}

/// Un réglage de VLAN. Ce qu'il ne dit pas reste tel quel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VlanSetting {
    /// Aucun VLAN, aucun mode : tout s'en va.
    Unset,
    /// Le mode seul. En accès, la liste taguée est gardée sans compter ; elle revient avec le trunk.
    Mode(PortMode),
    /// En accès, dans ce VLAN.
    Access(Option<VlanId>),
    /// En trunk, avec ces VLAN tagués.
    Trunk(Option<VlanList>),
    /// Le VLAN non tagué seul. Un port sans réglage passe en accès.
    Untagged(Option<VlanId>),
    /// Les VLAN tagués seuls. Un port sans réglage, ou en accès, passe en trunk : sinon ils ne compteraient pas.
    Tagged(Option<VlanList>),
    /// Ce VLAN tagué en plus des autres. Un port sans réglage, ou en accès, passe en trunk. Rien ne change s'il le porte déjà, tagué ou
    /// non, ou si sa liste n'a plus de place.
    AlsoTagged(VlanId),
    /// Le VLAN voix seul. Il ne compte qu'en accès ; le mode ne change pas.
    Voice(Option<VlanId>),
    /// En accès, avec l'un de ces VLAN ou les deux. Avec la voix seule, chacun garde son mode, comme [`Self::Voice`].
    AccessWith {
        /// Celui du port.
        untagged: VlanChoice,
        /// Celui du téléphone.
        voice: VlanChoice,
    },
}

/// Ce que devient un VLAN.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum VlanChoice {
    /// Il reste.
    #[default]
    Kept,
    /// Il devient celui-ci ; `None` : aucun.
    Is(Option<VlanId>),
}

/// Un réglage d'un câble.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkSetting {
    /// Son support, même s'il ne va pas à ses ports.
    Medium(Medium),
    /// Sa forme : coudé à angle droit, ou droit.
    Shape(CableShape),
    /// Sa forme à lui, même si le schéma a la même ; `None` : il suit celle du schéma.
    OwnShape(Option<CableShape>),
    /// Son débit ; `None` : celui de ses ports.
    Speed(Option<Speed>),
}

/// Ce qu'une commande change, et ce qu'il faut en dire.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Transaction {
    /// La différence. Elle est vide si la commande n'a aucun effet.
    pub patch: Patch,
    /// Ce qui est parti ou arrivé, et ce qui n'a pas voulu.
    pub report: Report,
}

/// Ce qui est parti et ce qui est arrivé, dans l'ordre du document. Un câble n'y est qu'une fois, qu'il ait été choisi ou non.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// Les noms des équipements.
    pub devices: Vec<String>,
    /// Les noms aux deux bouts de chaque câble.
    pub links: Vec<[String; 2]>,
    /// Les noms des agrégats.
    pub aggregates: Vec<String>,
    /// Les relations.
    pub relations: Vec<Related>,
    /// Les noms des zones.
    pub areas: Vec<String>,
    /// Combien de notes.
    pub notes: usize,
    /// Les noms des équipements et des zones choisis qui restent, parce qu'ils sont verrouillés.
    pub locked: Vec<String>,
    /// Combien de ceux-là sont des zones.
    pub locked_areas: usize,
    /// Les équipements arrivés : ce sont eux qu'il faut choisir ensuite.
    pub added: Vec<Added>,
    /// Les zones, puis les notes arrivées : à choisir ensuite, elles aussi.
    pub drawn: Vec<ObjectId>,
    /// Le nouveau nom d'un équipement ou d'une zone, tel qu'il est gardé.
    pub renamed: Option<String>,
    /// Le câble arrivé, ou rebranché : c'est lui qu'il faut choisir ensuite, sauf si un équipement est arrivé avec lui.
    pub linked: Option<Linked>,
    /// La relation notée, ou changée.
    pub related: Option<Related>,
    /// Le port arrivé seul, sans câble.
    pub port: Option<ObjectId>,
    /// Câbles pliés à la main qui ont perdu leurs coudes : voir [`Command::Place`].
    pub retraced: usize,
    /// Relations pliées qui ont perdu leurs coudes, de même.
    pub retraced_relations: usize,
    /// Ce qui s'est fait sur une page. `None` dans un schéma qui n'en a qu'une, sauf si elle vient d'être nommée.
    pub paged: Option<Paged>,
}

/// Ce qui retient un port.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PortUse {
    /// Un câble, vers l'équipement de ce nom.
    Cable(String),
    /// Un câble vers une autre page.
    OtherPage,
    /// L'agrégat de ce nom.
    Bundle(String),
}

/// Un câble arrivé ou rebranché. Ses deux bouts sont dans son ordre.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Linked {
    /// Son identifiant.
    pub id: ObjectId,
    /// Son support.
    pub medium: Medium,
    /// Les noms de ses équipements.
    pub devices: [String; 2],
    /// Les noms de ses ports, ajoutés ou non.
    pub ports: [Option<String>; 2],
}

/// Un bout d'un câble.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// Le premier.
    Source,
    /// Le second.
    Destination,
}

/// Un équipement arrivé.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Added {
    /// Son identifiant.
    pub id: ObjectId,
    /// La clé de son type.
    pub kind: Arc<str>,
    /// Son nom.
    pub name: String,
}

/// Pourquoi une commande est refusée. Le document ne change pas.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// Rien de ce qui se choisit ne porte cet identifiant.
    UnknownObject(ObjectId),
    /// Le décalage, ou la place, n'est pas un nombre.
    InvalidShift,
    /// Le catalogue n'a pas ce type.
    UnknownKind(String),
    /// Le schéma en aurait trop : il ne se rouvrirait pas.
    TooMany {
        /// De quoi.
        what: Counted,
        /// Combien il peut en avoir.
        most: usize,
    },
    /// Un équipement doit avoir un nom.
    EmptyName,
    /// Le nom dépasse [`MAX_NAME`] caractères.
    NameTooLong,
    /// Les deux bouts sont le même port.
    SamePort,
    /// Les deux bouts sont sur le même équipement.
    SameDevice,
    /// L'équipement n'a pas ce port.
    UnknownPort {
        /// L'équipement.
        device: ObjectId,
        /// Le port.
        port: ObjectId,
    },
    /// Aucun câble ne se branche sur ce type d'équipement.
    NoPlug,
    /// Ce port ne prend pas de câble de plus.
    PortBlocked {
        /// À quel bout.
        side: Side,
        /// Le nom du port.
        port: String,
        /// Pourquoi.
        block: PortBlock,
    },
    /// L'adresse dépasse [`MAX_SHORT_TEXT`] caractères.
    AddressTooLong,
    /// Une adresse est déjà là où celle-ci irait.
    AddressTaken {
        /// Le nom du port ; `None` : c'est l'adresse de gestion.
        port: Option<String>,
    },
    /// Un port doit avoir un nom.
    EmptyPortName,
    /// Le nom d'un port dépasse [`MAX_SHORT_TEXT`] caractères.
    PortNameTooLong,
    /// Un port qui sert ne se retire pas.
    PortInUse {
        /// Son nom.
        port: String,
        /// Ce qui le retient.
        by: PortUse,
    },
    /// Le nom d'un VLAN dépasse [`MAX_SHORT_TEXT`] caractères.
    VlanNameTooLong,
    /// Un VLAN a plus de [`MAX_SUBNETS`] sous-réseaux.
    TooManySubnets,
    /// Un sous-réseau dépasse [`MAX_SHORT_TEXT`] caractères.
    SubnetTooLong,
    /// Un texte noté d'un équipement dépasse sa borne.
    DetailTooLong {
        /// Ses caractères, au plus.
        most: usize,
    },
    /// Un bout du câble ne dit pas son port, ou l'a perdu : ses VLAN n'ont pas où s'écrire.
    NoPort {
        /// À quel bout.
        side: Side,
    },
    /// Le port est déjà dans un agrégat.
    InBundle {
        /// Son nom.
        port: String,
        /// Le nom de l'agrégat.
        bundle: String,
        /// Celui de leur équipement.
        device: String,
    },
    /// Un agrégat a [`MIN_MEMBERS`] ports au moins.
    TooFewMembers,
    /// Un agrégat a [`kyf_model::MAX_MEMBERS`] ports au plus.
    TooManyMembers,
    /// Un agrégat doit avoir un nom.
    EmptyBundleName,
    /// Le nom d'un agrégat dépasse [`MAX_SHORT_TEXT`] caractères.
    BundleNameTooLong,
    /// L'équipement a déjà un agrégat de ce nom.
    BundleNameTaken {
        /// Le nom de l'équipement.
        device: String,
        /// Le nom voulu.
        name: String,
    },
    /// Ce port n'entre dans aucun agrégat.
    NotBundled {
        /// Son nom.
        port: String,
        /// Pourquoi.
        block: PortBlock,
    },
    /// Des câbles à réunir ne relient pas les deux mêmes équipements.
    LinksApart,
    /// Le schéma ne déclare pas ce VLAN.
    UnknownVlan(VlanId),
    /// Un schéma déclare [`kyf_model::MAX_VLANS`] VLAN au plus.
    TooManyVlans,
    /// Trop peu d'équipements choisis pour les ranger.
    TooFew {
        /// Combien il en faut, au moins.
        least: usize,
    },
    /// Deux équipements se toucheraient.
    Touching {
        /// Leurs noms.
        devices: [String; 2],
    },
    /// Des équipements verrouillés ne sont pas sur la même ligne, ou la même colonne.
    LockedApart {
        /// L'alignement demandé.
        how: Arrange,
        /// Leurs noms.
        devices: Vec<String>,
    },
    /// Des équipements verrouillés sont entre les deux du bout : ils ne peuvent pas s'écarter.
    LockedBetween {
        /// Leurs noms.
        devices: Vec<String>,
    },
    /// Aucune page n'a ce rang.
    UnknownPage(usize),
    /// Un schéma garde au moins une page.
    LastPage,
    /// Le nom d'une page dépasse [`MAX_PAGE_NAME`] caractères.
    PageNameTooLong,
    /// Le nom d'une zone dépasse [`MAX_AREA_NAME`] caractères.
    AreaNameTooLong,
    /// Le texte d'une note dépasse [`MAX_NOTE`] caractères.
    NoteTooLong {
        /// Combien il en a.
        count: usize,
    },
    /// Un schéma garde [`kyf_model::MAX_IGNORED`] points ignorés au plus.
    TooManyIgnored,
    /// Une relation va d'un équipement à un autre.
    SelfRelation,
    /// La même est déjà notée : même sorte, même nom, et même sens si la sorte en a un.
    RelationTaken(Box<Related>),
    /// Le nom d'une relation dépasse [`MAX_RELATION_NAME`] caractères.
    RelationNameTooLong,
}

impl Refusal {
    /// Code stable, à traduire par l'interface.
    pub fn code(&self) -> &'static str {
        match self {
            Self::UnknownObject(_) => "EDT-001",
            Self::InvalidShift => "EDT-002",
            Self::UnknownKind(_) => "EDT-003",
            Self::TooMany { .. } => "EDT-004",
            Self::EmptyName => "EDT-005",
            Self::NameTooLong => "EDT-006",
            Self::SamePort => "EDT-007",
            Self::SameDevice => "EDT-008",
            Self::UnknownPort { .. } => "EDT-009",
            Self::PortBlocked { block, .. } => match block {
                PortBlock::Taken => "EDT-010",
                PortBlock::InAggregate(_) => "EDT-011",
                PortBlock::Radio => "EDT-012",
                PortBlock::Logical => "EDT-013",
                PortBlock::OnOtherPage => "EDT-014",
                PortBlock::Bundled(_) => "EDT-015",
                PortBlock::OtherEnd => "EDT-016",
            },
            Self::NoPlug => "EDT-017",
            Self::AddressTooLong => "EDT-020",
            Self::AddressTaken { .. } => "EDT-021",
            Self::EmptyPortName => "EDT-022",
            Self::PortNameTooLong => "EDT-023",
            Self::NoPort { .. } => "EDT-024",
            Self::TooFew { .. } => "EDT-025",
            Self::Touching { .. } => "EDT-026",
            Self::LockedApart { .. } => "EDT-027",
            Self::LockedBetween { .. } => "EDT-028",
            Self::PortInUse { .. } => "EDT-029",
            Self::VlanNameTooLong => "EDT-030",
            Self::InBundle { .. } => "EDT-031",
            Self::TooFewMembers => "EDT-032",
            Self::TooManyMembers => "EDT-033",
            Self::EmptyBundleName => "EDT-034",
            Self::BundleNameTooLong => "EDT-035",
            Self::BundleNameTaken { .. } => "EDT-036",
            Self::NotBundled { .. } => "EDT-037",
            Self::LinksApart => "EDT-038",
            Self::UnknownVlan(_) => "EDT-039",
            Self::TooManyVlans => "EDT-040",
            Self::UnknownPage(_) => "EDT-041",
            Self::LastPage => "EDT-042",
            Self::PageNameTooLong => "EDT-043",
            Self::DetailTooLong { .. } => "EDT-044",
            Self::AreaNameTooLong => "EDT-045",
            Self::NoteTooLong { .. } => "EDT-046",
            Self::TooManyIgnored => "EDT-050",
            Self::SelfRelation => "EDT-055",
            Self::RelationTaken(_) => "EDT-056",
            Self::RelationNameTooLong => "EDT-057",
            Self::TooManySubnets => "EDT-058",
            Self::SubnetTooLong => "EDT-059",
        }
    }
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownObject(id) => write!(f, "{} : {id} n'est pas dans le schéma", self.code()),
            Self::InvalidShift => write!(f, "{} : décalage ou place illisible", self.code()),
            Self::UnknownKind(kind) => write!(f, "{} : type inconnu, {kind}", self.code()),
            Self::TooMany { what, most } => write!(f, "{} : plus de {most} {what}", self.code()),
            Self::EmptyName => write!(f, "{} : nom vide", self.code()),
            Self::NameTooLong => write!(f, "{} : nom de plus de {MAX_NAME} caractères", self.code()),
            Self::SamePort => write!(f, "{} : un port relié à lui-même", self.code()),
            Self::SameDevice => write!(f, "{} : un équipement relié à lui-même", self.code()),
            Self::UnknownPort { device, port } => {
                write!(f, "{} : {device} n'a pas de port {port}", self.code())
            }
            Self::NoPlug => write!(f, "{} : type sans port à brancher", self.code()),
            Self::PortBlocked { port, block, .. } => {
                let why = match block {
                    PortBlock::Taken => "déjà un câble",
                    PortBlock::InAggregate(_) => "agrégat déjà câblé",
                    PortBlock::Radio => "port radio",
                    PortBlock::Logical => "interface logique",
                    PortBlock::OnOtherPage => "câblé sur une autre page",
                    PortBlock::Bundled(_) => "dans un agrégat",
                    PortBlock::OtherEnd => "l'autre bout du même câble",
                };
                write!(f, "{} : port {port}, {why}", self.code())
            }
            Self::AddressTooLong => {
                write!(
                    f,
                    "{} : adresse de plus de {MAX_SHORT_TEXT} caractères",
                    self.code()
                )
            }
            Self::AddressTaken { port } => match port {
                Some(port) => write!(f, "{} : port {port}, déjà une adresse", self.code()),
                None => write!(f, "{} : déjà une adresse de gestion", self.code()),
            },
            Self::EmptyPortName => write!(f, "{} : nom de port vide", self.code()),
            Self::PortNameTooLong => {
                write!(
                    f,
                    "{} : nom de port de plus de {MAX_SHORT_TEXT} caractères",
                    self.code()
                )
            }
            Self::NoPort { .. } => write!(f, "{} : un bout du câble n'a pas de port", self.code()),
            Self::TooFew { least } => write!(f, "{} : moins de {least} équipements choisis", self.code()),
            Self::Touching { .. } => write!(f, "{} : deux équipements se toucheraient", self.code()),
            Self::LockedApart { .. } => write!(f, "{} : équipements verrouillés désalignés", self.code()),
            Self::LockedBetween { .. } => write!(f, "{} : équipements verrouillés au milieu", self.code()),
            Self::PortInUse { port, by } => {
                let why = match by {
                    PortUse::Cable(_) => "un câble",
                    PortUse::OtherPage => "un câble vers une autre page",
                    PortUse::Bundle(_) => "un agrégat",
                };
                write!(f, "{} : port {port}, retenu par {why}", self.code())
            }
            Self::InBundle { port, bundle, device } => write!(
                f,
                "{} : port {port} de {device}, déjà dans l'agrégat {bundle}",
                self.code()
            ),
            Self::TooFewMembers => write!(f, "{} : agrégat de moins de {MIN_MEMBERS} ports", self.code()),
            Self::TooManyMembers => {
                write!(f, "{} : agrégat de plus de {MAX_MEMBERS} ports", self.code())
            }
            Self::EmptyBundleName => write!(f, "{} : nom d'agrégat vide", self.code()),
            Self::BundleNameTooLong => {
                write!(
                    f,
                    "{} : nom d'agrégat de plus de {MAX_SHORT_TEXT} caractères",
                    self.code()
                )
            }
            Self::BundleNameTaken { device, name } => {
                write!(f, "{} : {device} a déjà un agrégat {name}", self.code())
            }
            Self::NotBundled { port, .. } => {
                write!(f, "{} : port {port}, hors de tout agrégat", self.code())
            }
            Self::LinksApart => write!(f, "{} : câbles entre des équipements différents", self.code()),
            Self::UnknownVlan(number) => write!(f, "{} : VLAN {number} pas déclaré", self.code()),
            Self::TooManyVlans => write!(f, "{} : plus de {MAX_VLANS} VLAN", self.code()),
            Self::TooManyIgnored => write!(f, "{} : plus de {MAX_IGNORED} points ignorés", self.code()),
            Self::SelfRelation => write!(f, "{} : une relation vers soi-même", self.code()),
            Self::RelationTaken(own) => write!(f, "{} : déjà notée, {}", self.code(), own.id),
            Self::RelationNameTooLong => {
                write!(
                    f,
                    "{} : nom de relation de plus de {MAX_RELATION_NAME} caractères",
                    self.code()
                )
            }
            Self::DetailTooLong { most } => write!(f, "{} : texte de plus de {most} caractères", self.code()),
            Self::TooManySubnets => write!(f, "{} : plus de {MAX_SUBNETS} sous-réseaux", self.code()),
            Self::SubnetTooLong => write!(
                f,
                "{} : sous-réseau de plus de {MAX_SHORT_TEXT} caractères",
                self.code()
            ),
            Self::VlanNameTooLong => {
                write!(
                    f,
                    "{} : nom de VLAN de plus de {MAX_SHORT_TEXT} caractères",
                    self.code()
                )
            }
            Self::UnknownPage(page) => write!(f, "{} : aucune page de rang {page}", self.code()),
            Self::LastPage => write!(f, "{} : la dernière page", self.code()),
            Self::PageNameTooLong => {
                write!(
                    f,
                    "{} : nom de page de plus de {MAX_PAGE_NAME} caractères",
                    self.code()
                )
            }
            Self::AreaNameTooLong => {
                write!(
                    f,
                    "{} : nom de zone de plus de {MAX_AREA_NAME} caractères",
                    self.code()
                )
            }
            Self::NoteTooLong { .. } => {
                write!(f, "{} : note de plus de {MAX_NOTE} caractères", self.code())
            }
        }
    }
}

impl std::error::Error for Refusal {}

/// Ce que ferait cette commande. Le document ne change pas ; le même tirage donne le même résultat.
///
/// # Errors
/// Une commande impossible, entière : elle ne se fait jamais à moitié.
pub fn plan(document: &Document, command: &Command, ids: &mut Ids) -> Result<Transaction, Refusal> {
    match command {
        Command::Move { objects, by } => shift::plan(document, &chosen(document, objects)?, *by),
        Command::Arrange { objects, how } => arrange::plan(document, &chosen(document, objects)?, *how),
        Command::Place {
            page,
            places,
            areas,
            notes,
            shape,
        } => {
            let mut done = place::plan(document, page.as_ref(), places, areas, notes)?;
            if let Some(shape) = shape {
                done.patch.settings = view::plan(document, ViewSetting::Shape(*shape)).patch.settings;
            }
            Ok(done)
        }
        Command::Delete { objects } => Ok(delete::plan(document, &chosen(document, objects)?)),
        Command::Add { kind, at } => add::plan(document, kind, *at, ids),
        Command::Attach { kind, at, from } => attach::plan(document, kind, *at, from, ids),
        Command::Paste { clip, by } => paste::plan(document, clip, *by, ids),
        Command::Duplicate { objects } => {
            // Compté avant de copier : un refus ne coûte rien.
            let chosen = chosen(document, objects)?;
            let devices = chosen.iter().filter(|id| document.rank(id).is_some()).count();
            add::room(document, &[(Counted::Devices, devices)])?;
            match Clip::copy(document, objects)? {
                Some(clip) => paste::plan(document, &clip, clip.beside(document), ids),
                None => Ok(Transaction::default()),
            }
        }
        Command::Rename { device, name } => rename::plan(document, device, name),
        Command::Connect { a, b, medium } => connect::plan(document, a, b, *medium, ids),
        Command::Reconnect { link, side, to } => connect::move_end(document, link, *side, to, ids),
        Command::ChangePort { link, side, port } => connect::change_port(document, link, *side, port, ids),
        Command::SetLink { objects, setting } => {
            Ok(setting::plan(document, &chosen(document, objects)?, *setting))
        }
        Command::SetDevice { objects, setting } => {
            Ok(device::plan(document, &chosen(document, objects)?, *setting))
        }
        Command::SetDetail { objects, detail } => detail::plan(document, &chosen(document, objects)?, detail),
        Command::Relate { a, b, kind, name } => relation::add(document, [a, b], *kind, name, ids),
        Command::SetRelation { relation, setting } => relation::set(document, relation, setting),
        Command::Areas(command) => areas::plan(document, command, ids),
        Command::Notes(command) => notes::plan(document, command, ids),
        Command::SetView(setting) => Ok(view::plan(document, *setting)),
        Command::SetIgnored(points) => ignore::plan(document, points),
        Command::Pages(command) => pages::plan(document, command, ids),
        Command::SetAddress {
            device,
            port,
            address,
        } => device::set_address(document, device, port.as_ref(), address),
        Command::MoveAddress { device, from, to } => {
            device::move_address(document, device, from.as_ref(), to.as_ref())
        }
        Command::RenamePort { device, port, name } => port::rename(document, device, port, name),
        Command::SetPorts {
            device,
            ports,
            setting,
        } => port::plan(document, device, ports, setting),
        Command::AddPort { device } => port::add(document, device, ids),
        Command::RemovePort { device, port } => port::remove(document, device, port),
        Command::DeclareVlan { number, name, color } => view::declare(document, *number, name, *color, ids),
        Command::DeclareVlans { vlans } => view::declare_all(document, vlans, ids),
        Command::SetVlan { number, change } => view::set_vlan(document, *number, change),
        Command::RemoveVlan { number } => Ok(view::remove_vlan(document, *number)),
        Command::Bundle { ends, lacp } => bundle::create(document, ends, *lacp, ids),
        Command::SetLacp { bundle, lacp } => bundle::negotiate(document, bundle, *lacp),
        Command::RenameBundle { bundle, name } => bundle::rename(document, bundle, name),
        Command::SetMembers { bundle, ports } => bundle::set_members(document, bundle, ports),
        Command::Unbundle { bundle } => bundle::undo(document, bundle),
        Command::SetVoice { ends, voice } => voice::plan(document, ends, *voice),
        Command::SetLinkVlans { objects, setting } => {
            port::set_link_vlans(document, &chosen(document, objects)?, setting)
        }
    }
}

/// Un équipement et son rang.
fn device<'a>(document: &'a Document, id: &ObjectId) -> Result<(usize, &'a Device), Refusal> {
    let rank = document.rank(id);
    let found = rank.and_then(|rank| Some((rank, document.devices().get(rank)?)));
    found.ok_or_else(|| Refusal::UnknownObject(id.clone()))
}

/// Les objets choisis. Tous doivent être des équipements, des câbles, des relations, des zones ou des notes du document.
fn chosen<'a>(document: &Document, objects: &'a [ObjectId]) -> Result<HashSet<&'a ObjectId>, Refusal> {
    let chosen: HashSet<&ObjectId> = objects.iter().collect();
    let mut others: HashSet<&ObjectId> = chosen.iter().copied().collect();
    others.retain(|id| document.rank(id).is_none());
    if !others.is_empty() {
        let links = document.links().iter().map(|link| &link.id);
        let areas = document.areas().iter().map(|area| &area.id);
        let notes = document.notes().iter().map(|note| &note.id);
        for id in links.chain(areas).chain(notes) {
            others.remove(id);
        }
    }
    if !others.is_empty() {
        for relation in document.relations() {
            others.remove(&relation.id);
        }
    }
    // Le premier dans l'ordre donné, pour que le refus soit toujours le même.
    match objects.iter().find(|id| others.contains(id)) {
        Some(id) => Err(Refusal::UnknownObject(id.clone())),
        None => Ok(chosen),
    }
}

#[cfg(test)]
mod tests;
