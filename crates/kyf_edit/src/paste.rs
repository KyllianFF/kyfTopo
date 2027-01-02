//! Copier, coller, dupliquer.

use crate::add::{ROOM, STEP};
use crate::shift::{self, Carried};
use crate::{Counted, Ids, Refusal, Transaction, add};
use kyf_model::{
    Aggregate, Area, Device, DeviceDetails, Document, End, Interface, Link, MAX_NAME, Note, ObjectId,
    PortDetails, Position, Relation, noted, one_line, shorten,
};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// Tours de la recherche d'une place pour une copie double, au plus. Après, elle sort du rectangle de tout le schéma.
const TURNS: u32 = 100;
/// Ce que chaque collage de la même copie ajoute au précédent, à droite et en bas.
const PASTE_STEP: f64 = 28.0;
/// Ce que porte le nom d'une copie.
const COPY: &str = " copie";
/// Caractères gardés du nom d'origine : la suite tient toujours, numéro compris.
const MAX_BASE: usize = MAX_NAME - 12;

/// Vide laissé entre une zone et sa copie double, au moins.
const AREA_ROOM: Position = Position { x: 40.0, y: 40.0 };

/// Ce qui n'est qu'à une machine, et que sa copie ne reprend pas.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Unique {
    /// Un numéro de série, le sien ou celui d'un membre de sa pile.
    pub serial: bool,
    /// Un numéro d'inventaire.
    pub asset_tag: bool,
    /// Un nom d'hôte.
    pub hostname: bool,
    /// L'adresse MAC d'un port.
    pub mac: bool,
}

/// Une copie : des équipements, leurs câbles, leurs agrégats et leurs relations, des zones et des notes. Elle ne dépend plus du schéma
/// d'où elle vient, et ne cite rien qu'elle n'a pas.
#[derive(Clone, Debug, PartialEq)]
pub struct Clip {
    devices: Vec<Device>,
    links: Vec<Link>,
    aggregates: Vec<Aggregate>,
    relations: Vec<Relation>,
    areas: Vec<Area>,
    notes: Vec<Note>,
    left: Unique,
}

impl Clip {
    /// Copie les équipements choisis, les câbles et les relations dont les deux bouts le sont, et tous leurs agrégats, puis les zones et les
    /// notes choisies. Une zone se copie sans ce qu'elle contient. `None` s'il n'y a que des câbles ou des relations : la copie d'avant est
    /// à garder.
    ///
    /// Les adresses, le verrou et le groupe n'y sont pas : deux équipements à la même adresse seraient une erreur de réseau. Ni les
    /// numéros de série et d'inventaire, ni le nom d'hôte : la copie est une autre machine, du même modèle. Un port
    /// câblé sur une autre page y est libre : ce câble n'est pas copié. Les pages non plus : tout se colle sur la première, à la place
    /// et avec le tracé que chacun a sur la sienne. Pour copier une page, donner celle que rend [`Document::on_page`].
    ///
    /// # Errors
    /// Un objet inconnu.
    pub fn copy(document: &Document, objects: &[ObjectId]) -> Result<Option<Self>, Refusal> {
        let chosen = crate::chosen(document, objects)?;
        let mut left = Unique::default();
        let devices = document.devices().iter();
        let devices: Vec<Device> = devices
            .filter(|device| chosen.contains(&device.id))
            .inspect(|device| left.add(device))
            .map(|device| Device {
                address: None,
                locked: false,
                group: None,
                page: None,
                elsewhere: Vec::new(),
                details: device.details.as_ref().and_then(nameless),
                interfaces: device
                    .interfaces
                    .iter()
                    .map(|port| Interface {
                        address: None,
                        wired_elsewhere: false,
                        details: details(device, port),
                        ..port.clone()
                    })
                    .collect(),
                ..device.clone()
            })
            .collect();
        let areas = document.areas().iter().filter(|area| chosen.contains(&area.id));
        let areas = areas.map(|area| Area {
            locked: false,
            group: None,
            page: None,
            ..area.clone()
        });
        let areas: Vec<Area> = areas.collect();
        let notes = document.notes().iter().filter(|note| chosen.contains(&note.id));
        let notes = notes.map(|note| Note {
            group: None,
            page: None,
            ..note.clone()
        });
        let notes: Vec<Note> = notes.collect();
        if devices.is_empty() && areas.is_empty() && notes.is_empty() {
            return Ok(None);
        }
        // Un vieux fichier peut citer des interfaces absentes : la copie ne les cite plus.
        let ports: HashSet<(&ObjectId, &ObjectId)> = devices
            .iter()
            .flat_map(|device| device.interfaces.iter().map(|port| (&device.id, &port.id)))
            .collect();
        let end = |end: &End| End {
            device: end.device.clone(),
            interface: end
                .interface
                .clone()
                .filter(|port| ports.contains(&(&end.device, port))),
        };
        let links = document.links().iter();
        let links = links
            .filter(|link| chosen.contains(&link.a.device) && chosen.contains(&link.b.device))
            .map(|link| Link {
                a: end(&link.a),
                b: end(&link.b),
                page: None,
                elsewhere: Vec::new(),
                ..link.clone()
            });
        let aggregates = document.aggregates().iter();
        let aggregates = aggregates
            .filter(|aggregate| chosen.contains(&aggregate.device))
            .map(|aggregate| {
                let mut aggregate = aggregate.clone();
                let device = &aggregate.device;
                aggregate.members.retain(|port| ports.contains(&(device, port)));
                aggregate
            })
            .filter(|aggregate| !aggregate.members.is_empty());
        let relations = document.relations().iter();
        let relations = relations
            .filter(|own| chosen.contains(&own.a) && chosen.contains(&own.b))
            .map(|own| Relation {
                page: None,
                elsewhere: Vec::new(),
                ..own.clone()
            });
        let (links, aggregates) = (links.collect(), aggregates.collect());
        Ok(Some(Self {
            devices,
            links,
            aggregates,
            relations: relations.collect(),
            areas,
            notes,
            left,
        }))
    }

    /// Ce que les originaux avaient, et que la copie n'a pas.
    pub fn left(&self) -> Unique {
        self.left
    }

    /// Ses équipements, à leur place d'origine.
    pub fn devices(&self) -> &[Device] {
        &self.devices
    }

    /// Les relations copiées, sous leur identifiant d'origine. Une fois collées, elles arrivent toutes, dans cet ordre, après celles du schéma.
    pub fn relations(&self) -> impl Iterator<Item = &ObjectId> {
        self.relations.iter().map(|own| &own.id)
    }

    /// Le plus petit et le plus grand décalage qui la laissent dans le plan, sur chaque axe.
    pub fn range(&self) -> (Position, Position) {
        let far = |x| self.carried().reach(Position { x, y: x });
        (far(f64::NEG_INFINITY), far(f64::INFINITY))
    }

    /// Ses zones, à leur place d'origine.
    pub fn areas(&self) -> &[Area] {
        &self.areas
    }

    /// Le nombre d'équipements, de zones et de notes : « Copié (3) ». Jamais zéro.
    pub fn count(&self) -> usize {
        self.devices.len() + self.areas.len() + self.notes.len()
    }

    /// Les noms des équipements et des zones, puis les notes, chacun sur sa ligne : le texte à donner au presse-papiers de Windows. Une
    /// zone peut n'avoir aucun nom.
    pub fn text(&self) -> String {
        let devices = self.devices.iter().map(|device| &*device.name);
        let areas = self.areas.iter().map(|area| &*area.name);
        let areas = areas.filter(|name| !name.is_empty());
        let notes = self.notes.iter().map(|note| &*note.text);
        let names: Vec<&str> = devices.chain(areas).chain(notes).collect();
        names.join("\r\n")
    }

    /// Le décalage qui met le milieu de la copie en `center`. `pasted` : combien de fois elle a déjà été collée ; chaque fois la pousse
    /// un peu, pour ne pas recouvrir la précédente. Au bord du plan, elle est poussée de l'autre côté.
    pub fn shift(&self, center: Position, pasted: usize) -> Position {
        let own = self.bounds();
        let axis = |of: fn(&Position) -> f64| {
            // Entier : les câbles à angle gardent leur tracé exact.
            (of(&center) - f64::midpoint(of(&own.low), of(&own.high)) + 0.5).floor()
        };
        let from = Position {
            x: axis(|place| place.x),
            y: axis(|place| place.y),
        };
        self.carried().aside(from, PASTE_STEP * pasted as f64)
    }

    /// Le décalage d'une copie double : à droite, sinon dessous, sinon à gauche, sinon au-dessus, puis de plus en plus loin, là où aucun
    /// équipement n'en gêne un autre. Le groupe se déplace d'une pièce, d'un nombre entier de cases, et sort toujours du rectangle de
    /// l'original. Si tout le plan est pris, à côté, comme un collage. Les noms ne comptent pas : ce document ne sait pas où ils s'écrivent.
    pub fn beside(&self, document: &Document) -> Position {
        let carried = self.carried();
        let taken = Taken::new(document.devices().iter().map(|device| device.position));
        let own = self.bounds();
        // Une zone double ne se pose sur aucune autre, sauf celle où est l'original.
        let others = document.areas().iter().filter(|_| !self.areas.is_empty());
        let others: Vec<Bounds> = others
            .map(Bounds::area)
            .filter(|other| !other.holds(&own))
            .collect();
        let is_free = |by: &Position| {
            let mut places = self
                .devices
                .iter()
                .map(|device| shift::place(device.position, *by));
            carried.reach(*by) == *by
                && places.all(|place| taken.is_free(place))
                && !others.iter().any(|other| other.touches(&own, *by))
        };
        let room = if self.areas.is_empty() { ROOM } else { AREA_ROOM };
        // Le plus petit nombre de pas qui fait au moins cette distance.
        let steps = |away: f64| (away / STEP).ceil() * STEP;
        let (across, down) = (
            steps(own.high.x - own.low.x + room.x),
            steps(own.high.y - own.low.y + room.y),
        );
        let around = |right: f64, below: f64, left: f64, above: f64| {
            [(right, 0.0), (0.0, below), (-left, 0.0), (0.0, -above)].map(|(x, y)| Position { x, y })
        };
        let turns = (0..TURNS).flat_map(|turn| {
            let more = f64::from(turn) * STEP;
            let (across, down) = (across + more, down + more);
            around(across, down, across, down)
        });
        let areas = document.areas().iter().filter(|_| !self.areas.is_empty());
        let all = Bounds::of(document.devices(), areas, [].iter());
        let outside = around(
            steps(all.high.x - own.low.x + ROOM.x),
            steps(all.high.y - own.low.y + ROOM.y),
            steps(own.high.x - all.low.x + ROOM.x),
            steps(own.high.y - all.low.y + ROOM.y),
        );
        let mut ways = turns.chain(outside);
        ways.find(is_free)
            .unwrap_or_else(|| carried.aside(Position::default(), STEP))
    }

    fn carried(&self) -> Carried<'_> {
        Carried::all(
            &self.devices,
            &self.links,
            &self.relations,
            &self.areas,
            &self.notes,
        )
    }

    fn bounds(&self) -> Bounds {
        Bounds::of(&self.devices, self.areas.iter(), self.notes.iter())
    }
}

/// Le rectangle des centres des équipements, et des bords des zones et des notes.
#[derive(Clone, Copy)]
struct Bounds {
    low: Position,
    high: Position,
}

impl Bounds {
    fn area(area: &Area) -> Self {
        let (width, height) = (area.size.width / 2.0, area.size.height / 2.0);
        let corner = |side: f64| Position {
            x: area.position.x + side * width,
            y: area.position.y + side * height,
        };
        Self {
            low: corner(-1.0),
            high: corner(1.0),
        }
    }

    /// Vrai si tout l'autre est dedans, et qu'ils diffèrent.
    fn holds(&self, other: &Self) -> bool {
        let is_in = self.low.x <= other.low.x
            && self.low.y <= other.low.y
            && self.high.x >= other.high.x
            && self.high.y >= other.high.y;
        is_in && (self.low != other.low || self.high != other.high)
    }

    /// Vrai si l'autre, décalé, empiéterait dessus.
    fn touches(&self, other: &Self, by: Position) -> bool {
        other.low.x + by.x < self.high.x
            && other.high.x + by.x > self.low.x
            && other.low.y + by.y < self.high.y
            && other.high.y + by.y > self.low.y
    }

    fn of<'a>(
        devices: &[Device],
        areas: impl Iterator<Item = &'a Area>,
        notes: impl Iterator<Item = &'a Note>,
    ) -> Self {
        let areas = areas.map(Self::area).flat_map(|own| [own.low, own.high]);
        let notes = notes.map(|note| (note.position, crate::areas::middle(note)));
        // Son autre bout est aussi loin du milieu.
        let notes = notes.flat_map(|(one, middle)| {
            let (x, y) = (2.0 * middle.x - one.x, 2.0 * middle.y - one.y);
            [one, Position { x, y }]
        });
        let devices = devices.iter().map(|device| device.position);
        let mut places = devices.chain(areas).chain(notes);
        let first = places.next().unwrap_or_default();
        let one = Self {
            low: first,
            high: first,
        };
        places.fold(one, |all, place| Self {
            low: Position {
                x: all.low.x.min(place.x),
                y: all.low.y.min(place.y),
            },
            high: Position {
                x: all.high.x.max(place.x),
                y: all.high.y.max(place.y),
            },
        })
    }
}

/// Les places prises, rangées par case de la taille de [`ROOM`] : seules les voisines comptent.
pub(crate) struct Taken(HashMap<(i64, i64), Vec<Position>>);

impl Taken {
    pub(crate) fn new(places: impl Iterator<Item = Position>) -> Self {
        let mut all = Self(HashMap::new());
        places.for_each(|place| all.take(place));
        all
    }

    pub(crate) fn take(&mut self, place: Position) {
        self.0.entry(Self::cell(place)).or_default().push(place);
    }

    fn cell(place: Position) -> (i64, i64) {
        (
            (place.x / ROOM.x).floor() as i64,
            (place.y / ROOM.y).floor() as i64,
        )
    }

    pub(crate) fn is_free(&self, place: Position) -> bool {
        let (column, row) = Self::cell(place);
        let near = (-1..=1).flat_map(|x| (-1..=1).map(move |y| (column + x, row + y)));
        let mut others = near.filter_map(|cell| self.0.get(&cell)).flatten();
        !others.any(|other| add::is_near(*other, place))
    }
}

/// Rien de la copie ne garde son identifiant, interfaces comprises.
pub fn plan(document: &Document, clip: &Clip, by: Position, ids: &mut Ids) -> Result<Transaction, Refusal> {
    shift::readable(by)?;
    // Compté d'abord : un collage trop gros ne coûte rien.
    let bends = clip.relations.iter().map(|own| own.waypoints.len());
    add::room(
        document,
        &[
            (Counted::Devices, clip.devices.len()),
            (Counted::Links, clip.links.len()),
            (Counted::Aggregates, clip.aggregates.len()),
            (Counted::Interfaces, add::ports(&clip.devices)),
            (Counted::Relations, clip.relations.len()),
            (
                Counted::Waypoints,
                add::points(&clip.links) + bends.sum::<usize>(),
            ),
            (Counted::Areas, clip.areas.len()),
            (Counted::Notes, clip.notes.len()),
        ],
    )?;
    let by = clip.carried().reach(by);
    let ports = clip.devices.iter().flat_map(|device| &device.interfaces);
    let mut taken = Ids::taken(document);
    taken.extend(clip.devices.iter().map(|device| device.id.clone()));
    taken.extend(clip.links.iter().map(|link| link.id.clone()));
    taken.extend(clip.aggregates.iter().map(|aggregate| aggregate.id.clone()));
    taken.extend(clip.relations.iter().map(|own| own.id.clone()));
    taken.extend(ports.map(|port| port.id.clone()));

    let mut names = Names::new(document);
    let mut new_devices: HashMap<&ObjectId, ObjectId> = HashMap::new();
    let mut new_ports: HashMap<(&ObjectId, &ObjectId), ObjectId> = HashMap::new();
    let mut devices = Vec::with_capacity(clip.devices.len());
    for device in &clip.devices {
        let id = ids.draw("d", &mut taken);
        new_devices.insert(&device.id, id.clone());
        let interfaces = device.interfaces.iter().map(|port| {
            let id = ids.draw("i", &mut taken);
            new_ports.insert((&device.id, &port.id), id.clone());
            Interface { id, ..port.clone() }
        });
        let mut interfaces: Vec<Interface> = interfaces.collect();
        for details in interfaces.iter_mut().filter_map(|port| port.details.as_mut()) {
            // La copie ne cite que des interfaces qu'elle a.
            if let Some(parent) = details.parent.clone() {
                Arc::make_mut(details).parent = new_ports.get(&(&device.id, &parent)).cloned();
            }
        }
        devices.push(Device {
            id,
            interfaces,
            name: names.copy(&device.name),
            position: shift::place(device.position, by),
            ..device.clone()
        });
    }
    let end = |end: &End| {
        let port = end.interface.as_ref();
        Some(End {
            device: new_devices.get(&end.device)?.clone(),
            interface: port.and_then(|port| new_ports.get(&(&end.device, port)).cloned()),
        })
    };
    let links = clip.links.iter().filter_map(|link| {
        Some(Link {
            a: end(&link.a)?,
            b: end(&link.b)?,
            id: ids.draw("l", &mut taken),
            ..shift::route(link, by)
        })
    });
    let links = links.collect();
    let aggregates = clip.aggregates.iter().filter_map(|aggregate| {
        let members = aggregate.members.iter();
        let members = members.filter_map(|port| new_ports.get(&(&aggregate.device, port)).cloned());
        Some(Aggregate {
            device: new_devices.get(&aggregate.device)?.clone(),
            id: ids.draw("a", &mut taken),
            members: members.collect(),
            ..aggregate.clone()
        })
    });
    let aggregates = aggregates.collect();
    let relations = clip.relations.iter().filter_map(|own| {
        Some(Relation {
            a: new_devices.get(&own.a)?.clone(),
            b: new_devices.get(&own.b)?.clone(),
            id: ids.draw("r", &mut taken),
            waypoints: shift::points(&own.waypoints, by),
            ..own.clone()
        })
    });
    let relations = add::after(document.relations().len(), relations.collect());
    let mut done = add::arrive(document, devices, links, aggregates);
    let areas = clip.areas.iter().map(|area| Area {
        id: ids.draw("z", &mut taken),
        position: shift::place(area.position, by),
        ..area.clone()
    });
    let areas: Vec<Area> = areas.collect();
    let notes = clip.notes.iter().map(|note| Note {
        id: ids.draw("n", &mut taken),
        ..shift::note(note, by)
    });
    let notes: Vec<Note> = notes.collect();
    let drawn = areas
        .iter()
        .map(|area| &area.id)
        .chain(notes.iter().map(|note| &note.id));
    done.report.drawn = drawn.cloned().collect();
    done.patch.areas = add::after(document.areas().len(), areas);
    done.patch.notes = add::after(document.notes().len(), notes);
    done.patch.relations = relations;
    Ok(done)
}

impl Unique {
    fn add(&mut self, device: &Device) {
        if let Some(own) = &device.details {
            self.serial |=
                !own.serial.is_empty() || own.members.iter().any(|member| !member.serial.is_empty());
            self.asset_tag |= !own.asset_tag.is_empty();
            self.hostname |= !own.hostname.is_empty();
        }
        let mut ports = device.interfaces.iter().filter_map(|port| port.details.as_ref());
        self.mac |= ports.any(|own| !own.macs.is_empty());
    }
}

/// Ce que la copie garde de ce que l'on note d'un équipement : tout, sauf ce qui n'est qu'à cette machine.
fn nameless(own: &Arc<DeviceDetails>) -> Option<Arc<DeviceDetails>> {
    let mut after = DeviceDetails::clone(own);
    for text in [&mut after.serial, &mut after.asset_tag, &mut after.hostname] {
        text.clear();
    }
    for member in &mut after.members {
        member.serial.clear();
    }
    if after == **own {
        return Some(Arc::clone(own));
    }
    noted(after)
}

/// Ce que la copie garde d'une interface : ni ses autres adresses, ni une interface absente dont elle serait une part.
fn details(device: &Device, port: &Interface) -> Option<Arc<PortDetails>> {
    let own = port.details.as_ref()?;
    let is_here = |id: &ObjectId| device.interfaces.iter().any(|port| port.id == *id);
    let parent = own.parent.as_ref().filter(|id| is_here(id));
    if own.macs.is_empty() && own.more_addresses.is_empty() && parent == own.parent.as_ref() {
        return Some(Arc::clone(own));
    }
    noted(PortDetails {
        macs: Vec::new(),
        more_addresses: Vec::new(),
        parent: parent.cloned(),
        ..PortDetails::clone(own)
    })
}

/// Les noms pris, et le prochain numéro à essayer pour chaque nom copié : coller mille équipements du même nom reste rapide.
struct Names {
    taken: HashSet<String>,
    next: HashMap<String, usize>,
}

impl Names {
    fn new(document: &Document) -> Self {
        Self {
            taken: document
                .devices()
                .iter()
                .map(|device| one_line(&device.name))
                .collect(),
            next: HashMap::new(),
        }
    }

    /// « SW 1 copie », puis « SW 1 copie 2 ». La copie d'une copie prend le numéro suivant, au lieu d'un second « copie ».
    fn copy(&mut self, name: &str) -> String {
        let (base, _) = shorten(original(name), MAX_BASE);
        let next = self.next.entry(base.clone()).or_insert(1);
        loop {
            let name = match *next {
                1 => format!("{base}{COPY}"),
                rank => format!("{base}{COPY} {rank}"),
            };
            *next += 1;
            // Un équipement peut n'avoir aucun nom.
            let name = name.trim_start().to_owned();
            if self.taken.insert(name.clone()) {
                return name;
            }
        }
    }
}

/// Le nom sans la marque d'une copie d'avant.
fn original(name: &str) -> &str {
    let unnumbered = name.trim_end_matches(|digit: char| digit.is_ascii_digit());
    let unnumbered = match unnumbered.strip_suffix(' ') {
        Some(text) if unnumbered.len() < name.len() => text,
        _ => name,
    };
    let base = unnumbered.strip_suffix(COPY).map(str::trim_end);
    base.filter(|base| !base.is_empty()).unwrap_or(name)
}
