//! Les adresses écrites ailleurs que dans un champ d'adresse : un nom, une description, un DNS, une note. Et celles d'un champ mal écrit.
//!
//! Elles ne sont à personne, et ne comptent pas comme prises. Mais rien ne dit qu'elles sont libres : elles sont à vérifier.

use super::subnet::{Key, address, key};
use super::{Gap, Subnet};
use crate::addresses::read;
use crate::exporting::mask::{addresses_in, free_texts};
use kyf_exchange::to_drawio::Place;
use kyf_model::{Device, Document, Vlan};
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

/// Toutes celles d'un document, triées. Aucune n'y est deux fois.
pub(super) struct Mentions {
    all: Vec<(Key, Key, Mentioned)>,
}

impl Mentions {
    pub fn new(document: &Document) -> Self {
        let mut all = Vec::new();
        let mut add = |text: &str, place: Mentioned| {
            let found = addresses_in(text).into_iter();
            all.extend(found.map(|(first, last)| (key(first), key(last), place)));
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
        // Le tri garde l'ordre de lecture entre deux suites qui commencent pareil.
        all.sort_by_key(|(first, _, _)| *first);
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
        Self { all }
    }

    /// Où cette adresse est écrite, si elle l'est.
    pub fn place(&self, address: IpAddr) -> Option<Mentioned> {
        let at = key(address);
        self.within(at, at).next().map(|(_, _, place)| place)
    }

    /// Celles qui sont entre ces deux-là, compris.
    fn within(&self, from: Key, to: Key) -> impl Iterator<Item = (Key, Key, Mentioned)> {
        let start = self.all.partition_point(|(_, last, _)| *last < from);
        let all = self.all[start..]
            .iter()
            .take_while(move |(first, _, _)| *first <= to);
        all.map(move |(first, last, place)| ((*first).max(from), (*last).min(to), *place))
    }

    /// Ces trous, sans elles, et elles à part.
    pub fn split(&self, gaps: Vec<Gap>) -> (Vec<Gap>, Vec<Doubt>) {
        let (mut left, mut doubts) = (Vec::with_capacity(gaps.len()), Vec::new());
        for gap in gaps {
            let (from, to) = (key(gap.0), key(gap.1));
            let mut next = Some(from);
            for (first, last, place) in self.within(from, to) {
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
