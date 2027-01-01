//! Au hasard : le fichier ne dit rien que les étiquettes du plan ne disent, et `leaks` n'oublie rien.
//!
//! Chaque valeur du document est un mot qui n'arrive qu'une fois : le retrouver dans le fichier suffit à savoir d'où il vient.

use super::random::Random;
use super::*;
use std::collections::BTreeSet;

/// Les schémas tirés à chaque série. Pour en essayer plus : `KYFTOPO_ESSAIS=100000`.
const COUNT: u64 = 400;
/// Ce qui suit chaque nom : une adresse, que `leaks` doit voir quand les adresses sont masquées.
const ADDRESS: &str = "10.9.9.9";

/// Donne à chaque texte et à chaque nombre une valeur à lui.
#[derive(Default)]
struct Tags {
    words: usize,
    vlan: u16,
    speed: u32,
}

impl Tags {
    fn word(&mut self, start: &str) -> String {
        self.words += 1;
        format!("{start}{}x", self.words)
    }

    /// Le nom d'un port, d'un agrégat ou d'un VLAN.
    fn name(&mut self, start: &str) -> String {
        format!("{} {ADDRESS}", self.word(start))
    }

    /// De 1007 à 4094 : aucun autre nombre du fichier n'a quatre chiffres dans des données.
    fn vlan(&mut self) -> VlanId {
        self.vlan = (self.vlan + 7) % 3_080;
        VlanId::new(1_000 + self.vlan).unwrap()
    }

    fn speed(&mut self) -> Option<Speed> {
        self.speed += 1;
        Speed::from_mbits(self.speed * 1_000)
    }

    fn vlans(&mut self, random: &mut Random) -> Option<PortVlans> {
        if random.chance(4) {
            return None;
        }
        let count = random.one(&[0, 1, 3, 12]);
        let list: Vec<String> = (0..count)
            .map(|_| {
                let first = self.vlan();
                if random.chance(5) {
                    format!("{first}-{}", (first.number() + 3).min(VlanId::MAX))
                } else {
                    first.to_string()
                }
            })
            .collect();
        Some(PortVlans {
            mode: random.one(&[PortMode::Access, PortMode::Trunk, PortMode::Hybrid]),
            untagged: random.chance(2).then(|| self.vlan()),
            tagged: VlanList::parse(&list.join(",")),
            voice: None,
        })
    }
}

/// Peu d'équipements et beaucoup de câbles entre eux : des faisceaux, des agrégats, des ports partagés.
fn document(random: &mut Random) -> Document {
    let mut tags = Tags::default();
    let mut devices = Vec::new();
    let mut groups = Vec::new();
    let mut last = None;
    for rank in 0..2 + random.below(4) {
        let place = Position {
            x: random.below(4) as f64 * 260.0 + rank as f64 * 9.0,
            y: random.below(4) as f64 * 260.0,
        };
        let mut device = Device::new(id(&tags.word("Id")), "switch", tags.word("Nom"), place);
        device.address = random.chance(2).then(|| format!("10.77.{rank}.1/24"));
        for port in 0..1 + random.below(5) {
            let name = if random.chance(6) {
                String::new()
            } else {
                tags.name("Port")
            };
            let mut one = Interface::new(id(&tags.word("Id")), name);
            one.address = random
                .chance(2)
                .then(|| format!("10.77.{rank}.{}/30", 100 + port));
            one.speed = if random.chance(2) { tags.speed() } else { None };
            // Parfois les mêmes que le port d'avant.
            if last.is_none() || !random.chance(4) {
                last = tags.vlans(random);
            }
            one.vlans.clone_from(&last);
            device.interfaces.push(one);
        }
        if random.chance(3) && device.interfaces.len() > 1 {
            let members = device.interfaces.iter().take(2).map(|port| port.id.clone());
            let (own, name) = (id(&tags.word("Id")), tags.name("Agr"));
            let mut group = Aggregate::new(own, device.id.clone(), name, members.collect());
            group.vlans = tags.vlans(random);
            groups.push(group);
        }
        devices.push(device);
    }
    let mut links = Vec::new();
    for _ in 0..1 + random.below(8) {
        let a = random.below(devices.len().min(3));
        let b = if random.chance(9) {
            a
        } else {
            (a + 1 + random.below(devices.len() - 1)) % devices.len()
        };
        let mut end = |rank: usize| {
            let device = &devices[rank];
            let port = random.below(device.interfaces.len());
            End {
                device: device.id.clone(),
                interface: (!random.chance(6)).then(|| device.interfaces[port].id.clone()),
            }
        };
        let (from, to) = (end(a), end(b));
        let medium = random.one(&[Medium::Copper, Medium::SingleModeFiber, Medium::Virtual]);
        let mut link = Link::new(id(&tags.word("Id")), from, to, medium);
        link.speed = if random.chance(2) { tags.speed() } else { None };
        link.shows_ports = random.one(&[None, Some(true), Some(false)]);
        link.shape = random.one(&[None, Some(CableShape::Curved), Some(CableShape::Straight)]);
        if a == b {
            link.waypoints = vec![at(900.0), at(1_500.0)];
        }
        links.push(link);
    }
    let vlans = (0..random.below(4)).map(|_| Vlan {
        id: id(&tags.word("Id")),
        number: tags.vlan(),
        name: if random.chance(4) {
            String::new()
        } else {
            tags.name("Vlan")
        },
        color: None,
        details: None,
    });
    let vlans = vlans.collect();
    Document::new("Titre", devices, links)
        .unwrap()
        .with_aggregates(groups)
        .unwrap()
        .with_vlans(vlans)
        .unwrap()
        .with_labels(LabelSettings {
            ports: random.chance(2),
            vlans: random.one(&[VlanLabels::Hidden, VlanLabels::Modes, VlanLabels::All]),
            addresses: random.chance(2),
            bundle_speeds: random.chance(2),
            compact: random.chance(4),
        })
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    let words = text.split(|one: char| !one.is_alphanumeric());
    words.filter(|word| !word.is_empty())
}

/// Un mot de [`Tags`], et ce qu'il nomme.
fn tag(word: &str) -> Option<&str> {
    let (start, rest) = word.split_at(word.find(|one: char| one.is_ascii_digit())?);
    let is_own = rest
        .strip_suffix('x')
        .is_some_and(|rank| rank.parse::<usize>().is_ok());
    (is_own && ["Id", "Nom", "Port", "Agr", "Vlan"].contains(&start)).then_some(start)
}

fn is_vlan(word: &str) -> bool {
    word.len() == 4 && word.parse::<u16>().is_ok_and(|number| number > 1_000)
}

/// Les textes et les données du fichier, avec le nom de leur attribut. Le style n'a que des nombres et des images.
fn values(text: &str) -> Vec<(String, String)> {
    let xml = roxmltree::Document::parse(text).unwrap();
    let attributes = xml.descendants().flat_map(|node| node.attributes());
    let attributes = attributes.filter(|one| one.name() != "style");
    // Une étiquette est elle-même du HTML.
    let clear = |value: &str| {
        ["<", ">", "&nbsp;"]
            .iter()
            .fold(value.to_owned(), |text, one| text.replace(one, " "))
    };
    attributes
        .map(|one| (one.name().to_owned(), clear(one.value())))
        .collect()
}

/// Ce que dit un fichier : ses textes et ses données, avec leur nom, et son compte rendu.
type Written = (Vec<(String, String)>, Report);

/// `write` écrit le schéma et déplie le fichier.
pub(crate) fn check_plans(write: impl Fn(&Document, &kyf_layout::Layout, &Options) -> Written) {
    let count = std::env::var("KYFTOPO_ESSAIS")
        .ok()
        .and_then(|count| count.parse().ok());
    for seed in 0..count.unwrap_or(COUNT) {
        check_plan(seed, &write);
    }
}

fn check_plan(seed: u64, write: &impl Fn(&Document, &kyf_layout::Layout, &Options) -> Written) {
    let random = &mut Random::new(seed);
    let document = document(random);
    let options = Options {
        hide_names: random.chance(2),
        hide_addresses: random.chance(2),
        legend: random.chance(2),
        ..Options::default()
    };
    let layout = kyf_layout::layout(&document);
    let (values, report) = write(&document, &layout, &options);
    let settings = document.labels();

    // Tout ce que disent les étiquettes, même celles qui n'ont pas de place.
    let mut plan = vec!["Titre".to_owned()];
    for device in document.devices() {
        let label = kyf_layout::device_label(&document, device);
        plan.extend((!options.hide_names).then(|| label.name.to_owned()));
        plan.extend(
            label
                .address
                .filter(|_| !options.hide_addresses)
                .map(str::to_owned),
        );
    }
    for label in kyf_layout::cable_labels(&document, &layout) {
        plan.extend(label.ports.iter().flatten().flat_map(|port| port.lines.clone()));
        plan.extend(label.vlan.map(|vlan| vlan.line(false)));
    }
    if options.legend && settings.vlans != VlanLabels::Hidden && !settings.compact {
        let vlans = document.vlans().iter();
        plan.extend(vlans.map(|vlan| format!("{} {}", vlan.number, vlan.name)));
    }
    let plan_words: BTreeSet<&str> = plan.iter().flat_map(|line| words(line)).collect();
    let is_said = |word: &str| plan_words.contains(word);

    for (key, value) in &values {
        let context = || {
            format!(
                "graine {seed}, {key}=« {value} », {settings:?}\n{plan:#?}\n{:#?}",
                document.links()
            )
        };
        // Ailleurs, un nombre à quatre chiffres est une place.
        let has_vlans = ["label", "vlanA", "vlanB"].contains(&key.as_str());
        for word in words(value).filter(|word| tag(word).is_some() || (has_vlans && is_vlan(word))) {
            assert!(is_said(word), "{word} : {}", context());
        }
        for address in value.match_indices("10.77.").map(|(from, _)| &value[from..]) {
            let end = address.find(|one: char| !one.is_ascii_digit() && one != '.');
            let address = &address[..end.unwrap_or(address.len())];
            assert!(
                plan.iter().any(|line| line.contains(address)),
                "{address} : {}",
                context()
            );
        }
        if key == "debit" {
            let speed = value.split(' ').next().unwrap().parse::<u32>().unwrap();
            let speed = format!("{}G", speed / 1_000);
            let is_speed = |word: &str| word == speed || word.ends_with(&format!("×{speed}"));
            let is_said = plan.iter().flat_map(|line| line.split(' ')).any(is_speed);
            assert!(is_said, "{speed} : {}", context());
        }
        if ["vlanA", "vlanB"].contains(&key.as_str()) {
            let mode = value.split(' ').next().unwrap();
            let first = words(value).find(|word| is_vlan(word));
            let is_mode = |line: &String| {
                line.contains(mode) && first.is_none_or(|first| words(line).any(|word| word == first))
            };
            let is_silent = ["tagged", "VLAN"].contains(&mode);
            assert!(is_silent || plan.iter().any(is_mode), "{mode} : {}", context());
        }
    }

    // Chaque nom de port, d'agrégat ou de VLAN du fichier contient une adresse : masquées, tous sont signalés.
    let leaks = leaks(&document, &layout, &options);
    assert_eq!(leaks, report.leaks);
    if options.hide_addresses {
        assert_eq!(leaks.total(), leaks.texts().len());
        let known: BTreeSet<&str> = leaks.texts().iter().flat_map(|leak| words(&leak.text)).collect();
        for word in values.iter().flat_map(|(_, value)| words(value)) {
            let is_name = tag(word).is_some_and(|start| ["Port", "Agr", "Vlan"].contains(&start));
            assert!(
                !is_name || known.contains(word),
                "graine {seed}, {word} oublié, {settings:?}\n{:#?}",
                document.links()
            );
        }
    }
}

#[test]
fn le_fichier_ne_dit_que_ce_que_disent_les_etiquettes() {
    check_plans(|document, layout, options| {
        let export = write(document, layout, options).unwrap();
        (values(&export.text), export.report)
    });
}

/// Un faisceau d'agrégat de deux câbles, dont chacun choisit s'il montre ses ports.
fn bundle(shows: [Option<bool>; 2]) -> Document {
    let device = |key: &str, x: f64| {
        let mut device = Device::new(id(key), "switch", key.to_uppercase(), at(x));
        let ports =
            (0..2).map(|port| Interface::new(id(&format!("p{port}")), format!("Port{key}{port} {ADDRESS}")));
        device.interfaces = ports.collect();
        device
    };
    let group = |key: &str| {
        let members = vec![id("p0"), id("p1")];
        Aggregate::new(id(&format!("g{key}")), id(key), format!("Agr{key}"), members)
    };
    let links = [0, 1].map(|rank| {
        let end = |key: &str| End {
            device: id(key),
            interface: Some(id(&format!("p{rank}"))),
        };
        let mut link = Link::new(id(&format!("c{rank}")), end("a"), end("b"), Medium::Copper);
        link.shows_ports = shows[rank];
        link
    });
    Document::new("T", vec![device("a", 0.0), device("b", 600.0)], links.to_vec())
        .unwrap()
        .with_aggregates(vec![group("a"), group("b")])
        .unwrap()
        .with_labels(LabelSettings {
            ports: false,
            ..all_labels()
        })
}

/// L'étiquette d'un faisceau suit le choix de son premier câble, quoi que veuillent les autres.
#[test]
fn les_ports_d_un_faisceau_suivent_son_premier_cable() {
    let hidden = Options {
        hide_addresses: true,
        ..Options::default()
    };
    let silent = export(&bundle([Some(false), Some(true)]), &hidden);
    assert!(!silent.text.contains("Port") && !silent.text.contains("Agr"));
    assert_eq!(silent.report.count(Loss::PortOff), 4);
    assert_eq!(silent.report.leaks.total(), 0);

    let full = export(&bundle([Some(true), Some(false)]), &hidden);
    for port in ["Porta0", "Porta1", "Portb0", "Portb1"] {
        assert!(full.text.contains(port), "{port}");
    }
    assert_eq!(full.report.count(Loss::PortOff), 0);
    assert_eq!(full.report.shown.ports, 4);
    assert_eq!(full.report.leaks.count(Place::PortName), 4);
}
