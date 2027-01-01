use super::*;
use crate::samples::{self, Template};
use kyf_model::{
    Aggregate, Color, Device, Interface, LabelSettings, Link, Position, Vlan, VlanLabels::All,
    VlanLabels::Hidden,
};

const BLUE: Color = Color([0x1f, 0x62, 0xb0]);

fn id(text: &str) -> ObjectId {
    ObjectId::new(text)
}

fn number(vlan: u16) -> VlanId {
    VlanId::new(vlan).unwrap()
}

/// « 10 » : en accès. « t 10,20 », « t » : un trunk, avec ou sans liste. « 99 t 10,20 » : avec son VLAN natif. « » : rien de noté.
fn noted(text: &str) -> Option<PortVlans> {
    let (own, list) = text.split_once('t').unwrap_or((text, ""));
    (!text.is_empty()).then(|| PortVlans {
        mode: if text.contains('t') {
            PortMode::Trunk
        } else {
            PortMode::Access
        },
        untagged: own.trim().parse().ok().and_then(VlanId::new),
        tagged: VlanList::parse(list),
        voice: None,
    })
}

/// Deux switchs, et un câble par paire de bouts.
fn plan(cables: &[[&str; 2]], declared: &[(u16, &str)]) -> Document {
    let device = |rank: usize, name: &str| {
        let mut device = Device::new(id(name), "switch", name, Position::default());
        device.interfaces = cables
            .iter()
            .enumerate()
            .map(|(port, ends)| {
                let mut own = Interface::new(id(&port.to_string()), port.to_string());
                own.vlans = noted(ends[rank]);
                own
            })
            .collect();
        device
    };
    let link = |rank: usize| {
        let end = |device| End {
            device: id(device),
            interface: Some(id(&rank.to_string())),
        };
        Link::new(id(&format!("l{rank}")), end("A"), end("B"), Medium::Copper)
    };
    let links = (0..cables.len()).map(link).collect();
    let vlans = declared.iter().enumerate().map(|(rank, (own, name))| Vlan {
        id: id(&format!("v{rank}")),
        number: number(*own),
        name: (*name).to_owned(),
        color: Some(BLUE),
        details: None,
    });
    let document = Document::new("Plan", vec![device(0, "A"), device(1, "B")], links).unwrap();
    document.with_vlans(vlans.collect()).unwrap()
}

/// « U 10 VLAN 10, Postes ».
fn lines(document: &Document) -> Vec<String> {
    let legend = Legend::of(document);
    legend
        .vlans
        .iter()
        .map(|one| format!("{} {}", one.sign(), one.line()))
        .collect()
}

#[test]
fn seuls_les_vlan_qu_un_cable_porte_y_sont_par_numero() {
    let declared = [
        (30, "Voix"),
        (10, "Postes"),
        (10, "Autre site"),
        (50, "Inutile"),
        (20, "  "),
    ];
    let document = plan(&[["30", ""], ["99 t 20,10", "99 t 10,40"], ["", ""]], &declared);
    assert_eq!(
        lines(&document),
        [
            "T 10 VLAN 10, Postes",
            "T 20 VLAN 20, sans nom",
            "U 30 VLAN 30, Voix",
            "T 40 VLAN 40, sans nom",
            "U 99 VLAN 99, sans nom",
        ]
    );
    let legend = Legend::of(&document);
    assert_eq!(legend.letters, [true, true]);
    // La couleur ne se voit que sur l'étiquette d'un câble en accès.
    let tinted = legend.vlans.iter().filter(|one| one.tint.is_some());
    assert_eq!(tinted.map(|one| one.number.number()).collect::<Vec<_>>(), [30]);
}

#[test]
fn une_liste_qui_dit_tous_n_ajoute_rien() {
    for all in ["t", "t 1-4094", "t 2-1001", "t 1-3967,4048-4093"] {
        let legend = Legend::of(&plan(&[[all, all]], &[(10, "Postes")]));
        assert!(legend.vlans.is_empty(), "{all}");
        // « T 1-4094 » s'écrit quand même sur le plan : la lettre se dit.
        assert_eq!(legend.letters, [all != "t", false], "{all}");
        assert_eq!(
            lines(&plan(&[[&format!("99 {all}"), "10"]], &[])).len(),
            2,
            "{all}"
        );
    }
    let none = Legend::of(&plan(&[["", ""]], &[(10, "Postes")]));
    assert_eq!((none.vlans.len(), none.letters), (0, [false, false]));
}

/// En accès, les VLAN tagués ne comptent pas. Ceux d'un agrégat remplacent ceux de ses interfaces, même s'il n'en a pas.
#[test]
fn les_vlan_d_un_bout_sont_ceux_que_le_plan_lit() {
    let mut document = plan(&[["10", "10"]], &[]);
    let mut devices = document.devices().to_vec();
    devices[0].interfaces[0].vlans.as_mut().unwrap().tagged = VlanList::parse("70");
    document = Document::new("Plan", devices, document.links().to_vec()).unwrap();
    assert_eq!(lines(&document), ["U 10 VLAN 10, sans nom"]);
    for (own, expected) in [
        ("t 60", vec!["U 10 VLAN 10, sans nom", "T 60 VLAN 60, sans nom"]),
        ("", vec!["U 10 VLAN 10, sans nom"]),
    ] {
        let mut aggregate = Aggregate::new(id("po"), id("A"), "Po1", vec![id("0")]);
        aggregate.vlans = noted(own);
        let document = document.clone().with_aggregates(vec![aggregate]).unwrap();
        assert_eq!(lines(&document), expected, "{own}");
    }
    let mut both = Vec::new();
    for device in ["A", "B"] {
        both.push(Aggregate::new(
            id(&format!("po{device}")),
            id(device),
            "Po1",
            vec![id("0")],
        ));
    }
    assert!(lines(&document.with_aggregates(both).unwrap()).is_empty());
}

#[test]
fn au_dela_de_dix_les_plus_utiles_d_abord_et_par_numero() {
    let ten: Vec<[String; 2]> = (1..=10).map(|vlan| [vlan.to_string(), String::new()]).collect();
    let with = |more: &[&str]| {
        let all = ten.iter().map(|[a, b]| [a.as_str(), b.as_str()]);
        let all: Vec<[&str; 2]> = all.chain(more.iter().map(|one| [*one, *one])).collect();
        Legend::of(&plan(&all, &[(40, "Voix")]))
    };
    let first = |legend: &Legend| {
        legend
            .first()
            .iter()
            .map(|one| one.number.number())
            .collect::<Vec<_>>()
    };
    let legend = with(&[]);
    assert_eq!((first(&legend).len(), legend.more()), (10, None));
    assert_eq!(with(&["40"]).more().as_deref(), Some("et 1 autre"));
    // 40 a sa couleur sur le plan ; 30 est sur deux câbles ; les autres sont sur un seul.
    let legend = with(&["t 20,30", "t 21,30", "40", "t 22-25"]);
    assert_eq!(first(&legend), [1, 2, 3, 4, 5, 6, 7, 8, 30, 40]);
    assert_eq!(legend.more().as_deref(), Some("et 8 autres"));
    assert_eq!(legend.vlans.len(), 18);
}

#[test]
fn elle_suit_ce_que_le_plan_ecrit() {
    let document = samples::siege().unwrap();
    let of = |labels| Legend::of(&document.clone().with_labels(labels));
    let whole = of(LabelSettings::default());
    let names: Vec<String> = whole.media.iter().map(|own| medium(*own)).collect();
    assert_eq!(
        names,
        [
            "Cuivre",
            "Fibre multimode",
            "Liaison d'opérateur",
            "Haute disponibilité"
        ]
    );
    assert!(!whole.vlans.is_empty());
    for labels in [
        LabelSettings {
            vlans: Hidden,
            ..LabelSettings::default()
        },
        LabelSettings {
            compact: true,
            ..LabelSettings::default()
        },
    ] {
        let legend = of(labels);
        assert_eq!((legend.vlans.len(), legend.letters), (0, [false, false]));
        assert_eq!(legend.media, whole.media);
    }
    assert_eq!(
        Legend::of(&Document::new("Vide", Vec::new(), Vec::new()).unwrap()),
        Legend::default()
    );
}

/// Chaque couleur du plan est dans la légende, sur le même numéro, et elle n'en a pas d'autre.
#[test]
fn ses_couleurs_sont_celles_du_plan() {
    let mut all = vec![
        samples::siege().unwrap(),
        samples::bundles().unwrap(),
        samples::generated(300).unwrap(),
    ];
    all.extend(Template::ALL.map(|own| samples::template(own).unwrap()));
    all.push(plan(
        &[
            ["10", "20"],
            ["", "20"],
            ["30", "t 30"],
            ["t", "40"],
            ["t 50", ""],
            ["60 t 10", ""],
        ],
        &[(10, "a"), (20, "b"), (30, "c"), (40, "d"), (50, "e"), (60, "f")],
    ));
    let mut seen = 0;
    for document in all {
        for vlans in [VlanLabels::Modes, All] {
            let labels = LabelSettings {
                vlans,
                ..LabelSettings::default()
            };
            let document = document.clone().with_labels(labels);
            let layout = kyf_layout::layout(&document);
            let mut of_plan: Vec<(u16, Token)> = Vec::new();
            for label in kyf_layout::cable_labels(&document, &layout) {
                let Some(label) = label.vlan else { continue };
                if let Some(tint) = label.color {
                    let end = label.text.rsplit(' ').next().unwrap();
                    of_plan.push((end.parse().unwrap(), tint));
                }
            }
            of_plan.sort_by_key(|(number, _)| *number);
            of_plan.dedup();
            let legend = Legend::of(&document);
            let own = legend
                .vlans
                .iter()
                .filter_map(|one| Some((one.number.number(), one.tint?)));
            assert_eq!(own.collect::<Vec<_>>(), of_plan, "{} {vlans:?}", document.title());
            seen += of_plan.len();
        }
    }
    assert!(seen > 20, "{seen}");
}

#[test]
#[ignore = "mesure : à lancer en version optimisée"]
fn temps() {
    for count in [2_000, 10_000] {
        let document = samples::generated(count).unwrap();
        let start = std::time::Instant::now();
        let legend = Legend::of(&document);
        println!(
            "{count} équipements, {} câbles : {:?}, {} VLAN",
            document.links().len(),
            start.elapsed(),
            legend.vlans.len()
        );
    }
}

#[test]
fn la_legende_ne_liste_que_les_statuts_du_plan() {
    use kyf_model::{DeviceDetails, Status, noted};
    let of = |statuses: &[Status]| {
        let devices = statuses.iter().enumerate().map(|(rank, status)| Device {
            details: noted(DeviceDetails {
                status: *status,
                ..DeviceDetails::default()
            }),
            ..Device::new(id(&rank.to_string()), "switch", "", Position::default())
        });
        Legend::of(&Document::new("", devices.collect(), Vec::new()).unwrap()).statuses
    };
    assert_eq!(of(&[Status::Active, Status::Active]), []);
    assert_eq!(
        of(&[Status::Down, Status::Active, Status::Planned, Status::Down]),
        [Status::Planned, Status::Down]
    );
}
