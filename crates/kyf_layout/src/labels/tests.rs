//! Ce que les témoins de kyfRev ne disent pas : la version courte, les couleurs, les bornes. Le reste est comparé dans
//! `crates/kyf_app/tests/temoins.rs`.

use super::*;
use crate::layout;
use kyf_model::{Color, LabelSettings, Medium, Position, Speed, Vlan, VlanList};
use std::time::{Duration, Instant};

fn vlan(number: u16) -> Option<VlanId> {
    VlanId::new(number)
}

fn access(number: u16) -> PortVlans {
    PortVlans {
        mode: PortMode::Access,
        untagged: vlan(number),
        tagged: None,
    }
}

fn trunk(untagged: u16, tagged: &str) -> PortVlans {
    PortVlans {
        mode: PortMode::Trunk,
        untagged: vlan(untagged),
        tagged: VlanList::parse(tagged),
    }
}

/// Deux équipements côte à côte, et des câbles entre leurs interfaces de même rang : nom à gauche, nom à droite, VLAN.
fn pair(cables: &[(&str, &str, Option<PortVlans>)]) -> Document {
    let port = |rank: usize| ObjectId::new(format!("i{rank}"));
    let device = |id: &str, x: f64, side: usize| {
        let mut device = Device::new(ObjectId::new(id), "switch", id, Position { x, y: 0.0 });
        let ports = cables.iter().enumerate().map(|(rank, (a, b, vlans))| Interface {
            speed: Speed::from_mbits(10_000),
            vlans: vlans.clone(),
            ..Interface::new(port(rank), [*a, *b][side])
        });
        device.interfaces = ports.collect();
        device
    };
    let links = (0..cables.len()).map(|rank| {
        let end = |device: &str| End {
            device: ObjectId::new(device),
            interface: Some(port(rank)),
        };
        Link::new(
            ObjectId::new(format!("l{rank}")),
            end("a"),
            end("b"),
            Medium::Copper,
        )
    });
    let devices = vec![device("a", 0.0, 0), device("b", 400.0, 1)];
    let colors = [(10, [0x1f, 0x62, 0xb0]), (20, [0xa3, 0x5a, 0x00])];
    let vlans = colors.map(|(number, color)| Vlan {
        id: ObjectId::new(format!("v{number}")),
        number: vlan(number).unwrap(),
        name: String::new(),
        color: Some(Color(color)),
    });
    Document::new("Essai", devices, links.collect())
        .unwrap()
        .with_vlans(vlans.into())
        .unwrap()
}

fn labels(document: &Document) -> Vec<CableLabels> {
    cable_labels(document, &layout(document))
}

#[test]
fn la_version_courte_n_a_pas_le_mode() {
    let short = |vlans: PortVlans| {
        let label = labels(&pair(&[("1", "2", Some(vlans))])).remove(0).vlan.unwrap();
        (label.text, label.short, label.color)
    };
    let of = |text: &str, short: &str, color| (text.to_owned(), short.to_owned(), color);
    assert_eq!(short(trunk(0, "20,99")), of("Trunk · T 20,99", "T 20,99", None));
    assert_eq!(
        short(access(10)),
        of("Access · U 10", "U 10", Some(Token::VlanBlue))
    );
    // Un VLAN que le schéma ne déclare pas n'a pas de couleur.
    assert_eq!(short(access(77)), of("Access · U 77", "U 77", None));
    // Sans VLAN, il ne reste que le mode.
    assert_eq!(short(trunk(0, "")), of("Trunk", "Trunk", None));
    // La version courte a la place d'en dire plus.
    let long = "10,20,30,40,50-60,70,80,90,100-120,200";
    let (text, short, _) = short(trunk(1, long));
    assert_eq!(text, "Trunk · U 1 · T 10,20,30,40,…");
    assert_eq!(short, "U 1 · T 10,20,30,40,50-60,70,…");
}

#[test]
fn des_cables_paralleles_partagent_leurs_etiquettes() {
    let document = pair(&[
        ("G1/0/1", "eth0", Some(access(10))),
        ("G1/0/2", "eth1", Some(trunk(0, "20,99"))),
        ("G1/0/3", "eth2", Some(access(10))),
        ("G1/0/4", "eth3", None),
    ]);
    let layout = layout(&document);
    let found = cable_labels(&document, &layout);
    assert_eq!(layout.groups.len(), 1);
    assert_eq!(layout.groups[0].kind, GroupKind::Parallel);
    assert_eq!(layout.axis(&layout.groups[0]).len(), 2);
    assert!(layout.groups[0].half > 0.0);
    assert!(found.iter().all(|labels| labels.group == Some(0)));

    let lines = |cable: usize, end: usize| found[cable].ports[end].as_ref().map(|label| label.lines.clone());
    assert_eq!(lines(0, 0), Some(vec!["G1/0/1–4".to_owned()]));
    assert_eq!(lines(0, 1), Some(vec!["eth0–3".to_owned()]));
    assert!((1..4).all(|cable| found[cable].ports == [None, None]));

    let vlan = |cable: usize| {
        found[cable]
            .vlan
            .as_ref()
            .map(|label| (label.line(true), label.stacked))
    };
    let first = "G1/0/1 — eth0, G1/0/3 — eth2 : U 10".to_owned();
    assert_eq!(vlan(0), Some((first, Some(0))));
    assert_eq!(vlan(1), Some(("G1/0/2 — eth1 : T 20,99".to_owned(), Some(1))));
    assert_eq!((vlan(2), vlan(3)), (None, None));
}

#[test]
fn les_reglages_decident_de_ce_qui_s_ecrit() {
    let document = pair(&[("1", "2", Some(access(10)))]);
    let with = |settings: LabelSettings| labels(&document.clone().with_labels(settings)).remove(0);
    let usual = LabelSettings::default();
    let nothing = with(LabelSettings {
        ports: false,
        vlans: VlanLabels::Hidden,
        ..usual
    });
    assert_eq!((nothing.ports, nothing.vlan), ([None, None], None));

    let mut device = document.devices()[0].clone();
    device.address = Some("10.0.0.1/24".to_owned());
    assert_eq!(device_label(&document, &device).address, Some("10.0.0.1/24"));
    let hidden = document.clone().with_labels(LabelSettings {
        addresses: false,
        ..usual
    });
    assert_eq!(device_label(&hidden, &device).address, None);
}

#[test]
fn des_etiquettes_demesurees_sont_bornees() {
    let name = "x".repeat(kyf_model::MAX_SHORT_TEXT);
    // Des noms quelconques : la pile a une ligne par câble, et chaque VLAN dit tous ses ports.
    let names: Vec<String> = (0..3_000)
        .map(|rank| format!("{}{}", &name[..70], rank * 7))
        .collect();
    let cables: Vec<_> = names
        .iter()
        .enumerate()
        .map(|(rank, name)| (name.as_str(), "b", Some(access(1 + (rank % 2) as u16))))
        .collect();
    let document = pair(&cables);
    let layout = layout(&document);
    let start = Instant::now();
    let found = cable_labels(&document, &layout);
    let spent = start.elapsed();
    assert!(spent < Duration::from_secs(5), "{spent:.1?}");
    let port = found[0].ports[0].as_ref().unwrap();
    assert_eq!(port.lines.len(), MAX_LINES + 1);
    assert_eq!(port.lines.last().map(String::as_str), Some("…"));
    let prefixes: Vec<usize> = found
        .iter()
        .filter_map(|labels| Some(labels.vlan.as_ref()?.prefix.as_ref()?.chars().count()))
        .collect();
    assert_eq!(prefixes, [MAX_WHOLE; 2]);

    // Une liste de VLAN de plusieurs milliers de caractères.
    let list = vec!["1000-2000"; 400].join(",");
    let label = labels(&pair(&[("1", "2", Some(trunk(1, &list)))]))
        .remove(0)
        .vlan
        .unwrap();
    assert!(label.text.chars().count() <= MAX_VLAN);
    assert!(label.full.unwrap().chars().count() <= MAX_FULL);
}

#[test]
fn un_trace_d_un_autre_document_ne_fait_pas_paniquer() {
    let ports: Vec<String> = (0..6).map(|rank| rank.to_string()).collect();
    let cables = |count: usize| -> Vec<_> {
        let ports = ports[..count].iter();
        ports
            .map(|port| (port.as_str(), port.as_str(), Some(access(10))))
            .collect()
    };
    let (small, large) = (pair(&cables(2)), pair(&cables(6)));
    assert_eq!(cable_labels(&small, &layout(&large)).len(), 2);
    assert_eq!(cable_labels(&large, &layout(&small)).len(), 2);
}
