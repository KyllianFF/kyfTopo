//! Un équipement dont la panne coupe plusieurs parties du réseau d'Internet.
//!
//! Presque tout switch coupe ses postes en tombant : ce n'est pas un point à revoir. La règle ne parle que d'un équipement réseau
//! derrière qui deux autres, chacun de son côté, en desservent encore. Elle se tait :
//! - sans « Internet » sur le plan : rien ne dit alors ce qui est coupé de quoi ;
//! - si un autre chemin existe, même coupé à la main ou d'un support qui ne porte pas le réseau ;
//! - si un câble part vers une autre page : ce qu'on n'y voit pas peut être un second chemin ;
//! - pour une pile ou un châssis dessinés en une fois : leurs interfaces commencent par plusieurs numéros, ou leur nom le dit.

use super::{Finding, Part, Rule, name, part};
use crate::addresses::says;
use crate::texts::count;
use kyf_model::{Device, Document, Medium, ObjectId};
use std::cmp::Reverse;
use std::collections::HashSet;

/// Ce que dit le nom de plusieurs équipements dessinés en un seul.
const SEVERAL: [&str; 7] = ["pile", "stack", "cluster", "vss", "chassis", "ha", "paire"];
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
    let wires = Wires::new(document);
    let parts: Vec<Part> = devices.iter().map(part).collect();
    let served = wires.served(&sources);
    // Ce qui part vers une autre page y trouve peut-être Internet.
    let elsewhere = |device: &Device| device.interfaces.iter().any(|port| port.wired_elsewhere);
    let others = ranks.clone().filter(|rank| elsewhere(&devices[*rank]));
    let starts: Vec<usize> = sources.iter().copied().chain(others).collect();
    let losses = losses(&parts, &wires.all, &starts, &served);
    let mut found: Vec<usize> = ranks
        .filter(|rank| {
            parts[*rank] == Part::Network
                && served[*rank]
                && losses[*rank].branches >= LEAST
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

/// Vrai si ce dessin en représente sans doute plusieurs : `Gi1/0/1` et `Gi2/0/1` sont deux membres d'une pile.
fn is_several(device: &Device) -> bool {
    let member = |name: &str| {
        let (start, _) = name.split_once('/')?;
        let digits = start.bytes().rev().take_while(u8::is_ascii_digit).count();
        start[start.len() - digits..].parse::<u32>().ok()
    };
    let mut members = device.interfaces.iter().filter_map(|port| member(&port.name));
    let first = members.next();
    says(&device.name, &SEVERAL) || members.any(|number| Some(number) != first)
}

/// Les voisins de chaque équipement.
struct Wires {
    /// Par tous les câbles.
    all: Vec<Vec<usize>>,
    /// Par ceux qui portent le réseau, et que personne n'a coupés.
    live: Vec<Vec<usize>>,
}

impl Wires {
    fn new(document: &Document) -> Self {
        let mut cut: HashSet<(&ObjectId, &ObjectId)> = HashSet::new();
        for device in document.devices() {
            let ports = device.interfaces.iter().filter(|port| port.disabled);
            cut.extend(ports.map(|port| (&device.id, &port.id)));
        }
        let mut all = vec![Vec::new(); document.devices().len()];
        let mut live = all.clone();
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
        }
        Self { all, live }
    }

    /// Ceux qui joignent Internet aujourd'hui.
    fn served(&self, sources: &[usize]) -> Vec<bool> {
        let mut served = vec![false; self.live.len()];
        let mut next = sources.to_vec();
        while let Some(rank) = next.pop() {
            if !std::mem::replace(&mut served[rank], true) {
                next.extend(self.live[rank].iter().filter(|other| !served[**other]));
            }
        }
        served
    }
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
    /// Lui, et tout ce qui est sous lui.
    below: Loss,
}

/// Ce que coupe la panne de chacun, en un seul parcours en profondeur à partir des arrivées. Sans récursion : un plan peut être une
/// file de vingt mille équipements.
fn losses(parts: &[Part], wires: &[Vec<usize>], starts: &[usize], served: &[bool]) -> Vec<Loss> {
    let mut losses = vec![Loss::default(); parts.len()];
    // L'ordre de visite, à partir de 1. Les arrivées tiennent toutes au même point, d'ordre 0.
    let mut order = vec![0; parts.len()];
    let mut is_start = vec![false; parts.len()];
    for start in starts {
        is_start[*start] = true;
    }
    let mut last = 0;
    for start in starts {
        let mut path: Vec<Visit> = Vec::new();
        let mut entered = (order[*start] == 0).then_some(*start);
        loop {
            if let Some(rank) = entered.take() {
                last += 1;
                order[rank] = last;
                path.push(Visit {
                    rank,
                    next: 0,
                    low: if is_start[rank] { 0 } else { last },
                    below: Loss::default(),
                });
            }
            let Some(current) = path.last_mut() else { break };
            if let Some(other) = wires[current.rank].get(current.next).copied() {
                current.next += 1;
                match order[other] {
                    0 => entered = Some(other),
                    seen => current.low = current.low.min(seen),
                }
                continue;
            }
            let (rank, low, mut below) = (current.rank, current.low, current.below);
            path.pop();
            // Tout ce qu'il coupe est sous lui, donc déjà compté.
            let own = losses[rank];
            below.devices += usize::from(served[rank] && matches!(parts[rank], Part::Network | Part::Host));
            if parts[rank] == Part::Network && own.devices > 0 {
                below.relays += 1;
                below.branches += usize::from(own.relays == 0);
            }
            if let Some(above) = path.last_mut() {
                above.low = above.low.min(low);
                above.below.add(below);
                // Rien d'ici ne remonte plus haut que celui du dessus : sans lui, tout est coupé.
                if low >= order[above.rank] {
                    losses[above.rank].add(below);
                }
            }
        }
    }
    losses
}
