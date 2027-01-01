//! Un agrégat : plusieurs câbles, une seule étiquette.

use super::*;
use crate::exporting::mask::Hidden;
use crate::exporting::{Backdrop, Format, Sight, Subject, Wish, make};
use crate::session::Session;
use kyf_scene::Shape;

/// Autant de câbles de SW-A à SW-B, réunis à chaque bout où `is_grouped`. `shut` : l'équipement et le port de ceux qui sont coupés.
fn bundle(
    cables: usize,
    [a, b]: [&str; 2],
    is_grouped: [bool; 2],
    shut: &[(usize, usize)],
    kinds: [&str; 2],
) -> Document {
    let names = ["SW-A", "SW-B"];
    let devices = [(names[0], kinds[0]), (names[1], kinds[1])];
    let document = plan(&devices, &vec![[names[0], names[1], a, b]; cables], &[]);
    let mut devices = document.devices().to_vec();
    devices[1].position.x = 600.0;
    for (device, port) in shut {
        devices[*device].interfaces[*port].disabled = true;
    }
    let groups = (0..2).filter(|side| is_grouped[*side]).map(|side| Aggregate {
        vlans: noted([a, b][side]),
        ..Aggregate::new(
            id(&format!("po-{side}")),
            id(names[side]),
            "Po1",
            (0..cables).map(|rank| id(&format!("p{rank}"))).collect(),
        )
    });
    let mut links = document.links().to_vec();
    // Le dernier est tiré dans l'autre sens : c'est le même agrégat.
    if let Some(last) = links.last_mut() {
        std::mem::swap(&mut last.a, &mut last.b);
    }
    let document = Document::new("Plan", devices, links).unwrap();
    document.with_aggregates(groups.collect()).unwrap()
}

/// Ce que le plan écrit sur ses câbles, et s'il y met un triangle.
fn drawn(document: &Document, number: u16) -> Vec<(String, bool)> {
    let mut session = Session::new(document.clone());
    session.follow(Some(vlan(number)));
    while let Some(draft) = session.draft() {
        assert!(session.receive(draft.compute()));
    }
    let mut all: HashMap<Arc<str>, (String, bool)> = HashMap::new();
    for item in &session.scene().items {
        let Shape::Label(label) = &item.shape else {
            continue;
        };
        let Some(frame) = label.frame.as_ref() else {
            continue;
        };
        let text = label.lines[0].text();
        let own = all.entry(Arc::clone(&item.object)).or_default();
        // De loin, le même câble a une étiquette plus courte : elle a le même triangle.
        assert!(own.0.is_empty() || own.1 == frame.alert, "{text}");
        if text.len() > own.0.len() {
            *own = (text.to_owned(), frame.alert);
        }
    }
    all.into_values().collect()
}

/// Combien de câbles, ceux qui sont coupés, et ce que dit l'étiquette.
type Cut<'a> = (usize, &'a [(usize, usize)], &'a str);

const SWITCHES: [&str; 2] = ["switch", "switch"];

/// Que le câble coupé soit le premier ou non, l'agrégat le dit, et le VLAN y passe encore.
#[test]
fn un_agregat_dit_combien_de_ses_ports_sont_coupes() {
    let cases: [Cut<'_>; 7] = [
        (2, &[], "T 30"),
        (2, &[(0, 0)], "T 30, 1 port coupé sur 2"),
        (2, &[(1, 1)], "T 30, 1 port coupé sur 2"),
        // Le même câble, à ses deux bouts.
        (2, &[(0, 1), (1, 1)], "T 30, 1 port coupé sur 2"),
        (4, &[(0, 1), (1, 3)], "T 30, 2 ports coupés sur 4"),
        (2, &[(0, 0), (1, 1)], "T 30, port coupé"),
        (3, &[(0, 0), (0, 1), (0, 2)], "T 30, port coupé"),
    ];
    for is_grouped in [[true, true], [true, false], [false, true]] {
        for (cables, shut, text) in cases {
            let what = format!("{cables} {shut:?} {is_grouped:?}");
            let document = bundle(cables, ["t 30", "t 30"], is_grouped, shut, SWITCHES);
            let passing = on(&document, 30).unwrap();
            let is_alert = text != "T 30";
            for link in document.links() {
                let sign = &passing.signs[&link.id];
                assert_eq!((&*sign.text, sign.alert), (text, is_alert), "{what}");
                assert_eq!(sign.short, "T 30");
            }
            let passes = passing.vlan.cables > 0;
            assert_eq!(passing.vlan.cables + passing.vlan.shut, cables, "{what}");
            assert_eq!(passing.reached, [passes, passes], "{what}");
            assert_eq!(passing.cables, vec![true; cables], "{what}");
            // Une seule étiquette pour tous.
            assert_eq!(drawn(&document, 30), [(text.to_owned(), is_alert)], "{what}");
        }
    }
}

/// L'image exportée dit la même chose, avec son triangle, masquée ou non.
#[test]
fn un_export_dit_aussi_les_ports_coupes_d_un_agregat() {
    for cable in 0..2 {
        let document = bundle(2, ["t 30", "t 30"], [true, true], &[(1, cable)], SWITCHES);
        for is_hidden in [false, true] {
            let wish = Wish {
                format: Format::Svg,
                backdrop: Backdrop::Light,
                hidden: Hidden {
                    names: is_hidden,
                    addresses: is_hidden,
                },
                following: Some(vlan(30)),
            };
            let subject = Subject {
                saving: Session::new(document.clone()).saving(),
                name: "essai".to_owned(),
            };
            let made = make(&subject, wish, Sight::default(), &|| false).unwrap();
            let svg = String::from_utf8(made.bytes.to_vec()).unwrap();
            assert!(svg.contains("T 30, 1 port coupé sur 2"), "{cable} {is_hidden}");
            assert_eq!(svg.matches("M12 3.5L22 20.5").count(), 1, "{cable} {is_hidden}");
            assert!(!svg.contains("-pale\" transform"), "{cable} {is_hidden}");
        }
    }
}

/// Un désaccord se dit d'abord, et ne cache pas le port coupé.
#[test]
fn un_agregat_dit_son_desaccord_et_ses_ports_coupes() {
    let both = [true, true];
    let said = |a: &str, b: &str, shut: &[(usize, usize)]| {
        drawn(&bundle(2, [a, b], both, shut, SWITCHES), 30).pop().unwrap()
    };
    let lonely = "T 30, côté SW-A seulement";
    assert_eq!(said("t 20,30", "t 20", &[]), (lonely.to_owned(), true));
    assert_eq!(
        said("t 20,30", "t 20", &[(0, 0)]),
        (format!("{lonely}, 1 port coupé sur 2"), true)
    );
    assert_eq!(
        said("20 t 30", "30", &[(0, 1)]),
        ("T 30 / U 30, 1 port coupé sur 2".to_owned(), true)
    );
    // Rien ne passe : plus de désaccord à dire.
    assert_eq!(
        said("t 20,30", "t 20", &[(0, 0), (0, 1)]),
        ("T 30, port coupé".to_owned(), true)
    );
    // Un nom coupé se lit en entier avec le reste.
    let full = Sign {
        full: Some("entier".to_owned()),
        ..sign("T", vlan(30), None)
    };
    let full = aggregate::partly(&full, 1, 2);
    assert_eq!(full.full.as_deref(), Some("entier, 1 port coupé sur 2"));
}

/// Réunis d'un seul côté, ses câbles peuvent ne pas dire la même chose en face : le désaccord d'un seul se voit, où qu'il soit.
#[test]
fn le_desaccord_d_un_seul_cable_se_voit() {
    for odd in 0..3 {
        let document = bundle(3, ["t 20,30", "t 20,30"], [true, false], &[], SWITCHES);
        let mut devices = document.devices().to_vec();
        devices[1].interfaces[odd].vlans = noted("t 20");
        let other = Document::new("Plan", devices, document.links().to_vec()).unwrap();
        let other = other.with_aggregates(document.aggregates().to_vec()).unwrap();
        assert_eq!(
            drawn(&other, 30),
            [("T 30, côté SW-A seulement".to_owned(), true)],
            "{odd}"
        );
        assert_eq!(
            on(&other, 30).unwrap().summary(false),
            "3 câbles, 1 d'un seul côté"
        );
    }
}

/// Un agrégat vers deux équipements : deux traits, et chacun ne dit que ses ports.
#[test]
fn un_agregat_vers_deux_equipements_les_dit_un_par_un() {
    let devices = [("SW-A", "switch"), ("SW-B", "switch"), ("SW-C", "switch")];
    let cables = [["SW-A", "SW-B", "t 30", "t 30"], ["SW-A", "SW-C", "t 30", "t 30"]];
    let document = plan(&devices, &cables, &[]);
    let mut all = document.devices().to_vec();
    all[2].interfaces[0].disabled = true;
    let group = Aggregate {
        vlans: noted("t 30"),
        ..Aggregate::new(id("po"), id("SW-A"), "Po1", vec![id("p0"), id("p1")])
    };
    let document = Document::new("Plan", all, document.links().to_vec()).unwrap();
    let document = document.with_aggregates(vec![group]).unwrap();
    let passing = on(&document, 30).unwrap();
    assert_eq!(&*passing.signs[&id("l0")].text, "T 30");
    assert_eq!(&*passing.signs[&id("l1")].text, "T 30, port coupé");
    assert_eq!(passing.reached, [true, true, false]);
}

/// De 2 à 4 câbles, coupés ou non : l'alerte est là si la Revue trouve à redire ou si un port est coupé, et jamais sinon.
#[test]
fn la_vue_et_la_revue_sont_d_accord_sur_un_agregat() {
    let settings = [
        "", "10", "30", "t 10", "t 10,30", "t 1-4094", "10 t 30", "30 t 10", "10 v 30", "v 30",
    ];
    let (mut alerts, mut partly) = (0, 0);
    for kinds in [SWITCHES, ["switch", "telephone"]] {
        for a in settings {
            for b in settings {
                for is_grouped in [[true, true], [true, false]] {
                    for (cables, shut) in (2..=4).flat_map(|all| (0..=all).map(move |shut| (all, shut))) {
                        // Les derniers, l'un à un bout, l'autre à l'autre.
                        let ports: Vec<_> = (0..shut).map(|rank| (rank % 2, cables - 1 - rank)).collect();
                        let document = bundle(cables, [a, b], is_grouped, &ports, kinds);
                        let blamed = blamed(&document);
                        for number in [10, 30] {
                            let what =
                                format!("{kinds:?} [{a}] [{b}] {is_grouped:?} {cables} {shut} {number}");
                            let Some(passing) = on(&document, number) else {
                                continue;
                            };
                            let signs: Vec<_> = passing.signs.values().collect();
                            assert!(signs.is_empty() || signs.len() == cables, "{what}");
                            assert!(signs.windows(2).all(|two| two[0] == two[1]), "{what}");
                            let Some(sign) = signs.first() else {
                                assert!(!blamed.contains(&number), "{what}");
                                continue;
                            };
                            assert_eq!(sign.alert, shut > 0 || blamed.contains(&number), "{what}");
                            assert_eq!(passing.vlan.shut, shut, "{what}");
                            assert_eq!(passing.devices, if shut < cables { 2 } else { 0 }, "{what}");
                            let is_partly = shut > 0 && shut < cables;
                            assert_eq!(
                                sign.text.ends_with(&format!(" sur {cables}")),
                                is_partly,
                                "{what}"
                            );
                            alerts += usize::from(blamed.contains(&number));
                            partly += usize::from(is_partly);
                        }
                    }
                }
            }
        }
    }
    assert!(alerts > 500 && partly > 500, "{alerts} {partly}");
}
