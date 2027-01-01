//! Des suites de commandes au hasard, à graine fixe : les invariants 1 à 6 du plan, et le critère 11.

use crate::{add, at, copy, empty, id, ids, line, named};
use kyf_edit::{Clip, Command, History, Ids, LinkSetting, Plug, PlugPort, Side, plan, ports};
use kyf_model::{
    Aggregate, CableShape, Dangling, Document, End, Link, Medium, ObjectId, Page, Patch, PortKind, Position,
    Presence, Trace,
};
use std::collections::HashSet;
use std::sync::Arc;

/// Un tirage simple, toujours le même pour une même graine.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % sides.max(1) as u64) as usize
    }

    /// Souvent près du centre, parfois hors du plan, rarement sur la grille.
    fn place(&mut self) -> Position {
        let size = [500.0, 5_000.0, 300_000.0][self.roll(3)];
        let mut one = || (self.roll(100_001) as f64 / 50_000.0 - 1.0) * size;
        at(one(), one())
    }

    /// Des équipements et des câbles, dans le désordre.
    fn objects(&mut self, document: &Document) -> Vec<ObjectId> {
        let devices = document.devices().iter().map(|device| &device.id);
        let all: Vec<&ObjectId> = devices
            .chain(document.links().iter().map(|link| &link.id))
            .collect();
        let count = if all.is_empty() { 0 } else { self.roll(9) };
        (0..count).map(|_| all[self.roll(all.len())].clone()).collect()
    }

    /// Un bout de câble, parfois impossible.
    fn plug(&mut self, document: &Document) -> Plug {
        let devices = document.devices();
        let Some(device) = devices.get(self.roll(devices.len() + 1)) else {
            return Plug {
                device: id("absent"),
                port: PlugPort::Unnamed,
            };
        };
        let port = match self.roll(6) {
            0 => PlugPort::Unnamed,
            1 => PlugPort::New([PortKind::Copper, PortKind::Fiber, PortKind::Radio][self.roll(3)]),
            2 => PlugPort::Existing(id("perdue")),
            3 => {
                let port = device.interfaces.get(self.roll(device.interfaces.len()));
                port.map_or(PlugPort::Unnamed, |port| PlugPort::Existing(port.id.clone()))
            }
            _ => {
                let menu = ports(document, &device.id, None, None).unwrap();
                menu.proposed
                    .map_or(PlugPort::New(menu.new_kind), PlugPort::Existing)
            }
        };
        Plug {
            device: device.id.clone(),
            port,
        }
    }

    fn command(&mut self, document: &Document, clips: &[Arc<Clip>]) -> Command {
        match self.roll(21) {
            rank @ 13..=16 => {
                let links = document.links();
                let link = links.get(self.roll(links.len() + 1));
                let id = link.map_or(id("absent"), |link| link.id.clone());
                let side = [Side::Source, Side::Destination][self.roll(2)];
                let to = self.plug(document);
                if rank < 16 {
                    return Command::Reconnect { link: id, side, to };
                }
                // Un port de cet équipement, plutôt que d'un autre.
                let own = link.and_then(|link| {
                    let end = [&link.a, &link.b][usize::from(side == Side::Destination)];
                    let ports = &document.device(&end.device)?.interfaces;
                    ports.get(self.roll(ports.len() + 1))
                });
                Command::ChangePort {
                    link: id,
                    side,
                    port: own.map_or(to.port, |port| PlugPort::Existing(port.id.clone())),
                }
            }
            19 | 20 => {
                let kinds = kyf_catalog::all();
                let devices = document.devices();
                let from = devices.get(self.roll(devices.len() + 1));
                Command::Attach {
                    kind: kinds[self.roll(kinds.len())].key.to_owned(),
                    at: self.place(),
                    from: from.map_or(id("absent"), |device| device.id.clone()),
                }
            }
            17 | 18 => Command::SetLink {
                objects: self.objects(document),
                setting: match self.roll(4) {
                    0 => LinkSetting::Medium(Medium::Copper),
                    1 => LinkSetting::Medium(Medium::Usb),
                    2 => LinkSetting::Shape(CableShape::Angled),
                    _ => LinkSetting::Shape(CableShape::Straight),
                },
            },
            9..=12 => Command::Connect {
                a: self.plug(document),
                b: self.plug(document),
                medium: [None, Some(Medium::Copper), Some(Medium::Aoc)][self.roll(3)],
            },
            0 | 1 => {
                let kinds = kyf_catalog::all();
                let place = self.place();
                add(kinds[self.roll(kinds.len())].key, place.x, place.y)
            }
            2 | 3 => Command::Paste {
                clip: Arc::clone(&clips[self.roll(clips.len())]),
                by: self.place(),
            },
            4 => Command::Duplicate {
                objects: self.objects(document),
            },
            5 | 6 => {
                let names = ["", " Baie\u{200b}4 ", "SW 1", "SW 1 copie", "é", "\u{202e}"];
                let long = "n".repeat(100 + self.roll(40));
                let devices = document.devices();
                let device = devices.get(self.roll(devices.len() + 1));
                Command::Rename {
                    device: device.map_or(id("absent"), |device| device.id.clone()),
                    name: names.get(self.roll(7)).map_or(long, |name| (*name).to_owned()),
                }
            }
            7 => Command::Move {
                objects: self.objects(document),
                by: self.place(),
            },
            _ => Command::Delete {
                objects: self.objects(document),
            },
        }
    }
}

/// La ligne, sur trois pages : chaque équipement sur la sienne et sur une autre, chaque câble tracé sur deux.
fn paged() -> Document {
    let names = ["p0", "p1", "p2"];
    let pages = names.map(|name| Page {
        id: id(name),
        name: name.to_owned(),
    });
    let line = line();
    let mut devices = line.devices().to_vec();
    for (rank, device) in devices.iter_mut().enumerate() {
        device.page = (rank > 0).then(|| id(names[rank % 3]));
        device.elsewhere = vec![Presence {
            page: id(names[(rank + 1) % 3]),
            position: at(7.0 * rank as f64, 60.0),
        }];
    }
    let mut links = line.links().to_vec();
    for (rank, link) in links.iter_mut().enumerate() {
        link.page = Some(id(names[rank % 3]));
        link.elsewhere = vec![Trace {
            page: id(names[(rank + 1) % 3]),
            waypoints: vec![at(1.0, 2.0); 2],
            landing: None,
            bend: Some(3.0),
        }];
    }
    Document::paged(line.title(), pages.to_vec(), devices, links)
        .unwrap()
        .with_aggregates(line.aggregates().to_vec())
        .unwrap()
        .with_vlans(line.vlans().to_vec())
        .unwrap()
}

/// Une copie ne dit aucune page : elle se colle dans un schéma qui n'en a pas, et la page projetée se copie.
#[test]
fn une_copie_ne_dit_aucune_page() {
    let start = paged();
    for (source, objects) in [
        (start.clone(), "a b c d"),
        ((*Arc::new(start.clone()).on_page(1)).clone(), "a b"),
    ] {
        let clip = copy(&source, objects);
        let paste = Command::Paste {
            clip,
            by: at(0.0, 0.0),
        };
        for target in [empty(), line(), start.clone()] {
            let (next, _) = crate::done(&target, &paste, &mut Ids::seeded(1));
            let (old, new) = next.devices().split_at(target.devices().len());
            assert_eq!(old, target.devices());
            assert!(!new.is_empty());
            for device in new {
                assert!(device.page.is_none() && device.elsewhere.is_empty());
                // Aucun câble de la copie n'est sur une autre page.
                assert!(device.interfaces.iter().all(|port| !port.wired_elsewhere));
            }
            let links = &next.links()[target.links().len()..];
            assert!(
                links
                    .iter()
                    .all(|link| link.page.is_none() && link.elsewhere.is_empty())
            );
            assert_eq!(next.pages(), target.pages());
        }
    }
    // Un identifiant neuf évite aussi ceux des pages.
    assert!(Ids::taken(&start).contains(&id("p2")));
}

/// Un schéma vide, un complet, un de trois pages, des noms en double et un vieux fichier aux interfaces absentes, puis des agrégats.
fn documents() -> Vec<Document> {
    let lost = |device: &str| End {
        device: id(device),
        interface: Some(id("perdue")),
    };
    let old = named(&["", "Baie", "Baie", "SW 2 copie 9"]);
    let cables = ["l1", "l2", "l3"].map(|name| Link::new(id(name), lost("n0"), lost("n1"), Medium::Dac));
    let old = Document::new("Vieux", old.devices().to_vec(), cables.to_vec())
        .unwrap()
        .with_aggregates(vec![Aggregate::new(id("p"), id("n0"), "Po", ids("perdue"))])
        .unwrap();
    vec![empty(), line(), paged(), old, crate::reconnect::pair()]
}

fn dangling(document: &Document) -> HashSet<Dangling> {
    document.dangling().into_iter().collect()
}

#[test]
fn trois_cents_commandes_s_annulent_et_se_retablissent() {
    let mut dice = Dice(0x3c0d);
    let (mut refusals, mut idle, mut added, mut linked, mut moved) = (0, 0, 0, 0, 0);
    let mut bundled = 0;
    for start in documents() {
        for round in 0..12 {
            let mut draw = Ids::seeded(round);
            let mut clips = vec![copy(&line(), "a b c d"), copy(&line(), "b")];
            let mut history: History = History::default();
            let mut states = vec![start.clone()];
            let mut now = 0;
            for _ in 0..300 {
                let document = states[now].clone();
                match dice.roll(10) {
                    0 | 1 => {
                        let restored = history.undo(&document).unwrap();
                        assert_eq!(restored.is_some(), now > 0);
                        now = now.saturating_sub(1);
                        assert!(restored.is_none_or(|restored| restored.document == states[now]));
                    }
                    2 => {
                        let restored = history.redo(&document).unwrap();
                        assert_eq!(restored.is_some(), now + 1 < states.len());
                        now += usize::from(restored.is_some());
                        assert!(restored.is_none_or(|restored| restored.document == states[now]));
                    }
                    3 => {
                        // La copie sert ensuite dans tous les états, même après l'annulation de ce qu'elle a copié.
                        let clip = Clip::copy(&document, &dice.objects(&document)).unwrap();
                        clips.extend(clip.map(Arc::new));
                    }
                    _ => {
                        let command = dice.command(&document, &clips);
                        let Ok(transaction) = plan(&document, &command, &mut draw) else {
                            refusals += 1;
                            continue;
                        };
                        let (patch, report) = (transaction.patch, transaction.report);
                        let next = check(&document, &patch, &command);
                        if let Command::ChangePort { .. } = command {
                            check_bundles(&document, &next);
                            bundled += patch.aggregates.len();
                        }
                        assert_eq!(
                            next.devices().len() + report.devices.len(),
                            document.devices().len() + report.added.len()
                        );
                        for one in &report.added {
                            let device = next.device(&one.id).unwrap();
                            assert_eq!((&device.name, &device.kind), (&one.name, &one.kind));
                            assert!(document.device(&one.id).is_none());
                            assert!(!document.devices().iter().any(|other| other.name == one.name));
                        }
                        if let Some(one) = &report.linked {
                            check_link(&document, &next, &one.id);
                            if let Command::Reconnect { .. } | Command::ChangePort { .. } = command {
                                moved += 1;
                            } else {
                                linked += 1;
                            }
                        }
                        added += report.added.len();
                        if patch.is_empty() {
                            idle += 1;
                            continue;
                        }
                        history.push(patch);
                        states.truncate(now + 1);
                        states.push(next);
                        now += 1;
                    }
                }
                assert_eq!(
                    (history.can_undo(), history.can_redo()),
                    (now > 0, now + 1 < states.len())
                );
            }
            let last = states[now].clone();
            let mut document = last.clone();
            while let Some(restored) = history.undo(&document).unwrap() {
                document = restored.document;
            }
            assert_eq!(document, start);
            for _ in 0..now {
                document = history.redo(&document).unwrap().unwrap().document;
            }
            assert_eq!(document, last);
        }
    }
    let counts = [refusals, idle, added, linked, moved, bundled];
    assert!(
        refusals > 100 && idle > 100 && added > 2_000 && linked > 500 && moved > 200 && bundled > 5,
        "{counts:?}"
    );
}

/// Changer un port laisse chaque bout de câble dans le même agrégat, ou hors de tous. Un agrégat garde tout, sauf un port.
fn check_bundles(before: &Document, after: &Document) {
    let bundles = |document: &Document| {
        let ends = document.links().iter().flat_map(|link| [&link.a, &link.b]);
        let bundle = |end: &End| {
            let port = end.interface.as_ref()?;
            let mut all = document.aggregates().iter();
            all.position(|one| one.device == end.device && one.members.contains(port))
        };
        ends.map(bundle).collect::<Vec<_>>()
    };
    assert_eq!(bundles(before), bundles(after));
    for (old, new) in before.aggregates().iter().zip(after.aggregates()) {
        let kept = old
            .members
            .iter()
            .filter(|port| new.members.contains(port))
            .count();
        let more = new.members.len() - kept;
        assert!(more <= 1 && (kept == old.members.len() || kept + 1 == old.members.len() && more == 1));
        let same = Aggregate {
            members: old.members.clone(),
            ..new.clone()
        };
        assert_eq!(same, *old);
    }
}

/// Un câble neuf ou rebranché va d'un équipement à un autre, sur des ports que nul autre n'avait, sauf s'ils sont partagés.
fn check_link(before: &Document, after: &Document, changed: &ObjectId) {
    let rank = after.links().iter().position(|link| link.id == *changed).unwrap();
    let link = &after.links()[rank];
    let old = before.links().iter().position(|link| link.id == *changed);
    // Rebranché, il garde son rang ; neuf, il est le dernier.
    assert_eq!(old.unwrap_or(before.links().len()), rank);
    assert_eq!(
        after.links().len(),
        before.links().len() + usize::from(old.is_none())
    );
    assert_ne!(link.a.device, link.b.device);
    for end in [&link.a, &link.b] {
        let Some(port) = &end.interface else { continue };
        // Le bout resté en place peut avoir une interface perdue, ou un port déjà en double.
        if old.is_some_and(|old| [&before.links()[old].a, &before.links()[old].b].contains(&end)) {
            continue;
        }
        let mut ports = after.device(&end.device).unwrap().interfaces.iter();
        let is_shared = ports.find(|one| one.id == *port).unwrap().shared;
        let others = before.links().iter().filter(|link| link.id != *changed);
        let mut others = others.flat_map(|link| [&link.a, &link.b]);
        assert!(is_shared || !others.any(|other| other == end));
    }
}

/// Invariants 1, 3 et 6 : la différence se défait exactement, ne cite rien d'absent, et ne vaut que pour ce document.
fn check(document: &Document, patch: &Patch, command: &Command) -> Document {
    let next = document.apply(patch).unwrap();
    assert_eq!(next.apply(&patch.reversed()).unwrap(), *document, "{command:?}");
    assert_eq!(patch.is_empty(), next == *document);
    assert!(dangling(&next).is_subset(&dangling(document)), "{command:?}");
    if !patch.is_empty() {
        assert!(next.apply(patch).is_err(), "{command:?}");
    }
    next
}
