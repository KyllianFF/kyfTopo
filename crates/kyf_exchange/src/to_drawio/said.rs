//! Ce que les étiquettes du plan disent des ports. L'étiquette d'un faisceau parle pour tous ses câbles, même ceux qui voulaient se taire,
//! et se tait pour tous si le premier se tait.

use kyf_layout::{CableLabels, GroupKind, Layout, PortLabel};
use kyf_model::{Aggregate, Document, End, Interface, Link, ObjectId};
use std::collections::{HashMap, HashSet};

/// Un port dans tout le schéma : son équipement, et le sien.
type Key<'a> = (&'a ObjectId, &'a ObjectId);

fn key(end: &End) -> Option<Key<'_>> {
    Some((&end.device, end.interface.as_ref()?))
}

/// Les ports et les agrégats que le plan nomme.
#[derive(Default)]
pub struct SaidPorts<'a> {
    ports: HashSet<Key<'a>>,
    aggregates: HashSet<Key<'a>>,
    /// Pour chaque câble du tracé, si une étiquette parle de ses ports.
    cables: Vec<bool>,
}

impl<'a> SaidPorts<'a> {
    /// `labels` : les étiquettes de ce document et de ce tracé.
    pub fn new(document: &'a Document, layout: &Layout, labels: &[CableLabels]) -> Self {
        let settings = document.labels();
        let shows = |link: &Link| link.shows_ports.unwrap_or(settings.ports && !settings.compact);
        let links: Vec<Option<&Link>> = layout
            .cables
            .iter()
            .map(|cable| document.links().get(cable.link))
            .collect();
        let mut said = Self {
            cables: links.iter().map(|link| link.is_some_and(shows)).collect(),
            ..Self::default()
        };
        let names = Names::new(document);
        let mut listed = HashSet::new();
        let link = |cable: usize| links.get(cable).copied().flatten();
        for (rank, label) in labels.iter().enumerate() {
            let Some(own) = link(rank) else { continue };
            let group = label.group.and_then(|group| layout.groups.get(group));
            let bundle = group.filter(|group| group.kind == GroupKind::Aggregate && group.cables.len() > 1);
            if label.ports.iter().any(Option::is_some) {
                for cable in bundle.map_or(&label.cables, |bundle| &bundle.cables) {
                    if let Some(own) = said.cables.get_mut(*cable) {
                        *own = true;
                    }
                }
            }
            for (side, text) in label.ports.iter().enumerate() {
                let Some(text) = text else { continue };
                let end = [&own.a, &own.b][side];
                if let Some(bundle) = bundle {
                    let ends = bundle.cables.iter().filter_map(|cable| {
                        let link = link(*cable)?;
                        Some(if link.a.device == end.device {
                            &link.a
                        } else {
                            &link.b
                        })
                    });
                    said.add(&names, &mut listed, text, end, ends);
                } else {
                    // Des câbles parallèles : ce bout-ci est leur départ s'ils partent du même équipement.
                    let ends = label.cables.iter().filter_map(|cable| {
                        let link = link(*cable)?;
                        let is_start = (link.a.device == own.a.device) == (side == 0);
                        Some(if is_start { &link.a } else { &link.b })
                    });
                    said.add(&names, &mut listed, text, end, ends);
                }
            }
            let Some(vlan) = &label.vlan else { continue };
            // Des câbles parallèles aux réglages différents : l'étiquette dit d'abord de quels ports elle parle.
            if vlan.prefix.is_some() {
                let ends = vlan.cables.iter().filter_map(|cable| link(*cable));
                said.ports
                    .extend(ends.flat_map(|link| [&link.a, &link.b]).filter_map(key));
            }
            // En compact, elle dit l'agrégat.
            if settings.compact {
                let owners = [&own.a, &own.b].into_iter().filter_map(|end| names.owner(end));
                said.aggregates
                    .extend(owners.map(|group| (&group.device, &group.id)));
            }
        }
        said
    }

    /// Ajoute ce que dit l'étiquette d'un bout. `ends` : les bouts des câbles pour lesquels elle parle, s'il y en a d'autres. `listed` : les
    /// agrégats dont les ports sont déjà ajoutés.
    fn add(
        &mut self,
        names: &Names<'a>,
        listed: &mut HashSet<Key<'a>>,
        text: &PortLabel,
        end: &'a End,
        ends: impl Iterator<Item = &'a End>,
    ) {
        let says = |key: &Key| names.ports.get(key).is_some_and(|port| says(text, &port.name));
        // Le texte d'un agrégat dit son nom et tous ses ports, câblés ou non, et rien d'autre.
        if let Some(group) = names.owner(end).filter(|group| is_about(text, group)) {
            let own = (&group.device, &group.id);
            self.aggregates.insert(own);
            if listed.insert(own) {
                let members = group.members.iter().map(|port| (&group.device, port));
                self.ports.extend(members.filter(says));
            }
            return;
        }
        let mut ends = ends.peekable();
        let alone = ends.peek().is_none().then_some(end);
        self.ports.extend(ends.chain(alone).filter_map(key).filter(says));
    }

    /// Vrai si le plan dit le nom de ce port, au bout de ce câble du tracé.
    pub fn has(&self, cable: usize, end: &End) -> bool {
        self.cables.get(cable) == Some(&true) && key(end).is_some_and(|key| self.ports.contains(&key))
    }

    /// Vrai si le plan dit le nom de ce port, où que ce soit.
    pub fn has_port(&self, device: &ObjectId, port: &ObjectId) -> bool {
        self.ports.contains(&(device, port))
    }

    /// Vrai si le plan dit le nom de cet agrégat.
    pub fn has_aggregate(&self, group: &Aggregate) -> bool {
        self.aggregates.contains(&(&group.device, &group.id))
    }
}

/// Vrai si cette étiquette est celle de l'agrégat, `Po12 (G1/0/1–4)`, et non celle de quelques ports.
fn is_about(label: &PortLabel, group: &Aggregate) -> bool {
    let line = label.full.as_ref().or(label.lines.first());
    line.is_some_and(|line| {
        let rest = line.strip_prefix(group.name.as_str());
        let is_own =
            rest.is_some_and(|rest| rest.is_empty() || rest.starts_with(" (") || rest.starts_with(" · "));
        is_own || (label.lines.len() == 1 && line.contains('…'))
    })
}

/// Vrai si cette étiquette dit ce nom. Entière, elle dit tous les siens, parfois en plage : `G1/0/1–4`. Coupée, il faut l'y lire.
fn says(label: &PortLabel, name: &str) -> bool {
    let own = label
        .full
        .iter()
        .chain(label.lines.iter().filter(|_| label.full.is_none()));
    if own.clone().all(|line| !line.contains('…')) {
        return true;
    }
    let is_end = |rest: &str| !rest.starts_with(|one: char| one.is_alphanumeric());
    own.clone().any(|line| {
        let is_first = line.strip_prefix(name).is_some_and(is_end);
        // Plusieurs lignes : un nom chacune.
        is_first
            || (label.lines.len() == 1
                && line
                    .match_indices(name)
                    .any(|(at, _)| is_end(&line[at + name.len()..])))
    })
}

/// Retrouve un port et son agrégat.
struct Names<'a> {
    ports: HashMap<Key<'a>, &'a Interface>,
    owners: HashMap<Key<'a>, &'a Aggregate>,
}

impl<'a> Names<'a> {
    fn new(document: &'a Document) -> Self {
        let devices = document.devices().iter();
        let ports = devices.flat_map(|device| {
            device
                .interfaces
                .iter()
                .map(|port| ((&device.id, &port.id), port))
        });
        // Le premier agrégat d'un port compte, comme sur le plan.
        let mut owners = HashMap::new();
        for group in document.aggregates() {
            for port in &group.members {
                owners.entry((&group.device, port)).or_insert(group);
            }
        }
        Self {
            ports: ports.collect(),
            owners,
        }
    }

    fn owner(&self, end: &'a End) -> Option<&'a Aggregate> {
        self.owners.get(&key(end)?).copied()
    }
}
