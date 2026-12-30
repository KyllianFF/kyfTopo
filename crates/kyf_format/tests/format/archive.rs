//! Les archives fautives : un refus net, à chaque fois.

use super::*;
use crate::random::Dice;

fn parts() -> Vec<Part> {
    vec![
        Part::stored("mimetype", MIMETYPE),
        Part::stored("manifest.json", MANIFEST.as_bytes()),
        Part::deflated("document.json", br#"{"title":"Essai"}"#),
        Part::deflated("notes.txt", b"une note, une note, une note, une note"),
    ]
}

/// Le code, quand `change` a touché aux entrées.
fn after(change: impl FnOnce(&mut Vec<Part>)) -> &'static str {
    let mut parts = parts();
    change(&mut parts);
    code(kyf_format::read(&pack(&parts)))
}

#[test]
fn une_archive_recompressee_s_ouvre() {
    assert_eq!(after(|_| ()), "");
    // Un outil courant change l'ordre, compresse tout, ajoute un dossier.
    assert_eq!(
        after(|parts| {
            parts[0] = Part::deflated("mimetype", MIMETYPE);
            parts.reverse();
            parts.push(Part::stored("images/", b""));
            parts.push(Part::stored("images/a.png", b"a"));
            parts[0].flags = 0b110;
        }),
        ""
    );
}

#[test]
fn les_tailles_peuvent_suivre_les_donnees() {
    let mut part = Part::deflated("document.json", br#"{"title":"Essai"}"#);
    part.flags = 1 << 3;
    let sizes = [part.crc, part.data.len() as u32, part.size];
    for signature in [&b""[..], b"PK\x07\x08"] {
        let head = pack(&parts()[..2]);
        let head = &head[..head.len() - 22 - (46 + 8) - (46 + 13)];
        let offset = head.len();
        let zeros = Part {
            crc: 0,
            size: 0,
            data: Vec::new(),
            ..part.clone()
        };
        let descriptor = sizes.map(u32::to_le_bytes).concat();
        let body = [head, &zeros.local(), &part.data, signature, &descriptor].concat();
        let first = parts()[0].clone();
        let directory = [
            first.central(0),
            parts()[1].central(first.local().len()),
            part.central(offset),
        ]
        .concat();
        let end = end(3, directory.len(), body.len());
        let opened = kyf_format::read(&[body, directory, end].concat()).unwrap();
        assert_eq!(opened.document.title(), "Essai");
    }
}

#[test]
fn chaque_faute_a_son_refus() {
    let rename = |name: &'static [u8]| move |parts: &mut Vec<Part>| parts[3].name = name.to_vec();
    for name in [
        &b"..\\evil.exe"[..],
        b"../evil.exe",
        b"images/../../evil",
        b"C:/evil",
        b"C:evil",
        b"\\\\serveur\\partage",
        b"//serveur/partage",
        b"/etc/passwd",
        b"a//b",
        b"./a",
        b"a\0b",
        b"",
        b"\xff\xfe",
        b"dossier/",
        &[b'x'; 201],
    ] {
        assert_eq!(after(rename(name)), "FMT-006", "{name:?}");
    }
    assert_eq!(after(rename(&[b'x'; 200])), "");
    assert_eq!(after(rename(b"document.json")), "FMT-007");
    // Deux noms que Windows confond.
    assert_eq!(after(rename(b"Document.JSON")), "FMT-007");
    assert_eq!(after(|parts| parts[3].flags = 1), "FMT-004");
    assert_eq!(after(|parts| parts[3].flags = 1 << 6), "FMT-005");
    for method in [1, 9, 12, 14, 93, 99] {
        assert_eq!(after(|parts| parts[3].method = method), "FMT-005", "{method}");
    }
    // Des tailles et un contrôle qui mentent.
    assert_eq!(after(|parts| parts[3].crc ^= 1), "FMT-003");
    assert_eq!(after(|parts| parts[3].size += 1), "FMT-003");
    assert_eq!(after(|parts| parts[3].size -= 1), "FMT-003");
    assert_eq!(after(|parts| parts[2].size = 0), "FMT-003");
    assert_eq!(after(|parts| parts[2].size = u32::MAX), "FMT-005");
    assert_eq!(after(|parts| parts[0].size += 1), "FMT-003");
    // Des octets de trop après la fin d'une entrée compressée.
    assert_eq!(after(|parts| parts[3].data.extend([0; 5])), "FMT-003");
    // Ce qui manque.
    assert_eq!(after(|parts| drop(parts.remove(0))), "FMT-001");
    assert_eq!(after(|parts| drop(parts.remove(1))), "FMT-010");
    assert_eq!(after(|parts| drop(parts.remove(2))), "FMT-010");
    assert_eq!(
        after(|parts| parts[0] = Part::stored("mimetype", b"application/zip")),
        "FMT-001"
    );
    for text in ["", "{", "[]", "{\"title\":\"a\"}x", "\u{feff}{}"] {
        let expected = "FMT-012";
        assert_eq!(
            after(|parts| parts[2] = Part::stored("document.json", text.as_bytes())),
            expected
        );
    }
    let broken = after(|parts| parts[2] = Part::stored("document.json", b"{\n\"title\":\"\xff\"}"));
    assert_eq!(broken, "FMT-012");
    for bytes in [&b""[..], b"PK", b"{}", &[0; 5_000], b"\x89PNG\r\n\x1a\n"] {
        assert_eq!(code(kyf_format::read(bytes)), "FMT-001");
    }
}

#[test]
fn une_erreur_de_json_dit_ou_elle_est() {
    let refused = open_text("{\n\"title\": \"é\",\n  oups }").unwrap_err();
    assert_eq!(
        refused,
        FormatError::Json {
            entry: "document.json",
            line: 3,
            column: 3
        }
    );
    let bytes = file(MANIFEST, "", &[]);
    assert_eq!(code(kyf_format::read(&bytes)), "FMT-012");
}

#[test]
fn des_entrees_qui_se_partagent_des_octets_sont_refusees() {
    let parts = parts();
    let first = pack(&parts);
    let start = first.len() - 22 - parts.iter().map(|part| 46 + part.name.len()).sum::<usize>();
    let body = &first[..start];
    let offsets: Vec<usize> = parts
        .iter()
        .scan(0, |at, part| {
            Some(std::mem::replace(at, *at + part.local().len()))
        })
        .collect();
    let build = |body: &[u8], offsets: &[usize], parts: &[Part]| {
        let directory: Vec<u8> = parts
            .iter()
            .zip(offsets)
            .flat_map(|(part, at)| part.central(*at))
            .collect();
        let end = end(parts.len(), directory.len(), body.len());
        code(kyf_format::read(&[body, &directory, &end].concat()))
    };
    assert_eq!(build(body, &offsets, &parts), "");
    // La même entrée deux fois, sous le même nom ou sans que rien ne la cite.
    assert_eq!(build(body, &offsets[..3], &parts[..3]), "FMT-008");
    let twice = [&offsets[..], &offsets[3..]].concat();
    assert_eq!(
        build(body, &twice, &[&parts[..], &parts[3..]].concat()),
        "FMT-007"
    );
    // Une entrée cachée dans une autre.
    let hidden = Part::stored("cachee.txt", b"rien");
    let carrier = Part::stored("porteur.bin", &hidden.local());
    let more = [&parts[..], &[carrier.clone(), hidden.clone()]].concat();
    let whole = [body, &carrier.local()].concat();
    let inside = body.len() + 30 + carrier.name.len();
    let offsets = [&offsets[..], &[body.len(), inside]].concat();
    assert_eq!(build(&whole, &offsets, &more), "FMT-008");
    // Des octets que rien n'annonce, au début ou avant la table.
    assert_eq!(build(&[body, b"rien"].concat(), &offsets[..4], &parts), "FMT-008");
}

#[test]
fn une_bombe_s_arrete_a_ce_qu_elle_annonce() {
    let bomb = Part::deflated("bombe", &vec![0; 200 * 1024 * 1024]);
    assert!(bomb.data.len() < 2 * 1024 * 1024);
    let with = |size: usize| {
        after(|parts| {
            let size = size as u32;
            parts.push(Part { size, ..bomb.clone() });
        })
    };
    // Elle dit sa taille : trop pour toute l'archive. Elle ment : le compte s'arrête.
    assert_eq!(with(200 * 1024 * 1024), "FMT-009");
    assert_eq!(with(1_000), "FMT-003");
    let document = Part {
        name: b"document.json".to_vec(),
        size: 73 * 1024 * 1024,
        ..bomb.clone()
    };
    assert_eq!(after(|parts| parts[2] = document), "FMT-009");
}

#[test]
fn un_fichier_coupe_n_importe_ou_est_refuse() {
    let (document, routes) = random::document(12);
    let bytes = save(&document, &Kept::default(), &routes);
    for len in 0..bytes.len() {
        let refused = code(kyf_format::read(&bytes[..len]));
        assert!(["FMT-001", "FMT-003"].contains(&refused), "{len} : {refused}");
    }
}

/// Aucune panique, et jamais un autre schéma à la place du sien : ce qui s'ouvre encore est le même.
#[test]
fn un_fichier_abime_octet_par_octet_ne_fait_rien_tomber() {
    let mut dice = Dice(99);
    let mut opened = 0;
    for seed in 0..4 {
        let (document, routes) = random::document(40 + seed);
        let bytes = save(&document, &Kept::default(), &routes);
        for at in 0..bytes.len() {
            for value in [0, 0xff, bytes[at] ^ (1 << dice.next(8)), dice.next(256) as u8] {
                let mut wrong = bytes.clone();
                wrong[at] = value;
                if let Ok(read) = kyf_format::read(&wrong) {
                    opened += 1;
                    assert_eq!(read.document, document, "octet {at}");
                }
            }
        }
    }
    // Une date ou un degré de compression ne changent rien.
    assert!(opened > 0);
}

/// Le contrôle du ZIP arrête presque tout avant le JSON : celui-ci est abîmé à part.
#[test]
fn un_document_abime_octet_par_octet_ne_fait_rien_tomber() {
    let mut dice = Dice(7);
    let (mut opened, mut refused) = (0, 0);
    for seed in 0..3 {
        let (document, routes) = random::document(60 + seed);
        let text = entry(&save(&document, &Kept::default(), &routes), "document.json");
        let mut check = |text: &[u8]| {
            let parts = [
                Part::stored("mimetype", MIMETYPE),
                Part::stored("manifest.json", MANIFEST.as_bytes()),
                Part::stored("document.json", text),
            ];
            match kyf_format::read(&pack(&parts)) {
                Ok(read) => {
                    opened += 1;
                    // Ce qui s'ouvre se réécrit, et se relit pareil.
                    assert_eq!(kyf_format::read(&rewrite(&read)).unwrap(), read);
                }
                Err(error) => {
                    refused += 1;
                    assert!(!error.to_string().is_empty());
                }
            }
        };
        for at in 0..text.len() {
            check(&text[..at]);
            for value in [b'"', b'0', dice.next(256) as u8] {
                let mut wrong = text.clone();
                wrong[at] = value;
                check(&wrong);
            }
        }
        // Des morceaux déplacés, doublés, retirés.
        for _ in 0..500 {
            let from = dice.next(text.len());
            let to = from + dice.next((text.len() - from).min(60));
            let place = dice.next(text.len());
            check(&[&text[..place], &text[from..to], &text[place..]].concat());
            check(&[&text[..from], &text[to..]].concat());
        }
    }
    assert!(
        opened > 100 && refused > 100,
        "{opened} ouverts, {refused} refusés"
    );
}

#[test]
fn un_json_profond_ou_enorme_est_refuse_sans_deborder() {
    let deep = |open: &str, close: &str, count: usize| {
        format!(r#"{{"x":{}0{}}}"#, open.repeat(count), close.repeat(count))
    };
    assert_eq!(code(open_text(&deep("[", "]", 100))), "");
    assert_eq!(code(open_text(&deep("[", "]", 200_000))), "FMT-014");
    assert_eq!(code(open_text(&deep(r#"{"a":"#, "}", 200_000))), "FMT-014");
    let many: Vec<String> = (0..10_001).map(|rank| format!(r#""k{rank}":0"#)).collect();
    assert_eq!(code(open_text(&format!("{{{}}}", many[1..].join(",")))), "");
    assert_eq!(code(open_text(&format!("{{{}}}", many.join(",")))), "FMT-012");
}
