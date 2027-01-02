use super::*;
use std::collections::BTreeMap;

/// Toujours les mêmes tirages, d'un essai à l'autre.
struct Dice(u64);

impl Dice {
    fn draw(&mut self, most: u32) -> u32 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as u32 % most
    }
}

/// Le même calcul, sans malice : chaque adresse de chaque plage est regardée une par une. En IPv4 ou en IPv6, les 256 dernières seulement.
struct Naive {
    /// Les plages : premier, masque (en bits libres).
    ranges: Vec<(u32, u32)>,
    taken: BTreeMap<u32, usize>,
}

impl Naive {
    fn holder(&self, address: u32) -> Option<(u32, u32)> {
        let held = self
            .ranges
            .iter()
            .copied()
            .filter(|(first, free)| (*first..first + (1 << free)).contains(&address));
        held.min_by_key(|(_, free)| *free)
    }

    /// Les prises, puis les libres, de cette plage.
    fn of(&self, (first, free): (u32, u32), is_six: bool) -> (Vec<u32>, Vec<u32>) {
        let end = first + (1 << free) - 1;
        let all = (first..=end).filter(|own| {
            let is_edge = free > 1 && (*own == first || *own == end && !is_six);
            // La toute première d'IPv6, `::`, et sa boucle locale n'existent pas ici : les plages commencent plus loin.
            !is_edge && self.holder(*own) == Some((first, free))
        });
        all.partition(|own| self.taken.contains_key(own))
    }
}

fn text(is_six: bool, own: u32) -> String {
    if is_six {
        format!("2001:db8::{own:x}")
    } else {
        format!("10.0.0.{own}")
    }
}

/// Une adresse par trou ou par prise : tout ce que dit une plage, déplié.
fn flat(range: &Range) -> (Vec<String>, Vec<String>) {
    let taken = range.content.taken.iter().map(|one| one.address.to_string());
    let gaps = range.content.gaps.iter().flat_map(|(first, last)| {
        let (first, last) = (key(*first), key(*last));
        (first.1..=last.1).map(move |own| address((first.0, own)).to_string())
    });
    (taken.collect(), gaps.collect())
}

#[test]
fn au_hasard_le_calcul_dit_comme_celui_qui_regarde_tout() {
    let mut dice = Dice(11);
    for round in 0..600 {
        let is_six = round % 2 == 1;
        let most = if is_six { 128 } else { 32 };
        let mut naive = Naive {
            ranges: Vec::new(),
            taken: BTreeMap::new(),
        };
        for _ in 0..dice.draw(7) {
            let free = dice.draw(9);
            let first = dice.draw(256) >> free << free;
            if !naive.ranges.contains(&(first, free)) {
                naive.ranges.push((first, free));
            }
        }
        let mut devices = Vec::new();
        for rank in 0..dice.draw(30) {
            let own = dice.draw(256);
            *naive.taken.entry(own).or_default() += 1;
            devices.push(pc(&format!("PC-{rank}"), &text(is_six, own)));
        }
        // Toutes dans des VLAN différents, et pas dans l'ordre.
        let vlans: Vec<Vlan> = naive
            .ranges
            .iter()
            .enumerate()
            .map(|(rank, (first, free))| {
                let subnet = format!("{}/{}", text(is_six, *first), most - free);
                vlan((rank * 7 % 50 + 1) as u16, &format!("V{rank}"), &[&subnet])
            })
            .collect();
        let own = own(devices, vlans);
        assert_eq!(own.ranges.len(), naive.ranges.len());
        for (first, free) in &naive.ranges {
            let subnet = Subnet::of(ip(&text(is_six, *first)), most - free).unwrap();
            let range = range(&own, &subnet.to_string());
            let (taken, gaps) = naive.of((*first, *free), is_six);
            let spell = |all: &[u32]| -> Vec<String> {
                let all = all.iter().map(|own| ip(&text(is_six, *own)).to_string());
                all.collect()
            };
            let (own_taken, own_gaps) = flat(range);
            assert_eq!(own_taken, spell(&taken), "tirage {round}, {subnet}");
            assert_eq!(own_gaps, spell(&gaps), "tirage {round}, {subnet}");
            assert_eq!(range.content.free, gaps.len() as u128, "tirage {round}, {subnet}");
        }
    }
}

/// Les masques des équipements aussi se tirent : chaque adresse est quelque part, une fois et une seule.
#[test]
fn au_hasard_aucune_adresse_ne_se_perd() {
    let mut dice = Dice(5);
    for round in 0..400 {
        let devices: Vec<Device> = (0..dice.draw(25))
            .map(|rank| {
                let own = text(false, dice.draw(256));
                let mask = [String::new(), format!("/{}", dice.draw(33))];
                let mask = &mask[dice.draw(3).min(1) as usize];
                pc(&format!("PC-{rank}"), &format!("{own}{mask}"))
            })
            .collect();
        let count = devices.len();
        let subnet = format!("10.0.0.0/{}", 24 + dice.draw(9));
        let own = own(devices, vec![vlan(10, "Un", &[&subnet])]);
        let mut seen = vec![0; count];
        for taken in own.ranges.iter().flat_map(|range| &range.content.taken) {
            for holder in &taken.holders {
                seen[holder.device] += 1;
            }
        }
        for one in &own.uncounted {
            if let Source::Holder(holder) = one.source {
                seen[holder.device] += 1;
            }
        }
        assert!(seen.iter().all(|times| *times == 1), "tirage {round} : {seen:?}");
        for range in own.ranges.iter().filter(|range| range.vlan.is_none()) {
            assert!(!range.content.taken.is_empty(), "tirage {round}");
        }
    }
}
