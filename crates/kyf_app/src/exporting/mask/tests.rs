use super::*;
use kyf_model::{
    Area, Course, DeviceDetails, ImageName, Medium, Note, NoteKind, Position, Presence, Relation,
    RelationKind, Trace,
};

const BOTH: Hidden = Hidden {
    names: true,
    addresses: true,
};
const NAMES: Hidden = Hidden {
    names: true,
    addresses: false,
};
const ADDRESSES: Hidden = Hidden {
    names: false,
    addresses: true,
};

/// Un schéma de ces équipements : nom, adresse.
fn plan(title: &str, devices: &[(&str, &str)]) -> Document {
    let devices = devices.iter().enumerate().map(|(rank, (name, address))| {
        let id = ObjectId::new(format!("o{rank}"));
        let mut device = Device::new(id, "switch", *name, Position::default());
        device.address = (!address.is_empty()).then(|| (*address).to_owned());
        device
    });
    Document::new(title, devices.collect(), Vec::new()).unwrap()
}

#[test]
fn un_nom_se_remplace_entier_et_sans_tenir_compte_de_la_casse() {
    let document = plan("", &[("SW-Cœur", ""), ("PC-1", ""), ("Pare-feu Été", "")]);
    let mut mask = Mask::new(&document, NAMES);
    for (text, wanted) in [
        ("vers sw-cœur", "vers Équipement 1"),
        ("SW-CŒUR/Gi0/1", "Équipement 1/Gi0/1"),
        ("PC-1, PC-10", "Équipement 2, PC-10"),
        ("uplink_pc-1_a", "uplink_Équipement 2_a"),
        ("PARE-FEU  ETE", "Équipement 3"),
        ("rien à cacher", "rien à cacher"),
    ] {
        assert_eq!(mask.text(text), wanted, "{text}");
    }
}

/// Le nom d'une page est un texte libre, et son identifiant peut porter un nom : ni l'un ni l'autre ne sort.
#[test]
fn les_pages_se_masquent_et_restent_les_memes() {
    let base = plan("", &[("SW-Quokka", "10.77.12.1"), ("PC-Lyrane", "")]);
    let page = |id: &str, name: &str| Page {
        id: ObjectId::new(id),
        name: name.to_owned(),
    };
    let pages = vec![
        page("page quokka", "Autour de SW-Quokka"),
        page("lyrane", "10.77.12.1"),
        page("troisième", ""),
    ];
    let mut devices = base.devices().to_vec();
    devices[1].page = Some(ObjectId::new("lyrane"));
    for (device, page) in devices.iter_mut().zip(["lyrane", "page quokka"]) {
        device.elsewhere = vec![Presence {
            page: ObjectId::new(page),
            position: Position { x: 5.0, y: 6.0 },
        }];
    }
    let mut link = Link::new(
        ObjectId::new("câble quokka"),
        devices[0].id.clone(),
        devices[1].id.clone(),
        Medium::Copper,
    );
    link.page = Some(ObjectId::new("lyrane"));
    link.elsewhere = vec![Trace {
        page: ObjectId::new("page quokka"),
        waypoints: Vec::new(),
        landing: None,
        bend: Some(4.0),
    }];
    let before = Document::paged("", pages, devices, vec![link]).unwrap();
    assert_eq!(
        free_texts(&before)
            .filter(|(place, _)| *place == Some(Place::PageName))
            .count(),
        3
    );
    let masked = Mask::new(&before, BOTH).document(&before, &|| false).unwrap();
    let renamed = Renamed::new(&masked).unwrap();
    let after = &renamed.document;
    let text = format!("{after:?}").to_lowercase();
    for secret in ["quokka", "lyrane", "10.77", "troisième"] {
        assert!(!text.contains(secret), "{secret} : {text}");
    }
    assert_eq!(after.pages().len(), 3);
    assert_eq!(after.pages()[0].name, "Autour de Équipement 1");
    // Chacun est resté sur ses pages, à sa place.
    for (old, new) in before.devices().iter().zip(after.devices()) {
        for page in 0..3 {
            assert_eq!(before.place_on(old, page), after.place_on(new, page));
        }
    }
    let (old, new) = (&before.links()[0], &after.links()[0]);
    assert_eq!(
        before.page_rank(old.page.as_ref()),
        after.page_rank(new.page.as_ref())
    );
    assert_eq!(new.elsewhere[0].page, after.pages()[0].id);
    assert_eq!(new.elsewhere[0].bend, Some(4.0));
}

/// Les zones, les notes et les relations sont des textes libres comme les autres.
#[test]
fn les_zones_les_notes_et_les_relations_se_masquent() {
    let base = plan("", &[("SW-Quokka", "10.77.12.1"), ("PC-Lyrane", "")]);
    let secret = |text: &str| ObjectId::new(text);
    let page = |id: &str| Page {
        id: secret(id),
        name: String::new(),
    };
    let mut devices = base.devices().to_vec();
    devices[1].group = Some(secret("lot quokka"));
    let size = kyf_model::Extent {
        width: 10.0,
        height: 10.0,
    };
    let area = Area {
        name: "Baie de SW-Quokka".to_owned(),
        page: Some(secret("page lyrane")),
        group: Some(secret("lot quokka")),
        ..Area::new(secret("zone quokka"), Position::default(), size)
    };
    let text = "Accès par 10.77.12.1\n\nvoir pc-lyrane\n  et rien d'autre";
    let mut note = Note::new(secret("lyrane"), NoteKind::Info, text, Position::default());
    note.group = Some(secret("autre lot"));
    note.image = ImageName::parse(&format!("images/{}.png", "ab".repeat(32)));
    let split = Note::new(secret("n"), NoteKind::Text, "SW\nQuokka", Position::default());
    let (a, b) = (devices[0].id.clone(), devices[1].id.clone());
    let mut relation = Relation::new(secret("de quokka"), RelationKind::Hosting, a, b);
    relation.name = "Quokka héberge PC-Lyrane".to_owned();
    relation.elsewhere = vec![Course {
        page: secret("page lyrane"),
        waypoints: vec![Position { x: 7.0, y: 8.0 }],
    }];
    let before = Document::paged("", vec![page("p"), page("page lyrane")], devices, vec![])
        .and_then(|document| document.with_areas(vec![area]))
        .and_then(|document| document.with_notes(vec![note, split]))
        .and_then(|document| document.with_relations(vec![relation]))
        .unwrap();
    let mut mask = Mask::new(&before, BOTH);
    let masked = mask.document(&before, &|| false).unwrap();
    assert_eq!(
        masked.notes()[0].text,
        "Accès par Adresse 1\n\nvoir Équipement 2\n  et rien d'autre"
    );
    // Coupé par une fin de ligne, un nom se reconnaît quand même.
    assert_eq!(masked.notes()[1].text, "Équipement 1");
    assert_eq!(masked.areas()[0].name, "Baie de Équipement 1");
    assert_eq!(masked.relations()[0].name, "Quokka héberge Équipement 2");
    // « Quokka » seul se voit encore : c'est dit.
    assert!(mask.left().iter().any(|one| one.text == "Quokka"));

    let mut whole = masked.relations()[0].clone();
    whole.name = String::new();
    let masked = masked.with_relations(vec![whole]).unwrap();
    let after = Renamed::new(&masked).unwrap().document;
    let text = format!("{after:?}").to_lowercase();
    for secret in ["quokka", "lyrane", "10.77", "lot", "kind: png"] {
        assert!(!text.contains(secret), "{secret} : {text}");
    }
    // Les mêmes groupes, les mêmes pages et les mêmes bouts.
    assert_eq!(after.devices()[1].group, after.areas()[0].group);
    assert_ne!(after.areas()[0].group, after.notes()[0].group);
    assert!(after.notes()[0].group.is_some() && after.notes()[1].group.is_none());
    assert_eq!(after.areas()[0].page.as_ref(), Some(&after.pages()[1].id));
    let relation = &after.relations()[0];
    assert_eq!(relation.elsewhere[0].page, after.pages()[1].id);
    assert_eq!(
        (&relation.a, &relation.b),
        (&after.devices()[0].id, &after.devices()[1].id)
    );
}

#[test]
fn le_plus_long_nom_passe_en_premier() {
    let document = plan("", &[("SW-1", ""), ("SW-1-A", "")]);
    let mut mask = Mask::new(&document, NAMES);
    assert_eq!(mask.text("SW-1-A puis SW-1"), "Équipement 2 puis Équipement 1");
}

/// « SW » n'abîme pas « SWITCH », et ce qui reste lisible est dit.
#[test]
fn un_nom_court_ou_courant_ne_se_remplace_pas_ailleurs_et_se_dit() {
    let document = plan(
        "SWITCH, SW et port 1",
        &[("SW", ""), ("Port", ""), ("1", ""), ("Core", "")],
    );
    let mut mask = Mask::new(&document, NAMES);
    let masked = mask.document(&document, &|| false).unwrap();
    assert_eq!(masked.title(), "SWITCH, SW et port 1");
    let names: Vec<&str> = masked.devices().iter().map(|device| &*device.name).collect();
    assert_eq!(
        names,
        ["Équipement 1", "Équipement 2", "Équipement 3", "Équipement 4"]
    );
    let left: Vec<_> = mask.left().into_iter().map(|one| (one.text, one.count)).collect();
    assert_eq!(
        left,
        [("1".to_owned(), 1), ("port".to_owned(), 1), ("SW".to_owned(), 1)]
    );
}

#[test]
fn un_nom_pris_dans_un_mot_plus_long_se_dit() {
    let document = plan("", &[("SW-Core", "")]);
    let mut mask = Mask::new(&document, NAMES);
    assert_eq!(mask.text("SW-Core2 et SW-Core"), "SW-Core2 et Équipement 1");
    let left = mask.left();
    assert_eq!(left.len(), 1);
    assert_eq!(
        (&*left[0].text, &*left[0].example),
        ("SW-Core", "SW-Core2 et Équipement 1")
    );
    // Rien de cela dans un journal.
    assert!(!format!("{left:?}").contains("Core"));
}

#[test]
fn la_meme_valeur_a_le_meme_remplacant() {
    let document = plan(
        "",
        &[("SW", "10.0.0.1/24"), ("sw", "10.0.0.2"), ("PC", "010.0.0.1")],
    );
    let mut mask = Mask::new(&document, BOTH);
    let masked = mask.document(&document, &|| false).unwrap();
    let all: Vec<_> = masked
        .devices()
        .iter()
        .map(|device| (&*device.name, device.address.as_deref().unwrap()))
        .collect();
    assert_eq!(
        all,
        [
            ("Équipement 1", "Adresse 1"),
            ("Équipement 1", "Adresse 2"),
            ("Équipement 2", "Adresse 1")
        ]
    );
}

#[test]
fn une_adresse_se_reconnait_dans_toutes_ses_ecritures() {
    let document = plan(
        "",
        &[("A", "10.0.99.1/24"), ("B", "2001:db8::a:1"), ("C", "dhcp")],
    );
    let mut mask = Mask::new(&document, ADDRESSES);
    for (text, wanted) in [
        ("10.0.99.1", "Adresse 1"),
        ("via 10.0.99.1/24.", "via Adresse 1."),
        ("10.0.99.1/255.255.255.0", "Adresse 1"),
        ("10.0.99.1 255.255.255.0", "Adresse 1"),
        (
            "10.0.99.10-20 puis 10.0.99.1-10.0.99.1",
            "Adresse 4 puis Adresse 1-Adresse 1",
        ),
        ("010.000.099.001", "Adresse 1"),
        ("ip-10-0-99-1", "ip-Adresse 1"),
        ("Gi1_10_0_99_1", "Gi1_Adresse 1"),
        ("[2001:0DB8:0000:0000:0000:0000:000A:0001]", "[Adresse 2]"),
        ("2001:db8:0:0::A:1/64", "Adresse 2"),
        ("::ffff:10.0.99.1", "Adresse 1"),
        // « dhcp » n'est l'adresse de personne : il se remplace dans son champ seulement.
        ("dhcp", "dhcp"),
        // Une adresse que personne n'a n'en dit pas moins le réseau.
        ("LAN 10.0.99.0/24", "LAN Adresse 5"),
        ("LAN 10.0.99.x", "LAN Adresse 5"),
        ("version 2.10.5", "version 2.10.5"),
        ("00:1a:2b:3c:4d:5e", "00:1a:2b:3c:4d:5e"),
        ("14:30", "14:30"),
    ] {
        assert_eq!(mask.text(text), wanted, "{text}");
    }
}

/// Ce que devient une valeur masquée dans un texte.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fate {
    /// Elle n'y est plus.
    Gone,
    /// Elle y est encore, et la fenêtre le dit.
    Told,
}
use Fate::{Gone, Told};

/// Un équipement (nom, adresse), puis des textes, ce qui le trahirait dans chacun, et ce que cela devient.
type Case = (
    (&'static str, &'static str),
    &'static [(&'static str, &'static str, Fate)],
);

/// La règle : une valeur masquée n'est plus dans le texte, ou la fenêtre le dit. Les cas de l'audit du 31 décembre, un par ligne.
const CASES: &[Case] = &[
    (
        ("SW-Core-01", ""),
        &[
            ("vers SW-Core-01", "core", Gone),
            ("sw-côre-01", "core", Gone),
            ("SW-Co\u{302}re-01", "core", Gone),
            ("SW\u{ad}-Core-01", "core", Gone),
            ("SW-\nCore-01", "core", Gone),
            ("SW Core 01", "core", Gone),
            ("SW_Core_01", "core", Gone),
            ("SWCore01", "core", Gone),
            ("SW\u{2011}Core\u{2011}01", "core", Gone),
            ("SW–Core–01", "core", Gone),
            ("SW -\u{a0}Core-01", "core", Gone),
            ("SW-Core-01.agence.lan", "agence", Told),
            ("SW-Core-1", "core", Told),
            ("Core-01", "core", Told),
            ("SW-Core-01A", "core", Told),
            ("xSW-Core-01", "core", Told),
            ("SW-Core", "core", Told),
        ],
    ),
    (
        ("srv-paie.banque.lan", ""),
        &[
            ("vers srv-paie.banque.lan:443", "paie", Gone),
            ("vers srv-paie", "paie", Gone),
            ("SRV-PAIE eth0", "paie", Gone),
            ("srv-paie.banque.lan.", "paie", Gone),
            ("zone banque.lan", "banque", Told),
        ],
    ),
    (
        ("SW Cœur  Lyrane", ""),
        &[
            ("sw\u{a0}cœur lyrane", "lyrane", Gone),
            ("SW COEUR LYRANE", "lyrane", Gone),
            ("Cœur Lyrane", "lyrane", Told),
        ],
    ),
    (
        ("Škoda-Łódź", ""),
        &[
            ("SKODA-LODZ", "skoda", Gone),
            ("škoda-łódź", "skoda", Gone),
            ("S\u{30c}koda-Łódź", "skoda", Gone),
        ],
    ),
    (("Straße-1", ""), &[("STRASSE-1", "strasse", Gone)]),
    (("ＡＣＭＥ-9", ""), &[("ACME-9", "acme", Gone)]),
    (
        ("B2", ""),
        &[
            ("B2 eth0", "b2", Told),
            ("B2bis", "b2", Told),
            ("SW-B2_x", "b2", Told),
        ],
    ),
    (("ZED", ""), &[("ZED2", "zed", Told), ("sur ZED", "zed", Gone)]),
    (("SW", ""), &[("SWITCHS de SW", "de sw", Told)]),
    (("Paris", ""), &[("Parisud", "paris", Told)]),
    (
        ("PC", "10.0.99.1/24"),
        &[
            ("10.0.99.1", "99", Gone),
            ("10.0.99.1 /24", "24", Gone),
            ("10.0.99.1 255.255.255.0", "255", Gone),
            ("10.0.99.0/255.255.255.0", "255", Gone),
            ("10.0.99", "99", Told),
            ("LAN 10.0.99.", "99", Told),
            ("10.0.99.10-20", "20", Gone),
            ("10.0.99.10–20", "20", Gone),
            ("10.0.99.1-10.0.99.50", "99", Gone),
            ("10.0.x.x", "10.0", Told),
            ("10.0.99.xx", "99", Gone),
            ("10 .0.99.1", "99", Gone),
            ("10.0.99 .1", "99", Gone),
            ("10. 0. 99. 1", "99", Gone),
            ("10,0,99,1", "99", Gone),
            ("10 0 99 1", "99", Gone),
            ("10.0.99[.]1", "99", Gone),
            ("10[.]0[.]99[.]7", "99", Gone),
            ("10.0.99.{1,2}", "99", Told),
            ("10.0.99.1x", "99", Gone),
            ("ip-10-0-99-1", "99", Gone),
            ("ip-10-0-99-7", "99", Gone),
            ("10_0_99_7", "99", Gone),
            ("1.99.0.10.in-addr.arpa", "99", Gone),
            ("99.0.10.in-addr.arpa", "99", Told),
            ("9.0.10.in-addr.arpa", "9.0.10", Told),
            ("::ffff:0a00:6301", "6301", Gone),
            ("SW10.0.99.1", "99", Gone),
            ("10․0․99․1", "99", Gone),
            ("10。0。99。1", "99", Gone),
            ("１０.0.99.1", "99", Gone),
            ("１０．０．９９．１", "99", Gone),
            ("10.0.99.1:443", "99", Gone),
            ("http://10.0.99.1/a", "99", Gone),
            ("10.0.99.1%24", "99", Gone),
            ("10.0.99.1/24.5", "99", Gone),
            ("10.0.99.1234", "99", Told),
            ("srv10-0-99-7", "99", Told),
            ("VLAN10_0_99_7", "99", Told),
            ("10-0-99", "99", Told),
            ("10_0_99", "99", Told),
            ("10,0,99", "99", Told),
            ("10 0 99", "99", Told),
            ("10 0 99 7", "99", Told),
            ("10,0,99,7", "99", Told),
            ("10-0-99-x", "99", Told),
            ("10.0-99.7", "99", Told),
            ("10, 0, 99, 7", "99", Told),
            ("(10)(0)(99)(7)", "99", Told),
            ("10..0..99..7", "99", Told),
            ("10 - 0 - 99 - 7", "99", Told),
            ("10·0·99·1", "99", Told),
            ("10/0/99/7", "99", Told),
        ],
    ),
    (
        ("PC", "2001:db8:77::12/64"),
        &[
            ("2001:db8:77::12", "77", Gone),
            ("2001:DB8:77:0:0:0:0:12", "77", Gone),
            ("GW:2001:db8:77::12", "77", Gone),
            ("MGMT:2001:db8:77::12", "77", Gone),
            ("IPv6:2001:db8:77::12", "77", Gone),
            ("gateway2001:db8:77::12", "77", Gone),
            ("LAN:fe80::77", "77", Gone),
            ("a2001:db8:77::12", "77", Gone),
            ("2001:db8:77:", "77", Told),
            ("2001:db8:77", "77", Told),
            ("2001:db8:77:0", "77", Told),
            ("2001:db8:77::/48", "77", Gone),
            ("2001:db8:77::x", "77", Gone),
            ("2001:db8:77:0:0:0:0:12:443", "77", Gone),
            ("[2001:db8:77::12]:443", "77", Gone),
            ("2001-db8-77--12.ipv6-literal.net", "77", Gone),
            ("2001-db8-77--13.ipv6-literal.net", "77", Told),
            ("2.1.0.0.7.7.0.0.8.b.d.0.1.0.0.2.ip6.arpa", "7.7", Gone),
            ("64:ff9b::10.0.77.1", "77", Gone),
            ("fe80::77%eth0", "77", Gone),
            ("2001:db8", "db8", Told),
            ("2001:0DB8", "db8", Told),
            ("2001-db8-77", "77", Told),
            ("2001_db8_77__12", "77", Told),
            ("2001 db8 77 12", "77", Told),
            ("2001 : db8 : 77", "77", Told),
            ("gw2001:db8", "db8", Told),
        ],
    ),
    (
        ("PC", "GW:2001:db8:77::12"),
        &[("voir 2001:db8:77::12 et 10.0.99.2", "77", Gone)],
    ),
    // Un nom dans le champ d'une adresse.
    (
        ("PC", "srv-paie.banque.lan"),
        &[
            ("https://srv-paie.banque.lan/x", "paie", Gone),
            ("srv-paie", "paie", Told),
            ("SRV PAIE", "paie", Told),
            ("banque.lan", "banque", Told),
            ("srv-paie.banque.lan2", "paie", Told),
        ],
    ),
    (("PC", "10.0.99.1 (Lyrane)"), &[("vers Lyrane", "lyrane", Told)]),
    (("PC", "B2"), &[("B2 eth0", "b2", Told)]),
    (
        ("SW-Lyrane-01", ""),
        &[
            ("SwitchLyrane", "lyrane", Told),
            ("SwitchLyranes", "lyrane", Told),
            ("MaLy-rane2", "rane", Told),
        ],
    ),
    (
        ("4501-22", ""),
        &[
            ("vers 4501-22", "4501", Gone),
            ("4501 22", "4501", Told),
            ("4501/22", "4501", Told),
            ("4501 : 22", "4501", Told),
            ("450122", "4501", Told),
            ("inv4501-22", "4501", Told),
        ],
    ),
    (("450122", ""), &[("4501-22", "4501", Told)]),
    // Un nom collé : ses mots se cherchent aux majuscules, et un long mot d'un texte se cherche dans le nom.
    (
        ("SrvLyrane", ""),
        &[
            ("vers srvlyrane", "lyrane", Gone),
            ("vers Lyrane", "lyrane", Told),
            ("Lyranes", "lyrane", Told),
            ("PaieLyrane", "lyrane", Told),
        ],
    ),
    (
        ("srvlyrane01", ""),
        &[
            ("vers Lyrane", "lyrane", Told),
            ("LYRANE_2", "lyrane", Told),
            ("Lyranes", "lyrane", Told),
            ("ClientLyrane", "lyrane", Told),
        ],
    ),
    (("SwitchLyrane", ""), &[("baie Lyrane", "lyrane", Told)]),
    (
        ("LyranePaie", ""),
        &[("Lyrane", "lyrane", Told), ("la paie", "paie", Told)],
    ),
    (
        ("SW-LyraneParis", ""),
        &[
            ("Lyrane", "lyrane", Told),
            ("vers Paris", "paris", Told),
            ("lyrane paris", "lyrane", Told),
        ],
    ),
    (
        ("SWPaie", ""),
        &[("Paie", "paie", Told), ("ClientPaie", "paie", Told)],
    ),
    (("srv-paie", ""), &[("ClientPaie", "paie", Told)]),
    (("ÉtéPaie", ""), &[("Paie", "paie", Told)]),
    // Un nombre de quatre chiffres ou plus dit de qui l'on parle.
    (
        ("Client 88412", ""),
        &[
            ("88412", "88412", Told),
            ("dossier 88412", "88412", Told),
            ("Client88412", "88412", Gone),
            ("n88412b", "88412", Told),
        ],
    ),
    (("SW-75013", ""), &[("site 75013", "75013", Told)]),
    (("4501-22", ""), &[("salle 4501", "4501", Told)]),
    (
        ("PC", "10.0.99.1 (SrvLyrane)"),
        &[("vers Lyrane", "lyrane", Told)],
    ),
];

#[test]
fn une_valeur_masquee_n_y_est_plus_ou_la_fenetre_le_dit() {
    let mut wrong = Vec::new();
    for &(own, texts) in CASES {
        let hidden = if own.1.is_empty() { NAMES } else { ADDRESSES };
        let document = plan("", &[own]);
        for (text, secret, wanted) in texts {
            let mut mask = Mask::new(&document, hidden);
            let out = mask.text(text);
            let is_there = plain(&out).contains(&plain(secret));
            let left = mask.left();
            let is_told = !left.is_empty();
            let fate = match (is_there, is_told) {
                (false, _) => Some(Gone),
                (true, true) => Some(Told),
                (true, false) => None,
            };
            if fate != Some(*wanted) {
                wrong.push(format!(
                    "{own:?} dans {text:?} : {out:?}, {fate:?} au lieu de {wanted:?}"
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// L'excès contraire : ce qui n'est ni un nom ni une adresse ne change pas, et la fenêtre n'en dit rien.
#[test]
fn ce_qui_n_est_pas_masque_ne_change_pas() {
    let document = plan(
        "",
        &[
            ("SW", "10.0.99.1/24"),
            ("PC-1", "2001:db8:77::12"),
            ("SW-1", "172.16.4.2"),
            ("SW-10", ""),
        ],
    );
    let mut mask = Mask::new(&document, BOTH);
    for text in [
        "SWITCH",
        "SWITCHS",
        "version 1.2.3",
        "v2.10.5",
        "2.5 Gb/s",
        "10.5 Gb/s",
        "100 Mb/s",
        "Gi1/0/24",
        "Gi1-0-1-24",
        "T 10,20,30,40,99",
        "VLAN 10-20",
        "10/100/1000",
        "14:30",
        "le 31/12/2026 à 14:30:00",
        "00:1a:2b:3c:4d:5e",
        "std::cout",
        "std::vector",
        "C::D",
        "a::b",
        "50:06:01:60:3b:a0:12:34",
        "VLAN 10 20 30",
        "ports 1-24",
        "8080:80",
    ] {
        assert_eq!(mask.text(text), text);
        assert_eq!(
            mask.left().len(),
            0,
            "{text} : {:?}",
            mask.left().first().map(|left| &left.text)
        );
    }
    // « SW-10 » n'est pas « SW-1 0/1 ».
    assert_eq!(mask.text("SW-1 0/1"), "Équipement 3 0/1");
}

/// Le même excès autour d'un nom collé et d'un nombre.
#[test]
fn un_nom_colle_n_annonce_pas_les_mots_de_tous() {
    let document = plan(
        "",
        &[
            ("ServeurLyrane", ""),
            ("switchetage", ""),
            ("SW-1001", ""),
            ("Baie 12", ""),
            ("VLANs", ""),
        ],
    );
    let mut mask = Mask::new(&document, BOTH);
    for text in [
        "Serveur", "serveurs", "Switch", "étage 2", "Étages", "rane", "VLAN 12", "Gi10/0/1", "11001",
        "10012", "baie 3", "réseau",
    ] {
        assert_eq!(mask.text(text), text);
        let left = mask.left();
        assert!(
            left.is_empty(),
            "{text} : {:?}",
            left.first().map(|one| &one.text)
        );
    }
}

/// Un mot du catalogue ne dit rien de personne : l'annoncer à chaque export ferait ignorer les autres avis.
#[test]
fn un_mot_du_catalogue_ne_s_annonce_pas() {
    let document = plan(
        "",
        &[("Internet", ""), ("Web", "dhcp"), ("Switch", ""), ("NAS", "")],
    );
    let mut mask = Mask::new(&document, BOTH);
    for text in ["vers Internet", "SRV Web", "Web2", "switch", "en DHCP", "sur NAS"] {
        assert_eq!(mask.text(text), text);
        assert!(mask.left().is_empty(), "{text}");
    }
    let names: Vec<_> = mask.document(&document, &|| false).unwrap().devices().to_vec();
    assert!(names.iter().all(|device| device.name.starts_with("Équipement")));
}

#[test]
fn sans_rien_masquer_le_schema_ne_change_pas() {
    let document = plan("SW  10.0.0.1", &[("SW", "10.0.0.1")]);
    let mut mask = Mask::new(&document, Hidden::default());
    assert_eq!(mask.document(&document, &|| false).unwrap(), document);
}

/// Un nom d'hôte ou de membre dit l'équipement : il se reconnaît dans les autres textes, et ses adresses aussi.
#[test]
fn un_nom_d_hote_vaut_celui_de_son_equipement() {
    let base = plan("", &[("SW-Quokka", ""), ("", ""), ("Zorille", "")]);
    let mut devices = base.devices().to_vec();
    let details = |hostname: &str, members: &[&str]| DeviceDetails {
        hostname: hostname.to_owned(),
        members: members
            .iter()
            .map(|name| kyf_model::Member {
                name: (*name).to_owned(),
                ..kyf_model::Member::default()
            })
            .collect(),
        notes: "srv-fennec, TAPIR_7, membre 2, zorille".to_owned(),
        ..DeviceDetails::default()
    };
    devices[0].details = kyf_model::noted(details("SRV-Fennec.exemple.lan", &["Tapir 7", "Membre 2", " "]));
    // Sans nom, il reçoit un rang par son nom d'hôte ; le troisième porte celui d'un autre équipement.
    devices[1].details = kyf_model::noted(details("hyrax-b", &[]));
    devices[2].details = kyf_model::noted(details("sw-QUOKKA", &[]));
    let before = Document::new("", devices, Vec::new()).unwrap();
    let after = Mask::new(&before, NAMES).document(&before, &|| false).unwrap();
    let own = |rank: usize| after.devices()[rank].details.as_deref().unwrap();
    assert_eq!(own(0).hostname, "Équipement 1");
    assert_eq!(own(0).notes, "Équipement 1, Équipement 1, membre 2, Équipement 2");
    let members: Vec<&str> = own(0).members.iter().map(|one| &*one.name).collect();
    // Un nom blanc n'a rien à cacher.
    assert_eq!(members, ["Membre 1", "Membre 2", " "]);
    assert_eq!(own(1).hostname, "Équipement 3");
    assert_eq!(own(2).hostname, "Équipement 1");
    // Sans masquer les noms, rien ne change.
    let same = Mask::new(&before, ADDRESSES)
        .document(&before, &|| false)
        .unwrap();
    assert_eq!(same, before);
}

/// Un membre de pile nommé par un long nombre : trop courant pour être remplacé partout, mais s'il reste ailleurs, cela se dit.
#[test]
fn un_membre_nomme_par_un_nombre_se_signale_ailleurs() {
    let said = |member: &str, notes: &str| {
        let base = plan("", &[("SW-Quokka", "")]);
        let mut devices = base.devices().to_vec();
        devices[0].details = kyf_model::noted(DeviceDetails {
            members: vec![kyf_model::Member {
                name: member.to_owned(),
                ..kyf_model::Member::default()
            }],
            notes: notes.to_owned(),
            ..DeviceDetails::default()
        });
        let before = Document::new("", devices, Vec::new()).unwrap();
        let mut mask = Mask::new(&before, NAMES);
        let after = mask.document(&before, &|| false).unwrap();
        let own = after.devices()[0].details.as_deref().unwrap();
        assert_eq!(own.members[0].name, "Membre 1", "{member}");
        let left: Vec<String> = mask.left().into_iter().map(|left| left.text).collect();
        (own.notes.clone(), left)
    };
    for member in ["88412", "Membre 88412", "stack-88412"] {
        let (notes, left) = said(member, "contrat 88412, renouvelé");
        assert_eq!(notes, "contrat 88412, renouvelé");
        assert_eq!(left, ["88412"], "{member}");
    }
    // « Membre 2 » se lit dans bien des textes.
    assert_eq!(said("Membre 2", "voir membre 2, 2 alimentations").1, [""; 0]);
    assert_eq!(said("88412", "contrat 188412").1, [""; 0]);
}

/// Un remplaçant plus long que la valeur ne fait pas déborder un champ.
#[test]
fn un_detail_masque_reste_dans_sa_borne() {
    let base = plan("", &[("Zéa", "")]);
    let mut devices = base.devices().to_vec();
    let mut details = DeviceDetails::default();
    for (_, most, text) in details.texts_mut() {
        *text = "Zéa ".repeat(most / 4);
    }
    // Ceux-là se remplacent en entier, et se reconnaîtraient dans les autres.
    for text in [&mut details.hostname, &mut details.gateway, &mut details.dns] {
        text.clear();
    }
    details.tags = vec!["Zéa ".repeat(kyf_model::MAX_TAG / 4)];
    devices[0].details = kyf_model::noted(details);
    let before = Document::new("", devices, Vec::new()).unwrap();
    let after = Mask::new(&before, BOTH).document(&before, &|| false).unwrap();
    assert!(!format!("{after:?}").contains("Zéa"));
    assert!(
        after.devices()[0]
            .details
            .as_ref()
            .unwrap()
            .role
            .starts_with("Équipement 1 Équipement 1")
    );
}
