//! Un fichier qui règle déjà le réseau, comme une version à venir : aucun geste de celle-ci n'y touche.

use crate::session::settle;
use kyf_app::files::{self, Access};
use kyf_app::session::Session;
use kyf_edit::{
    Command, DeviceSetting, Ids, LinkSetting, PortSetting, RelationSetting, VlanChange, VlanSetting,
};
use kyf_format::Kept;
use kyf_model::{DeviceSize, Lacp, Medium, ObjectId, Position, Speed, VlanId, VlanList};
use kyf_scene::Point;

const WITNESS: &[u8] = include_bytes!("../../../../testdata/format/format-1-reseau-a-venir.kyftopo");

/// Un tunnel, qui est une relation.
const TUNNEL: &[u8] = include_bytes!("../../../../testdata/format/format-1-tunnel-a-venir.kyftopo");

fn id(text: &str) -> ObjectId {
    ObjectId::new(text)
}

fn open() -> Session {
    files::open(WITNESS).unwrap().session
}

fn save(session: &Session) -> Vec<u8> {
    session.saving().bytes(None).unwrap()
}

/// Ce qu'un fichier a d'inconnu, avec l'objet qui le porte.
fn kept(bytes: &[u8]) -> Kept {
    kyf_format::read(bytes).unwrap().kept
}

/// Combien d'objets ont des réglages de réseau.
fn networks(bytes: &[u8]) -> usize {
    format!("{:?}", kept(bytes)).matches("\"network\"").count()
}

type Act = (&'static str, fn(&mut Session));

fn play(session: &mut Session, command: &Command) {
    assert!(session.play(command).unwrap().is_some(), "{command:?}");
}

/// Ce que l'on fait à la session, et qui ne retire aucun des objets réglés.
fn gestures() -> Vec<Act> {
    vec![
        ("renommer", |session| {
            let (device, name) = (id("d1"), "SW-CENTRE".to_owned());
            play(session, &Command::Rename { device, name });
        }),
        ("tirer", |session| {
            session.start_drag(vec![id("d1"), id("d2")]).unwrap();
            session.drag_to(Point::new(60.0, 40.0)).unwrap();
            assert!(session.end_drag().unwrap());
        }),
        ("déplacer", |session| {
            let (objects, by) = (vec![id("d2")], Position { x: 120.0, y: -80.0 });
            play(session, &Command::Move { objects, by });
        }),
        // Une route et un suivi citent ce serveur : ils restent, et citent dans le vide.
        ("supprimer un autre objet", |session| {
            session.select(Some(id("d3")));
            session.delete_selection().unwrap();
            assert!(session.document().device(&id("d3")).is_none());
        }),
        ("supprimer un câble", |session| {
            play(
                session,
                &Command::Delete {
                    objects: vec![id("l3")],
                },
            );
        }),
        ("taille", |session| {
            let (objects, setting) = (vec![id("d1")], DeviceSetting::Size(DeviceSize::Large));
            play(session, &Command::SetDevice { objects, setting });
        }),
        ("renommer un port", |session| {
            let (device, port) = (id("d1"), id("p3"));
            let name = "1/0/48".to_owned();
            play(session, &Command::RenamePort { device, port, name });
        }),
        ("couper un port", |session| {
            let (device, ports) = (id("d1"), vec![id("p1"), id("vl10")]);
            let setting = PortSetting::Disabled(true);
            play(
                session,
                &Command::SetPorts {
                    device,
                    ports,
                    setting,
                },
            );
        }),
        ("débit d'un port", |session| {
            let (device, ports) = (id("d1"), vec![id("p3")]);
            let setting = PortSetting::Speed(Speed::from_mbits(2_500));
            play(
                session,
                &Command::SetPorts {
                    device,
                    ports,
                    setting,
                },
            );
        }),
        // Retirer les VLAN d'un port efface tout son réglage de VLAN : le reste est à côté.
        ("ôter les VLAN", |session| {
            let (device, ports) = (id("d1"), vec![id("p3"), id("p3.20"), id("vl10")]);
            let setting = PortSetting::Vlans(VlanSetting::Unset);
            play(
                session,
                &Command::SetPorts {
                    device,
                    ports,
                    setting,
                },
            );
        }),
        ("adresse", |session| {
            let (device, port) = (id("d1"), Some(id("vl10")));
            let address = "203.0.113.2/24".to_owned();
            play(
                session,
                &Command::SetAddress {
                    device,
                    port,
                    address,
                },
            );
        }),
        ("ajouter un port", |session| {
            play(session, &Command::AddPort { device: id("d1") });
        }),
        ("support", |session| {
            let (objects, setting) = (vec![id("l1")], LinkSetting::Medium(Medium::Aoc));
            play(session, &Command::SetLink { objects, setting });
        }),
        ("VLAN d'un agrégat", |session| {
            let (objects, setting) = (vec![id("l1")], VlanSetting::Trunk(VlanList::parse("10,30")));
            play(session, &Command::SetLinkVlans { objects, setting });
        }),
        ("renommer un agrégat", |session| {
            let (bundle, name) = (id("g1"), "Po12".to_owned());
            play(session, &Command::RenameBundle { bundle, name });
        }),
        ("négociation", |session| {
            for (bundle, lacp) in [("g1", None), ("g2", Some(Lacp::Passive))] {
                let bundle = id(bundle);
                play(session, &Command::SetLacp { bundle, lacp });
            }
        }),
        ("ports d'un agrégat", |session| {
            let (bundle, ports) = (id("g1"), vec![id("p1"), id("p2"), id("p3")]);
            play(session, &Command::SetMembers { bundle, ports });
        }),
        ("débit d'un câble", |session| {
            let speed = Speed::from_mbits(25_000);
            let (objects, setting) = (vec![id("l1")], LinkSetting::Speed(speed));
            play(session, &Command::SetLink { objects, setting });
        }),
        ("renommer un VLAN", |session| {
            let number = VlanId::new(10).unwrap();
            let change = VlanChange::Name("Bureaux".to_owned());
            play(session, &Command::SetVlan { number, change });
        }),
        ("donner une plage à un VLAN", |session| {
            let number = VlanId::new(10).unwrap();
            let change = VlanChange::Subnets(vec!["10.0.10.0/24".to_owned()]);
            play(session, &Command::SetVlan { number, change });
        }),
        ("retirer un autre VLAN", |session| {
            let number = VlanId::new(20).unwrap();
            play(session, &Command::RemoveVlan { number });
        }),
        // La copie n'en reçoit rien : deux équipements auraient la même adresse virtuelle.
        ("dupliquer", |session| {
            play(
                session,
                &Command::Duplicate {
                    objects: vec![id("d1")],
                },
            );
            assert_eq!(session.document().aggregates().len(), 3);
        }),
    ]
}

#[test]
fn aucun_geste_ne_touche_au_reseau_a_venir() {
    let all = kept(WITNESS);
    assert_eq!(networks(WITNESS), 13);
    let first = save(&open());
    assert!(first == WITNESS);
    for (name, act) in gestures() {
        let mut session = open();
        assert_eq!(session.access(), &Access::Write);
        act(&mut session);
        let after = save(&session);
        assert!(after != first, "{name} n'a rien fait");
        assert_eq!(kept(&after), all, "{name}");
        // Rouvert, puis réenregistré.
        let again = files::open(&after).unwrap().session;
        assert_eq!(again.document(), session.document(), "{name}");
        assert!(save(&again) == after, "{name}");
        while session.undo().unwrap() {}
        assert!(save(&session) == first, "{name} annulé");
        while session.redo().unwrap() {}
        assert!(save(&session) == after, "{name} refait");
    }
}

/// À la suite, avec le plan calculé ou non, en fermant et en rouvrant entre deux gestes.
#[test]
fn tous_les_gestes_a_la_suite_n_y_touchent_pas_non_plus() {
    let all = kept(WITNESS);
    for reopens in [false, true] {
        let mut session = open();
        for (rank, (name, act)) in gestures().into_iter().enumerate() {
            // Le câble est parti avec le serveur.
            if name == "supprimer un câble" {
                continue;
            }
            act(&mut session);
            if rank % 2 == 0 {
                settle(&mut session);
            }
            let bytes = save(&session);
            assert_eq!(kept(&bytes), all, "{name}");
            if reopens {
                session = files::open(&bytes).unwrap().session;
            }
        }
        if !reopens {
            while session.undo().unwrap() {}
            assert!(save(&session) == WITNESS);
        }
    }
}

/// Les réglages partent avec leur objet, et avec lui seul. « Annuler » rend les deux.
#[test]
fn le_reseau_part_avec_son_objet_et_revient_avec_lui() {
    let removals: [(Command, usize); 6] = [
        // L'équipement, deux de ses ports, son agrégat et son câble.
        (
            Command::Delete {
                objects: vec![id("d2")],
            },
            5,
        ),
        (
            Command::Delete {
                objects: vec![id("l1")],
            },
            1,
        ),
        (
            Command::RemoveVlan {
                number: VlanId::new(10).unwrap(),
            },
            1,
        ),
        (Command::Unbundle { bundle: id("g1") }, 1),
        (
            Command::RemovePort {
                device: id("d1"),
                port: id("vl10"),
            },
            1,
        ),
        (
            Command::Delete {
                objects: vec![id("d1"), id("d2"), id("d3")],
            },
            // Le schéma et son VLAN gardent les leurs.
            11,
        ),
    ];
    for (command, gone) in removals {
        let mut session = open();
        play(&mut session, &command);
        assert_eq!(networks(&save(&session)), 13 - gone, "{command:?}");
        assert!(session.undo().unwrap());
        assert!(save(&session) == WITNESS, "{command:?}");
    }
}

/// Ses réglages de réseau demeurent avec lui, quoi que l'on fasse à côté, et partent avec lui.
#[test]
fn le_tunnel_a_venir_se_garde_aussi() {
    let session = files::open(TUNNEL).unwrap().session;
    assert_eq!(session.access(), &Access::Write);
    assert_eq!(networks(TUNNEL), 1);
    let opened = kyf_format::read(TUNNEL).unwrap();
    let mut document = opened.document.clone();
    for command in [
        Command::Rename {
            device: id("d1"),
            name: "RT-CENTRE".to_owned(),
        },
        Command::Move {
            objects: vec![id("d2")],
            by: Position { x: 120.0, y: -80.0 },
        },
        Command::SetLink {
            objects: vec![id("l1")],
            setting: LinkSetting::Medium(Medium::Aoc),
        },
        Command::Delete {
            objects: vec![id("l1")],
        },
    ] {
        let patch = kyf_edit::plan(&document, &command, &mut Ids::seeded(1))
            .unwrap()
            .patch;
        assert!(opened.kept.replaced_by(&patch).is_empty(), "{command:?}");
        document = document.apply(&patch).unwrap();
        let bytes = kyf_format::write(&document, &opened.kept, &opened.routes, None).unwrap();
        let again = kyf_format::read(&bytes).unwrap();
        assert_eq!(
            (&again.document, &again.kept),
            (&document, &opened.kept),
            "{command:?}"
        );
        assert_eq!(again.document.relations(), opened.document.relations());
    }
    let mut session = session;
    play(
        &mut session,
        &Command::SetRelation {
            relation: opened.document.relations()[0].id.clone(),
            setting: RelationSetting::Name("Secours".to_owned()),
        },
    );
    assert_eq!(networks(&save(&session)), 1);
    let objects = vec![id("d1")];
    play(&mut session, &Command::Delete { objects });
    assert_eq!(networks(&save(&session)), 0);
    assert!(session.undo().unwrap() && session.undo().unwrap());
    assert!(save(&session) == TUNNEL);
}
