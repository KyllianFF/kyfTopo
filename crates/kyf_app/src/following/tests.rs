use super::*;
use crate::samples;
use kyf_model::{
    Aggregate, Color, Device, End, Interface, Medium, ObjectId, Page, Position, Presence, Vlan, VlanList,
};

mod aggregates;
mod voice;

fn id(text: &str) -> ObjectId {
    ObjectId::new(text)
}

fn vlan(number: u16) -> VlanId {
    VlanId::new(number).unwrap()
}

/// Ce VLAN, dans un document d'une seule page.
fn on(document: &Document, number: u16) -> Option<Passing> {
    Passing::of(document, document, vlan(number))
}

fn all(document: &Document) -> Vec<Known> {
    known(document, document)
}

/// « 10 » : en accès. « t 10,20 », « t » : un trunk, avec ou sans liste. « 99 t 10,20 » : avec son VLAN natif. « h 30 » : hybride.
/// « 10 v 30 » : en accès, avec son VLAN de voix. « » : rien de noté.
fn noted(text: &str) -> Option<PortVlans> {
    let at = text.find(['t', 'h', 'v']);
    let (own, list) = at.map_or((text, ""), |at| (&text[..at], &text[at + 1..]));
    let mode = match at.map(|at| &text[at..=at]) {
        Some("t") => PortMode::Trunk,
        Some("h") => PortMode::Hybrid,
        _ => PortMode::Access,
    };
    let is_access = mode == PortMode::Access;
    (!text.is_empty()).then(|| PortVlans {
        voice: list
            .trim()
            .parse()
            .ok()
            .and_then(VlanId::new)
            .filter(|_| is_access),
        mode,
        untagged: own.trim().parse().ok().and_then(VlanId::new),
        tagged: VlanList::parse(list).filter(|_| !is_access),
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
        details: None,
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
    let passing = on(&document, 30).unwrap();
    let sign = passing.signs.values().next()?;
    assert_eq!((passing.vlan.cables, passing.devices), (1, 2));
    assert_eq!(passing.one_sided + passing.mixed, usize::from(sign.alert));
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
    assert_eq!(between("30", "10"), only("U", "SW-A"));
    assert_eq!(between("10 t 20", "30 t 20"), only("U", "SW-B"));
    // Rien de noté en face, un trunk sans liste, ou un VLAN natif noté d'un seul côté : c'est un oubli.
    for other in ["", "t", "10 t"] {
        assert_eq!(between("t 30", other).as_deref(), Some("T 30"), "{other}");
    }
    assert_eq!(between("30 t 20", "t 20").as_deref(), Some("U 30"));
}

/// Un autre VLAN natif en face : il peut s'y mêler.
#[test]
fn deux_vlan_natifs_differents_se_disent() {
    let only = |letter: &str, side: &str| Some(format!("{letter} 30, côté {side} seulement"));
    let both = Some("T 30 / U 30".to_owned());
    assert_eq!(between("30", "10 t"), only("U", "SW-A"));
    assert_eq!(between("30", "10 t 1-4094"), both);
    assert_eq!(between("30", "10 t 2-1001"), both);
    assert_eq!(between("20 t 10,30", "30 t 10"), both);
    assert_eq!(between("30 t 10", "20 t 10,30"), both);
    let document = plan(
        &[("SW-A", "switch"), ("SW-B", "switch")],
        &[
            ["SW-A", "SW-B", "20 t 10,30", "30 t 10"],
            ["SW-A", "SW-B", "t 30", "t 10"],
            ["SW-A", "SW-B", "t 30", "t 30"],
        ],
        &[],
    );
    let passing = on(&document, 30).unwrap();
    assert_eq!((passing.one_sided, passing.mixed), (1, 1));
    assert_eq!(passing.summary(false), "3 câbles, 2 en désaccord");
    let sign = &passing.signs[&id("l0")];
    assert!(sign.alert && sign.short == "T 30" && sign.full.is_none());
}

/// La Revue se tait, et le VLAN ne passe pas : le câble pâlit sans rien dire.
#[test]
fn ce_que_la_revue_tait_palit_sans_alerte() {
    for all in ["t 1-4094", "t 2-1001", "99 t 1-4094"] {
        for other in ["t 10", "t 10,20", "99 t 10"] {
            assert_eq!(between(all, other), None, "{all} / {other}");
            assert_eq!(between(other, all), None, "{other} / {all}");
        }
        assert_eq!(between(all, "t").as_deref(), Some("T 30"));
    }
    // Même devant une borne. Nommé, il lui est envoyé : elle en reçoit souvent plus qu'elle n'en emploie.
    for (sent, is_shown) in [("t 1-4094", false), ("t 30,40", true)] {
        let devices = [("SW", "switch"), ("Borne", "point-acces")];
        let document = plan(&devices, &[["SW", "Borne", sent, "99 t 40"]], &[(30, "")]);
        let passing = on(&document, 30).unwrap();
        assert_eq!(
            (passing.vlan.cables, passing.one_sided),
            (usize::from(is_shown), 0),
            "{sent}"
        );
    }
    // Un port d'accès en face d'un trunk.
    for trunk in ["t 30", "t 1-4094"] {
        assert_eq!(between(trunk, "10"), None, "{trunk}");
    }
}

/// Les VLAN dont la Revue dit du mal, lus dans ses phrases.
fn blamed(document: &Document) -> HashSet<u16> {
    let review = crate::review::review(&Arc::new(document.clone()));
    let mut blamed = HashSet::new();
    for finding in review.findings.iter().filter(|one| one.id.starts_with("vlan:")) {
        for part in finding.reason.split_inclusive('.') {
            let (before, after) = part.split_once(" : ").unwrap();
            let is_native = before.trim().starts_with("Non tagué");
            let said = if is_native { before } else { after };
            let words = said.split(|sign: char| !sign.is_ascii_digit() && sign != '-');
            for word in words.filter(|word| word.contains(|sign: char| sign.is_ascii_digit())) {
                let (first, last) = word.split_once('-').unwrap_or((word, word));
                blamed.extend(first.parse::<u16>().unwrap()..=last.parse().unwrap());
            }
        }
    }
    blamed
}

/// Vrai si ce bout prend ce VLAN. `None` : il n'en dit rien.
fn takes(text: &str, number: u16) -> Option<bool> {
    let vlans = noted(text)?;
    let list = tagged(&vlans).map(VlanSet::new);
    if [vlans.untagged, vlans.voice].contains(&Some(vlan(number)))
        || list.as_ref().is_some_and(|list| list.has(vlan(number)))
    {
        return Some(true);
    }
    let is_closed = vlans.mode == PortMode::Access && vlans.untagged.is_some();
    let is_short = list.is_some_and(|list| !list.is_all());
    (is_closed || is_short).then_some(false)
}

/// La vue et la Revue ne se contredisent jamais, et un VLAN ne paraît jamais passer là où l'autre bout le refuse.
#[test]
fn la_vue_et_la_revue_sont_d_accord() {
    let settings = [
        "",
        "10",
        "20",
        "30",
        "t",
        "t 10",
        "t 30",
        "t 10,30",
        "t 10,20",
        "t 20-40",
        "t 1-4094",
        "t 2-1001",
        "10 t",
        "30 t",
        "30 t 10",
        "10 t 30",
        "20 t 10,30",
        "20 t 10",
        "30 t 10,30",
        "20 t 1-4094",
        "30 t 2-1001",
        "h 30",
        "10 h 30",
        "30 h 10",
        "v 30",
        "10 v 30",
        "20 v 30",
        "30 v 10",
        "10 v 40",
    ];
    let kinds = [
        ("switch", "switch"),
        ("switch", "telephone"),
        ("switch", "poste-travail"),
        ("routeur", "point-acces"),
        ("switch", "internet"),
        ("serveur", "serveur"),
    ];
    let (mut alerts, mut pale) = (0, 0);
    for (a_kind, b_kind) in kinds {
        for a in settings {
            for b in settings {
                let document = plan(&[("A", a_kind), ("B", b_kind)], &[["A", "B", a, b]], &[]);
                let blamed = blamed(&document);
                let known = all(&document);
                for number in [10, 20, 30, 40, 1_500] {
                    let what = format!("{a_kind} [{a}] / {b_kind} [{b}], VLAN {number}");
                    let passing = on(&document, number);
                    let listed = known.iter().find(|one| one.number == vlan(number));
                    assert_eq!(passing.as_ref().map(|own| &own.vlan), listed, "{what}");
                    let sign = passing.as_ref().and_then(|own| own.signs.values().next());
                    let is_alert = sign.is_some_and(|sign| sign.alert);
                    assert_eq!(is_alert, blamed.contains(&number), "{what}");
                    alerts += usize::from(is_alert);
                    if (a_kind, b_kind) != ("switch", "switch") || is_alert {
                        continue;
                    }
                    let ends = [takes(a, number), takes(b, number)];
                    // Un VLAN natif noté d'un seul côté est un oubli.
                    let is_untagged = [a, b].map(|end| noted(end).and_then(|vlans| vlans.untagged));
                    let is_lapse = is_untagged.contains(&Some(vlan(number))) && is_untagged.contains(&None);
                    let passes = ends.contains(&Some(true)) && (!ends.contains(&Some(false)) || is_lapse);
                    let has_names = passing.is_some();
                    assert_eq!(sign.is_some(), passes && has_names, "{what}");
                    pale += usize::from(ends.contains(&Some(true)) && !passes);
                }
            }
        }
    }
    assert!(alerts > 500 && pale > 50, "{alerts} {pale}");
}

/// Un port coupé, à un bout ou aux deux : rien n'y passe, et l'on voit lequel.
#[test]
fn un_port_coupe_se_dit_et_se_compte_a_part() {
    let devices = [("SW-A", "switch"), ("SW-B", "switch"), ("SW-C", "switch")];
    let cables = [
        ["SW-A", "SW-B", "t 30", "t 30"],
        ["SW-A", "SW-C", "t 30", "t 30"],
        ["SW-B", "SW-C", "30", "t 20"],
        ["SW-A", "SW-C", "t 1-4094", "t 20"],
    ];
    let shut = |ports: &[(usize, usize)]| {
        let document = plan(&devices, &cables, &[]);
        let mut devices = document.devices().to_vec();
        for (device, port) in ports {
            devices[*device].interfaces[*port].disabled = true;
        }
        Document::new("Plan", devices, document.links().to_vec()).unwrap()
    };
    let passing = |ports: &[(usize, usize)]| {
        let document = shut(ports);
        let passing = on(&document, 30).unwrap();
        let listed = all(&document).into_iter().find(|one| one.number == vlan(30));
        assert_eq!(listed.as_ref(), Some(&passing.vlan));
        passing
    };
    assert_eq!(passing(&[]).summary(false), "3 câbles, 3 équipements");
    assert_eq!(passing(&[]).detail(), "3 câbles, 3 équipements");
    assert!(!passing(&[]).is_uneven());
    // Le deuxième câble : un bout, puis les deux.
    for ports in [&[(2, 0)][..], &[(0, 1)], &[(0, 1), (2, 0)]] {
        let own = passing(ports);
        let sign = &own.signs[&id("l1")];
        assert_eq!(
            (&*sign.text, &*sign.short, sign.alert),
            ("T 30, port coupé", "T 30", true)
        );
        assert_eq!(own.cables, [true, true, true, false]);
        assert_eq!(own.summary(false), "2 câbles, 1 à port coupé");
        assert_eq!(own.summary(true), "2 câbles, 1 coupé");
    }
    // Tous : rien n'est atteint, et il se suit encore.
    let own = passing(&[(0, 0), (0, 1), (1, 1)]);
    assert_eq!(own.summary(false), "3 câbles à port coupé");
    assert_eq!((own.devices, own.reached), (0, vec![false; 3]));
    assert!(own.vlan.is_shown());
    assert_eq!(own.vlan.line(), "VLAN 30, sans nom, port coupé");
    // « Tous » face à une liste courte ne dit rien, même coupé.
    assert!(!own.signs.contains_key(&id("l3")));
}

/// Ce que la Revue ne compare pas ne s'alerte pas ici non plus.
#[test]
fn un_cable_que_la_revue_ne_compare_pas_reste_net() {
    let base = plan(
        &[("SW-A", "switch"), ("SW-B", "switch")],
        &[["SW-A", "SW-B", "t 30", "t 20"]],
        &[],
    );
    assert_eq!(on(&base, 30).unwrap().one_sided, 1);
    let mut links = base.links().to_vec();
    links[0].medium = Medium::Console;
    let console = Document::new("Plan", base.devices().to_vec(), links).unwrap();
    let mut devices = base.devices().to_vec();
    devices[1].interfaces[0].shared = true;
    let shared = Document::new("Plan", devices, base.links().to_vec()).unwrap();
    for document in [console, shared] {
        let passing = on(&document, 30).unwrap();
        assert_eq!(passing.summary(false), "1 câble, 2 équipements");
        assert!(blamed(&document).is_empty());
    }
}

/// Le compte est celui de la page que l'on voit, avec ses renvois. Un VLAN qui n'est que sur une autre se suit encore.
#[test]
fn une_page_compte_ses_cables_et_ceux_qui_la_quittent() {
    let devices = [
        ("SW-A", "switch"),
        ("SW-B", "switch"),
        ("SW-C", "switch"),
        ("SW-D", "switch"),
    ];
    let cables = [
        ["SW-A", "SW-B", "t 20,30", "t 20,30"],
        ["SW-B", "SW-C", "t 30", "t 30"],
        ["SW-A", "SW-C", "40", "40"],
    ];
    let one = plan(&devices, &cables, &[]);
    let pages = ["p1", "p2", "p3"].map(|name| Page {
        id: id(name),
        name: name.to_owned(),
    });
    // A et B sur la première, B et C sur la seconde, D seul sur la dernière. Le câble de A à C n'a que des renvois.
    let mut all_devices = one.devices().to_vec();
    all_devices[1].elsewhere = vec![Presence {
        page: id("p2"),
        position: Position::default(),
    }];
    all_devices[2].page = Some(id("p2"));
    all_devices[3].page = Some(id("p3"));
    let document = Document::paged("Plan", pages.to_vec(), all_devices, one.links().to_vec()).unwrap();
    let document = Arc::new(document);
    let (first, second) = ([(1, 2), (2, 2), (1, 1)], [(1, 1), (2, 2), (1, 1)]);
    for (page, counts) in [(0, first), (1, second), (2, [(0, 0); 3])] {
        let sheet = document.on_page(page);
        let known = known(&document, &sheet);
        let found: Vec<_> = known
            .iter()
            .map(|one| (one.number.number(), one.cables))
            .collect();
        assert_eq!(
            found,
            [(20, counts[0].0), (30, counts[1].0), (40, counts[2].0)],
            "{page}"
        );
        for (one, (_, devices)) in known.into_iter().zip(counts) {
            let passing = Passing::of(&document, &sheet, one.number).unwrap();
            assert_eq!(passing.vlan, one);
            assert_eq!(passing.cables.len(), sheet.links().len());
            assert_eq!(passing.devices, devices, "{page} {}", one.number);
        }
    }
    let empty = Passing::of(&document, &document.on_page(2), vlan(20)).unwrap();
    assert_eq!(empty.summary(false), "Rien sur cette page");
    assert_eq!(empty.detail(), "Rien sur cette page");
    assert!(Passing::of(&document, &document.on_page(1), vlan(50)).is_none());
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
    let passing = on(&plan(&devices, &cables, &[]), 30).unwrap();
    let says = |cable: &str| passing.signs[&id(cable)].text.clone();
    assert_eq!((says("l0"), says("l1")), ("T 30".to_owned(), "T 30".to_owned()));
    assert_eq!(says("l2"), "U 30, côté Tel seulement");
    assert_eq!(passing.summary(false), "3 câbles, 1 d'un seul côté");
    assert_eq!(passing.summary(true), "3 câbles, 1 d'un seul côté");
    // La bulle dit tout, équipements compris, une seule fois.
    assert_eq!(passing.detail(), "3 câbles, 4 équipements, 1 d'un seul côté");
    assert!(passing.is_uneven());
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
    let passing = on(&document, 30).unwrap();
    assert_eq!(passing.cables, [true, false, true]);
    assert!(!passing.signs[&id("moitie")].alert);
}

#[test]
fn les_vlan_d_un_agregat_remplacent_ceux_de_ses_ports() {
    let devices = [("SW-A", "switch"), ("SW-B", "switch")];
    let cables = [["SW-A", "SW-B", "t 10", "t 10"], ["SW-A", "SW-B", "t 10", "t 10"]];
    let document = plan(&devices, &cables, &[(10, "")]);
    let aggregate = |device: &str, vlans: &str| Aggregate {
        lacp: None,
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
    let passing = on(&both, 30).unwrap();
    // Deux câbles : comme la légende.
    assert_eq!(passing.summary(false), "2 câbles, 2 équipements");
    assert_eq!(on(&both, 10).unwrap().vlan.cables, 0);
    let lonely = on(&with("t 30", "t 20"), 30).unwrap();
    assert_eq!(lonely.summary(false), "2 câbles, 2 d'un seul côté");
    // Un agrégat sans VLAN n'en a pas, même si ses ports en gardent.
    assert_eq!(all(&with("", ""))[0].cables, 0);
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
    let found = all(&plan(&devices, &cables, &declared));
    let all_found: Vec<_> = found
        .iter()
        .map(|one| (one.number.number(), one.name.as_deref(), one.cables))
        .collect();
    // « Tous » compte pour chacun, et n'en ajoute aucun à la liste.
    assert_eq!(
        all_found,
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
    let alone = all(&plan(&devices, &cables[1..], &declared));
    let empty: Vec<u16> = alone
        .iter()
        .filter(|one| one.cables == 0)
        .map(|one| one.number.number())
        .collect();
    assert_eq!(empty, [30, 50]);
    // Un VLAN déclaré que rien ne porte se suit quand même : on peut y avoir retiré son dernier câble.
    let passing = on(&plan(&devices, &cables[1..], &declared), 50).unwrap();
    assert_eq!(passing.summary(false), "Rien sur cette page");
    assert_eq!(passing.devices, 0);
    assert!(all(&plan(&devices, &cables[..1], &[])).is_empty());
}

/// La liste et la vue comptent la même chose, sur tous les modèles.
#[test]
fn la_liste_et_la_vue_sont_d_accord() {
    let mut count = 0;
    let templates = samples::Template::ALL.map(|one| samples::template(one).unwrap());
    let others = [samples::siege().unwrap(), samples::bundles().unwrap()];
    for document in templates.into_iter().chain(others) {
        for one in all(&document) {
            let passing = on(&document, one.number.number()).unwrap();
            assert_eq!(passing.vlan, one, "{}", document.title());
            count += 1;
        }
        assert!(on(&document, 4_001).is_none());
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
        shut: 0,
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
    let passing = on(&document, 30).unwrap();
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
        shut: 0,
    };
    let (phone, plain) = (vlan(130, Some("Téléphonie")), vlan(30, None));
    for text in ["", " ", "13", "130", "VLAN 13", "tele", "PHONIE", "vlan"] {
        assert!(phone.is_found(text), "{text}");
    }
    assert!(!phone.is_found("30") && plain.is_found("30") && !plain.is_found("tele"));
    assert_eq!(phone.line(), "VLAN 130, Téléphonie, 1 câble");
    assert_eq!(plain.line(), "VLAN 30, sans nom, 1 câble");
}
