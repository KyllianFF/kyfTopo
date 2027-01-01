//! Ce que cette version ne connaît pas : gardé, ou le fichier ne se modifie pas.

use super::*;
use kyf_format::{Access, Newer};
use kyf_model::*;

/// Un champ inconnu à chaque niveau, et une valeur inconnue dans chaque liste fermée.
const STRANGE: &str = r##"{
  "title": "Essai", "zones": [ { "id": "z1", "devices": [ "a", "b" ] } ],
  "cabling": { "shape": "spline", "combed": true, "tension": 0.10 },
  "labels": { "vlans": "colors", "ports": false, "font": "Mono" },
  "vlans": [ { "id": "v", "number": 10, "name": "Voix", "color": "#A35A00", "scope": "site 1" } ],
  "devices": [
    { "id": "a", "kind": "switch", "name": "SW", "at": [ 0, 1.5 ], "size": "huge", "rack": { "u": 12, "side": "front" },
      "interfaces": [
        { "id": "i", "name": "1/1", "kind": "quantum", "nature": "ghost", "role": "spy", "mac": "02:00:00:00:00:01",
          "vlans": { "mode": "dynamic", "untagged": 10, "tagged": "20,30-40", "priority": 1e2 } },
        { "id": "j", "name": "1/2" } ] },
    { "id": "b", "kind": "routeur", "name": "R", "at": [ 100, 0 ] } ],
  "links": [
    { "id": "l", "a": [ "a", "i" ], "b": [ "b" ], "medium": "laser", "style": "wavy", "shape": "spiral",
      "landing": { "horizontal": 40, "locked": true }, "length": 12345678901234567890123 },
    { "id": "m", "a": [ "a" ], "b": [ "b" ], "landing": { "diagonal": 3 } } ],
  "aggregates": [ { "id": "p", "device": "a", "name": "Po1", "members": [ "i" ], "hash": "l3 \"l4\"  ",
                    "vlans": { "mode": "auto", "reason": null } } ]
}"##;

/// Ce qui doit se retrouver dans le fichier réécrit, objet par objet.
const KEPT: [&str; 20] = [
    r#""zones":[{"id":"z1","devices":["a","b"]}]"#,
    r#""cabling":{"shape":"spline","combed":true,"tension":0.10}"#,
    r#""labels":{"ports":false,"vlans":"colors","font":"Mono"}"#,
    r##""color":"#a35a00","scope":"site 1"}"##,
    r#""size":"huge""#,
    r#""rack":{"u":12,"side":"front"}"#,
    r#""kind":"quantum""#,
    r#""nature":"ghost""#,
    r#""role":"spy""#,
    r#""mac":"02:00:00:00:00:01""#,
    r#""vlans":{"mode":"dynamic","untagged":10,"tagged":"20,30-40","priority":1e2}"#,
    r#""medium":"laser""#,
    r#""style":"wavy""#,
    r#""shape":"spiral""#,
    r#""landing":{"horizontal":40,"locked":true}"#,
    r#""length":12345678901234567890123"#,
    r#""landing":{"diagonal":3}"#,
    r#""hash":"l3 \"l4\"  ""#,
    r#""vlans":{"mode":"auto","reason":null}"#,
    r#""title":"Essai""#,
];

fn strange() -> Opened {
    let manifest = r#"{ "format": 1, "writer": 7, "requires": [], "note": [ 1, 2 ] }"#;
    let more = [
        Part::deflated(
            "images/plan.png",
            b"pas une vraie image, mais une image, une image",
        ),
        Part::stored("meta/a b.txt", b"texte"),
    ];
    let opened = kyf_format::read(&file(manifest, STRANGE, &more)).unwrap();
    assert_eq!(opened.access, Access::Write);
    opened
}

#[test]
fn l_inconnu_demeure_a_chaque_niveau() {
    let opened = strange();
    // Ce qui ne se connaît pas se montre avec la valeur par défaut.
    let document = &opened.document;
    assert_eq!(document.cabling().shape, CableShape::Straight);
    assert_eq!(document.labels().vlans, VlanLabels::Modes);
    assert_eq!(document.devices()[0].size, DeviceSize::Normal);
    let port = &document.devices()[0].interfaces[0];
    assert_eq!(
        (port.kind, port.nature, port.role),
        (PortKind::Copper, PortNature::Physical, None)
    );
    let links = document.links();
    assert_eq!(
        (links[0].medium, links[0].style, links[0].shape),
        (Medium::Copper, None, None)
    );
    assert_eq!(links[1].landing, None);

    let bytes = rewrite(&opened);
    let text = text_of(&bytes);
    for kept in KEPT {
        assert!(text.contains(kept), "{kept}\n{text}");
    }
    let manifest = String::from_utf8(entry(&bytes, "manifest.json")).unwrap();
    assert!(
        manifest.contains(r#""note":[1,2]"#) && !manifest.contains(":7"),
        "{manifest}"
    );
    assert_eq!(
        opened.kept.entries().collect::<Vec<_>>(),
        ["images/plan.png", "meta/a b.txt"]
    );
    assert_eq!(entry(&bytes, "meta/a b.txt"), b"texte");
    assert!(entry(&bytes, "images/plan.png").starts_with(b"pas une vraie image"));
    // Ensuite, plus rien ne bouge.
    let again = kyf_format::read(&bytes).unwrap();
    assert_eq!(again, opened);
    assert!(rewrite(&again) == bytes);
}

#[test]
fn changer_un_champ_ne_remplace_que_lui() {
    let opened = strange();
    let mut devices = opened.document.devices().to_vec();
    devices[0].name = "SW 2".to_owned();
    devices[0].size = DeviceSize::Large;
    devices[0].interfaces[0].role = Some(PortRole::Uplink);
    let mut links = opened.document.links().to_vec();
    links[0].medium = Medium::SingleModeFiber;
    links[1].landing = Some(Landing::Vertical(7.0));
    let document = Document::new("Autre", devices, links)
        .unwrap()
        .with_aggregates(opened.document.aggregates().to_vec())
        .unwrap()
        .with_vlans(opened.document.vlans().to_vec())
        .unwrap();
    let text = text_of(&save(&document, &opened.kept, &opened.routes));
    let gone = [
        r#""size":"huge""#,
        r#""role":"spy""#,
        r#""medium":"laser""#,
        r#""landing":{"diagonal":3}"#,
        r#""title":"Essai""#,
    ];
    for kept in KEPT {
        // Le réglage des câbles, choisi à nouveau, garde son inconnu mais plus « combed ».
        if !kept.starts_with(r#""cabling""#) && !kept.starts_with(r#""labels""#) {
            assert_eq!(text.contains(kept), !gone.contains(&kept), "{kept}\n{text}");
        }
    }
    assert!(text.contains(r#""cabling":{"shape":"spline","tension":0.10}"#));
    assert!(text.contains(r#""size":"large""#) && text.contains(r#""medium":"singleModeFiber""#));
    assert!(text.contains(r#""landing":{"vertical":7}"#) && text.contains(r#""role":"uplink""#));
}

#[test]
fn ce_qui_est_parti_n_est_pas_ecrit_et_revient_avec_son_objet() {
    let opened = strange();
    let empty = Document::new("Vide", vec![], vec![]).unwrap();
    let text = text_of(&save(&empty, &opened.kept, &opened.routes));
    assert!(
        text.contains("zones") && !text.contains("rack") && !text.contains("laser"),
        "{text}"
    );
    // Annuler rend le document : tout y est encore.
    assert!(text_of(&rewrite(&opened)).contains("rack"));
}

#[test]
fn un_fichier_plus_recent_ne_se_modifie_pas() {
    let next = r#"{"format":2,"requires":"autre forme"}"#;
    let requires = r#"{"format":1,"requires":["zones","pages","étages"]}"#;
    let huge = r#"{"format":18446744073709551615}"#;
    // Celle que cette version connaît n'est pas dite.
    let names = vec!["zones".to_owned(), "étages".to_owned()];
    for (manifest, newer) in [
        (next, Newer::Format(2)),
        (requires, Newer::Requires(names)),
        (huge, Newer::Format(u64::MAX)),
    ] {
        let bytes = file(manifest, STRANGE, &[]);
        let copy = bytes.clone();
        let opened = kyf_format::read(&bytes).unwrap();
        assert_eq!(opened.access, Access::Newer(newer.clone()));
        assert_eq!(opened.document.devices().len(), 2);
        assert!(opened.kept.is_locked());
        let refused = kyf_format::write(&opened.document, &opened.kept, &opened.routes, None);
        assert_eq!(refused.unwrap_err().code(), "FMT-016");
        assert!(bytes == copy);

        // Rien ne peut s'en montrer : ce n'est pas un fichier abîmé.
        for document in ["[]", r#"{"devices":{}}"#, r#"{"devices":[{"id":"a"}]}"#, "\u{0}"] {
            let refused = kyf_format::read(&file(manifest, document, &[])).unwrap_err();
            assert_eq!(refused, FormatError::Newer(newer.clone()), "{document}");
            assert_eq!(refused.code(), "FMT-011");
        }
    }
}

#[test]
fn un_fichier_protege_a_son_propre_refus() {
    let sealed = pack(&[
        Part::stored("mimetype", b"application/x-kyftopo-protected"),
        Part::stored("content", &[7; 100]),
    ]);
    let refused = kyf_format::read(&sealed).unwrap_err();
    assert_eq!(
        (refused.clone(), refused.code()),
        (FormatError::Protected, "FMT-002")
    );
}

#[test]
fn un_champ_connu_illisible_est_nomme() {
    let within = |device: &str, link: &str, more: &str| {
        format!(
            r#"{{"devices":[{{"id":"a","kind":"","at":[0,0]{device}}},{{"id":"b","kind":"","at":[0,0]}}],
                "links":[{{"id":"l","a":["a"],"b":["b"]{link}}}]{more}}}"#
        )
    };
    assert_eq!(code(open_text(&within("", "", ""))), "");
    let named = |text: &str, object: &str, field: &str| {
        let expected = FormatError::InvalidField {
            object: object.to_owned(),
            field: field.to_owned(),
        };
        assert_eq!(open_text(text), Err(expected), "{text}");
    };
    for (field, value) in [
        ("name", "7"),
        ("name", "null"),
        ("size", "3"),
        ("size", "null"),
        ("address", "[]"),
        ("locked", "\"oui\""),
        ("interfaces", "{}"),
    ] {
        named(&within(&format!(r#","{field}":{value}"#), "", ""), "a", field);
    }
    for (field, value) in [
        ("name", "{}"),
        ("kind", "1"),
        ("speed", "0"),
        ("speed", "1.5"),
        ("speed", "10000001"),
        ("speed", "-1"),
        ("shared", "1"),
        ("wiredElsewhere", "null"),
    ] {
        let port = format!(r#","interfaces":[{{"id":"i","{field}":{value}}}]"#);
        named(&within(&port, "", ""), "a / i", field);
    }
    let port = |vlans: &str| {
        within(
            &format!(r#","interfaces":[{{"id":"i","vlans":{vlans}}}]"#),
            "",
            "",
        )
    };
    named(&port("[]"), "i", "vlans");
    named(&port(r#"{"untagged":0}"#), "i.vlans", "untagged");
    named(&port(r#"{"untagged":4095}"#), "i.vlans", "untagged");
    named(&port(r#"{"tagged":""}"#), "i.vlans", "tagged");
    named(&port(r#"{"tagged":[10]}"#), "i.vlans", "tagged");
    for (field, value) in [
        ("medium", "null"),
        ("points", "[[1]]"),
        ("points", "[[1,2,3]]"),
        ("points", "[[1,1e999]]"),
        ("bend", "\"1\""),
        ("landing", r#"{"horizontal":1,"vertical":2}"#),
        ("showsPorts", "null"),
    ] {
        named(&within("", &format!(r#","{field}":{value}"#), ""), "l", field);
    }
    named(
        &within("", "", r#","vlans":[{"id":"v","number":0}]"#),
        "v",
        "number",
    );
    named(&within("", "", r#","vlans":[{"id":"v"}]"#), "v", "number");
    named(
        &within("", "", r#","vlans":[{"id":"v","number":1,"color":"rouge"}]"#),
        "v",
        "color",
    );
    named(&within("", "", r#","aggregates":[{"id":"p"}]"#), "p", "device");
    named(&within("", "", r#","aggregates":[7]"#), "aggregates[0]", "{}");
    named(
        &within("", "", r#","cabling":{"combed":1}"#),
        "document.json.cabling",
        "combed",
    );
    named(r#"{"devices":[{"kind":""}]}"#, "devices[0]", "id");
    named(r#"{"devices":[{"id":"a","kind":""}]}"#, "a", "at");
    named(r#"{"devices":[{"id":"a","at":[0,0]}]}"#, "a", "kind");
    named(r#"{"title":1}"#, "document.json", "title");
    for ends in [r#""a":[]"#, r#""a":["a","i","x"]"#, r#""a":"a""#, r#""b":["a"]"#] {
        named(&format!(r#"{{"links":[{{"id":"l",{ends}}}]}}"#), "l", "a");
    }
}

#[test]
fn une_cle_en_double_est_refusee_partout() {
    let doubled = |text: &str, object: &str, field: &str| {
        let expected = FormatError::DuplicateKey {
            object: object.to_owned(),
            field: field.to_owned(),
        };
        assert_eq!(open_text(text), Err(expected), "{text}");
    };
    doubled(r#"{"title":"a","title":"a"}"#, "document.json", "title");
    doubled(r#"{"title":"a","t\u0069tle":"b"}"#, "document.json", "title");
    doubled(r#"{"x":1,"x":1}"#, "document.json", "x");
    doubled(r#"{"devices":[{"id":"a","id":"b"}]}"#, "devices[0]", "id");
    let many: Vec<String> = (0..100).map(|rank| format!(r#""k{rank}":0"#)).collect();
    doubled(
        &format!(r#"{{{},"k7":1}}"#, many.join(",")),
        "document.json",
        "k7",
    );
    // Au fond d'une valeur inconnue aussi : un autre programme pourrait y lire autre chose.
    let refused = open_text(r#"{"zones":[{"a":{"b":1,"b":2}}]}"#);
    assert_eq!(code(refused), "FMT-014");
    let manifest = r#"{"format":1,"format":2}"#;
    assert_eq!(code(kyf_format::read(&file(manifest, "{}", &[]))), "FMT-013");
}

#[test]
fn un_manifeste_illisible_est_refuse() {
    for (manifest, expected) in [
        ("", "FMT-012"),
        ("{", "FMT-012"),
        ("[]", "FMT-012"),
        ("{} {}", "FMT-012"),
        ("{}", "FMT-014"),
        (r#"{"format":0}"#, "FMT-014"),
        (r#"{"format":"1"}"#, "FMT-014"),
        (r#"{"format":1.0}"#, "FMT-014"),
        (r#"{"format":1,"requires":"zones"}"#, "FMT-014"),
        (r#"{"format":1}"#, ""),
    ] {
        assert_eq!(
            code(kyf_format::read(&file(manifest, "{}", &[]))),
            expected,
            "{manifest}"
        );
    }
}

#[test]
fn la_reprise_reste_a_part() {
    let (document, routes) = random::document(5);
    let bytes = kyf_format::write(&document, &Kept::default(), &routes, Some(b"{\"from\":\"ici\"}")).unwrap();
    let opened = kyf_format::read(&bytes).unwrap();
    assert_eq!(opened.recovery.as_deref(), Some(&b"{\"from\":\"ici\"}"[..]));
    // Enregistré, le schéma ne dit plus d'où il vient.
    assert!(opened.kept.is_empty());
    assert!(rewrite(&opened) == save(&document, &Kept::default(), &routes));

    // Dans un fichier ordinaire, rien de ce qu'il contient ne change l'ouverture.
    let plain = open_text(STRANGE).unwrap();
    for content in [
        &b"\xff\x00"[..],
        b"",
        b"{\"path\":\"\\\\\\\\serveur\\\\partage\"}",
        &[b' '; 70_000],
    ] {
        let opened = kyf_format::read(&file(
            MANIFEST,
            STRANGE,
            &[Part::stored("recovery.json", content)],
        ));
        let opened = opened.unwrap();
        assert_eq!(opened.recovery.is_some(), content.len() < 70_000);
        assert_eq!((opened.access, &opened.kept), (Access::Write, &plain.kept));
        assert_eq!(opened.document, plain.document);
    }
}

/// Seuls `mimetype` et `manifest.json` sont promis à un vieux programme : le reste d'un format futur peut avoir n'importe quelle
/// forme, il répond quand même ce qu'il faut.
#[test]
fn ce_qu_est_un_fichier_se_lit_avant_son_contenu() {
    let head = |mimetype: &[u8], manifest: &str| {
        vec![
            Part::stored("mimetype", mimetype),
            Part::deflated("manifest.json", manifest.as_bytes()),
        ]
    };
    let mut zstd = Part::stored("document.json", b"xx");
    zstd.method = 93;
    let mut encrypted = zstd.clone();
    (encrypted.method, encrypted.flags) = (0, 1);
    let mut huge = zstd.clone();
    (huge.method, huge.size) = (8, 2_000_000_000);
    let mut lying = Part::stored("autre", b"xx");
    lying.crc += 1;
    let odd = Part::stored("schéma:1", b"xx");
    let mut strange = vec![
        vec![],
        vec![zstd],
        vec![encrypted],
        vec![huge],
        vec![lying],
        vec![odd],
    ];
    strange.push(
        (0..10_001)
            .map(|rank| Part::stored(&format!("{rank}"), b""))
            .collect(),
    );
    for more in &strange {
        let read = |mimetype: &[u8], manifest: &str| {
            code(kyf_format::read(&pack(
                &[head(mimetype, manifest), more.clone()].concat(),
            )))
        };
        assert_eq!(
            read(b"application/x-kyftopo-protected", "n'importe quoi"),
            "FMT-002"
        );
        assert_eq!(read(MIMETYPE, r#"{"format":2}"#), "FMT-011");
        assert_eq!(read(MIMETYPE, r#"{"format":1,"requires":["zones"]}"#), "FMT-011");
        assert!(!["", "FMT-002", "FMT-011"].contains(&read(MIMETYPE, MANIFEST)));
    }
    // Plus gros que tout ce que cette version accepte.
    let mut bytes = pack(
        &[
            head(MIMETYPE, r#"{"format":2}"#),
            vec![Part::stored("x", &vec![0; kyf_format::MAX_FILE])],
        ]
        .concat(),
    );
    assert_eq!(code(kyf_format::read(&bytes)), "FMT-011");
    // Une enveloppe abîmée reste abîmée, quoi qu'elle dise.
    bytes.pop();
    assert_eq!(code(kyf_format::read(&bytes)), "FMT-003");
    let twice = [head(MIMETYPE, r#"{"format":2}"#), head(MIMETYPE, MANIFEST)].concat();
    assert_eq!(code(kyf_format::read(&pack(&twice))), "FMT-007");
    let mut hidden = head(MIMETYPE, r#"{"format":2}"#);
    hidden[1].flags = 1;
    assert_eq!(code(kyf_format::read(&pack(&hidden))), "FMT-004");
}

/// Chaque champ qui a une liste de mots : le choisir oublie le sien, et lui seul.
#[test]
fn un_choix_oublie_le_mot_inconnu_de_son_champ() {
    let bytes = include_bytes!("../../../../testdata/format/mots-inconnus.kyftopo");
    let opened = kyf_format::read(bytes).unwrap();
    let document = &opened.document;
    let (switch, link, landing) = (&document.devices()[0], &document.links()[0], &document.links()[1]);
    let device = |change: fn(&mut Device)| {
        let mut after = switch.clone();
        change(&mut after);
        Patch {
            devices: vec![Change::replaced(0, switch.clone(), after)],
            ..Patch::default()
        }
    };
    let cable = |rank: usize, before: &Link, change: fn(&mut Link)| {
        let mut after = before.clone();
        change(&mut after);
        Patch {
            links: vec![Change::replaced(rank, before.clone(), after)],
            ..Patch::default()
        }
    };
    let mut set = document.aggregates()[0].clone();
    set.vlans.as_mut().unwrap().mode = PortMode::Trunk;
    let set = Patch {
        aggregates: vec![Change::replaced(0, document.aggregates()[0].clone(), set)],
        ..Patch::default()
    };
    let settings = |change: fn(&mut Document)| {
        let mut after = document.clone();
        change(&mut after);
        document.changes_to(&after)
    };
    let changes = [
        ("huge", device(|device| device.size = DeviceSize::Large)),
        (
            "quantum",
            device(|device| device.interfaces[0].kind = PortKind::Usb),
        ),
        (
            "ghost",
            device(|device| device.interfaces[0].nature = PortNature::Vlan),
        ),
        (
            "spy",
            device(|device| device.interfaces[0].role = Some(PortRole::Wan)),
        ),
        (
            "dynamic",
            device(|device| device.interfaces[0].vlans.as_mut().unwrap().mode = PortMode::Trunk),
        ),
        ("dynamic", device(|device| device.interfaces[0].vlans = None)),
        (
            "wavy",
            cable(0, link, |link| link.style = Some(LineStyle::Dashed)),
        ),
        (
            "spiral",
            cable(0, link, |link| link.shape = Some(CableShape::Curved)),
        ),
        (
            "diagonal",
            cable(1, landing, |link| link.landing = Some(Landing::Vertical(3.0))),
        ),
        ("auto", set),
        (
            "spline",
            settings(|document| {
                let cabling = Cabling {
                    shape: CableShape::Curved,
                    ..document.cabling()
                };
                *document = document.clone().with_cabling(cabling);
            }),
        ),
        (
            "colors",
            settings(|document| {
                let labels = LabelSettings {
                    vlans: VlanLabels::Hidden,
                    ..document.labels()
                };
                *document = document.clone().with_labels(labels);
            }),
        ),
    ];
    let words = [
        "spline", "colors", "huge", "quantum", "ghost", "spy", "dynamic", "wavy", "spiral", "diagonal",
        "auto",
    ];
    let text = |kept: &Kept| text_of(&save(document, kept, &Routes::new()));
    for (word, patch) in &changes {
        let mut kept = opened.kept.clone();
        let forgotten = kept.replaced_by(patch);
        assert!(!forgotten.is_empty() && forgotten.weight() > word.len(), "{word}");
        kept.forget(&forgotten);
        // Revenu à la valeur par défaut, ce qui montrait l'ancien mot.
        let after = text(&kept);
        for other in words {
            assert_eq!(after.contains(other), other != *word, "{word} : {other}");
        }
        kept.give_back(&forgotten);
        assert_eq!(text(&kept), text(&opened.kept));
    }
    // Déplacer, renommer ou retirer n'oublie rien.
    for patch in [
        device(|device| device.position.x += 5.0),
        cable(0, link, |link| link.bend = Some(4.0)),
        Patch {
            links: vec![Change::removed(0, link.clone())],
            ..Patch::default()
        },
    ] {
        assert!(opened.kept.replaced_by(&patch).is_empty());
    }
}
