//! Un équipement dont la panne coupe plusieurs parties du réseau d'Internet.
//!
//! Presque tout switch coupe ses postes en tombant : ce n'est pas un point à revoir. La règle ne parle que d'un équipement réseau
//! derrière qui deux autres, chacun de son côté, en desservent encore. Elle se tait :
//! - sans « Internet » sur le plan : rien ne dit alors ce qui est coupé de quoi ;
//! - si un autre chemin existe, même coupé à la main ou d'un support qui ne porte pas le réseau ; un opérateur ou un nuage en est un ;
//! - si un câble part vers une autre page : ce qu'on n'y voit pas peut être un second chemin ;
//! - pour une pile ou un châssis dessinés en une fois : leurs interfaces commencent par plusieurs numéros, ou leur nom le dit ;
//! - pour un équipement uni à son double par un lien de haute disponibilité, même si ce double n'a pas d'autre câble sur le plan.
//!
//! Un serveur à deux cartes, un poste ou une borne ne font pas passer le réseau d'un équipement à un autre. Ils tiennent à tout ce qui
//! les relie ; sans câble vers le réseau, au poste d'à côté : un PC derrière son téléphone. Voir [`relays`] pour les exceptions.

use super::{Finding, Part, Rule, name, part};
use crate::addresses::{is_pairing, is_together};
use crate::texts::count;
use kyf_model::{Device, Document, Medium, ObjectId};
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};

/// Parties du réseau à couper pour en parler.
const LEAST: usize = 2;

pub(super) fn find(document: &Document) -> Vec<Finding> {
    let devices = document.devices();
    let ranks = 0..devices.len();
    let sources: Vec<usize> = ranks
        .clone()
        .filter(|rank| &*devices[*rank].kind == "internet")
        .collect();
    if sources.is_empty() {
        return Vec::new();
    }
    let parts: Vec<Part> = devices.iter().map(part).collect();
    let wires = Wires::new(document, &parts);
    let served = wires.served(&sources);
    // Ce qui part vers une autre page, ou chez un opérateur, y trouve peut-être Internet.
    let elsewhere = |device: &Device| {
        matches!(&*device.kind, "reseau-operateur" | "cloud")
            || device.interfaces.iter().any(|port| port.wired_elsewhere)
    };
    let others = ranks.clone().filter(|rank| elsewhere(&devices[*rank]));
    let starts: Vec<usize> = sources.iter().copied().chain(others).collect();
    let losses = losses(&parts, &wires, &starts, &served);
    let mut found: Vec<usize> = ranks
        .filter(|rank| {
            parts[*rank] == Part::Network
                && served[*rank]
                && losses[*rank].branches >= LEAST
                && !wires.paired[*rank]
                && !is_several(&devices[*rank])
        })
        .collect();
    found.sort_by_key(|rank| Reverse(losses[*rank].devices));
    let finding = |rank: usize| {
        let device = &devices[rank];
        Finding {
            id: format!("panne:{}", device.id),
            rule: Rule::SinglePoint,
            title: format!("« {} » est un point unique de panne", name(device)),
            reason: format!(
                "Sa panne coupe {} équipements d'Internet. {}, relié aux mêmes voisins, l'évite.",
                count(losses[rank].devices),
                second(device)
            ),
            devices: vec![device.id.clone()],
            links: Vec::new(),
        }
    };
    found.into_iter().map(finding).collect()
}

/// De quoi le doubler.
fn second(device: &Device) -> &'static str {
    match &*device.kind {
        "switch-coeur" => "Un second cœur",
        "pare-feu" => "Un second pare-feu",
        "routeur" => "Un second routeur",
        kind if kind.starts_with("switch") => "Un second switch",
        _ => "Un second équipement",
    }
}

/// Vrai si ce dessin en représente sans doute plusieurs : `Gi1/0/1` et `Gi2/0/1` sont deux membres d'une pile. `Gi0/0`, à côté de
/// `Gi1/0/1`, n'est que le port de gestion : seuls se comparent des noms faits pareil.
fn is_several(device: &Device) -> bool {
    let member = |name: &str| {
        let (start, rest) = name.split_once('/')?;
        let digits = start.bytes().rev().take_while(u8::is_ascii_digit).count();
        let number = start[start.len() - digits..].parse::<u32>().ok()?;
        Some((rest.matches('/').count(), number))
    };
    let mut first: HashMap<usize, u32> = HashMap::new();
    let mut members = device.interfaces.iter().filter_map(|port| member(&port.name));
    is_together(device) || members.any(|(depth, number)| *first.entry(depth).or_insert(number) != number)
}

/// Les câbles du schéma, vus de chaque équipement.
struct Wires {
    /// Ses voisins, par tous les câbles.
    all: Vec<Vec<usize>>,
    /// Par ceux qui portent le réseau, et que personne n'a coupés.
    live: Vec<Vec<usize>>,
    /// Vrai s'il fait passer le réseau de l'un à l'autre.
    relays: Vec<bool>,
    /// Vrai pour un bout qui n'a pas son propre câble vers le réseau : il passe par un autre bout.
    hangs: Vec<bool>,
    /// Vrai s'il est uni à un autre équipement réseau par un lien de haute disponibilité.
    paired: Vec<bool>,
}

impl Wires {
    fn new(document: &Document, parts: &[Part]) -> Self {
        let mut cut: HashSet<(&ObjectId, &ObjectId)> = HashSet::new();
        for device in document.devices() {
            let ports = device.interfaces.iter().filter(|port| port.disabled);
            cut.extend(ports.map(|port| (&device.id, &port.id)));
        }
        let mut all = vec![Vec::new(); document.devices().len()];
        let mut live = all.clone();
        let mut paired = vec![false; all.len()];
        let mut relays: Vec<bool> = document.devices().iter().map(relays).collect();
        for link in document.links() {
            let ends = document.rank(&link.a.device).zip(document.rank(&link.b.device));
            let Some((a, b)) = ends else { continue };
            let carries = !matches!(
                link.medium,
                Medium::Console | Medium::Usb | Medium::FibreChannel | Medium::HighAvailability
            );
            let is_cut = [&link.a, &link.b].into_iter().any(|end| {
                let port = end.interface.as_ref();
                port.is_some_and(|port| cut.contains(&(&end.device, port)))
            });
            all[a].push(b);
            all[b].push(a);
            if carries && !is_cut {
                live[a].push(b);
                live[b].push(a);
            }
            let is_network = [a, b].map(|rank| parts[rank] == Part::Network);
            if is_network == [true, true] && is_pairing(document, link) {
                (paired[a], paired[b]) = (true, true);
            }
            if a == b {
                continue;
            }
            let is_antenna = [a, b].map(|rank| &*document.devices()[rank].kind == "point-acces");
            for (own, other) in [(0, 1), (1, 0)] {
                relays[[a, b][own]] |= match link.medium {
                    _ if is_antenna == [true, true] => true,
                    Medium::Radio => is_antenna[own] && is_network[other],
                    Medium::Virtual => is_network[other],
                    _ => false,
                };
            }
        }
        let hangs =
            (0..all.len()).map(|rank| !relays[rank] && !live[rank].iter().any(|other| relays[*other]));
        let hangs = hangs.collect();
        Self {
            all,
            live,
            relays,
            hangs,
            paired,
        }
    }

    /// Vrai si le réseau va de l'un à l'autre, son voisin.
    fn leads(&self, from: usize, to: usize) -> bool {
        self.relays[from] || self.hangs[to]
    }

    /// Ceux qui joignent Internet aujourd'hui.
    fn served(&self, sources: &[usize]) -> Vec<bool> {
        let mut served = vec![false; self.live.len()];
        let mut next = sources.to_vec();
        while let Some(rank) = next.pop() {
            if !std::mem::replace(&mut served[rank], true) {
                let others = self.live[rank].iter().copied();
                next.extend(others.filter(|other| !served[*other] && self.leads(rank, *other)));
            }
        }
        served
    }
}

/// Vrai pour ce qui fait passer le réseau de l'un à l'autre, d'après son type. Un type inconnu aussi, et « Équipement » : ce peut être un
/// convertisseur, et un chemin de trop fait taire la règle au lieu d'accuser. Deux bornes qui se parlent, une borne qui répète le Wi-Fi
/// d'une box et un hyperviseur qui héberge un pare-feu le font aussi : leurs câbles le disent.
fn relays(device: &Device) -> bool {
    part(device) != Part::Host || &*device.kind == "generique" || kyf_catalog::find(&device.kind).is_none()
}

/// Ce que coupe la panne d'un équipement.
#[derive(Clone, Copy, Default)]
struct Loss {
    /// Équipements privés d'Internet, sans lui.
    devices: usize,
    /// Parmi eux, ceux du réseau qui en desservent d'autres.
    relays: usize,
    /// Parmi ceux-là, les derniers : autant de parties du réseau, chacune de son côté.
    branches: usize,
}

impl Loss {
    fn add(&mut self, other: Self) {
        self.devices += other.devices;
        self.relays += other.relays;
        self.branches += other.branches;
    }
}

/// Un équipement en cours de parcours.
struct Visit {
    rank: usize,
    /// Son prochain voisin à voir.
    next: usize,
    /// Le plus ancien que l'on atteint d'ici sans repasser par celui du dessus.
    low: usize,
}

/// Qui tient à qui. Celui du dessus est le plus proche dont la panne suffit à le couper ; en haut, l'ensemble des arrivées.
struct Tree {
    /// Celui du dessus, pour chaque équipement atteint.
    above: Vec<Option<usize>>,
    /// Combien il y en a au-dessus.
    depth: Vec<usize>,
    /// Ceux qui font passer le réseau, chacun après celui du dessus.
    order: Vec<usize>,
}

impl Tree {
    /// Le rang des arrivées.
    fn top(&self) -> usize {
        self.depth.len() - 1
    }

    fn put(&mut self, rank: usize, above: usize) {
        self.above[rank] = Some(above);
        self.depth[rank] = self.depth[above] + 1;
    }

    /// Le plus proche dont la panne les coupe tous les deux.
    fn meet(&self, mut a: usize, mut b: usize) -> usize {
        while a != b {
            if self.depth[a] < self.depth[b] {
                (a, b) = (b, a);
            }
            a = self.above[a].unwrap_or(self.top());
        }
        a
    }

    /// En un seul parcours en profondeur à partir des arrivées, puis les bouts. Sans récursion : un plan peut être une file de vingt
    /// mille équipements.
    fn new(wires: &Wires, starts: &[usize]) -> Self {
        let count = wires.all.len();
        let mut tree = Self {
            above: vec![None; count],
            depth: vec![0; count + 1],
            order: Vec::new(),
        };
        // L'ordre de visite, à partir de 1. Les arrivées tiennent toutes au même point, d'ordre 0.
        let mut order = vec![0; count];
        let mut lows = vec![0; count];
        let mut parents = vec![count; count];
        let mut is_start = vec![false; count];
        for start in starts {
            is_start[*start] = true;
        }
        for start in starts.iter().filter(|start| wires.relays[**start]) {
            let mut path: Vec<Visit> = Vec::new();
            let mut entered = (order[*start] == 0).then_some(*start);
            loop {
                if let Some(rank) = entered.take() {
                    tree.order.push(rank);
                    order[rank] = tree.order.len();
                    parents[rank] = path.last().map_or(count, |above| above.rank);
                    path.push(Visit {
                        rank,
                        next: 0,
                        low: if is_start[rank] { 0 } else { order[rank] },
                    });
                }
                let Some(current) = path.last_mut() else { break };
                if let Some(other) = wires.all[current.rank].get(current.next).copied() {
                    current.next += 1;
                    match order[other] {
                        _ if !wires.relays[other] => {}
                        0 => entered = Some(other),
                        seen => current.low = current.low.min(seen),
                    }
                    continue;
                }
                let (rank, low) = (current.rank, current.low);
                path.pop();
                lows[rank] = low;
                if let Some(above) = path.last_mut() {
                    above.low = above.low.min(low);
                }
            }
        }
        for rank in tree.order.clone() {
            let parent = parents[rank];
            let above = match order.get(parent) {
                // Rien d'ici ne remonte plus haut que celui du dessus : sans lui, tout est coupé.
                Some(order) if lows[rank] >= *order => parent,
                // Sinon, il tient à ce qui tient celui du dessus.
                Some(_) => tree.above[parent].unwrap_or(count),
                None => count,
            };
            tree.put(rank, above);
        }
        tree.hang(wires, &is_start);
        tree
    }

    /// Accroche les bouts : ceux qui ont un câble vers le réseau, puis, d'un bloc, ceux qui passent par eux.
    fn hang(&mut self, wires: &Wires, is_start: &[bool]) {
        let ends = (0..wires.all.len()).filter(|rank| !wires.relays[*rank]);
        let (hanging, tied): (Vec<usize>, Vec<usize>) = ends.partition(|rank| wires.hangs[*rank]);
        let mut is_known = vec![false; wires.all.len()];
        for first in tied.into_iter().chain(hanging) {
            let mut block = vec![first];
            let mut above: Option<usize> = None;
            let mut seen = 0;
            if std::mem::replace(&mut is_known[first], true) {
                continue;
            }
            while let Some(own) = block.get(seen).copied() {
                seen += 1;
                if is_start[own] {
                    above = Some(self.top());
                }
                for other in wires.all[own].iter().copied() {
                    let holder = if wires.relays[other] {
                        self.above[other].map(|_| other)
                    } else if !wires.hangs[own] {
                        None
                    } else if !wires.hangs[other] {
                        // Ce qui coupe l'autre bout le coupe aussi.
                        self.above[other]
                    } else {
                        if !std::mem::replace(&mut is_known[other], true) {
                            block.push(other);
                        }
                        None
                    };
                    above = match (above, holder) {
                        (Some(above), Some(holder)) => Some(self.meet(above, holder)),
                        (above, holder) => above.or(holder),
                    };
                }
            }
            if let Some(above) = above {
                for own in block {
                    self.put(own, above);
                }
            }
        }
    }
}

/// Ce que coupe la panne de chacun.
fn losses(parts: &[Part], wires: &Wires, starts: &[usize], served: &[bool]) -> Vec<Loss> {
    let tree = Tree::new(wires, starts);
    let mut losses = vec![Loss::default(); parts.len() + 1];
    let ends = (0..parts.len()).filter(|rank| !wires.relays[*rank]);
    // Du bas vers le haut : tout ce que coupe un équipement est déjà compté quand vient son tour.
    for rank in ends.chain(tree.order.iter().rev().copied()) {
        let Some(above) = tree.above[rank] else { continue };
        let own = losses[rank];
        let mut below = own;
        below.devices += usize::from(served[rank] && matches!(parts[rank], Part::Network | Part::Host));
        if parts[rank] == Part::Network && own.devices > 0 {
            below.relays += 1;
            below.branches += usize::from(own.relays == 0);
        }
        losses[above].add(below);
    }
    losses
}
