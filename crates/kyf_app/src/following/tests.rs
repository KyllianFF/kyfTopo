use super::*;
use crate::samples;
use kyf_model::{Aggregate, Color, Device, End, Interface, Medium, ObjectId, Position, Vlan};

fn id(text: &str) -> ObjectId {
    ObjectId::new(text)
}

fn vlan(number: u16) -> VlanId {
    VlanId::new(number).unwrap()
}

/// « 10 » : en accès. « t 10,20 », « t » : un trunk, avec ou sans liste. « 99 t 10,20 » : avec son VLAN natif. « h 30 » : hybride.
/// « » : rien de noté.
fn noted(text: &str) -> Option<PortVlans> {
    let at = text.find(['t', 'h']);
    let (own, list) = at.map_or((text, ""), |at| (&text[..at], &text[at + 1..]));
    let mode = match at.map(|at| &text[at..=at]) {
        Some("t") => PortMode::Trunk,
        Some(_) => PortMode::Hybrid,
        None => PortMode::Access,
    };
    (!text.is_empty()).then(|| PortVlans {
        mode,
        untagged: own.trim().parse().ok().and_then(VlanId::new),
        tagged: VlanList::parse(list),
    })
}

/// Un équipement, son nom et son type ; un câble, ses deux équipements et les VLAN de ses deux bouts.
fn plan(devices: &[(&str, &str)], cables: &[[&str; 4]], declared: &[(u16, &str)]) -> Document {
    let mut all: Vec<Device> = devices
        .iter()
        .map(|(name, kind)| Device::new(id(name), *kind, *name, Position::default()))
        .collect();
    let mut links = Vec::new();
    for (rank, [a, b, of_a, of_b]) in cables.iter().enumerate() {
        let port = id(&format!("p{rank}"));
        for (device, vlans) in [(a, of_a), (b, of_b)] {
            let device = all.iter_mut().find(|own| own.name == *device).unwrap();
            device.interfaces.push(Interface {
                vlans: noted(vlans),
                ..Interface::new(port.clone(), format!("1/{rank}"))
            });
        }
        let end = |device: &str| End {
            device: id(device),
            interface: Some(port.clone()),
        };
        links.push(Link::new(id(&format!("l{rank}")), end(a), end(b), Medium::Copper));
    }
    let vlans = declared.iter().enumerate().map(|(rank, (number, name))| Vlan {
        id: id(&format!("v{rank}")),
        number: vlan(*number),
        name: (*name).to_owned(),
        color: (*number == 30).then_some(Color([0xa3, 0x5a, 0x00])),
    });
    let document = Document::new("Plan", all, links).unwrap();
    document.with_vlans(vlans.collect()).unwrap()
}

/// Un câble entre deux switchs, et ce qu'il dit du VLAN 30.
fn between(a: &str, b: &str) -> Option<String> {
    let document = plan(
        &[("SW-A", "switch"), ("SW-B", "switch")],
        &[["SW-A", "SW-B", a, b]],
        &[(30, "")],
    );
    let passing = Passing::of(&document, vlan(30)).unwrap();
    let sign = passing.signs.values().next()?;
    assert_eq!((passing.vlan.cables, passing.devices), (1, 2));
    assert_eq!(passing.one_sided, usize::from(sign.alert));
    Some(sign.text.clone())
}

#[test]
fn un_cable_porte_le_vlan_note_a_un_bout_au_moins() {
    let said = |text: &str| Some(text.to_owned());
    // Access, et le VLAN natif d'un trunk : non tagué.
    assert_eq!(between("30", "30"), said("U 30"));
    assert_eq!(between("30 t 10", "30 t 10"), said("U 30"));
    // Trunk, plage, hybride : tagué.
    assert_eq!(between("t 10,30", "t 10,30"), said("T 30"));
    assert_eq!(between("t 20-40", "t 20-40"), said("T 30"));
    assert_eq!(between("10 h 30", "10 h 30"), said("T 30"));
    // « Tous », même écrit sans ceux qu'un switch se réserve.
    assert_eq!(between("t 1-4094", "t 1-4094"), said("T 30"));
    assert_eq!(between("t 2-1001", "t 30"), said("T 30"));
    // Tagué d'un côté, non tagué de l'autre : il passe.
    assert_eq!(between("t 30", "30"), said("T 30"));
    // Rien qui le nomme.
    for (a, b) in [
        ("", ""),
        ("t", "t"),
        ("10", "10"),
        ("t 10,20", "t 10,20"),
        ("t 29,31-40", ""),
    ] {
        assert_eq!(between(a, b), None, "{a} / {b}");
    }
}

#[test]
fn un_bout_qui_le_refuse_se_dit_et_un_bout_muet_non() {
    let only = |letter: &str, side: &str| Some(format!("{letter} 30, côté {side} seulement"));
    assert_eq!(between("t 20,30", "t 20"), only("T", "SW-A"));
    assert_eq!(between("t 20", "t 20,30"), only("T", "SW-B"));
    assert_eq!(between("t 30", "10"), only("T", "SW-A"));
    assert_eq!(between("30", "10"), only("U", "SW-A"));
    assert_eq!(between("10 t 20", "30 t 20"), only("U", "SW-B"));
    // Rien de noté en face, un trunk sans liste, ou un VLAN natif noté d'un seul côté : c'est un oubli.
    for other in ["", "t", "10 t"] {
        assert_eq!(between("t 30", other).as_deref(), Some("T 30"), "{other}");
    }
    assert_eq!(between("30 t 20", "t 20").as_deref(), Some("U 30"));
}

#[test]
fn un_poste_qui_recoit_plus_qu_il_n_emploie_ne_se_dit_pas() {
    let devices = [
        ("SW", "switch"),
        ("PC", "poste-travail"),
        ("Borne", "point-acces"),
        ("Tel", "telephone"),
    ];
    let cables = [
        // Le VLAN de la voix, sur la prise d'un poste.
        ["SW", "PC", "10 h 30", "10"],
        ["SW", "Borne", "99 t 30,40", "99 t 40"],
        // Le téléphone attend le 30 : c'est le switch qui ne l'envoie pas.
        ["SW", "Tel", "10", "30"],
    ];
    let passing = Passing::of(&plan(&devices, &cables, &[]), vlan(30)).unwrap();
    let says = |cable: &str| passing.signs[&id(cable)].text.clone();
    assert_eq!((says("l0"), says("l1")), ("T 30".to_owned(), "T 30".to_owned()));
    assert_eq!(says("l2"), "U 30, côté Tel seulement");
    assert_eq!(passing.summary(false), "3 câbles, 1 d'un seul côté");
    assert_eq!(passing.summary(true), "3 câbles, 1 d'un seul côté");
}

#[test]
fn un_cable_sans_port_ne_porte_rien() {
    let mut document = plan(
        &[("SW-A", "switch"), ("SW-B", "switch")],
        &[["SW-A", "SW-B", "t 30", "t 30"]],
        &[],
    );
    let bare = |device: &str| End {
        device: id(device),
        interface: None,
    };
    let mut links = document.links().to_vec();
    links.push(Link::new(id("nu"), bare("SW-A"), bare("SW-B"), Medium::Copper));
    links.push(Link::new(
        id("moitie"),
        links[0].a.clone(),
        bare("SW-B"),
        Medium::Copper,
    ));
    document = Document::new("Plan", document.devices().to_vec(), links).unwrap();
    let passing = Passing::of(&document, vlan(30)).unwrap();
    assert_eq!(passing.cables, [true, false, true]);
    assert!(!passing.signs[&id("moitie")].alert);
}

#[test]
fn les_vlan_d_un_agregat_remplacent_ceux_de_ses_ports() {
    let devices = [("SW-A", "switch"), ("SW-B", "switch")];
    let cables = [["SW-A", "SW-B", "t 10", "t 10"], ["SW-A", "SW-B", "t 10", "t 10"]];
    let document = plan(&devices, &cables, &[(10, "")]);
    let aggregate = |device: &str, vlans: &str| Aggregate {
        id: id(&format!("po-{device}")),
        device: id(device),
        name: "Po1".to_owned(),
        members: vec![id("p0"), id("p1")],
        vlans: noted(vlans),
    };
    let with = |a: &str, b: &str| {
        let all = vec![aggregate("SW-A", a), aggregate("SW-B", b)];
        document.clone().with_aggregates(all).unwrap()
    };
    let both = with("t 30", "t 30");
    let passing = Passing::of(&both, vlan(30)).unwrap();
    // Deux câbles : comme la légende.
    assert_eq!(passing.summary(false), "2 câbles, 2 équipements");
    assert_eq!(Passing::of(&both, vlan(10)).unwrap().vlan.cables, 0);
    let lonely = Passing::of(&with("t 30", "t 20"), vlan(30)).unwrap();
    assert_eq!(lonely.summary(false), "2 câbles, 2 d'un seul côté");
    // Un agrégat sans VLAN n'en a pas, même si ses ports en gardent.
    assert_eq!(known(&with("", ""))[0].cables, 0);
}

#[test]
fn la_liste_a_les_vlan_declares_ou_nommes_et_compte_leurs_cables() {
    let devices = [("SW-A", "switch"), ("SW-B", "switch")];
    let cables = [
        ["SW-A", "SW-B", "t 1-4094", "t 1-4094"],
        ["SW-A", "SW-B", "99 t 20-22", "99 t 20-22"],
        ["SW-A", "SW-B", "10", ""],
    ];
    let declared = [(50, "Vide"), (10, "  Bureaux "), (10, "Autre"), (30, "")];
    let all = known(&plan(&devices, &cables, &declared));
    let all: Vec<_> = all
        .iter()
        .map(|one| (one.number.number(), one.name.as_deref(), one.cables))
        .collect();
    // « Tous » compte pour chacun, et n'en ajoute aucun à la liste.
    assert_eq!(
        all,
        [
            (10, Some("Bureaux"), 2),
            (20, None, 2),
            (21, None, 2),
            (22, None, 2),
            (30, None, 1),
            (50, Some("Vide"), 1),
            (99, None, 2),
        ]
    );
    let alone = known(&plan(&devices, &cables[1..], &declared));
    let empty: Vec<u16> = alone
        .iter()
        .filter(|one| one.cables == 0)
        .map(|one| one.number.number())
        .collect();
    assert_eq!(empty, [30, 50]);
    // Un VLAN déclaré que rien ne porte se suit quand même : on peut y avoir retiré son dernier câble.
    let passing = Passing::of(&plan(&devices, &cables[1..], &declared), vlan(50)).unwrap();
    assert_eq!(passing.summary(false), "Rien sur cette page");
    assert_eq!(passing.devices, 0);
    assert!(known(&plan(&devices, &cables[..1], &[])).is_empty());
}

/// La liste et la vue comptent la même chose, sur tous les modèles.
#[test]
fn la_liste_et_la_vue_sont_d_accord() {
    let mut count = 0;
    let templates = samples::Template::ALL.map(|one| samples::template(one).unwrap());
    let others = [samples::siege().unwrap(), samples::bundles().unwrap()];
    for document in templates.into_iter().chain(others) {
        for one in known(&document) {
            let passing = Passing::of(&document, one.number).unwrap();
            assert_eq!(passing.vlan, one, "{}", document.title());
            count += 1;
        }
        assert!(Passing::of(&document, vlan(4_001)).is_none());
    }
    assert!(count > 10);
}

#[test]
fn les_fleches_sautent_les_vlan_sans_cable_et_font_le_tour() {
    let one = |number: u16, cables| Known {
        number: vlan(number),
        name: None,
        tint: None,
        cables,
    };
    let all = [one(10, 2), one(20, 0), one(30, 1), one(40, 3)];
    let next = |from: u16, is_back| beside(&all, vlan(from), is_back).map(VlanId::number);
    assert_eq!(
        [next(10, false), next(30, false), next(40, false)],
        [Some(30), Some(40), Some(10)]
    );
    assert_eq!(
        [next(10, true), next(30, true), next(20, true)],
        [Some(40), Some(10), Some(10)]
    );
    assert_eq!(next(20, false), Some(30));
    assert_eq!(beside(&all[..2], vlan(10), false), None);
}

#[test]
fn un_nom_trop_long_se_coupe_et_se_lit_en_entier_au_survol() {
    let long = "Commutateur du bâtiment des archives";
    let document = plan(
        &[(long, "switch"), ("SW", "switch")],
        &[[long, "SW", "t 30", "t 20"]],
        &[(30, "Téléphonie")],
    );
    let passing = Passing::of(&document, vlan(30)).unwrap();
    let sign = &passing.signs[&id("l0")];
    assert_eq!(sign.text, "T 30, côté Commutateur du bâtiment… seulement");
    assert_eq!(
        sign.full.as_deref(),
        Some(&*format!("T 30, côté {long} seulement"))
    );
    assert_eq!((&*sign.short, sign.color), ("T 30", Some(Token::VlanOrange)));
    assert_eq!(passing.summary(true), "1 câble, 1 d'un seul côté");
}

#[test]
fn un_vlan_se_cherche_par_numero_ou_par_nom() {
    let vlan = |number, name: Option<&str>| Known {
        number: VlanId::new(number).unwrap(),
        name: name.map(str::to_owned),
        tint: None,
        cables: 1,
    };
    let (phone, plain) = (vlan(130, Some("Téléphonie")), vlan(30, None));
    for text in ["", " ", "13", "130", "VLAN 13", "tele", "PHONIE", "vlan"] {
        assert!(phone.is_found(text), "{text}");
    }
    assert!(!phone.is_found("30") && plain.is_found("30") && !plain.is_found("tele"));
    assert_eq!(phone.line(), "VLAN 130, Téléphonie, 1 câble");
    assert_eq!(plain.line(), "VLAN 30, sans nom, 1 câble");
    assert_eq!(texts::button(None).1, "Physique");
    assert_eq!(texts::button(VlanId::new(30)).0, "Vue\u{a0}: VLAN 30");
}
