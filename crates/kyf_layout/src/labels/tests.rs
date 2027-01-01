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
        voice: None,
    }
}

fn trunk(untagged: u16, tagged: &str) -> PortVlans {
    PortVlans {
        mode: PortMode::Trunk,
        untagged: vlan(untagged),
        tagged: VlanList::parse(tagged),
        voice: None,
    }
}

fn port_id(rank: usize) -> ObjectId {
    ObjectId::new(format!("i{rank}"))
}

/// Deux équipements côte à côte, et des câbles entre leurs interfaces de même rang : nom à gauche, nom à droite, VLAN.
fn pair(cables: &[(&str, &str, Option<PortVlans>)]) -> Document {
    let device = |id: &str, x: f64, side: usize| {
        let mut device = Device::new(ObjectId::new(id), "switch", id, Position { x, y: 0.0 });
        let ports = cables.iter().enumerate().map(|(rank, (a, b, vlans))| Interface {
            speed: Speed::from_mbits(10_000),
            vlans: vlans.clone(),
            ..Interface::new(port_id(rank), [*a, *b][side])
        });
        device.interfaces = ports.collect();
        device
    };
    let links = (0..cables.len()).map(|rank| {
        let end = |device: &str| End {
            device: ObjectId::new(device),
            interface: Some(port_id(rank)),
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
        details: None,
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
    // Le téléphone se dit après ; la couleur reste celle du VLAN du port.
    let phone = |untagged, voice| PortVlans {
        voice: vlan(voice),
        ..access(untagged)
    };
    assert_eq!(
        short(phone(10, 30)),
        of("Access · U 10 · voix 30", "U 10 · voix 30", Some(Token::VlanBlue))
    );
    assert_eq!(short(phone(0, 30)), of("Access · voix 30", "voix 30", None));
    assert_eq!(short(phone(77, 77)), of("Access · U 77", "U 77", None));
    // Gardé par un trunk, il n'y compte pas.
    let kept = PortVlans {
        voice: vlan(30),
        ..trunk(0, "20,99")
    };
    assert_eq!(short(kept), of("Trunk · T 20,99", "T 20,99", None));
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

/// Le même schéma, ses interfaces sans débit.
fn without_speed(document: &Document) -> Document {
    let mut devices = document.devices().to_vec();
    for port in devices.iter_mut().flat_map(|device| &mut device.interfaces) {
        port.speed = None;
    }
    let (vlans, links) = (document.vlans().to_vec(), document.links().to_vec());
    let document = Document::new("Essai", devices, links).unwrap();
    document.with_vlans(vlans).unwrap()
}

/// Les lignes d'un câble, à chaque bout.
fn port_lines(labels: &CableLabels) -> [Vec<String>; 2] {
    let lines = |label: &Option<PortLabel>| label.as_ref().map(|label| label.lines.clone());
    [0, 1].map(|end| lines(&labels.ports[end]).unwrap_or_default())
}

/// Un « ? » n'apprend rien : il n'est là que pour porter un débit, ou pour garder son rang dans une pile.
#[test]
fn un_port_sans_nom_ne_s_ecrit_que_s_il_sert() {
    let vlans = || Some(trunk(10, "20"));
    let shown = |document: &Document| port_lines(&labels(document)[0]);
    let one = pair(&[("", "eth0", vlans())]);
    assert_eq!(shown(&one), [vec!["? · 10G"], vec!["eth0 · 10G"]]);
    let one = without_speed(&one);
    assert_eq!(shown(&one), [vec![], vec!["eth0"]]);
    // Son VLAN reste écrit.
    assert!(labels(&one)[0].vlan.is_some());

    // Un port vraiment nommé « ? » garde son nom.
    let odd = without_speed(&pair(&[("?", "", vlans())]));
    assert_eq!(shown(&odd), [vec!["?"], vec![]]);
}

#[test]
fn des_cables_paralleles_sans_nom_de_port_n_ecrivent_rien() {
    let settings = [Some(access(10)), Some(trunk(0, "20")), Some(access(10))];
    let named = |names: [[&str; 2]; 3]| {
        let cables = [0, 1, 2].map(|rank| (names[rank][0], names[rank][1], settings[rank].clone()));
        pair(&cables)
    };
    let prefixes = |document: &Document| -> Vec<Option<String>> {
        let found = labels(document);
        let vlans = found.iter().filter_map(|labels| labels.vlan.as_ref());
        vlans.map(|vlan| vlan.prefix.clone()).collect()
    };
    let shown = |document: &Document| port_lines(&labels(document)[0]);

    // Aucun nom, d'aucun côté : ni pile de « ? », ni « ? » devant les VLAN.
    let none = named([["", ""]; 3]);
    let nothing: [Vec<String>; 2] = Default::default();
    assert_eq!(shown(&without_speed(&none)), nothing);
    assert_eq!(prefixes(&without_speed(&none)), [None, None]);
    // Le débit d'un faisceau ne s'écrit que si le schéma le demande : sinon, il n'a rien à porter.
    assert_eq!(shown(&none), nothing);
    let counted = none.clone().with_labels(LabelSettings {
        bundle_speeds: true,
        ..LabelSettings::default()
    });
    assert_eq!(shown(&counted), [vec!["? · 10G"; 3], vec!["? · 10G"; 3]]);

    // Trois câbles sur le même port sans nom : pareil.
    let shared = |document: &Document| {
        let mut links = document.links().to_vec();
        for link in &mut links {
            link.a.interface = Some(port_id(0));
        }
        let devices = document.devices().to_vec();
        Document::new("Essai", devices, links)
            .unwrap()
            .with_labels(document.labels())
    };
    assert_eq!(shown(&shared(&none)), nothing);
    assert_eq!(shown(&shared(&counted))[0], ["? · 3×10G"]);

    // Des noms d'un seul côté : l'autre se tait.
    let side = without_speed(&named([["1", ""], ["2", ""], ["3", ""]]));
    assert_eq!(shown(&side), [vec!["1–3"], vec![]]);
    assert_eq!(prefixes(&side), [Some("1, 3".to_owned()), Some("2".to_owned())]);

    // Un seul nom suffit : les autres gardent leur place dans la pile.
    let mixed = without_speed(&named([["1", ""], ["", ""], ["3", ""]]));
    assert_eq!(shown(&mixed), [vec!["1", "?", "3"], vec![]]);
}

/// Les membres sans nom d'un agrégat comptent : ils restent dits.
#[test]
fn un_agregat_garde_ses_ports_sans_nom() {
    let document = without_speed(&pair(&[("", "", None), ("", "", None)]));
    let aggregate = Aggregate {
        id: ObjectId::new("g"),
        device: ObjectId::new("a"),
        name: "Po1".to_owned(),
        members: vec![port_id(0), port_id(1)],
        vlans: None,
        lacp: None,
    };
    let document = document.with_aggregates(vec![aggregate.clone()]).unwrap();
    // En face, sans agrégat, il n'y a rien à dire.
    assert_eq!(port_lines(&labels(&document)[0]), [vec!["Po1 (?)"], vec![]]);

    // Un nom, ou un débit à porter : l'autre bout s'écrit.
    let shown = |names: [&str; 2], bundle_speeds: bool| {
        let settings = LabelSettings {
            bundle_speeds,
            ..LabelSettings::default()
        };
        let document = pair(&[("", names[0], None), ("", names[1], None)]);
        let document = document.with_aggregates(vec![aggregate.clone()]).unwrap();
        port_lines(&labels(&document.with_labels(settings))[0])[1].clone()
    };
    assert_eq!(shown(["1", "2"], false), ["1–2"]);
    assert!(shown(["", ""], false).is_empty());
    assert_eq!(shown(["", ""], true), ["? · 2×10G"]);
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

/// Ce que dirait ce câble d'un VLAN suivi.
fn sign(text: &str, alert: bool) -> Arc<Sign> {
    let short = text.split(',').next().unwrap_or_default().to_owned();
    Arc::new(Sign {
        text: text.to_owned(),
        short,
        full: None,
        color: Some(Token::VlanOrange),
        alert,
    })
}

#[test]
fn en_suivant_un_vlan_un_cable_ne_dit_que_lui() {
    let document = pair(&[
        ("1/1", "eth0", Some(trunk(0, "20,30,99"))),
        ("1/2", "eth1", Some(access(10))),
        ("1/3", "eth2", Some(trunk(0, "30"))),
    ]);
    // Même sur un plan qui cache ses VLAN, ou compact.
    let base = LabelSettings::default();
    let settings = [
        base,
        LabelSettings {
            vlans: VlanLabels::Hidden,
            ..base
        },
        LabelSettings {
            vlans: VlanLabels::All,
            ports: false,
            ..base
        },
        LabelSettings {
            compact: true,
            ..base
        },
    ];
    let signs: Signs = [("l0", "T 30"), ("l2", "T 30")]
        .map(|(id, text)| (ObjectId::new(id), sign(text, false)))
        .into();
    for settings in settings {
        let document = document.clone().with_labels(settings);
        let layout = layout(&document);
        let plain = cable_labels(&document, &layout);
        let found = cable_labels_of(&document, &layout, Some(&signs));
        let vlans: Vec<&VlanLabel> = found.iter().filter_map(|label| label.vlan.as_ref()).collect();
        // Les deux disent la même chose : une fois suffit, et sans nommer leurs ports.
        let lines: Vec<String> = vlans.iter().map(|vlan| vlan.line(false)).collect();
        assert_eq!(lines, ["T 30"], "{settings:?}");
        assert_eq!(vlans[0].color, Some(Token::VlanOrange));
        assert!(!vlans[0].alert);
        // Les ports et les débits n'y changent pas.
        for (plain, found) in plain.iter().zip(&found) {
            assert_eq!(plain.ports, found.ports);
        }
    }
}

#[test]
fn un_vlan_suivi_d_un_seul_cote_le_dit_de_pres_et_de_loin() {
    let document = pair(&[
        ("1/1", "eth0", Some(trunk(0, "30"))),
        ("1/2", "eth1", Some(trunk(0, "30"))),
    ]);
    let text = "T 30, côté Commutateur-du-batiment-A seulement";
    let signs: Signs = [
        (ObjectId::new("l0"), sign("T 30", false)),
        (ObjectId::new("l1"), sign(text, true)),
    ]
    .into();
    let found = cable_labels_of(&document, &layout(&document), Some(&signs));
    let vlans = found.iter().filter_map(|label| label.vlan.as_ref());
    let all: Vec<_> = vlans
        .map(|vlan| (vlan.line(false), vlan.line(true), vlan.alert))
        .collect();
    // Trop long pour une liste de VLAN, il ne se coupe pas ici : qui suit le VLAN s'en est chargé.
    assert_eq!(
        all,
        [
            (
                "1/1 — eth0 : T 30".to_owned(),
                "1/1 — eth0 : T 30".to_owned(),
                false
            ),
            (
                format!("1/2 — eth1 : {text}"),
                "1/2 — eth1 : T 30".to_owned(),
                true
            ),
        ]
    );
}

/// Un câble seul entre deux équipements, sur un plan qui cache ses VLAN.
#[test]
fn le_vlan_suivi_se_dit_sur_un_plan_qui_cache_les_siens() {
    let hidden = LabelSettings {
        vlans: VlanLabels::Hidden,
        ..LabelSettings::default()
    };
    let document = pair(&[("1/1", "eth0", Some(trunk(0, "20,30")))]).with_labels(hidden);
    let signs: Signs = [("l0", "T 30")]
        .map(|(id, text)| (ObjectId::new(id), sign(text, false)))
        .into();
    let layout = layout(&document);
    assert!(cable_labels(&document, &layout)[0].vlan.is_none());
    let found = cable_labels_of(&document, &layout, Some(&signs));
    assert_eq!(
        found[0].vlan.as_ref().map(|vlan| vlan.line(false)),
        Some("T 30".to_owned())
    );
}
