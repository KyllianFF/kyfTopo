//! Chercher dans l'adressage : une adresse ou son début, un équipement, un VLAN par son nom ou son numéro.

use super::lines::add_taken;
use super::{Addressing, Line, Range, Source, Subnet, Taken};
use crate::addresses::read;
use kyf_model::fold;
use std::net::IpAddr;

/// Ce que l'on cherche.
enum Asked {
    /// Une adresse entière.
    Address(IpAddr),
    /// Toute une plage : « 10.0.10.0/24 ».
    Subnet(Subnet),
    /// Un bout de texte, sans casse ni accents, et le numéro de VLAN que ce peut être.
    Words(String, Option<u16>),
}

impl Asked {
    fn new(text: &str) -> Self {
        match read(text) {
            Ok(own) => {
                let subnet = own.prefix.and_then(|prefix| Subnet::of(own.address, prefix));
                // « 10.0.10.7/24 » est une adresse, et « 10.0.10.0/24 » une plage.
                match subnet.filter(|subnet| !subnet.gives(super::key(own.address))) {
                    Some(subnet) => Self::Subnet(subnet),
                    None => Self::Address(own.address),
                }
            }
            Err(_) => Self::Words(fold(text), text.parse().ok()),
        }
    }

    /// Vrai si toute cette plage répond : on a dit son VLAN.
    fn is_range(&self, own: &Range) -> bool {
        match self {
            Self::Address(_) => false,
            Self::Subnet(subnet) => subnet.holds(own.subnet),
            Self::Words(text, number) => own.vlan.as_ref().is_some_and(|vlan| {
                Some(vlan.number.number()) == *number
                    || vlan.name.as_ref().is_some_and(|name| fold(name).contains(text))
            }),
        }
    }

    fn is_address(&self, address: IpAddr) -> bool {
        match self {
            Self::Address(own) => *own == address,
            Self::Subnet(subnet) => subnet.has(address),
            Self::Words(text, _) => address.to_string().contains(text),
        }
    }
}

impl Addressing {
    /// Ce que l'on trouve, prêt à montrer : combien d'adresses, puis chacune. Une adresse que personne n'a répond quand même. Vide si l'on
    /// ne cherche rien.
    pub fn search(&self, text: &str) -> Vec<Line> {
        let text = text.trim();
        if text.is_empty() {
            return Vec::new();
        }
        let asked = Asked::new(text);
        // Le nom de chaque équipement ne se lit qu'une fois : il peut avoir des centaines d'adresses.
        let names: Vec<bool> = match &asked {
            Asked::Words(text, _) => {
                let all = self.document.devices().iter();
                all.map(|device| fold(&device.name).contains(text)).collect()
            }
            _ => vec![false; self.document.devices().len()],
        };
        // « 20 » est d'abord un VLAN, puis un bout de « PC-201 ».
        let (mut whole, mut found) = (Vec::new(), Vec::new());
        for (range, own) in self.ranges.iter().enumerate() {
            // Deux VLAN qui ont la même plage ont les mêmes adresses : elles ne se montrent qu'une fois, sauf si l'on demande l'un d'eux.
            let is_whole = asked.is_range(own);
            let is_twin = self.ranges[..range]
                .iter()
                .any(|other| other.subnet == own.subnet);
            if is_twin && !is_whole {
                continue;
            }
            let is_asked = |one: &Taken| {
                is_whole || asked.is_address(one.address) || one.holders.iter().any(|own| names[own.device])
            };
            let taken = own.content.taken.iter().enumerate();
            for (taken, _) in taken.filter(|(_, one)| is_asked(one)) {
                let all = if is_whole { &mut whole } else { &mut found };
                add_taken(range, taken, &own.content, all);
            }
        }
        whole.append(&mut found);
        let mut found = whole;
        for (rank, one) in self.uncounted.iter().enumerate() {
            let is_named = matches!(one.source, Source::Holder(own) if names[own.device]);
            let is_said = match &asked {
                Asked::Words(text, _) => fold(&one.text).contains(text),
                _ => one.address.is_some_and(|address| asked.is_address(address)),
            };
            if is_named || is_said {
                self.add_left(rank, &mut found);
            }
        }
        if let (true, Asked::Address(address)) = (found.is_empty(), &asked) {
            return vec![Line::Asked(*address)];
        }
        let is_one = |line: &&Line| matches!(line, Line::Taken { .. } | Line::Left(_));
        let count = found.iter().filter(is_one).count();
        found.insert(0, Line::Count(count));
        found
    }
}
