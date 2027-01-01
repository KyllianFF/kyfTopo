//! Réunir en agrégat, le régler, le défaire : ce que le tiroir en dit.

use crate::{device, document, id, link, play, port, vlans};
use kyf_app::details::{self, Field};
use kyf_app::files;
use kyf_app::session::{Refused, Session};
use kyf_app::shortcuts::Action;
use kyf_app::texts::Notice;
use kyf_edit::Command;
use kyf_model::{Aggregate, Document, Lacp, MAX_MEMBERS, ObjectId, PortKind, PortMode, PortVlans, VlanId};

/// Trois câbles de SW-Core à SW-Etage1, dont un dessiné dans l'autre sens, et un vers SW-Etage2. Le port 1/6 n'a pas de câble.
fn office() -> Document {
    let trunk = || vlans(PortMode::Trunk, None, Some("10,40,99"));
    let access = || vlans(PortMode::Access, Some(10), None);
    let core = vec![
        port("1/3", 10_000, trunk()),
        port("1/4", 10_000, trunk()),
        port("1/5", 1_000, access()),
        port("1/6", 1_000, None),
        port("1/7", 1_000, None),
    ];
    let first = vec![
        port("1/1", 10_000, trunk()),
        port("1/2", 10_000, trunk()),
        port("1/8", 1_000, access()),
    ];
    let devices = vec![
        device("SW-Core", core),
        device("SW-Etage1", first),
        device("SW-Etage2", vec![port("1/1", 1_000, None)]),
    ];
    let links = vec![
        link("l1", ("SW-Core", "1/3"), ("SW-Etage1", "1/1")),
        link("l2", ("SW-Etage1", "1/2"), ("SW-Core", "1/4")),
        link("l3", ("SW-Core", "1/5"), ("SW-Etage1", "1/8")),
        link("l4", ("SW-Core", "1/7"), ("SW-Etage2", "1/1")),
        link("nu", ("SW-Core", ""), ("SW-Etage1", "")),
    ];
    // Les ports portent le même nom sur plusieurs équipements : leur identifiant les distingue.
    let mut devices = devices;
    let mut links = links;
    for device in &mut devices {
        for port in &mut device.interfaces {
            port.id = id(&format!("{} {}", device.id, port.name));
        }
    }
    for link in &mut links {
        for end in [&mut link.a, &mut link.b] {
            let whole = end
                .interface
                .as_ref()
                .map(|port| id(&format!("{} {port}", end.device)));
            end.interface = whole;
        }
    }
    document(devices, links, vec![])
}

fn ids(names: &[&str]) -> Vec<ObjectId> {
    names.iter().map(|name| id(name)).collect()
}

fn text(notice: &Notice) -> String {
    format!("{}{}", notice.name.as_deref().unwrap_or_default(), notice.text)
}

fn with_bundles(own: &[(&str, &str, &[&str], Option<PortVlans>)]) -> Document {
    let bundles = own.iter().map(|(name, device, ports, vlans)| {
        let ports = ports.iter().map(|port| id(&format!("{device} {port}")));
        let key = format!("{device} {name}");
        let mut one = Aggregate::new(id(&key), id(device), *name, ports.collect());
        one.vlans.clone_from(vlans);
        one
    });
    office().with_aggregates(bundles.collect()).unwrap()
}

#[test]
fn les_cables_choisis_se_lisent_dans_le_meme_sens() {
    let shown = details::cables(&office(), &ids(&["l3", "l2", "l1"]));
    assert_eq!(shown.between, "SW-Core — SW-Etage1");
    let lines: Vec<_> = shown
        .lines
        .iter()
        .map(|line| (&*line.ports, &*line.vlans))
        .collect();
    assert_eq!(
        lines,
        [
            ("1/3 — 1/1", "T 10,40,99"),
            ("1/4 — 1/2", "T 10,40,99"),
            ("1/5 — 1/8", "U 10")
        ]
    );
    let apart = details::cables(&office(), &ids(&["l1", "l4", "nu"]));
    assert_eq!(apart.between, "");
    assert_eq!(apart.lines[1].vlans, "");
    assert_eq!(apart.lines[2].ports, "sans port — sans port");
}

#[test]
fn deux_cables_se_reunissent_aux_deux_bouts_en_un_seul_pas() {
    let start = office();
    let mut session = Session::new(start.clone());
    let union = details::unite_cables(session.document(), &ids(&["l1", "l2"])).unwrap();
    assert!(union.notes(true).is_empty());
    let shown: Vec<_> = union
        .ends
        .iter()
        .map(|end| (end.label(), &*end.end.name, &*end.ports))
        .collect();
    assert_eq!(
        shown,
        [
            ("Nom sur SW-Core".to_owned(), "Po1", "1/3 et 1/4"),
            ("Nom sur SW-Etage1".to_owned(), "Po1", "1/1 et 1/2")
        ]
    );
    let names = ["Po1".to_owned(), "Po1".to_owned()];
    assert_eq!(union.refusal(session.document(), &names), None);
    let command = union.command(&names, Some(Lacp::Active));
    let report = session.play(&command).unwrap().unwrap();
    let Command::Bundle { ends, .. } = &command else {
        panic!()
    };
    let said = details::united(session.document(), &report, ends);
    assert_eq!(text(&said), "Agrégat Po1 créé, avec 2 câbles.");

    let lines = details::bundles(session.document(), &id("SW-Core"));
    assert_eq!(lines.len(), 1);
    assert_eq!(
        (
            &*lines[0].title,
            &*lines[0].size,
            &*lines[0].ports,
            &*lines[0].towards
        ),
        ("Po1", "2 ports", "1/3, 1/4", "SW-Etage1 · Po1")
    );
    assert_eq!(lines[0].spoken(), "Agrégat Po1, 2 ports, relié à SW-Etage1 · Po1");
    // Les VLAN se règlent désormais pour les deux agrégats.
    let own = details::cable(session.document(), &id("l1"))
        .unwrap()
        .vlans
        .unwrap();
    assert_eq!(
        own.notes,
        ["Vaut pour les agrégats Po1 de SW-Core et Po1 de SW-Etage1."]
    );
    assert!(session.undo().unwrap());
    assert!(!session.can_undo());
    assert_eq!(session.document(), &start);
}

#[test]
fn un_nom_different_a_chaque_bout_se_dit() {
    let mut session = Session::new(office());
    let union = details::unite_cables(session.document(), &ids(&["l1", "l2"])).unwrap();
    let command = union.command(&["Po1".to_owned(), "Po3".to_owned()], Some(Lacp::Active));
    let report = session.play(&command).unwrap().unwrap();
    let Command::Bundle { ends, .. } = &command else {
        panic!()
    };
    assert_eq!(
        text(&details::united(session.document(), &report, ends)),
        "Agrégats Po1 et Po3 créés, avec 2 câbles."
    );
}

#[test]
fn ce_qui_differe_se_dit_sans_empecher() {
    let union = details::unite_cables(&office(), &ids(&["l1", "l3"])).unwrap();
    assert_eq!(
        union.notes(true),
        [
            "VLAN différents : ceux des ports 1/3 et 1/1 seront gardés.",
            "Débits différents : un agrégat attend des ports pareils."
        ]
    );
    let union = details::unite_ports(&office(), &id("SW-Core"), &ids(&["SW-Core 1/3", "SW-Core 1/5"]));
    let union = union.unwrap();
    assert_eq!(
        union.notes(true)[0],
        "VLAN différents : ceux des ports 1/3 et 1/1 seront gardés."
    );
    // « Aussi sur… » décochée : l'avis ne parle plus que de ce bout.
    assert_eq!(
        union.notes(false)[0],
        "VLAN différents : ceux du port 1/3 seront gardés."
    );
    // Seul l'autre bout diffère : il est nommé.
    let mut devices = office().devices().to_vec();
    devices[1].interfaces[1].vlans = None;
    let other = Document::new("Bureau", devices, office().links().to_vec()).unwrap();
    assert_eq!(
        details::unite_cables(&other, &ids(&["l1", "l2"]))
            .unwrap()
            .notes(true),
        ["VLAN différents : ceux du port 1/1 de SW-Etage1 seront gardés."]
    );
    let ports = ids(&["SW-Core 1/3", "SW-Core 1/4"]);
    let union = details::unite_ports(&other, &id("SW-Core"), &ports).unwrap();
    assert!(union.notes(false).is_empty());
    assert_eq!(union.notes(true).len(), 1);
}

#[test]
fn chaque_refus_a_sa_phrase() {
    let no = |document: &Document, links: &[&str]| details::unite_cables(document, &ids(links)).unwrap_err();
    let start = office();
    assert_eq!(
        no(&start, &["l1", "l4"]),
        "Ces câbles ne relient pas les deux mêmes équipements."
    );
    assert_eq!(
        no(&start, &["l1", "nu"]),
        "Choisissez d'abord un port à chaque bout."
    );
    assert_eq!(no(&start, &["l1"]), "Un agrégat réunit au moins deux ports.");
    let taken = with_bundles(&[("Po1", "SW-Core", &["1/3", "1/6"], None)]);
    assert_eq!(
        no(&taken, &["l1", "l2"]),
        "Le port 1/3 de SW-Core est déjà dans l'agrégat Po1."
    );
    let far = with_bundles(&[("Po1", "SW-Etage1", &["1/2", "1/8"], None)]);
    assert_eq!(
        no(&far, &["l1", "l2"]),
        "Le port 1/2 de SW-Etage1 est déjà dans l'agrégat Po1."
    );
    let nameless = with_bundles(&[("", "SW-Core", &["1/3", "1/6"], None)]);
    assert_eq!(
        no(&nameless, &["l1", "l2"]),
        "Le port 1/3 de SW-Core est déjà dans un agrégat."
    );

    let mut devices = start.devices().to_vec();
    devices[0].interfaces[1].kind = PortKind::Radio;
    let radio = Document::new("Bureau", devices, start.links().to_vec()).unwrap();
    assert_eq!(
        no(&radio, &["l1", "l2"]),
        "Le port 1/4 est un port radio : pas d'agrégat."
    );

    let many: Vec<_> = (0..=MAX_MEMBERS)
        .map(|rank| port(&format!("p{rank}"), 0, None))
        .collect();
    let all: Vec<_> = many.iter().map(|port| port.id.clone()).collect();
    let big = document(vec![device("SW", many)], vec![], vec![]);
    assert_eq!(
        details::unite_ports(&big, &id("SW"), &all).unwrap_err(),
        "Un agrégat a 64 ports au plus."
    );
    assert!(details::unite_ports(&big, &id("SW"), &all[1..]).is_ok());
}

#[test]
fn un_nom_refuse_dit_lequel_et_pourquoi() {
    let start = with_bundles(&[("Po1", "SW-Etage1", &["1/8", "1/1"], None)]);
    let start = Document::new("Bureau", start.devices().to_vec(), start.links().to_vec())
        .unwrap()
        .with_aggregates(vec![Aggregate::new(
            id("x"),
            id("SW-Etage1"),
            "Po1",
            ids(&["SW-Etage1 1/8"]),
        )])
        .unwrap();
    let union = details::unite_cables(&start, &ids(&["l1", "l2"])).unwrap();
    assert_eq!(
        (&*union.ends[0].end.name, &*union.ends[1].end.name),
        ("Po1", "Po2")
    );
    let refusal = |a: &str, b: &str| union.refusal(&start, &[a.to_owned(), b.to_owned()]);
    assert_eq!(refusal("Po1", "Po2"), None);
    assert_eq!(
        refusal("Po1", "po1"),
        Some((1, "SW-Etage1 a déjà un agrégat po1.".to_owned()))
    );
    assert_eq!(
        refusal(" ", "Po2"),
        Some((0, "Un agrégat doit avoir un nom.".to_owned()))
    );
    assert_eq!(refusal(&"x".repeat(201), "Po2").unwrap().0, 0);
}

#[test]
fn des_ports_offrent_l_autre_bout_quand_il_peut_suivre() {
    let start = office();
    let own = |ports: &[&str]| {
        let ports: Vec<_> = ports.iter().map(|port| id(&format!("SW-Core {port}"))).collect();
        details::unite_ports(&start, &id("SW-Core"), &ports)
    };
    let both = own(&["1/3", "1/4"]).unwrap();
    assert_eq!(both.ends.len(), 2);
    assert_eq!(
        both.ends[1].offer(&start, "Po7"),
        "Aussi sur SW-Etage1 : 1/1 et 1/2"
    );
    // Sans câble, ou vers deux équipements : ce bout seulement.
    assert_eq!(own(&["1/3", "1/6"]).unwrap().ends.len(), 1);
    assert_eq!(own(&["1/3", "1/7"]).unwrap().ends.len(), 1);
    // Un port d'en face est déjà réuni ailleurs : ce bout seulement aussi.
    let taken = with_bundles(&[("Po1", "SW-Etage1", &["1/2", "1/8"], None)]);
    let ports = ids(&["SW-Core 1/3", "SW-Core 1/4"]);
    let alone = details::unite_ports(&taken, &id("SW-Core"), &ports);
    assert_eq!(alone.unwrap().ends.len(), 1);
    assert_eq!(
        own(&["1/3"]).unwrap_err(),
        "Un agrégat réunit au moins deux ports."
    );

    let mut session = Session::new(start.clone());
    let alone = own(&["1/3", "1/6"]).unwrap();
    let command = alone.command(&["Po1".to_owned()], Some(Lacp::Active));
    let report = session.play(&command).unwrap().unwrap();
    let Command::Bundle { ends, .. } = &command else {
        panic!()
    };
    let said = details::united(session.document(), &report, ends);
    assert_eq!(text(&said), "Agrégat Po1 créé, avec 2 ports.");
}

/// Un seul nom s'écrit pour les deux bouts : pris en face, c'est un autre qui vient, et la case le dit.
#[test]
fn le_nom_pris_en_face_est_remplace_et_dit() {
    let start = with_bundles(&[("Po1", "SW-Etage1", &["1/8"], None)]);
    let ports = ids(&["SW-Core 1/3", "SW-Core 1/4"]);
    let both = details::unite_ports(&start, &id("SW-Core"), &ports).unwrap();
    assert_eq!(both.ends[1].named(&start, "Po1"), "Po2");
    assert_eq!(both.ends[1].named(&start, " Po9 "), "Po9");
    assert_eq!(
        both.ends[1].offer(&start, "Po1"),
        "Aussi sur SW-Etage1 : 1/1 et 1/2, sous le nom Po2"
    );
}

#[test]
fn defaire_dit_ce_que_gardent_les_ports_et_s_annule() {
    let trunk = vlans(PortMode::Trunk, None, Some("10,99"));
    let start = with_bundles(&[
        ("Po1", "SW-Core", &["1/3", "1/4"], trunk.clone()),
        ("Po2", "SW-Etage1", &["1/1", "1/2"], None),
    ]);
    let mut session = Session::new(start.clone());
    let undo = |session: &mut Session, name: &str| {
        let before = session.document().clone();
        play(session, &Command::Unbundle { bundle: id(name) });
        details::unbundled(&before, &id(name), session.version()).unwrap()
    };
    let said = undo(&mut session, "SW-Core Po1");
    // Ses ports en avaient d'autres dessous : c'est dit.
    assert_eq!(
        text(&said),
        "Agrégat Po1 défait. Ses 2 ports prennent ses VLAN, à la place des leurs."
    );
    assert_eq!((said.undoes, said.removes), (Some(session.version()), true));
    assert_eq!(session.document().devices()[0].interfaces[0].vlans, trunk);
    let said = undo(&mut session, "SW-Etage1 Po2");
    assert_eq!(text(&said), "Agrégat Po2 défait. Ses ports gardent leurs VLAN.");
    assert!(session.undo().unwrap() && session.undo().unwrap());
    assert_eq!(session.document(), &start);

    // Faits ici, leurs VLAN sont sur l'agrégat : ils les gardent. Sans VLAN, il n'y a rien à en dire.
    for (has_vlans, wanted) in [
        (true, "Agrégat Po1 défait. Ses 2 ports gardent ses VLAN."),
        (false, "Agrégat Po1 défait."),
    ] {
        let mut devices = office().devices().to_vec();
        if !has_vlans {
            for port in devices.iter_mut().flat_map(|device| &mut device.interfaces) {
                port.vlans = None;
            }
        }
        let own = Document::new("Bureau", devices, office().links().to_vec()).unwrap();
        let mut session = Session::new(own);
        let union = details::unite_cables(session.document(), &ids(&["l1", "l2"])).unwrap();
        play(
            &mut session,
            &union.command(&["Po1".to_owned(), "Po1".to_owned()], Some(Lacp::Active)),
        );
        let made = session.document().aggregates()[0].id.clone();
        assert_eq!(text(&undo(&mut session, made.as_str())), wanted);
    }
}

#[test]
fn les_ports_d_un_agregat_se_changent_un_a_un() {
    let trunk = vlans(PortMode::Trunk, None, Some("10,99"));
    let start = with_bundles(&[("Po1", "SW-Core", &["1/3", "1/4"], trunk.clone())]);
    let bundle = id("SW-Core Po1");
    let all = details::members(&start, &bundle);
    let shown: Vec<_> = all
        .iter()
        .map(|one| (&*one.name, one.is_in, one.why.as_deref()))
        .collect();
    let few = Some("Un agrégat réunit au moins deux ports.");
    assert_eq!(
        shown,
        [
            ("1/3", true, few),
            ("1/4", true, few),
            ("1/5", false, None),
            ("1/6", false, None),
            ("1/7", false, None)
        ]
    );
    let enter = details::turn_member(&bundle, &all, &id("SW-Core 1/5"));
    let said = details::entry_notice(&start, &enter).unwrap();
    assert_eq!(
        text(&said),
        "Le port 1/5 prend les VLAN de l'agrégat, à la place de U 10."
    );
    let mut session = Session::new(start.clone());
    play(&mut session, &enter);
    assert_eq!(session.document().aggregates()[0].members.len(), 3);
    let all = details::members(session.document(), &bundle);
    assert!(all.iter().all(|one| one.why.is_none()));
    // Il sort avec ceux de l'agrégat, qu'il avait pris en entrant : rien de plus à dire.
    let leave = details::turn_member(&bundle, &all, &id("SW-Core 1/5"));
    assert_eq!(details::entry_notice(session.document(), &leave), None);
    play(&mut session, &leave);
    assert_eq!(session.document().devices()[0].interfaces[2].vlans, trunk);
    // Un port sans VLAN n'en perd pas.
    let quiet = details::turn_member(&bundle, &details::members(&start, &bundle), &id("SW-Core 1/6"));
    assert_eq!(details::entry_notice(&start, &quiet), None);
}

/// Le VLAN de voix d'un port s'efface aussi : l'avis le nomme, sauf si l'agrégat a le même.
#[test]
fn un_port_qui_perd_sa_voix_le_dit() {
    let voiced = |own: Option<PortVlans>, voice: u16| {
        own.map(|own| PortVlans {
            voice: VlanId::new(voice),
            ..own
        })
    };
    let trunk = vlans(PortMode::Trunk, None, Some("7"));
    let says = |own: Option<PortVlans>, bundle: Option<PortVlans>| {
        let start = with_bundles(&[("Po1", "SW-Core", &["1/3", "1/4"], bundle)]);
        let mut devices = start.devices().to_vec();
        devices[0].interfaces[2].vlans = own;
        let start = Document::new("Bureau", devices, start.links().to_vec())
            .unwrap()
            .with_aggregates(start.aggregates().to_vec())
            .unwrap();
        let bundle = id("SW-Core Po1");
        let all = details::members(&start, &bundle);
        let enter = details::turn_member(&bundle, &all, &id("SW-Core 1/5"));
        text(&details::entry_notice(&start, &enter).unwrap())
    };
    let start = "Le port 1/5 prend les VLAN de l'agrégat, à la place";
    let tagged = vlans(PortMode::Trunk, None, Some("10"));
    let access = |own| vlans(PortMode::Access, own, None);
    for (own, wanted) in [
        (voiced(tagged.clone(), 40), "de T 10 et de la voix 40."),
        (voiced(access(Some(10)), 40), "de U 10 et de la voix 40."),
        (voiced(access(None), 40), "de la voix 40."),
        (tagged.clone(), "de T 10."),
        (access(None), "des siens."),
    ] {
        assert_eq!(says(own, trunk.clone()), format!("{start} {wanted}"));
    }
    let same = says(voiced(tagged, 40), voiced(trunk, 40));
    assert_eq!(same, format!("{start} de T 10."));
}

/// Un agrégat venu d'un fichier, sans VLAN, sur des ports qui en ont : rien ne s'efface, et ce qui se remplace se dit.
#[test]
fn les_vlan_des_ports_ne_se_perdent_pas_en_silence() {
    let bundle = id("SW-Core Po1");
    let own = |session: &Session, rank: usize| session.document().devices()[0].interfaces[rank].vlans.clone();
    let start = with_bundles(&[("Po1", "SW-Core", &["1/3", "1/4"], None)]);
    let mut session = Session::new(start.clone());
    let all = details::members(&start, &bundle);
    let enter = details::turn_member(&bundle, &all, &id("SW-Core 1/5"));
    assert_eq!(
        text(&details::entry_notice(&start, &enter).unwrap()),
        "Le port 1/5 garde ses VLAN, sans effet dans l'agrégat."
    );
    play(&mut session, &enter);
    let before = session.document().clone();
    play(
        &mut session,
        &Command::Unbundle {
            bundle: bundle.clone(),
        },
    );
    for rank in 0..3 {
        assert_eq!(own(&session, rank), start.devices()[0].interfaces[rank].vlans);
    }
    let said = details::unbundled(&before, &bundle, session.version()).unwrap();
    assert_eq!(text(&said), "Agrégat Po1 défait. Ses ports gardent leurs VLAN.");

    // Il a des VLAN, et ses ports en avaient d'autres dessous : en sortant, ils prennent les siens.
    let trunk = vlans(PortMode::Trunk, None, Some("7"));
    let start = with_bundles(&[("Po1", "SW-Core", &["1/3", "1/4", "1/5"], trunk.clone())]);
    let mut session = Session::new(start.clone());
    let all = details::members(&start, &bundle);
    let leave = details::turn_member(&bundle, &all, &id("SW-Core 1/5"));
    assert_eq!(
        text(&details::entry_notice(&start, &leave).unwrap()),
        "Le port 1/5 prend les VLAN de l'agrégat, à la place de U 10."
    );
    play(&mut session, &leave);
    assert_eq!(own(&session, 2), trunk);
    let before = session.document().clone();
    play(
        &mut session,
        &Command::Unbundle {
            bundle: bundle.clone(),
        },
    );
    let said = details::unbundled(&before, &bundle, session.version()).unwrap();
    assert_eq!(
        text(&said),
        "Agrégat Po1 défait. Ses 2 ports prennent ses VLAN, à la place des leurs."
    );
}

/// Réunir puis défaire rend les mêmes ports, quand rien n'a été annoncé comme remplacé. Entrer puis sortir aussi, si le port avait des
/// VLAN et qu'aucune phrase ne l'a dit.
#[test]
fn reunir_puis_defaire_rend_les_memes_ports() {
    let some = [
        None,
        vlans(PortMode::Access, Some(10), None),
        vlans(PortMode::Trunk, None, Some("10,40,99")),
        vlans(PortMode::Trunk, Some(1), None),
    ];
    let mut dice = 0x9e37_79b9_u64;
    let mut roll = |sides: usize| {
        dice ^= dice << 13;
        dice ^= dice >> 7;
        dice ^= dice << 17;
        usize::try_from(dice % 1_000).unwrap() % sides
    };
    let (mut same, mut told, mut turned) = (0, 0, 0);
    for _ in 0..1_000 {
        let base = office();
        let mut devices = base.devices().to_vec();
        for port in devices.iter_mut().flat_map(|device| &mut device.interfaces) {
            port.vlans.clone_from(&some[roll(2) * (1 + roll(3))]);
        }
        let start = Document::new("Hasard", devices, base.links().to_vec()).unwrap();
        let links: &[&str] = [&["l1", "l2"][..], &["l1", "l3"], &["l1", "l2", "l3"]][roll(3)];
        let union = details::unite_cables(&start, &ids(links)).unwrap();
        let is_told = union.notes(true).iter().any(|note| note.starts_with("VLAN"));
        let mut session = Session::new(start.clone());
        play(
            &mut session,
            &union.command(&["Po1".to_owned(), "Po1".to_owned()], Some(Lacp::Active)),
        );
        let bundle = session.document().aggregates()[0].clone();
        // Un port de plus, puis le même de moins.
        let free = id("SW-Core 1/7");
        let all = details::members(session.document(), &bundle.id);
        let before = session.document().clone();
        let enter = details::turn_member(&bundle.id, &all, &free);
        let replaced =
            details::entry_notice(&before, &enter).is_some_and(|said| text(&said).contains("prend"));
        play(&mut session, &enter);
        let all = details::members(session.document(), &bundle.id);
        play(&mut session, &details::turn_member(&bundle.id, &all, &free));
        let at = |document: &Document| document.devices()[0].interfaces[4].vlans.clone();
        if at(&start).is_some() && !replaced {
            assert_eq!(session.document(), &before);
            turned += 1;
        }
        while let Some(one) = session.document().aggregates().first().map(|one| one.id.clone()) {
            play(&mut session, &Command::Unbundle { bundle: one });
        }
        if is_told {
            told += 1;
            continue;
        }
        for (now, was) in session.document().devices().iter().zip(start.devices()) {
            let others = |ports: &[kyf_model::Interface]| -> Vec<_> {
                ports.iter().filter(|port| port.id != free).cloned().collect()
            };
            assert_eq!(others(&now.interfaces), others(&was.interfaces));
        }
        same += 1;
    }
    assert!(same > 40 && told > 100 && turned > 30, "{same} {told} {turned}");
}

#[test]
fn le_nom_d_un_agregat_se_tape_comme_un_autre_champ() {
    let start = with_bundles(&[
        ("Po1", "SW-Core", &["1/3"], None),
        ("Po2", "SW-Core", &["1/4"], None),
    ]);
    let field = Field::BundleName(id("SW-Core Po1"));
    assert!(field.is_needed());
    let mut session = Session::new(start);
    play(&mut session, &field.command(&id("SW-Core"), "Po10").unwrap());
    assert_eq!(session.document().aggregates()[0].name, "Po10");
    let Err(Refused::Command(refused)) = session.play(&field.command(&id("SW-Core"), "PO2").unwrap()) else {
        panic!()
    };
    assert_eq!(
        details::refusal(&refused).unwrap(),
        "SW-Core a déjà un agrégat PO2."
    );
}

#[test]
fn reunir_modifie_le_schema() {
    assert!(Action::Bundle.edits());
}

#[test]
fn seuls_des_cables_choisis_se_comptent_ensemble() {
    let mut session = Session::new(office());
    assert!(session.only_cables().is_empty());
    session.select_only(ids(&["l4", "l1"]));
    assert_eq!(session.only_cables(), ids(&["l1", "l4"]));
    session.select_only(ids(&["l4", "SW-Core"]));
    assert!(session.only_cables().is_empty());
}

/// Réunis, ils disent par qui, des deux côtés ou d'un seul.
#[test]
fn des_cables_deja_reunis_le_disent() {
    let of = |own: &Document, links: &[&str]| {
        let all = details::already(own, &ids(links));
        all.into_iter().map(|one| one.text).collect::<Vec<_>>()
    };
    let both = with_bundles(&[
        ("Po1", "SW-Core", &["1/3", "1/4"], None),
        ("Po7", "SW-Etage1", &["1/1", "1/2"], None),
    ]);
    assert_eq!(of(&both, &["l1", "l2"]), ["Po1 de SW-Core", "Po7 de SW-Etage1"]);
    assert!(of(&both, &["l1", "l3"]).is_empty());
    assert!(of(&office(), &["l1", "l2"]).is_empty());
    let one = with_bundles(&[("Po1", "SW-Core", &["1/3", "1/4"], None)]);
    assert_eq!(of(&one, &["l2", "l1"]), ["Po1 de SW-Core"]);
}

/// Les VLAN déclarés se nomment ; « tous » n'en nomme aucun, et une liste qui ne compte pas non plus.
#[test]
fn un_cable_nomme_ses_vlan_declares() {
    use kyf_model::{Vlan, VlanId};
    let shown = |mode, untagged, tagged: &str| {
        let vlans = vlans(mode, untagged, Some(tagged));
        let devices = vec![
            device("a", vec![port("1", 0, vlans.clone())]),
            device("b", vec![port("1", 0, vlans)]),
        ];
        let known = [(99, "Gestion"), (10, "Bureaux"), (10, "Autre"), (20, "")];
        let known = known.iter().enumerate().map(|(rank, (number, name))| Vlan {
            details: None,
            id: id(&format!("v{rank}")),
            number: VlanId::new(*number).unwrap(),
            name: (*name).to_owned(),
            color: None,
        });
        let own = document(devices, vec![link("l", ("a", "1"), ("b", "1"))], vec![]);
        let own = own.with_vlans(known.collect()).unwrap();
        let cable = details::cable(&own, &id("l")).unwrap();
        let (names, more) = cable.vlans.unwrap().names(&own);
        assert_eq!(more, 0);
        names.into_iter().map(|one| one.text).collect::<Vec<_>>()
    };
    let trunk = PortMode::Trunk;
    assert_eq!(
        shown(trunk, Some(99), "10-20,42"),
        ["10 Bureaux", "20", "99 Gestion"]
    );
    assert_eq!(shown(trunk, Some(99), "1-4094"), ["99 Gestion"]);
    assert_eq!(shown(PortMode::Access, Some(10), "20,99"), ["10 Bureaux"]);
}

/// Deux réglages différents se distinguent ; un seul se dit comme sur la planche.
#[test]
fn les_bouts_differents_disent_en_quoi() {
    let of = |a: Option<PortVlans>, b: Option<PortVlans>| {
        let devices = vec![
            device("a", vec![port("1", 0, a)]),
            device("b", vec![port("1", 0, b)]),
        ];
        let own = document(devices, vec![link("l", ("a", "1"), ("b", "1"))], vec![]);
        let vlans = details::cable(&own, &id("l")).unwrap().vlans.unwrap();
        assert_eq!(vlans.differs(), !vlans.differences().is_empty());
        vlans.differences()
    };
    let trunk = |untagged, tagged| vlans(PortMode::Trunk, untagged, Some(tagged));
    assert_eq!(
        of(trunk(None, "10,30,99"), trunk(None, "10,99")),
        ["Différents : 10,30,99 et 10,99."]
    );
    assert_eq!(
        of(trunk(Some(1), "10"), trunk(None, "20")),
        [
            "VLAN non tagué, différents : 1 et aucun.",
            "VLAN tagués, différents : 10 et 20."
        ]
    );
    let hybrid = vlans(PortMode::Hybrid, None, Some("10"));
    assert_eq!(of(trunk(None, "10"), hybrid), ["Différents : trunk et hybride."]);
    assert!(of(trunk(None, "10"), trunk(None, "10")).is_empty());
}

/// « Statique » n'est dit que si quelqu'un l'a choisi : un agrégat dont rien n'est su est « Non précisé », à l'écran comme dans le fichier.
#[test]
fn un_agregat_dont_rien_n_est_su_n_est_pas_dit_statique() {
    let names = |all: &[(Option<Lacp>, &'static str)]| all.iter().map(|(_, name)| *name).collect::<Vec<_>>();
    assert_eq!(
        names(&details::NEGOTIATIONS),
        ["LACP actif", "LACP passif", "Statique", "Non précisé"]
    );
    assert_eq!(
        names(&details::NEW_NEGOTIATIONS),
        ["LACP", "Statique", "Non précisé"]
    );
    let name = |lacp| {
        let mut all = details::NEGOTIATIONS.into_iter();
        all.find(|(own, _)| *own == lacp).unwrap().1
    };
    assert_eq!(
        (name(None), name(Some(Lacp::Static))),
        ("Non précisé", "Statique")
    );
    let start = with_bundles(&[("Po1", "SW-Core", &["1/3", "1/4"], None)]);
    let save = |session: &Session| session.saving().bytes(None).unwrap();
    let mut session = Session::new(start);
    let bytes = save(&session);
    let set = |session: &mut Session, lacp| {
        let bundle = session.document().aggregates()[0].id.clone();
        play(session, &Command::SetLacp { bundle, lacp });
    };
    // Rouvert, il ne dit rien non plus, et se réécrit à l'octet près.
    let again = files::open(&bytes).unwrap().session;
    assert_eq!(again.document().aggregates()[0].lacp, None);
    assert!(save(&again) == bytes);
    set(&mut session, Some(Lacp::Static));
    let chosen = save(&session);
    assert!(chosen != bytes);
    let again = files::open(&chosen).unwrap().session;
    assert_eq!(again.document().aggregates()[0].lacp, Some(Lacp::Static));
    // Revenir à « Non précisé » rend le fichier d'avant.
    set(&mut session, None);
    assert!(save(&session) == bytes);
}

/// Une négociation d'une version plus récente demeure tant que l'on n'en choisit pas une autre, « Non précisé » compris, que le document
/// disait déjà.
#[test]
fn une_negociation_plus_recente_ne_se_remplace_que_par_un_choix() {
    const DETAILS: &[u8] = include_bytes!("../../../../testdata/format/format-1-details.kyftopo");
    let save = |session: &Session| session.saving().bytes(None).unwrap();
    let choose = |bundle: &str, lacp| Command::SetLacp {
        bundle: id(bundle),
        lacp,
    };
    let first = save(&files::open(DETAILS).unwrap().session);
    for lacp in [None, Some(Lacp::Active), Some(Lacp::Passive), Some(Lacp::Static)] {
        let mut session = files::open(DETAILS).unwrap().session;
        assert!(session.has_newer_negotiation(&id("p2")));
        assert!(!session.has_newer_negotiation(&id("p0")) && !session.has_newer_negotiation(&id("absent")));
        // Ce que l'on fait à côté n'y touche pas.
        play(&mut session, &choose("p0", None));
        assert!(session.has_newer_negotiation(&id("p2")));
        let version = session.version();
        play(&mut session, &choose("p2", lacp));
        assert!(!session.has_newer_negotiation(&id("p2")) && session.version() != version);
        let bytes = save(&session);
        let again = files::open(&bytes).unwrap().session;
        assert!(!again.has_newer_negotiation(&id("p2")));
        assert_eq!(again.document(), session.document());
        // La même encore ne fait pas un pas de plus.
        assert_eq!(session.play(&choose("p2", lacp)), Ok(None));
        assert!(session.undo().unwrap() && session.has_newer_negotiation(&id("p2")));
        assert!(session.undo().unwrap());
        assert!(save(&session) == first, "{lacp:?}");
        assert!(session.redo().unwrap() && session.redo().unwrap());
        assert!(save(&session) == bytes, "{lacp:?}");
    }
}

/// Réunir donne la même négociation aux deux bouts ; la changer ensuite ne vaut que pour celui que l'on règle.
#[test]
fn la_negociation_se_choisit_puis_se_regle_bout_par_bout() {
    for (lacp, name) in details::NEW_NEGOTIATIONS {
        let start = office();
        let mut session = Session::new(start.clone());
        let union = details::unite_cables(&start, &ids(&["l1", "l2"])).unwrap();
        play(
            &mut session,
            &union.command(&["Po1".to_owned(), "Po1".to_owned()], lacp),
        );
        let said = |session: &Session, device: &str| {
            let line = details::bundles(session.document(), &id(device)).remove(0);
            let mut all = details::NEGOTIATIONS.into_iter();
            (line.id, all.find(|(own, _)| *own == line.lacp).unwrap().1)
        };
        let wanted = if name == "LACP" { "LACP actif" } else { name };
        let (bundle, here) = said(&session, "SW-Core");
        assert_eq!([here, said(&session, "SW-Etage1").1], [wanted; 2]);
        let passive = Some(Lacp::Passive);
        play(
            &mut session,
            &Command::SetLacp {
                bundle,
                lacp: passive,
            },
        );
        assert_eq!(said(&session, "SW-Core").1, "LACP passif");
        assert_eq!(said(&session, "SW-Etage1").1, wanted);
        session.undo().unwrap();
        assert_eq!(said(&session, "SW-Core").1, wanted);
        session.undo().unwrap();
        assert_eq!(*session.document(), start);
    }
}
