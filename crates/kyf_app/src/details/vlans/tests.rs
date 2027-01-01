use super::*;
use crate::legend::Legend;
use crate::samples;
use crate::session::Session;
use kyf_edit::{PortSetting, VlanChange, VlanSetting};
use kyf_model::{Aggregate, Device, Interface, Link, Medium, PortMode, Position, Vlan};

fn id(text: &str) -> ObjectId {
    ObjectId::new(text)
}

fn vlan(number: u16) -> VlanId {
    VlanId::new(number).unwrap()
}

fn noted(mode: PortMode, untagged: Option<u16>, list: &str) -> Option<PortVlans> {
    Some(PortVlans {
        voice: None,
        mode,
        untagged: untagged.map(vlan),
        tagged: VlanList::parse(list),
    })
}

/// Deux switchs de six ports, et ce que porte chaque bout de chaque câble, port par port.
fn document(ends: &[[Option<PortVlans>; 2]], declared: &[(u16, &str, Option<Color>)]) -> Document {
    let device = |name: &str, side: usize| Device {
        interfaces: (0..8)
            .map(|rank| Interface {
                vlans: ends.get(rank).and_then(|own| own.get(side).cloned().flatten()),
                ..Interface::new(id(&format!("p{rank}")), format!("1/{rank}"))
            })
            .collect(),
        ..Device::new(id(name), "switch", name, Position { x: 0.0, y: 0.0 })
    };
    let links = (0..ends.len()).map(|rank| {
        let end = |device: &str| End {
            device: id(device),
            interface: Some(id(&format!("p{rank}"))),
        };
        Link::new(id(&format!("l{rank}")), end("A"), end("B"), Medium::Copper)
    });
    let vlans = declared
        .iter()
        .enumerate()
        .map(|(rank, (number, name, color))| Vlan {
            details: None,
            id: id(&format!("v{rank}")),
            number: vlan(*number),
            name: (*name).to_owned(),
            color: *color,
        });
    let devices = vec![device("A", 0), device("B", 1), device("C", 9)];
    Document::new("Essai", devices, links.collect())
        .unwrap()
        .with_vlans(vlans.collect())
        .unwrap()
}

fn said(lines: &[VlanLine]) -> Vec<(u16, usize)> {
    lines
        .iter()
        .map(|line| (line.number.number(), line.cables))
        .collect()
}

#[test]
fn la_liste_dit_ce_que_portent_les_cables() {
    let trunk = |list| noted(PortMode::Trunk, None, list);
    let ends = [
        [trunk("10,20-22"), trunk("10,20")],
        // Le natif d'un trunk et d'un hybride compte ; un seul bout suffit.
        [noted(PortMode::Hybrid, Some(99), "10"), None],
        // En accès, la liste taguée est gardée sans compter.
        [
            noted(PortMode::Access, Some(30), "50"),
            noted(PortMode::Access, Some(30), ""),
        ],
        // « Tous » porte ceux que l'on connaît, et n'en nomme aucun.
        [trunk("1-4094"), None],
        // Un trunk sans liste ne dit rien.
        [trunk(""), trunk("")],
    ];
    let own = document(
        &ends,
        &[(30, "Téléphonie", None), (10, "Bureaux", None), (40, " ", None)],
    );
    let found = vlans(&own);
    assert_eq!(said(&found.declared), [(10, 3), (30, 2), (40, 1)]);
    assert_eq!(said(&found.carried), [(20, 2), (21, 2), (22, 2), (99, 2)]);
    assert_eq!(found.summary(), "3 VLAN · 4 pas déclarés");
    assert_eq!(found.declare_all().unwrap(), "Déclarer les 4");
    assert_eq!(found.declared[1].spoken(), "VLAN 30, Téléphonie, 2 câbles");
    assert_eq!(found.declared[2].spoken(), "VLAN 40, sans nom, 1 câble");
}

/// Les VLAN d'un agrégat remplacent ceux de ses ports, même s'il n'en a pas.
#[test]
fn les_vlan_d_un_agregat_comptent_pour_ses_cables() {
    let trunk = |list| noted(PortMode::Trunk, None, list);
    let ends = [[trunk("10"), None], [trunk("10"), None], [trunk("10"), None]];
    let mut bundle = Aggregate::new(id("po"), id("A"), "Po1", vec![id("p0"), id("p1")]);
    bundle.vlans = trunk("20");
    let own = document(&ends, &[]).with_aggregates(vec![bundle]).unwrap();
    assert_eq!(said(&vlans(&own).carried), [(10, 1), (20, 2)]);
    assert_eq!(vlan_place(&own, vlan(20)).unwrap(), "Câbles : A — B (2 câbles).");
    assert_eq!(vlan_place(&own, vlan(10)).unwrap(), "Câble : A — B.");
}

/// Le VLAN de voix d'un port d'accès passe par son câble, comme dans la vue d'un VLAN. Un trunk, lui, l'a dans sa liste.
#[test]
fn la_voix_d_un_port_compte() {
    let phone = |mode, list| {
        noted(mode, Some(10), list).map(|own| PortVlans {
            voice: Some(vlan(40)),
            ..own
        })
    };
    let access = || phone(PortMode::Access, "");
    let ends = [
        [access(), None],
        [access(), access()],
        [phone(PortMode::Trunk, "20"), None],
    ];
    let own = document(&ends, &[(40, "Voix", None)]);
    let found = vlans(&own);
    assert_eq!(said(&found.declared), [(40, 2)]);
    assert_eq!(said(&found.carried), [(10, 3), (20, 1)]);
    let followed: Vec<_> = Session::new(own.clone()).vlans();
    let followed: Vec<_> = followed
        .iter()
        .map(|own| (own.number.number(), own.cables))
        .collect();
    assert_eq!(followed, [(10, 3), (20, 1), (40, 2)]);
    assert_eq!(vlan_place(&own, vlan(40)).unwrap(), "Câbles : A — B (2 câbles).");
    // Sur un port libre aussi.
    let mut devices = document(&[], &[]).devices().to_vec();
    devices[2].interfaces[3].vlans = access();
    let free = Document::new("Essai", devices, Vec::new()).unwrap();
    assert_eq!(vlan_place(&free, vlan(40)).unwrap(), "Port : 1/3 de C.");
}

/// La légende compte les mêmes câbles, tant qu'aucune liste ne dit « tous ».
#[test]
fn la_liste_et_la_legende_disent_le_meme_nombre() {
    for document in [samples::siege().unwrap(), samples::generated(500).unwrap()] {
        let found = vlans(&document);
        let all = found.declared.iter().chain(&found.carried);
        let mut all: Vec<_> = all
            .filter(|line| line.cables > 0)
            .map(|line| (line.number, line.cables))
            .collect();
        all.sort_unstable();
        let legend = Legend::of(&document).vlans;
        let legend: Vec<_> = legend.iter().map(|own| (own.number, own.cables)).collect();
        assert!(!legend.is_empty());
        assert_eq!(all, legend);
    }
}

#[test]
fn le_sous_titre_s_accorde() {
    let trunk = |list| noted(PortMode::Trunk, None, list);
    let wired = |list| [[trunk(list), None]];
    assert_eq!(vlans(&document(&[], &[])).summary(), "Aucun VLAN");
    let bare = vlans(&document(&wired("10,20"), &[]));
    assert_eq!(
        (&*bare.summary(), bare.declare_all().as_deref()),
        ("Aucun VLAN", Some("Déclarer les 2"))
    );
    let one = vlans(&document(&wired("10,20"), &[(10, "", None)]));
    assert_eq!(
        (&*one.summary(), one.declare_all()),
        ("1 VLAN · 1 pas déclaré", None)
    );
    assert_eq!(
        vlans(&document(&wired("10"), &[(10, "", None)])).summary(),
        "1 VLAN"
    );
}

#[test]
fn un_numero_se_refuse_avec_sa_raison() {
    let own = document(&[], &[(30, " Télé\u{202e}phonie\n", None), (31, "", None)]);
    for (text, wanted) in [
        ("", "Un numéro, de 1 à 4094."),
        ("  ", "Un numéro, de 1 à 4094."),
        ("0", "0 : un VLAN va de 1 à 4094."),
        ("4095", "4095 : un VLAN va de 1 à 4094."),
        (
            "99999999999999999999",
            "99999999999999999999 : un VLAN va de 1 à 4094.",
        ),
        ("-1", "« -1 » n'est pas un numéro de VLAN."),
        ("10-20", "« 10-20 » n'est pas un numéro de VLAN."),
        ("voix", "« voix » n'est pas un numéro de VLAN."),
        ("30", "Le VLAN 30 est déjà déclaré : Téléphonie."),
        (" 030 ", "Le VLAN 30 est déjà déclaré : Téléphonie."),
        ("31", "Le VLAN 31 est déjà déclaré."),
    ] {
        assert_eq!(new_number(&own, text), Err(wanted.to_owned()), "{text}");
    }
    for (text, wanted) in [("1", 1), (" 4094 ", 4094), ("32", 32)] {
        assert_eq!(new_number(&own, text), Ok(vlan(wanted)));
    }
}

#[test]
fn la_recherche_prend_le_debut_du_numero_ou_le_nom() {
    let line = VlanLine {
        number: vlan(130),
        name: "Téléphonie".to_owned(),
        color: None,
        cables: 0,
    };
    for text in [
        "",
        "1",
        "13",
        "vlan 130",
        "VLAN 1",
        "tele",
        "PHONIE",
        " téléphonie ",
    ] {
        assert!(line.matches(text), "{text}");
    }
    for text in ["30", "1300", "voix", "sans nom"] {
        assert!(!line.matches(text), "{text}");
    }
}

#[test]
fn les_couleurs_se_repartissent() {
    let list = noted(PortMode::Trunk, None, "1-9");
    let first = COLORS[0].0;
    let own = document(&[[list, None]], &[(100, "", Some(first))]);
    let Command::DeclareVlans { vlans } = declare_all(&vlans(&own)) else {
        panic!()
    };
    assert_eq!(vlans.len(), 9);
    let ranks: Vec<_> = vlans
        .iter()
        .map(|(_, own)| COLORS.iter().position(|(color, _)| Some(*color) == *own).unwrap())
        .collect();
    assert_eq!(
        ranks,
        [1, 2, 3, 4, 5, 6, 0, 1, 2],
        "le bleu est déjà pris une fois"
    );
}

#[test]
fn on_dit_ou_est_un_vlan() {
    let own = samples::siege().unwrap();
    let found = vlans(&own);
    for line in found.declared.iter().chain(&found.carried) {
        let place = vlan_place(&own, line.number);
        assert_eq!(place.is_some(), line.cables > 0, "{}", line.number);
    }
    // Non tagué, il passe aussi ; et un câble tiré de B vers A est entre les deux mêmes équipements.
    let access = || noted(PortMode::Access, Some(10), "");
    let own = document(&[[access(), None], [None, access()]], &[]);
    let mut links = own.links().to_vec();
    let back = &mut links[1];
    std::mem::swap(&mut back.a, &mut back.b);
    let own = Document::new("Essai", own.devices().to_vec(), links).unwrap();
    assert_eq!(vlan_place(&own, vlan(10)).unwrap(), "Câbles : A — B (2 câbles).");
    // Sans câble, mais noté sur un port libre.
    let free = |ports: &[&str]| {
        let own = document(&[], &[(10, "", None)]);
        let setting = PortSetting::Vlans(VlanSetting::Access(Some(vlan(10))));
        let mut session = Session::new(own);
        let ports = ports.iter().map(|port| id(port)).collect();
        let device = id("C");
        session
            .play(&Command::SetPorts {
                device,
                ports,
                setting,
            })
            .unwrap();
        session.document().clone()
    };
    assert_eq!(vlan_place(&document(&[], &[]), vlan(10)), None);
    assert_eq!(vlan_place(&free(&["p1"]), vlan(10)).unwrap(), "Port : 1/1 de C.");
    let many = free(&["p1", "p2", "p3", "p4", "p5"]);
    assert_eq!(
        vlan_place(&many, vlan(10)).unwrap(),
        "Ports : 1/1 de C, 1/2 de C, 1/3 de C et 2 autres."
    );
    let line = &vlans(&many).declared[0];
    let notice = vlan_removed(&many, line, Session::new(many.clone()).version());
    assert_eq!(
        notice.to_string(),
        "VLAN 10 retiré de la liste. 5 ports le notent encore."
    );
}

/// Déclarer, nommer, colorer, retirer : un pas chacun, qui s'annule au bit près ; rien en lecture seule.
#[test]
fn chaque_geste_est_un_pas() {
    let trunk = noted(PortMode::Trunk, None, "10,20");
    let start = document(&[[trunk, None]], &[(10, "Bureaux", Some(COLORS[0].0))]);
    let mut session = Session::new(start.clone());
    let number = vlan(10);
    let commands = [
        declare_all(&vlans(&start)),
        Command::SetVlan {
            number,
            change: VlanChange::Name("Postes".to_owned()),
        },
        Command::SetVlan {
            number,
            change: VlanChange::Color(Some(COLORS[2].0)),
        },
        Command::RemoveVlan { number },
    ];
    for command in &commands {
        let before = session.document().clone();
        assert!(session.play(command).unwrap().is_some());
        let after = session.document().clone();
        session.undo().unwrap();
        assert_eq!(*session.document(), before);
        session.redo().unwrap();
        assert_eq!(*session.document(), after);
    }
    let line = VlanLine {
        number,
        name: String::new(),
        color: None,
        cables: 1,
    };
    let now = session.version();
    let notice = vlan_removed(session.document(), &line, now);
    assert_eq!(
        notice.to_string(),
        "VLAN 10 retiré de la liste. 1 câble le porte encore."
    );
    assert_eq!((notice.undoes, notice.removes), (Some(now), true));
    assert_eq!(said(&vlans(session.document()).carried), [(10, 1)]);

    let mut session = Session::new(start.clone());
    session.freeze(true);
    for command in &commands {
        session.play(command).unwrap_err();
    }
    assert_eq!(*session.document(), start);
}
