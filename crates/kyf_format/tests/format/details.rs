//! Ce que l'on note des équipements, des interfaces, des câbles, des agrégats, des VLAN et du schéma.

use super::*;
use kyf_format::Access;
use kyf_model::*;
use std::sync::Arc;

/// Où va un champ, et le nom de l'objet dans un refus.
const PLACES: [(&str, &str); 7] = [
    ("device", "a.details"),
    ("port", "a / i"),
    ("port vlans", "i.vlans"),
    ("link", "l.details"),
    ("aggregate", "g"),
    ("vlan", "v"),
    ("root", "document.json"),
];

/// Un schéma qui a un objet de chaque sorte, avec ce champ à cette place.
fn with(place: &str, field: &str) -> String {
    let at = |own: &str| if own == place { field } else { "" };
    let then = |own: &str| match at(own) {
        "" => String::new(),
        field => format!(",{field}"),
    };
    format!(
        concat!(
            r#"{{"vlans":[{{"id":"v","number":1{}}}],"#,
            r#""devices":[{{"id":"a","kind":"","at":[0,0],"details":{{{}}},"#,
            r#""interfaces":[{{"id":"i","vlans":{{{}}}{}}}]}},{{"id":"b","kind":"","at":[9,0]}}],"#,
            r#""links":[{{"id":"l","a":["a"],"b":["b"],"details":{{{}}}}}],"#,
            r#""aggregates":[{{"id":"g","device":"a","members":["i"]{}}}]{}}}"#
        ),
        then("vlan"),
        at("device"),
        at("port vlans"),
        then("port"),
        at("link"),
        then("aggregate"),
        then("root"),
    )
}

/// Chaque champ : sa place, son nom, et une valeur d'une sorte qu'il n'accepte pas.
const WRONG: [(&str, &str, &str); 25] = [
    ("device", "hostname", "1"),
    ("device", "serial", "null"),
    ("device", "notes", "[]"),
    ("device", "status", "1"),
    ("device", "criticality", "null"),
    ("device", "tags", r#""pile""#),
    ("device", "tags", "[1]"),
    ("device", "members", "{}"),
    ("device", "properties", "1"),
    ("port", "description", "1"),
    ("port", "poe", "true"),
    ("port", "macs", r#""02:00""#),
    ("port", "moreAddresses", "[null]"),
    ("port", "parent", r#"["i"]"#),
    ("port vlans", "voice", "0"),
    ("port vlans", "voice", "4095"),
    ("link", "lengthM", r#""12""#),
    ("link", "medium", "1"),
    ("link", "status", "{}"),
    ("aggregate", "lacp", "true"),
    ("vlan", "usage", "1"),
    ("vlan", "subnets", r#"[["192.0.2.0/24"]]"#),
    ("root", "description", "1"),
    ("root", "view", "1"),
    ("root", "reviewIgnored", "{}"),
];

#[test]
fn un_champ_illisible_est_nomme() {
    let refused = |text: &str, object: &str, field: &str| {
        let expected = FormatError::InvalidField {
            object: object.to_owned(),
            field: field.to_owned(),
        };
        assert_eq!(open_text(text), Err(expected), "{text}");
    };
    for (place, field, value) in WRONG {
        let object = PLACES.iter().find(|(own, _)| *own == place).unwrap().1;
        refused(&with(place, &format!(r#""{field}":{value}"#)), object, field);
    }
    // Un élément d'une liste sans identifiant.
    for (place, field, object, own) in [
        ("device", r#""members":[1]"#, "a", "members"),
        ("device", r#""members":[{"serial":1}]"#, "a.members", "serial"),
        (
            "device",
            r#""properties":[{"value":"x"}]"#,
            "a.properties",
            "name",
        ),
        ("device", r#""properties":[{"name":""}]"#, "a.properties", "name"),
        (
            "root",
            r#""reviewIgnored":[{}]"#,
            "document.reviewIgnored",
            "rule",
        ),
        (
            "root",
            r#""reviewIgnored":[{"rule":"r","objects":[[]]}]"#,
            "document.reviewIgnored",
            "objects",
        ),
        (
            "root",
            r#""reviewIgnored":[{"rule":"r","objects":[["a","i","x"]]}]"#,
            "document.reviewIgnored",
            "objects",
        ),
    ] {
        refused(&with(place, field), object, own);
    }
}

/// Le code du refus, de ce qui lit ou du modèle.
fn refusal(text: &str) -> &'static str {
    match open_text(text) {
        Err(FormatError::Model(error)) => error.code(),
        other => code(other),
    }
}

#[test]
fn chaque_texte_et_chaque_liste_ont_leur_borne() {
    let device = DeviceDetails::default();
    let (port, link, vlan) = (
        PortDetails::default(),
        LinkDetails::default(),
        VlanDetails::default(),
    );
    let mut texts: Vec<(&str, &str, usize)> = Vec::new();
    texts.extend(device.texts().map(|(key, most, _)| ("device", key, most)));
    texts.extend(port.texts().map(|(key, most, _)| ("port", key, most)));
    texts.extend(link.texts().map(|(key, most, _)| ("link", key, most)));
    texts.extend(vlan.texts().map(|(key, most, _)| ("vlan", key, most)));
    texts.push(("root", "description", MAX_LONG_DETAIL));
    assert_eq!(texts.len(), 19 + 2 + 6 + 2 + 1);
    for (place, key, most) in texts {
        let text = |count: usize| with(place, &format!(r#""{key}":"{}""#, "é".repeat(count)));
        assert_eq!(refusal(&text(most)), "", "{place} {key}");
        assert_eq!(refusal(&text(most + 1)), "MDL-022", "{place} {key}");
        let Err(error) = open_text(&text(most + 1)) else {
            unreachable!()
        };
        assert!(error.to_string().contains(&format!("« {key} »")), "{error}");
    }

    // Le texte d'un élément d'une liste.
    let word = |count: usize| "é".repeat(count);
    for (place, before, after, most) in [
        ("device", r#""tags":[""#, r#""]"#, MAX_TAG),
        ("device", r#""members":[{"name":""#, r#""}]"#, MAX_DETAIL),
        ("device", r#""members":[{"model":""#, r#""}]"#, MAX_DETAIL),
        ("device", r#""members":[{"serial":""#, r#""}]"#, MAX_DETAIL),
        (
            "device",
            r#""properties":[{"name":""#,
            r#""}]"#,
            MAX_PROPERTY_NAME,
        ),
        (
            "device",
            r#""properties":[{"name":"x","value":""#,
            r#""}]"#,
            MAX_DETAIL,
        ),
        ("port", r#""macs":[""#, r#""]"#, MAX_SHORT_TEXT),
        ("port", r#""moreAddresses":[""#, r#""]"#, MAX_SHORT_TEXT),
        ("vlan", r#""subnets":[""#, r#""]"#, MAX_SHORT_TEXT),
        ("root", r#""reviewIgnored":[{"rule":""#, r#""}]"#, MAX_RULE),
    ] {
        let text = |count: usize| with(place, &format!("{before}{}{after}", word(count)));
        assert_eq!(refusal(&text(most)), "", "{before}");
        assert_eq!(refusal(&text(most + 1)), "MDL-022", "{before}");
    }

    // Le nombre d'éléments.
    for (place, key, one, most) in [
        ("device", "tags", r#""x""#, MAX_TAGS),
        ("device", "members", "{}", MAX_STACK),
        ("device", "properties", r#"{"name":"x"}"#, MAX_PROPERTIES),
        ("port", "macs", r#""x""#, MAX_PORT_ADDRESSES),
        ("port", "moreAddresses", r#""x""#, MAX_PORT_ADDRESSES),
        ("vlan", "subnets", r#""x""#, MAX_SUBNETS),
        ("root", "reviewIgnored", r#"{"rule":"x"}"#, MAX_IGNORED),
    ] {
        let text = |count: usize| with(place, &format!(r#""{key}":[{}]"#, vec![one; count].join(",")));
        assert_eq!(refusal(&text(most)), "", "{key}");
        assert_eq!(refusal(&text(most + 1)), "FMT-015", "{key}");
    }
    let cited = |count: usize| {
        let all = vec![r#"["a"]"#; count].join(",");
        with(
            "root",
            &format!(r#""reviewIgnored":[{{"rule":"x","objects":[{all}]}}]"#),
        )
    };
    assert_eq!(
        (refusal(&cited(MAX_CITED)), refusal(&cited(MAX_CITED + 1))),
        ("", "FMT-015")
    );

    for (place, field, expected) in [
        ("link", r#""lengthM":0"#, ""),
        ("link", r#""lengthM":1e7"#, ""),
        ("link", r#""lengthM":10000000.5"#, "MDL-022"),
        ("link", r#""lengthM":-0.1"#, "MDL-022"),
        ("port", r#""parent":"""#, "MDL-022"),
        ("port", r#""parent":"absente""#, ""),
        ("root", r#""reviewIgnored":[{"rule":""}]"#, "MDL-022"),
        (
            "root",
            r#""reviewIgnored":[{"rule":"x","objects":[[""]]}]"#,
            "MDL-022",
        ),
        (
            "root",
            r#""reviewIgnored":[{"rule":"x","objects":[["a",""]]}]"#,
            "MDL-022",
        ),
        (
            "root",
            r#""reviewIgnored":[{"rule":"x","objects":[["absent"]]}]"#,
            "",
        ),
    ] {
        assert_eq!(refusal(&with(place, field)), expected, "{field}");
    }
}

/// Vide ou par défaut, un détail vaut un détail absent.
#[test]
fn un_detail_vide_ne_s_ecrit_pas() {
    let bare = open_text(&with("", "")).unwrap();
    for (place, field) in [
        (
            "device",
            r#""serial":"","status":"active","tags":[],"members":[]"#,
        ),
        ("port", r#""description":"","macs":[]"#),
        ("link", r#""notes":"","status":"active""#),
        ("vlan", r#""usage":"","subnets":[]"#),
        ("root", r#""description":"","view":"physical","reviewIgnored":[]"#),
    ] {
        let opened = open_text(&with(place, field)).unwrap();
        assert_eq!(opened, bare, "{place}");
        assert!(opened.document.devices()[0].details.is_none());
    }
    let text = text_of(&rewrite(&bare));
    assert!(!text.contains("details") && !text.contains("view"), "{text}");
}

/// L'inconnu demeure à chaque niveau, même là où rien d'autre n'est dit.
#[test]
fn l_inconnu_demeure_a_chaque_niveau() {
    for (place, field) in [
        ("device", r#""colour":"gris""#),
        ("device", r#""status":"retired","criticality":"vital""#),
        (
            "device",
            r#""members":[{"name":"M1"},{"name":"M1","priority":15}]"#,
        ),
        ("device", r#""properties":[{"name":"x","unit":"W"}]"#),
        ("port", r#""poe":"30 W","mtu":9000"#),
        ("port vlans", r#""voice":5,"qos":[1]"#),
        ("link", r#""status":"cut","colour":1"#),
        ("aggregate", r#""lacp":"auto","hash":"l3""#),
        ("vlan", r#""usage":"Caisses","vxlan":5010"#),
        ("root", r#""view":"rack""#),
        (
            "root",
            r#""reviewIgnored":[{"rule":"inconnue","objects":[["a","i"]],"until":"demain"}]"#,
        ),
    ] {
        let opened = open_text(&with(place, field)).unwrap();
        assert_eq!(opened.access, Access::Write);
        let again = rewrite(&opened);
        let text = text_of(&again);
        // Deux membres qui disent la même chose : le premier reprend l'inconnu.
        let field = field.replace(
            r#"{"name":"M1"},{"name":"M1","priority":15}"#,
            r#"{"name":"M1","priority":15},{"name":"M1"}"#,
        );
        assert!(text.replace('\n', "").contains(&field), "{field}\n{text}");
        let second = kyf_format::read(&again).unwrap();
        assert_eq!(second.document, opened.document);
        assert!(rewrite(&second) == again, "{place} {field}");
        // Un usage est un texte : il n'est pas inconnu.
        assert!(opened.kept.has_unknown(), "{place} {field}");
    }
}

fn device_of(document: &Document) -> DeviceDetails {
    let details = document.devices()[0].details.as_deref();
    details.cloned().unwrap_or_default()
}

/// Le même schéma, dont le premier équipement a ces détails.
fn told(document: &Document, details: DeviceDetails) -> Document {
    let mut devices = document.devices().to_vec();
    devices[0].details = noted(details);
    let made = Document::new(document.title(), devices, document.links().to_vec()).unwrap();
    made.with_aggregates(document.aggregates().to_vec())
        .and_then(|made| made.with_vlans(document.vlans().to_vec()))
        .and_then(|made| made.with_ignored(document.ignored().to_vec()))
        .unwrap()
}

/// Un objet sans identifiant garde son inconnu où qu'il aille, le perd si on le modifie, et le retrouve par « Annuler ».
#[test]
fn un_objet_sans_identifiant_garde_son_inconnu() {
    let text = with(
        "device",
        r#""members":[{"name":"M1","p":1},{"name":"M2","p":2},{"name":"M2","p":3},{"name":"M4"}]"#,
    );
    let opened = open_text(&text).unwrap();
    let start = &opened.document;
    let members = |change: fn(&mut Vec<Member>)| {
        let mut details = device_of(start);
        change(&mut details.members);
        let text = text_of(&save(&told(start, details), &opened.kept, &Routes::new()));
        let from = text.find(r#""members":["#).unwrap() + 11;
        text[from..].split(']').next().unwrap().to_owned()
    };
    let whole = r#"{"name":"M1","p":1},{"name":"M2","p":2},{"name":"M2","p":3},{"name":"M4"}"#;
    assert_eq!(members(|_| {}), whole);
    assert_eq!(
        members(|all| all.reverse()),
        r#"{"name":"M4"},{"name":"M2","p":2},{"name":"M2","p":3},{"name":"M1","p":1}"#
    );
    assert_eq!(
        members(|all| _ = all.remove(0)),
        r#"{"name":"M2","p":2},{"name":"M2","p":3},{"name":"M4"}"#
    );
    assert_eq!(
        members(|all| all[0].serial = "S".to_owned()),
        r#"{"name":"M1","serial":"S"},{"name":"M2","p":2},{"name":"M2","p":3},{"name":"M4"}"#
    );
    // Une propriété qui dirait la même chose qu'un membre n'en reçoit rien.
    let mut details = device_of(start);
    details.members.clear();
    details.properties = vec![Property {
        name: "M1".to_owned(),
        value: String::new(),
    }];
    let text = text_of(&save(&told(start, details), &opened.kept, &Routes::new()));
    assert!(text.contains(r#""properties":[{"name":"M1"}]"#), "{text}");
}

/// Comment un agrégat se négocie : un mot s'il est dit, rien s'il ne l'est pas, et l'un ne devient jamais l'autre.
#[test]
fn un_agregat_ne_devient_pas_statique_sans_le_dire() {
    for (field, wanted) in [
        ("", None),
        (r#""lacp":"active""#, Some(Lacp::Active)),
        (r#""lacp":"passive""#, Some(Lacp::Passive)),
        (r#""lacp":"static""#, Some(Lacp::Static)),
    ] {
        let opened = open_text(&with("aggregate", field)).unwrap();
        assert_eq!(opened.document.aggregates()[0].lacp, wanted, "{field}");
        assert!(opened.kept.is_empty());
        let text = text_of(&rewrite(&opened));
        assert!(
            text.contains(field) && text.contains("lacp") == wanted.is_some(),
            "{text}"
        );
        assert_eq!(kyf_format::read(&rewrite(&opened)).unwrap(), opened);
    }
}

/// Un mot inconnu part quand on choisit à sa place, et revient si le choix s'annule.
#[test]
fn un_choix_oublie_le_mot_inconnu_de_son_detail() {
    let mut text = with("device", r#""status":"retired","criticality":"vital""#);
    for (from, to) in [
        (
            r#""b":["b"],"details":{}"#,
            r#""b":["b"],"details":{"status":"cut"}"#,
        ),
        (r#""members":["i"]"#, r#""members":["i"],"lacp":"auto""#),
    ] {
        assert!(text.contains(from));
        text = text.replace(from, to);
    }
    text = text.replacen('{', r#"{"view":"rack","#, 1);
    let opened = open_text(&text).unwrap();
    let start = &opened.document;
    let words = ["retired", "vital", "cut", "auto", "rack"];
    let mut links = start.links().to_vec();
    links[0].details = noted(LinkDetails {
        status: Status::Down,
        ..LinkDetails::default()
    });
    let linked = Document::new("", start.devices().to_vec(), links).unwrap();
    let linked = linked
        .with_aggregates(start.aggregates().to_vec())
        .unwrap()
        .with_vlans(start.vlans().to_vec())
        .unwrap();
    let mut groups = start.aggregates().to_vec();
    groups[0].lacp = Some(Lacp::Passive);
    let changes = [
        told(
            start,
            DeviceDetails {
                status: Status::Planned,
                ..DeviceDetails::default()
            },
        ),
        told(
            start,
            DeviceDetails {
                criticality: Some(Criticality::Normal),
                ..DeviceDetails::default()
            },
        ),
        linked,
        start.clone().with_aggregates(groups).unwrap(),
        start.clone().with_view(View::Logical),
    ];
    for (rank, after) in changes.iter().enumerate() {
        let forgotten = opened.kept.replaced_by(&start.changes_to(after));
        let mut kept = opened.kept.clone();
        kept.forget(&forgotten);
        let text = text_of(&save(start, &kept, &Routes::new()));
        for (other, word) in words.iter().enumerate() {
            assert_eq!(text.contains(word), other != rank, "{word}\n{text}");
        }
        kept.give_back(&forgotten);
        assert!(save(start, &kept, &Routes::new()) == rewrite(&opened), "{rank}");
    }
}

/// Seul, chaque détail se compte sans en oublier un octet, et sans en compter beaucoup trop.
#[test]
fn chaque_detail_compte_dans_la_taille() {
    let bare = open_text(&with("", "")).unwrap().document;
    let written = |document: &Document| text_of(&save(document, &Kept::default(), &Routes::new())).len();
    let (size, length) = (bare.size(), written(&bare));
    for (place, field) in [
        ("device", r#""hostname":"a""#),
        ("device", r#""notes":"a""#),
        ("device", r#""status":"maintenance""#),
        ("device", r#""criticality":"important""#),
        ("device", r#""tags":["","a"]"#),
        ("device", r#""members":[{},{"serial":"a"}]"#),
        (
            "device",
            r#""properties":[{"name":"a"},{"name":"a","value":"b"}]"#,
        ),
        ("port", r#""description":"a""#),
        ("port", r#""poe":"a""#),
        ("port", r#""macs":["a","b"]"#),
        ("port", r#""moreAddresses":["a"]"#),
        ("port", r#""parent":"i""#),
        ("port vlans", r#""voice":4094"#),
        ("link", r#""name":"a""#),
        ("link", r#""status":"maintenance""#),
        ("link", r#""lengthM":0.12345678901234567e-300"#),
        ("aggregate", r#""lacp":"passive""#),
        ("aggregate", r#""lacp":"static""#),
        ("vlan", r#""usage":"a""#),
        ("vlan", r#""subnets":["a","b"]"#),
        ("root", r#""description":"a""#),
        ("root", r#""view":"virtualization""#),
        (
            "root",
            r#""reviewIgnored":[{"rule":"a"},{"rule":"b","objects":[["a"],["a","i"]]}]"#,
        ),
    ] {
        let document = open_text(&with(place, field)).unwrap().document;
        let (counted, more) = (document.size() - size, written(&document) - length);
        assert!(
            counted >= more && counted <= more + 12,
            "{field} : {counted}, {more}"
        );
    }
}

/// Un objet change sans que ses voisins recopient leurs détails.
#[test]
fn une_copie_partage_les_details() {
    let opened = open_text(&with("device", r#""serial":"S1""#)).unwrap();
    let copy = opened.document.clone();
    let of = |document: &Document| Arc::as_ptr(document.devices()[0].details.as_ref().unwrap());
    assert_eq!(of(&copy), of(&opened.document));
}
