//! Ouvre les fichiers les plus lourds qu'on puisse écrire, pour en relever la durée et la mémoire.
//!
//! ```text
//! cargo run --release -p kyf_app --example pires_cas -- ecrire courbes dossier/courbes.json
//! cargo run --release -p kyf_app --example pires_cas -- ouvrir dossier/courbes.json
//! cargo run --release -p kyf_app --example pires_cas -- tracer courbes
//! ```
//!
//! `ouvrir` lit le fichier puis ouvre la session, comme la fenêtre. `tracer` se passe de la lecture et de ses limites.
//! La mémoire se relève du dehors : le programme ne connaît pas la sienne. Aucune fenêtre ne s'ouvre.

use kyf_app::session::Session;
use kyf_model::{Aggregate, CableShape, Cabling, Device, Document, End, Link, Medium, ObjectId, Position};
use std::error::Error;
use std::fmt::Write as _;
use std::time::Instant;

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

fn write(case: &str) -> Result<String, Box<dyn Error>> {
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
    let aggregates = (0..count).map(|rank| Aggregate {
        id: id("a", rank),
        device: id("d", rank % DEVICES),
        members: (0..8).map(|port| id("i", 8 * (rank / DEVICES) + port)).collect(),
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
            let mut session = Session::new(import.document);
            session.resize(1280.0, 800.0);
            println!(
                "{links} câbles : lecture {read:.0?}, en tout {:.0?}, {:?}",
                start.elapsed(),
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
