use super::*;
use crate::exporting::mask::Hidden;
use crate::exporting::{Made, Sight, Subject, Wish, make};
use crate::session::Session;
use kyf_model::{
    Aggregate, Area, Criticality, End, Extent, Interface, LabelSettings, Lacp, Link, Medium, Member, Note,
    NoteKind, ObjectId, Position, Property, Status, noted,
};

fn id(text: &str) -> ObjectId {
    ObjectId::new(text)
}

/// Chaque champ est donné : un nouveau ne se compile pas sans que l'on décide où il se dit.
fn full() -> DeviceDetails {
    let text = || "x".to_owned();
    DeviceDetails {
        hostname: text(),
        role: text(),
        status: Status::Planned,
        criticality: Some(Criticality::Critical),
        vendor: text(),
        model: text(),
        serial: text(),
        asset_tag: text(),
        site: text(),
        room: text(),
        rack: text(),
        rack_unit: text(),
        system: text(),
        contact: text(),
        documentation: text(),
        warranty: text(),
        gateway: text(),
        dns: text(),
        vrf: text(),
        description: text(),
        notes: text(),
        tags: vec![text()],
        members: vec![Member {
            name: text(),
            ..Member::default()
        }],
        properties: vec![Property {
            name: text(),
            value: text(),
        }],
    }
}

fn device(rank: usize, details: DeviceDetails) -> Device {
    let place = Position {
        x: 300.0 * rank as f64,
        y: 0.0,
    };
    let mut own = Device::new(id(&format!("d{rank}")), "switch", format!("SW-{rank}"), place);
    own.details = noted(details);
    own.interfaces = (0..2)
        .map(|port| Interface::new(id(&format!("i{port}")), format!("Gi0/{port}")))
        .collect();
    own
}

/// Deux équipements, deux câbles et un agrégat qui se négocie.
fn wired(details: DeviceDetails) -> Document {
    let end = |device: usize, port: usize| End {
        device: id(&format!("d{device}")),
        interface: Some(id(&format!("i{port}"))),
    };
    let links = (0..2).map(|port| {
        Link::new(
            id(&format!("l{port}")),
            end(0, port),
            end(1, port),
            Medium::Copper,
        )
    });
    let mut group = Aggregate::new(id("a0"), id("d0"), "Po1", vec![id("i0"), id("i1")]);
    group.lacp = Some(Lacp::Active);
    let devices = vec![device(0, details.clone()), device(1, details)];
    Document::new("Siège", devices, links.collect())
        .unwrap()
        .with_aggregates(vec![group])
        .unwrap()
}

fn made(document: Document, format: Format) -> Made {
    let subject = Subject {
        saving: Session::new(document).saving(),
        name: "Siège".to_owned(),
    };
    let wish = Wish::new(format, Hidden::default());
    make(&subject, wish, Sight::default(), &|| false).unwrap_or_else(|why| panic!("{why:?}"))
}

/// Un schéma nu ne fait rien dire : rien ne lui manque.
#[test]
fn ce_que_le_schema_n_a_pas_ne_se_dit_pas() {
    let bare = Device::new(id("d0"), "switch", "SW-1", Position::default());
    let document = Document::new("Siège", vec![bare], Vec::new()).unwrap();
    for format in Format::ALL {
        let made = made(document.clone(), format);
        assert_eq!(made.lacks, None, "{format:?}");
        assert!(
            !made.changes.join("\n").contains("ports"),
            "{format:?} : {:?}",
            made.changes
        );
    }
}

/// Une image et un PDF disent les ports qu'ils taisent, puis le mode LACP et les détails.
#[test]
fn un_plan_dit_ce_qu_il_tait() {
    for format in [Format::Svg, Format::Png, Format::Pdf] {
        let own = DeviceDetails {
            serial: "S-1234".to_owned(),
            description: "au fond".to_owned(),
            ..DeviceDetails::default()
        };
        let made = made(wired(own), format);
        let lacks = made.lacks.unwrap();
        assert_eq!(
            lacks.line,
            "sans ports, modes LACP, numéros de série ni descriptions d'équipements"
        );
        assert_eq!(
            lacks.whole,
            format!("{}\u{a0}; le plan écrit les ports dès 150\u{a0}%", lacks.line)
        );
        // Seuls, ils disent aussitôt où les lire.
        let alone = wired(DeviceDetails::default())
            .with_aggregates(Vec::new())
            .unwrap();
        let lacks = self::made(alone, format).lacks.unwrap();
        assert_eq!(lacks.line, "sans ports, que le plan écrit dès 150\u{a0}%");
    }
    let whole = Lacks::of(
        &wired(full()),
        &Wish::new(Format::Pdf, Hidden::default()),
        (false, false),
    )
    .unwrap();
    assert_eq!(
        whole.line,
        "sans modes LACP, noms d'hôte, rôles ni 18 autres informations"
    );
    for name in [
        "criticités",
        "contacts",
        "étiquettes",
        "membres de pile",
        "autres champs",
    ] {
        assert!(whole.whole.contains(name), "{name}");
    }
    assert!(!whole.whole.contains("zones"));
    // Son signe les montre : ils n'y manquent pas.
    assert!(!whole.whole.contains("statuts"), "{}", whole.whole);
}

/// Un tableau dit ce qu'il laisse, zones et notes du plan comprises.
#[test]
fn un_tableau_dit_ce_qu_il_laisse() {
    let size = Extent {
        width: 800.0,
        height: 400.0,
    };
    let document = wired(full())
        .with_labels(LabelSettings::default())
        .with_areas(vec![Area::new(id("z1"), Position::default(), size)])
        .unwrap()
        .with_notes(vec![Note::new(
            id("n1"),
            NoteKind::Text,
            "ne pas toucher",
            Position::default(),
        )])
        .unwrap();
    let made = made(document, Format::Csv);
    let lacks = made.lacks.unwrap();
    assert_eq!(
        lacks.line,
        "sans câbles, ports, agrégats ni 12 autres informations"
    );
    assert_eq!(
        lacks.whole,
        "sans câbles, ports, agrégats, contacts, systèmes, passerelles, serveurs DNS, tables de routage, documentations, notes \
         d'équipements, étiquettes, membres de pile, autres champs, zones ni notes du plan"
    );
    assert!(!lacks.whole.contains("statuts"), "il les a");
    let one = DeviceDetails {
        contact: "équipe réseau".to_owned(),
        ..DeviceDetails::default()
    };
    let mut alone = device(0, one);
    alone.interfaces.clear();
    let document = Document::new("Siège", vec![alone], Vec::new()).unwrap();
    assert_eq!(
        Lacks::of(
            &document,
            &Wish::new(Format::Csv, Hidden::default()),
            (false, false)
        )
        .unwrap()
        .line,
        "sans contacts"
    );
}

/// Ce que l'on note d'un câble, même sa longueur ou son état seuls, manque à un plan et se dit ; un tableau n'a aucun câble.
#[test]
fn les_notes_d_un_cable_manquent_et_se_disent() {
    let text = || "zorille".to_owned();
    let all = [
        LinkDetails {
            notes: text(),
            ..LinkDetails::default()
        },
        LinkDetails {
            length: Some(3.5),
            ..LinkDetails::default()
        },
        LinkDetails {
            status: Status::Down,
            ..LinkDetails::default()
        },
    ];
    for own in all {
        let plain = wired(DeviceDetails::default());
        let mut links = plain.links().to_vec();
        links[0].details = noted(own);
        let document = Document::new("Siège", plain.devices().to_vec(), links).unwrap();
        for format in [Format::Svg, Format::Png, Format::Pdf] {
            let lacks = Lacks::of(&document, &Wish::new(format, Hidden::default()), (false, false)).unwrap();
            assert_eq!(lacks.whole, "sans détails des câbles");
        }
        let lacks = Lacks::of(
            &document,
            &Wish::new(Format::Csv, Hidden::default()),
            (false, false),
        )
        .unwrap();
        assert_eq!(lacks.whole, "sans câbles ni ports");
    }
}
