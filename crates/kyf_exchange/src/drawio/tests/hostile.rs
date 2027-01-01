//! Fichiers piégés, abîmés ou démesurés.

use super::*;
use base64::Engine;
use std::fmt::Write;
use std::io::Write as _;
use std::time::{Duration, Instant};

fn pack(text: &str) -> String {
    let mut packer = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
    packer.write_all(text.as_bytes()).unwrap();
    base64::engine::general_purpose::STANDARD.encode(packer.finish().unwrap())
}

fn file(pages: &[String]) -> String {
    let pages: String = pages
        .iter()
        .map(|page| format!("<diagram>{page}</diagram>"))
        .collect();
    format!("<mxfile>{pages}</mxfile>")
}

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
fn aucune_entite_ne_se_definit() {
    let body = model(&shape("a", "x", SWITCH, 0, 0));
    for doctype in [
        "<!DOCTYPE mxfile>",
        r#"<!DOCTYPE a SYSTEM "file:///c:/windows/win.ini">"#,
        r#"<!DOCTYPE a [<!ENTITY b SYSTEM "http://127.0.0.1/x">]>"#,
        r#"<!DOCTYPE a [<!ENTITY b "bb"><!ENTITY c "&b;&b;&b;">]>"#,
    ] {
        assert_eq!(code(&format!("{doctype}{body}")), "XCH-007");
        assert_eq!(code(&file(&[pack(&format!("{doctype}{body}"))])), "XCH-007");
    }
    assert_eq!(code(&body.replace(r#"value="x""#, r#"value="&b;""#)), "XCH-002");
}

#[test]
fn un_fichier_demesure_est_refuse_vite() {
    let deep = |levels: usize| format!("{}{}", "<a>".repeat(levels), "</a>".repeat(levels));
    let bomb = |size: usize| file(&[pack(&model(&" ".repeat(size)))]);
    within_bounds("fichiers démesurés", || {
        assert_eq!(code(&model(&deep(100_000))), "XCH-008");
        assert_eq!(code(&model(&"<a/>".repeat(400_001))), "XCH-008");
        let many: String = (0..300).fold(String::new(), |mut text, rank| {
            let _ = write!(text, " a{rank}=\"\"");
            text
        });
        assert_eq!(code(&model(&format!("<a{many}/>"))), "XCH-008");
        let long = format!("<a b=\"{}\"/>", "x".repeat(1_100_000));
        assert_eq!(code(&model(&long)), "XCH-008");
        assert_eq!(code(&bomb(20_000_000)), "XCH-011");
        assert_eq!(code(&bomb(40_000_000)), "XCH-011");
        assert_eq!(code(&file(&vec![String::new(); MAX_PAGES + 1])), "XCH-009");
        assert!(read(file(&vec![String::new(); MAX_PAGES]).as_bytes()).is_ok());
        let heavy = format!("<mxfile>{}</mxfile>", " ".repeat(MAX_BYTES));
        assert_eq!(code(&heavy), "XCH-001");
    });
}

#[test]
fn trop_d_objets_est_refuse_toutes_pages_reunies() {
    let half: String = (0..10_001)
        .map(|rank| shape(&format!("s{rank}"), "", SWITCH, rank * 80, 0))
        .collect();
    let one = read(file(&[model(&half)]).as_bytes()).unwrap();
    assert_eq!(one.taken().devices, 10_001);
    assert_eq!(code(&file(&[model(&half), model(&half)])), "XCH-005");
    let mut cables = [shape("a", "", SWITCH, 0, 0), shape("b", "", SWITCH, 200, 0)].concat();
    for rank in 0..=20_000 {
        cables.push_str(&cable(&format!("c{rank}"), "a", "b", "", LINE));
    }
    assert_eq!(code(&model(&cables)), "XCH-005");
}

#[test]
fn des_parents_en_rond_et_des_nombres_fous_ne_genent_pas() {
    let page = page_of(&[
        inside("a", "b", "A", SWITCH, [0, 0, 60, 60]),
        inside("b", "a", "B", SWITCH, [0, 0, 60, 60]),
        inside("c", "c", "C", SWITCH, [0, 0, 60, 60]),
        inside("d", "a", "D", SWITCH, [0, 0, 60, 60]),
        inside("e", "absent", "E", SWITCH, [0, 0, 60, 60]),
        cable("l", "a", "e", "", LINE),
    ]);
    assert_eq!(summary(&page), ["switch E -"]);
    assert_eq!(
        reasons(&page),
        [(Reason::LostShape, 4), (Reason::CableToDrawing, 1)]
    );

    for x in ["NaN", "inf", "-1e999", "1e30", "zut", "", "123456789"] {
        let wrong = shape("a", "A", SWITCH, 0, 0).replace(r#"x="0""#, &format!(r#"x="{x}""#));
        let page = page_of(&[wrong]);
        assert_eq!(reasons(&page), [(Reason::MovedObject, 1)], "{x}");
        let x = page.document.devices()[0].position.x;
        assert!(x.abs() <= kyf_model::MAX_COORDINATE);
    }
}

#[test]
fn trop_de_points_se_coupe_et_se_dit() {
    let route: String = (0..100).map(|x| format!(r#"<mxPoint x="{x}" y="9"/>"#)).collect();
    let route = format!(r#"<Array as="points">{route}</Array>"#);
    let page = page_of(&[
        shape("a", "A", SWITCH, 0, 0),
        shape("b", "B", SWITCH, 200, 0),
        routed("c", "a", "b", "", LINE, &route),
    ]);
    assert_eq!(page.document.links()[0].waypoints.len(), 64);
    assert_eq!(reasons(&page), [(Reason::ShortenedRoute, 1)]);
}

/// Un tirage simple, toujours le même pour une même graine.
struct Random(u64);

impl Random {
    fn below(&mut self, count: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((mixed ^ (mixed >> 31)) % count as u64) as usize
    }

    fn one<'a>(&mut self, among: &[&'a str]) -> &'a str {
        among[self.below(among.len())]
    }
}

#[test]
fn un_fichier_abime_au_hasard_ne_fait_jamais_planter() {
    let mut random = Random(31);
    let (mut read_well, mut refused) = (0, 0);
    let bits = [
        "<", ">", "\"", "&", "&#10;", "1", "0", "-", "NaN", "1e9", "%", ";", "=", "é", "\u{0}", "]]>",
        "<!--", "source", "parent",
    ];
    for round in 0..3_000 {
        let source = [SIEGE, PACKED, BARE][round % 3];
        let mut bytes = source.as_bytes().to_vec();
        for _ in 0..=random.below(4) {
            if bytes.is_empty() {
                break;
            }
            let at = random.below(bytes.len());
            let end = (at + random.below(40)).min(bytes.len());
            match random.below(4) {
                0 => bytes[at] = random.below(256) as u8,
                1 => drop(bytes.drain(at..end)),
                2 => bytes.truncate(at.max(1)),
                _ => drop(bytes.splice(at..end, random.one(&bits).bytes())),
            }
        }
        match read(&bytes) {
            Ok(_) => read_well += 1,
            Err(error) => {
                refused += 1;
                assert!(error.to_string().starts_with(error.code()));
            }
        }
    }
    assert!(
        read_well > 100 && refused > 100,
        "{read_well} lus, {refused} refusés"
    );
}

/// Un dessin au hasard : tout est relié à tout, bien ou mal. Chaque texte porte un numéro qui ne sert qu'une fois.
fn scribble(random: &mut Random) -> (String, usize) {
    let styles = [
        SWITCH,
        ROUTER,
        "",
        "rounded=1;",
        "text;",
        "swimlane;",
        "group;",
        "container=1;",
        "line;",
        "shape=cloud;",
        "shape=image;image=data:image/png,A;",
        "shape=mxgraph.aws4.resourceIcon;resIcon=mxgraph.aws4.lambda;",
    ];
    let words = [
        "",
        "",
        "Gi0/",
        "VLAN ",
        "SW-",
        "Bureau ",
        "10.0.0.",
        "Trunk ",
        "VLAN 7 : ",
        "1/0/",
    ];
    let count = 3 + random.below(30);
    let id = |random: &mut Random| match random.below(12) {
        0 => "1".to_owned(),
        1 => "absent".to_owned(),
        _ => format!("x{}", random.below(count)),
    };
    let mut cells = String::new();
    for rank in 0..count {
        let label = format!("{}{}", random.one(&words), 3_000 + rank);
        let label = if random.below(4) == 0 {
            format!("mot{rank}<br>{label}")
        } else {
            label
        };
        let parent = if random.below(3) == 0 {
            id(random)
        } else {
            "1".to_owned()
        };
        let place = [
            random.below(600) as i32,
            random.below(600) as i32,
            60,
            random.below(200) as i32,
        ];
        let style = random.one(&styles);
        cells.push_str(&match random.below(5) {
            0..3 => inside(
                &format!("x{rank}"),
                &parent,
                &label,
                &format!("html=1;{style}"),
                place,
            ),
            3 => cable(&format!("x{rank}"), &id(random), &id(random), &label, LINE),
            _ => beside(
                &format!("x{rank}"),
                &parent,
                &label,
                random.below(21) as f64 / 10.0 - 1.0,
            ),
        });
    }
    (cells, count)
}

#[test]
fn rien_ne_se_perd_sans_etre_dit() {
    let mut random = Random(31);
    for round in 0..4_000 {
        let (cells, count) = scribble(&mut random);
        let page = page_of(std::slice::from_ref(&cells));
        // Tout ce que le schéma et le compte rendu disent.
        let said = format!("{:?} {:?}", page.document, page.report);
        for rank in 0..count {
            let number = (3_000 + rank).to_string();
            assert!(
                said.contains(&number),
                "tour {round} : {number} manque\n{cells}\n{said}"
            );
            let word = format!("mot{rank}");
            if cells.contains(&format!("{word}&lt;")) {
                assert!(
                    said.contains(&word),
                    "tour {round} : {word} manque\n{cells}\n{said}"
                );
            }
        }
        for shape in page.report.unsure() {
            assert!(!shape.devices.is_empty());
        }
    }
}

#[test]
fn vingt_mille_elements_se_lisent_en_temps_borne() {
    let grid = |step: i32| -> String {
        (0..10_000)
            .map(|rank| {
                let (x, y) = (rank % 100 * step, rank / 100 * step);
                shape(&format!("s{rank}"), &format!("SW-{rank}"), SWITCH, x, y)
            })
            .collect()
    };
    let cables: String = (0..10_000)
        .map(|rank| {
            cable(
                &format!("c{rank}"),
                &format!("s{rank}"),
                &format!("s{}", (rank + 1) % 10_000),
                "1G",
                LINE,
            )
        })
        .collect();
    let import = within_bounds("vingt mille éléments", || {
        read(model(&(grid(100) + &cables)).as_bytes()).unwrap()
    });
    assert_eq!((import.taken().devices, import.taken().links), (10_000, 10_000));

    // Des câbles qui ne sont pas collés, sur des formes simples.
    let touching: String = (0..9_999)
        .map(|rank| {
            let (x, y) = (rank % 100 * 100, rank / 100 * 100);
            let (a, b) = (x + 60, (x + 100) % 10_000);
            format!(
                r#"<mxCell id="c{rank}" edge="1" parent="1"><mxGeometry relative="1" as="geometry"><mxPoint x="{a}" y="{y}" as="sourcePoint"/><mxPoint x="{b}" y="{y}" as="targetPoint"/></mxGeometry></mxCell>"#
            )
        })
        .collect();
    let plain = grid(100).replace(SWITCH, "rounded=0;");
    let import = within_bounds("câbles posés", || {
        read(model(&(plain.clone() + &touching)).as_bytes()).unwrap()
    });
    assert!(import.taken().links > 9_000);

    // Tout au même endroit, ou presque.
    let heap = |step| grid(step).replace(SWITCH, "rounded=0;") + &touching.replace("x=\"", "x=\"1");
    for step in [0, 1] {
        let import = within_bounds("tas", || read(model(&heap(step)).as_bytes()).unwrap());
        let taken = import.taken().links;
        assert_eq!(
            taken + import.count(Reason::LooseCable) + import.count(Reason::CableToDrawing),
            9_999
        );
    }

    // Chacun dans le précédent.
    let chain: String = (0..60_000_i32)
        .map(|rank| {
            inside(
                &format!("s{rank}"),
                &format!("s{}", rank + 1),
                "x",
                "rounded=0;",
                [1, 1, 9, 9],
            )
        })
        .collect();
    let import = within_bounds("chaîne de parents", || read(model(&chain).as_bytes()).unwrap());
    let left = import.count(Reason::Zone) + import.count(Reason::Drawing);
    assert_eq!((import.taken().areas, left), (20_000, 40_000));
}

/// Un mot mis partout où un lecteur imprudent irait chercher quelque chose, et une oreille au bout.
#[test]
fn rien_ne_part_et_rien_n_est_repete() {
    let ear = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    ear.set_nonblocking(true).unwrap();
    let url = format!("http://{}/TEMOIN", ear.local_addr().unwrap());
    let cells = [
        shape("a", &format!("SW-1<img src='{url}'><script src='{url}'></script>"), SWITCH, 0, 0),
        shape("b", "Photo", &format!("shape=image;image={url}.png;"), 200, 0),
        shape("d", "Modèle", &format!("shape=stencil({url});fontSource={url};"), 400, 0),
        format!(
            r#"<UserObject id="e" label="SW-2" link="{url}" tooltip="TEMOIN" motdepasse="TEMOIN" ip="TEMOIN"><mxCell style="{SWITCH}" vertex="1" parent="1"/></UserObject>"#
        ),
        cable("c", "a", "e", "", &format!("endArrow=none;startImage={url};")),
        r#"<object id="f" label="" fichier="file:///c:/TEMOIN" partage="\\127.0.0.1\TEMOIN"><mxCell style="shape=image;image=file:///c:/TEMOIN.png;" vertex="1" parent="1"/></object>"#.to_owned(),
    ];
    let body = model(&cells.concat()).replace(
        "<mxGraphModel",
        &format!(r#"<mxGraphModel backgroundImage="{url}""#),
    );
    let import = read(file(&[body]).as_bytes()).unwrap();
    let said = format!("{import:?}");
    let known = said.to_lowercase();
    // Le nom d'une image se montre : c'est ainsi que l'utilisateur la reconnaît. Rien d'autre.
    assert!(!known.contains("temoin"), "{said}");
    assert_eq!(import.count(Reason::Hyperlink), 1);
    assert_eq!(
        texts(&import.split()[0], Reason::Properties)[0],
        "tooltip, motdepasse, ip"
    );
    assert_eq!(ear.accept().unwrap_err().kind(), std::io::ErrorKind::WouldBlock);

    // Et rien, dans ce lecteur, ne sait ouvrir quoi que ce soit.
    for source in [
        include_str!("../../drawio.rs"),
        include_str!("../cells.rs"),
        include_str!("../page.rs"),
        include_str!("../report.rs"),
        include_str!("../shapes.rs"),
        include_str!("../text.rs"),
        include_str!("../xml.rs"),
    ] {
        for word in ["std::net", "std::fs", "std::process", "std::env"] {
            assert!(!source.contains(word), "{word}");
        }
    }
}

#[test]
fn des_formes_toutes_l_une_sur_l_autre_arretent_la_lecture() {
    let cells = [
        shape("a", "A", SWITCH, 10, 10),
        shape("b", "Cadre", "rounded=0;", 0, 0),
    ];
    let text = model(&cells.concat());
    let xml = Budget::default().parse(&text, None).unwrap();
    let read = |compared: usize| {
        let mut left = page::Left::default();
        left.compared = compared;
        let read = page::read(
            xml.root_element(),
            1,
            String::new(),
            &mut left,
            &mut 0,
            &mut || true,
        );
        read.map(|_| left.compared)
    };
    assert_eq!(read(100), Ok(99));
    assert_eq!(read(1).unwrap_err(), ImportError::TooComplex);
}

#[test]
fn des_reperes_ne_multiplient_pas_un_fichier() {
    let quoting = |count: usize, label: &str, name: &str| -> String {
        let cells = (0..count).map(|rank| {
            format!(
                r#"<object id="s{rank}" label="{label}" placeholders="1" nom="{name}"><mxCell style="{SWITCH}" vertex="1" parent="1"/></object>"#
            )
        });
        model(&cells.collect::<String>())
    };
    // Un mégaoctet en donnerait soixante.
    let bomb = quoting(1_000, &"%nom%".repeat(100), &"a".repeat(640));
    within_bounds("repères", || {
        assert_eq!(code(&bomb), "XCH-008");
        // Compressé, quelques kilooctets suffisent.
        let small = file(&[pack(&quoting(200, &"%nom%".repeat(100), &"a".repeat(640)))]);
        assert!(small.len() < 10_000);
        assert_eq!(code(&small), "XCH-008");
    });
    // Le budget vaut pour tout le fichier.
    let part = quoting(100, &"%nom%".repeat(100), &"a".repeat(640));
    assert!(read(file(std::slice::from_ref(&part)).as_bytes()).is_ok());
    assert_eq!(code(&file(&vec![part; 3])), "XCH-008");
    // Un vrai dessin en reste loin.
    let import = read(quoting(20_000, "%nom%&lt;br&gt;%nom%", "SW-COEUR-BATIMENT-A").as_bytes()).unwrap();
    assert_eq!(import.taken().devices, 20_000);
}

#[test]
fn une_forme_sans_identifiant_n_est_le_parent_de_personne() {
    let nameless = shape("", "X", SWITCH, 400, 0).replace(r#" id="""#, "");
    for one in [nameless, shape("", "X", SWITCH, 400, 0)] {
        let page = page_of(&[
            shape("a", "A", SWITCH, 0, 0),
            one,
            shape("b", "B", SWITCH, 200, 0),
            cable("c", "a", "b", "", LINE),
        ]);
        assert_eq!(summary(&page)[..3], ["switch A -", "switch X -", "switch B -"]);
        assert_eq!(page.document.links().len(), 1);
        assert_eq!(page.report.count(Reason::LostShape), 0);
    }
}

#[test]
fn une_erreur_ne_cite_jamais_le_fichier() {
    for body in [
        r#"<a b="&Secret42;"/>"#,
        "<a>&Secret42;</a>",
        r#"<a Secret42="x" Secret42="y"/>"#,
        r#"<Secret42:a/>"#,
        r#"<a xmlns:Secret42="u:x" xmlns:Secret42="u:y"/>"#,
        "<Secret42></Autre>",
        "<a></Secret42>",
    ] {
        let error = read(model(body).as_bytes()).unwrap_err();
        assert_eq!(error.code(), "XCH-002", "{body}");
        let said = format!("{error} {error:?}");
        assert!(!said.contains("Secret42"), "{said}");
        // La sorte d'erreur et sa place restent.
        let ImportError::Unreadable {
            line: 1,
            column,
            detail,
            ..
        } = error
        else {
            panic!("{body} : {error:?}");
        };
        assert!(column > 1 && detail.len() > 5, "{body} : {column}, {detail}");
    }
}

#[test]
fn un_calcul_qui_deborde_s_arrete_aussi_en_livraison() {
    let settings = include_str!("../../../../../Cargo.toml").replace("\r\n", "\n");
    assert!(settings.contains("[profile.release.package.kyf_exchange]\noverflow-checks = true\n"));
}

/// Une ligne coûte bien plus que son texte.
#[test]
fn des_etiquettes_aux_lignes_sans_nombre_sont_refusees() {
    let page = |shapes: usize, label: &str| -> String {
        let shapes = (0..shapes).map(|rank| shape(&format!("s{rank}"), label, "rounded=0;", 0, 0));
        model(&shapes.collect::<String>())
    };
    let lines = "a\n".repeat(170_000);
    assert_eq!(read(page(1, &lines).as_bytes()).map(|_| ()), Ok(()));
    assert_eq!(code(&page(7, &lines)), "XCH-008");
    // De page en page aussi, et une ligne vide compte autant.
    let empty = page(1, &"\n".repeat(200_000));
    assert_eq!(code(&file(&vec![empty; 6])), "XCH-008");
    // L'arrêt s'entend pendant la lecture des étiquettes.
    let mut calls = 0;
    let long = page(6, &"a ".repeat(500_000));
    let stopped = read_with(long.as_bytes(), |_| {
        calls += 1;
        calls < 4
    });
    assert_eq!(stopped.unwrap_err(), ImportError::Stopped);
}

#[test]
fn les_longues_comparaisons_d_une_page_s_arretent() {
    let shapes: String = (0..3_000)
        .map(|rank| shape(&format!("s{rank}"), "x", "rounded=0;", 0, 0))
        .collect();
    let line = r#"<mxCell edge="1" parent="1"><mxGeometry relative="1" as="geometry"><mxPoint x="9" y="9" as="sourcePoint"/><mxPoint x="9" y="9" as="targetPoint"/></mxGeometry></mxCell>"#;
    let text = model(&(shapes + &line.repeat(3_000)));
    let mut calls = Vec::new();
    let done = read_with(text.as_bytes(), |progress| {
        calls.push(progress.page);
        true
    });
    assert!(done.is_ok());
    assert!(
        calls.len() > 3 && calls.iter().all(|page| *page == 1),
        "{}",
        calls.len()
    );
    let mut left = 3;
    let stopped = read_with(text.as_bytes(), |_| {
        left -= 1;
        left > 0
    });
    assert_eq!(stopped.unwrap_err(), ImportError::Stopped);
    // Après un refus, plus personne n'est appelé.
    assert_eq!(left, 0);
}
