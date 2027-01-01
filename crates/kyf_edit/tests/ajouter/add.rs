//! Poser : les critères 1, 2 et 6 de la spécification.

use crate::{add, at, done, empty, id, named, names, refused, rename};
use kyf_edit::{Counted, Ids, Refusal};
use kyf_model::{
    Device, Document, Interface, Link, MAX_ALL_INTERFACES, MAX_COORDINATE, MAX_INTERFACES, MAX_OBJECTS,
    Medium, PortKind, PortNature, PortRole,
};
use std::collections::HashSet;

/// Ce que `creerEquipement` de kyfRev rend pour chacun de ses types, au commit de `testdata/temoins/SOURCE.json` : le type, le nom,
/// puis chaque interface avec son genre, son débit, si elle accepte plusieurs câbles, son rôle et sa nature.
const WITNESS: &str = include_str!("catalogue.tsv");

fn kind(kind: PortKind) -> &'static str {
    match kind {
        PortKind::Copper => "copper",
        PortKind::Fiber => "fiber",
        PortKind::Radio => "radio",
        PortKind::Virtual => "virtual",
        PortKind::Console => "console",
        PortKind::Storage => "storage",
        PortKind::Usb => "usb",
        PortKind::Other => "other",
    }
}

fn role(role: PortRole) -> &'static str {
    match role {
        PortRole::Access => "access",
        PortRole::Uplink => "uplink",
        PortRole::Management => "management",
        PortRole::Wan => "wan",
        PortRole::Lan => "lan",
        PortRole::Storage => "storage",
        PortRole::Console => "console",
    }
}

/// Critère 1.
#[test]
fn les_52_types_se_posent_comme_dans_kyfrev() {
    let mut count = 0;
    for expected in WITNESS.lines() {
        let key = expected.split('\t').next().unwrap();
        let (next, report) = done(&empty(), &add(key, 20.0, -40.0), &mut Ids::seeded(3));
        let device = &next.devices()[0];
        assert_eq!((device.position, device.locked), (at(20.0, -40.0), false));
        let mut line = format!("{}\t{}", device.kind, device.name);
        for port in &device.interfaces {
            let speed = port
                .speed
                .map_or_else(String::new, |speed| speed.mbits().to_string());
            let shared = if port.shared { "shared" } else { "" };
            let nature = match port.nature {
                PortNature::Physical => "",
                PortNature::Virtual => "virtuelle",
                other => panic!("{other:?}"),
            };
            let (kind, role) = (kind(port.kind), port.role.map_or("", role));
            line += &format!("\t{};{kind};{speed};{shared};{role};{nature}", port.name);
        }
        assert_eq!(line, expected);
        let [added] = report.added.as_slice() else {
            panic!("{report:?}");
        };
        assert_eq!(
            (&added.id, &added.kind, &added.name),
            (&device.id, &device.kind, &device.name)
        );
        count += 1;
    }
    assert_eq!(count, kyf_catalog::all().len());
}

/// Critère 2.
#[test]
fn le_premier_numero_libre_sert() {
    let mut ids = Ids::seeded(1);
    let mut document = empty();
    for _ in 0..3 {
        document = done(&document, &add("switch", 0.0, 0.0), &mut ids).0;
    }
    assert_eq!(names(&document), ["SW 1", "SW 2", "SW 3"]);
    let second = document.devices()[1].id.clone();
    document = done(&document, &rename(second.as_str(), "SW-Core"), &mut ids).0;
    // Un autre type au même nom court compte aussi.
    document = done(&document, &add("switch-non-administrable", 0.0, 0.0), &mut ids).0;
    assert_eq!(names(&document), ["SW 1", "SW-Core", "SW 3", "SW 2"]);
}

#[test]
fn une_place_hors_du_plan_est_ramenee_au_bord() {
    let place =
        |x: f64, y: f64| done(&empty(), &add("pc", x, y), &mut Ids::seeded(1)).0.devices()[0].position;
    assert_eq!(place(1e9, f64::MIN), at(MAX_COORDINATE, -MAX_COORDINATE));
    // Aligné sur un voisin hors de la grille, il y reste.
    assert_eq!(place(47.3, -7.25), at(47.3, -7.25));
    for x in [f64::NAN, f64::INFINITY] {
        assert_eq!(refused(&empty(), &add("pc", x, 0.0)), Refusal::InvalidShift);
    }
    let unknown = refused(&empty(), &add("grille-pain", 0.0, 0.0));
    assert_eq!(unknown, Refusal::UnknownKind("grille-pain".to_owned()));
    assert_eq!(unknown.code(), "EDT-003");
}

/// Un fichier peut porter d'avance les identifiants que le tirage donnerait.
#[test]
fn un_fichier_hostile_ne_provoque_aucun_doublon() {
    let first = done(&empty(), &add("pc", 0.0, 0.0), &mut Ids::seeded(9)).0;
    let drawn = &first.devices()[0];
    let ports: Vec<_> = drawn.interfaces.iter().map(|port| port.id.clone()).collect();
    // Les identifiants des interfaces y servent à un équipement et à un câble.
    let devices = vec![
        Device::new(drawn.id.clone(), "pc", "PC 1", at(0.0, 0.0)),
        Device::new(ports[0].clone(), "pc", "PC 3", at(0.0, 0.0)),
    ];
    let cable = Link::new(
        ports[1].clone(),
        drawn.id.clone(),
        ports[0].clone(),
        Medium::Copper,
    );
    let hostile = Document::new("Piège", devices, vec![cable]).unwrap();
    let next = done(&hostile, &add("pc", 0.0, 0.0), &mut Ids::seeded(9)).0;
    let new = &next.devices()[2];
    assert_eq!(new.name, "PC 2");
    let mut seen: HashSet<_> = Ids::taken(&hostile);
    assert!(seen.insert(new.id.clone()));
    assert!(new.interfaces.iter().all(|port| seen.insert(port.id.clone())));
}

#[test]
fn un_schema_plein_refuse_sans_rien_changer() {
    let full = named(&vec!["x"; MAX_OBJECTS]);
    let refusal = refused(&full, &add("baie", 0.0, 0.0));
    let what = Counted::Devices;
    assert_eq!(
        refusal,
        Refusal::TooMany {
            what,
            most: MAX_OBJECTS
        }
    );
    assert_eq!(refusal.to_string(), "EDT-004 : plus de 20000 équipements");
    // Il reste une place : elle sert.
    let nearly = named(&vec!["x"; MAX_OBJECTS - 1]);
    assert_eq!(
        done(&nearly, &add("baie", 0.0, 0.0), &mut Ids::seeded(1))
            .0
            .devices()
            .len(),
        MAX_OBJECTS
    );

    // Presque plein d'interfaces : un switch n'y tient plus, une baie, qui n'en a pas, si.
    let mut left = MAX_ALL_INTERFACES - 5;
    let mut devices = Vec::new();
    while left > 0 {
        let count = left.min(MAX_INTERFACES);
        left -= count;
        let mut device = Device::new(id(&format!("d{}", devices.len())), "switch", "x", at(0.0, 0.0));
        device.interfaces = (0..count)
            .map(|rank| Interface::new(id(&format!("i{rank}")), ""))
            .collect();
        devices.push(device);
    }
    let full = Document::new("Plein", devices, vec![]).unwrap();
    let refusal = refused(&full, &add("switch", 0.0, 0.0));
    let what = Counted::Interfaces;
    assert_eq!(
        refusal,
        Refusal::TooMany {
            what,
            most: MAX_ALL_INTERFACES
        }
    );
    for kind in ["baie", "routeur"] {
        done(&full, &add(kind, 0.0, 0.0), &mut Ids::seeded(1));
    }
}
