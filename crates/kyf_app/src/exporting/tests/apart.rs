//! Une page que l'on n'exporte pas : un mot témoin dans chacun de ses textes, cherché ensuite dans chaque format.
//!
//! Une seule exception, voulue : un renvoi d'une page qui sort nomme son équipement et sa page, comme à l'écran. Voir l'ADR 0013.

use super::*;
use kyf_model::{
    Area, Color, Extent, Note, NoteKind, Page, PortMode, Presence, Relation, RelationKind, VlanList,
};
use std::collections::BTreeSet;

/// Ce qu'un renvoi nomme : l'équipement d'en face, et sa page.
const SHOWN: [&str; 2] = ["Xerus", "Coffre"];
/// Un numéro qui ne sert que sur la page laissée, et qu'aucune place ne peut donner par hasard.
const HIDDEN_VLAN: u16 = 3907;

/// Les témoins de la page laissée : ses textes, puis les identifiants, que seul le fichier ne doit pas avoir.
#[derive(Default)]
struct Words(Vec<String>, Vec<String>);

impl Words {
    fn new_word(&mut self) -> String {
        self.0.push(format!("Secret{:03}", self.0.len()));
        self.0.last().unwrap().clone()
    }

    fn id(&mut self) -> ObjectId {
        self.1.push(format!("Ident{:03}", self.1.len()));
        id(self.1.last().unwrap())
    }

    fn device_details(&mut self) -> DeviceDetails {
        DeviceDetails {
            hostname: self.new_word(),
            role: self.new_word(),
            status: Status::Planned,
            criticality: Some(Criticality::Critical),
            vendor: self.new_word(),
            model: self.new_word(),
            serial: self.new_word(),
            asset_tag: self.new_word(),
            site: self.new_word(),
            room: self.new_word(),
            rack: self.new_word(),
            rack_unit: self.new_word(),
            system: self.new_word(),
            contact: self.new_word(),
            documentation: self.new_word(),
            warranty: self.new_word(),
            gateway: self.new_word(),
            dns: self.new_word(),
            vrf: self.new_word(),
            description: self.new_word(),
            notes: self.new_word(),
            tags: vec![self.new_word()],
            members: vec![Member {
                name: self.new_word(),
                model: self.new_word(),
                serial: self.new_word(),
            }],
            properties: vec![Property {
                name: self.new_word(),
                value: self.new_word(),
            }],
        }
    }
}

fn vlan(number: u16) -> VlanId {
    VlanId::new(number).unwrap()
}

fn trunk(list: &str) -> Option<PortVlans> {
    Some(PortVlans {
        mode: PortMode::Trunk,
        tagged: VlanList::parse(list),
        ..PortVlans::default()
    })
}

/// Trois pages : « Accueil » et « Étage » sortent, « Coffre » non. Un câble va d'« Accueil » au « Coffre » par un agrégat, un autre
/// d'« Étage » au même équipement. Le reste du « Coffre » ne se voit que là.
fn document(labels: LabelSettings) -> (Document, Words) {
    let mut own = Words::default();
    let pages = ["Accueil", "Étage", SHOWN[1]].map(|name| Page {
        id: id(&format!("page {name}")),
        name: name.to_owned(),
    });
    let plain = |name: &str, x: f64, page: usize| Device {
        page: Some(pages[page].id.clone()),
        interfaces: vec![
            Interface {
                vlans: trunk("10"),
                ..Interface::new(id("i0"), "Gi1/0/1")
            },
            Interface::new(id("i1"), "Gi1/0/2"),
        ],
        ..Device::new(id(name), "switch", name, Position { x, y: 0.0 })
    };
    let mut secret = |name: String, x: f64| {
        let port = |own: &mut Words, rank: usize, list: &str| Interface {
            vlans: trunk(list),
            address: Some(own.new_word()),
            details: noted(PortDetails {
                description: own.new_word(),
                poe: own.new_word(),
                macs: vec![own.new_word()],
                more_addresses: vec![own.new_word()],
                parent: None,
            }),
            ..Interface::new(id(&format!("i{rank}")), own.new_word())
        };
        let mut device = Device::new(own.id(), own.new_word(), name, Position { x, y: 0.0 });
        device.page = Some(pages[2].id.clone());
        device.address = Some(own.new_word());
        device.interfaces = vec![
            port(&mut own, 0, &format!("10,{HIDDEN_VLAN}")),
            port(&mut own, 1, &format!("{HIDDEN_VLAN}")),
            port(&mut own, 2, &format!("{HIDDEN_VLAN}-{}", HIDDEN_VLAN + 1)),
        ];
        device.details = noted(own.device_details());
        device
    };
    let far = secret(SHOWN[0].to_owned(), 0.0);
    let alone = secret("Secret seul".to_owned(), 400.0);
    let (far_id, alone_id) = (far.id.clone(), alone.id.clone());
    own.0.push("Secret seul".to_owned());
    let devices = vec![
        plain("SW-Accueil", 0.0, 0),
        plain("PC-Accueil", 400.0, 0),
        plain("SW-Étage", 0.0, 1),
        far,
        alone,
    ];
    let end = |device: &ObjectId, port: &str| End {
        device: device.clone(),
        interface: Some(id(port)),
    };
    let links = [
        (end(&id("SW-Accueil"), "i1"), end(&id("PC-Accueil"), "i0"), 0),
        // D'abord le bout laissé : c'est lui que lirait une étiquette.
        (end(&far_id, "i0"), end(&id("SW-Accueil"), "i0"), 0),
        (end(&far_id, "i1"), end(&id("SW-Étage"), "i0"), 1),
        (end(&far_id, "i2"), end(&alone_id, "i0"), 2),
    ];
    let links = links.map(|(a, b, page)| {
        let mut link = Link::new(own.id(), a, b, Medium::Copper);
        link.page = Some(pages[page].id.clone());
        if page == 2 {
            link.details = noted(LinkDetails {
                name: own.new_word(),
                category: own.new_word(),
                technology: own.new_word(),
                medium: own.new_word(),
                description: own.new_word(),
                notes: own.new_word(),
                status: Status::Maintenance,
                length: None,
            });
        }
        link
    });
    let groups = vec![
        Aggregate {
            vlans: trunk(&format!("{HIDDEN_VLAN},10")),
            ..Aggregate::new(own.id(), far_id.clone(), own.new_word(), vec![id("i0")])
        },
        Aggregate::new(id("po1"), id("SW-Accueil"), "Po1", vec![id("i0")]),
    ];
    let named = |own: Option<&mut Words>, number: u16| Vlan {
        id: id(&format!("v{number}")),
        number: vlan(number),
        name: own.map_or_else(|| format!("Bureaux {number}"), Words::new_word),
        color: Color::parse("#b3261e"),
        details: None,
    };
    let mut vlans = vec![
        named(None, 10),
        // Aucune page ne s'en sert : il est à tout le schéma.
        named(None, 77),
        named(Some(&mut own), HIDDEN_VLAN),
        named(Some(&mut own), HIDDEN_VLAN + 1),
    ];
    vlans[2].details = noted(VlanDetails {
        usage: own.new_word(),
        description: own.new_word(),
        subnets: vec![own.new_word()],
    });
    let area = Area {
        name: own.new_word(),
        ..Area::new(
            own.id(),
            Position::default(),
            Extent {
                width: 300.0,
                height: 200.0,
            },
        )
    };
    let area = Area {
        page: Some(pages[2].id.clone()),
        ..area
    };
    let note = Note {
        page: Some(pages[2].id.clone()),
        ..Note::new(
            own.id(),
            NoteKind::default(),
            own.new_word(),
            Position { x: 0.0, y: 500.0 },
        )
    };
    let relation = Relation {
        id: own.id(),
        kind: RelationKind::default(),
        a: far_id,
        b: alone_id,
        name: own.new_word(),
        page: Some(pages[2].id.clone()),
        waypoints: Vec::new(),
        elsewhere: Vec::new(),
        status: Status::Active,
    };
    let made = Document::paged("Agence", pages.into(), devices, links.into())
        .and_then(|made| made.with_aggregates(groups))
        .and_then(|made| made.with_vlans(vlans))
        .and_then(|made| made.with_areas(vec![area]))
        .and_then(|made| made.with_notes(vec![note]))
        .and_then(|made| made.with_relations(vec![relation]))
        .unwrap()
        .with_labels(labels);
    (made, own)
}

fn labels(vlans: VlanLabels, compact: bool) -> LabelSettings {
    LabelSettings {
        ports: true,
        vlans,
        addresses: true,
        bundle_speeds: true,
        compact,
    }
}

const ALL_LABELS: [(VlanLabels, bool); 4] = [
    (VlanLabels::All, false),
    (VlanLabels::Modes, false),
    (VlanLabels::All, true),
    (VlanLabels::Hidden, false),
];
const WITH_PAGES: [Format; 3] = [Format::DrawIo, Format::Visio, Format::Pdf];
const PICTURES: [Format; 2] = [Format::Svg, Format::Png];

fn of(document: &Document, wish: Wish, page: usize) -> Made {
    let mut session = Session::new(document.clone());
    session.go_to_page(page);
    let subject = Subject {
        saving: session.saving(),
        name: "Agence".to_owned(),
    };
    make(&subject, wish).unwrap_or_else(|why| panic!("{why:?}"))
}

fn without(format: Format, hidden: Hidden, apart: &[usize]) -> Wish {
    let mut wish = wish(format, hidden);
    if format.has_pages() {
        wish.sheets.apart = apart.iter().copied().collect::<BTreeSet<_>>();
    }
    wish
}

/// Les octets dépliés, et tout ce que la fenêtre en montre ou en dit : un PNG n'a que des pixels, sa scène dit ce qui y est dessiné.
fn told(made: &Made) -> Vec<String> {
    let mut all = all_of(&made.bytes);
    all.push(format!("{:?}", made.session.scene()));
    let said = [&made.changes[..], &[made.stays_whole.clone(), made.name.clone()]].concat();
    all.push(said.join("\n"));
    all.push(format!("{:?} {:?}", made.lacks, made.left));
    all
}

/// Ce mot, tel quel, en minuscules ou en capitales. Ses autres formes : voir `aucun_temoin_ne_sort_d_aucun_format`.
fn is_in(all: &[String], word: &str) -> bool {
    let forms = [word.to_owned(), word.to_lowercase(), word.to_uppercase()];
    all.iter().any(|own| forms.iter().any(|form| own.contains(form)))
}

/// Ce nombre seul : ni dans un autre, ni une décimale.
fn has_number(all: &[String], number: u16) -> bool {
    let number = number.to_string();
    let is_apart = |byte: Option<&u8>| byte.is_none_or(|byte| !byte.is_ascii_digit() && *byte != b'.');
    all.iter().any(|own| {
        let bytes = own.as_bytes();
        let sides = own
            .match_indices(&number)
            .map(|(at, _)| (at.checked_sub(1), at + number.len()));
        sides
            .map(|(before, after)| (before.and_then(|at| bytes.get(at)), bytes.get(after)))
            .any(|(before, after)| is_apart(before) && is_apart(after))
    })
}

#[test]
fn rien_d_une_page_decochee_ne_sort() {
    for (vlans, compact) in ALL_LABELS {
        let (document, own) = document(labels(vlans, compact));
        for format in WITH_PAGES.into_iter().chain(PICTURES) {
            for hidden in [NOTHING, NAMES, BOTH] {
                if format == Format::Png && (compact || vlans != VlanLabels::All || hidden == BOTH) {
                    // Ses pixels prennent du temps, et sa scène est celle du SVG.
                    continue;
                }
                let made = of(&document, without(format, hidden, &[2]), 0);
                let all = told(&made);
                let case = format!("{format:?}, {vlans:?}, compact {compact}, {hidden:?}");
                for word in &own.0 {
                    assert!(!is_in(&all, word), "{case} : {word}");
                }
                let bytes = all_of(&made.bytes);
                for word in &own.1 {
                    assert!(!is_in(&bytes, word), "{case} : {word}");
                }
                for number in [HIDDEN_VLAN, HIDDEN_VLAN + 1] {
                    assert!(!has_number(&all, number), "{case} : VLAN {number}");
                }
                // La seule exception : ce que le renvoi nomme à l'écran, sauf si l'on masque les noms.
                for word in SHOWN {
                    assert_eq!(is_in(&all, word), !hidden.names, "{case} : {word}");
                }
            }
        }
    }
}

/// L'essai sait chercher : cochée, la page met chacun de ses textes là où ce format les écrit.
#[test]
fn cochee_la_page_dit_ses_vlan_et_ses_equipements() {
    let (document, own) = document(labels(VlanLabels::All, false));
    for format in [Format::DrawIo, Format::Visio] {
        let all = told(&of(&document, without(format, NOTHING, &[]), 0));
        assert!(has_number(&all, HIDDEN_VLAN), "{format:?}");
        let named = own.0.iter().filter(|word| is_in(&all, word)).count();
        assert!(named > 5, "{format:?} : {named}");
    }
    // Et un VLAN dont aucune page ne se sert reste à tout le schéma.
    for apart in [&[][..], &[2]] {
        let all = told(&of(&document, without(Format::DrawIo, NOTHING, apart), 0));
        assert!(is_in(&all, "Bureaux 10") && is_in(&all, "Bureaux 77"));
    }
}

/// Suivre un VLAN ne fait pas sortir les autres. Celui que l'on suit se dit par son numéro, même s'il ne passe que sur la page laissée :
/// on l'a demandé. Son nom, lui, vient de cette page.
#[test]
fn le_vlan_suivi_ne_fait_rien_sortir_de_plus() {
    for (vlans, compact) in ALL_LABELS {
        let (document, own) = document(labels(vlans, compact));
        for format in [Format::Pdf, Format::Svg] {
            for (number, other) in [(10, HIDDEN_VLAN), (HIDDEN_VLAN, HIDDEN_VLAN + 1)] {
                let wish = Wish {
                    following: Some(vlan(number)),
                    ..without(format, NOTHING, &[2])
                };
                let made = of(&document, wish, 0);
                // Un PDF suit sur ses feuilles, pas dans l'aperçu du schéma.
                let follows = made.session.followed().is_some();
                assert!(follows || format == Format::Pdf, "{format:?} suit {number}");
                let case = format!("{format:?} suit {number}, {vlans:?}, compact {compact}");
                let mut all = all_of(&made.bytes);
                all.push(made.changes.join("\n"));
                for word in &own.0 {
                    assert!(!is_in(&all, word), "{case} : {word}");
                }
                assert!(!has_number(&all, other), "{case} : VLAN {other}");
            }
        }
    }
}

/// Les renvois qui nomment une page laissée se disent une fois, avec leur nombre, et seulement s'ils la nomment vraiment.
#[test]
fn les_renvois_vers_une_page_decochee_se_disent_une_fois() {
    let (document, _) = document(labels(VlanLabels::All, false));
    let said = |format, hidden, apart: &[usize], page| {
        let changes = of(&document, without(format, hidden, apart), page).changes;
        let mut all = changes.into_iter().filter(|line| line.contains("nomme"));
        let first = all.next();
        assert!(all.next().is_none(), "{format:?} : deux fois");
        first
    };
    for format in WITH_PAGES {
        let two = said(format, NOTHING, &[2], 0);
        assert_eq!(
            two.as_deref(),
            Some("2 renvois nomment des pages non cochées"),
            "{format:?}"
        );
        let one = said(format, NOTHING, &[1, 2], 0);
        assert_eq!(
            one.as_deref(),
            Some("1 renvoi nomme une page non cochée"),
            "{format:?}"
        );
        assert_eq!(said(format, ADDRESSES, &[2], 0), two, "{format:?}");
        assert_eq!(said(format, NOTHING, &[], 0), None, "{format:?}");
        assert_eq!(said(format, NAMES, &[2], 0), None, "{format:?}");
        // Le premier : c'est ce que l'on risque de montrer sans le vouloir.
        let changes = of(&document, without(format, NOTHING, &[2]), 0).changes;
        assert!(changes[0].contains("nomment"), "{changes:?}");
    }
    // Une image n'a pas de case à cocher : elle n'a qu'une page.
    for format in PICTURES {
        let one = said(format, NOTHING, &[], 0);
        assert_eq!(
            one.as_deref(),
            Some("1 renvoi nomme une autre page"),
            "{format:?}"
        );
        assert_eq!(said(format, NAMES, &[], 0), None, "{format:?}");
    }
}

/// Ce qui n'est que sur la page laissée ne se dit pas perdu : le fichier n'avait pas à l'avoir.
#[test]
fn ce_qui_manque_ne_compte_pas_la_page_decochee() {
    let (document, _) = document(labels(VlanLabels::All, false));
    for format in WITH_PAGES {
        let made = of(&document, without(format, NOTHING, &[2]), 0);
        let all = format!("{:?} {:?}", made.changes, made.lacks);
        for word in ["zones", "notes", "relations", "série"] {
            assert!(!all.contains(word), "{format:?} : {word} dans {all}");
        }
        assert!(!made.stays_whole.contains("de types"), "{}", made.stays_whole);
    }
}

/// Le retour vers kyfRev et le tableau ont toutes les pages : ils n'ont pas ce choix, et le disent.
#[test]
fn les_formats_sans_choix_disent_qu_ils_ont_tout() {
    let (document, _) = document(labels(VlanLabels::All, false));
    for (format, hidden) in [
        (Format::Kyftopo, NOTHING),
        (Format::Kyftopo, NAMES),
        (Format::KyfRev, NOTHING),
        (Format::Csv, NOTHING),
    ] {
        let made = of(&document, without(format, hidden, &[2]), 0);
        assert!(is_in(&all_of(&made.bytes), SHOWN[1]), "{format:?}");
        // Rien ne s'y perd : cela se dit, sans avertir.
        assert!(!made.warns || format == Format::KyfRev, "{format:?}");
        assert!(
            made.changes
                .iter()
                .any(|line| line.contains("toutes les pages") || line.contains("toutes pages")),
            "{format:?} : {:?}",
            made.changes
        );
    }
    for format in [Format::Kyftopo, Format::KyfRev] {
        let alone = made(telling(), format, NOTHING);
        assert!(!alone.changes.iter().any(|line| line.contains("pages")));
    }
}

/// L'équipement d'en face est sur une page laissée, que l'écran nomme, et sur une page qui sort : le renvoi mène à celle-ci, et l'autre
/// ne se nomme pas.
#[test]
fn un_renvoi_mene_a_la_page_qui_sort() {
    let (document, _) = document(labels(VlanLabels::All, false));
    let mut devices = document.devices().to_vec();
    let far = devices.iter_mut().find(|own| own.name == SHOWN[0]).unwrap();
    far.elsewhere = vec![Presence {
        page: document.pages()[1].id.clone(),
        position: Position { x: 400.0, y: 300.0 },
    }];
    // Sans le câble vers ce qui n'est que sur la page laissée : lui la nomme, à bon droit.
    let (pages, links) = (document.pages().to_vec(), document.links()[..2].to_vec());
    let document = Document::paged("Agence", pages, devices, links).unwrap();
    let shown = Arc::new(document.clone()).on_page(0);
    assert_eq!(shown.beyond().unwrap().leads[0].page.name, "Étage");
    for format in WITH_PAGES {
        let made = of(&document, without(format, NOTHING, &[1]), 0);
        let all = all_of(&made.bytes);
        assert!(is_in(&all, SHOWN[0]) && is_in(&all, SHOWN[1]), "{format:?}");
        assert!(!is_in(&all, "Étage"), "{format:?} nomme la page laissée");
        let said = made.changes.iter().any(|line| line.contains("nomme"));
        assert!(!said, "{format:?} : {:?}", made.changes);
    }
}

/// Vers un équipement de deux pages laissées, le fichier nomme celle que l'écran nomme, et pas l'autre.
#[test]
fn un_renvoi_ne_nomme_que_la_page_de_l_ecran() {
    let (document, _) = document(labels(VlanLabels::All, false));
    let mut devices = document.devices().to_vec();
    for (name, page) in [(SHOWN[0], 0), ("SW-Étage", 2)] {
        let device = devices.iter_mut().find(|own| own.name == name).unwrap();
        device.elsewhere = vec![Presence {
            page: document.pages()[page].id.clone(),
            position: Position { x: 800.0, y: 300.0 },
        }];
    }
    let (pages, links) = (document.pages().to_vec(), document.links().to_vec());
    let document = Document::paged("Agence", pages, devices, links).unwrap();
    let beyond = Arc::new(document.clone()).on_page(1);
    let leads = &beyond.beyond().unwrap().leads;
    assert!(leads.iter().all(|lead| lead.page.name == SHOWN[1]), "{leads:?}");
    for format in WITH_PAGES {
        let made = of(&document, without(format, NOTHING, &[0, 2]), 1);
        let all = all_of(&made.bytes);
        assert!(is_in(&all, SHOWN[1]) && !is_in(&all, "Accueil"), "{format:?}");
        assert_eq!(
            made.changes[0], "1 renvoi nomme une page non cochée",
            "{format:?}"
        );
    }
}

/// Un dessin trop gros dit quoi faire, et moins de pages suffisent.
#[test]
fn un_dessin_trop_gros_dit_quoi_faire() {
    let own = generated(1_000).unwrap();
    let pages = [0, 1].map(|rank| Page {
        id: id(&format!("p{rank}")),
        name: format!("Étage {rank}"),
    });
    let mut devices = own.devices().to_vec();
    for device in &mut devices {
        device.elsewhere = vec![Presence {
            page: pages[1].id.clone(),
            position: device.position,
        }];
    }
    let document = Document::paged("", pages.into(), devices, own.links().to_vec()).unwrap();
    let session = Session::new(document);
    let refused = |apart: &[usize]| {
        let subject = Subject {
            saving: session.saving(),
            name: "Agence".to_owned(),
        };
        let made = make(&subject, without(Format::Visio, NOTHING, apart));
        made.err().map(|why| texts::unmade(&why))
    };
    assert_eq!(
        refused(&[]).as_deref(),
        Some(
            "Ces 2 pages sont trop grosses pour un seul fichier Visio. Décochez-en une partie, exportez, puis exportez les autres dans un \
             deuxième fichier."
        )
    );
    assert_eq!(refused(&[1]), None);
    assert_eq!(
        texts::unmade(&Unmade::TooLarge(Format::DrawIo, 1)),
        "Cette page est trop grosse pour un fichier draw.io. Partagez ses équipements entre plusieurs pages, puis exportez-les en plusieurs \
         fichiers."
    );
}

/// Ce qui se perd passe avant ce qui change, et ce qui s'ajoute vient en dernier.
#[test]
fn le_plus_grave_se_dit_d_abord() {
    let (document, _) = document(labels(VlanLabels::All, false));
    // Un équipement lié à lui-même : aucun dessin ne sait le montrer.
    let own = Relation::new(
        id("boucle"),
        RelationKind::default(),
        id("SW-Accueil"),
        id("SW-Accueil"),
    );
    let document = document.with_relations(vec![own]).unwrap();
    for format in [Format::DrawIo, Format::Visio] {
        let changes = of(&document, without(format, NOTHING, &[]), 0).changes;
        let at = |text: &str| {
            let found = changes.iter().position(|line| line.contains(text));
            found.unwrap_or_else(|| panic!("{format:?} : {text} dans {changes:?}"))
        };
        assert_eq!(at("numéros de série"), 0, "{changes:?}");
        assert!(at("relation ne se voit pas") < at("adresse"), "{changes:?}");
        assert!(at("adresses de ports") < at("deviennent du texte"), "{changes:?}");
        assert!(at("sans câble") < at("que des renvois"), "{changes:?}");
        assert_eq!(at("légende"), changes.len() - 1, "{changes:?}");
    }
}
