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
    assert_eq!(
        after(|parts| parts.push(Part::stored("NOTES.Txt", b"autre"))),
        "FMT-007"
    );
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

/// Les mêmes pièges que pour `.vsdx`.
#[test]
fn chaque_archive_piegee_de_la_liste_est_refusee() {
    let faults = include_str!("../../../../testdata/archives/pieges.txt").lines();
    let mut count = 0;
    for fault in faults.filter(|line| !line.is_empty() && !line.starts_with('#')) {
        let (kind, value) = fault.split_once(' ').unwrap_or((fault, ""));
        let number = || value.parse::<i64>().unwrap();
        let mut parts = parts();
        if kind == "cachee" {
            let hidden = Part::stored("b", b"b");
            let carrier = Part::stored("a", &hidden.local());
            let (first, second) = (carrier.central(0), hidden.central(30 + 1));
            let (mut body, mut directory) = (carrier.local(), [first, second].concat());
            for part in &parts {
                directory.extend(part.central(body.len()));
                body.extend(part.local());
            }
            let end = end(parts.len() + 2, directory.len(), body.len());
            assert_eq!(
                code(kyf_format::read(&[body, directory, end].concat())),
                "FMT-008"
            );
            count += 1;
            continue;
        }
        let own = &mut parts[3];
        let named = |name: &str| Some(Part::stored(name, b"x"));
        let more = match kind {
            "nom" => named(value),
            "long" => named(&"x".repeat(number() as usize)),
            "signe" => named(&format!("a{}b", char::from(number() as u8))),
            "double" => named("NOTES.TXT"),
            "marque" => {
                own.flags = number() as u16;
                None
            }
            "methode" => {
                own.method = number() as u16;
                None
            }
            "controle" => {
                own.crc ^= 1;
                None
            }
            "taille" => {
                own.size = own.size.checked_add_signed(number() as i32).unwrap();
                None
            }
            "zip64" => {
                own.size = u32::MAX;
                None
            }
            other => panic!("piège inconnu : {other}"),
        };
        parts.extend(more);
        assert_ne!(code(kyf_format::read(&pack(&parts))), "", "{fault}");
        count += 1;
    }
    assert!(count > 20);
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
                    assert_eq!(kyf_format::read(&rewrite(&read)).unwrap(), said(&read));
                }
                Err(error) => {
                    refused += 1;
                    assert!(!error.to_string().is_empty());
                }
            }
        };
        // Chaque place d'un petit document ; une sur quelques-unes d'un grand, pour que l'essai reste court.
        let step = 1 + text.len() / 4_000;
        for at in (dice.next(step)..text.len()).step_by(step) {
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

/// Les quatre noms de kyfTopo ne s'écrivent que d'une façon : gardée comme inconnue, une copie de reprise mal nommée ferait passer
/// son chemin dans le fichier de l'utilisateur.
#[test]
fn un_nom_reserve_s_ecrit_exactement() {
    for name in [
        "Recovery.json",
        "RECOVERY.JSON",
        "Mimetype",
        "manifest.Json",
        "Document.json",
        "recovery.json/",
        "recovery.json/a",
        "MANIFEST.json/a",
    ] {
        let more = Part::stored(name, if name.ends_with('/') { b"" } else { b"C:\\secret" });
        // En plus du vrai nom, puis sans lui.
        assert_eq!(after(|parts| parts.push(more.clone())), "FMT-006", "{name}");
        let is_same = |part: &Part| name.as_bytes().eq_ignore_ascii_case(&part.name);
        assert_eq!(
            after(|parts| {
                parts.retain(|part| !is_same(part));
                parts.push(more.clone());
            }),
            "FMT-006",
            "{name}"
        );
    }
}

/// Deux noms que Windows, macOS ou un œil confondraient : un nom d'entrée est en ASCII, sans fin trompeuse.
#[test]
fn un_nom_equivalent_a_un_autre_est_refuse() {
    for name in [
        "document.json.",
        "document.json ",
        "manifest.json. .",
        "images./a",
        "images /a",
        "images/...",
        "é",
        "e\u{301}",
        "\u{17f}",
        "doc\u{200b}ument.json",
        "\u{202e}nosj",
        "a\u{a0}",
        "a\u{7f}",
        "CON",
        "nul.txt",
        "images/Aux",
        "com1 .png",
        "LPT9.a.b",
        "conin$",
        "CONOUT$.txt",
    ] {
        assert_eq!(
            after(|parts| parts.push(Part::stored(name, b"x"))),
            "FMT-006",
            "{name:?}"
        );
    }
    for name in [
        "console.txt",
        "com10",
        "com",
        "nul_.txt",
        "a.con",
        "images/a b+(1)~$#.png",
        ".a",
        "~",
    ] {
        assert_eq!(
            after(|parts| parts.push(Part::stored(name, b"x"))),
            "",
            "{name:?}"
        );
    }
}

/// Un ZIP dit certaines choses deux fois. Un autre lecteur croirait peut-être l'autre.
#[test]
fn une_archive_qui_se_contredit_est_refusee() {
    let good = pack(&parts());
    let end = good.len() - 22;
    let directory = usize::from(u16::from_le_bytes([good[end + 16], good[end + 17]]));
    let with = |changes: &[(usize, u8)]| {
        let mut bytes = good.clone();
        for (at, value) in changes {
            bytes[*at] = *value;
        }
        code(kyf_format::read(&bytes))
    };
    assert_eq!(with(&[]), "");
    // Un commentaire annoncé, qui n'est pas là ; puis un vrai.
    assert_eq!(with(&[(end + 20, 7)]), "FMT-003");
    assert_eq!(with(&[(end + 21, 1)]), "FMT-003");
    let mut commented = [&good[..], b"rien"].concat();
    commented[end + 20] = 4;
    assert_eq!(code(kyf_format::read(&commented)), "FMT-003");
    // Une entrée sur un autre volume.
    assert_eq!(with(&[(directory + 34, 9)]), "FMT-005");
    assert_eq!(with(&[(directory + 35, 1)]), "FMT-005");
    // Un dossier qui porte des données.
    let mut folder = Part::stored("images/", b"secret");
    (folder.size, folder.crc) = (0, 0);
    assert_eq!(after(|parts| parts.push(folder.clone())), "FMT-003");
    folder.method = 8;
    assert_eq!(after(|parts| parts.push(folder.clone())), "FMT-003");
    let mut folder = Part::stored("images/", b"");
    folder.crc = 5;
    assert_eq!(after(|parts| parts.push(folder)), "FMT-003");
}

#[test]
fn l_annonce_qui_suit_les_donnees_dit_la_meme_chose() {
    let mut part = Part::deflated("document.json", br#"{"title":"Essai"}"#);
    part.flags = 1 << 3;
    let own = [part.crc, part.data.len() as u32, part.size];
    let read = |head: [u32; 3], tail: &[u8]| {
        let (first, second) = (parts()[0].clone(), parts()[1].clone());
        let before = [first.local(), second.local()].concat();
        let mut local = part.local();
        for (rank, value) in head.iter().enumerate() {
            local[14 + 4 * rank..18 + 4 * rank].copy_from_slice(&value.to_le_bytes());
        }
        let body = [&before[..], &local, tail].concat();
        let directory = [
            first.central(0),
            second.central(first.local().len()),
            part.central(before.len()),
        ];
        let directory = directory.concat();
        let end = end(3, directory.len(), body.len());
        code(kyf_format::read(&[body, directory, end].concat()))
    };
    let tail = |signed: bool, sizes: [u32; 3]| {
        let sizes = sizes.map(u32::to_le_bytes).concat();
        [if signed { &b"PK\x07\x08"[..] } else { b"" }, &sizes].concat()
    };
    for signed in [false, true] {
        for head in [[0; 3], own] {
            assert_eq!(read(head, &tail(signed, own)), "");
        }
        for rank in 0..3 {
            let mut wrong = own;
            wrong[rank] += 1;
            assert_eq!(read([0; 3], &tail(signed, wrong)), "FMT-003");
            assert_eq!(read(wrong, &tail(signed, own)), "FMT-003");
        }
        assert_eq!(read([0; 3], &tail(signed, [0; 3])), "FMT-003");
    }
    assert_eq!(read([0; 3], b""), "FMT-003");
}
