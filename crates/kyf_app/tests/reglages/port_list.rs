//! L'onglet « Ports » : la liste, le port déplié, ce qui s'y tape, et la déclaration d'un VLAN.

use crate::{device, document, id, link, play, port, vlans};
use kyf_app::details::{self, Field, PortLine, Shown, port_details, port_list};
use kyf_app::session::{Refused, Session};
use kyf_edit::{Command, PortSetting, VlanSetting};
use kyf_model::{
    Aggregate, Color, Document, Interface, MAX_INTERFACES, ObjectId, PortKind, PortMode, Vlan, VlanId,
};
use std::time::{Duration, Instant};

const TRUNK: PortMode = PortMode::Trunk;
const ACCESS: PortMode = PortMode::Access;

/// Un cœur de réseau : 1/1 en trunk vers `fw`, 1/2 en accès vers `pc`, 1/10 libre, 1/3 et 1/4 dans Po1, `w` en Wi-Fi.
fn core() -> Document {
    let mut ports = vec![
        port("1/10", 1_000, None),
        port("1/1", 10_000, vlans(TRUNK, Some(99), Some("10,20,30-40"))),
        port("1/2", 2_500, vlans(ACCESS, Some(10), Some("7"))),
        port("1/3", 100, vlans(ACCESS, Some(5), None)),
        port("1/4", 0, None),
        port("w", 0, None),
    ];
    ports[5].kind = PortKind::Radio;
    ports[2].disabled = true;
    let mut bundle = Aggregate::new(id("po"), id("core"), "Po1", vec![id("1/3"), id("1/4")]);
    bundle.vlans = vlans(TRUNK, None, Some("50"));
    let devices = vec![
        device("core", ports),
        device("fw", vec![port("x1", 0, None)]),
        device("pc", vec![port("eth0", 0, None)]),
    ];
    let links = vec![
        link("l1", ("fw", "x1"), ("core", "1/1")),
        link("l2", ("core", "1/2"), ("pc", "")),
    ];
    let declared = [10, 20, 99].map(|number| Vlan {
        id: id(&format!("v{number}")),
        number: VlanId::new(number).unwrap(),
        name: String::new(),
        color: None,
        details: None,
    });
    let document = document(devices, links, vec![bundle]);
    document.with_vlans(declared.to_vec()).unwrap()
}

fn lines(document: &Document) -> Vec<PortLine> {
    port_list(document, &id("core")).lines
}

#[test]
fn la_liste_dit_le_nom_le_lien_l_etat_le_mode_les_vlan_et_le_debit() {
    let list = port_list(&core(), &id("core"));
    let all: Vec<_> = list
        .lines
        .iter()
        .map(|line| {
            (
                &*line.name,
                line.link().0,
                line.mode_name(),
                &*line.vlans,
                &*line.speed,
            )
        })
        .collect();
    assert_eq!(
        all,
        [
            ("1/1", "fw · x1", "Trunk", "U 99 · T 10,20,30-40", "10G"),
            ("1/2", "pc", "Accès", "10", "2,5G"),
            // Dans un agrégat, ce sont les VLAN de l'agrégat.
            ("1/3", "agrégat Po1", "Trunk", "50", "100M"),
            ("1/4", "agrégat Po1", "Trunk", "50", ""),
            ("1/10", "—", "", "", "1G"),
            ("w", "Wi-Fi", "", "", ""),
        ]
    );
    assert_eq!(list.summary, "1 libre · 3 trunks · 1 désactivé");
    let spoken: Vec<String> = list.lines.iter().map(PortLine::spoken).collect();
    assert_eq!(
        spoken[0],
        "Port 1/1, relié à fw · x1, Trunk, VLAN U 99 · T 10,20,30-40, 10G"
    );
    assert_eq!(spoken[1], "Port 1/2, relié à pc, désactivé, Accès, VLAN 10, 2,5G");
    assert_eq!(spoken[4], "Port 1/10, libre, 1G");

    assert_eq!(port_list(&core(), &id("parti")), details::PortList::default());
}

/// Un port qui a le nom de son équipement ne se répète pas : « Internet », et non « Internet · Internet ».
#[test]
fn un_port_du_meme_nom_que_son_equipement_se_dit_une_fois() {
    let devices = vec![
        device("core", vec![port("1/1", 0, None), port("1/2", 0, None)]),
        device("Internet", vec![port("Internet", 0, None), port("wan", 0, None)]),
    ];
    let links = vec![
        link("l1", ("core", "1/1"), ("Internet", "Internet")),
        link("l2", ("core", "1/2"), ("Internet", "wan")),
    ];
    let list = lines(&document(devices, links, Vec::new()));
    let said = list.iter().map(|line| (line.link().0, &*line.towards[0].port));
    let wanted = [("Internet", ""), ("Internet · wan", "wan")];
    assert!(said.eq(wanted), "{list:?}");
    assert_eq!(list[0].spoken(), "Port 1/1, relié à Internet");
}

#[test]
fn le_filtre_cherche_les_noms_les_liens_les_etats_et_les_vlan() {
    let document = core();
    let found = |text: &str| -> Vec<String> {
        let all = lines(&document).into_iter();
        all.filter(|line| line.matches(text))
            .map(|line| line.name)
            .collect()
    };
    assert_eq!(found("FW").join(" "), "1/1");
    assert_eq!(found("libre").join(" "), "1/10");
    assert_eq!(found("trunk").join(" "), "1/1 1/3 1/4");
    assert_eq!(found("desactive").join(" "), "1/2");
    assert_eq!(found("po1").join(" "), "1/3 1/4");
    // 35 est dans une plage ; la liste taguée d'un accès ne compte pas.
    assert_eq!(found("35").join(" "), "1/1");
    assert_eq!(found("vlan 7").join(" "), "");
    assert_eq!(found("10").join(" "), "1/1 1/2 1/10");
    assert_eq!(found("VLAN 10").join(" "), "1/1 1/2");
    assert_eq!(found(" ").len(), 6);
}

/// Un VLAN seul : en accès, sans étiquette, dans une liste ou une plage, en voix, ou par l'agrégat. La liste d'un accès ne compte pas.
#[test]
fn un_vlan_se_cherche_dans_tout_ce_qu_un_port_porte() {
    let mut document = core();
    let on = |document: &Document, number: u16| {
        let vlan = VlanId::new(number).unwrap();
        let own = lines(document).into_iter().filter(|line| line.carries(vlan));
        own.map(|line| line.name).collect::<Vec<_>>().join(" ")
    };
    assert_eq!(on(&document, 10), "1/1 1/2");
    assert_eq!(on(&document, 99), "1/1");
    assert_eq!(on(&document, 35), "1/1");
    assert_eq!(on(&document, 41), "");
    assert_eq!(on(&document, 7), "", "la liste d'un accès");
    assert_eq!(
        (on(&document, 50), on(&document, 5)),
        ("1/3 1/4".to_owned(), String::new())
    );
    let note = |document: &Document, number: u16| {
        port_list(document, &id("core")).silent_note(VlanId::new(number).unwrap())
    };
    assert_eq!(note(&document, 35), None);

    let mut devices = document.devices().to_vec();
    let all = &mut devices[0].interfaces;
    all[2].vlans.as_mut().unwrap().voice = VlanId::new(35);
    for rank in [0, 4] {
        all[rank].vlans = vlans(TRUNK, Some(99), None);
    }
    document = Document::new("", devices, Vec::new()).unwrap();
    assert_eq!(on(&document, 35), "1/1 1/2");
    let said = note(&document, 35).unwrap();
    assert_eq!(
        said,
        "2 trunks n'ont pas de liste de VLAN : rien ne dit s'ils le portent."
    );
    assert_eq!(note(&document, 99), None, "ils le portent, sans étiquette");

    // Un port hybride sans liste ne dit rien non plus.
    let mut devices = document.devices().to_vec();
    devices[0].interfaces[4].vlans = vlans(PortMode::Hybrid, Some(99), None);
    document = Document::new("", devices.clone(), Vec::new()).unwrap();
    assert_eq!(
        note(&document, 35).unwrap(),
        "1 trunk et 1 port hybride n'ont pas de liste de VLAN : rien ne dit s'ils le portent."
    );
    devices[0].interfaces[0].vlans = None;
    document = Document::new("", devices, Vec::new()).unwrap();
    assert_eq!(
        note(&document, 35).unwrap(),
        "1 port hybride n'a pas de liste de VLAN : rien ne dit s'il le porte."
    );
    assert_eq!(note(&document, 99), None);
}

/// Reliés, Libres : un port d'agrégat, coupé ou en Wi-Fi n'est ni l'un ni l'autre. Le texte s'y ajoute.
#[test]
fn les_ports_montres_se_choisissent() {
    let mut document = core();
    let names = |document: &Document, shown: Shown, text: &str| {
        let all = lines(document).into_iter();
        let own = all.filter(|line| shown.takes(line) && line.matches(text));
        own.map(|line| line.name).collect::<Vec<_>>().join(" ")
    };
    assert_eq!(names(&document, Shown::All, ""), "1/1 1/2 1/3 1/4 1/10 w");
    assert_eq!(names(&document, Shown::Wired, ""), "1/1 1/2");
    assert_eq!(names(&document, Shown::Wired, "fw"), "1/1");
    assert_eq!(names(&document, Shown::Free, ""), "1/10");
    let mut devices = document.devices().to_vec();
    devices[0].interfaces[0].disabled = true;
    document = Document::new("", devices, Vec::new()).unwrap();
    assert!(!names(&document, Shown::Free, "").contains("1/10"));
    assert_eq!(Shown::Free.nothing(false), "Aucun port libre.");
    assert_eq!(Shown::Wired.nothing(false), "Aucun port relié.");
    assert_eq!(Shown::Wired.nothing(true), "Aucun port ne correspond.");
}

#[test]
fn un_port_deplie_dit_ce_qui_surprend() {
    let document = core();
    let own = |port: &str| port_details(&document, &id("core"), &id(port)).unwrap();
    let one = own("1/1");
    assert_eq!(
        (&*one.name, &*one.speed, &*one.untagged, &*one.tagged, one.mode),
        ("1/1", "10000", "99", "10,20,30-40", Some(TRUNK))
    );
    assert!(one.bundle_notes.is_empty() && one.tagged_note.is_none() && one.name_note.is_none());
    let unknown = one.unknown.unwrap();
    assert_eq!((unknown.first.number(), unknown.count), (30, 11));
    assert_eq!(
        unknown.note(),
        "VLAN 30 et 10 autres : pas déclarés dans ce schéma."
    );
    assert_eq!(
        one.stays.as_deref(),
        Some("Relié à fw : retirez d'abord le câble.")
    );
    let two = own("1/2");
    assert_eq!(two.tagged_note.as_deref(), Some("7 : ne compte pas en accès."));
    assert!(two.is_disabled && two.unknown.is_none());
    let three = own("1/3");
    assert_eq!(
        (three.mode, &*three.tagged, &*three.untagged),
        (Some(TRUNK), "50", "")
    );
    assert_eq!(three.bundle_notes[0], "Vaut pour tout l'agrégat Po1.");
    assert!(three.bundle_notes[1].contains("Le port 1/3 garde ses propres VLAN (5)"));
    assert_eq!(
        three.stays.as_deref(),
        Some("Il est dans l'agrégat Po1 : il ne se retire pas.")
    );
    let free = own("1/10");
    assert_eq!((free.stays, free.unknown, free.mode), (None, None, None));
    assert!(port_details(&document, &id("core"), &id("parti")).is_none());
    // Deux ports du même nom : dit, et gardé.
    let mut session = Session::new(document.clone());
    let rename = Field::PortName(id("1/10")).command(&id("core"), "W").unwrap();
    play(&mut session, &rename);
    let twice = port_details(session.document(), &id("core"), &id("1/10")).unwrap();
    assert_eq!(twice.name_note.as_deref(), Some("Un autre port a déjà ce nom."));
}

/// « Tous » n'est pas une liste de VLAN inconnus.
#[test]
fn un_trunk_qui_porte_tout_n_a_rien_a_declarer() {
    for (list, count) in [("1-4094", 0), ("2-1001", 0), ("1-4094,3000", 1), ("100-102", 3)] {
        let own = vec![port("p", 0, vlans(TRUNK, None, Some(list)))];
        let document = document(vec![device("core", own)], Vec::new(), Vec::new());
        let own = port_details(&document, &id("core"), &id("p")).unwrap();
        assert_eq!(own.unknown.map_or(0, |own| own.count), count, "{list}");
    }
}

/// Chaque champ écrit une fois, d'un pas ; un port d'agrégat écrit sur l'agrégat.
#[test]
fn chaque_champ_d_un_port_ecrit_un_pas() {
    let start = Session::new(core());
    let write = |field: &Field, text: &str| {
        let mut session = Session::new(start.document().clone());
        let command = field.command(&id("core"), text).unwrap();
        play(&mut session, &command);
        assert!(session.play(&command).unwrap().is_none(), "{field:?}");
        let after = session.document().clone();
        assert!(session.undo().unwrap() && !session.can_undo());
        assert_eq!(*session.document(), *start.document());
        after
    };
    let own = |document: &Document, port: &str| port_details(document, &id("core"), &id(port)).unwrap();
    let free = id("1/10");
    assert_eq!(
        own(&write(&Field::PortName(free.clone()), "Gi10"), "1/10").name,
        "Gi10"
    );
    assert_eq!(
        own(&write(&Field::PortSpeed(free.clone()), "40 000"), "1/10").speed,
        "40000"
    );
    let text = "Vers la baie B, prise 12";
    assert_eq!(
        own(&write(&Field::PortDescription(free.clone()), text), "1/10").description,
        text
    );
    let access = own(&write(&Field::PortUntagged(free.clone()), "20"), "1/10");
    assert_eq!((access.mode, &*access.untagged), (Some(ACCESS), "20"));
    let before = own(start.document(), "1/10");
    assert_eq!(
        details::mode_notice(&before, &access).as_deref(),
        Some("Le port passe en accès.")
    );
    let after = write(&Field::PortTagged(id("1/2")), "20,30");
    assert_eq!(own(&after, "1/2").mode, Some(TRUNK));
    assert_eq!(own(&after, "1/2").untagged, "10");
    let after = write(&Field::PortTagged(id("1/3")), "20");
    assert_eq!(after.devices(), start.document().devices());
    assert_eq!(own(&after, "1/4").tagged, "20");
    let all: std::sync::Arc<[ObjectId]> = [id("1/10"), id("1/2")].into();
    let after = write(&Field::PortsAccess(all.clone()), "20");
    assert!(
        ["1/2", "1/10"]
            .map(|port| own(&after, port).untagged)
            .iter()
            .all(|own| own == "20")
    );
    let after = write(&Field::PortsTrunk(all), "20,99");
    assert!(
        ["1/2", "1/10"]
            .map(|port| own(&after, port).tagged)
            .iter()
            .all(|own| own == "20,99")
    );
}

fn declare(number: u16, name: &str) -> Command {
    let field = Field::NewVlan(VlanId::new(number).unwrap(), Some(Color([0x1f, 0x62, 0xb0])));
    field.command(&id("core"), name).unwrap()
}

/// Le VLAN d'un port et sa déclaration s'annulent d'un coup ; plus tard, ce sont deux pas.
#[test]
fn un_vlan_se_declare_dans_le_pas_du_port() {
    let start = core();
    let access = Field::PortUntagged(id("1/10"))
        .command(&id("core"), "42")
        .unwrap();
    let count = |session: &Session| session.document().vlans().len();
    for is_late in [false, true] {
        let mut session = Session::new(start.clone());
        play(&mut session, &access);
        let since = session.version();
        if is_late {
            let other = Field::PortSpeed(id("1/10")).command(&id("core"), "100").unwrap();
            play(&mut session, &other);
        }
        assert!(session.play_with(&declare(42, "Vidéo"), since).unwrap().is_some());
        assert_ne!(session.version(), since);
        assert_eq!(count(&session), 4);
        let own = port_details(session.document(), &id("core"), &id("1/10")).unwrap();
        assert!(own.unknown.is_none());
        let done = session.document().clone();
        assert!(session.undo().unwrap());
        assert_eq!(count(&session), 3);
        assert_eq!(*session.document() == start, !is_late);
        assert!(session.redo().unwrap());
        assert_eq!(*session.document(), done);
        // Déjà déclaré : rien ne se joint.
        let now = session.version();
        assert!(session.play_with(&declare(42, "Autre"), now).unwrap().is_none());
        session.freeze(true);
        assert_eq!(session.play_with(&declare(43, ""), now), Err(Refused::ReadOnly));
    }
}

#[test]
fn en_lecture_seule_aucun_port_ne_change() {
    let mut session = Session::new(core());
    session.freeze(true);
    let (device, port) = (id("core"), id("1/10"));
    let all = [
        Command::AddPort {
            device: device.clone(),
        },
        Command::RemovePort {
            device: device.clone(),
            port: port.clone(),
        },
        declare(42, ""),
        Command::SetPorts {
            device,
            ports: vec![port],
            setting: PortSetting::Vlans(VlanSetting::Mode(TRUNK)),
        },
    ];
    for command in all {
        assert_eq!(session.play(&command), Err(Refused::ReadOnly), "{command:?}");
    }
    assert_eq!(*session.document(), core());
}

/// Une couleur nouvelle d'abord ; toutes prises, la moins prise.
#[test]
fn la_couleur_proposee_est_la_moins_prise() {
    let with = |ranks: &[usize]| {
        let own = ranks.iter().enumerate().map(|(number, rank)| Vlan {
            id: id(&format!("v{number}")),
            number: VlanId::new(number as u16 + 1).unwrap(),
            name: String::new(),
            color: Some(details::COLORS[*rank].0),
            details: None,
        });
        let document = document(vec![device("core", Vec::new())], Vec::new(), Vec::new());
        details::next_color(&document.with_vlans(own.collect()).unwrap())
    };
    assert_eq!(with(&[]), 0);
    assert_eq!(with(&[0, 1, 3]), 2);
    assert_eq!(with(&[0, 1, 2, 3, 4, 5, 6, 0]), 1);
    let shades: std::collections::HashSet<_> = details::COLORS
        .iter()
        .map(|(color, _)| details::shade(*color))
        .collect();
    assert_eq!(shades.len(), details::COLORS.len());
}

/// Deux switchs pleins, reliés port à port : la liste se fait en une image.
#[test]
fn quatre_mille_ports_se_listent_vite() {
    let ports = || -> Vec<Interface> {
        let all = (0..MAX_INTERFACES)
            .map(|rank| port(&format!("1/{rank}"), 1_000, vlans(TRUNK, Some(1), Some("10,20"))));
        all.collect()
    };
    let links = (0..MAX_INTERFACES).map(|rank| {
        let port = format!("1/{rank}");
        link(&format!("l{rank}"), ("core", &port), ("other", &port))
    });
    let document = document(
        vec![device("core", ports()), device("other", ports())],
        links.collect(),
        Vec::new(),
    );
    let start = Instant::now();
    let all = lines(&document);
    assert_eq!(all.len(), MAX_INTERFACES);
    assert_eq!(all[9].link().0, "other · 1/9");
    let spent = start.elapsed();
    assert!(spent < Duration::from_millis(900), "{spent:?}");
}
