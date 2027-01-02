//! Les relations dans chaque format : ce que l'écran montre, ce qui se masque, et ce qui manque.

use super::*;
use crate::session::relations::{MANY, Relations};
use kyf_model::{Page, Presence, Relation, RelationKind};

/// Tous les dessins.
const DRAWINGS: [Format; 5] = [
    Format::Svg,
    Format::Png,
    Format::Pdf,
    Format::DrawIo,
    Format::Visio,
];
const SERIAL: &str = "ZK88Q71";
const MAC: &str = "02:5E:77:AA:10:4C";

fn link(own: &str, (a, b): (&str, &str), name: &str) -> Relation {
    Relation {
        name: name.to_owned(),
        ..Relation::new(id(own), RelationKind::DataFlow, id(a), id(b))
    }
}

/// Deux pages : deux serveurs sur la première, qui reliés par ceci, et un troisième sur la seconde.
fn document(relations: Vec<Relation>) -> Document {
    let pages = [("p1", "Salle"), ("p2", "Annexe")].map(|(own, name)| Page {
        id: id(own),
        name: name.to_owned(),
    });
    let place = |x: f64| Position { x, y: 0.0 };
    let mut devices = vec![
        Device::new(id("a"), "serveur", "SRV-Ocelot", place(0.0)),
        Device::new(id("b"), "serveur", "SRV-Tapir", place(600.0)),
        Device::new(id("c"), "serveur", "SRV-Narval", place(0.0)),
    ];
    devices[0].address = Some("10.91.4.7".to_owned());
    devices[0].details = noted(DeviceDetails {
        serial: SERIAL.to_owned(),
        ..DeviceDetails::default()
    });
    devices[1].interfaces = vec![Interface {
        details: noted(PortDetails {
            macs: vec![MAC.to_owned()],
            ..PortDetails::default()
        }),
        ..Interface::new(id("i1"), "eth0")
    }];
    for (device, page) in devices.iter_mut().zip(["p1", "p1", "p2"]) {
        device.page = Some(id(page));
    }
    let there = Presence {
        page: id("p2"),
        position: place(600.0),
    };
    devices[0].elsewhere = vec![there];
    let relations = relations.into_iter().map(|own| Relation {
        page: Some(id("p1")),
        ..own
    });
    Document::paged("Plan", pages.into(), devices, Vec::new())
        .and_then(|made| made.with_relations(relations.collect()))
        .unwrap()
}

fn made_of(session: &Session, wish: Wish) -> Made {
    let subject = Subject {
        saving: session.saving(),
        name: "Plan".to_owned(),
    };
    make(&subject, wish).unwrap_or_else(|why| panic!("{why:?}"))
}

/// Un PNG n'a que des pixels : sa scène dit ce qui y est dessiné.
fn text_of(made: &Made) -> String {
    let mut all = all_of(&made.bytes);
    all.push(format!("{:?}", made.session.pictured()));
    all.push(made.stays_whole.clone());
    all.concat().to_lowercase()
}

/// Ce qui est masqué l'est aussi dans le nom d'une relation, où que l'on regarde : nom, adresse, MAC et numéro.
#[test]
fn le_nom_d_une_relation_se_masque_dans_tous_les_formats() {
    let secrets = [("SRV-Tapir", 0), ("10.91.4.7", 1), (MAC, 1), (SERIAL, 2)];
    for (secret, sort) in secrets {
        let session = Session::new(document(vec![link(
            "r1",
            ("a", "b"),
            &format!("vers {secret}, Okapi"),
        )]));
        for format in Format::ALL {
            for hidden in [NAMES, ADDRESSES, BOTH] {
                let is_hidden = [hidden.names, hidden.addresses, true][sort];
                let made = made_of(&session, wish(format, hidden));
                let text = text_of(&made);
                let what = format!("{format:?}, {hidden:?} : {secret}");
                if is_hidden {
                    for form in [
                        secret.to_owned(),
                        secret.replace(':', "-"),
                        secret.replace(':', ""),
                    ] {
                        assert!(!text.contains(&form.to_lowercase()), "{what}");
                    }
                }
                // Le reste du nom se lit : ce n'est pas la relation entière qui manque. Un PDF compresse ses textes, le lecteur les déplie.
                if !matches!(format, Format::Csv) {
                    assert!(text.contains("okapi"), "{what}");
                }
            }
        }
    }
}

/// Une page décochée ne laisse rien de ses relations, ni d'un renvoi vers elle.
#[test]
fn une_page_decochee_ne_laisse_aucune_relation() {
    let mut far = link("r2", ("a", "c"), "Phacochère");
    far.page = Some(id("p2"));
    let near = link("r1", ("a", "b"), "Okapi");
    let base = document(vec![near.clone()]);
    let document = base.with_relations(vec![
        Relation {
            page: Some(id("p1")),
            ..near
        },
        far,
    ]);
    let session = Session::new(document.unwrap());
    for format in DRAWINGS.into_iter().filter(|format| format.has_pages()) {
        for (apart, kept, gone) in [(1, "okapi", "phacochère"), (0, "phacochère", "okapi")] {
            let mut wish = wish(format, NOTHING);
            wish.sheets.apart.extend([apart]);
            let made = made_of(&session, wish);
            let text = all_of(&made.bytes).concat().to_lowercase();
            assert!(
                text.contains(kept) && !text.contains(gone),
                "{format:?} sans {apart}"
            );
        }
    }
}

fn arcs(made: &Made, format: Format) -> usize {
    let all = all_of(&made.bytes);
    let times = |word: &str| all.iter().map(|text| text.matches(word).count()).sum();
    match format {
        Format::DrawIo => times("genre=\""),
        Format::Visio => times("N=\"genre\""),
        // L'aperçu d'un PDF est une feuille, pas ce plan.
        Format::Pdf => usize::from(times("Okapi") + times("relations") > 0),
        _ => made.session.pictured().relations.len(),
    }
}

/// Un dessin montre ce que l'écran montre. Ce qui n'y est pas se dit une fois, avec son nombre.
#[test]
fn un_dessin_a_les_relations_de_l_ecran() {
    let document = document(vec![
        link("r1", ("a", "b"), "Okapi"),
        link("r2", ("b", "b"), "Boucle"),
        link("r3", ("b", "c"), "Ailleurs"),
    ]);
    for format in DRAWINGS {
        for (wanted, drawn, unseen) in [
            (None, 1, 2),
            (Some(Relations::All), 1, 2),
            (Some(Relations::Chosen), 0, 3),
            (Some(Relations::Hidden), 0, 3),
        ] {
            let mut session = Session::new(document.clone());
            if let Some(wanted) = wanted {
                session.show_relations(wanted);
            }
            let made = made_of(&session, wish(format, NOTHING));
            let what = format!("{format:?}, {wanted:?} : {:?}", made.changes);
            assert_eq!(arcs(&made, format), drawn, "{what}");
            // Une image n'a que sa page, et le dit : une relation vers une autre page n'y manque pas.
            let unseen = unseen - usize::from(format.is_picture());
            let unseen = match unseen {
                1 => "1 relation ne se voit pas".to_owned(),
                _ => format!("{unseen} relations ne se voient pas"),
            };
            let said = made.changes.iter().chain(&made.relations);
            let said: Vec<_> = said.filter(|line| line.contains("relation")).collect();
            assert_eq!(said, [&unseen], "{what}");
            // Cachées par l'écran, elles peuvent se montrer ici. Entre deux pages, non.
            let is_offered = made.relations.is_some();
            assert_eq!(is_offered, drawn == 0, "{what}");
            let lacks = made.lacks.as_ref().map_or("", |own| &*own.whole);
            assert!(!lacks.contains("relation"), "dit deux fois : {what}, {lacks}");
            assert_eq!(text_of(&made).contains("okapi"), drawn == 1, "{what}");
        }
    }
}

/// Dès vingt et une, un dessin n'en a aucune tant que l'on n'a rien demandé.
#[test]
fn beaucoup_de_relations_ne_couvrent_pas_un_dessin() {
    let many =
        |number: usize| (0..number).map(|rank| link(&format!("r{rank}"), ("a", "b"), &format!("n{rank}")));
    for (number, drawn) in [(MANY - 1, 1), (MANY, 0)] {
        let session = Session::new(document(many(number).collect()));
        for format in DRAWINGS {
            assert_eq!(
                arcs(&made_of(&session, wish(format, NOTHING)), format),
                drawn,
                "{format:?}, {number}"
            );
        }
    }
}

/// Un tableau n'a que les équipements : il dit une fois que les relations n'y sont pas.
#[test]
fn un_tableau_dit_que_les_relations_n_y_sont_pas() {
    let session = Session::new(document(vec![link("r1", ("a", "b"), "Okapi")]));
    let made = made_of(&session, wish(Format::Csv, NOTHING));
    assert!(!all_of(&made.bytes).concat().contains("Okapi"));
    let lacks = made.lacks.unwrap().whole;
    assert_eq!(lacks.matches("relations entre équipements").count(), 1, "{lacks}");
    assert!(!made.changes.iter().any(|line| line.contains("relation")));
}

/// kyfRev n'a que trois sortes : les autres se comptent, et rien de leur nom n'y reste.
#[test]
fn kyfrev_recoit_les_sortes_qu_il_connait() {
    let mut other = link("r2", ("b", "a"), "Phacochère");
    other.kind = RelationKind::Hosting;
    let session = Session::new(document(vec![link("r1", ("a", "b"), "Okapi"), other]));
    let made = made_of(&session, wish(Format::KyfRev, NOTHING));
    let text = all_of(&made.bytes).concat();
    assert!(text.contains("Okapi") && !text.contains("Phacochère"));
    let said: Vec<_> = made
        .changes
        .iter()
        .filter(|line| line.contains("relation"))
        .collect();
    assert_eq!(
        said,
        ["1 relation n'y est pas\u{a0}: kyfRev n'a pas de mot connu pour sa sorte"]
    );
}

/// Une sorte que cette version ne connaît pas : l'image le dit, draw.io et Visio la comptent. Aucun ne lui en donne une autre.
#[test]
fn une_sorte_inconnue_ne_devient_pas_une_autre() {
    let zones = include_bytes!("../../../../../testdata/format/format-1-zones.kyftopo");
    let mut session = open(zones).unwrap_or_else(|_| panic!("illisible")).session;
    let all = session.document().relations().iter().map(|own| own.id.clone());
    let all = all.filter(|own| !session.has_newer_kind(own));
    // Les titres des zones de ce témoin tiennent toute la place de son mot, qui n'en touche aucun.
    let areas = session.document().areas().iter().map(|own| own.id.clone());
    let objects = all.chain(areas).collect();
    session.play(&Command::Delete { objects }).unwrap();
    let [own] = session.document().relations() else {
        panic!("une seule")
    };
    let page = own.page.clone().unwrap();
    let page = session
        .document()
        .pages()
        .iter()
        .position(|own| own.id == page)
        .unwrap();
    session.go_to_page(page);
    for format in DRAWINGS {
        let made = made_of(&session, wish(format, NOTHING));
        let count = arcs(&made, format);
        if matches!(format, Format::DrawIo | Format::Visio) {
            assert_eq!(count, 0, "{format:?}");
            assert!(
                made.changes.contains(&"1 relation ne se voit pas".to_owned()),
                "{:?}",
                made.changes
            );
        } else if count > 0 {
            assert!(text_of(&made).contains("sorte inconnue"), "{format:?}");
        }
    }
}

/// Masqué, un fichier de kyfTopo garde le mot d'une sorte que cette version ne connaît pas : elle ne devient pas « utilise ». Un mot qui
/// pourrait porter une valeur masquée laisse sa place à un autre, tout aussi inconnu.
#[test]
fn une_sorte_inconnue_reste_inconnue_une_fois_masquee() {
    let zones = include_bytes!("../../../../../testdata/format/format-1-zones.kyftopo");
    let session = open(zones).unwrap_or_else(|_| panic!("illisible")).session;
    let count = |session: &Session| {
        let all = session.document().relations().iter();
        all.filter(|own| session.has_newer_kind(&own.id)).count()
    };
    assert_eq!(count(&session), 1);
    for hidden in [NAMES, ADDRESSES, BOTH] {
        let made = made_of(&session, wish(Format::Kyftopo, hidden));
        let again = open(&made.bytes).unwrap_or_else(|_| panic!("illisible")).session;
        assert_eq!(count(&again), 1, "{hidden:?}");
    }
}

/// Suivre un VLAN cache les relations : aucun dessin ne les montre alors, et chacun les compte.
#[test]
fn suivre_un_vlan_cache_les_relations_partout() {
    let base = document(vec![link("r1", ("a", "b"), "Okapi")]);
    let session = Session::new(
        base.with_vlans(vec![Vlan::new(id("v"), VlanId::new(20).unwrap(), "Compta")])
            .unwrap(),
    );
    for format in DRAWINGS {
        let mut wish = wish(format, NOTHING);
        wish.following = VlanId::new(20);
        let made = made_of(&session, wish);
        assert_eq!(arcs(&made, format), 0, "{format:?}");
        let said: Vec<_> = made.changes.iter().chain(&made.relations).collect();
        assert!(
            said.contains(&&"1 relation ne se voit pas".to_owned()),
            "{format:?} : {said:?}"
        );
        // Une image suit le VLAN : elle n'en montre aucune tant qu'elle le suit.
        let is_drawing = matches!(format, Format::DrawIo | Format::Visio);
        assert_eq!(made.relations.is_some(), is_drawing, "{format:?}");
    }
}

/// Celles que l'écran cache se montrent dans ce fichier si on le demande, même en suivant un VLAN dans un dessin.
#[test]
fn celles_que_l_ecran_cache_se_montrent_si_on_le_demande() {
    let all = (0..MANY).map(|rank| link(&format!("r{rank}"), ("a", "b"), &format!("n{rank}")));
    let base = document(all.collect());
    let vlans = vec![Vlan::new(id("v"), VlanId::new(20).unwrap(), "Compta")];
    let session = Session::new(base.with_vlans(vlans).unwrap());
    for format in DRAWINGS {
        let hidden = made_of(&session, wish(format, NOTHING));
        assert_eq!(hidden.relations.as_deref(), Some("21 relations ne se voient pas"));
        let is_drawing = matches!(format, Format::DrawIo | Format::Visio);
        for following in [None, VlanId::new(20)]
            .into_iter()
            .take(1 + usize::from(is_drawing))
        {
            let asked = Wish {
                relations: Some(Relations::All),
                following,
                ..wish(format, NOTHING)
            };
            let made = made_of(&session, asked);
            assert_eq!(arcs(&made, format), 1, "{format:?}");
            assert_eq!(made.relations, None, "{format:?}");
            assert!(!made.changes.iter().any(|line| line.contains("se voi")));
        }
    }
}

/// Visio ne tient pas des milliers de relations : le refus le dit avant que l'on choisisse un fichier, et sans elles il s'écrit.
#[test]
fn trop_de_relations_pour_visio_se_disent() {
    let devices = (0..400).map(|rank| {
        let at = Position {
            x: f64::from(rank % 20) * 160.0,
            y: f64::from(rank / 20) * 150.0,
        };
        Device::new(id(&format!("d{rank}")), "serveur", format!("SRV-{rank}"), at)
    });
    let all = (0..8_000_usize).map(|rank| {
        let (a, b) = (rank % 400, (rank + 1 + rank / 400) % 400);
        link(&format!("r{rank}"), (&format!("d{a}"), &format!("d{b}")), "")
    });
    let document = Document::new("", devices.collect(), Vec::new()).unwrap();
    let mut session = Session::new(document.with_relations(all.collect()).unwrap());
    session.show_relations(Relations::All);
    let subject = Subject {
        saving: session.saving(),
        name: "Plan".to_owned(),
    };
    let Err(why) = make(&subject, wish(Format::Visio, NOTHING)) else {
        panic!("il tient")
    };
    assert_eq!(
        texts::unmade(&why),
        "8\u{202f}000 relations rendent ce dessin trop gros pour Visio. Exportez-le sans elles, ou choisissez un autre format."
    );
    let asked = Wish {
        relations: Some(Relations::Hidden),
        ..wish(Format::Visio, NOTHING)
    };
    let made = made_of(&session, asked);
    assert_eq!(
        made.relations.as_deref(),
        Some("8\u{202f}000 relations ne se voient pas")
    );
}
