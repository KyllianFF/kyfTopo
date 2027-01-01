//! Ce qui n'est pas montré n'est pas dans le fichier : un mot témoin est mis partout, puis cherché.

use super::*;

/// Chaque texte d'un schéma porte son propre témoin : `Temoin-nom-0`, `Temoin-ip-0`...
pub(crate) fn marked(labels: LabelSettings) -> Document {
    let devices = (0..3).map(|rank| {
        let place = Position {
            x: f64::from(rank) * 300.0,
            y: 0.0,
        };
        let mut device = Device::new(
            id(&format!("Temoin-id-{rank}")),
            "switch",
            format!("Temoin-nom-{rank}"),
            place,
        );
        // Le dernier n'a pas d'adresse à lui : celle de son port se montre à la place.
        device.address = (rank < 2).then(|| format!("Temoin-ip-{rank}"));
        device.interfaces = (0..2)
            .map(|port| {
                let mut one = Interface::new(
                    id(&format!("Temoin-id-port-{port}")),
                    format!("Temoin-port-{port}"),
                );
                one.address = Some(format!("Temoin-ip-port-{port}"));
                one.vlans = Some(PortVlans {
                    untagged: VlanId::new(3_777),
                    ..PortVlans::default()
                });
                one
            })
            .collect();
        device
    });
    let end = |device: usize, port: usize| End {
        device: id(&format!("Temoin-id-{device}")),
        interface: Some(id(&format!("Temoin-id-port-{port}"))),
    };
    let links = [(0, 1), (1, 2)].map(|(a, b)| {
        Link::new(
            id(&format!("Temoin-id-cable-{a}")),
            end(a, 1),
            end(b, 0),
            Medium::Copper,
        )
    });
    let group = Aggregate {
        vlans: Some(PortVlans {
            untagged: VlanId::new(3_778),
            ..PortVlans::default()
        }),
        ..Aggregate::new(
            id("Temoin-id-groupe"),
            id("Temoin-id-0"),
            "Temoin-groupe",
            vec![id("Temoin-id-port-1")],
        )
    };
    let vlan = Vlan {
        id: id("Temoin-id-vlan"),
        number: VlanId::MIN,
        name: "Temoin-vlan".to_owned(),
        color: None,
        details: None,
    };
    Document::new("Temoin-titre", devices.collect(), links.to_vec())
        .unwrap()
        .with_aggregates(vec![group])
        .unwrap()
        .with_vlans(vec![vlan])
        .unwrap()
        .with_labels(labels)
}

pub(crate) const NOTHING: LabelSettings = LabelSettings {
    ports: false,
    vlans: VlanLabels::Hidden,
    addresses: false,
    bundle_speeds: false,
    compact: false,
};

/// Les témoins qui sont dans un fichier, sans leurs numéros. Les images et les textes codés deux fois sont dépliés.
fn found(text: &str) -> Vec<String> {
    use base64::Engine as _;
    let mut all = text.to_owned();
    for image in text.split("data:image/svg+xml,").skip(1) {
        let code = image.split(';').next().unwrap();
        let bytes = base64::engine::general_purpose::STANDARD.decode(code).unwrap();
        all.push_str(&String::from_utf8(bytes).unwrap());
    }
    let mut found: Vec<String> = all
        .split("Temoin-")
        .skip(1)
        .map(|rest| {
            rest.chars()
                .take_while(|one| one.is_ascii_lowercase() || *one == '-')
                .collect::<String>()
        })
        .map(|name| name.trim_end_matches('-').to_owned())
        .collect();
    found.sort();
    found.dedup();
    found
}

#[test]
fn le_fichier_ne_dit_que_ce_que_le_plan_montre() {
    let text = |labels, options: &Options| export(&marked(labels), options).text;
    let plain = Options::default();
    // Aucun identifiant du schéma, jamais : il peut venir d'un nom.
    assert_eq!(
        found(&text(all_labels(), &plain)),
        ["ip", "ip-port", "nom", "port", "titre", "vlan"]
    );
    let bare = text(NOTHING, &plain);
    assert_eq!(found(&bare), ["nom", "titre"]);
    assert!(!bare.contains("377"));
    let compact = LabelSettings {
        compact: true,
        ..all_labels()
    };
    assert!(!found(&text(compact, &plain)).contains(&"port".to_owned()));
}

#[test]
fn une_valeur_masquee_n_est_nulle_part() {
    let options = |hide_names, hide_addresses| Options {
        hide_names,
        hide_addresses,
        ..Options::default()
    };
    let text = |options: &Options| export(&marked(all_labels()), options).text;
    assert_eq!(
        found(&text(&options(true, false))),
        ["ip", "ip-port", "port", "titre", "vlan"]
    );
    assert_eq!(
        found(&text(&options(false, true))),
        ["nom", "port", "titre", "vlan"]
    );
    let both = export(&marked(all_labels()), &options(true, true));
    assert_eq!(found(&both.text), ["port", "titre", "vlan"]);
    // On peut dire à l'avance combien de valeurs le fichier montrerait.
    assert_eq!((both.report.shown.devices, both.report.shown.addresses), (3, 3));
    let page = read_back(&both.text);
    for device in page.document.devices() {
        assert_eq!((&*device.name, device.address.as_deref()), (MASK, Some(MASK)));
    }
}

/// Ni la longueur d'une valeur masquée, ni la place de son étiquette ne la trahissent.
#[test]
fn deux_schemas_masques_sont_le_meme_fichier() {
    let hidden = Options {
        hide_names: true,
        hide_addresses: true,
        ..Options::default()
    };
    let mut devices = marked(all_labels()).devices().to_vec();
    let links = marked(all_labels()).links().to_vec();
    let write = |devices: Vec<Device>| {
        let document = Document::new("T", devices, links.clone()).unwrap();
        export(&document, &hidden).text
    };
    let first = write(devices.clone());
    for device in &mut devices {
        device.name = "W".repeat(90);
        device.address = Some("1".into());
    }
    assert_eq!(first, write(devices));
}

/// Un nom masqué peut aussi être écrit ailleurs : dans un port, un VLAN, un agrégat ou le titre. Rien ne l'y masque, donc on le dit.
#[test]
fn ce_qu_un_masque_laisse_en_clair_est_compte() {
    let mut a = Device::new(id("a"), "switch", "SECRET1", at(0.0));
    a.interfaces = [
        "vers secret2",
        "vers 10.9.9.9",
        "Gi1/0/3",
        "vers SECRET2, sans câble",
    ]
    .into_iter()
    .enumerate()
    .map(|(rank, name)| Interface::new(id(&format!("p{rank}")), name))
    .collect();
    let mut b = Device::new(id("b"), "switch", "SECRET2", at(500.0));
    b.address = Some("SECRET-IP".into());
    let links = (0..3).map(|rank| {
        let end = End {
            device: id("a"),
            interface: Some(id(&format!("p{rank}"))),
        };
        Link::new(id(&format!("c{rank}")), end, id("b"), Medium::Copper)
    });
    let vlan = |number, name: &str| Vlan {
        id: id(name),
        number: VlanId::new(number).unwrap(),
        name: name.to_owned(),
        color: None,
        details: None,
    };
    let group = Aggregate::new(id("g"), id("a"), "Po-SECRET2", vec![id("p0")]);
    let document = Document::new("Client 10.9.9.0", vec![a, b], links.collect())
        .unwrap()
        .with_aggregates(vec![group])
        .unwrap()
        .with_vlans(vec![
            vlan(10, "Voix"),
            vlan(20, "Lien secret-ip"),
            vlan(30, "fe80::1"),
        ])
        .unwrap()
        .with_labels(all_labels());
    let options = |hide_names, hide_addresses| Options {
        hide_names,
        hide_addresses,
        ..Options::default()
    };
    let leaks = |document: &Document, options: &Options| {
        let export = export(document, options);
        let debug = format!("{export:?}").to_lowercase();
        assert!(debug.contains(&export.text.len().to_string()) && !debug.contains("secret"));
        let leaks = export.report.leaks;
        // Cela se demande aussi avant d'écrire.
        assert_eq!(
            leaks,
            super::super::leaks(document, &kyf_layout::layout(document), options)
        );
        assert_eq!(leaks.total(), leaks.texts().len());
        // Un journal ou une erreur qui citerait le compte rendu ne dirait rien du schéma.
        let debug = format!("{leaks:?}").to_lowercase();
        assert!(!debug.contains("secret") && !debug.contains("10."), "{debug}");
        let texts = leaks.texts().iter().map(|leak| (leak.place, leak.text.clone()));
        texts.collect::<Vec<_>>()
    };
    let said = |all: &[(Place, &str)]| -> Vec<(Place, String)> {
        all.iter()
            .map(|(place, text)| (*place, (*text).to_owned()))
            .collect()
    };
    use Place::{AggregateName, DeviceAddress, DeviceName, PortName, Title, VlanName};
    assert_eq!(leaks(&document, &options(false, false)), []);
    assert_eq!(
        leaks(&document, &options(true, false)),
        said(&[(AggregateName, "Po-SECRET2"), (PortName, "vers secret2")])
    );
    assert_eq!(
        leaks(&document, &options(false, true)),
        said(&[
            (Title, "Client 10.9.9.0"),
            (PortName, "vers 10.9.9.9"),
            (VlanName, "Lien secret-ip"),
            (VlanName, "fe80::1"),
        ])
    );
    assert_eq!(
        leaks(&document, &options(true, true)),
        said(&[
            (Title, "Client 10.9.9.0"),
            (AggregateName, "Po-SECRET2"),
            (PortName, "vers secret2"),
            (PortName, "vers 10.9.9.9"),
            (VlanName, "Lien secret-ip"),
            (VlanName, "fe80::1"),
        ])
    );
    // Ce que le schéma ne montre pas n'est pas dans le fichier.
    let bare = document.clone().with_labels(NOTHING);
    assert_eq!(
        leaks(&bare, &options(true, true)),
        said(&[(Title, "Client 10.9.9.0")])
    );

    // Un nom qui contient une adresse, une adresse qui contient un nom : masquer l'un laisse l'autre.
    let mut c = Device::new(id("c"), "switch", "SECRET-3 10.9.9.3", at(0.0));
    c.address = Some("secret4.lan".into());
    let d = Device::new(id("d"), "switch", "SECRET4", at(500.0));
    let crossed = Document::new("T", vec![c, d], Vec::new()).unwrap();
    assert_eq!(
        leaks(&crossed, &options(false, true)),
        said(&[(DeviceName, "SECRET-3 10.9.9.3")])
    );
    assert_eq!(
        leaks(&crossed, &options(true, false)),
        said(&[(DeviceAddress, "secret4.lan")])
    );
    assert_eq!(leaks(&crossed, &options(true, true)), []);
    let bare = crossed.with_labels(NOTHING);
    assert_eq!(leaks(&bare, &options(true, false)), []);
}

#[test]
fn la_liste_de_ce_qui_reste_en_clair_est_bornee() {
    let devices = (0..300).map(|rank| {
        let name = format!("10.0.0.{}", rank % 250);
        Device::new(
            id(&format!("d{rank}")),
            "switch",
            name,
            at(f64::from(rank) * 100.0),
        )
    });
    let document = Document::new("T", devices.collect(), Vec::new()).unwrap();
    let options = Options {
        hide_addresses: true,
        ..Options::default()
    };
    let leaks = super::super::leaks(&document, &kyf_layout::layout(&document), &options);
    assert_eq!((leaks.total(), leaks.texts().len()), (300, MAX_LEAKS));
    assert_eq!(leaks.count(Place::DeviceName), 300);
}

#[test]
fn un_signe_cache_ne_passe_pas() {
    let turned = "a\u{202e}gnp.exe";
    let device = |key: &str, x| {
        let mut device = Device::new(id(key), "switch", turned, at(x));
        device.address = Some(turned.to_owned());
        device.interfaces = vec![Interface::new(id("p"), turned)];
        device
    };
    let end = |key: &str| End {
        device: id(key),
        interface: Some(id("p")),
    };
    let link = Link::new(id("c"), end("a"), end("b"), Medium::Copper);
    let vlan = Vlan {
        id: id("v"),
        number: VlanId::MIN,
        name: turned.to_owned(),
        color: None,
        details: None,
    };
    let document = Document::new(turned, vec![device("a", 0.0), device("b", 500.0)], vec![link])
        .unwrap()
        .with_aggregates(vec![Aggregate::new(id("g"), id("a"), turned, vec![id("p")])])
        .unwrap()
        .with_vlans(vec![vlan])
        .unwrap()
        .with_labels(all_labels());
    let text = export(&document, &Options::default()).text;
    assert!(text.contains("agnp.exe"));
    for line in text.lines() {
        assert!(!line.contains('\u{202e}'), "{line}");
    }
}

#[test]
fn le_fichier_ne_dit_ni_qui_ni_quand_ni_ou() {
    let document = sample(0);
    let text = export(&document, &Options::default()).text;
    let xml = roxmltree::Document::parse(&text).unwrap();
    let attributes: Vec<&str> = xml.root_element().attributes().map(|one| one.name()).collect();
    assert_eq!(attributes, ["host"]);
    for word in ["modified", "agent", "etag", "kyfrev", "C:", "file:"] {
        assert!(!text.contains(word), "{word}");
    }
    // Deux fois le même schéma, deux fois le même fichier.
    assert_eq!(text, export(&document, &Options::default()).text);
    // Et ce qui écrit ne sait ouvrir ni fichier, ni réseau, ni horloge.
    for source in [
        include_str!("../../to_drawio.rs"),
        include_str!("../cells.rs"),
        include_str!("../xml.rs"),
    ] {
        for word in ["std::net", "std::fs", "std::process", "std::env", "std::time"] {
            assert!(!source.contains(word), "{word}");
        }
    }
}

#[test]
fn un_titre_piege_reste_un_texte() {
    let evil = "</svg><script>alert(1)</script>\"&;";
    let mut device = Device::new(id("a"), "switch", evil, at(0.0));
    device.address = Some(evil.to_owned());
    let document = Document::new(evil, vec![device], Vec::new()).unwrap();
    let export = check("piège", &document, &Options::default());
    let xml = roxmltree::Document::parse(&export.text).unwrap();
    assert!(!xml.descendants().any(|node| node.has_tag_name("script")));
    assert!(!export.text.contains("<script"));
    // L'étiquette est du HTML : le texte y est codé une deuxième fois.
    let labels = xml.descendants().filter_map(|node| node.attribute("label"));
    assert!(labels.into_iter().all(|label| !label.contains("<script")));
    assert_eq!(
        read_back(&export.text).name,
        evil.chars().take(80).collect::<String>()
    );
}
