//! Les adresses écrites ailleurs que dans un champ d'adresse : un nom, une description, un DNS, une note. Et celles d'un champ mal écrit.
//!
//! Elles ne sont à personne, et ne comptent pas comme prises. Mais rien ne dit qu'elles sont libres : elles sont à vérifier.
//!
//! Un bloc, « DHCP 10.0.10.128/25 », retient toutes les siennes dans une plage plus grande. Dans la sienne, « LAN 10.0.10.0/24 » n'est que
//! son nom.

use super::subnet::{Key, address, key};
use super::{Gap, Subnet, spans};
use crate::addresses::read;
use crate::exporting::mask::free_texts;
use kyf_exchange::to_drawio::Place;
use kyf_model::{Device, Document, Vlan};
use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::net::IpAddr;

/// Où une adresse est écrite.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mentioned {
    /// Sur un équipement : son rang.
    Device(usize),
    /// Sur un VLAN : son rang.
    Vlan(usize),
    /// Ailleurs sur le schéma.
    Text(Option<Place>),
}

/// Des adresses qui se suivent, ni prises ni sûrement libres.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Doubt {
    /// La première.
    pub first: IpAddr,
    /// La dernière, souvent la même.
    pub last: IpAddr,
    /// Où elles sont écrites ; le premier endroit, s'il y en a plusieurs.
    pub place: Mentioned,
}

/// Toutes celles d'un document.
pub(super) struct Mentions {
    /// Triées. Aucune n'y est deux fois.
    all: Vec<(Key, Key, Mentioned)>,
    /// Les blocs, et le premier endroit où chacun est écrit.
    blocks: BTreeMap<Subnet, Mentioned>,
    /// Les longues suites, avec la plage de leurs deux bouts. Elles ne retiennent rien dans les plages plus petites qu'elle contient.
    far: BTreeMap<Subnet, Vec<(Key, Key, Mentioned)>>,
}

/// Les mêmes, triées, et chaque adresse une seule fois. À égalité, la première lue.
fn apart(mut all: Vec<(Key, Key, Mentioned)>) -> Vec<(Key, Key, Mentioned)> {
    all.sort_by_key(|(first, last, _)| (*first, Reverse(*last)));
    let mut before: Option<Key> = None;
    all.retain_mut(|(first, last, _)| {
        if let Some((is_six, bits)) = before.filter(|before| *first <= *before) {
            if *last <= (is_six, bits) {
                return false;
            }
            *first = (is_six, bits + 1);
        }
        before = Some(*last);
        true
    });
    all
}

impl Mentions {
    /// `shared` : la plus petite plage de ces deux adresses, si c'est la même.
    pub fn new(document: &Document, shared: impl Fn(Key, Key) -> Option<Subnet>) -> Self {
        let (mut all, mut blocks) = (Vec::new(), BTreeMap::new());
        let mut far: BTreeMap<Subnet, Vec<(Key, Key, Mentioned)>> = BTreeMap::new();
        let mut add = |text: &str, place: Mentioned| {
            let found = spans::read_all(text);
            all.extend(found.all.into_iter().map(|(first, last)| (first, last, place)));
            for (first, last) in found.far {
                if let Some(range) = shared(first, last) {
                    far.entry(range).or_default().push((first, last, place));
                }
            }
            for block in found.blocks {
                blocks.entry(block).or_insert(place);
            }
        };
        // L'équipement d'abord : de là, on peut y aller.
        for (rank, device) in document.devices().iter().enumerate() {
            on_device(device, &mut |text| add(text, Mentioned::Device(rank)));
        }
        for (rank, vlan) in document.vlans().iter().enumerate() {
            on_vlan(vlan, &mut |text| add(text, Mentioned::Vlan(rank)));
        }
        for (place, text) in free_texts(document) {
            add(text, Mentioned::Text(place));
        }
        Self {
            all: apart(all),
            blocks,
            far,
        }
    }

    /// Où cette adresse est écrite, seule ou dans une suite ou un bloc. `range` : la plus petite plage qui la contient.
    pub fn place(&self, address: IpAddr, range: Option<Subnet>) -> Option<Mentioned> {
        let at = key(address);
        let own = self.within(at, at).next().map(|(_, _, place)| place);
        let in_block = || {
            let all = self.blocks.iter().filter(|(own, _)| {
                own.has_key(at) && range.is_none_or(|range| range.holds(**own) && range != **own)
            });
            all.max_by_key(|(own, _)| own.prefix()).map(|(_, place)| *place)
        };
        let in_far = || {
            let all = self.far.get(&range?)?;
            let own = all.iter().find(|(first, last, _)| (*first..=*last).contains(&at));
            own.map(|(_, _, place)| *place)
        };
        own.or_else(in_far).or_else(in_block)
    }

    /// Celles de cette plage, avec ses longues suites et les blocs plus petits qu'elle.
    fn of(&self, range: Subnet) -> Vec<(Key, Key, Mentioned)> {
        let (first, last) = range.ends();
        let mut all: Vec<_> = self.within(first, last).collect();
        let count = all.len();
        let after = self.blocks.range(range..).skip_while(|(own, _)| **own == range);
        let inside = after.take_while(|(own, _)| range.holds(**own));
        all.extend(inside.map(|(own, place)| (own.ends().0, own.ends().1, *place)));
        all.extend(self.far.get(&range).into_iter().flatten());
        if all.len() > count { apart(all) } else { all }
    }

    /// Celles qui sont entre ces deux-là, compris.
    fn within(&self, from: Key, to: Key) -> impl Iterator<Item = (Key, Key, Mentioned)> {
        within(&self.all, from, to)
    }

    /// Les trous de cette plage, sans elles, et elles à part.
    pub fn split(&self, range: Subnet, gaps: Vec<Gap>) -> (Vec<Gap>, Vec<Doubt>) {
        let own = self.of(range);
        let (mut left, mut doubts) = (Vec::with_capacity(gaps.len()), Vec::new());
        for gap in gaps {
            let (from, to) = (key(gap.0), key(gap.1));
            let mut next = Some(from);
            for (first, last, place) in within(&own, from, to) {
                if let Some(start) = next.filter(|start| *start < first) {
                    left.push((address(start), address((first.0, first.1 - 1))));
                }
                doubts.push(Doubt {
                    first: address(first),
                    last: address(last),
                    place,
                });
                next = (last < to).then(|| (last.0, last.1 + 1));
            }
            left.extend(next.map(|start| (address(start), gap.1)));
        }
        (left, doubts)
    }
}

/// Celles qui sont entre ces deux-là, compris.
fn within(all: &[(Key, Key, Mentioned)], from: Key, to: Key) -> impl Iterator<Item = (Key, Key, Mentioned)> {
    let start = all.partition_point(|(_, last, _)| *last < from);
    let all = all[start..].iter().take_while(move |(first, _, _)| *first <= to);
    all.map(move |(first, last, place)| ((*first).max(from), (*last).min(to), *place))
}

/// Tous les textes de cet équipement, sauf une adresse bien écrite dans son champ : celle-là est prise.
fn on_device(device: &Device, add: &mut impl FnMut(&str)) {
    let mut field = |text: &str| {
        if read(text).is_err() {
            add(text);
        }
    };
    device.address.iter().for_each(|text| field(text));
    for port in &device.interfaces {
        let more = port.details.iter().flat_map(|own| &own.more_addresses);
        port.address.iter().chain(more).for_each(|text| field(text));
    }
    add(&device.name);
    for port in &device.interfaces {
        add(&port.name);
        let texts = port.details.iter().flat_map(|own| own.texts());
        texts.for_each(|(_, _, text)| add(text));
    }
    if let Some(own) = &device.details {
        own.texts().iter().for_each(|(_, _, text)| add(text));
        let members = own.members.iter().flat_map(|one| one.texts());
        members.for_each(|(_, _, text)| add(text));
        let properties = own.properties.iter().flat_map(|one| one.texts());
        properties.for_each(|(_, _, text)| add(text));
        own.tags.iter().for_each(|text| add(text));
    }
}

/// Ceux d'un VLAN. « 10.0.10.0/24 » n'y est que sa plage ; « 10.0.10.1/24 » dit aussi une adresse.
fn on_vlan(vlan: &Vlan, add: &mut impl FnMut(&str)) {
    add(&vlan.name);
    let Some(own) = &vlan.details else { return };
    own.texts().iter().for_each(|(_, _, text)| add(text));
    for text in &own.subnets {
        let subnet = read(text).ok().and_then(|own| {
            let subnet = Subnet::of(own.address, own.prefix?)?;
            Some((subnet, own.address))
        });
        if subnet.is_none_or(|(subnet, own)| subnet.ends().0 != key(own)) {
            add(text);
        }
    }
}
