//! Les câbles de « Général », l'onglet « Réseau », et donner un VLAN à des ports : ce que l'on en dit, et ce que cela change.

use crate::{device, document, id, link, port, vlans};
use kyf_app::addressing::Addressing;
use kyf_app::details::{self, PortsError};
use kyf_app::session::Session;
use kyf_model::{
    Aggregate, Device, Document, ObjectId, PortMode, Vlan, VlanDetails, VlanId, VlanList, noted,
};

fn number(own: u16) -> VlanId {
    VlanId::new(own).unwrap()
}

fn declared(document: Document, own: &[(u16, &str, &str)]) -> Document {
    let all = own.iter().map(|(rank, name, subnet)| Vlan {
        id: id(&format!("vlan {rank}")),
        number: number(*rank),
        name: (*name).to_owned(),
        color: None,
        details: noted(VlanDetails {
            subnets: vec![(*subnet).to_owned()],
            ..VlanDetails::default()
        }),
    });
    document.with_vlans(all.collect()).unwrap()
}

/// Un switch dont les ports disent tout ce qu'un port peut dire, et un agrégat.
fn switch() -> Document {
    let mut voiced = vlans(PortMode::Access, Some(10), None);
    voiced.as_mut().unwrap().voice = Some(number(20));
    let mut ports = vec![
        port("1/1", 1_000, vlans(PortMode::Access, Some(10), None)),
        port("1/2", 1_000, voiced),
        port("1/3", 1_000, vlans(PortMode::Trunk, Some(1), Some("30-31"))),
        port("1/4", 1_000, None),
        port("1/5", 1_000, vlans(PortMode::Access, Some(66), None)),
        port("1/6", 1_000, None),
        port("Gi-1", 1_000, None),
    ];
    ports[3].disabled = true;
    let mut bundle = Aggregate::new(id("po1"), id("sw"), "Po1", vec![id("1/5"), id("1/6")]);
    bundle.vlans = vlans(PortMode::Trunk, None, Some("99"));
    let made = document(vec![device("sw", ports)], vec![], vec![bundle]);
    declared(
        made,
        &[(10, "Bureaux", "10.0.10.0/24"), (99, "Gestion", "10.0.99.0/24")],
    )
}

fn own(document: &Document) -> &Device {
    document.device(&id("sw")).unwrap()
}

#[test]
fn les_cables_se_lisent_avec_leurs_ports_et_le_reste_se_compte() {
    let ports = (0..12)
        .map(|rank| port(&format!("p{rank}"), 1_000, None))
        .collect();
    let mut links: Vec<_> = (0..10)
        .map(|rank| link(&format!("l{rank}"), ("a", &format!("p{rank}")), ("b", "")))
        .collect();
    let whole = document(
        vec![device("a", ports), device("b", vec![])],
        links.clone(),
        vec![],
    );
    let all = details::wires(&Session::new(whole), &id("a"));
    assert_eq!(all.lines.len(), 10);
    assert_eq!(all.lines[0].ports, [Some("p0".to_owned()), None]);
    assert_eq!(all.lines[0].to, id("b"));
    assert_eq!(all.rest().unwrap(), "Les 10 câbles, dans Ports");
    links.truncate(details::MOST_CABLES);
    let few = document(vec![device("a", vec![]), device("b", vec![])], vec![], vec![]);
    assert!(details::wires(&Session::new(few), &id("a")).lines.is_empty());
}

/// « Internet Internet » : un port du même nom que son équipement ne s'écrit pas à sa suite. De son côté à lui, il se dit toujours.
#[test]
fn un_port_du_nom_de_son_equipement_ne_se_repete_pas() {
    let whole = document(
        vec![
            device("fw", vec![port("wan", 1_000, None)]),
            device("Internet", vec![port("Internet", 1_000, None)]),
        ],
        vec![link("l", ("fw", "wan"), ("Internet", "Internet"))],
        vec![],
    );
    let session = Session::new(whole);
    let line = |own: &str| details::wires(&session, &id(own)).lines.remove(0);
    let near = line("fw");
    assert_eq!((near.ports, near.repeats), ([Some("wan".to_owned()), None], true));
    assert_eq!(near.spoken, "Câble vers Internet, Cuivre (Ethernet), port wan");
    let far = line("Internet");
    assert!(!far.repeats);
    assert_eq!(
        far.spoken,
        "Câble vers fw, Cuivre (Ethernet), port Internet vers port wan"
    );
}

#[test]
fn le_masque_s_ecrit_en_toutes_lettres_avec_la_plage() {
    let whole = switch();
    let known = Addressing::new(&std::sync::Arc::new(whole));
    let said = |text: &str| details::mask_note(text, Some(&known)).map(|parts| parts.concat());
    assert_eq!(
        said("10.0.99.2/24").unwrap(),
        "Masque 255.255.255.0 · dans Gestion, VLAN 99."
    );
    assert_eq!(said("10.0.99.2").unwrap(), "Dans Gestion, VLAN 99.");
    assert_eq!(said("192.0.2.9/30").unwrap(), "Masque 255.255.255.252.");
    assert_eq!(said("192.0.2.9/0").unwrap(), "Masque 0.0.0.0.");
    assert_eq!(said("2001:db8::1/64").unwrap(), "64 bits de réseau.");
    assert_eq!((said("192.0.2.9"), said("10.0.99"), said("")), (None, None, None));
    // Le milieu, seul, va en chasse fixe.
    let parts = details::mask_note("10.0.99.2/24", None).unwrap();
    assert_eq!(parts, ["Masque ", "255.255.255.0", "."]);
}

#[test]
fn une_passerelle_hors_du_sous_reseau_se_dit() {
    let mut one = device("sw", vec![port("1/1", 1_000, None)]);
    let doubt = |one: &Device, text: &str| details::gateway_doubt(one, text);
    // Sans masque, on ne sait pas.
    one.address = Some("10.0.99.2".to_owned());
    assert_eq!(doubt(&one, "10.0.98.1"), None);
    one.address = Some("10.0.99.2/24".to_owned());
    assert_eq!(
        doubt(&one, "10.0.98.1").unwrap(),
        "10.0.98.1 n'est pas dans 10.0.99.0/24."
    );
    for fine in ["", "10.0.99.1", "10.0.99.1/24", "fe80::1", "2001:db8::1"] {
        assert_eq!(doubt(&one, fine), None, "{fine}");
    }
    assert!(doubt(&one, "10.0.99.1, 10.0.98.1").is_some());
    assert!(doubt(&one, "10.0.99").is_some(), "ne se lit pas");
    for near in ["fe80::1%eth0", "fe80::1%eth0/64"] {
        assert_eq!(doubt(&one, near), None, "{near}");
    }
    one.address = Some("fe80::2/64".to_owned());
    assert_eq!(doubt(&one, "2001:db8::1"), None);
    one.address = Some("10.0.99.2/24".to_owned());
    // Seule l'adresse de gestion compte : un port ne dit rien de la passerelle.
    one.interfaces[0].address = Some("10.0.98.2/24".to_owned());
    assert!(doubt(&one, "10.0.98.1").is_some());
    for unsure in [
        "",
        "10.0.99.2",
        "10.0.99.2/24, 10.0.97.2/24",
        "2001:db8::2/64",
        "dhcp",
    ] {
        one.address = Some(unsure.to_owned());
        assert_eq!(doubt(&one, "10.0.98.1"), None, "{unsure}");
    }
    // `/32` ne dit que lui-même.
    one.interfaces[0].address = None;
    one.address = Some("10.0.99.2/32".to_owned());
    assert_eq!(doubt(&one, "10.0.98.1"), None);
}

#[test]
fn les_vlan_se_deduisent_des_ports() {
    let whole = switch();
    let all = details::port_vlans(&whole, &id("sw"));
    let said: Vec<String> = all.all.iter().map(details::PortVlan::spoken).collect();
    // Dans un agrégat, celui de l'agrégat compte : 66 n'y est pas.
    assert_eq!(
        said,
        [
            "VLAN 1, pas déclaré, 1 port",
            "VLAN 10, Bureaux, 2 ports",
            "VLAN 20, pas déclaré, 1 port",
            "VLAN 30, pas déclaré, 1 port",
            "VLAN 31, pas déclaré, 1 port",
            "VLAN 99, Gestion, 2 ports",
        ]
    );
    assert_eq!(all.open_note(), None);
    // « Tous » ne se déroule pas.
    let mut open = vlans(PortMode::Trunk, Some(5), None).unwrap();
    open.tagged = VlanList::parse("1-4094");
    let whole = document(vec![device("sw", vec![port("1", 1, Some(open))])], vec![], vec![]);
    let all = details::port_vlans(&whole, &id("sw"));
    assert_eq!(all.all.len(), 1);
    assert_eq!(all.open_note().unwrap(), "Tous les VLAN passent par 1 port.");
}

/// Un `2-1001` ne porte pas tous les VLAN : « Réseau » le dit, et « Ports » dit la même chose. Le VLAN sans étiquette compte avec la liste.
#[test]
fn une_longue_plage_n_est_pas_tous_les_vlan() {
    let read = |lists: &[(u16, &str)]| {
        let ports = lists.iter().enumerate().map(|(rank, (untagged, list))| {
            let mut own = vlans(PortMode::Trunk, Some(*untagged), None).unwrap();
            own.tagged = VlanList::parse(list);
            port(&format!("1/{rank}"), 1, Some(own))
        });
        let whole = document(vec![device("sw", ports.collect())], vec![], vec![]);
        let list = details::port_list(&whole, &id("sw"));
        let shown = |number: u16| {
            let vlan = VlanId::new(number).unwrap();
            let count = list.lines.iter().filter(|line| line.carries(vlan)).count();
            (count, list.open_note(vlan).unwrap_or_default())
        };
        let note = details::port_vlans(&whole, &id("sw")).open_note();
        (note.unwrap_or_default(), shown(500), shown(1_500))
    };
    let none = (0, String::new());
    let (note, low, high) = read(&[(99, "2-1001")]);
    assert_eq!(note, "Les VLAN 2-1001 passent par 1 port.");
    assert_eq!(
        low,
        (
            1,
            "Aucun port ne nomme ce VLAN, 1 autre le porte dans une longue plage.".to_owned()
        )
    );
    assert_eq!(high, none);

    let (note, low, high) = read(&[
        (99, "2-1001"),
        (1, "2-4094"),
        (5, "1-4094"),
        (99, "500"),
        (99, "2-1001"),
    ]);
    assert_eq!(
        note,
        "Tous les VLAN passent par 2 ports. Les VLAN 2-1001 passent par 2 ports."
    );
    assert_eq!(
        low,
        (
            5,
            "1 port nomme ce VLAN, 2 autres portent tous les VLAN, 2 autres le portent dans une longue plage."
                .to_owned()
        )
    );
    assert_eq!(
        high,
        (
            2,
            "Aucun port ne nomme ce VLAN, 2 autres portent tous les VLAN.".to_owned()
        )
    );

    let (note, ..) = read(&[(99, "2-1001"), (99, "1-3967,4048-4093")]);
    assert_eq!(note, "De longues plages de VLAN passent par 2 ports.");
}

#[test]
fn les_ports_se_lisent_par_suites_et_par_virgules() {
    let whole = switch();
    let read = |text: &str| details::read_ports(own(&whole), text);
    let ids = |names: &[&str]| -> Vec<ObjectId> { names.iter().map(|name| id(name)).collect() };
    for text in ["1/1-1/3", "1/1-3", " 1/1 - 1/3 ", "1/1, 1/2;1/3\n1/2"] {
        assert_eq!(read(text).unwrap(), ids(&["1/1", "1/2", "1/3"]), "{text}");
    }
    // Un tiret dans un nom n'est pas une suite.
    assert_eq!(read("gi-1").unwrap(), ids(&["Gi-1"]));
    assert_eq!(read(" , "), Err(PortsError::Empty));
    let said = |text: &str| read(text).unwrap_err().to_string();
    assert_eq!(said("1/1, 1/9"), "1/9 n'est pas un port de cet équipement.");
    assert_eq!(
        said("1/5-1/8"),
        "1/7 et 1 autre ne sont pas des ports de cet équipement."
    );
    assert_eq!(said("1/3-1/1"), "1/3-1/1 : la suite est à l'envers.");
    assert_eq!(
        said("1/1-4000000000"),
        "1/1-4000000000 n'est pas un port de cet équipement."
    );
}

/// Un seul pas, et tout ce qui change de plus se dit avant.
#[test]
fn donner_un_vlan_dit_ses_effets_et_s_annule_d_un_pas() {
    let whole = switch();
    let weigh = |text: &str, vlan: u16, is_tagged: bool| {
        let ports = details::read_ports(own(&whole), text).unwrap();
        details::grant(&whole, own(&whole), &ports, number(vlan), is_tagged)
    };
    let tagged = weigh("1/1-1/4", 99, true);
    assert_eq!(
        tagged.effects,
        [
            "1/1, 1/2 et 1/4 passent en trunk.",
            "1/1 et 1/2 gardent leur VLAN d'accès, non tagué.",
            "1/2 a un VLAN voix qui ne compte plus.",
            "1/4 est désactivé, et le reste.",
        ]
    );
    assert_eq!(tagged.done, "VLAN 99, Gestion : 4 ports réglés.");
    let mut session = Session::new(whole.clone());
    assert!(session.play(&tagged.command.unwrap()).unwrap().is_some());
    let port = |session: &Session, rank: usize| own(session.document()).interfaces[rank].clone();
    assert_eq!(
        port(&session, 0).vlans,
        vlans(PortMode::Trunk, Some(10), Some("99"))
    );
    assert_eq!(
        port(&session, 2).vlans,
        vlans(PortMode::Trunk, Some(1), Some("30-31,99"))
    );
    assert!(port(&session, 3).disabled);
    session.undo().unwrap();
    assert_eq!(*session.document(), whole);

    let access = weigh("1/1-1/3", 20, false);
    assert_eq!(
        access.effects,
        [
            "1/2 a un VLAN voix qui ne compte plus.",
            "1/3 passe en accès.",
            "1/3 garde ses VLAN tagués dans le fichier, sans qu'ils comptent.",
            "1/1 et 1/2 quittent le VLAN 10.",
            "1/3 quitte le VLAN 1.",
        ]
    );
}

/// Un trunk sans liste reste comme il est, et une voix gardée qui revient se dit.
#[test]
fn un_trunk_sans_liste_et_une_voix_gardee_se_disent() {
    let mut voiced = vlans(PortMode::Trunk, None, Some("30"));
    voiced.as_mut().unwrap().voice = Some(number(20));
    let ports = vec![
        port("1/1", 1_000, vlans(PortMode::Trunk, None, None)),
        port("1/2", 1_000, vlans(PortMode::Hybrid, Some(1), None)),
        port("1/3", 1_000, voiced),
    ];
    let whole = document(vec![device("sw", ports)], vec![], vec![]);
    let weigh = |names: &[&str], is_tagged: bool| {
        let ports: Vec<ObjectId> = names.iter().map(|name| id(name)).collect();
        details::grant(&whole, own(&whole), &ports, number(99), is_tagged)
    };
    let bare = weigh(&["1/1", "1/2"], true);
    assert!(bare.command.is_none());
    assert_eq!(
        bare.effects,
        [
            "1/1 et 1/2 n'ont pas de liste de VLAN : rien n'y change.",
            "Rien à ajouter."
        ]
    );
    let access = weigh(&["1/3"], false);
    assert!(
        access
            .effects
            .contains(&"1/3 a un VLAN voix qui compte de nouveau.".to_owned())
    );
}

#[test]
fn un_agregat_et_un_port_deja_regle_se_disent() {
    let whole = switch();
    let weigh = |names: &[&str], vlan: u16, is_tagged: bool| {
        let ports: Vec<ObjectId> = names.iter().map(|name| id(name)).collect();
        details::grant(&whole, own(&whole), &ports, number(vlan), is_tagged)
    };
    let bundle = weigh(&["1/5"], 10, true);
    assert_eq!(bundle.effects, ["L'agrégat Po1 change pour ses 2 ports."]);
    let mut session = Session::new(whole.clone());
    session.play(&bundle.command.unwrap()).unwrap();
    let after = &session.document().aggregates()[0].vlans;
    assert_eq!(*after, vlans(PortMode::Trunk, None, Some("10,99")));
    // Déjà là : il n'y a rien à faire, et cela se lit.
    let idle = weigh(&["1/1"], 10, false);
    assert!(idle.command.is_none());
    assert_eq!(
        idle.effects,
        [
            "1/1 est déjà dans le VLAN 10 : rien n'y change.",
            "Rien à ajouter."
        ]
    );
    let some = weigh(&["1/1", "1/4"], 10, false);
    assert!(some.command.is_some());
    assert!(
        some.effects
            .contains(&"1/1 est déjà dans le VLAN 10 : rien n'y change.".to_owned())
    );
}
