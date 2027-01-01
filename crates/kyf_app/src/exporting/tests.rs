use super::*;
use crate::files::open;
use crate::samples::{Template, bundles, generated, siege, template};
use kyf_edit::Command;
use kyf_model::{
    Aggregate, Cited, Device, DeviceDetails, Document, End, Ignored, Interface, LabelSettings, Link,
    LinkDetails, Medium, Member, ObjectId, PortDetails, PortVlans, Position, Property, Status, View, Vlan,
    VlanDetails, VlanId, VlanLabels, noted,
};
use std::io::Read as _;
use std::sync::atomic::{AtomicU32, Ordering};

mod images;

const NOTHING: Hidden = Hidden {
    names: false,
    addresses: false,
};
const NAMES: Hidden = Hidden {
    names: true,
    addresses: false,
};
const ADDRESSES: Hidden = Hidden {
    names: false,
    addresses: true,
};
const BOTH: Hidden = Hidden {
    names: true,
    addresses: true,
};

/// Des noms inventés, dont l'un doit s'échapper dans du XML.
const OWN_NAMES: [&str; 3] = ["SW-Témoin", "R&D <Zèbre>", "PC_Quokka 7"];
/// Et des adresses, dans plusieurs écritures.
const OWN_ADDRESSES: [&str; 3] = ["10.77.12.1/24", "2001:db8:77::12", "10.77.13.254"];

fn id(text: &str) -> ObjectId {
    ObjectId::new(text)
}

/// Un schéma dont chaque texte, identifiants compris, répète un nom et une adresse.
fn telling() -> Document {
    let said = |rank: usize| format!("{} {}", OWN_NAMES[rank % 3], OWN_ADDRESSES[(rank + 1) % 3]);
    let devices = (0..3).map(|rank| {
        let place = Position {
            x: rank as f64 * 400.0,
            y: 0.0,
        };
        let mut device = Device::new(id(&format!("sw-témoin-{rank}")), "switch", OWN_NAMES[rank], place);
        device.address = Some(OWN_ADDRESSES[rank].to_owned());
        let ports = (0..2).map(|port| Interface {
            address: Some(OWN_ADDRESSES[(rank + port) % 3].to_owned()),
            vlans: Some(PortVlans {
                untagged: VlanId::new(12),
                ..PortVlans::default()
            }),
            ..Interface::new(id(&format!("port-10-77-12-1-{port}")), said(rank + port))
        });
        device.interfaces = ports.collect();
        if rank == 2 {
            // Un type inconnu, venu d'un fichier, est un texte comme un autre.
            device.kind = "type pc_quokka 7".into();
        }
        device
    });
    let end = |device: usize, port: usize| End {
        device: id(&format!("sw-témoin-{device}")),
        interface: Some(id(&format!("port-10-77-12-1-{port}"))),
    };
    let links = [(0, 1), (1, 2)].map(|(a, b)| {
        let own = id(&format!("câble pc_quokka 7 {a}"));
        Link::new(own, end(a, 1), end(b, 0), Medium::Copper)
    });
    let group = Aggregate::new(
        id("groupe 10.77.13.254"),
        id("sw-témoin-0"),
        said(1),
        vec![id("port-10-77-12-1-1")],
    );
    let vlan = Vlan {
        id: id("vlan r&d <zèbre>"),
        number: VlanId::new(12).unwrap(),
        name: said(2),
        color: None,
        details: None,
    };
    let labels = LabelSettings {
        ports: true,
        vlans: VlanLabels::Modes,
        addresses: true,
        bundle_speeds: true,
        compact: false,
    };
    Document::new(format!("Plan de {}", said(0)), devices.collect(), links.into())
        .unwrap()
        .with_aggregates(vec![group])
        .unwrap()
        .with_vlans(vec![vlan])
        .unwrap()
        .with_labels(labels)
}

fn subject(document: Document) -> Subject {
    Subject {
        saving: Session::new(document).saving(),
        name: "Réseau sw-témoin 10.77.12.1".to_owned(),
    }
}

fn wish(format: Format, hidden: Hidden) -> Wish {
    Wish {
        format,
        hidden,
        backdrop: Backdrop::Light,
        following: None,
    }
}

fn make(subject: &Subject, wish: Wish) -> Result<Made, Unmade> {
    super::make(subject, wish, Sight::default(), &|| false)
}

/// Les formats qui gardent le schéma entier, ou le dessinent avec sa légende et son titre.
fn drawings() -> impl Iterator<Item = Format> {
    Format::ALL.into_iter().filter(|format| !format.is_picture())
}

fn made(document: Document, format: Format, hidden: Hidden) -> Made {
    let made = make(&subject(document), wish(format, hidden));
    made.unwrap_or_else(|why| panic!("{why:?}"))
}

/// Tout ce qui se lit dans un fichier : ses octets, et le contenu déplié de chaque entrée d'une archive.
fn all_of(bytes: &[u8]) -> Vec<String> {
    let mut all = vec![String::from_utf8_lossy(bytes).into_owned()];
    let short = |at: usize| usize::from(u16::from_le_bytes([bytes[at], bytes[at + 1]]));
    let long = |at: usize| short(at) + (short(at + 2) << 16);
    // Par le répertoire de la fin : il dit la taille de chaque entrée.
    for at in 0..bytes.len().saturating_sub(46) {
        if !bytes[at..].starts_with(b"PK\x01\x02") {
            continue;
        }
        let (method, size, start) = (short(at + 10), long(at + 20), long(at + 42));
        let data = start + 30 + short(start + 26) + short(start + 28);
        let packed = &bytes[data..data + size];
        let mut text = Vec::new();
        match method {
            0 => text.extend_from_slice(packed),
            8 => {
                _ = flate2::read::DeflateDecoder::new(packed)
                    .read_to_end(&mut text)
                    .unwrap()
            }
            other => panic!("méthode {other}"),
        }
        all.push(String::from_utf8_lossy(&text).into_owned());
    }
    all
}

/// Ce texte, tel qu'un fichier peut l'écrire.
fn written_as(value: &str) -> Vec<String> {
    let escaped = value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    let twice = escaped.replace('&', "&amp;");
    let json = value.replace('&', "\\u0026").replace('<', "\\u003c");
    [value.to_owned(), escaped, twice, json]
        .map(|text| text.to_lowercase())
        .into()
}

fn holds(bytes: &[u8], value: &str) -> bool {
    let all: Vec<String> = all_of(bytes).iter().map(|text| text.to_lowercase()).collect();
    written_as(value)
        .iter()
        .any(|value| all.iter().any(|text| text.contains(value)))
}

/// Ce qui compte le plus : une valeur masquée n'est nulle part dans le fichier.
#[test]
fn une_valeur_masquee_n_est_nulle_part_dans_le_fichier() {
    let addresses = ["10.77.12", "10-77-12", "2001:db8:77", "10.77.13"];
    let names = ["Témoin", "Zèbre", "Quokka"];
    // Un PNG n'a que des pixels : voir le module des images.
    for format in Format::ALL.into_iter().filter(|format| *format != Format::Png) {
        for hidden in [NOTHING, NAMES, ADDRESSES, BOTH] {
            let made = made(telling(), format, hidden);
            let what = format!("{format:?}, {hidden:?}");
            for (values, is_hidden) in [(&names[..], hidden.names), (&addresses[..], hidden.addresses)] {
                for value in values {
                    // « 10-77-12 » n'est que dans des identifiants : un dessin n'en écrit aucun.
                    let is_id = value.contains('-') && format != Format::Kyftopo;
                    if is_hidden {
                        assert!(!holds(&made.bytes, value), "{what} : {value}");
                    } else if !is_id && !(hidden.names && value.contains('-')) {
                        assert!(holds(&made.bytes, value), "{what} : {value} devrait y être");
                    }
                }
            }
            let name = made.name.to_lowercase();
            assert_eq!(name.contains("témoin"), !hidden.names, "{what}");
            assert_eq!(name.contains("10.77"), !hidden.addresses, "{what}");
            assert!(made.left.is_empty(), "{what}");
            // L'aperçu est le schéma qui sort.
            let shown = &made.session.document().devices()[1];
            assert_eq!(shown.name == OWN_NAMES[1], !hidden.names, "{what}");
            let address = shown.address.as_deref();
            assert_eq!(address == Some(OWN_ADDRESSES[1]), !hidden.addresses, "{what}");
        }
    }
}

/// Un schéma dont chaque détail, identifiants compris, répète un nom ou une adresse.
fn told() -> Document {
    let whole = telling();
    let said = || {
        "SW-Témoin par 10.77.12.1, hôte srv-fennec, pile tapir-nord, 0277.AA00.1122\nvers 10.88.2.1"
            .to_owned()
    };
    let mut details = DeviceDetails {
        status: Status::Planned,
        tags: vec!["sw-témoin".to_owned()],
        members: vec![Member {
            name: "TAPIR-Nord".to_owned(),
            model: said(),
            serial: said(),
        }],
        properties: vec![Property {
            name: "SW-Témoin".to_owned(),
            value: said(),
        }],
        ..DeviceDetails::default()
    };
    for (_, _, text) in details.texts_mut() {
        *text = said();
    }
    details.hostname = "SRV-Fennec.zorille.lan".to_owned();
    (details.gateway, details.dns) = ("10.88.1.254".to_owned(), "10.88.1.53, 10.88.1.54".to_owned());
    let mut devices = whole.devices().to_vec();
    devices[0].details = noted(details);
    for (rank, port) in devices[0].interfaces.iter_mut().enumerate() {
        port.details = noted(PortDetails {
            description: said(),
            poe: "pour sw-témoin".to_owned(),
            macs: vec!["02:77:AA:00:11:22".to_owned()],
            more_addresses: vec!["2001:db8:88::1/64".to_owned()],
            parent: Some(id(["port-10-77-12-1-1", "port quokka absent"][rank])),
        });
    }
    let mut links = whole.links().to_vec();
    let mut cable = LinkDetails {
        length: Some(3.5),
        ..LinkDetails::default()
    };
    for (_, _, text) in cable.texts_mut() {
        *text = said();
    }
    links[0].details = noted(cable);
    let mut vlans = whole.vlans().to_vec();
    vlans[0].details = noted(VlanDetails {
        usage: "pour SW-Témoin".to_owned(),
        description: said(),
        subnets: vec!["10.88.2.0/24".to_owned()],
    });
    let cited = |object: &str, port: Option<&str>| Cited {
        object: id(object),
        port: port.map(id),
    };
    let ignored = Ignored {
        rule: "règle de SW-Témoin".to_owned(),
        objects: vec![
            cited("sw-témoin-0", Some("port-10-77-12-1-1")),
            cited("sw-témoin-1", Some("port quokka absent")),
            cited("câble pc_quokka 7 0", None),
            cited("groupe 10.77.13.254", None),
            cited("vlan r&d <zèbre>", None),
            cited("zèbre absent", None),
        ],
    };
    Document::new(whole.title(), devices, links)
        .and_then(|made| made.with_aggregates(whole.aggregates().to_vec()))
        .and_then(|made| made.with_vlans(vlans))
        .and_then(|made| made.with_description(said()))
        .and_then(|made| made.with_ignored(vec![ignored]))
        .unwrap()
        .with_view(View::Logical)
        .with_labels(whole.labels())
}

/// Aucun détail n'échappe au masque : ni un texte, ni une adresse, ni ce qu'un point ignoré cite.
#[test]
fn les_details_se_masquent_dans_le_fichier() {
    let names = ["témoin", "zèbre", "quokka", "fennec", "zorille", "tapir"];
    let addresses = ["10.77", "10-77", "10.88", "db8", "0277.aa00", "02:77:aa"];
    for hidden in [NOTHING, NAMES, ADDRESSES, BOTH] {
        let made = made(told(), Format::Kyftopo, hidden);
        for (values, is_hidden) in [(&names[..], hidden.names), (&addresses[..], hidden.addresses)] {
            for value in values {
                // Les identifiants, neufs dès que l'on masque, étaient seuls à dire « 10-77 ».
                let is_gone = is_hidden || hidden.any() && *value == "10-77";
                assert_eq!(!holds(&made.bytes, value), is_gone, "{hidden:?} : {value}");
            }
        }
        let opened = kyf_format::read(&made.bytes).unwrap().document;
        let own = opened.devices()[0].details.as_ref().unwrap();
        assert_eq!((own.status, opened.view()), (Status::Planned, View::Logical));
        assert_eq!(own.members[0].name == "Membre 1", hidden.names);
        // Les lignes demeurent.
        assert_eq!(own.notes.lines().count(), 2, "{}", own.notes);
        let ports = &opened.devices()[0].interfaces;
        let parent = |rank: usize| ports[rank].details.as_ref().unwrap().parent.clone().unwrap();
        assert_eq!(parent(0), ports[1].id);
        assert!(ports.iter().all(|port| port.id != parent(1)));
        let cited = &opened.ignored()[0].objects;
        let (devices, links) = (opened.devices(), opened.links());
        assert_eq!(
            (&cited[0].object, cited[0].port.as_ref()),
            (&devices[0].id, Some(&ports[1].id))
        );
        assert_eq!(
            (&cited[1].object, &cited[2].object),
            (&devices[1].id, &links[0].id)
        );
        assert_eq!(
            (&cited[3].object, &cited[4].object),
            (&opened.aggregates()[0].id, &opened.vlans()[0].id)
        );
        assert!(
            made.left.is_empty(),
            "{:?}",
            made.left
                .iter()
                .map(|one| (&one.text, &one.example))
                .collect::<Vec<_>>()
        );
    }
}

/// Un dessin ne porte pas les détails, et le dit ; le fichier de kyfTopo dit qu'ils se lisent encore.
#[test]
fn les_details_qui_manquent_ou_qui_restent_se_disent() {
    let whole = told();
    for format in drawings() {
        let made = made(whole.clone(), format, BOTH);
        let says = made.changes.iter().any(|line| line == texts::NO_DETAILS);
        let is_ours = format == Format::Kyftopo;
        assert_eq!(says, !is_ours, "{format:?}");
        assert_eq!(
            made.stays.contains("les numéros de série"),
            is_ours,
            "{}",
            made.stays
        );
        // Le plan montre toutes les adresses d'équipement, mais pas une passerelle ni un sous-réseau.
        let made = self::made(whole.clone(), format, NOTHING);
        assert_eq!(
            made.changes.iter().any(|line| line == texts::HIDDEN),
            is_ours,
            "{format:?}"
        );
        let bare = self::made(telling(), format, NOTHING);
        assert!(
            !bare
                .changes
                .iter()
                .any(|line| line == texts::NO_DETAILS || line == texts::HIDDEN)
        );
        assert!(!is_ours || made.addresses > bare.addresses);
    }
}

/// Un très grand schéma se masque sans faire attendre.
#[test]
fn deux_mille_equipements_se_masquent_vite() {
    let document = generated(2_000).unwrap();
    let start = std::time::Instant::now();
    let mut mask = Mask::new(&document, BOTH);
    mask.document(&document).unwrap();
    let passed = start.elapsed();
    // Large : le poste de contrôle est lent, et l'essai n'est pas optimisé.
    assert!(passed < std::time::Duration::from_secs(20), "{passed:?}");
    eprintln!("masquer 2 000 équipements : {passed:?}");
}

#[test]
fn un_fichier_masque_se_rouvre_avec_le_meme_plan() {
    let before = Session::new(telling());
    let subject = Subject {
        saving: before.saving(),
        name: "Plan".to_owned(),
    };
    let made = make(&subject, wish(Format::Kyftopo, BOTH)).unwrap_or_else(|why| panic!("{why:?}"));
    let after = open(&made.bytes).unwrap_or_else(|_| panic!("illisible")).session;
    let (old, new) = (before.document(), after.document());
    assert_eq!(new.devices()[1].name, "Équipement 2");
    assert_eq!(new.title(), "Plan de Équipement 1 Adresse 2");
    assert_eq!(old.links().len(), new.links().len());
    for (old, new) in old.links().iter().zip(new.links()) {
        assert_ne!(old.id, new.id);
        // Chaque câble tient toujours à ses ports.
        for end in [&new.a, &new.b] {
            let device = after.document().device(&end.device).unwrap();
            assert!(
                device
                    .interfaces
                    .iter()
                    .any(|port| Some(&port.id) == end.interface.as_ref())
            );
        }
    }
    let group = &new.aggregates()[0];
    assert!(new.device(&group.device).unwrap().interfaces[1].id == group.members[0]);
}

#[test]
fn sans_masque_le_fichier_est_celui_que_kyftopo_enregistre() {
    let session = Session::new(telling());
    let subject = Subject {
        saving: session.saving(),
        name: "Plan".to_owned(),
    };
    let made = make(&subject, wish(Format::Kyftopo, NOTHING)).unwrap_or_else(|why| panic!("{why:?}"));
    assert_eq!(*made.bytes, *session.saving().copied().unwrap());
    assert_eq!(made.changes[0], "rien ne se perd");
}

/// Le fichier de kyfTopo a toutes les pages ; tout le reste n'a que celle que l'on regarde, et le dit.
#[test]
fn un_dessin_n_a_que_la_page_que_l_on_regarde() {
    let pages = include_bytes!("../../../../testdata/format/format-1-pages.kyftopo");
    let mut session = open(pages).unwrap_or_else(|_| panic!("illisible")).session;
    for page in 0..session.document().page_count() {
        session.go_to_page(page);
        let name = kyf_edit::page_name(session.document(), page);
        for format in Format::ALL {
            for hidden in [NOTHING, NAMES] {
                let subject = Subject {
                    saving: session.saving(),
                    // Cet équipement n'est que sur la dernière page.
                    name: "Plan SALLE".to_owned(),
                };
                let made = make(&subject, wish(format, hidden)).unwrap_or_else(|why| panic!("{why:?}"));
                assert_eq!(
                    made.name.contains("SALLE"),
                    !hidden.any(),
                    "{format:?}, page {page}"
                );
                let says = made.changes.contains(&texts::one_page(&name));
                assert_eq!(says, format != Format::Kyftopo, "{format:?}");
                // L'aperçu montre cette page.
                let shown = made.session.sheet();
                assert_eq!(shown.devices().len(), session.sheet().devices().len());
                assert_eq!(shown.links().len(), session.sheet().links().len());
                if format == Format::Kyftopo {
                    let whole = open(&made.bytes).unwrap_or_else(|_| panic!("illisible")).session;
                    assert_eq!(whole.document().page_count(), session.document().page_count());
                    assert_eq!(
                        whole.document().devices().len(),
                        session.document().devices().len()
                    );
                }
            }
        }
    }
}

/// Un fichier qui se regarde seulement : ce qui manque à un dessin se dit toujours, et le fichier de kyfTopo a toutes ses pages.
#[test]
fn une_page_seule_se_dit_meme_dans_un_fichier_plus_recent() {
    let pages = include_bytes!("../../../../testdata/format/format-1-pages.kyftopo");
    let requires = kyf_format::Newer::Requires(vec!["calques".to_owned()]);
    for access in [
        Access::Write,
        Access::TooMuchUnknown,
        Access::Newer(requires),
        Access::Newer(kyf_format::Newer::Format(2)),
    ] {
        let mut opened = kyf_format::read(pages).unwrap();
        opened.access = access.clone();
        let session = crate::files::shown(pages, opened).session;
        for format in [Format::DrawIo, Format::Svg, Format::Kyftopo] {
            let subject = Subject {
                saving: session.saving(),
                name: "Plan".to_owned(),
            };
            let made = make(&subject, wish(format, NAMES)).unwrap_or_else(|why| panic!("{why:?}"));
            let said = made.changes.contains(&texts::one_page("Vue d'ensemble"));
            let is_whole = format == Format::Kyftopo;
            assert_eq!(said, !is_whole, "{access:?}, {format:?} : {:?}", made.changes);
            if is_whole {
                assert_eq!(kyf_format::read(&made.bytes).unwrap().document.page_count(), 3);
            }
        }
    }
}

/// Aucun écran ne montre encore les notes ni les relations : un dessin qui ne les a pas le dit, le fichier de kyfTopo les a.
#[test]
fn ce_qui_ne_se_dessine_pas_encore_se_dit() {
    let zones = include_bytes!("../../../../testdata/format/format-1-zones.kyftopo");
    let session = open(zones).unwrap_or_else(|_| panic!("illisible")).session;
    let missing = "les notes et les relations entre équipements n'y sont pas";
    for format in Format::ALL {
        let subject = Subject {
            saving: session.saving(),
            name: "Plan".to_owned(),
        };
        let made = make(&subject, wish(format, BOTH)).unwrap_or_else(|why| panic!("{why:?}"));
        let says = |text: &str| made.changes.iter().any(|line| line.contains(text));
        let is_own = format == Format::Kyftopo;
        assert_eq!(says(missing), !is_own, "{format:?} : {:?}", made.changes);
        assert_eq!(says("les images n'y sont pas"), is_own, "{:?}", made.changes);
        assert_eq!(says("seule la page"), !is_own, "{:?}", made.changes);
        if is_own {
            let again = kyf_format::read(&made.bytes).unwrap();
            let counts = |document: &Document| {
                let (areas, notes) = (document.areas().len(), document.notes().len());
                [areas, notes, document.relations().len()]
            };
            assert_eq!(counts(&again.document), counts(session.document()));
            assert!(!again.kept.has_unknown());
        }
    }
}

/// Le nom d'une zone est un texte libre de plus : il se masque partout, et ce qui y reste se dit.
#[test]
fn le_titre_d_une_zone_se_masque_dans_chaque_format() {
    use kyf_model::{Area, Extent};
    let size = Extent {
        width: 400.0,
        height: 300.0,
    };
    let mut area = Area::new(id("z"), Position::default(), size);
    area.name = "Local de SW-Quokka, 10.77.12.3".to_owned();
    let mut device = Device::new(id("a"), "switch", "SW-Quokka", Position::default());
    device.address = Some("10.77.12.3".to_owned());
    let own = Document::new("Plan", vec![device], Vec::new()).unwrap();
    let own = own.with_areas(vec![area]).unwrap();
    for format in Format::ALL {
        for hidden in [NOTHING, BOTH] {
            let made = made(own.clone(), format, hidden);
            assert!(
                made.stays.contains("de zones"),
                "{format:?} {hidden:?} : {:?}",
                made.stays
            );
            assert!(
                !made.changes.iter().any(|line| line.contains("zones")),
                "{:?}",
                made.changes
            );
            assert_eq!(made.addresses, 2, "{format:?} {hidden:?}");
            let drawn = made.session.document().areas()[0].name.clone();
            assert_eq!(drawn.contains("Quokka"), hidden == NOTHING, "{drawn}");
            assert_eq!(drawn.contains("10.77"), hidden == NOTHING, "{drawn}");
            if matches!(format, Format::Svg | Format::DrawIo) {
                let text = String::from_utf8_lossy(&made.bytes);
                assert!(text.contains("Local de"), "{format:?}");
                assert_eq!(text.contains("Quokka"), hidden == NOTHING, "{format:?}");
            }
        }
    }
}

/// Un nom ou une adresse de la deuxième page, répété sur la première : il ne sort d'aucun export, et rien ne reste à dire.
#[test]
fn une_valeur_d_une_page_que_l_on_ne_voit_pas_se_masque() {
    let page = |name: &str| kyf_model::Page {
        id: id(name),
        name: name.to_owned(),
    };
    let mut first = Device::new(id("a"), "switch", "SW-Quokka", Position::default());
    first.interfaces = vec![Interface::new(id("i"), "vers FW-Lyrane")];
    let mut cable = Link::new(id("l"), id("a"), id("c"), Medium::Copper);
    cable.a.interface = Some(id("i"));
    let other = Device::new(id("c"), "switch", "SW-Voisin", Position { x: 400.0, y: 0.0 });
    let mut hidden = Device::new(id("b"), "pare-feu", "FW-Lyrane", Position::default());
    hidden.page = Some(id("p2"));
    let pages = vec![page("p1"), page("p2")];
    let document = Document::paged(
        "Autour de FW-Lyrane",
        pages,
        vec![first, other, hidden],
        vec![cable],
    );
    let routes = kyf_format::Routes::new();
    let bytes = kyf_format::write(&document.unwrap(), &Kept::default(), &routes, None).unwrap();
    let session = open(&bytes).unwrap_or_else(|_| panic!("illisible")).session;
    assert_eq!(session.sheet().devices().len(), 2);
    for format in Format::ALL {
        let subject = Subject {
            saving: session.saving(),
            name: "Plan de FW-Lyrane".to_owned(),
        };
        let made = make(&subject, wish(format, BOTH)).unwrap_or_else(|why| panic!("{why:?}"));
        let text = format!("{:?} {}", made.session.document(), made.name).to_lowercase();
        assert!(!text.contains("lyrane"), "{format:?} : {text}");
        assert!(made.left.is_empty(), "{format:?} : {:?}", made.left.len());
    }
}

/// Quatre équipements inventés sur deux pages : depuis la première, deux câbles en partent vers un équipement, et un vers un autre.
fn leaving() -> Session {
    let device = |name: &str, x: f64, page: Option<&str>| Device {
        page: page.map(id),
        ..Device::new(id(name), "switch", name, Position { x, y: 0.0 })
    };
    let devices = vec![
        device("SW-Quokka", 0.0, None),
        device("SW-Voisin", 600.0, None),
        device("FW-Lyrane", 0.0, Some("p2")),
        device("SW 10.77.12.9", 400.0, Some("p2")),
    ];
    let link = |name: &str, a: &str, b: &str| Link::new(id(name), id(a), id(b), Medium::Copper);
    let links = vec![
        link("l1", "SW-Quokka", "FW-Lyrane"),
        link("l2", "SW-Quokka", "FW-Lyrane"),
        link("l3", "SW-Voisin", "SW 10.77.12.9"),
    ];
    let page = |own: &str, name: &str| kyf_model::Page {
        id: id(own),
        name: name.to_owned(),
    };
    let pages = vec![page("p1", "Accueil"), page("p2", "Baie de FW-Lyrane")];
    Session::new(Document::paged("", pages, devices, links).unwrap())
}

/// Les renvois restent dans une image, sans rien dire de ce qui est masqué. Un dessin n'en a pas, et le dit.
#[test]
fn les_renvois_se_masquent_sans_disparaitre() {
    let session = leaving();
    let missing = "2 renvois vers d'autres pages n'y sont pas".to_owned();
    for format in Format::ALL {
        for hidden in [NOTHING, NAMES, ADDRESSES, BOTH] {
            let subject = Subject {
                saving: session.saving(),
                name: "Plan".to_owned(),
            };
            let made = make(&subject, wish(format, hidden)).unwrap_or_else(|why| panic!("{why:?}"));
            let case = format!("{format:?} {hidden:?}");
            let is_drawing = matches!(format, Format::DrawIo | Format::Visio);
            assert_eq!(
                made.changes.contains(&missing),
                is_drawing,
                "{case} : {:?}",
                made.changes
            );
            assert!(made.left.is_empty(), "{case}");
            if !format.is_picture() {
                continue;
            }
            assert_eq!(made.names, 4, "{case} : deux sur la page, deux dans ses renvois");
            assert_eq!(made.addresses, 1, "{case}");
            assert!(made.stays.contains("de pages"), "{case} : {:?}", made.stays);
            let own = made.session.sheet().beyond().map(|beyond| beyond.leads.len());
            assert_eq!(own, Some(2), "{case} : l'aperçu les a aussi");
            if format != Format::Svg {
                continue;
            }
            let text = String::from_utf8_lossy(&made.bytes).into_owned();
            assert_eq!(text.matches(">vers<").count(), 2, "{case} : {text}");
            assert_eq!(text.contains("Lyrane"), !hidden.names, "{case}");
            assert_eq!(text.contains("10.77.12.9"), !hidden.any(), "{case}");
            assert_eq!(text.contains("Équipement 3"), hidden.names, "{case}");
        }
    }
    // Une seule page, ou rien ne la quitte : rien à dire.
    let alone = made(telling(), Format::DrawIo, NOTHING);
    assert!(!alone.changes.iter().any(|one| one.contains("renvoi")));
}

#[test]
fn exporter_ne_change_ni_le_schema_ni_son_histoire() {
    let mut session = Session::new(telling());
    let objects = vec![session.document().devices()[0].id.clone()];
    let by = Position { x: 20.0, y: 0.0 };
    session.play(&Command::Move { objects, by }).unwrap().unwrap();
    let (document, version) = (session.document().clone(), session.version());
    let before = session.saving().copied().unwrap();
    for format in Format::ALL {
        let subject = Subject {
            saving: session.saving(),
            name: "Plan".to_owned(),
        };
        assert!(make(&subject, wish(format, BOTH)).is_ok());
    }
    assert_eq!(*session.document(), document);
    assert_eq!(session.version(), version);
    assert!(session.can_undo() && !session.can_redo());
    assert_eq!(session.saving().copied().unwrap(), before);
}

/// Ce que la fenêtre annonce est ce que le fichier contient.
#[test]
fn les_comptes_disent_ce_que_le_fichier_montre() {
    let kyftopo = made(telling(), Format::Kyftopo, NOTHING);
    // Trois équipements, six ports, et une dans le titre, six noms de port, un agrégat et un VLAN.
    assert_eq!((kyftopo.addresses, kyftopo.names), (9 + 9, 3));
    // Dans un dessin : trois équipements, le titre, les quatre ports branchés, l'agrégat et le VLAN de la légende.
    let visio = made(telling(), Format::Visio, BOTH);
    assert_eq!((visio.addresses, visio.names), (10, 3));
    // Une adresse qui n'est que dans le nom d'un VLAN compte aussi, et seulement si le dessin l'écrit.
    let vlan = Vlan {
        id: id("v"),
        number: VlanId::new(10).unwrap(),
        name: "LAN 10.77.12.0/24".to_owned(),
        color: None,
        details: None,
    };
    let device = Device::new(id("a"), "switch", "SW", Position::default());
    let own = Document::new("Plan", vec![device], Vec::new())
        .unwrap()
        .with_vlans(vec![vlan])
        .unwrap();
    for (vlans, count) in [(VlanLabels::All, 1), (VlanLabels::Hidden, 0)] {
        let labels = LabelSettings {
            vlans,
            compact: false,
            ..LabelSettings::default()
        };
        let own = own.clone().with_labels(labels);
        for format in [Format::DrawIo, Format::Visio] {
            for hidden in [NOTHING, ADDRESSES] {
                let made = made(own.clone(), format, hidden);
                assert_eq!(made.addresses, count, "{format:?}");
                assert_eq!(holds(&made.bytes, "10.77.12"), count == 1 && !hidden.addresses);
            }
        }
    }
    let bare = Document::new("Vide", Vec::new(), Vec::new()).unwrap();
    for format in drawings() {
        let bare = made(bare.clone(), format, NOTHING);
        assert_eq!((bare.addresses, bare.names), (0, 0));
    }
    let changes = visio.changes.join("\n");
    for wanted in [
        "les réglages de port et de VLAN deviennent du texte",
        "1 agrégat devient un dessin et du texte",
        "une légende des VLAN s'ajoute sous le plan",
        "adresses de ports n'y sont pas",
    ] {
        assert!(changes.contains(wanted), "{wanted} : {changes}");
    }
}

/// Cacher n'est pas masquer : au niveau « Noms », un dessin n'a ni adresse ni VLAN, et le fichier de kyfTopo a tout.
#[test]
fn ce_que_le_plan_cache_reste_dans_le_fichier_et_se_dit() {
    use crate::display::Level;
    let says = |made: &Made| made.changes.iter().any(|line| line == texts::HIDDEN);
    let mut device = Device::new(id("a"), "switch", "SW", Position::default());
    device.address = Some("10.77.12.3".to_owned());
    let own = Document::new("Plan", vec![device], Vec::new()).unwrap();
    for level in Level::ALL {
        let own = own.clone().with_labels(level.over(LabelSettings::default()));
        for format in Format::ALL {
            for hidden in [NOTHING, ADDRESSES] {
                let made = made(own.clone(), format, hidden);
                let is_ours = format == Format::Kyftopo;
                if format == Format::Png {
                    // Ses lettres sont des points : on ne peut pas les chercher dans le fichier.
                    assert!(!says(&made), "{level:?}");
                    continue;
                }
                let holds = holds(&made.bytes, "10.77.12.3");
                let is_shown = level != Level::Names;
                assert_eq!(
                    holds,
                    !hidden.addresses && (is_ours || is_shown),
                    "{format:?} {level:?}"
                );
                assert_eq!(says(&made), holds && !is_shown, "{format:?} {level:?}");
            }
        }
    }
    // Une adresse qui sert de nom se voit sur le plan : rien n'est caché.
    let named = Device::new(id("b"), "switch", "10.77.12.4", Position::default());
    let named = Document::new("Plan", vec![named], Vec::new()).unwrap();
    let named = named.with_labels(Level::Names.over(LabelSettings::default()));
    for format in Format::ALL {
        let made = made(named.clone(), format, NOTHING);
        assert!(made.addresses > 0 && !says(&made), "{format:?}");
    }
    // Sans adresse, il n'y a rien à dire.
    let bare = Document::new("Vide", Vec::new(), Vec::new()).unwrap();
    let bare = bare.with_labels(Level::Names.over(LabelSettings::default()));
    assert!(!says(&made(bare, Format::Kyftopo, NOTHING)));
}

/// Ce qui n'est pas remplacé se dit, dans le texte comme dans le nom proposé, et seulement s'il s'écrit.
#[test]
fn ce_qui_reste_se_dit() {
    let device = |rank: usize, name: &str| {
        let mut device = Device::new(id(&format!("d{rank}")), "switch", name, Position::default());
        device.interfaces = vec![Interface::new(id("p"), "vers SW-Core2")];
        device
    };
    let document = Document::new("Plan", vec![device(0, "SW-Core"), device(1, "SW")], Vec::new()).unwrap();
    for format in Format::ALL {
        let count = usize::from(format == Format::Kyftopo);
        let plain = Subject {
            saving: Session::new(document.clone()).saving(),
            name: "Plan".to_owned(),
        };
        let made = make(&plain, wish(format, NAMES)).unwrap_or_else(|why| panic!("{why:?}"));
        // Le port n'a pas de câble : un dessin ne l'écrit pas.
        assert_eq!(made.left.len(), count, "{format:?}");
        let subject = Subject {
            saving: Session::new(document.clone()).saving(),
            name: "SW et le reste de 10.77.12".to_owned(),
        };
        let made = make(&subject, wish(format, BOTH)).unwrap_or_else(|why| panic!("{why:?}"));
        assert_eq!(made.name, subject.name);
        let left: Vec<_> = made
            .left
            .iter()
            .map(|left| (&*left.text, left.is_address))
            .collect();
        assert!(
            left.contains(&("SW", false)) && left.contains(&("10.77.12", true)),
            "{left:?}"
        );
    }
}

/// Sous les cases, ce que l'on ne masque pas : seulement ce que ce format écrit, et que ce schéma contient.
#[test]
fn ce_qui_reste_lisible_se_dit() {
    let of = |document: &Document, format, hidden| made(document.clone(), format, hidden).stays;
    let whole = telling();
    let title = "le titre «\u{a0}Plan de Équipement 1 Adresse 2\u{a0}»";
    assert_eq!(
        of(&whole, Format::Kyftopo, BOTH),
        format!(
            "Restent lisibles\u{a0}: {title}, le nom du fichier, les noms de ports, d'agrégats, de VLAN et de types inconnus, les numéros de VLAN."
        )
    );
    for format in [Format::DrawIo, Format::Visio] {
        assert_eq!(
            of(&whole, format, BOTH),
            format!(
                "Restent lisibles\u{a0}: {title}, le nom du fichier, les noms de ports, d'agrégats et de VLAN, les numéros de VLAN."
            )
        );
        // Un VLAN sans nom n'est pas dans la légende : les câbles disent encore son numéro.
        let unnamed = whole.clone().with_vlans(Vec::new()).unwrap();
        let said = of(&unnamed, format, BOTH);
        assert!(
            said.ends_with("les noms de ports et d'agrégats, les numéros de VLAN."),
            "{said}"
        );
    }
    // Une seule case : l'autre valeur reste.
    let one = of(&whole, Format::DrawIo, ADDRESSES);
    assert!(
        one.contains("les noms d'équipements, de ports, d'agrégats et de VLAN"),
        "{one}"
    );
    let one = of(&whole, Format::DrawIo, NAMES);
    assert!(
        one.ends_with(", les noms de ports, d'agrégats et de VLAN, les numéros de VLAN, les adresses IP."),
        "{one}"
    );
    // Un dessin ne dit ni les ports ni les VLAN que le plan cache ; un fichier de kyfTopo les garde.
    let quiet = whole.clone().with_labels(LabelSettings {
        ports: false,
        vlans: VlanLabels::Hidden,
        addresses: false,
        bundle_speeds: false,
        compact: false,
    });
    let said = of(&quiet, Format::DrawIo, BOTH);
    assert!(
        !said.contains("port") && !said.contains("VLAN") && !said.contains("IP"),
        "{said}"
    );
    assert!(of(&quiet, Format::Kyftopo, NAMES).contains("de ports"));
    // Un fichier de kyfTopo garde les numéros des ports, même sans VLAN nommé et même si le plan les cache.
    let unnamed = quiet.clone().with_vlans(Vec::new()).unwrap();
    let said = of(&unnamed, Format::Kyftopo, BOTH);
    assert!(said.contains("les numéros de VLAN"), "{said}");
    // Un agrégat peut être seul à en avoir ; sans aucun, rien à dire.
    let alone = |vlans: Option<PortVlans>, named: &[Vlan]| {
        let mut devices = unnamed.devices().to_vec();
        for port in devices.iter_mut().flat_map(|device| &mut device.interfaces) {
            port.vlans = Some(PortVlans::default());
        }
        let mut groups = unnamed.aggregates().to_vec();
        groups[0].vlans = vlans;
        let made = Document::new("Plan", devices, Vec::new()).unwrap();
        let made = made.with_aggregates(groups).unwrap().with_vlans(named.to_vec());
        of(&made.unwrap(), Format::Kyftopo, BOTH)
    };
    let tagged = PortVlans {
        tagged: kyf_model::VlanList::parse("10,20"),
        ..PortVlans::default()
    };
    assert!(alone(Some(tagged), &[]).contains("les numéros de VLAN"));
    assert!(alone(None, whole.vlans()).contains("les numéros de VLAN"));
    assert!(!alone(None, &[]).contains("numéros"));
    // Le strict nécessaire, puis un long titre.
    let device = Device::new(id("a"), "switch", "SW-1", Position::default());
    let bare = |title: &str| Document::new(title, vec![device.clone()], Vec::new()).unwrap();
    assert_eq!(
        of(&bare(" "), Format::Visio, BOTH),
        "Reste lisible\u{a0}: le nom du fichier."
    );
    assert_eq!(
        of(&bare("Siège"), Format::Visio, BOTH),
        "Restent lisibles\u{a0}: le titre «\u{a0}Siège\u{a0}» et le nom du fichier."
    );
    let long = of(&bare(&"très ".repeat(30)), Format::Visio, BOTH);
    assert!(long.contains("très…\u{a0}» et le nom du fichier."), "{long}");
}

/// L'adresse qui reste vient avant tous les noms, puis le nom le plus rare : c'est le plus fréquent qui se compte sans se lire.
#[test]
fn l_adresse_qui_reste_vient_en_premier() {
    let names = ["B1", "C2", "D3", "E4"];
    let devices = names.iter().enumerate().map(|(rank, name)| {
        let mut device = Device::new(id(&format!("d{rank}")), "switch", *name, Position::default());
        device.address = Some("10.0.99.1".to_owned());
        // « E4 » reste dans un texte, « B1 » dans quatre.
        let ports = names[..names.len() - rank].iter().enumerate();
        let ports = ports.map(|(at, name)| Interface::new(id(&format!("p{at}")), format!("vers {name}")));
        device.interfaces = ports.collect();
        device
    });
    let mut devices: Vec<Device> = devices.collect();
    devices[0].interfaces[0].name = "vers B1, reste de 10.0.99".to_owned();
    let document = Document::new("Plan", devices, Vec::new()).unwrap();
    let made = made(document, Format::Kyftopo, BOTH);
    let left: Vec<_> = made.left.iter().map(|one| (&*one.text, one.count)).collect();
    assert_eq!(left, [("10.0.99", 1), ("E4", 1), ("D3", 2), ("C2", 3), ("B1", 4)]);
}

/// Un nom collé se dit aussi quand il n'est que dans le nom de l'onglet, donc du fichier.
#[test]
fn un_nom_colle_se_dit_dans_le_nom_du_fichier() {
    for (name, said) in [
        ("SrvLyrane", "Lyrane"),
        ("srvlyrane01", "Lyrane"),
        ("SwitchLyrane", "Lyrane"),
        ("LyranePaie", "Lyrane"),
        ("SW-LyraneParis", "Lyrane"),
        ("SrvPaie", "Paie"),
    ] {
        let device = Device::new(id("a"), "switch", name, Position::default());
        let document = Document::new("Plan", vec![device], Vec::new()).unwrap();
        for format in Format::ALL {
            let subject = Subject {
                saving: Session::new(document.clone()).saving(),
                name: format!("Atelier {said}"),
            };
            let made = make(&subject, wish(format, NAMES)).unwrap_or_else(|why| panic!("{why:?}"));
            let left: Vec<&str> = made.left.iter().map(|left| &*left.text).collect();
            assert_eq!(left, [said], "{name}");
        }
    }
}

/// Aucun exemple ne fait échouer l'export, quel que soit le format.
#[test]
fn chaque_exemple_s_exporte() {
    let templates = Template::ALL.map(|one| template(one).unwrap());
    let others = [siege().unwrap(), bundles().unwrap(), generated(120).unwrap()];
    for document in templates.into_iter().chain(others) {
        for format in Format::ALL {
            let made = made(document.clone(), format, BOTH);
            assert_eq!(made.names, document.devices().len());
            // Un avis sur un plan ordinaire ferait ignorer les autres.
            assert!(made.left.is_empty(), "{format:?} : {:?}", made.left);
            for device in document
                .devices()
                .iter()
                .filter(|device| device.name.chars().count() > 4)
            {
                // Le type de l'équipement s'écrit aussi : « switch » ne dit rien de personne.
                let own = device.name.to_lowercase();
                let kinds = kyf_catalog::all().iter();
                let mut kinds = kinds.map(|kind| format!("{} {}", kind.key, kind.name).to_lowercase());
                if kinds.any(|kind| kind.contains(&own)) {
                    continue;
                }
                assert!(!holds(&made.bytes, &device.name), "{format:?} : {}", device.name);
            }
        }
    }
}

/// Un dossier à soi, effacé à la fin.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!(
            "kyftopo-export-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let path = std::env::temp_dir().join(name);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn order(&self, name: &str) -> Order {
        Order {
            path: self.0.join(name),
            bytes: b"nouveau".as_slice().into(),
            version: Session::new(telling()).version(),
            open: Vec::new(),
            imported: Vec::new(),
            replaces: false,
            secrecy: Secrecy::Ordinary,
            in_clear: false,
        }
    }

    fn write(&self, order: &Order) -> Result<(), Unwritten> {
        writer(Some(Folders::under(&self.0.join("données"))))(order)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn un_fichier_ne_se_remplace_qu_apres_un_oui_et_reste_dans_les_versions() {
    let folder = Folder::new();
    let mut order = folder.order("plan.drawio");
    folder.write(&order).unwrap();
    std::fs::write(&order.path, b"ancien").unwrap();
    assert!(matches!(folder.write(&order), Err(Unwritten::Exists)));
    assert_eq!(std::fs::read(&order.path).unwrap(), b"ancien");
    order.replaces = true;
    // Sans dossier de versions, l'ancien serait perdu : il reste.
    assert!(matches!(writer(None)(&order), Err(Unwritten::Exists)));
    folder.write(&order).unwrap();
    assert_eq!(std::fs::read(&order.path).unwrap(), b"nouveau");
    let mut kept = Vec::new();
    let mut folders = vec![folder.0.join("données/versions")];
    while let Some(one) = folders.pop() {
        for entry in std::fs::read_dir(one).unwrap().flatten() {
            if entry.path().is_dir() {
                folders.push(entry.path());
            } else {
                kept.push(std::fs::read(entry.path()).unwrap());
            }
        }
    }
    assert!(kept.iter().any(|bytes| bytes == b"ancien"));
}

#[test]
fn le_fichier_d_un_schema_ouvert_ne_se_remplace_jamais() {
    let folder = Folder::new();
    let mut order = folder.order("Plan.kyftopo");
    std::fs::write(&order.path, b"le mien").unwrap();
    order.replaces = true;
    // Même par une autre casse, et par un détour.
    let detour = folder.0.join("sous");
    std::fs::create_dir_all(&detour).unwrap();
    let ways = [
        order.path.clone(),
        folder.0.join("PLAN.KYFTOPO"),
        detour.join("../Plan.kyftopo"),
    ];
    for (rank, own) in ways.into_iter().enumerate() {
        // Ailleurs que sous Windows, une autre casse est un autre fichier : la refuser aussi ne coûte rien.
        order.open = vec![own.clone()];
        order.imported = Vec::new();
        assert!(matches!(folder.write(&order), Err(Unwritten::Open)), "{rank}");
        (order.open, order.imported) = (Vec::new(), vec![own]);
        assert!(matches!(folder.write(&order), Err(Unwritten::Imported)), "{rank}");
    }
    // Un lien dur est le même fichier sous un autre nom.
    let twin = folder.0.join("jumeau.kyftopo");
    std::fs::hard_link(&order.path, &twin).unwrap();
    (order.open, order.imported) = (vec![twin], Vec::new());
    assert!(matches!(folder.write(&order), Err(Unwritten::Open)));
    assert_eq!(std::fs::read(&order.path).unwrap(), b"le mien");
}

#[test]
fn un_schema_chiffre_ne_part_pas_en_clair_sans_un_oui() {
    let folder = Folder::new();
    let mut order = folder.order("plan.vsdx");
    order.secrecy = Secrecy::Encrypted;
    std::fs::write(&order.path, b"ancien").unwrap();
    order.replaces = true;
    assert!(matches!(folder.write(&order), Err(Unwritten::Unprotected)));
    assert_eq!(std::fs::read(&order.path).unwrap(), b"ancien");
    order.in_clear = true;
    let written = folder.write(&order);
    let left = std::fs::read(&order.path).unwrap();
    if cfg!(windows) {
        written.unwrap();
        assert_eq!(left, b"nouveau");
    } else {
        // Ce qui est remplacé va dans les versions, chiffré. Là où le système ne chiffre pas, rien ne se remplace.
        assert!(matches!(written, Err(Unwritten::Storage(error)) if error.cause == Cause::RightsLost));
        assert_eq!(left, b"ancien");
    }
}

#[test]
fn l_extension_s_ajoute_si_elle_manque() {
    for (format, typed, whole, added) in [
        (Format::Visio, "/d/plan", "/d/plan.vsdx", true),
        (Format::Visio, "/d/plan.VSDX", "/d/plan.VSDX", false),
        (Format::DrawIo, "/d/plan.vsdx", "/d/plan.vsdx.drawio", true),
        (Format::Kyftopo, "/d/v1.2", "/d/v1.2.kyftopo", true),
    ] {
        assert_eq!(format.complete(Path::new(typed)), (PathBuf::from(whole), added));
    }
}

#[path = "../../../kyf_storage/tests/ecriture/faux_disque.rs"]
#[allow(
    dead_code,
    reason = "partagé avec les essais de kyf_storage, qui en emploient davantage"
)]
mod faux_disque;

use crate::files::{ShelfDesk, ShelfJob, Unfinished};
use faux_disque::{FakeDisk, When};

const DATA: &str = "/local/versions";

/// Ce fichier, dans ce dossier, écrit comme le système le rend.
fn at(folder: &str) -> PathBuf {
    Path::new(folder).join("x.drawio")
}

/// kyfTopo a effacé ce fichier, mais une de ses versions a résisté : sa marque attend le lancement suivant.
fn erased(path: &Path) -> FakeDisk {
    let disk = FakeDisk::default();
    disk.make_folder(path.parent().unwrap()).unwrap();
    Unfinished::new(DATA.into()).mark(&disk, path, None).unwrap();
    disk
}

fn is_marked(disk: &FakeDisk) -> bool {
    disk.names().iter().any(|name| name.contains("efface-"))
}

fn export(path: PathBuf, content: &str) -> Order {
    Order {
        path,
        bytes: content.as_bytes().into(),
        version: Session::new(telling()).version(),
        open: Vec::new(),
        imported: Vec::new(),
        replaces: true,
        secrecy: Secrecy::Ordinary,
        in_clear: false,
    }
}

/// Le fichier est rangé ailleurs, puis kyfTopo se relance et finit les effacements coupés. Vrai si ce contenu existe encore sur ce poste.
fn outlives(disk: &FakeDisk, path: &Path, content: &[u8]) -> bool {
    let path = path.to_str().unwrap();
    if disk.content(path).is_some() {
        disk.other_removes(path);
    }
    ShelfDesk::new(
        disk.clone(),
        "/local/recents".into(),
        DATA.into(),
        "/local/reglages".into(),
    )
    .run(ShelfJob::Finish);
    let names = disk.names();
    names
        .iter()
        .any(|name| disk.content(name).is_some_and(|found| found == content))
}

/// Un export prend la place d'un fichier effacé, et un second le remplace : le premier reste dans les versions, même rangé ailleurs, et
/// même par un lien.
#[test]
fn un_export_sur_une_place_effacee_garde_ses_versions() {
    for by in ["/schemas", "/lien"] {
        let path = at("/schemas");
        let disk = erased(&path);
        disk.link("/lien", "/schemas");
        write(&disk, Some(Path::new(DATA)), &export(at(by), "premier")).unwrap();
        assert!(!is_marked(&disk), "{by}");
        write(&disk, Some(Path::new(DATA)), &export(at(by), "second")).unwrap();
        assert!(outlives(&disk, &path, b"premier"), "{by}");
    }
}

/// Le courant se coupe pendant que l'export remplace un fichier posé là par un autre : ce fichier, ou sa version, reste.
#[test]
fn un_export_coupe_garde_le_fichier_qu_il_remplace() {
    let path = at("/schemas");
    let mut kept = 0;
    for rank in 0.. {
        let disk = erased(&path);
        disk.put(path.to_str().unwrap(), b"ancien");
        disk.restart();
        disk.crash(When::Before(rank));
        let done = write(&disk, Some(Path::new(DATA)), &export(path.clone(), "neuf"));
        if !disk.is_dead() {
            done.unwrap();
            assert!(!is_marked(&disk) && outlives(&disk, &path, b"ancien"));
            break;
        }
        for disk in disk.after_reboot() {
            let found = disk.content(path.to_str().unwrap());
            if found.is_none_or(|found| found != b"ancien") {
                kept += 1;
                assert!(outlives(&disk, &path, b"ancien"), "coupure {rank}");
            }
        }
    }
    assert!(kept > 0);
}

/// Rien ne s'est écrit : la marque attend encore, et le lancement suivant finit d'effacer.
#[test]
fn un_export_refuse_laisse_la_marque() {
    let disk = erased(&at("/schemas"));
    let mut order = export(at("/schemas"), "neuf");
    order.open = vec![at("/schemas")];
    assert!(matches!(
        write(&disk, Some(Path::new(DATA)), &order),
        Err(Unwritten::Open)
    ));
    // De même si le fichier est déjà reparti quand on le note.
    Unfinished::new(DATA.into()).seen(&disk, &at("/schemas"));
    assert!(is_marked(&disk));
}
