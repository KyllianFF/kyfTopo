//! Poser et relier d'un seul pas (planche 2F, repères 1, 2, 5 et 6), sans fenêtre.

use crate::{add, at, connect, done, empty, id, plug, refused};
use kyf_edit::{Command, Counted, Ids, Junction, Refusal, junction, plan};
use kyf_model::{
    Aggregate, Device, Document, Interface, Link, MAX_ALL_INTERFACES, MAX_INTERFACES, MAX_OBJECTS, Medium,
    ObjectId, PortKind,
};

fn attach(kind: &str, from: &ObjectId) -> Command {
    Command::Attach {
        kind: kind.to_owned(),
        at: at(300.0, 0.0),
        from: from.clone(),
    }
}

/// Un équipement neuf de ce type, seul.
fn alone(kind: &str) -> (Document, ObjectId) {
    let (document, report) = done(&empty(), &add(kind, 0.0, 0.0), &mut Ids::seeded(1));
    let id = report.added[0].id.clone();
    (document, id)
}

/// Un équipement de ce type, avec ces ports et rien d'autre.
fn with_ports(ports: &[(&str, PortKind)]) -> (Document, ObjectId) {
    let ports = ports.iter().enumerate().map(|(rank, (name, kind))| Interface {
        kind: *kind,
        ..Interface::new(id(&format!("i{rank}")), *name)
    });
    let device = Device {
        interfaces: ports.collect(),
        ..Device::new(id("a"), "pare-feu", "FW-1", at(0.0, 0.0))
    };
    (Document::new("Essai", vec![device], vec![]).unwrap(), id("a"))
}

/// Les noms des deux ports du dernier câble, du départ au neuf.
fn wired(document: &Document) -> [String; 2] {
    let link = document.links().last().unwrap();
    [&link.a, &link.b].map(|end| {
        let ports = document.device(&end.device).unwrap().interfaces.iter();
        let mut own = ports.filter(|port| Some(&port.id) == end.interface.as_ref());
        own.next().unwrap().name.clone()
    })
}

/// Repères 1 et 2 : ce qui est annoncé est ce qui se fait, en un seul pas.
#[test]
fn les_ports_annonces_sont_ceux_qui_se_relient() {
    let mut all = Ids::seeded(8);
    for start in kyf_catalog::all().iter().filter(|kind| kind.port_count() > 0) {
        let (document, from) = alone(start.key);
        for kind in kyf_catalog::all() {
            let told = junction(&document, kind.key, &from);
            let command = attach(kind.key, &from);
            let Ok(told) = told else {
                assert_eq!(told, Err(Refusal::NoPlug), "{}", kind.key);
                assert_eq!(refused(&document, &command), Refusal::NoPlug);
                continue;
            };
            let (next, report) = done(&document, &command, &mut all);
            assert_eq!(wired(&next), told.ports, "{} {}", start.key, kind.key);
            let ports = |document: &Document| document.device(&from).unwrap().interfaces.len();
            assert_eq!(ports(&next) - ports(&document), usize::from(told.is_added));
            assert_eq!(next.devices().len(), 2);
            assert_eq!(next.links().len(), 1);
            assert_eq!(report.added.len(), 1);
            assert_eq!(report.added[0].id, next.devices()[1].id);
            let linked = report.linked.unwrap();
            assert_eq!(linked.id, next.links()[0].id);
            assert_eq!(linked.ports, told.ports.map(Some));
        }
    }
}

/// Repère 3 : un port pris ne se propose plus.
#[test]
fn le_suivant_prend_le_port_d_apres() {
    let mut all = Ids::seeded(3);
    let (mut document, from) = alone("switch");
    for rank in 1..=3 {
        let own = format!("1/{rank}");
        let told = junction(&document, "pc", &from).unwrap();
        let wanted = Junction {
            ports: [own, "Ethernet".to_owned()],
            is_added: false,
            is_shared: false,
            has_vlans: false,
        };
        assert_eq!(told, wanted);
        document = done(&document, &attach("pc", &from), &mut all).0;
    }
    let link = document.links().last().unwrap();
    assert_eq!(link.medium, Medium::Copper);
    assert_eq!(link.a.device, from);
}

/// Repère 5 : le port ajouté arrive et s'en va avec le reste.
#[test]
fn sans_port_libre_il_s_en_ajoute_un_du_bon_genre() {
    for (ports, kind, wanted) in [
        (vec![], "pc", PortKind::Copper),
        (vec![("con0", PortKind::Console)], "pc", PortKind::Copper),
        (vec![], "switch-coeur", PortKind::Fiber),
    ] {
        let (document, from) = with_ports(&ports);
        let told = junction(&document, kind, &from).unwrap();
        assert!(told.is_added);
        assert_eq!(told.ports[0], "if1");
        let command = attach(kind, &from);
        let step = plan(&document, &command, &mut Ids::seeded(2)).unwrap();
        let next = document.apply(&step.patch).unwrap();
        let added = next.device(&from).unwrap().interfaces.last().unwrap();
        assert_eq!((added.name.as_str(), added.kind), ("if1", wanted));
        assert_eq!(wired(&next)[0], "if1");
        // Un seul pas : son inverse rend tout, port compris.
        assert_eq!(next.apply(&step.patch.reversed()).unwrap(), document);
    }
}

/// Le premier port libre est en cuivre, mais le type n'a que de la fibre : le port de fibre passe devant.
#[test]
fn un_port_qui_convient_passe_avant_le_premier() {
    let ports = [("1/1", PortKind::Copper), ("1/2", PortKind::Fiber)];
    let (document, from) = with_ports(&ports);
    let told = junction(&document, "switch-coeur", &from).unwrap();
    assert_eq!(told.ports, ["1/2", "1/1"]);
    // Il n'y en a pas : un port libre vaut mieux qu'un port de plus, comme dans le menu des ports.
    let (document, from) = with_ports(&ports[..1]);
    let told = junction(&document, "switch-coeur", &from).unwrap();
    assert_eq!((told.ports[0].as_str(), told.is_added), ("1/1", false));
}

/// Le câble entrerait dans l'agrégat sans que rien ne le dise : un port libre à côté passe devant, sinon un port s'ajoute.
#[test]
fn aucun_cable_n_entre_dans_un_agregat() {
    let ports = ["1/6", "1/7", "1/8"].map(|name| (name, PortKind::Copper));
    let bundled = |count: usize| {
        let (document, from) = with_ports(&ports[..count]);
        let members = vec![id("i0"), id("i1")];
        let group = Aggregate::new(id("po9"), from.clone(), "Po9", members);
        (document.with_aggregates(vec![group]).unwrap(), from)
    };
    for (count, wanted, is_added) in [(3, "1/8", false), (2, "if1", true)] {
        let (document, from) = bundled(count);
        // « Connecter » les propose toujours : il les montre.
        let menu = kyf_edit::ports(&document, &from, None, None).unwrap();
        assert_eq!(menu.proposed, Some(id("i0")));
        for kind in ["pc", "switch-coeur"] {
            let told = junction(&document, kind, &from).unwrap();
            assert_eq!(
                (told.ports[0].as_str(), told.is_added),
                (wanted, is_added),
                "{kind}"
            );
            let (next, _) = done(&document, &attach(kind, &from), &mut Ids::seeded(4));
            assert_eq!(wired(&next), told.ports);
            assert_eq!(next.aggregates(), document.aggregates());
        }
    }
}

/// Repère 6 : ni les types sans port, ni ceux qui n'ont que du Wi-Fi.
#[test]
fn un_type_sans_prise_ne_se_relie_pas() {
    let (document, from) = alone("switch");
    let none = kyf_catalog::all()
        .iter()
        .filter(|kind| junction(&document, kind.key, &from) == Err(Refusal::NoPlug));
    let none: Vec<&str> = none.map(|kind| kind.key).collect();
    assert_eq!(
        none,
        [
            "cluster-virtualisation",
            "compose",
            "cluster-kubernetes",
            "mobile",
            "iot",
            "baie"
        ]
    );
}

/// Un refus est entier : rien ne se pose à moitié.
#[test]
fn aux_limites_tout_est_refuse() {
    let (document, from) = alone("switch");
    let nobody = attach("pc", &id("parti"));
    assert_eq!(refused(&document, &nobody), Refusal::UnknownObject(id("parti")));
    let unknown = attach("grille-pain", &from);
    assert_eq!(
        refused(&document, &unknown),
        Refusal::UnknownKind("grille-pain".to_owned())
    );

    let consoles: Vec<(&str, PortKind)> = vec![("c", PortKind::Console); MAX_INTERFACES];
    let (full, from) = with_ports(&consoles);
    let most = Refusal::TooMany {
        what: Counted::Interfaces,
        most: MAX_INTERFACES,
    };
    assert_eq!(junction(&full, "pc", &from), Err(most.clone()));
    assert_eq!(refused(&full, &attach("pc", &from)), most);

    // Il ne reste de place que pour le port du neuf, pas pour celui du départ.
    let port = |rank: usize| Interface {
        kind: PortKind::Console,
        ..Interface::new(id(&format!("i{rank}")), "c")
    };
    let mut left = MAX_ALL_INTERFACES - 1;
    let mut devices = Vec::new();
    while left > 0 {
        let count = left.min(MAX_INTERFACES - 1);
        left -= count;
        devices.push(Device {
            interfaces: (0..count).map(port).collect(),
            ..Device::new(id(&format!("n{}", devices.len())), "pare-feu", "FW", at(0.0, 0.0))
        });
    }
    let crowded = Document::new("Essai", devices, vec![]).unwrap();
    let most = Refusal::TooMany {
        what: Counted::Interfaces,
        most: MAX_ALL_INTERFACES,
    };
    assert_eq!(refused(&crowded, &attach("pc", &id("n0"))), most);
}

/// Un schéma plein de câbles garde l'équipement dehors avec le sien.
#[test]
fn un_cable_de_trop_ne_laisse_pas_l_equipement_seul() {
    let pair = ["a", "b"].map(|name| Device::new(id(name), "switch", name, at(0.0, 0.0)));
    let end = |name: &str| kyf_model::End {
        device: id(name),
        interface: None,
    };
    let links =
        (0..MAX_OBJECTS).map(|rank| Link::new(id(&format!("l{rank}")), end("a"), end("b"), Medium::Copper));
    let document = Document::new("Essai", pair.to_vec(), links.collect()).unwrap();
    let most = Refusal::TooMany {
        what: Counted::Links,
        most: MAX_OBJECTS,
    };
    assert_eq!(refused(&document, &attach("pc", &id("a"))), most);
    let mut ids = Ids::seeded(1);
    assert!(plan(&document, &attach("pc", &id("a")), &mut ids).is_err());
    assert_eq!(format!("{ids:?}"), format!("{:?}", Ids::seeded(1)));
}

/// Le même câble qu'à la main, par « Connecter » : même support, même débit.
#[test]
fn le_cable_est_celui_que_ferait_connecter() {
    let (document, from) = alone("switch");
    let (next, _) = done(&document, &attach("serveur", &from), &mut Ids::seeded(5));
    let name = next.devices()[1].name.clone();
    let ports = wired(&next);
    let bare = Document::new("Essai", next.devices().to_vec(), vec![]).unwrap();
    let by_hand = connect(
        plug(&bare, "SW 1", &ports[0]),
        plug(&bare, &name, &ports[1]),
        None,
    );
    let (by_hand, _) = done(&bare, &by_hand, &mut Ids::seeded(6));
    let same = Link {
        id: next.links()[0].id.clone(),
        ..by_hand.links()[0].clone()
    };
    assert_eq!(next.links()[0], same);
}
