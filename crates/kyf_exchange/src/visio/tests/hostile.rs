//! Fichiers piégés, abîmés ou démesurés.

use super::*;
use std::time::{Duration, Instant};

/// Le temps laissé à un fichier démesuré. L'import en a vingt secondes ; les essais ne sont pas compilés pour aller vite.
fn within_bounds<T>(name: &str, work: impl FnOnce() -> T) -> T {
    let start = Instant::now();
    let done = work();
    let spent = start.elapsed();
    println!("{name} : {spent:?}");
    assert!(spent < Duration::from_secs(20), "{name} : {spent:?}");
    done
}

#[test]
fn un_fichier_avec_des_macros_est_refuse() {
    let types = SIEGE[0].1;
    for (from, to) in [
        ("drawing.main+xml", "drawing.macroEnabled.main+xml"),
        ("drawing.main+xml", "stencil.macroEnabled.main+xml"),
        ("drawing.main+xml", "template.macroEnabled.main+xml"),
        ("image/x-emf", "application/vnd.ms-office.vbaProject"),
    ] {
        let error = read(&with(&[(TYPES, &types.replace(from, to))])).unwrap_err();
        assert_eq!(error.code(), "XCH-017", "{to}");
        assert!(error.to_string().contains("Enregistrer sous"));
    }
    // Un .vsdx ordinaire qui cache un projet VBA.
    for name in ["visio/vbaProject.bin", "autre/VBAPROJECT.BIN"] {
        assert_eq!(code(&with(&[(name, "x")])), "XCH-017", "{name}");
    }
}

#[test]
fn ce_qui_n_est_pas_un_vsdx_est_dit() {
    let types = SIEGE[0].1;
    for kind in ["stencil", "template"] {
        let types = types.replace("drawing.main", &format!("{kind}.main"));
        assert_eq!(code(&with(&[(TYPES, &types)])), "XCH-018");
    }
    let word = types.replace("vnd.ms-visio.drawing", "vnd.openxmlformats-officedocument");
    assert_eq!(code(&with(&[(TYPES, &word)])), "XCH-015");
    let old = [0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1, 0, 0];
    assert_eq!(code(&old), "XCH-016");
    assert!(read(&old).unwrap_err().to_string().contains("Enregistrer sous"));
    assert_eq!(code(b"<?xml version='1.0'?><VisioDocument/>"), "XCH-016");
    for bytes in [&b""[..], b"P", b"texte", b"<mxfile/>", b"\xff\xfe"] {
        assert_eq!(code(bytes), "XCH-015");
    }
    assert_eq!(code(b"PK"), "XCH-019");
    assert_eq!(code(&zip(&[])), "XCH-015");
    assert_eq!(code(&vec![b'P'; MAX_BYTES + 1]), "XCH-001");
}

#[test]
fn une_archive_trompeuse_est_refusee() {
    let changed = |change: &dyn Fn(&mut Vec<Part>)| {
        let mut parts = packed(&SIEGE);
        change(&mut parts);
        read(&zip(&parts)).map(|_| ()).map_err(|error| error.code())
    };
    let added = |name: &str| changed(&|parts| parts.push(Part::new(name, b"", false)));
    assert_eq!(changed(&|_| {}), Ok(()));
    assert_eq!(added("visio/media/image1.emf"), Ok(()));
    // Des noms qui sortiraient de leur dossier, puis un nom déjà pris.
    for name in [
        "../x",
        "a/../../x",
        "/x",
        "C:/x",
        "\\\\serveur\\x",
        "a:b",
        "a\0b",
        "./x",
    ] {
        assert_eq!(added(name), Err("XCH-021"), "{name}");
    }
    assert_eq!(added("VISIO/Document.xml"), Err("XCH-021"));
    // Le sommaire et l'entrée ne disent pas le même nom.
    let renamed = |parts: &mut Vec<Part>| parts[2].local_name = b"visio/document.xmk".to_vec();
    assert_eq!(changed(&renamed), Err("XCH-021"));
    // Une entrée avalée par une autre.
    let swallowed = |parts: &mut Vec<Part>| {
        let inner = zip(&[Part::new("b.xml", b"b", false)]);
        parts.insert(0, Part::new("a.xml", &inner, false));
        let mut twin = Part::new("b.xml", b"b", false);
        twin.start = Some(35);
        parts.push(twin);
    };
    assert_eq!(changed(&swallowed), Err("XCH-021"));
    assert_eq!(changed(&|parts| parts[2].flags = 1), Err("XCH-020"));
    assert_eq!(changed(&|parts| parts[2].method = 12), Err("XCH-020"));
    assert_eq!(changed(&|parts| parts[2].crc ^= 1), Err("XCH-019"));
    assert_eq!(changed(&|parts| parts[2].size -= 1), Err("XCH-019"));
    assert_eq!(changed(&|parts| parts[2].start = Some(5)), Err("XCH-019"));
    let many = |parts: &mut Vec<Part>| {
        parts.extend((0..10_000).map(|rank| Part::new(&format!("a{rank}"), b"", false)));
    };
    assert_eq!(changed(&many), Err("XCH-008"));
    // Chaque fichier dont la lecture dépend peut manquer : jamais une panique.
    for (rank, (name, _)) in SIEGE.iter().enumerate() {
        let missing = changed(&|parts| drop(parts.remove(rank)));
        let is_known = ["XCH-010", "XCH-015", "XCH-019"].map(Err).contains(&missing);
        assert!(is_known || missing == Ok(()), "{name} : {missing:?}");
    }
}

/// Les mêmes pièges que pour `.kyftopo`.
#[test]
fn chaque_archive_piegee_de_la_liste_est_refusee() {
    let faults = include_str!("../../../../../testdata/archives/pieges.txt").lines();
    let faults = faults.filter(|line| !line.is_empty() && !line.starts_with('#'));
    let mut count = 0;
    for fault in faults {
        let (kind, value) = fault.split_once(' ').unwrap_or((fault, ""));
        let number = || value.parse::<i64>().unwrap();
        let mut parts = packed(&SIEGE);
        let own = &mut parts[2];
        let named = |name: &str| Some(Part::new(name, b"x", false));
        let more = match kind {
            "nom" => named(value),
            "long" => named(&"x".repeat(number() as usize)),
            "signe" => named(&format!("a{}b", char::from(number() as u8))),
            "double" => named("VISIO/DOCUMENT.XML"),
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
            "cachee" => {
                let inner = zip(&[Part::new("b", b"b", false)]);
                parts.insert(0, Part::new("a", &inner, false));
                let mut hidden = Part::new("b", b"b", false);
                hidden.start = Some(31);
                Some(hidden)
            }
            other => panic!("piège inconnu : {other}"),
        };
        parts.extend(more);
        assert!(read(&zip(&parts)).is_err(), "{fault}");
        count += 1;
    }
    assert!(count > 20 && read(&zip(&packed(&SIEGE))).is_ok());
}

/// Un identifiant se recopie, ou se cherche, pour chaque forme qui le cite : il a une taille.
#[test]
fn un_identifiant_demesure_est_refuse() {
    let long = "9".repeat(201);
    let fits = "9".repeat(200);
    let inner = shape(2, SWITCH, 1.0, 2.0, "A", "");
    let group = |id: &str| {
        format!("<Shapes><Shape ID=\"{id}\" Type=\"Group\"><Shapes>{inner}</Shapes></Shape></Shapes>")
    };
    let style = |id: &str| format!("<Shapes><Shape ID=\"1\" LineStyle=\"{id}\"/></Shapes>");
    let glued =
        |id: &str| format!("<Shapes/><Connects><Connect FromSheet=\"1\" ToSheet=\"{id}\"/></Connects>");
    let pages = |id: &str| {
        [
            ("groupe", group(id)),
            ("style", style(id)),
            ("collage", glued(id)),
        ]
    };
    for (name, page) in pages(&fits) {
        assert!(read(&drawing("", &page)).is_ok(), "{name}");
    }
    for (name, page) in pages(&long) {
        assert_eq!(code(&drawing("", &page)), "XCH-008", "{name}");
    }
    // Le nom d'un fichier de l'archive : chaque maître peut citer le même.
    let named = |name: &str| code_or_ok(&with(&[(name, "x")]));
    assert_eq!(named(&fits), "");
    assert_eq!(named(&long), "XCH-008");
    let (list, masters) = SIEGE[4];
    assert_eq!(
        code(&with(&[(
            list,
            &masters.replace("ID=\"2\"", &format!("ID=\"{long}\""))
        )])),
        "XCH-008"
    );
}

fn code_or_ok(bytes: &[u8]) -> &'static str {
    read(bytes).map_or_else(|error| error.code(), |_| "")
}

/// Mettre une page à plat peut être long : l'arrêt se demande aussi pendant ce temps.
#[test]
fn l_arret_s_entend_pendant_la_mise_a_plat() {
    let shapes: Vec<String> = (1..=5_000)
        .map(|id| shape(id, SWITCH, id as f64, 5.0, "A", ""))
        .collect();
    let bytes = drawing("", &page(&shapes, &[]));
    let mut calls = 0;
    // Le premier appel précède la page.
    let stopped = read_with(&bytes, |_| {
        calls += 1;
        calls < 3
    });
    assert_eq!(stopped.map(|_| ()).unwrap_err().code(), "XCH-013");
    assert_eq!(calls, 3);
}

/// Une ligne coûte bien plus que son texte : celles d'un maître, recopiées dans chaque forme, sont comptées.
#[test]
fn un_texte_de_maitre_aux_lignes_sans_nombre_est_refuse() {
    let heavy = |lines: usize| {
        let text = "a\n".repeat(lines);
        let master = format!(
            "<MasterContents><Shapes><Shape ID=\"5\"><Text>{text}</Text></Shape></Shapes></MasterContents>"
        );
        let shapes: Vec<String> = (1..=100)
            .map(|id| format!("<Shape ID=\"{id}\" Master=\"2\"/>"))
            .collect();
        let page = format!(
            "<PageContents><Shapes>{}</Shapes></PageContents>",
            shapes.concat()
        );
        with(&[(SIEGE[6].0, &master), (PAGE, &page)])
    };
    assert_eq!(code_or_ok(&heavy(100)), "");
    // Deux millions de lignes pour 40 Ko de texte.
    let heavy = heavy(20_000);
    assert_eq!(code_or_ok(&heavy), "XCH-008");
    // L'arrêt s'entend d'après le travail fait, pas d'après le nombre de formes.
    let mut calls = 0;
    let stopped = read_with(&heavy, |_| {
        calls += 1;
        calls < 4
    });
    assert_eq!(stopped.map(|_| ()).unwrap_err().code(), "XCH-013");
}

/// Un projet VBA dont rien ne dit le nom ni le type : le lien qui y mène le trahit.
#[test]
fn un_lien_vers_un_projet_vba_suffit_a_refuser() {
    let (name, links) = SIEGE[3];
    for kind in ["vbaProject", "VBAPROJECT", "wordVbaProjectSignature"] {
        for target in ["code.bin", "absent.bin", "pages/pages.xml"] {
            let link = format!(
                "<Relationship Id=\"v\" Type=\"http://schemas.microsoft.com/office/2006/relationships/{kind}\" Target=\"{target}\"/>"
            );
            let links = links.replace("</Relationships>", &(link + "</Relationships>"));
            let bytes = with(&[(name, &links), ("visio/code.bin", "x")]);
            assert_eq!(code(&bytes), "XCH-017", "{kind}, {target}");
        }
    }
}

/// Les octets qui sortent sont comptés un à un : la taille annoncée ne sert qu'à refuser.
#[test]
fn une_bombe_s_arrete_vite() {
    let spaces = " ".repeat(31 * 1024 * 1024);
    let bomb = format!("<PageContents>{spaces}</PageContents>");
    within_bounds("bombe", || {
        assert_eq!(code(&with(&[(PAGE, &bomb)])), "XCH-011");
        let mut parts = packed(&SIEGE);
        parts[13] = Part::new(PAGE, bomb.as_bytes(), true);
        parts[13].size = 10;
        assert_eq!(code(&zip(&parts)), "XCH-011");
    });
    // Une archive dans l'archive reste un nom.
    let inner = with(&[("visio/embeddings/a.vsdx", "PK\u{3}\u{4}")]);
    assert!(read(&inner).is_ok());
}

#[test]
fn un_xml_piege_est_refuse() {
    for doctype in [
        "<!DOCTYPE a>",
        "<!DOCTYPE a SYSTEM \"file:///c:/windows/win.ini\">",
        "<!DOCTYPE a [<!ENTITY b \"bb\"><!ENTITY c \"&b;&b;\">]>",
    ] {
        for name in [TYPES, "_rels/.rels", "visio/document.xml", PAGE] {
            let bytes = with(&[(name, &format!("{doctype}<a/>"))]);
            assert_eq!(code(&bytes), "XCH-007", "{name}");
        }
    }
    let groups = |depth: usize| {
        let open = "<Shapes><Shape ID=\"1\" Type=\"Group\">".repeat(depth);
        let close = "</Shape></Shapes>".repeat(depth);
        with(&[(PAGE, &format!("<PageContents>{open}{close}</PageContents>"))])
    };
    assert_eq!(code(&groups(70)), "XCH-008");
    assert!(read(&groups(60)).is_ok());
    let many = format!("<a>{}</a>", "<b/>".repeat(400_001));
    let mut parts = packed(&SIEGE);
    // Rangé tel quel : compressé, il serait refusé plus tôt, comme une bombe.
    parts[13] = Part::new(PAGE, many.as_bytes(), false);
    assert_eq!(code(&zip(&parts)), "XCH-008");
    // Une erreur ne cite rien du fichier.
    let error = read(&with(&[(PAGE, "<a>&TEMOIN;</a>")])).unwrap_err();
    assert_eq!(error.code(), "XCH-002");
    assert!(!format!("{error} {error:?}").contains("TEMOIN"));
}

/// Un maître se recopie dans chaque forme : un petit fichier ne doit pas en faire un énorme.
#[test]
fn un_maitre_lourd_recopie_partout_est_refuse() {
    let master = |inside: &str| {
        let shape = format!("<Shapes><Shape ID=\"5\" Type=\"Shape\">{inside}</Shape></Shapes>");
        format!("<MasterContents>{shape}</MasterContents>")
    };
    let read_with_master = |inside: &str, count: usize, one: &str| {
        let shapes: String = (1..=count)
            .map(|id| one.replace("ID=\"\"", &format!("ID=\"{id}\"")))
            .collect();
        let page = format!("<PageContents><Shapes>{shapes}</Shapes></PageContents>");
        let bytes = with(&[(SIEGE[6].0, &master(inside)), (PAGE, &page)]);
        read(&bytes).map(|_| ()).map_err(|error| error.code())
    };
    let plain = "<Shape ID=\"\" Master=\"2\"/>";
    // Compressé, un texte qui se répète passerait pour une bombe : ces mots ne se ressemblent pas.
    let words: String = (0..20_000).map(|rank| format!("{} ", rank * 7_919)).collect();
    let text = format!("<Text>{words}</Text>");
    let line = cells(&[("BeginX", 0.0), ("BeginY", 0.0), ("EndX", 1.0), ("EndY", 1.0)]);
    let rows: Vec<_> = (0..20_000).map(|rank| ("LineTo", f64::from(rank), 0.5)).collect();
    let route = line.clone() + &trace(&rows);
    let sections = "<Section N=\"Geometry\" IX=\"0\"/>".to_owned();
    let sections: String = (0..5_000)
        .map(|rank| sections.replace("0", &rank.to_string()))
        .collect();
    for (name, inside) in [("texte", text), ("tracé", route), ("tracés", line + &sections)] {
        within_bounds(name, || {
            assert_eq!(read_with_master(&inside, 1_000, plain), Err("XCH-008"), "{name}");
            assert_eq!(read_with_master(&inside, 1, plain), Ok(()), "{name}");
        });
    }
}

#[test]
fn un_lien_vers_l_exterieur_n_est_jamais_suivi() {
    let ear = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    ear.set_nonblocking(true).unwrap();
    let port = ear.local_addr().unwrap().port();
    let (name, links) = SIEGE[12];
    for target in [
        format!("Target=\"http://127.0.0.1:{port}/page1.xml\" TargetMode=\"External\""),
        format!("Target=\"http://127.0.0.1:{port}/page1.xml\""),
        "Target=\"../../../../windows/win.ini\"".to_owned(),
        "Target=\"file:///c:/windows/win.ini\"".to_owned(),
    ] {
        let links = links.replace("Target=\"page1.xml\"", &target);
        assert_eq!(code(&with(&[(name, &links)])), "XCH-010", "{target}");
    }
    assert!(ear.accept().is_err());
}

#[test]
fn ce_qui_tourne_en_rond_s_arrete() {
    // Un maître qui se cite lui-même, puis deux styles qui se suivent sans fin.
    let (name, master) = SIEGE[6];
    let master = master.replace("<Shape ID=\"5\"", "<Shape ID=\"5\" Master=\"2\"");
    assert!(read(&with(&[(name, &master)])).is_ok());
    let styles = "<VisioDocument><StyleSheets><StyleSheet ID=\"0\" LineStyle=\"1\" FillStyle=\"1\"/>\
                  <StyleSheet ID=\"1\" LineStyle=\"0\" FillStyle=\"0\"/></StyleSheets></VisioDocument>";
    assert!(read(&with(&[("visio/document.xml", styles)])).is_ok());
    // Une forme deux fois, un câble collé à lui-même.
    let twice = shape(1, SWITCH, 2.0, 5.0, "A", "");
    let own = cable(3, [2.0, 5.0], [2.0, 5.0], "");
    let page = read_page(&[twice.clone(), twice, own], &[glue(3, 3, 3)]);
    assert_eq!(page.document.devices().len(), 2);
    assert_eq!(page.report.count(Reason::CableToDrawing), 1);
}

#[test]
fn un_nombre_impossible_ne_casse_rien() {
    for value in ["NaN", "inf", "-1e308", "1e400", "abc", &"9".repeat(400)] {
        let cell = |name: &str| format!("<Cell N=\"{name}\" V=\"{value}\"/>");
        let place: String = ["PinX", "Width", "LocPinY", "Angle"].map(cell).concat();
        let bad = format!("<Shape ID=\"1\" Type=\"Group\" Master=\"3\">{place}<Text>A</Text></Shape>");
        let row = format!(
            "<Section N=\"Geometry\" IX=\"0\"><Row T=\"LineTo\" IX=\"2\">{}</Row></Section>",
            cell("X")
        );
        let shapes = [
            bad,
            shape(2, SWITCH, 5.0, 5.0, "B", ""),
            cable(3, [1.0, 1.0], [5.0, 5.0], &row),
        ];
        let settings = cell("PageHeight") + &cell("DrawingScale");
        let page = one(&drawing(&settings, &page(&shapes, &[glue(3, 1, 2)])));
        assert_eq!(page.document.devices().len(), 2, "{value}");
        assert!(page.report.count(Reason::MovedObject) >= 1, "{value}");
        for device in page.document.devices() {
            assert!(device.position.x.is_finite() && device.position.y.is_finite());
        }
    }
}

/// Un octet changé ou une fin coupée : une erreur ou un schéma, jamais une panique.
#[test]
fn un_fichier_abime_au_hasard_ne_fait_jamais_paniquer() {
    let mut seed = 7_u64;
    let mut below = |count: usize| {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((seed >> 33) % count as u64) as usize
    };
    let stored = SIEGE.map(|(name, text)| Part::new(name, text.as_bytes(), false));
    let whole = zip(&stored);
    let mut read_well = 0;
    for _ in 0..1_500 {
        let mut bytes = whole.clone();
        for _ in 0..1 + below(3) {
            let at = below(bytes.len());
            bytes[at] = below(256) as u8;
        }
        if below(4) == 0 {
            bytes.truncate(below(bytes.len()));
        }
        let _ = read(&bytes);
        // Le même dégât dans une archive juste : c'est la lecture du XML qui le voit.
        let (name, text) = SIEGE[2 + below(SIEGE.len() - 2)];
        let mut text: Vec<char> = text.chars().collect();
        for _ in 0..1 + below(4) {
            let (at, from) = (below(text.len()), below(text.len()));
            text[at] = text[from];
        }
        let text: String = text.into_iter().collect();
        read_well += usize::from(read(&with(&[(name, &text)])).is_ok());
    }
    // Sans quoi l'essai ne passerait jamais le lecteur de XML.
    assert!(read_well > 100, "{read_well}");
}

#[test]
fn dix_mille_formes_se_lisent_vite_et_s_arretent() {
    let place = |rank: usize| [(rank % 100) as f64 * 2.0, (rank / 100) as f64 * 2.0];
    let device = |rank: usize| {
        let [x, y] = place(rank);
        shape(rank + 1, SWITCH, x, y, &format!("SW-{rank}"), "")
    };
    let mut shapes: Vec<String> = (0..10_000).map(device).collect();
    let mut glues = Vec::new();
    for rank in 1..10_000 {
        shapes.push(cable(20_000 + rank, place(rank - 1), place(rank), ""));
        glues.push(glue(20_000 + rank, rank, rank + 1));
    }
    let bytes = drawing("", &page(&shapes, &glues));
    let page = within_bounds("dix mille formes", || one(&bytes));
    let count = (page.document.devices().len(), page.document.links().len());
    assert_eq!(count, (10_000, 9_999));
    let stopped = read_with(&bytes, |_| false).map(|_| ()).unwrap_err();
    assert_eq!(stopped.code(), "XCH-013");
}
