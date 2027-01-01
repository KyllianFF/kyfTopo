//! Les zones, les notes, leurs images et les relations.

use super::*;
use kyf_format::{Access, MAX_KEPT_ENTRIES, NoImage};
use kyf_model::*;

/// Un schéma de deux équipements, avec ces listes.
fn with(more: &str) -> String {
    format!(r#"{{"devices":[{{"id":"a","kind":"","at":[0,0]}},{{"id":"b","kind":"","at":[9,0]}}]{more}}}"#)
}

fn png(width: u32, height: u32, more: &[u8]) -> Vec<u8> {
    let (width, height) = (width.to_be_bytes(), height.to_be_bytes());
    [&b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR"[..], &width, &height, more].concat()
}

/// Un schéma dont chaque note montre une de ces images.
fn showing(images: &[ImageName]) -> Document {
    let note = |(rank, image): (usize, &ImageName)| Note {
        image: Some(*image),
        ..Note::new(
            ObjectId::new(format!("n{rank}")),
            NoteKind::Image,
            "",
            Position::default(),
        )
    };
    let notes = images.iter().enumerate().map(note).collect();
    let empty = Document::new("", vec![], vec![]).unwrap();
    empty.with_notes(notes).unwrap()
}

#[test]
fn seules_les_relations_demandent_de_les_connaitre() {
    let manifest = |more: &str| {
        let opened = open_text(&with(more)).unwrap();
        assert_eq!(opened.access, Access::Write);
        String::from_utf8(entry(&rewrite(&opened), "manifest.json")).unwrap()
    };
    let drawn = r#","areas":[{"id":"z","at":[0,0],"size":[1,1]}],"notes":[{"id":"n","at":[0,0]}]"#;
    assert!(manifest(drawn).contains(r#""requires":[],"#));
    let relation = r#","relations":[{"id":"r","a":"a","b":"b"}]"#;
    assert!(manifest(relation).contains(r#""requires":["relations"],"#));
}

/// La version des pages gardait les zones, les notes et les relations sans dire leur page. Dès deux pages, elles la gagnent : changer
/// l'ordre des pages ne les déplace plus.
#[test]
fn ce_qui_ne_disait_pas_sa_page_la_gagne() {
    let drawn = concat!(
        r#","areas":[{"id":"z","at":[0,0],"size":[1,1]}],"notes":[{"id":"n","at":[0,0]}]"#,
        r#","relations":[{"id":"r","a":"a","b":"b"}]"#
    );
    let pages = r#","pages":[{"id":"p"},{"id":"q"}]"#;
    let opened = open_text(&with(&format!("{drawn}{pages}"))).unwrap();
    let text = text_of(&rewrite(&opened));
    for line in [
        r#"{"id":"z","page":"p","name":"","at":[0,0],"size":[1,1]}"#,
        r#"{"id":"n","page":"p","text":"","at":[0,0]}"#,
        r#"{"id":"r","a":"a","b":"b","name":"","page":"p"}"#,
    ] {
        assert!(text.contains(line), "{line}\n{text}");
    }
    // Un autre programme met la seconde page devant.
    let (one, two) = (r#"{"id":"p","name":""}"#, r#"{"id":"q","name":""}"#);
    let turned = text.replace(&format!("{one},\n{two}"), &format!("{two},\n{one}"));
    assert_ne!(turned, text);
    let turned = open_text(&turned).unwrap().document;
    let homes = [
        &turned.areas()[0].page,
        &turned.notes()[0].page,
        &turned.relations()[0].page,
    ];
    assert_eq!(homes.map(|page| turned.page_rank(page.as_ref())), [Some(1); 3]);
    // Une seule page : rien ne s'ajoute.
    let one = open_text(&with(drawn)).unwrap();
    assert!(!text_of(&rewrite(&one)).contains("page"));
}

#[test]
fn un_champ_illisible_est_nomme() {
    let refused = |more: String, object: &str, field: &str| {
        let expected = FormatError::InvalidField {
            object: object.to_owned(),
            field: field.to_owned(),
        };
        assert_eq!(open_text(&with(&more)), Err(expected), "{more}");
    };
    for (field, value) in [
        ("kind", "1"),
        ("shape", "null"),
        ("color", "\"bleu\""),
        ("locked", "1"),
        ("group", "{}"),
        ("page", "0"),
        ("name", "[]"),
    ] {
        let area = format!(r#","areas":[{{"id":"z","at":[0,0],"size":[1,1],"{field}":{value}}}]"#);
        refused(area, "z", field);
    }
    for field in ["at", "size"] {
        let area = r#","areas":[{"id":"z","at":[0,0],"size":[1,1]}]"#;
        refused(area.replace(&format!(r#""{field}""#), "\"x\""), "z", field);
    }
    for (field, value) in [
        ("text", "7"),
        ("size", "[1]"),
        ("to", "[1,2,3]"),
        ("angle", "\"90\""),
        ("image", "null"),
        ("image", "3"),
    ] {
        refused(
            format!(r#","notes":[{{"id":"n","at":[0,0],"{field}":{value}}}]"#),
            "n",
            field,
        );
    }
    for (field, value) in [("status", "true"), ("points", "[[1]]"), ("elsewhere", "{}")] {
        refused(
            format!(r#","relations":[{{"id":"r","a":"a","b":"b","{field}":{value}}}]"#),
            "r",
            field,
        );
    }
    refused(r#","relations":[{"id":"r","a":"a"}]"#.to_owned(), "r", "b");
    refused(
        r#","relations":[{"id":"r","a":["a"],"b":"b"}]"#.to_owned(),
        "r",
        "a",
    );
}

#[test]
fn les_zones_les_notes_et_les_relations_ont_leurs_bornes() {
    let many = |key: &str, one: &str, count: usize| {
        let all = (0..count).map(|rank| format!(r#"{{"id":"o{rank}",{one}}}"#));
        open_text(&with(&format!(
            r#","{key}":[{}]"#,
            all.collect::<Vec<_>>().join(",")
        )))
    };
    for (key, one) in [
        ("areas", r#""at":[0,0],"size":[1,1]"#),
        ("notes", r#""at":[0,0]"#),
        ("relations", r#""a":"a","b":"b""#),
    ] {
        assert_eq!(code(many(key, one, MAX_OBJECTS)), "");
        assert_eq!(code(many(key, one, MAX_OBJECTS + 1)), "FMT-015", "{key}");
    }
    let model = |more: &str| match open_text(&with(more)) {
        Err(FormatError::Model(error)) => error.code(),
        other => code(other),
    };
    let long = "é".repeat(MAX_RELATION_NAME + 1);
    let named = format!(r#","relations":[{{"id":"r","a":"a","b":"b","name":"{long}"}}]"#);
    for (more, expected) in [
        (r#","areas":[{"id":"z","at":[0,0],"size":[0,1]}]"#, "MDL-018"),
        (r#","areas":[{"id":"a","at":[0,0],"size":[1,1]}]"#, "MDL-001"),
        (r#","notes":[{"id":"n","at":[0,0],"angle":361}]"#, "MDL-019"),
        (r#","notes":[{"id":"n","at":[0,0],"to":[1e6,0]}]"#, "MDL-003"),
        (r#","notes":[{"id":"n","at":[0,0],"page":"p"}]"#, "MDL-015"),
        (r#","notes":[{"id":"n","at":[0,0],"group":""}]"#, "MDL-021"),
        (r#","relations":[{"id":"r","a":"a","b":"z"}]"#, "MDL-002"),
        (
            r#","relations":[{"id":"r","a":"a","b":"b","page":"p"}]"#,
            "MDL-015",
        ),
        (&*named, "MDL-020"),
    ] {
        assert_eq!(model(more), expected, "{more}");
    }
}

/// Les points et les tracés des relations se comptent avec ceux des câbles, dès la lecture.
#[test]
fn une_relation_ne_contourne_pas_les_bornes_des_cables() {
    let one = |kind: &str, ends: &str, more: &str, count: usize| {
        let all = (0..count).map(|rank| format!(r#"{{"id":"{kind}{rank}",{ends},{more}}}"#));
        all.collect::<Vec<_>>().join(",")
    };
    let all = |pages: &str, more: &str, links: usize, relations: usize| {
        open_text(&with(&format!(
            r#",{pages}"links":[{}],"relations":[{}]"#,
            one("l", r#""a":["a"],"b":["b"]"#, more, links),
            one("r", r#""a":"a","b":"b""#, more, relations)
        )))
    };
    let points = format!(r#""points":[{}]"#, vec!["[0,0]"; MAX_WAYPOINTS].join(","));
    let full = MAX_ALL_WAYPOINTS / MAX_WAYPOINTS;
    let half = full / 2;
    assert_eq!(code(all("", &points, half, full - half)), "");
    assert!(matches!(
        all("", &points, half, full - half + 1),
        Err(FormatError::Model(ModelError::TooMany(Counted::Waypoints)))
    ));

    let pages = (0..MAX_PAGES).map(|rank| format!(r#"{{"id":"p{rank}"}}"#));
    let pages = format!(r#""pages":[{}],"#, pages.collect::<Vec<_>>().join(","));
    let traces = (1..MAX_PAGES).map(|rank| format!(r#"{{"page":"p{rank}","points":[[0,0]]}}"#));
    let traces = format!(r#""elsewhere":[{}]"#, traces.collect::<Vec<_>>().join(","));
    let full = MAX_TRACES / (MAX_PAGES - 1);
    let half = full / 2;
    assert_eq!(code(all(&pages, &traces, half, full - half)), "");
    assert!(matches!(
        all(&pages, &traces, half, full - half + 1),
        Err(FormatError::Model(ModelError::TooMany(Counted::Traces)))
    ));
}

/// Un mot ou une image d'une autre sorte demeurent tant que l'on ne choisit pas à leur place, et reviennent si le choix s'annule.
#[test]
fn un_choix_oublie_le_mot_inconnu_de_son_champ() {
    let text = with(concat!(
        r#","areas":[{"id":"z","at":[0,0],"size":[1,1],"kind":"cage","shape":"blob"}]"#,
        r#","notes":[{"id":"n","at":[0,0],"kind":"sticker","image":"images/croquis.webp"}]"#,
        r#","relations":[{"id":"r","a":"a","b":"b","kind":"gossip","status":"retired"}]"#
    ));
    let opened = open_text(&text).unwrap();
    let words = ["cage", "blob", "sticker", "croquis", "gossip", "retired"];
    let start = &opened.document;
    let (area, note, relation) = (&start.areas()[0], &start.notes()[0], &start.relations()[0]);
    let areas = |change: fn(&mut Area)| {
        let mut own = area.clone();
        change(&mut own);
        start.clone().with_areas(vec![own]).unwrap()
    };
    let notes = |change: fn(&mut Note)| {
        let mut own = note.clone();
        change(&mut own);
        start.clone().with_notes(vec![own]).unwrap()
    };
    let relations = |change: fn(&mut Relation)| {
        let mut own = relation.clone();
        change(&mut own);
        start.clone().with_relations(vec![own]).unwrap()
    };
    let changes = [
        areas(|own| own.kind = AreaKind::Site),
        areas(|own| own.shape = AreaShape::Rounded),
        notes(|own| own.kind = NoteKind::Info),
        notes(|own| {
            own.image = Some(ImageName {
                hash: [1; 32],
                kind: ImageKind::Png,
            });
        }),
        relations(|own| own.kind = RelationKind::Vpn),
        relations(|own| own.status = Status::Down),
    ];
    for (rank, after) in changes.iter().enumerate() {
        let patch = start.changes_to(after);
        let forgotten = opened.kept.replaced_by(&patch);
        let mut kept = opened.kept.clone();
        kept.forget(&forgotten);
        // Revenu à la valeur par défaut, l'ancien mot ne reparaît pas.
        let text = text_of(&save(start, &kept, &Routes::new()));
        for (other, word) in words.iter().enumerate() {
            assert_eq!(text.contains(word), other != rank, "{word}\n{text}");
        }
        kept.give_back(&forgotten);
        assert!(save(start, &kept, &Routes::new()) == rewrite(&opened), "{rank}");
    }
}

#[test]
fn une_image_suit_la_note_qui_la_montre() {
    let mut kept = Kept::default();
    let bytes = png(40, 30, b"une image");
    let name = kept.add_image(&bytes).unwrap();
    let shown = showing(&[name, name]);
    let file = save(&shown, &kept, &Routes::new());
    let opened = kyf_format::read(&file).unwrap();
    assert_eq!((&opened.document, &opened.kept), (&shown, &kept));
    assert!(!opened.kept.has_unknown() && opened.kept.entries().next().is_none());
    let image = opened.kept.image(&name).unwrap();
    assert_eq!((image.width, image.height), (40, 30));
    assert!(image.bytes == bytes);
    // Sans note, elle ne s'écrit plus, mais « Annuler » la retrouve.
    let bare = save(&Document::default(), &kept, &Routes::new());
    assert!(kyf_format::read(&bare).unwrap().kept.is_empty());
    assert!(save(&shown, &kept, &Routes::new()) == file);
    // Une image que rien ne montre, dans un fichier : d'une autre version, elle demeure.
    let other = Part::stored(&name.to_string(), &bytes);
    let opened = kyf_format::read(&super::file(MANIFEST, "{}", &[other])).unwrap();
    assert!(opened.kept.has_unknown() && opened.kept.image(&name).is_none());
    assert!(entry(&rewrite(&opened), &name.to_string()) == bytes);
    // La même, montrée ensuite : une seule fois dans l'archive.
    let mut kept = opened.kept;
    assert_eq!(kept.add_image(&bytes), Ok(name));
    assert!(save(&shown, &kept, &Routes::new()) == file);
}

/// Le contenu d'une image vient de n'importe qui : s'il n'est pas celui que son nom annonce, elle manque, et le schéma s'ouvre.
#[test]
fn une_image_trompeuse_ne_se_montre_pas() {
    let good = png(4, 4, b"");
    let name = Kept::default().add_image(&good).unwrap();
    let huge = png(50_000, 50_000, b"");
    for content in [&b"pas une image"[..], b"", &good[..20], &huge, &png(4, 5, b"")] {
        let text = format!(r#"{{"notes":[{{"id":"n","at":[0,0],"image":"{name}"}}]}}"#);
        let parts = [Part::deflated(&name.to_string(), content)];
        let opened = kyf_format::read(&file(MANIFEST, &text, &parts)).unwrap();
        assert_eq!(opened.access, Access::Write);
        assert!(opened.kept.image(&name).is_none());
        // Elle n'est pas à nous : elle se réécrit telle quelle.
        assert!(entry(&rewrite(&opened), &name.to_string()) == content);
    }
}

#[test]
fn les_images_et_l_inconnu_partagent_leur_place() {
    let name = Kept::default().add_image(&png(4, 4, b"")).unwrap();
    let text = format!(r#"{{"notes":[{{"id":"n","at":[0,0],"image":"{name}"}}]}}"#);
    let heavy = |size: usize| {
        let mut image = png(4, 4, b"");
        image.resize(1_000, 0);
        let parts = [
            Part::stored(&name.to_string(), &image),
            Part::stored("meta/autre", &vec![7; size]),
        ];
        kyf_format::read(&file(MANIFEST, &text, &parts)).unwrap()
    };
    assert_eq!(heavy(MAX_KEPT_ENTRIES - 1_000).access, Access::Write);
    assert_eq!(heavy(MAX_KEPT_ENTRIES - 999).access, Access::TooMuchUnknown);
    let mut full = heavy(MAX_KEPT_ENTRIES - 1_000).kept;
    assert_eq!(full.add_image(&png(4, 5, b"")), Err(NoImage::Full));
}
