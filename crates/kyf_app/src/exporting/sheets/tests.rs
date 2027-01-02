use super::*;
use crate::exporting::mask::Hidden;
use crate::exporting::tests::reader::{Reader, Value};
use crate::exporting::{Format, Made, Shot, Sight, make};
use crate::samples::{bundles, siege};
use crate::session::relations::Relations;
use kyf_format::Kept;
use kyf_model::{
    Criticality, Device, DeviceDetails, End, Interface, LabelSettings, Link, ObjectId, Page, PortVlans,
    Position, Presence, Relation, RelationKind, Status, Vlan, VlanId, VlanLabels, noted,
};

const NOTHING: Hidden = Hidden {
    names: false,
    addresses: false,
};
const BOTH: Hidden = Hidden {
    names: true,
    addresses: true,
};

fn id(text: &str) -> ObjectId {
    ObjectId::new(text)
}

/// Un schéma inventé. Pour chaque page, son nom et ses équipements ; `vlans` câbles par page, chacun dans son VLAN.
pub fn book(pages: &[(&str, usize)], vlans: u16) -> Document {
    let (mut devices, mut links) = (Vec::new(), Vec::new());
    for (page, (_, count)) in pages.iter().enumerate() {
        for rank in 0..*count {
            let place = Position {
                x: 180.0 * (rank % 12) as f64,
                y: 160.0 * (rank / 12) as f64,
            };
            let name = format!("SW-{}-{}", page + 1, rank + 1);
            let mut own = Device::new(id(&format!("d{page}-{rank}")), "switch", name, place);
            own.address = Some(format!("10.{}.{}.{}/24", page + 1, rank / 200, rank % 200 + 1));
            own.page = (page > 0).then(|| id(&format!("p{page}")));
            own.interfaces = (0..u32::from(vlans).min(64) * 2)
                .map(|port| {
                    let number = (port as u16 / 2 + 64 * (rank as u16 / 2)) % vlans + 10;
                    Interface {
                        vlans: Some(PortVlans {
                            untagged: VlanId::new(number),
                            ..PortVlans::default()
                        }),
                        ..Interface::new(id(&format!("i{port}")), format!("Gi0/{port}"))
                    }
                })
                .collect();
            devices.push(own);
        }
        for rank in 1..*count {
            let cables = if rank % 2 == 1 {
                usize::from(vlans).min(64)
            } else {
                0
            };
            for cable in 0..cables.max(1) {
                let end = |rank: usize| End {
                    device: id(&format!("d{page}-{rank}")),
                    interface: (cables > 0).then(|| id(&format!("i{}", cable * 2))),
                };
                let own = id(&format!("l{page}-{rank}-{cable}"));
                let mut link = Link::new(own, end(rank - 1), end(rank), Medium::MultiModeFiber);
                link.page = (page > 0).then(|| id(&format!("p{page}")));
                links.push(link);
            }
        }
    }
    let names = pages.iter().enumerate().map(|(rank, (name, _))| Page {
        id: id(&format!("p{rank}")),
        name: (*name).to_owned(),
    });
    let declared = (0..vlans).map(|rank| Vlan {
        id: id(&format!("v{rank}")),
        number: VlanId::new(rank + 10).unwrap(),
        name: format!("Service {rank}"),
        color: None,
        details: None,
    });
    let labels = LabelSettings {
        vlans: VlanLabels::All,
        addresses: true,
        compact: false,
        ..LabelSettings::default()
    };
    let pages = if pages.len() > 1 {
        names.collect()
    } else {
        Vec::new()
    };
    Document::paged("Réseau d'essai", pages, devices, links)
        .unwrap()
        .with_vlans(declared.collect())
        .unwrap()
        .with_labels(labels)
}

/// Comme s'il venait d'un fichier.
fn subject(document: Document) -> Subject {
    let bytes = kyf_format::write(&document, &Kept::default(), &kyf_format::Routes::new(), None).unwrap();
    let session = crate::files::open(&bytes)
        .unwrap_or_else(|_| panic!("illisible"))
        .session;
    Subject {
        saving: session.saving(),
        name: "Réseau d'essai".to_owned(),
    }
}

fn wish(change: impl FnOnce(&mut Sheets)) -> Wish {
    let mut own = Wish::new(Format::Pdf, NOTHING);
    own.sheets.title = "Réseau d'essai".to_owned();
    own.sheets.date = "01/01/2027".to_owned();
    change(&mut own.sheets);
    own
}

fn printed(document: Document, wish: Wish) -> Made {
    make(&subject(document), wish, Sight::default(), &|| false).unwrap_or_else(|why| panic!("{why:?}"))
}

/// Les textes de chaque feuille.
fn texts_of(made: &Made) -> Vec<Vec<String>> {
    let pdf = Reader::open(&made.bytes);
    let pages = pdf.pages();
    let all = pages
        .iter()
        .map(|page| pdf.texts(page).into_iter().map(|said| said.text).collect());
    all.collect()
}

fn notice(made: &Made) -> Option<&Notice> {
    made.album.as_ref().unwrap().notice.as_ref()
}

#[test]
fn une_page_du_schema_fait_une_feuille() {
    let made = printed(
        book(&[("Vue d'ensemble", 4), ("Étage 1", 3), ("Étage 2", 2)], 2),
        wish(|own| own.author = "Service réseau".to_owned()),
    );
    let sheets = texts_of(&made);
    assert_eq!(sheets.len(), 3);
    assert_eq!(made.album.as_ref().unwrap().count(), 3);
    for (rank, name) in ["Vue d'ensemble", "Étage 1", "Étage 2"].into_iter().enumerate() {
        let has = |text: &str| sheets[rank].iter().any(|own| own == text);
        for text in [
            name,
            "Réseau d'essai",
            "01/01/2027",
            "Service réseau",
            "Fibre multimode",
        ] {
            assert!(has(text), "{text} sur la feuille {rank}");
        }
        assert!(has(&format!("{} / 3", rank + 1)) && has(&format!("SW-{}-1", rank + 1)));
        assert!(!has(&format!("SW-{}-1", (rank + 1) % 3 + 1)), "une autre page");
    }
    assert_eq!((made.names, made.addresses), (9, 9));
    assert_eq!(notice(&made), None);
}

#[test]
fn une_page_ecartee_ne_sort_pas() {
    let pages = [("Une", 2), ("Deux", 2), ("Trois", 2)];
    let made = printed(book(&pages, 1), wish(|own| own.apart = [1].into()));
    let sheets = texts_of(&made);
    assert_eq!(sheets.len(), 2);
    assert!(sheets[1].contains(&"2 / 2".to_owned()) && sheets[1].contains(&"Trois".to_owned()));
    assert!(
        !sheets
            .iter()
            .flatten()
            .any(|text| text == "Deux" || text == "SW-2-1")
    );
    assert_eq!(made.names, 4);
    let all = super::pages(&subject(book(&pages, 1)));
    let apart = |all: &[usize]| all.iter().copied().collect();
    assert_eq!(texts::chosen_pages(&all, &apart(&[])), "Les 3 pages");
    assert_eq!(texts::chosen_pages(&all, &apart(&[1])), "2 pages");
    assert_eq!(texts::chosen_pages(&all, &apart(&[0, 1])), "Trois");
    assert_eq!(all[1].devices, 2);
}

/// Sans cartouche, le fichier ne dit plus rien de lui-même ; sans légende, ses lignes n'y sont plus.
#[test]
fn le_cartouche_et_la_legende_se_retirent() {
    let of = |has_block, has_legend| {
        let made = printed(
            book(&[("Une", 2)], 1),
            wish(|own| {
                own.author = "Service réseau".to_owned();
                (own.has_block, own.has_legend) = (has_block, has_legend);
            }),
        );
        let about = Reader::open(&made.bytes).about();
        (texts_of(&made).concat(), about)
    };
    for (has_block, has_legend) in [(true, true), (true, false), (false, true), (false, false)] {
        let (said, about) = of(has_block, has_legend);
        assert_eq!(said.contains(&"Réseau d'essai".to_owned()), has_block);
        assert_eq!(said.contains(&"Fibre multimode".to_owned()), has_legend);
        assert_eq!(about.len(), if has_block { 2 } else { 0 });
        if has_block {
            assert_eq!(about["Title"], "Réseau d'essai");
            assert_eq!(about["Author"], "Service réseau");
        }
    }
}

/// Un seul avis, le plus gênant : des noms illisibles, puis une page vide, puis une légende à part.
#[test]
fn l_avis_le_plus_genant_vient_seul() {
    let big = ("Bâtiment A", 300);
    let pages = [("Une", 2), big, ("Étage 1", 0)];
    let made = printed(book(&pages, 1), wish(|_| {}));
    let own = notice(&made).unwrap();
    assert_eq!(own.text, "Les noms de Bâtiment A seront illisibles en A4.");
    assert_eq!(
        (own.remedy, own.sheet, own.warns),
        (Some(Remedy::Larger), 1, true)
    );

    let made = printed(book(&[big, big, big], 1), wish(|_| {}));
    assert_eq!(
        notice(&made).unwrap().text,
        "Les noms de 3 pages seront illisibles en A4."
    );

    let huge = ("Bâtiment A", 1_200);
    let larger = |own: &mut Sheets| own.paper = Paper::A3;
    let made = printed(book(&[("Une", 2), huge], 1), wish(larger));
    let own = notice(&made).unwrap();
    assert_eq!(
        own.text,
        "Même en A3, les noms de Bâtiment A seront illisibles. Mieux vaut le découper en plusieurs pages."
    );
    assert_eq!(own.remedy, None);

    let made = printed(book(&[("Une", 2), ("Étage 1", 0)], 1), wish(|_| {}));
    let own = notice(&made).unwrap();
    assert_eq!(own.text, "Étage 1 est vide\u{a0}: sa feuille le sera aussi.");
    assert_eq!((own.remedy, own.sheet), (Some(Remedy::Leave(1)), 1));
    // Sa feuille sort quand même, avec son cartouche.
    assert!(texts_of(&made)[1].contains(&"Étage 1".to_owned()));
    // La seule que l'on imprime ne se retire pas.
    let alone = wish(|own| own.apart = [0].into());
    let made = printed(book(&[("Une", 2), ("Étage 1", 0)], 1), alone);
    assert_eq!(notice(&made).unwrap().remedy, None);
}

#[test]
fn une_longue_legende_prend_la_derniere_feuille() {
    let made = printed(book(&[("Une", 2), ("Deux", 2)], 40), wish(|_| {}));
    let sheets = texts_of(&made);
    assert_eq!(sheets.len(), 3);
    assert!(sheets[0].contains(&"1 / 3".to_owned()));
    let last = &sheets[2];
    assert!(last.contains(&"Légende".to_owned()) && last.contains(&"3 / 3".to_owned()));
    for rank in 0..40 {
        let line = format!("VLAN {}, Service {rank}", rank + 10);
        assert_eq!(last.iter().filter(|text| **text == line).count(), 1, "{line}");
        assert!(!sheets[0].contains(&line));
    }
    let own = notice(&made).unwrap();
    // Un support, quarante VLAN et la lettre « U ».
    assert_eq!(
        own.text,
        "La légende a 42 lignes\u{a0}: elle prend une feuille à elle, à la fin."
    );
    assert_eq!((own.sheet, own.warns), (2, false));
}

#[test]
fn un_schema_sans_rien_ne_s_imprime_pas() {
    let empty = Document::new("Vide", Vec::new(), Vec::new()).unwrap();
    let made = make(&subject(empty), wish(|_| {}), Sight::default(), &|| false);
    assert!(matches!(made, Err(Unmade::Empty)));
}

/// Un nom et une adresse écrits partout, jusque dans le titre, l'auteur et le nom d'une page : une fois masqués, ils ne sont nulle part.
#[test]
fn rien_de_masque_ne_reste_dans_le_cartouche_ni_les_proprietes() {
    let document = book(&[("Autour de SW-1-1", 2), ("10.1.0.2", 2)], 3);
    let make = |hidden| {
        let mut wish = wish(|own| {
            own.title = "Plan de SW-1-1, 10.1.0.1".to_owned();
            own.author = "équipe sw-1-2 (10.1.0.2)".to_owned();
            own.date = "01/01/2027".to_owned();
        });
        wish.hidden = hidden;
        printed(document.clone(), wish)
    };
    let all = |made: &Made| {
        let pdf = Reader::open(&made.bytes);
        let mut text = String::from_utf8_lossy(&pdf.everything()).into_owned();
        text.extend(pdf.about().into_values().chain(texts_of(made).concat()));
        text.to_lowercase()
    };
    let (shown, hidden) = (make(NOTHING), make(BOTH));
    // Quatre équipements, le titre, l'auteur et le nom d'une page.
    assert_eq!((shown.addresses, hidden.addresses), (7, 7));
    for value in ["sw-1-1", "sw-1-2", "10.1.0.1", "10.1.0.2"] {
        assert!(all(&shown).contains(value), "{value}");
        assert!(!all(&hidden).contains(value), "{value}");
    }
    assert_eq!(
        hidden.stays,
        "Restent lisibles\u{a0}: les noms des pages, le titre, l'auteur, les noms de ports et de VLAN, les numéros de VLAN."
    );
}

#[test]
fn l_apercu_est_la_feuille() {
    let made = printed(book(&[("Une", 5), ("Deux", 2)], 1), wish(|_| {}));
    let album = made.album.as_ref().unwrap();
    let sight = Sight {
        density: 1.0,
        side: 2_048,
        room: (474.0, 316.0),
    };
    let shot = |rank| -> Shot {
        album
            .shot(rank, sight, &|| false)
            .unwrap_or_else(|why| panic!("{why:?}"))
    };
    let first = shot(0);
    // 297 sur 210 mm, dans 474 sur 316.
    assert_eq!(first.pixels.size, (447, 316));
    assert_eq!(first.ground, Some(Theme::Light));
    assert!(first.pixels.values[..3].iter().all(|value| *value == 255));
    assert_ne!(first.pixels.values, shot(1).pixels.values);
    assert_eq!(first.pixels.values, shot(0).pixels.values);
    // Au-delà de la dernière, c'est la dernière.
    assert_eq!(shot(9).pixels.values, shot(1).pixels.values);
    assert!(matches!(album.shot(0, sight, &|| true), Err(Unmade::Stopped)));
}

/// Deux mille équipements sur une page, puis soixante pages : le fichier se lit, et rien ne manque.
#[test]
fn un_grand_schema_s_imprime_entier() {
    for pages in [vec![("Tout", 2_000)], vec![("Étage", 30); 60]] {
        let start = std::time::Instant::now();
        let made = printed(book(&pages, 1), wish(|own| own.paper = Paper::A3));
        let (time, size) = (start.elapsed(), made.bytes.len());
        let sheets = texts_of(&made);
        assert_eq!(sheets.len(), pages.len());
        let total: usize = pages.iter().map(|(_, count)| count).sum();
        assert_eq!(made.names, total);
        let names = sheets
            .iter()
            .flatten()
            .filter(|text| text.starts_with("SW-"))
            .count();
        assert_eq!(names, total);
        println!(
            "{} pages, {total} équipements : {time:?}, {size} octets",
            pages.len()
        );
        assert!(size < 12_000_000, "{size}");
    }
}

/// Une façon de parcourir des schémas inventés sans rien apporter de neuf au projet : toujours les mêmes, d'un essai à l'autre.
struct Dice(u64);

impl Dice {
    fn draw(&mut self, most: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as usize % most
    }
}

#[test]
fn au_hasard_chaque_feuille_dit_ce_qu_elle_doit() {
    let mut dice = Dice(7);
    let titles = ["", "Réseau", "Œuvre « à → b »", "très long titre ", "交換機"];
    for round in 0..25 {
        let pages: Vec<(&str, usize)> = (0..=dice.draw(4))
            .map(|rank| (["A", "B", "", "É", "œ"][rank], dice.draw(9)))
            .collect();
        let document = book(&pages, dice.draw(50) as u16 + 1);
        let apart: BTreeSet<usize> = (1..pages.len()).filter(|_| dice.draw(3) == 0).collect();
        let title = titles[dice.draw(titles.len())].repeat(1 + dice.draw(6));
        let mut wish = wish(|own| {
            own.apart.clone_from(&apart);
            own.title = title;
            own.has_legend = dice.draw(3) > 0;
            own.has_block = dice.draw(3) > 0;
        });
        wish.hidden = if dice.draw(2) == 0 { NOTHING } else { BOTH };
        let subject = subject(document.clone());
        let made = make(&subject, wish.clone(), Sight::default(), &|| false);
        let Ok(made) = made else {
            assert!(pages.len() == 1 && pages[0].1 == 0, "{round}");
            continue;
        };
        let again = make(&subject, wish.clone(), Sight::default(), &|| false).unwrap_or_else(|_| panic!());
        assert_eq!(made.bytes, again.bytes, "mêmes réglages, mêmes octets");
        let (pdf, sheets) = (Reader::open(&made.bytes), texts_of(&made));
        assert!(sheets.len() >= pages.len() - apart.len());
        let about = pdf.about();
        assert!(wish.sheets.has_block || about.is_empty());
        for (rank, (_, count)) in pages.iter().enumerate() {
            for device in 0..*count {
                let (name, address) = (
                    format!("SW-{}-{}", rank + 1, device + 1),
                    format!("10.{}.0.{}/24", rank + 1, device + 1),
                );
                let is_there = |text: &String| sheets.iter().flatten().any(|own| own == text);
                let wanted = !apart.contains(&rank) && !wish.hidden.names;
                assert_eq!(is_there(&name), wanted, "{round} {name}");
                assert_eq!(is_there(&address), wanted, "{round} {address}");
            }
        }
        for (rank, page) in pdf.pages().iter().enumerate() {
            assert!(page.get("Annots") == &Value::Null && page.get("AA") == &Value::Null);
            let has = sheets[rank].contains(&format!("{} / {}", rank + 1, sheets.len()));
            assert_eq!(has, wish.sheets.has_block);
        }
    }
}

/// Deux pages reliées : un switch de la première mène à un switch de la seconde, et le premier de tous est sur les deux.
fn linked() -> Document {
    let whole = book(&[("Vue d'ensemble", 3), ("Étage de SW-1-1", 3)], 2);
    let (mut devices, mut links) = (whole.devices().to_vec(), whole.links().to_vec());
    devices[0].elsewhere = vec![Presence {
        page: id("p1"),
        position: Position { x: 0.0, y: 190.0 },
    }];
    let end = |device: &str| End {
        device: id(device),
        interface: None,
    };
    let mut link = Link::new(id("renvoi"), end("d0-2"), end("d1-2"), Medium::Copper);
    link.page = Some(id("p0"));
    links.push(link);
    Document::paged("Réseau d'essai", whole.pages().to_vec(), devices, links)
        .and_then(|own| own.with_vlans(whole.vlans().to_vec()))
        .unwrap()
        .with_labels(whole.labels())
}

/// Un renvoi s'imprime avec sa page : l'équipement et la page où il mène se lisent, et se masquent, sur les deux feuilles. Un équipement
/// de deux pages ne compte qu'une fois.
#[test]
fn les_renvois_s_impriment_et_se_masquent() {
    let shown = printed(linked(), wish(|_| {}));
    let all = texts_of(&shown);
    assert_eq!(all.len(), 2);
    let has = |page: usize, text: &str| all[page].iter().any(|own| own.contains(text));
    assert!(has(0, "SW-2-3") && has(0, "Étage de SW-1-1"), "{:?}", all[0]);
    assert!(has(1, "SW-1-3") && has(1, "Vue d'ensemble"), "{:?}", all[1]);
    assert_eq!((shown.names, shown.addresses), (6, 6));

    let mut hides = wish(|_| {});
    hides.hidden = BOTH;
    let hidden = printed(linked(), hides);
    let all = texts_of(&hidden);
    for text in all.iter().flatten() {
        assert!(!text.contains("SW-") && !text.contains("10."), "{text}");
    }
    let has = |page: usize, text: &str| all[page].iter().any(|own| own.contains(text));
    // Le même remplaçant d'une feuille à l'autre.
    assert!(has(0, "Équipement 6") && has(1, "Équipement 6"), "{all:?}");
    assert!(has(0, "Étage de Équipement 1"), "{:?}", all[0]);
    assert_eq!(hidden.names, 6);
}

/// Chaque feuille a les zones de sa page, et elles seules. Une page qui n'a qu'une zone n'est pas vide, et la légende n'en dit rien.
#[test]
fn les_zones_s_impriment_sur_la_feuille_de_leur_page() {
    use kyf_model::{Area, Extent};
    let zone = |name: &str, page: &str| {
        let size = Extent {
            width: 500.0,
            height: 300.0,
        };
        let mut area = Area::new(id(name), Position { x: 180.0, y: 0.0 }, size);
        area.name = name.to_owned();
        area.page = Some(id(page));
        area
    };
    let areas = vec![zone("Baie nord", "p0"), zone("Étage", "p1"), zone("Cour", "p2")];
    let whole = book(&[("Un", 3), ("Deux", 3), ("Trois", 0)], 2);
    let made = printed(whole.with_areas(areas).unwrap(), wish(|_| {}));
    let all = texts_of(&made);
    assert_eq!(all.len(), 3);
    for (page, own) in all.iter().enumerate() {
        for (rank, name) in ["Baie nord", "Étage", "Cour"].iter().enumerate() {
            assert_eq!(own.iter().any(|text| text == name), rank == page, "{own:?}");
        }
        assert!(
            !own.iter().any(|text| text.to_lowercase().contains("zone")),
            "{own:?}"
        );
    }
    assert!(!notice(&made).is_some_and(|own| own.text.contains("est vide")));
    assert!(!made.lacks.as_ref().is_some_and(|own| own.whole.contains("zones")));
    assert!(made.stays.contains("de zones"), "{}", made.stays);
}

/// Chaque page s'imprime comme elle se voit : avec les routes que l'écran y a laissées, d'où que l'on exporte.
#[test]
fn une_page_s_imprime_comme_elle_se_voit() {
    let mut session = Session::new(linked());
    session.resize(1200.0, 800.0);
    session.go_to_page(1);
    let first = session.sheet().devices()[1].id.clone();
    let paths = |session: &Session| {
        let items = session.scene().items.iter();
        let paths = items.filter(|item| matches!(item.shape, Shape::Path { .. }));
        paths.map(|item| format!("{:?}", item.shape)).collect::<Vec<_>>()
    };
    let start = paths(&session);
    let order = kyf_edit::Command::Move {
        objects: vec![first],
        by: Position { x: 60.0, y: 330.0 },
    };
    session.play(&order).unwrap().unwrap();
    let draft = session.draft().unwrap();
    session.receive(draft.compute());
    let seen = paths(&session);
    assert_ne!(start, seen);
    session.go_to_page(0);
    let saving = session.saving();
    assert_eq!(saving.page(), 0);
    for page in 0..2 {
        session.go_to_page(page);
        let sheet = saving.document().on_page(page);
        let own = redrawn((&sheet, saving.document()), &saving.drawing(page), None, &saving);
        assert_eq!(paths(&own), paths(&session), "page {page}");
    }
    assert_eq!(paths(&session), seen);
}

/// Huit fichiers à ouvrir ailleurs, dans le dossier que dit `KYFTOPO_PDF`. Sans lui, rien ne s'écrit.
#[test]
fn les_exemples_s_ecrivent() {
    let long = "Interconnexion des sites de production, des agences et du centre de secours de la région, version de travail";
    let mut tall = book(&[("Étage 2", 4)], 2);
    let devices: Vec<Device> = tall
        .devices()
        .iter()
        .enumerate()
        .map(|(rank, own)| {
            let mut own = own.clone();
            own.position = Position {
                x: 0.0,
                y: 220.0 * rank as f64,
            };
            own
        })
        .collect();
    tall = Document::new("Étage 2", devices, tall.links().to_vec())
        .and_then(|own| own.with_vlans(tall.vlans().to_vec()))
        .unwrap()
        .with_labels(tall.labels());
    let author = |own: &mut Sheets| own.author = "Service réseau".to_owned();
    let mut masked = wish(author);
    masked.hidden = BOTH;
    let mut veiled = wish(author);
    veiled.hidden = BOTH;
    let followed = |change: fn(&mut Sheets)| Wish {
        following: VlanId::new(30),
        ..wish(change)
    };
    let all = [
        ("1-siege-A4", siege().unwrap(), wish(author)),
        ("2-portrait-sans-auteur", tall, wish(|_| {})),
        (
            "3-trois-pages-legende-a-part",
            book(
                &[("Vue d'ensemble", 6), ("Salle serveurs", 12), ("Étage 1", 0)],
                40,
            ),
            wish(author),
        ),
        (
            "4-agregats-A3-titre-long",
            bundles().unwrap(),
            wish(|own| {
                own.paper = Paper::A3;
                own.title = long.to_owned();
                own.author = "Équipe d'exploitation du réseau".to_owned();
            }),
        ),
        ("5-siege-masque", siege().unwrap(), masked),
        ("6-siege-vlan-30", siege().unwrap(), followed(author)),
        ("7-statuts", with_all_statuses(), wish(author)),
        ("8-statuts-vlan-30", with_all_statuses(), followed(author)),
        (
            "9-deux-pages-et-leurs-renvois",
            with_statuses(linked(), &[("SW-1-1", Status::Down), ("SW-2-3", Status::Planned)]),
            wish(author),
        ),
        ("10-les-memes-masquees", linked(), veiled),
    ];
    for (name, document, mut wish) in all {
        if wish.sheets.title == "Réseau d'essai" {
            wish.sheets.title = document.title().to_owned();
        }
        let made = printed(document, wish);
        assert!(!texts_of(&made).is_empty());
        if let Some(folder) = std::env::var_os("KYFTOPO_PDF") {
            std::fs::write(
                std::path::Path::new(&folder).join(format!("{name}.pdf")),
                &made.bytes,
            )
            .unwrap();
        }
    }
}

/// Une feuille qui fait tomber son fil le dit, et réveille la fenêtre : elle attendrait sinon pour toujours.
#[test]
fn une_feuille_qui_tombe_se_dit() {
    let (sender, woken) = std::sync::mpsc::channel();
    let wake = move || sender.send(()).unwrap();
    let turning = Turning::run(3, wake, |_| panic!("essai : cette feuille tombe"));
    let wait = std::time::Duration::from_secs(20);
    woken.recv_timeout(wait).expect("la fenêtre n'est pas réveillée");
    assert!(matches!(turning.answer(), Some(Err(Unmade::Crash))));
    assert_eq!(turning.rank, 3);
}

/// Renoncer arrête l'impression où qu'elle en soit : le masque, les étiquettes, les dessins, les polices.
#[test]
fn on_y_renonce_a_toute_etape() {
    let subject = subject(book(&[("Cœur", 12), ("Étage", 12)], 2));
    let mut wish = wish(|_| {});
    wish.hidden = BOTH;
    let asked = std::cell::Cell::new(0_usize);
    let count = |most: usize| {
        asked.set(0);
        make(&subject, wish.clone(), Sight::default(), &|| {
            asked.replace(asked.get() + 1) >= most
        })
    };
    assert!(count(usize::MAX).is_ok());
    let whole = asked.get();
    assert!(whole > 200, "{whole}");
    for most in [0, 1, whole / 4, whole / 2, whole - 1] {
        assert!(matches!(count(most), Err(Unmade::Stopped)), "{most} sur {whole}");
        assert_eq!(asked.get(), most + 1, "il s'arrête aussitôt");
    }
}

/// Le PDF suit le VLAN du plan : ses étiquettes ne disent que lui, et la légende aussi. Le reste pâlit, et elle dit pourquoi.
#[test]
fn le_pdf_suit_le_vlan_du_plan_et_sa_legende_aussi() {
    let asked = |vlan, hidden| Wish {
        following: VlanId::new(vlan),
        hidden,
        ..wish(|_| {})
    };
    let made = printed(siege().unwrap(), asked(30, NOTHING));
    let said = texts_of(&made).concat();
    for text in ["VLAN 30, Téléphonie", "Sans le VLAN 30", "U 30", "T 30"] {
        assert!(said.iter().any(|own| own == text), "{text} : {said:?}");
    }
    for text in ["VLAN 10", "VLAN 20", "U 10", "Trunk", "Access"] {
        assert!(!said.iter().any(|own| own.contains(text)), "{text} : {said:?}");
    }
    // Masqué, aucun nom n'y est, même dans une étiquette.
    let hidden = printed(siege().unwrap(), asked(30, BOTH));
    let said = texts_of(&hidden).concat();
    assert!(
        said.iter()
            .all(|own| !own.contains("SW-") && !own.contains("10.0.")),
        "{said:?}"
    );
    assert!(hidden.left.is_empty(), "{:?}", hidden.left.len());
    // Un VLAN que le schéma n'a pas : le PDF de tous les jours.
    let plain = printed(siege().unwrap(), wish(|_| {}));
    assert!(printed(siege().unwrap(), asked(4_001, NOTHING)).bytes == plain.bytes);
    assert!(made.bytes != plain.bytes);
}

/// Le VLAN n'est que sur la seconde page : la première sort quand même, toute pâle, et sa légende ne dit pas qu'elle le montre.
#[test]
fn chaque_page_suit_le_meme_vlan() {
    let whole = book(&[("Rez-de-chaussée", 2), ("Étage", 2)], 1);
    let mut devices = whole.devices().to_vec();
    for own in devices.iter_mut().filter(|own| own.page.is_none()) {
        own.interfaces.iter_mut().for_each(|port| port.vlans = None);
    }
    let document = Document::paged("Plan", whole.pages().to_vec(), devices, whole.links().to_vec())
        .and_then(|own| own.with_vlans(whole.vlans().to_vec()))
        .unwrap();
    let made = printed(
        document,
        Wish {
            following: VlanId::new(10),
            ..wish(|_| {})
        },
    );
    let said = texts_of(&made);
    let has = |page: usize, text: &str| said[page].iter().any(|own| own == text);
    assert_eq!(said.len(), 2);
    assert!(
        has(0, "Sans le VLAN 10") && !has(0, "VLAN 10, Service 0"),
        "{:?}",
        said[0]
    );
    assert!(
        has(1, "VLAN 10, Service 0") && !has(1, "Sans le VLAN 10"),
        "{:?}",
        said[1]
    );
}

/// Le même schéma, où ces équipements ont ce statut.
fn with_statuses(document: Document, statuses: &[(&str, Status)]) -> Document {
    let mut devices = document.devices().to_vec();
    for device in &mut devices {
        if let Some((_, status)) = statuses.iter().find(|(name, _)| *name == &*device.name) {
            device.details = noted(DeviceDetails {
                status: *status,
                criticality: Some(Criticality::Critical),
                ..DeviceDetails::default()
            });
        }
    }
    let pages = document.pages().to_vec();
    Document::paged(document.title(), pages, devices, document.links().to_vec())
        .and_then(|own| own.with_vlans(document.vlans().to_vec()))
        .unwrap()
        .with_labels(document.labels())
}

/// Le siège, avec chaque statut au moins une fois.
fn with_all_statuses() -> Document {
    let siege = siege().unwrap();
    let all = [
        Status::Down,
        Status::Maintenance,
        Status::Planned,
        Status::Active,
        Status::Down,
    ];
    let names: Vec<&str> = siege.devices().iter().map(|own| &*own.name).collect();
    let statuses: Vec<_> = names.into_iter().zip(all.into_iter().cycle()).collect();
    with_statuses(siege.clone(), &statuses)
}

/// Les deux lignes des relations, seulement si la feuille en montre.
#[test]
fn la_legende_imprimee_a_les_relations_que_l_on_voit() {
    let names = crate::legend::RELATIONS;
    let base = book(&[("Une", 3), ("Deux", 2)], 1);
    let [a, b, c] = [0, 1, 2].map(|rank: usize| base.devices()[rank].id.clone());
    let all = [
        (RelationKind::Dependency, a.clone(), b.clone()),
        (RelationKind::Cluster, b, c),
    ];
    let all = all.into_iter().enumerate().map(|(rank, (kind, a, b))| Relation {
        page: base.devices()[0].page.clone(),
        ..Relation::new(id(&format!("lien-{rank}")), kind, a, b)
    });
    let all: Vec<Relation> = all.collect();
    for (count, wanted, seen) in [
        (2, None, [true, true]),
        (1, None, [true, false]),
        (0, None, [false, false]),
        (2, Some(Relations::Chosen), [false, false]),
        (2, Some(Relations::Hidden), [false, false]),
    ] {
        let document = base.clone().with_relations(all[..count].to_vec()).unwrap();
        let mut session = Session::new(document);
        if let Some(wanted) = wanted {
            session.show_relations(wanted);
        }
        let subject = Subject {
            saving: session.saving(),
            name: "Plan".to_owned(),
        };
        let made =
            make(&subject, wish(|_| {}), Sight::default(), &|| false).unwrap_or_else(|why| panic!("{why:?}"));
        let sheets = texts_of(&made);
        let has = |sheet: &[String]| names.map(|name| sheet.iter().any(|own| own == name));
        assert_eq!(has(&sheets[0]), seen, "{count}, {wanted:?} : {:?}", sheets[0]);
        assert_eq!(has(&sheets[1]), [false, false]);
    }
}

/// Chaque signe du plan s'explique à côté de lui, et seulement sur la feuille qui le montre. Trop longue, la légende les a tous, une fois.
#[test]
fn la_legende_imprimee_explique_les_statuts() {
    let statuses = [
        ("SW-1-1", Status::Down),
        ("SW-1-2", Status::Maintenance),
        ("SW-2-1", Status::Planned),
        ("SW-2-2", Status::Down),
    ];
    let names = ["Prévu", "En maintenance", "Hors service"];
    let shown = |sheet: &[String]| names.map(|name| sheet.iter().filter(|own| *own == name).count());
    let pages = [("Une", 2), ("Deux", 2), ("Trois", 2)];
    let sheets = texts_of(&printed(with_statuses(book(&pages, 1), &statuses), wish(|_| {})));
    let all: Vec<_> = sheets.iter().map(|sheet| shown(sheet)).collect();
    assert_eq!(all, [[0, 1, 1], [1, 0, 1], [0, 0, 0]]);
    // « En service » n'a pas de signe, et l'importance n'est pas sur le plan.
    assert!(
        !sheets
            .concat()
            .iter()
            .any(|text| text == "En service" || text.contains("Critique"))
    );
    let sheets = texts_of(&printed(with_statuses(book(&pages, 60), &statuses), wish(|_| {})));
    assert!(sheets.len() > pages.len());
    let (plans, legends) = sheets.split_at(pages.len());
    assert_eq!(shown(&legends.concat()), [1, 1, 1]);
    let order: Vec<String> = legends
        .concat()
        .into_iter()
        .filter(|own| names.contains(&&**own))
        .collect();
    assert_eq!(order, names);
    assert_eq!(shown(&plans.concat()), [0, 0, 0]);
    // Un équipement de deux pages a son signe sur les deux ; celui où mène un renvoi n'en a que sur la sienne.
    let statuses_of_two = [("SW-1-1", Status::Down), ("SW-2-3", Status::Planned)];
    let sheets = texts_of(&printed(with_statuses(linked(), &statuses_of_two), wish(|_| {})));
    let all: Vec<_> = sheets.iter().map(|sheet| shown(sheet)).collect();
    assert_eq!(all, [[0, 0, 1], [1, 0, 1]]);
    let none = wish(|own| own.has_legend = false);
    let sheets = texts_of(&printed(with_statuses(book(&pages, 1), &statuses), none));
    assert_eq!(shown(&sheets.concat()), [0, 0, 0]);
}
