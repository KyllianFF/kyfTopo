//! Écrire un schéma pour le rouvrir dans kyfRev : tout le schéma, avec toutes ses pages.
//!
//! Le fichier ne contient que ce que [`crate::kyfrev`] sait relire, avec les mots des fichiers que kyfRev a écrits. **kyfRev lui-même n'a
//! encore ouvert aucun de ces fichiers.** Ce qui n'y a pas de place se compte dans [`Export::left`], et ce qui passe une limite de kyfRev est
//! refusé : rien ne se coupe en silence.

mod file;

use crate::kyfrev::RELATIONS;
use crate::to_drawio::medium_word;
use file::{File, Number};
use kyf_model::{
    Aggregate, Area, AreaKind, AreaShape, CableShape, Criticality, Device, DeviceDetails, DeviceSize,
    Document, End, Interface, Lacp, Landing, LineStyle, Link, MAX_COORDINATE, MAX_DETAIL, MAX_LONG_DETAIL,
    MAX_RELATION_NAME, MAX_SHORT_TEXT, Member, Note, NoteKind, ObjectId, PortKind, PortMode, PortNature,
    PortRole, PortVlans, Position, Relation, RelationKind, Status, USAGES, View, Vlan, VlanLabels, one_line,
};
use std::collections::HashSet;
use std::fmt;
use std::io;

/// Ce que kyfRev accepte dans un fichier, en octets.
pub const MAX_BYTES: usize = 8 * 1024 * 1024;
/// Les ports d'un groupe dans kyfRev. Une pile en a au moins un par membre, tout autre équipement au moins un.
pub const MAX_PORTS: usize = 256;

/// Un schéma écrit. `Debug` ne montre que sa taille : un journal ne doit rien citer du schéma.
#[derive(Clone)]
pub struct Export {
    /// Le fichier `.json`.
    pub text: String,
    /// Ce qui n'y est pas, et combien. Vide : tout y est.
    pub left: Vec<(Left, usize)>,
}

impl fmt::Debug for Export {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut shown = f.debug_struct("Export");
        shown.field("bytes", &self.text.len());
        shown.field("left", &self.left).finish()
    }
}

/// Une sorte de contenu que le fichier de kyfRev ne porte pas, ou pas telle quelle.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Left {
    /// Une relation d'un équipement vers lui-même, ou d'une sorte dont le mot de kyfRev n'est pas connu.
    Relation,
    /// Une relation dont kyfRev n'a pas le mot, mais un mot proche : elle y devient un flux.
    NearRelation,
    /// Un tracé de relation, sur une autre page que la première où elle se dessine.
    RelationRoute,
    /// Un groupe d'objets, qui se choisissent ensemble.
    Grouping,
    /// Une forme, une flèche ou une image.
    Drawing,
    /// Une note sans texte.
    EmptyNote,
    /// Une zone dont un coin sort du plan de kyfRev.
    FarArea,
    /// Un câble d'un équipement vers lui-même, sans point de passage.
    LoopCable,
    /// Un agrégat dont aucun port n'existe.
    EmptyAggregate,
    /// Un champ nommé par l'utilisateur, de même nom qu'un autre ou sans valeur.
    Property,
    /// Un équipement sans nom : kyfRev lui en donne un.
    Nameless,
    /// Un point que la revue ne montre plus.
    IgnoredPoint,
}

/// Pourquoi un schéma ne s'écrit pas pour kyfRev. Rien n'est coupé à sa place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// Des équipements ont trop de ports.
    Ports {
        /// Le premier.
        name: String,
        /// Combien il en a.
        ports: usize,
        /// Combien il pourrait en avoir.
        most: usize,
        /// Combien d'équipements sont dans ce cas.
        devices: usize,
    },
    /// Des textes sont trop longs.
    Texts {
        /// Combien.
        texts: usize,
        /// Combien de caractères a le plus long.
        longest: usize,
        /// Combien il pourrait en avoir.
        most: usize,
    },
    /// Le fichier passerait [`MAX_BYTES`].
    TooLarge {
        /// Sa taille, en octets.
        bytes: usize,
    },
}

impl Refusal {
    /// Code stable, à traduire par l'interface.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Ports { .. } => "XCH-022",
            Self::Texts { .. } => "XCH-023",
            Self::TooLarge { .. } => "XCH-024",
        }
    }
}

/// Ne dit pas le nom de l'équipement : ce message peut aller dans un journal.
impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let code = self.code();
        match self {
            Self::Ports {
                ports, most, devices, ..
            } => {
                write!(
                    f,
                    "{code} : {devices} équipements ont trop de ports pour kyfRev ({ports} sur {most})"
                )
            }
            Self::Texts { texts, longest, most } => {
                write!(
                    f,
                    "{code} : {texts} textes trop longs pour kyfRev ({longest} caractères sur {most})"
                )
            }
            Self::TooLarge { bytes } => {
                write!(
                    f,
                    "{code} : le fichier serait trop gros pour kyfRev ({bytes} octets sur {MAX_BYTES})"
                )
            }
        }
    }
}

impl std::error::Error for Refusal {}

/// Écrit tout le schéma, avec toutes ses pages.
///
/// # Errors
/// Voir [`Refusal`].
pub fn write(document: &Document) -> Result<Export, Refusal> {
    has_few_ports(document)?;
    let document = document.explicit();
    let mut writer = Writer::new(&document);
    let file = writer.file();
    writer.lengths.check()?;
    let mut bounded = Bounded::default();
    let written = serde_json::to_writer_pretty(&mut bounded, &file);
    let text = String::from_utf8(bounded.bytes)
        .ok()
        .filter(|_| written.is_ok() && bounded.total <= MAX_BYTES);
    let text = text.ok_or(Refusal::TooLarge { bytes: bounded.total })?;
    Ok(Export {
        text,
        left: writer.left,
    })
}

/// Écrit en mémoire, sans rien garder de ce qui passe [`MAX_BYTES`], et compte tout.
#[derive(Default)]
struct Bounded {
    bytes: Vec<u8>,
    total: usize,
}

impl io::Write for Bounded {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.total += bytes.len();
        if self.total <= MAX_BYTES {
            self.bytes.extend_from_slice(bytes);
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn has_few_ports(document: &Document) -> Result<(), Refusal> {
    let most = |device: &Device| {
        let members = device.details.as_ref().map_or(0, |details| details.members.len());
        MAX_PORTS * members.max(1)
    };
    let mut wrong = document
        .devices()
        .iter()
        .filter(|device| device.interfaces.len() > most(device));
    let Some(first) = wrong.next() else { return Ok(()) };
    Err(Refusal::Ports {
        name: one_line(&first.name),
        ports: first.interfaces.len(),
        most: most(first),
        devices: 1 + wrong.count(),
    })
}

/// Les textes trop longs.
#[derive(Default)]
struct Lengths {
    texts: usize,
    longest: usize,
    most: usize,
}

impl Lengths {
    /// Le texte, tel quel. Il est compté s'il passe `most` caractères.
    fn bounded(&mut self, text: String, most: usize) -> String {
        if text.len() > most {
            let length = text.chars().count();
            if length > most {
                self.texts += 1;
                if length > self.longest {
                    (self.longest, self.most) = (length, most);
                }
            }
        }
        text
    }

    /// Un texte court, sur une ligne.
    fn line(&mut self, text: &str) -> String {
        self.bounded(one_line(text), MAX_DETAIL)
    }

    /// Un texte long, avec ses lignes.
    fn long(&mut self, text: &str) -> String {
        self.bounded(text.to_owned(), MAX_LONG_DETAIL)
    }

    fn check(&self) -> Result<(), Refusal> {
        if self.texts == 0 {
            return Ok(());
        }
        Err(Refusal::Texts {
            texts: self.texts,
            longest: self.longest,
            most: self.most,
        })
    }
}

/// Ce qu'un schéma y perd, sans l'écrire.
pub fn left(document: &Document) -> Vec<(Left, usize)> {
    let document = document.explicit();
    let mut writer = Writer::new(&document);
    writer.file();
    writer.left
}

/// Vrai si cette note s'y écrit.
pub fn has_note(note: &Note) -> bool {
    shape(note.kind).is_some() && !is_empty(note)
}

/// Vrai si cette relation s'y écrit.
pub fn has_relation(relation: &Relation) -> bool {
    genre(relation).is_some()
}

/// Une sauvegarde et une surveillance sont des échanges : kyfRev ne sait dire que cela.
fn nearest(kind: RelationKind) -> RelationKind {
    match kind {
        RelationKind::Backup | RelationKind::Monitoring => RelationKind::DataFlow,
        kind => kind,
    }
}

/// Le mot de kyfRev. `None` s'il n'est pas connu, ou si rien ne la dessinerait.
fn genre(relation: &Relation) -> Option<&'static str> {
    let own = RELATIONS.iter().find(|(_, kind)| *kind == nearest(relation.kind));
    own.filter(|_| relation.a != relation.b).map(|(word, _)| *word)
}

/// La forme d'une note. `None` : un dessin, que ce format ne porte pas.
fn shape(kind: NoteKind) -> Option<&'static str> {
    match kind {
        NoteKind::Text => Some("texte"),
        NoteKind::Note => Some("note"),
        NoteKind::Info => Some("info"),
        NoteKind::Warning => Some("attention"),
        NoteKind::Routing => Some("routage"),
        NoteKind::Rectangle
        | NoteKind::Ellipse
        | NoteKind::Cloud
        | NoteKind::Cylinder
        | NoteKind::Arrow
        | NoteKind::Image => None,
    }
}

fn is_empty(note: &Note) -> bool {
    note.text.lines().all(|line| one_line(line).is_empty())
}

struct Writer<'d> {
    document: &'d Document,
    /// Vrai dès deux pages : chaque objet dit alors la sienne.
    has_pages: bool,
    lengths: Lengths,
    left: Vec<(Left, usize)>,
}

fn id(id: &ObjectId) -> String {
    id.as_str().to_owned()
}

fn place(position: Position) -> file::Place {
    file::Place {
        x: Number(position.x),
        y: Number(position.y),
    }
}

impl<'d> Writer<'d> {
    fn new(document: &'d Document) -> Self {
        Self {
            document,
            has_pages: document.page_count() > 1,
            lengths: Lengths::default(),
            left: Vec::new(),
        }
    }

    fn leave(&mut self, what: Left, count: usize) {
        if count == 0 {
            return;
        }
        match self.left.iter_mut().find(|(known, _)| *known == what) {
            Some((_, total)) => *total += count,
            None => {
                self.left.push((what, count));
                self.left.sort_unstable();
            }
        }
    }

    /// La page d'un objet, s'il y en a plusieurs.
    fn page(&self, page: Option<&ObjectId>) -> Option<String> {
        page.filter(|_| self.has_pages).map(id)
    }

    /// Le plus petit numéro de format qui suffit.
    fn format(&self) -> u8 {
        let is_shared = self
            .document
            .devices()
            .iter()
            .any(|device| !device.elsewhere.is_empty());
        match (self.has_pages, is_shared) {
            (true, true) => 4,
            (true, false) => 3,
            _ => 2,
        }
    }

    fn file(&mut self) -> File {
        let document = self.document;
        self.leave(Left::IgnoredPoint, document.ignored().len());
        let groups = document.devices().iter().map(|device| &device.group);
        let groups = groups.chain(document.areas().iter().map(|area| &area.group));
        let groups = groups.chain(document.notes().iter().map(|note| &note.group));
        self.leave(Left::Grouping, groups.flatten().collect::<HashSet<_>>().len());
        let pages = document.pages().iter().filter(|_| self.has_pages);
        let pages = pages.map(|page| file::Page {
            id: id(&page.id),
            nom: one_line(&page.name),
        });
        let pages = pages.collect();
        let cabling = document.cabling();
        let (vue, affichage) = display(document);
        File {
            format: self.format(),
            id: "",
            titre: self.lengths.line(document.title()),
            description: self.lengths.long(document.description()),
            pages,
            modeles: [],
            equipements: document
                .devices()
                .iter()
                .map(|device| self.device(device))
                .collect(),
            liens: document
                .links()
                .iter()
                .filter_map(|link| self.link(link))
                .collect(),
            relations: document
                .relations()
                .iter()
                .filter_map(|own| self.relation(own))
                .collect(),
            vlans: document.vlans().iter().map(|vlan| self.vlan(vlan)).collect(),
            agregats: document
                .aggregates()
                .iter()
                .filter_map(|one| self.aggregate(one))
                .collect(),
            groupes: document
                .areas()
                .iter()
                .filter_map(|area| self.area(area))
                .collect(),
            annotations: document
                .notes()
                .iter()
                .filter_map(|note| self.note(note))
                .collect(),
            ensembles: [],
            vue,
            angled: cabling.shape == CableShape::Angled,
            curved: cabling.shape == CableShape::Curved,
            combed: cabling.combed,
            affichage,
        }
    }

    fn device(&mut self, device: &Device) -> file::Device {
        let nothing = DeviceDetails::default();
        let own = device.details.as_deref().unwrap_or(&nothing);
        let nom = self.lengths.line(&device.name);
        self.leave(Left::Nameless, usize::from(nom.is_empty()));
        let elsewhere = device.elsewhere.iter().map(|presence| file::Presence {
            page: id(&presence.page),
            position: place(presence.position),
        });
        let address = device
            .address
            .as_deref()
            .map(|address| self.lengths.line(address));
        let gestion = address.filter(|address| !address.is_empty());
        let proprietes = self.properties(own);
        let membres = self.members(&own.members);
        let interfaces = device.interfaces.iter().enumerate();
        let interfaces = interfaces.map(|(rank, port)| self.port(rank + 1, port)).collect();
        let lengths = &mut self.lengths;
        let notes = lengths.long(&own.notes);
        let description = lengths.long(&own.description);
        let tags = own.tags.iter().map(|tag| lengths.line(tag)).collect();
        let mut line = |text: &str| lengths.line(text);
        file::Device {
            id: id(&device.id),
            kind: device.kind.to_string(),
            nom,
            hostname: line(&own.hostname),
            description,
            fabricant: line(&own.vendor),
            reference: line(&own.model),
            serie: line(&own.serial),
            inventaire: line(&own.asset_tag),
            role: line(&own.role),
            site: line(&own.site),
            salle: line(&own.room),
            baie: line(&own.rack),
            rack_unit: line(&own.rack_unit),
            statut: status(own.status),
            criticite: own.criticality.map(|one| match one {
                Criticality::Normal => "normale",
                Criticality::Important => "importante",
                Criticality::Critical => "critique",
            }),
            systeme: line(&own.system),
            contact: line(&own.contact),
            tags,
            notes,
            documentation: line(&own.documentation),
            garantie: line(&own.warranty),
            gestion: gestion.map(|adresse| file::Management { adresse }),
            passerelle: line(&own.gateway),
            dns: line(&own.dns),
            vrf: line(&own.vrf),
            proprietes,
            membres,
            interfaces,
            page: self.page(device.page.as_ref()),
            position: place(device.position),
            taille: match device.size {
                DeviceSize::Small => Some("petit"),
                DeviceSize::Normal => None,
                DeviceSize::Large => Some("grand"),
            },
            verrou: device.locked,
            ailleurs: elsewhere.collect(),
        }
    }

    /// kyfRev range ces champs par leur nom : deux du même nom n'y tiennent pas, ni un champ vide.
    fn properties(&mut self, own: &DeviceDetails) -> file::Properties {
        let mut seen = HashSet::new();
        let mut kept = Vec::new();
        for property in &own.properties {
            let (name, value) = (
                self.lengths.line(&property.name),
                self.lengths.line(&property.value),
            );
            if !name.is_empty() && !value.is_empty() && seen.insert(name.clone()) {
                kept.push((name, value));
            } else {
                self.leave(Left::Property, 1);
            }
        }
        file::Properties(kept)
    }

    /// Comme kyfRev, un membre d'office pour ce qui n'est pas une pile.
    fn members(&mut self, members: &[Member]) -> Vec<file::Member> {
        let alone = [Member::default()];
        let members = if members.is_empty() { &alone } else { members };
        let members = members.iter().enumerate().map(|(rank, member)| file::Member {
            numero: rank + 1,
            nom: self.lengths.line(&member.name),
            modele: self.lengths.line(&member.model),
            serie: self.lengths.line(&member.serial),
            groupes: [],
        });
        members.collect()
    }

    fn port(&mut self, number: usize, port: &Interface) -> file::Port {
        let own = port.details.as_deref();
        let more = own.map_or(&[][..], |own| &own.more_addresses);
        let addresses = port.address.iter().chain(more);
        let adresses = addresses.map(|text| address(self.lengths.line(text))).collect();
        let lengths = &mut self.lengths;
        let mut line = |text: Option<&String>| text.map_or_else(String::new, |text| lengths.line(text));
        let description = line(own.map(|own| &own.description));
        let poe = line(own.map(|own| &own.poe));
        let macs = own.map_or(&[][..], |own| &own.macs);
        file::Port {
            id: id(&port.id),
            nom: line(Some(&port.name)),
            numero: number,
            genre: match port.kind {
                PortKind::Copper => "cuivre",
                PortKind::Fiber => "fibre",
                PortKind::Radio => "radio",
                PortKind::Virtual => "virtuel",
                PortKind::Console => "console",
                PortKind::Storage => "stockage",
                PortKind::Usb => "usb",
                PortKind::Other => "autre",
            },
            nature: match port.nature {
                PortNature::Physical => "physique",
                PortNature::SubInterface => "sous-interface",
                PortNature::Vlan => "vlan",
                PortNature::Virtual => "virtuelle",
                PortNature::Loopback => "boucle",
            },
            role: port.role.map(|role| match role {
                PortRole::Access => "acces",
                PortRole::Uplink => "uplink",
                PortRole::Management => "gestion",
                PortRole::Wan => "wan",
                PortRole::Lan => "lan",
                PortRole::Storage => "stockage",
                PortRole::Console => "console",
            }),
            admin: if port.disabled { "desactive" } else { "actif" },
            vitesse: port.speed.map(kyf_model::Speed::mbits),
            vlan: port.vlans.as_ref().map(port_vlans),
            description,
            poe,
            parent: own.and_then(|own| own.parent.as_ref()).map(id),
            macs: macs.iter().map(|mac| line(Some(mac))).collect(),
            adresses,
            shared: port.shared,
        }
    }

    fn relation(&mut self, own: &Relation) -> Option<file::Relation> {
        let Some(genre) = genre(own) else {
            self.leave(Left::Relation, 1);
            return None;
        };
        self.leave(Left::NearRelation, usize::from(nearest(own.kind) != own.kind));
        // Un fichier de kyfRev ne dit pas à quelle page sont ses points : ceux d'une autre que la première passeraient sur celle-là.
        let document = self.document;
        let pages = [&own.a, &own.b].map(|id| {
            let device = document.device(id);
            device.map_or_else(HashSet::new, |device| {
                document.pages_of(device).collect::<HashSet<_>>()
            })
        });
        let [a, b] = pages;
        let first = a.intersection(&b).min().copied();
        let is_first = first.is_none_or(|first| document.page_rank(own.page.as_ref()) == Some(first));
        let others = own.elsewhere.len() + usize::from(!is_first && !own.waypoints.is_empty());
        self.leave(Left::RelationRoute, others);
        let points: &[Position] = if is_first { &own.waypoints } else { &[] };
        Some(file::Relation {
            id: id(&own.id),
            genre,
            de: id(&own.a),
            vers: id(&own.b),
            nom: self.lengths.bounded(one_line(&own.name), MAX_RELATION_NAME),
            statut: status(own.status),
            proprietes: file::Properties::default(),
            points: points.iter().copied().map(place).collect(),
        })
    }

    fn link(&mut self, link: &Link) -> Option<file::Link> {
        let others = link.elsewhere.iter().map(|trace| &trace.waypoints);
        // kyfRev l'accepte, mais rien ne le dessine : à la relecture, il est laissé.
        if link.a.device == link.b.device && std::iter::once(&link.waypoints).chain(others).all(Vec::is_empty)
        {
            self.leave(Left::LoopCable, 1);
            return None;
        }
        let own = link.details.as_deref();
        let lengths = &mut self.lengths;
        let notes = own.map_or_else(String::new, |own| lengths.long(&own.notes));
        let mut line = |text: Option<&String>| text.map_or_else(String::new, |text| lengths.line(text));
        let elsewhere = link.elsewhere.iter().map(|trace| file::Trace {
            page: id(&trace.page),
            route: route(&trace.waypoints, trace.landing, trace.bend),
        });
        Some(file::Link {
            id: id(&link.id),
            nom: line(own.map(|own| &own.name)),
            a: end(&link.a),
            b: end(&link.b),
            support: medium_word(link.medium),
            medium: line(own.map(|own| &own.medium)),
            categorie: line(own.map(|own| &own.category)),
            technologie: line(own.map(|own| &own.technology)),
            debit: link.speed.map(kyf_model::Speed::mbits),
            length: own.and_then(|own| own.length).map(Number),
            statut: status(own.map_or(Status::Active, |own| own.status)),
            description: line(own.map(|own| &own.description)),
            notes,
            line: link.style.map(|style| match style {
                LineStyle::Dashed => "tirets",
                LineStyle::Dotted => "points",
            }),
            forme: link.shape.map(|shape| match shape {
                CableShape::Straight => "droite",
                CableShape::Angled => "coudee",
                CableShape::Curved => "courbe",
            }),
            libelles: link
                .shows_ports
                .map(|shows| if shows { "ports" } else { "aucun" }),
            // Une clé du format 4. Aux autres, le câble n'a qu'une page.
            page: self.page(link.page.as_ref()).filter(|_| self.format() == 4),
            route: route(&link.waypoints, link.landing, link.bend),
            ailleurs: elsewhere.collect(),
        })
    }

    fn aggregate(&mut self, aggregate: &Aggregate) -> Option<file::Aggregate> {
        let device = self.document.device(&aggregate.device);
        let ports = device.map_or(&[][..], |device| &device.interfaces);
        if !ports.iter().any(|port| aggregate.members.contains(&port.id)) {
            self.leave(Left::EmptyAggregate, 1);
            return None;
        }
        let (mode, lacp) = match aggregate.lacp {
            None => (None, None),
            Some(Lacp::Active) => (Some("lacp"), Some("actif")),
            Some(Lacp::Passive) => (Some("lacp"), Some("passif")),
            Some(Lacp::Static) => (Some("statique"), None),
        };
        Some(file::Aggregate {
            id: id(&aggregate.id),
            equipement: id(&aggregate.device),
            nom: self.lengths.line(&aggregate.name),
            membres: aggregate.members.iter().map(id).collect(),
            mode,
            lacp,
            vlan: aggregate.vlans.as_ref().map(port_vlans),
        })
    }

    fn vlan(&mut self, vlan: &Vlan) -> file::Vlan {
        let own = vlan.details.as_deref();
        let mut line = |text: &str| self.lengths.line(text);
        file::Vlan {
            id: id(&vlan.id),
            numero: vlan.number.number(),
            nom: line(&vlan.name),
            couleur: vlan.color.map(|color| color.to_string()),
            usage: own.map_or_else(String::new, |own| line(usage(&own.usage))),
            description: own.map_or_else(String::new, |own| line(&own.description)),
            subnets: own
                .map_or(&[][..], |own| &own.subnets)
                .iter()
                .map(|net| line(net))
                .collect(),
        }
    }

    fn area(&mut self, area: &Area) -> Option<file::Area> {
        let corner = Position {
            x: area.position.x - area.size.width / 2.0,
            y: area.position.y - area.size.height / 2.0,
        };
        if corner.x.abs().max(corner.y.abs()) > MAX_COORDINATE {
            self.leave(Left::FarArea, 1);
            return None;
        }
        Some(file::Area {
            id: id(&area.id),
            page: self.page(area.page.as_ref()),
            genre: match area.kind {
                AreaKind::Zone => "zone",
                AreaKind::Site => "site",
                AreaKind::Building => "batiment",
                AreaKind::Room => "salle",
                AreaKind::Group => "groupe",
            },
            nom: self.lengths.line(&area.name),
            forme: match area.shape {
                AreaShape::Rectangle => "rectangle",
                AreaShape::Rounded => "arrondi",
            },
            position: place(corner),
            largeur: Number(area.size.width),
            hauteur: Number(area.size.height),
            couleur: area.color.map(|color| color.to_string()),
            verrou: area.locked,
        })
    }

    fn note(&mut self, note: &Note) -> Option<file::Note> {
        let Some(forme) = shape(note.kind) else {
            self.leave(Left::Drawing, 1);
            return None;
        };
        if is_empty(note) {
            self.leave(Left::EmptyNote, 1);
            return None;
        }
        Some(file::Note {
            id: id(&note.id),
            page: self.page(note.page.as_ref()),
            forme,
            texte: self.lengths.long(&note.text),
            position: place(note.position),
            largeur: note.size.map(|size| Number(size.width)),
            hauteur: note.size.map(|size| Number(size.height)),
            angle: (note.angle != 0.0).then_some(Number(note.angle)),
            couleur: note.color.map(|color| color.to_string()),
        })
    }
}

/// La vue, et ce qui s'écrit sur le plan. Tout y est dit : kyfRev n'a rien à déduire de la vue.
fn display(document: &Document) -> (&'static str, file::Display) {
    let labels = document.labels();
    let vlans = match labels.vlans {
        VlanLabels::Hidden => Some(false),
        VlanLabels::All => Some(true),
        // Aucun mot ne le dit : c'est ce que kyfRev montre hors de la vue logique.
        VlanLabels::Modes => None,
    };
    let view = match document.view() {
        View::Logical if vlans.is_some() => "logique",
        View::Physical | View::Logical => "physique",
        View::Virtualization => "virtualisation",
        View::Storage => "stockage",
        View::Simple => "simplifiee",
    };
    let display = file::Display {
        ports: labels.ports,
        vlans,
        adresses: labels.addresses,
        bundle_speeds: labels.bundle_speeds,
        densite: if labels.compact { "epure" } else { "equilibre" },
    };
    (view, display)
}

fn status(status: Status) -> &'static str {
    match status {
        Status::Active => "actif",
        Status::Planned => "prevu",
        Status::Maintenance => "maintenance",
        Status::Down => "hors-service",
    }
}

/// L'usage d'un VLAN, avec le mot de kyfRev. Un autre se garde tel quel.
fn usage(usage: &str) -> &str {
    let words = [
        "serveurs",
        "utilisateurs",
        "voix",
        "wifi",
        "invites",
        "gestion",
        "stockage",
        "dmz",
        "securite",
        "interconnexion",
    ];
    let known = USAGES.iter().zip(words).find(|(own, _)| **own == usage);
    known.map_or(usage, |(_, word)| word)
}

/// `192.0.2.1/24` se coupe en deux, si cela se recolle à l'identique.
fn address(text: String) -> file::Address {
    let parts = text.split_once('/').and_then(|(own, prefix)| {
        let number: u8 = prefix.parse().ok()?;
        let fits = number <= 128 && number.to_string() == prefix && own.len() + 4 <= MAX_SHORT_TEXT;
        (fits && !own.is_empty() && own == own.trim_end()).then(|| (own.to_owned(), number))
    });
    match parts {
        Some((adresse, prefix)) => file::Address {
            adresse,
            prefixe: Some(prefix),
        },
        None => file::Address {
            adresse: text,
            prefixe: None,
        },
    }
}

fn port_vlans(own: &PortVlans) -> file::PortVlans {
    let untagged = own.untagged.map(kyf_model::VlanId::number);
    let is_access = own.mode == PortMode::Access;
    file::PortVlans {
        mode: match own.mode {
            PortMode::Access => "acces",
            PortMode::Trunk => "trunk",
            PortMode::Hybrid => "hybride",
        },
        acces: untagged.filter(|_| is_access),
        natif: untagged.filter(|_| !is_access),
        tagues: own.tagged.as_ref().map(ToString::to_string),
        voix: own.voice.map(kyf_model::VlanId::number),
    }
}

fn end(end: &End) -> file::End {
    file::End {
        equipement: id(&end.device),
        interface: end.interface.as_ref().map(id),
    }
}

fn route(waypoints: &[Position], landing: Option<Landing>, bend: Option<f64>) -> file::Route {
    file::Route {
        points: waypoints.iter().copied().map(place).collect(),
        palier: landing.map(|landing| match landing {
            Landing::Horizontal(at) => file::Landing {
                axe: "y",
                position: Number(at),
            },
            Landing::Vertical(at) => file::Landing {
                axe: "x",
                position: Number(at),
            },
        }),
        courbure: bend.map(Number),
    }
}

#[cfg(test)]
pub(crate) mod tests;
