//! Chaque borne, à sa valeur exacte puis un de plus.

use super::*;
use crate::random::Dice;
use kyf_format::*;
use kyf_model::*;

const MEGABYTE: usize = 1024 * 1024;

fn many(count: usize, item: impl Fn(usize) -> String) -> String {
    (0..count).map(item).collect::<Vec<_>>().join(",")
}

fn device(rank: usize, more: &str) -> String {
    format!(r#"{{"id":"d{rank}","kind":"","at":[0,0]{more}}}"#)
}

#[test]
fn les_listes_ont_leurs_bornes() {
    let devices = |count: usize| format!(r#"{{"devices":[{}]}}"#, many(count, |rank| device(rank, "")));
    let on_one = |list: String| format!(r#"{{"devices":[{}]{list}}}"#, device(0, ""));
    let link = |rank: usize, points: usize| {
        let points = many(points, |_| "[0,0]".to_owned());
        format!(r#"{{"id":"l{rank}","a":["d0"],"b":["d0"],"points":[{points}]}}"#)
    };
    let links = |count: usize, points: usize| {
        on_one(format!(
            r#","links":[{}]"#,
            many(count, |rank| link(rank, points))
        ))
    };
    let aggregates = |count: usize, members: usize| {
        let members = many(members, |rank| format!(r#""i{rank}""#));
        let one = |rank| format!(r#"{{"id":"p{rank}","device":"d0","members":[{members}]}}"#);
        on_one(format!(r#","aggregates":[{}]"#, many(count, one)))
    };
    let vlans = |count: usize| {
        let one = |rank| format!(r#"{{"id":"v{rank}","number":1}}"#);
        format!(r#"{{"vlans":[{}]}}"#, many(count, one))
    };
    let ports = |devices: usize, count: usize| {
        let ports = many(count, |rank| format!(r#"{{"id":"i{rank}"}}"#));
        let one = |rank| device(rank, &format!(r#","interfaces":[{ports}]"#));
        format!(r#"{{"devices":[{}]}}"#, many(devices, one))
    };
    let full = MAX_ALL_WAYPOINTS / MAX_WAYPOINTS;
    let refused_by_model = |result| match result {
        Err(FormatError::Model(error)) => error.code(),
        other => panic!("{:?}", code(other)),
    };
    for (exact, over) in [
        (devices(MAX_OBJECTS), devices(MAX_OBJECTS + 1)),
        (links(MAX_OBJECTS, 1), links(MAX_OBJECTS + 1, 1)),
        (links(1, MAX_WAYPOINTS), links(1, MAX_WAYPOINTS + 1)),
        (aggregates(MAX_OBJECTS, 1), aggregates(MAX_OBJECTS + 1, 1)),
        (aggregates(1, MAX_MEMBERS), aggregates(1, MAX_MEMBERS + 1)),
        (vlans(MAX_VLANS), vlans(MAX_VLANS + 1)),
        (ports(1, MAX_INTERFACES), ports(1, MAX_INTERFACES + 1)),
    ] {
        assert_eq!(code(open_text(&exact)), "");
        assert_eq!(code(open_text(&over)), "FMT-015");
    }
    assert_eq!(code(open_text(&links(full, MAX_WAYPOINTS))), "");
    assert_eq!(
        refused_by_model(open_text(&links(full + 1, MAX_WAYPOINTS))),
        "MDL-010"
    );
    assert_eq!(code(open_text(&ports(125, 4_000))), "");
    assert_eq!(refused_by_model(open_text(&ports(125, 4_001))), "MDL-010");
}

#[test]
fn les_textes_et_les_nombres_ont_leurs_bornes() {
    let named = |name: usize, kind: usize, id: usize| {
        let text = |count: usize| "é".repeat(count);
        let (name, kind, id) = (text(name), text(kind), "x".repeat(id));
        format!(r#"{{"devices":[{{"id":"{id}","kind":"{kind}","name":"{name}","at":[100000,-1e5]}}]}}"#)
    };
    assert_eq!(code(open_text(&named(MAX_NAME, MAX_KIND, MAX_ID))), "");
    assert_eq!(code(open_text(&named(MAX_NAME + 1, 1, 1))), "MDL-009");
    assert_eq!(code(open_text(&named(1, MAX_KIND + 1, 1))), "MDL-012");
    assert_eq!(code(open_text(&named(1, 1, MAX_ID + 1))), "MDL-011");
    assert_eq!(code(open_text(&named(1, 1, 0))), "MDL-011");
    let title = |count: usize| format!(r#"{{"title":"{}"}}"#, "é".repeat(count));
    assert_eq!(code(open_text(&title(MAX_TITLE))), "");
    assert_eq!(code(open_text(&title(MAX_TITLE + 1))), "MDL-013");
    let at = |x: &str| format!(r#"{{"devices":[{{"id":"a","kind":"","at":[{x},0]}}]}}"#);
    assert_eq!(code(open_text(&at("100000.000000000001"))), "");
    assert_eq!(code(open_text(&at("100000.0001"))), "MDL-003");
    let link = |more: &str| {
        let ends = r#""a":["d0"],"b":["d0"]"#;
        format!(
            r#"{{"devices":[{}],"links":[{{"id":"l",{ends},{more}}}]}}"#,
            device(0, "")
        )
    };
    assert_eq!(
        code(open_text(&link(r#""bend":2000,"landing":{"vertical":-1e6}"#))),
        ""
    );
    assert_eq!(code(open_text(&link(r#""bend":2001"#))), "MDL-004");
    assert_eq!(
        code(open_text(&link(r#""landing":{"vertical":-1000001}"#))),
        "MDL-004"
    );
}

#[test]
fn les_entrees_ont_leurs_bornes() {
    let sized = |manifest: usize, document: usize| {
        // Des espaces à la fin ne changent rien.
        let padded = |text: &str, size: usize| text.to_owned() + &" ".repeat(size.saturating_sub(text.len()));
        let (manifest, document) = (padded(MANIFEST, manifest), padded("{}", document));
        code(kyf_format::read(&file(&manifest, &document, &[])))
    };
    assert_eq!(sized(MAX_MANIFEST, MAX_DOCUMENT), "");
    assert_eq!(sized(MAX_MANIFEST + 1, 2), "FMT-009");
    assert_eq!(sized(0, MAX_DOCUMENT + 1), "FMT-009");
    // À la borne du fichier, c'est ce qu'il contient qui déborde ; un octet plus loin, c'est lui.
    let sized = |size: usize| {
        let bare = file(MANIFEST, "{}", &[Part::stored("x", b"")]).len();
        let bytes = file(MANIFEST, "{}", &[Part::stored("x", &vec![0; size - bare])]);
        assert_eq!(bytes.len(), size);
        kyf_format::read(&bytes)
    };
    assert_eq!(sized(MAX_FILE), Err(FormatError::TooLarge(Excess::Unpacked)));
    assert_eq!(sized(MAX_FILE + 1), Err(FormatError::TooLarge(Excess::File)));

    let with = |count: usize| {
        let more: Vec<Part> = (0..count)
            .map(|rank| Part::stored(&format!("n/{rank}"), b""))
            .collect();
        kyf_format::read(&file(MANIFEST, "{}", &more))
    };
    assert_eq!(with(MAX_KEPT_COUNT).unwrap().access, Access::Write);
    // Au-delà, on regarde seulement.
    let opened = with(MAX_KEPT_COUNT + 1).unwrap();
    assert_eq!(opened.access, Access::TooMuchUnknown);
    assert!(kyf_format::write(&opened.document, &opened.kept, &opened.routes, None).is_err());
    assert_eq!(with(MAX_ENTRIES - 3).unwrap().access, Access::TooMuchUnknown);
    assert_eq!(code(with(MAX_ENTRIES - 2)), "FMT-009");

    let heavy = |size: usize| {
        let bytes = file(MANIFEST, "{}", &[Part::deflated("a", &vec![0; size])]);
        kyf_format::read(&bytes)
    };
    assert_eq!(heavy(MAX_KEPT_ENTRIES).unwrap().access, Access::Write);
    assert_eq!(
        heavy(MAX_KEPT_ENTRIES + 1).unwrap().access,
        Access::TooMuchUnknown
    );
    let own = MIMETYPE.len() + MANIFEST.len() + 2;
    assert_eq!(heavy(MAX_UNPACKED - own).unwrap().access, Access::TooMuchUnknown);
    assert_eq!(code(heavy(MAX_UNPACKED - own + 1)), "FMT-009");
}

#[test]
fn l_inconnu_a_sa_borne() {
    // Les guillemets, les deux-points et la virgule comptent.
    let with = |size: usize| {
        let field = format!(r#"{{"title":"","x":"{}"}}"#, "y".repeat(size - 7));
        open_text(&field).unwrap()
    };
    let opened = with(MAX_KEPT);
    assert_eq!(opened.access, Access::Write);
    assert_eq!(kyf_format::read(&rewrite(&opened)).unwrap(), opened);
    assert_eq!(with(MAX_KEPT + 1).access, Access::TooMuchUnknown);
    // Morcelé sur des objets, il compte de même.
    let one = |rank: usize| device(rank, &format!(r#","x":"{}""#, "y".repeat(1_000)));
    let spread = |count: usize| open_text(&format!(r#"{{"devices":[{}]}}"#, many(count, one))).unwrap();
    assert_eq!(spread(MAX_KEPT / 1_007).access, Access::Write);
    assert_eq!(spread(MAX_KEPT / 1_007 + 1).access, Access::TooMuchUnknown);
    let manifest = |size: usize| {
        let manifest = format!(r#"{{"format":1,"x":"{}"}}"#, "y".repeat(size - 7));
        kyf_format::read(&file(&manifest, "{}", &[])).unwrap().access
    };
    assert_eq!(manifest(MAX_MANIFEST / 2), Access::Write);
    assert_eq!(manifest(MAX_MANIFEST / 2 + 1), Access::TooMuchUnknown);
}

/// Des caractères au hasard, qui ne se compressent presque pas.
fn noise(dice: &mut Dice, count: usize) -> String {
    (0..count)
        .map(|_| char::from(b'#' + dice.next(57) as u8))
        .collect()
}

/// Un document de noms au hasard, le plus gros possible à une interface près.
fn full_document(dice: &mut Dice) -> Document {
    let port = |dice: &mut Dice, rank: usize| Interface {
        address: Some(noise(dice, MAX_SHORT_TEXT)),
        ..Interface::new(ObjectId::new(format!("i{rank:04}")), noise(dice, MAX_SHORT_TEXT))
    };
    let device = |dice: &mut Dice, rank: usize, count: usize| {
        let ports = (0..count).map(|rank| port(dice, rank)).collect();
        Device {
            interfaces: ports,
            ..Device::new(ObjectId::new(format!("d{rank:05}")), "", "", Position::default())
        }
    };
    let size = |devices: Vec<Device>| Document::new("", devices, vec![]).unwrap().size();
    let empty = size(vec![]);
    let bare = size(vec![device(dice, 0, 0)]) - empty;
    let one = size(vec![device(dice, 0, 1)]) - empty - bare;
    let each = bare + 1_000 * one;
    let count = (MAX_SIZE - empty) / each;
    let rest = ((MAX_SIZE - empty) % each).saturating_sub(bare) / one;
    let mut devices: Vec<Device> = (0..count).map(|rank| device(dice, rank, 1_000)).collect();
    devices.push(device(dice, count, rest));
    let more = Interface::new(ObjectId::new("de plus"), "\u{1}".repeat(MAX_SHORT_TEXT));
    let mut over = devices.clone();
    over[0].interfaces.push(more);
    assert_eq!(Document::new("", over, vec![]).unwrap_err(), ModelError::TooLarge);
    Document::new("", devices, vec![]).unwrap()
}

/// Un fichier s'ouvre à toutes ses bornes ; puis le schéma grossit jusqu'à la sienne. Il s'enregistre encore, en copie de
/// reprise aussi, et se rouvre.
#[test]
fn tout_ce_qui_s_ouvre_en_ecriture_se_reecrit() {
    let mut dice = Dice(3);
    let field = noise(&mut dice, MAX_KEPT - 7).replace('\\', "/");
    let note = noise(&mut dice, MAX_MANIFEST / 2 - 7).replace('\\', "/");
    let manifest = format!(r#"{{"format":1,"x":"{note}"}}"#);
    let each = MAX_KEPT_ENTRIES / MAX_KEPT_COUNT;
    let name = |rank: usize| format!("{rank:x<200}");
    let mut other = Dice(4);
    let mut bytes = |count: usize| (0..count).map(|_| other.next(256) as u8).collect::<Vec<u8>>();
    let mut more: Vec<Part> = (1..MAX_KEPT_COUNT)
        .map(|rank| Part::stored(&name(rank), &bytes(each)))
        .collect();
    let left = MAX_KEPT_ENTRIES - each * (MAX_KEPT_COUNT - 1);
    more.push(Part::stored(&name(0), &bytes(left)));
    let bytes = file(&manifest, &format!(r#"{{"title":"","x":"{field}"}}"#), &more);
    let opened = kyf_format::read(&bytes).unwrap();
    assert_eq!(opened.access, Access::Write);

    let document = full_document(&mut dice);
    assert!(document.size() <= MAX_SIZE && document.size() > MAX_SIZE - 200);
    let recovery = noise(&mut dice, MAX_RECOVERY);
    let bytes =
        kyf_format::write(&document, &opened.kept, &Routes::new(), Some(recovery.as_bytes())).unwrap();
    println!("{} Mo, le plus gros fichier", bytes.len() / MEGABYTE);
    assert!(bytes.len() > 90 * MEGABYTE && bytes.len() <= MAX_FILE);
    let again = kyf_format::read(&bytes).unwrap();
    assert_eq!(again.access, Access::Write);
    assert!(again.document == document && again.kept == opened.kept);
    assert_eq!(again.recovery.unwrap(), recovery.as_bytes());
}
