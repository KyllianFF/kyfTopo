//! Relier.

use crate::add::room;
use crate::ports::{Held, Usage, aggregate_of, medium_between, port_of};
use crate::{Counted, Ids, Linked, PortBlock, Refusal, Report, Side, Transaction, device};
use kyf_model::{
    Aggregate, Change, Device, Document, End, Interface, Link, MAX_INTERFACES, MAX_MEMBERS, Medium, ObjectId,
    Patch, PortKind, Speed,
};
use std::collections::HashSet;

/// Un bout de câble : un équipement, et où s'y brancher.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plug {
    /// L'équipement.
    pub device: ObjectId,
    /// Le port.
    pub port: PlugPort,
}

/// Où se branche un câble.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlugPort {
    /// Sur ce port.
    Existing(ObjectId),
    /// Sur un port de ce genre, ajouté du même coup : « if1 ».
    New(PortKind),
    /// Sur l'équipement, sans dire quel port.
    Unnamed,
}

/// Un bout prêt à recevoir le câble.
struct Ready {
    end: End,
    port_name: Option<String>,
    kind: Option<PortKind>,
    speed: Option<Speed>,
    /// L'équipement avec son port ajouté.
    change: Option<Change<Device>>,
}

impl Ready {
    /// Le câble change de port sur le même équipement. Ses VLAN sont écrits sur ses ports : un port libre qui n'en dit rien prend ceux du
    /// port `left`, qui les garde aussi. Un port qui a les siens ne change pas, ni un port partagé : un autre câble les lirait. Un port
    /// déjà pris s'est refusé avant. Ceux d'un agrégat sont les siens, pas ceux de ses ports : on n'en prend pas et on n'y écrit rien.
    fn keep_vlans(&mut self, (rank, device): (usize, &Device), left: Option<&ObjectId>, usage: &Usage<'_>) {
        let find = |id: Option<&ObjectId>| device.interfaces.iter().find(|port| Some(&port.id) == id);
        let left = find(left).filter(|port| usage.bundle(&port.id).is_none());
        let Some(vlans) = left.and_then(|port| port.vlans.clone()) else {
            return;
        };
        let own = find(self.end.interface.as_ref());
        if own.is_some_and(|port| port.shared || usage.bundle(&port.id).is_some()) {
            return;
        }
        let added = self.change.as_ref().and_then(|change| change.after.as_ref());
        let mut after = added.map_or_else(|| device.clone(), |(_, after)| after.clone());
        let mut ports = after.interfaces.iter_mut();
        let own = ports.find(|port| Some(&port.id) == self.end.interface.as_ref());
        if let Some(own) = own.filter(|port| port.vlans.is_none()) {
            own.vlans = Some(vlans);
            self.change = Some(Change::replaced(rank, device.clone(), after));
        }
    }
}

/// Le bout de ce côté, puis l'autre.
pub fn ends(link: &Link, side: Side) -> (&End, &End) {
    match side {
        Side::Source => (&link.a, &link.b),
        Side::Destination => (&link.b, &link.a),
    }
}

/// Refuse le port de ce bout.
fn blocked(document: &Document, end: &End, side: Side, block: PortBlock) -> Refusal {
    Refusal::PortBlocked {
        side,
        port: port_of(document, end).map_or_else(String::new, |port| port.name.clone()),
        block,
    }
}

/// Change le port d'un bout de câble, sans changer d'équipement. Si l'ancien port est dans un agrégat, le nouveau y prend sa place, du
/// même coup : le câble reste dans son agrégat, qui ne se vide jamais et garde ses VLAN. Un port d'un autre agrégat est refusé.
pub fn change_port(
    document: &Document,
    id: &ObjectId,
    side: Side,
    port: &PlugPort,
    ids: &mut Ids,
) -> Result<Transaction, Refusal> {
    let (own, other) = ends(link(document, id)?.1, side);
    let group = aggregate_of(document, own);
    let bundled =
        |end: &End, group: &Aggregate| blocked(document, end, side, PortBlock::Bundled(group.name.clone()));
    let device = own.device.clone();
    match (port, group) {
        (PlugPort::Existing(port), _) => {
            let wanted = End {
                device: device.clone(),
                interface: Some(port.clone()),
            };
            if wanted == *other {
                return Err(blocked(document, other, side, PortBlock::OtherEnd));
            }
            let theirs = aggregate_of(document, &wanted);
            if let Some((rank, theirs)) = theirs
                && group.is_none_or(|(own, _)| own != rank)
            {
                return Err(bundled(&wanted, theirs));
            }
        }
        // Sans port, le câble sortirait de son agrégat.
        (PlugPort::Unnamed, Some((_, group))) => return Err(bundled(own, group)),
        (PlugPort::New(_) | PlugPort::Unnamed, _) => {}
    }
    let to = Plug {
        device,
        port: port.clone(),
    };
    let held = Held {
        link: id,
        bundle: group.map(|(rank, _)| rank),
    };
    let mut done = plug_end(document, held, side, &to, ids)?;
    let after = done.patch.links.first().and_then(|change| change.after.as_ref());
    let new = after.and_then(|(_, link)| ends(link, side).0.interface.as_ref());
    if let Some((rank, group)) = group
        && let Some(new) = new
        && let Some(after) = follow(document, (own, side), group, new, held)?
    {
        done.patch.aggregates = vec![Change::replaced(rank, group.clone(), after)];
    }
    Ok(done)
}

/// L'agrégat, une fois que le port `new` a pris la place de celui que quitte ce bout. `None` s'il ne change pas : `new` y était déjà.
/// L'ancien port y reste si un autre câble s'en sert encore : sans cela, ce câble en sortirait lui aussi.
fn follow(
    document: &Document,
    (own, side): (&End, Side),
    group: &Aggregate,
    new: &ObjectId,
    held: Held<'_>,
) -> Result<Option<Aggregate>, Refusal> {
    if group.members.contains(new) {
        return Ok(None);
    }
    let mut after = group.clone();
    let place = group
        .members
        .iter()
        .position(|port| Some(port) == own.interface.as_ref());
    let (_, device) = device(document, &own.device)?;
    let usage = Usage::new(document, device, Some(held));
    // Un vieux fichier peut mettre plusieurs câbles sur un port, même absent.
    let is_wired = own.interface.as_ref().is_some_and(|port| usage.has_cable(port))
        || port_of(document, own).is_some_and(|port| port.wired_elsewhere);
    if is_wired && group.members.len() >= MAX_MEMBERS {
        return Err(blocked(document, own, side, PortBlock::Taken));
    }
    match place {
        Some(place) if !is_wired => after.members[place] = new.clone(),
        _ => after.members.push(new.clone()),
    }
    Ok(Some(after))
}

/// Branche un bout d'un câble ailleurs. L'autre bout, le support, le débit et le tracé restent, comme dans kyfRev. Sur le même
/// équipement, les VLAN aussi : voir [`Ready::keep_vlans`]. Un câble qui faisait déjà une boucle peut en rester une, entre deux ports
/// différents. Aucun agrégat ne change.
pub fn move_end(
    document: &Document,
    id: &ObjectId,
    side: Side,
    to: &Plug,
    ids: &mut Ids,
) -> Result<Transaction, Refusal> {
    let held = Held {
        link: id,
        bundle: None,
    };
    plug_end(document, held, side, to, ids)
}

fn plug_end(
    document: &Document,
    held: Held<'_>,
    side: Side,
    to: &Plug,
    ids: &mut Ids,
) -> Result<Transaction, Refusal> {
    let id = held.link;
    let (rank, link) = link(document, id)?;
    let (old, other) = ends(link, side);
    let target = device(document, &to.device)?;
    let port = match &to.port {
        PlugPort::Existing(port) => Some(port),
        PlugPort::New(_) | PlugPort::Unnamed => None,
    };
    let is_new = matches!(to.port, PlugPort::New(_));
    if old.device == to.device && old.interface.as_ref() == port && !is_new {
        return Ok(Transaction::default());
    }
    if other.device == to.device {
        let is_same_end = !is_new && other.interface.as_ref() == port;
        if is_same_end || old.device != other.device {
            return Err(on_itself(is_same_end && port.is_some()));
        }
    }
    let mut taken = Ids::taken(document);
    taken.extend(target.1.interfaces.iter().map(|port| port.id.clone()));
    let mut new = ready(document, target, &to.port, side, Some(held), ids, &mut taken)?;
    if old.device == to.device {
        let usage = Usage::new(document, target.1, Some(held));
        new.keep_vlans(target, old.interface.as_ref(), &usage);
    }
    room(document, &[(Counted::Interfaces, usize::from(is_new))])?;

    let (_, facing) = device(document, &other.device)?;
    let port = facing
        .interfaces
        .iter()
        .find(|port| Some(&port.id) == other.interface.as_ref());
    let mut after = link.clone();
    let mut devices = [target.1.name.clone(), facing.name.clone()];
    let mut ports = [new.port_name, port.map(|port| port.name.clone())];
    match side {
        Side::Source => after.a = new.end,
        Side::Destination => {
            after.b = new.end;
            devices.reverse();
            ports.reverse();
        }
    }
    Ok(Transaction {
        patch: Patch {
            devices: new.change.into_iter().collect(),
            links: vec![Change::replaced(rank, link.clone(), after)],
            ..Patch::default()
        },
        report: Report {
            linked: Some(Linked {
                id: id.clone(),
                medium: link.medium,
                devices,
                ports,
            }),
            ..Report::default()
        },
    })
}

/// Un câble et son rang.
pub fn link<'a>(document: &'a Document, id: &ObjectId) -> Result<(usize, &'a Link), Refusal> {
    let mut links = document.links().iter().enumerate();
    let found = links.find(|(_, link)| link.id == *id);
    found.ok_or_else(|| Refusal::UnknownObject(id.clone()))
}

fn on_itself(is_same_port: bool) -> Refusal {
    if is_same_port {
        Refusal::SamePort
    } else {
        Refusal::SameDevice
    }
}

pub fn plan(
    document: &Document,
    a: &Plug,
    b: &Plug,
    medium: Option<Medium>,
    ids: &mut Ids,
) -> Result<Transaction, Refusal> {
    let devices = [device(document, &a.device)?, device(document, &b.device)?];
    if a.device == b.device {
        let is_same_port = a.port == b.port && matches!(a.port, PlugPort::Existing(_));
        return Err(on_itself(is_same_port));
    }
    between(document, devices, [&a.port, &b.port], medium, ids)
}

/// Relie deux équipements différents, chacun avec son rang. Le second peut n'être pas encore dans le document.
pub fn between(
    document: &Document,
    devices: [(usize, &Device); 2],
    ports: [&PlugPort; 2],
    medium: Option<Medium>,
    ids: &mut Ids,
) -> Result<Transaction, Refusal> {
    let mut taken = Ids::taken(document);
    for (_, device) in devices {
        taken.insert(device.id.clone());
        taken.extend(device.interfaces.iter().map(|port| port.id.clone()));
    }
    let [from, to] = devices;
    let a = ready(document, from, ports[0], Side::Source, None, ids, &mut taken)?;
    let b = ready(document, to, ports[1], Side::Destination, None, ids, &mut taken)?;
    let added = [&a, &b].iter().filter(|end| end.change.is_some()).count();
    room(document, &[(Counted::Links, 1), (Counted::Interfaces, added)])?;

    let medium = medium.unwrap_or_else(|| medium_between(a.kind, b.kind));
    let mut link = Link::new(ids.draw("l", &mut taken), a.end, b.end, medium);
    // Le plus lent des deux ports décide.
    link.speed = [a.speed, b.speed].into_iter().flatten().min();
    let linked = Linked {
        id: link.id.clone(),
        medium,
        devices: [from.1.name.clone(), to.1.name.clone()],
        ports: [a.port_name, b.port_name],
    };
    Ok(Transaction {
        patch: Patch {
            devices: [a.change, b.change].into_iter().flatten().collect(),
            links: vec![Change::added(document.links().len(), link)],
            ..Patch::default()
        },
        report: Report {
            linked: Some(linked),
            ..Report::default()
        },
    })
}

/// `held` : le câble en main. Il n'occupe plus ses ports.
fn ready(
    document: &Document,
    (rank, device): (usize, &Device),
    port: &PlugPort,
    side: Side,
    held: Option<Held<'_>>,
    ids: &mut Ids,
    taken: &mut HashSet<ObjectId>,
) -> Result<Ready, Refusal> {
    let new;
    let mut change = None;
    let port = match port {
        PlugPort::Unnamed => None,
        PlugPort::Existing(id) => {
            let found = device.interfaces.iter().find(|port| port.id == *id);
            Some(found.ok_or_else(|| Refusal::UnknownPort {
                device: device.id.clone(),
                port: id.clone(),
            })?)
        }
        PlugPort::New(kind) => {
            if device.interfaces.len() >= MAX_INTERFACES {
                return Err(Refusal::TooMany {
                    what: Counted::Interfaces,
                    most: MAX_INTERFACES,
                });
            }
            new = Interface {
                kind: *kind,
                ..Interface::new(ids.draw("i", taken), free_name(device))
            };
            let mut after = device.clone();
            after.interfaces.push(new.clone());
            change = Some(Change::replaced(rank, device.clone(), after));
            Some(&new)
        }
    };
    if let Some(port) = port
        && let Some(block) = Usage::new(document, device, held).block(port)
    {
        return Err(Refusal::PortBlocked {
            side,
            port: port.name.clone(),
            block,
        });
    }
    Ok(Ready {
        end: End {
            device: device.id.clone(),
            interface: port.map(|port| port.id.clone()),
        },
        port_name: port.map(|port| port.name.clone()),
        kind: port.map(|port| port.kind),
        speed: port.and_then(|port| port.speed),
        change,
    })
}

/// Le nom d'un port que l'on ajouterait à cet équipement : « if1 », ou le premier numéro libre.
pub fn free_name(device: &Device) -> String {
    let names: HashSet<&str> = device.interfaces.iter().map(|port| port.name.as_str()).collect();
    let mut rank = 1;
    loop {
        let name = format!("if{rank}");
        if !names.contains(name.as_str()) {
            return name;
        }
        rank += 1;
    }
}
