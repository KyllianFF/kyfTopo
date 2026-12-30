//! Ouvre les fichiers les plus lourds qu'on puisse écrire, pour en relever la durée et la mémoire.
//!
//! ```text
//! cargo run --release -p kyf_app --example pires_cas -- ecrire courbes dossier/courbes.json
//! cargo run --release -p kyf_app --example pires_cas -- ouvrir dossier/courbes.json
//! cargo run --release -p kyf_app --example pires_cas -- tracer courbes
//! cargo run --release -p kyf_app --example pires_cas -- ecrire reseau-2000 dossier/reseau.json
//! ```
//!
//! `ouvrir` lit le fichier puis ouvre la session, comme la fenêtre, et calcule les textes des étiquettes. `reseau-2000`
//! n'est pas un pire cas : c'est le réseau inventé, pour comparer. `tracer` se passe de la lecture et de ses limites.
//! La mémoire se relève du dehors : le programme ne connaît pas la sienne. Aucune fenêtre ne s'ouvre.

use kyf_app::session::Session;
use kyf_model::{
    Aggregate, CableShape, Cabling, Device, Document, End, Link, Medium, ObjectId, PortMode, PortVlans,
    Position, Speed,
};
use std::error::Error;
use std::fmt::Write as _;
use std::hint::black_box;
use std::time::{Duration, Instant};

const DEVICES: usize = 400;
/// La plus grande longueur d'un fichier lu.
const ROOM: usize = kyf_exchange::kyfrev::MAX_BYTES - 1024;

/// Un tirage simple, toujours le même.
struct Dice(u32);

impl Dice {
    fn place(&mut self) -> i32 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.0 >> 8) as i32 % 200_001 - 100_000
    }
}

/// Une liste JSON, coupée avant que le fichier soit trop long.
fn list(out: &mut String, count: usize, mut item: impl FnMut(usize) -> String) {
    out.push('[');
    for rank in 0..count {
        let item = item(rank);
        if out.len() + item.len() > ROOM {
            break;
        }
        if rank > 0 {
            out.push(',');
        }
        out.push_str(&item);
    }
    out.push(']');
}

/// Le réseau inventé, tel que kyfRev l'écrirait.
fn write_network(count: usize) -> Result<String, Box<dyn Error>> {
    let document = kyf_app::samples::generated(count)?;
    let vlans = |vlans: &Option<PortVlans>| match vlans {
        None => String::new(),
        Some(vlans) => {
            let (mode, untagged) = match vlans.mode {
                PortMode::Access => ("acces", "acces"),
                PortMode::Trunk => ("trunk", "natif"),
                PortMode::Hybrid => ("hybride", "natif"),
            };
            let mut out = format!(r#","vlan":{{"mode":"{mode}""#);
            if let Some(number) = vlans.untagged {
                let _ = write!(out, r#","{untagged}":{number}"#);
            }
            if let Some(tagged) = &vlans.tagged {
                let _ = write!(out, r#","tagues":"{tagged}""#);
            }
            out + "}"
        }
    };
    let end = |end: &End| {
        let port = end.interface.as_ref().map_or("", ObjectId::as_str);
        format!(
            r#"{{"equipement":"{}","interface":"{port}"}}"#,
            end.device.as_str()
        )
    };
    let mut out = r#"{ "format": 2, "equipements": "#.to_owned();
    let devices = document.devices();
    list(&mut out, devices.len(), |rank| {
        let device = &devices[rank];
        let mut ports = String::new();
        list(&mut ports, device.interfaces.len(), |rank| {
            let port = &device.interfaces[rank];
            let speed = port.speed.map_or(0, Speed::mbits);
            let vlans = vlans(&port.vlans);
            format!(
                r#"{{"id":"{}","nom":"{}","vitesse":{speed}{vlans}}}"#,
                port.id.as_str(),
                port.name
            )
        });
        format!(
            r#"{{"id":"{}","type":"{}","nom":"{}","position":{{"x":{},"y":{}}},"gestion":{{"adresse":"{}"}},"interfaces":{ports}}}"#,
            device.id.as_str(),
            device.kind,
            device.name,
            device.position.x,
            device.position.y,
            device.shown_address().unwrap_or_default(),
        )
    });
    out.push_str(r#", "agregats": "#);
    let aggregates = document.aggregates();
    list(&mut out, aggregates.len(), |rank| {
        let one = &aggregates[rank];
        let members: Vec<String> = one
            .members
            .iter()
            .map(|id| format!(r#""{}""#, id.as_str()))
            .collect();
        let (id, device, vlans) = (one.id.as_str(), one.device.as_str(), vlans(&one.vlans));
        let (name, members) = (&one.name, members.join(","));
        format!(r#"{{"id":"{id}","equipement":"{device}","nom":"{name}","membres":[{members}]{vlans}}}"#)
    });
    out.push_str(r#", "liens": "#);
    let links = document.links();
    list(&mut out, links.len(), |rank| {
        let link = &links[rank];
        format!(
            r#"{{"id":"{}","a":{},"b":{}}}"#,
            link.id.as_str(),
            end(&link.a),
            end(&link.b)
        )
    });
    out.push('}');
    Ok(out)
}

/// Le plus d'interfaces possible, chacune avec tous ses champs ; ou des listes de VLAN démesurées, relues par chaque câble.
fn write_labels(long_lists: bool) -> String {
    let list_of_vlans = vec!["1000-2000"; 500].join(",");
    let mut out = r#"{ "format": 2, "affichage": { "vlans": true }, "liens": "#.to_owned();
    list(&mut out, 20_000, |rank| {
        let (from, to) = (rank % DEVICES, (rank + 1 + rank / DEVICES) % DEVICES);
        let port = if long_lists {
            rank / DEVICES % 8
        } else {
            rank / DEVICES
        };
        format!(
            r#"{{"id":"l{rank}","a":{{"equipement":"d{from}","interface":"i{port}"}},"b":{{"equipement":"d{to}","interface":"i{port}"}}}}"#
        )
    });
    out.push_str(r#", "equipements": "#);
    list(&mut out, DEVICES, |device| {
        let mut ports = String::new();
        list(&mut ports, if long_lists { 8 } else { 1_250 }, |port| {
            if long_lists {
                format!(
                    r#"{{"id":"i{port}","nom":"p{port}","vlan":{{"mode":"trunk","tagues":"{list_of_vlans}"}}}}"#
                )
            } else {
                format!(r#"{{"id":"i{port}","nom":"p{port}","vlan":{{"acces":1}}}}"#)
            }
        });
        format!(
            r#"{{"id":"d{device}","position":{{"x":{},"y":{}}},"interfaces":{ports}}}"#,
            device % 20 * 300,
            device / 20 * 300
        )
    });
    out + "}"
}

/// Tout ce qui peut s'écrire à la fois : des noms de 80 signes, des adresses, et des piles de cinquante réglages.
fn write_piles() -> String {
    let mut out = r#"{ "format": 2, "affichage": { "vlans": true, "ports": true }, "liens": "#.to_owned();
    list(&mut out, 20_000, |rank| {
        let (from, port) = (rank / 50, rank % 50);
        let to = (from + 1) % DEVICES;
        format!(
            r#"{{"id":"l{rank}","a":{{"equipement":"d{from}","interface":"i{port}"}},"b":{{"equipement":"d{to}","interface":"j{port}"}}}}"#
        )
    });
    out.push_str(r#", "equipements": "#);
    list(&mut out, DEVICES, |device| {
        let mut ports = String::new();
        list(&mut ports, 100, |port| {
            let (side, rank) = (["i", "j"][port / 50], port % 50);
            let vlans = format!("{},{}", rank + 2, rank + 100);
            format!(
                r#"{{"id":"{side}{rank}","nom":"Ethernet{rank}/{device}","vitesse":{},"vlan":{{"mode":"trunk","tagues":"{vlans}"}}}}"#,
                1_000 * (rank % 3 + 1)
            )
        });
        format!(
            r#"{{"id":"d{device}","nom":"{}","position":{{"x":{},"y":{}}},"gestion":{{"adresse":"10.0.{}.{}"}},"interfaces":{ports}}}"#,
            "Equipement-au-nom-tres-long-".repeat(3).split_at(80).0,
            device % 20 * 300,
            device / 20 * 300,
            device / 200,
            device % 200 + 1
        )
    });
    out + "}"
}

fn write(case: &str) -> Result<String, Box<dyn Error>> {
    match case {
        "reseau-2000" => return write_network(2_000),
        "interfaces" => return Ok(write_labels(false)),
        "listes-de-vlan" => return Ok(write_labels(true)),
        "piles" => return Ok(write_piles()),
        _ => {}
    }
    let (count, extra): (usize, &str) = match case {
        "courbes" => (19_000, r#""cablesCourbes": true,"#),
        "angles" => (9_900, r#""cablesCoudes": true,"#),
        "angles-tous" => (20_000, r#""cablesCoudes": true,"#),
        "illisibles" | "vides" | "ailleurs" => (20_000, r#""cablesCoudes": true,"#),
        _ => return Err("cas inconnu".into()),
    };
    let mut dice = Dice(7);
    let mut out = format!(r#"{{ "format": 2, {extra} "equipements": "#);
    let ports = 8 * count.div_ceil(DEVICES);
    list(&mut out, DEVICES, |rank| {
        let (x, y) = (dice.place(), dice.place());
        let mut ids = String::new();
        list(&mut ids, ports, |port| format!(r#"{{"id":"i{port}"}}"#));
        format!(r#"{{"id":"d{rank}","type":"switch","position":{{"x":{x},"y":{y}}},"interfaces":{ids}}}"#)
    });
    out.push_str(r#", "agregats": "#);
    list(&mut out, count, |rank| {
        let own = 8 * (rank / DEVICES);
        let members: Vec<String> = (own..own + 8).map(|port| format!(r#""i{port}""#)).collect();
        format!(
            r#"{{"id":"a{rank}","equipement":"d{}","membres":[{}]}}"#,
            rank % DEVICES,
            members.join(",")
        )
    });
    out.push_str(r#", "liens": "#);
    list(&mut out, count, |rank| {
        let (from, to) = (rank % DEVICES, (rank + 1 + rank / DEVICES) % DEVICES);
        let mut link = format!(
            r#"{{"id":"l{rank}","a":{{"equipement":"d{from}","interface":"i{}"}},"b":{{"equipement":"d{to}"}}"#,
            8 * (rank / DEVICES)
        );
        match case {
            // Beaucoup de petits morceaux de texte, chacun plus gros une fois lu.
            "illisibles" => {
                let points = vec!["0"; 64].join(",");
                let trace = format!(r#"{{"page":"a","points":[{points}]}}"#);
                let _ = write!(link, r#","ailleurs":[{}]"#, vec![trace; 9].join(","));
            }
            "vides" => {
                let points = vec!["{}"; 64].join(",");
                let trace = format!(r#"{{"page":"a","points":[{points}]}}"#);
                let _ = write!(link, r#","ailleurs":[{}]"#, vec![trace; 6].join(","));
            }
            "ailleurs" => {
                let _ = write!(
                    link,
                    r#","ailleurs":[{}]"#,
                    vec![r#"{"page":"a"}"#; 106].join(",")
                );
            }
            _ => {
                link.push_str(r#","points":"#);
                list(&mut link, 64, |_| {
                    format!(r#"{{"x":{},"y":{}}}"#, dice.place(), dice.place())
                });
            }
        }
        link.push('}');
        link
    });
    out.push('}');
    Ok(out)
}

/// Le même genre de document, sans passer par un fichier.
fn build(shape: CableShape, count: usize) -> Result<Document, Box<dyn Error>> {
    let mut dice = Dice(7);
    let mut place = || Position {
        x: f64::from(dice.place()),
        y: f64::from(dice.place()),
    };
    let id = |prefix: &str, rank: usize| ObjectId::new(format!("{prefix}{rank}"));
    let devices = (0..DEVICES)
        .map(|rank| Device::new(id("d", rank), "switch", "", place()))
        .collect();
    let links = (0..count).map(|rank| {
        let from = End {
            device: id("d", rank % DEVICES),
            interface: Some(id("i", 8 * (rank / DEVICES))),
        };
        let to = id("d", (rank + 1 + rank / DEVICES) % DEVICES);
        let mut link = Link::new(id("l", rank), from, to, Medium::Copper);
        link.waypoints = (0..64).map(|_| place()).collect();
        link
    });
    let links = links.collect();
    let aggregates = (0..count).map(|rank| {
        Aggregate::new(
            id("a", rank),
            id("d", rank % DEVICES),
            "Po1",
            (0..8).map(|port| id("i", 8 * (rank / DEVICES) + port)).collect(),
        )
    });
    let document = Document::new("Pire cas", devices, links)?;
    Ok(document
        .with_aggregates(aggregates.collect())?
        .with_cabling(Cabling { shape, combed: false }))
}

fn main() -> Result<(), Box<dyn Error>> {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    match words[..] {
        ["ecrire", case, file] => {
            let text = write(case)?;
            std::fs::write(file, &text)?;
            println!("{case} : {} Mo", text.len() / 1_000_000);
        }
        ["ouvrir", file] => {
            let start = Instant::now();
            let import = kyf_exchange::kyfrev::read(&std::fs::read(file)?)?;
            let read = start.elapsed();
            let links = import.document.links().len();
            let ports = import
                .document
                .devices()
                .iter()
                .map(|device| device.interfaces.len());
            let ports: usize = ports.sum();
            let layout = kyf_layout::layout(&import.document);
            // Le premier passage compte aussi : c'est celui de l'ouverture.
            let mut label_times = [Duration::ZERO; 9];
            for time in &mut label_times {
                let start = Instant::now();
                black_box(kyf_layout::cable_labels(&import.document, &layout));
                *time = start.elapsed();
            }
            let first_time = label_times[0];
            label_times.sort_unstable();
            // La session a le sien : deux à la fois compteraient double dans la mémoire.
            drop(layout);
            let start = Instant::now();
            let mut session = Session::new(import.document);
            session.resize(1280.0, 800.0);
            println!(
                "{links} câbles, {ports} interfaces : lecture {read:.1?}, étiquettes {first_time:.1?} puis {:.1?}, en tout {:.0?}, {:?}",
                label_times[4],
                read + first_time + start.elapsed(),
                session.shortcuts()
            );
        }
        ["tracer", case] => {
            let (shape, count) = match case {
                "courbes" => (CableShape::Curved, 20_000),
                "angles" => (CableShape::Angled, 20_000),
                "angles-8000" => (CableShape::Angled, 8_000),
                _ => return Err("cas inconnu".into()),
            };
            let document = build(shape, count)?;
            let start = Instant::now();
            let session = Session::new(document);
            println!(
                "{count} câbles : {:.0?}, {:?}",
                start.elapsed(),
                session.shortcuts()
            );
        }
        _ => return Err("ecrire <cas> <fichier>, ouvrir <fichier> ou tracer <cas>".into()),
    }
    Ok(())
}
