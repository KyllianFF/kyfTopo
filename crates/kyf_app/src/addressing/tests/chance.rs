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
        // Prise quand même, elle est déjà dans sa plage.
        for one in own.uncounted.iter().filter(|one| !one.is_held) {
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

/// Ce qui se lit dans un texte : des adresses, et des blocs, par leur première adresse et leurs bits libres.
type Read = (Vec<u32>, Vec<(u32, u32)>);

/// Un texte, bien ou mal écrit, et tout ce que l'on y lit. `is_field` : dans un champ d'adresse, « 10.0.0.0/25 » bien écrit n'est pas un
/// bloc.
fn field(dice: &mut Dice, is_six: bool, is_field: bool) -> (String, Read) {
    let (text, all) = written(dice, is_six);
    // Un bloc se reconnaît à son masque : le seul du texte, et rien d'autre que lui.
    let block = text.split(' ').find_map(|word| {
        let (own, free) = word.trim_end_matches(',').split_once('/')?;
        let most: u32 = if is_six { 128 } else { 32 };
        let free = most.checked_sub(free.parse().ok()?)?;
        let own = (key(own.parse().ok()?).1 & 255) as u32;
        (free > 1 && own >> free << free == own).then_some((own, free))
    });
    let is_alone = is_field && !text.contains(' ');
    (text, (all, block.filter(|_| !is_alone).into_iter().collect()))
}

/// Un signe de suite, au hasard.
fn joint(dice: &mut Dice) -> &'static str {
    let all = ["-", " - ", "–", " – ", " à ", "à", " to ", "..", " … ", " au "];
    all[dice.draw(all.len() as u32) as usize]
}

fn written(dice: &mut Dice, is_six: bool) -> (String, Vec<u32>) {
    let (a, b) = (dice.draw(256), dice.draw(256));
    let [one, two] = [a, b].map(|own| text(is_six, own));
    let most = if is_six { 128 } else { 32 };
    let port = if is_six {
        format!("[{one}]:443")
    } else {
        format!("{one}:443")
    };
    let single = |text: String| (text, vec![a]);
    let short = |own: u32| {
        if is_six {
            format!("{own:x}")
        } else {
            own.to_string()
        }
    };
    let between = |a: u32, b: u32| (a.min(b)..=a.max(b)).collect::<Vec<u32>>();
    match dice.draw(22) {
        0 => single(one),
        1 | 2 => single(format!("{one}/{}", most - dice.draw(9))),
        3 => single(format!("{one} (VIP)")),
        4 => single(format!("{one}/{}", most + 1)),
        5 => (format!("{one}, {two}"), vec![a, b]),
        6 => (format!("{one}/{} puis {two}", most - 8), vec![a, b]),
        7 => single(port),
        8 => single(format!("http://{one}/")),
        9 => single(format!("{}%eth0", one.to_uppercase())),
        10 | 14 => (format!("{one}{}{two}", joint(dice)), between(a, b)),
        // Après une espace, « de » serait un mot.
        15 if is_six => (format!("{one}-{}", short(b)), between(a, b)),
        15 => (format!("{one}{}{}", joint(dice), short(b)), between(a, b)),
        16 => {
            let c = dice.draw(256);
            let start = text(is_six, 0);
            let start = &start[..start.len() - 1];
            let text = format!("{start}[{},{}-{}]", short(a), short(b), short(c));
            (text, [vec![a], between(b, c)].concat())
        }
        17 => (format!("{one}/{two}"), vec![a, b]),
        18 if !is_six => (format!("{one}, .{b}"), vec![a, b]),
        18 | 19 => (format!("{one},{}", short(b)), vec![a, b]),
        20 => {
            let free = dice.draw(8);
            let own = a >> free << free;
            (format!("DHCP {}/{}", text(is_six, own), most - free), vec![own])
        }
        11 => ("DHCP".to_owned(), Vec::new()),
        12 if !is_six => single(format!("010.000.000.{a:03}")),
        12 => single(format!("2001:0db8:0:0:0:0:0:{a:04x} ?")),
        _ => (String::new(), Vec::new()),
    }
}

/// La règle, tirée au hasard : ce qui apparaît quelque part n'est jamais libre, et tout le reste l'est.
#[test]
fn au_hasard_ce_qui_est_ecrit_quelque_part_n_est_jamais_libre() {
    let mut dice = Dice(23);
    for round in 0..500 {
        let is_six = round % 2 == 1;
        let most = if is_six { 128 } else { 32 };
        let (mut seen, mut blocks) = (vec![false; 256], Vec::new());
        let mut draw = |dice: &mut Dice, is_field: bool| {
            let (text, (all, inside)) = field(dice, is_six, is_field);
            all.iter().for_each(|own| seen[*own as usize] = true);
            blocks.extend(inside);
            text
        };
        let mut devices = Vec::new();
        for rank in 0..dice.draw(9) {
            let mut own = pc(&format!("PC-{rank}"), &draw(&mut dice, true));
            own = with_port(own, "eth0", PortNature::Physical, &draw(&mut dice, true));
            own.interfaces[0].details = kyf_model::noted(PortDetails {
                more_addresses: vec![draw(&mut dice, true)],
                ..PortDetails::default()
            });
            own.details = kyf_model::noted(DeviceDetails {
                gateway: if dice.draw(3) == 0 {
                    draw(&mut dice, false)
                } else {
                    String::new()
                },
                dns: if dice.draw(4) == 0 {
                    draw(&mut dice, false)
                } else {
                    String::new()
                },
                notes: if dice.draw(4) == 0 {
                    draw(&mut dice, false)
                } else {
                    String::new()
                },
                ..DeviceDetails::default()
            });
            devices.push(own);
        }
        let (mut vlans, mut apart) = (Vec::new(), Vec::new());
        for rank in 0..dice.draw(5) as u16 {
            let (own, free) = (dice.draw(256), dice.draw(9));
            // Sa première adresse ne dit que la plage ; une autre se dit elle-même.
            if own >> free << free != own {
                apart.push(own as usize);
            }
            let mut one = vlan(
                rank + 1,
                "V",
                &[&format!("{}/{}", text(is_six, own), most - free)],
            );
            one.id = id(&format!("v{rank}"));
            if dice.draw(4) == 0 {
                one.name = draw(&mut dice, false);
            }
            vlans.push(one);
        }
        apart.into_iter().for_each(|own| seen[own] = true);
        let own = own(devices, vlans);
        let ends = |range: &Range| {
            let (first, last) = range.subnet.ends();
            ((first.1 & 255) as u32, (last.1 & 255) as u32)
        };
        for at in 0..256 {
            // La plus petite plage qui la contient, et si elle peut y servir.
            let held = own
                .ranges
                .iter()
                .map(ends)
                .filter(|(first, last)| (*first..=*last).contains(&at));
            let range = held.min_by_key(|(first, last)| last - first);
            let is_usable =
                range.is_some_and(|(first, last)| last - first <= 1 || at != first && (is_six || at != last));
            // Un bloc plus petit que la plage retient toutes les siennes.
            let is_blocked = blocks.iter().any(|(own, free)| {
                let (from, to) = (*own, own + (1 << free) - 1);
                let is_inside =
                    |(first, last): (u32, u32)| first <= from && to <= last && to - from < last - first;
                (from..=to).contains(&at) && range.is_some_and(is_inside)
            });
            let expected = is_usable && !seen[at as usize] && !is_blocked;
            let address = ip(&text(is_six, at));
            let holds = |range: &&Range| {
                let mut gaps = range.content.gaps.iter();
                gaps.any(|(first, last)| (key(*first)..=key(*last)).contains(&key(address)))
            };
            let is_free = own.ranges.iter().any(|range| holds(&range));
            assert_eq!(is_free, expected, "tirage {round}, {address}");
            let said: Vec<String> = own
                .search(&address.to_string())
                .iter()
                .map(|line| own.tell(*line, "x").unwrap().spoken())
                .collect();
            let said = said.join(" ");
            assert_eq!(
                said.contains("Libre"),
                expected,
                "tirage {round}, {address} : {said}"
            );
            assert!(
                !seen[at as usize] || !said.contains("Pas sur ce schéma"),
                "{address} : {said}"
            );
        }
        for range in &own.ranges {
            let content = &range.content;
            let size = |(first, last): &Gap| key(*last).1 - key(*first).1 + 1;
            assert_eq!(
                content.free,
                content.gaps.iter().map(size).sum::<u128>(),
                "tirage {round}"
            );
            let doubts = content
                .doubts
                .iter()
                .map(|one| size(&(one.first, one.last)))
                .sum::<u128>();
            let nested: u128 = content
                .nested
                .iter()
                .map(|own| own.ends().1.1 - own.ends().0.1 + 1)
                .sum();
            if content.nested.is_empty() {
                let all = content.free + doubts + content.taken.len() as u128;
                assert_eq!(
                    all,
                    range.subnet.room(),
                    "tirage {round}, {}, {nested}",
                    range.subnet
                );
            }
        }
    }
}
