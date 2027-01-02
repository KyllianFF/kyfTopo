use super::*;
use crate::drawio::Reason;
use crate::to_drawio::tests::plan::check_plans;
use crate::to_drawio::tests::random::Random;
use crate::to_drawio::tests::secrets::{NOTHING, marked};
use crate::to_drawio::tests::{all_labels, at, check_read, id, long_names, samples, written_texts};
use crate::visio;
use kyf_model::{CableShape, Device, Link, Medium};
use kyf_scene::Point;
use kyf_scene::theme::Theme;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Read as _;

mod relations;
mod sheets;

/// Les fichiers d'une archive, dépliés sans l'aide de notre lecteur.
fn files(bytes: &[u8]) -> BTreeMap<String, String> {
    let short = |at: usize| usize::from(u16::from_le_bytes([bytes[at], bytes[at + 1]]));
    let long = |at: usize| short(at) + (short(at + 2) << 16);
    let (mut at, mut files) = (0, BTreeMap::new());
    while bytes[at..].starts_with(b"PK\x03\x04") {
        // La date est celle d'une archive sans date.
        assert_eq!((short(at + 10), short(at + 12)), (0, 0x21));
        let (size, name) = (long(at + 18), short(at + 26));
        let data = at + 30 + name;
        let mut text = String::new();
        flate2::read::DeflateDecoder::new(&bytes[data..data + size])
            .read_to_string(&mut text)
            .unwrap();
        files.insert(String::from_utf8(bytes[at + 30..data].to_vec()).unwrap(), text);
        at = data + size;
    }
    files
}

fn export(document: &Document, options: &Options) -> Export {
    write(document, &kyf_layout::layout(document), options).unwrap()
}

fn read_back(bytes: &[u8]) -> crate::drawio::OnePage {
    let import = visio::read(bytes).unwrap_or_else(|error| panic!("{error}"));
    let [page] = <[_; 1]>::try_from(import.split()).unwrap();
    page
}

/// Écrit, relit, compare.
fn check(name: &str, document: &Document, options: &Options) -> Export {
    let export = export(document, options);
    check_syntax(name, &export.bytes);
    let page = read_back(&export.bytes);
    check_read(name, document, options, &export.report, &page, true);
    // Rien de ce que nous écrivons n'est pris pour un ajout.
    assert!(page.report.unsure().is_empty(), "{name}");
    for reason in [
        Reason::Hyperlink,
        Reason::Properties,
        Reason::CableColor,
        Reason::Arrow,
    ] {
        assert_eq!(page.report.count(reason), 0, "{name} : {reason:?}");
    }
    export
}

type Xml<'a> = roxmltree::Node<'a, 'a>;

fn value(shape: Xml, name: &str) -> Option<f64> {
    let cell = shape.children().find(|cell| cell.attribute("N") == Some(name))?;
    cell.attribute("V")?.parse().ok()
}

/// Ce que la description du format exige, et que notre lecture pardonnerait.
fn check_syntax(name: &str, bytes: &[u8]) {
    let files = files(bytes);
    let types = &files["[Content_Types].xml"];
    for (file, text) in &files {
        let xml = roxmltree::Document::parse(text).unwrap_or_else(|error| panic!("{name}, {file} : {error}"));
        if file.ends_with(".rels") {
            // Un lien mène à un fichier de l'archive, jamais dehors.
            let folder = file.replace("_rels/", "");
            let folder = folder.rsplit_once('/').map_or("", |(folder, _)| folder);
            for link in xml.root_element().children() {
                let target = format!("{folder}/{}", link.attribute("Target").unwrap());
                assert!(
                    files.contains_key(target.trim_start_matches('/')),
                    "{name} : {target}"
                );
                assert_eq!(link.attribute("TargetMode"), None);
            }
        } else if file != "[Content_Types].xml" {
            assert!(
                types.contains(&format!("PartName=\"/{file}\"")),
                "{name} : {file}"
            );
        }
    }
    for (_, page) in files
        .iter()
        .filter(|(file, _)| file.starts_with("visio/pages/page") && !file.ends_with("pages.xml"))
    {
        check_page(name, &files, page);
    }
}

fn check_page(name: &str, files: &BTreeMap<String, String>, page: &str) {
    let xml = roxmltree::Document::parse(page).unwrap();
    let mut shapes: HashMap<&str, Xml> = HashMap::new();
    for shape in xml.descendants().filter(|node| node.has_tag_name("Shape")) {
        assert!(
            shapes.insert(shape.attribute("ID").unwrap(), shape).is_none(),
            "{name}"
        );
        for section in shape.children().filter(|node| node.has_tag_name("Section")) {
            let rows = section
                .children()
                .filter_map(|row| row.attribute("N").or(row.attribute("IX")));
            let rows: Vec<&str> = rows.collect();
            assert_eq!(rows.iter().collect::<HashSet<_>>().len(), rows.len(), "{name}");
        }
        for cell in shape.descendants().filter(|node| node.has_tag_name("Cell")) {
            let text = cell.attribute("V").unwrap();
            assert!(!["NaN", "inf", "-inf"].contains(&text), "{name}");
        }
    }
    // Chaque bout collé est bien où est le point de l'équipement qu'il cite.
    for connect in xml.descendants().filter(|node| node.has_tag_name("Connect")) {
        let (wire, device) = (
            shapes[connect.attribute("FromSheet").unwrap()],
            shapes[connect.attribute("ToSheet").unwrap()],
        );
        let end = connect.attribute("FromCell").unwrap().trim_end_matches('X');
        let place: usize = connect
            .attribute("ToCell")
            .unwrap()
            .strip_prefix("Connections.X")
            .unwrap()
            .parse()
            .unwrap();
        let part: usize = connect.attribute("ToPart").unwrap().parse().unwrap();
        assert_eq!(part, 99 + place);
        let master = &files[&format!("visio/masters/master{}.xml", device.attribute("Master").unwrap())];
        let master = roxmltree::Document::parse(master).unwrap();
        let master = master
            .descendants()
            .find(|node| node.has_tag_name("Shape"))
            .unwrap();
        let points = device
            .children()
            .find(|node| node.attribute("N") == Some("Connection"))
            .unwrap();
        let point = points.children().nth(place - 1).unwrap();
        for axis in ["X", "Y"] {
            let own = value(wire, &format!("{end}{axis}")).unwrap();
            let corner = value(device, &format!("Pin{axis}")).unwrap()
                - value(master, &format!("LocPin{axis}")).unwrap();
            assert!(
                (own - corner - value(point, axis).unwrap()).abs() < 1e-5,
                "{name}"
            );
        }
    }
}

#[test]
fn les_exemples_se_relisent() {
    for (name, document) in samples() {
        for theme in [Theme::Light, Theme::Dark] {
            let options = Options {
                theme,
                ..Options::default()
            };
            check(&name, &document, &options);
        }
        let options = Options {
            legend: false,
            ..Options::default()
        };
        check(&name, &document, &options);
    }
}

/// Le plan coupe un nom trop long ; le fichier, jamais.
#[test]
fn un_nom_coupe_sur_le_plan_s_ecrit_en_entier() {
    let document = long_names();
    let export = check("noms longs", &document, &Options::default());
    let files = files(&export.bytes);
    for device in document.devices() {
        let text = format!("<Text><cp IX=\"0\"/>{}", device.name);
        assert!(files.values().any(|file| file.contains(&text)), "{}", device.name);
    }
}

/// Le siège cache ses ports : relu, il ne les invente pas, et le réécrire n'en ajoute pas.
#[test]
fn le_siege_relu_n_a_pas_de_ports_sans_nom_sur_le_plan() {
    let (_, siege) = samples().next().unwrap();
    let mut document = siege;
    for turn in 0..2 {
        let bytes = export(&document, &Options::default()).bytes;
        let odd: Vec<_> = values(&bytes)
            .into_iter()
            .filter(|(_, text)| text.contains('?'))
            .collect();
        assert!(odd.is_empty(), "{turn} {odd:?}");
        document = read_back(&bytes).document;
        let ports = document.devices().iter().flat_map(|device| &device.interfaces);
        assert!(ports.filter(|port| port.name.is_empty()).count() > 10);
        let texts = written_texts(&document);
        assert!(
            !texts.is_empty() && !texts.iter().any(|text| text.contains('?')),
            "{turn} {texts:?}"
        );
    }
}

#[test]
fn des_schemas_au_hasard_se_relisent() {
    let mut random = Random::new(9);
    let mut links = 0;
    for round in 0..300 {
        let document = random.document();
        links += check(&format!("tour {round}"), &document, &Options::default())
            .report
            .shown
            .links;
    }
    assert!(links > 1_500, "{links}");
}

/// Les textes et les données de tous les fichiers, avec leur nom. Un nombre seul est une place ou une taille.
fn values(bytes: &[u8]) -> Vec<(String, String)> {
    let mut all = Vec::new();
    for (file, text) in files(bytes) {
        let xml = roxmltree::Document::parse(&text).unwrap();
        for node in xml.descendants() {
            if node.is_text() {
                all.push(("label".to_owned(), node.text().unwrap().to_owned()));
            }
            let row = node
                .parent()
                .and_then(|row| row.attribute("N"))
                .unwrap_or_default();
            for one in node.attributes() {
                let is_data = one.name() == "V" && node.attribute("N") == Some("Value");
                if is_data || one.value().parse::<f64>().is_err() {
                    let name = if is_data { row } else { one.name() };
                    all.push((name.to_owned(), one.value().to_owned()));
                }
            }
        }
        all.push(("fichier".to_owned(), file));
    }
    all
}

/// Le même essai que pour draw.io : rien que le plan ne montre, et aucun oubli dans ce qui reste en clair.
#[test]
fn le_fichier_ne_dit_que_ce_que_disent_les_etiquettes() {
    check_plans(|document, layout, options| {
        let export = write(document, layout, options).unwrap();
        (values(&export.bytes), export.report)
    });
}

/// Les témoins qui sont dans un fichier, sans leurs numéros.
fn found(document: &Document, options: &Options) -> Vec<String> {
    let all: String = files(&export(document, options).bytes).into_values().collect();
    let words = all.split("Temoin-").skip(1).map(|rest| {
        let end = rest.find(|one: char| !one.is_ascii_lowercase() && one != '-');
        rest[..end.unwrap_or(rest.len())].trim_end_matches('-').to_owned()
    });
    let mut found: Vec<String> = words.collect::<HashSet<_>>().into_iter().collect();
    found.sort();
    found
}

#[test]
fn ce_qui_est_cache_ou_masque_n_est_nulle_part() {
    let plain = Options::default();
    let full = marked(all_labels());
    assert_eq!(
        found(&full, &plain),
        ["ip", "ip-port", "nom", "port", "titre", "vlan"]
    );
    assert_eq!(found(&marked(NOTHING), &plain), ["nom", "titre"]);
    let hidden = Options {
        hide_names: true,
        hide_addresses: true,
        ..plain
    };
    assert_eq!(found(&full, &hidden), ["port", "titre", "vlan"]);
    for device in read_back(&export(&full, &hidden).bytes).document.devices() {
        assert_eq!((&*device.name, device.address.as_deref()), (MASK, Some(MASK)));
    }
    let debug = format!("{:?}", export(&full, &plain));
    assert!(!debug.contains("Temoin"), "{debug}");
}

/// Ni date, ni auteur, ni chemin, ni lien vers l'extérieur ; et deux écritures donnent le même fichier.
#[test]
fn le_fichier_ne_dit_rien_de_son_auteur() {
    let (_, document) = samples().next().unwrap();
    let bytes = export(&document, &Options::default()).bytes;
    assert_eq!(bytes, export(&document, &Options::default()).bytes);
    let known = [
        "http://schemas.microsoft.com/office/visio/2012/main",
        "http://schemas.openxmlformats.org/",
        "http://schemas.microsoft.com/visio/2010/relationships/",
    ];
    for (file, text) in files(&bytes) {
        assert!(!file.contains("docProps"), "{file}");
        let lower = text.to_lowercase();
        for word in [
            "creator",
            "author",
            "created",
            "modified",
            "timesaved",
            "hyperlink",
            "external",
            "file:",
            ":\\",
        ] {
            assert!(!lower.contains(word), "{file} : {word}");
        }
        for (at, _) in text.match_indices("http") {
            assert!(known.iter().any(|known| text[at..].starts_with(known)), "{file}");
        }
    }
}

/// Les points d'un câble, sur le plan, d'après le seul fichier.
fn routes(bytes: &[u8]) -> Vec<Vec<Point>> {
    let files = files(bytes);
    let xml = roxmltree::Document::parse(&files["visio/pages/page1.xml"]).unwrap();
    let wires = xml
        .descendants()
        .filter(|node| node.has_tag_name("Shape") && value(*node, "BeginX").is_some());
    let routes = wires.map(|wire| {
        let cell = |name: &str| value(wire, name).unwrap();
        let geometry = wire
            .children()
            .find(|node| node.attribute("N") == Some("Geometry"))
            .unwrap();
        let rows = geometry
            .children()
            .filter(|row| row.has_tag_name("Row"))
            .map(|row| {
                let is_share = row.attribute("T").unwrap().starts_with("Rel");
                let (wide, high) = if is_share {
                    (cell("Width"), cell("Height"))
                } else {
                    (1.0, 1.0)
                };
                let x = cell("PinX") - cell("LocPinX") + value(row, "X").unwrap() * wide;
                let y = cell("PinY") - cell("LocPinY") + value(row, "Y").unwrap() * high;
                Point::new(x * 96.0, -y * 96.0)
            });
        rows.collect()
    });
    routes.collect()
}

#[test]
fn chaque_cable_passe_ou_il_passe_a_l_ecran() {
    let mut random = Random::new(4);
    let documents = samples()
        .map(|(_, document)| document)
        .chain((0..100).map(|_| random.document()));
    let (mut exact, mut curves) = (0, 0);
    for document in documents.collect::<Vec<_>>() {
        let layout = kyf_layout::layout(&document);
        let mut drawn = routes(&write(&document, &layout, &Options::default()).unwrap().bytes).into_iter();
        let mut shift = None;
        for cable in &layout.cables {
            let link = &document.links()[cable.link];
            let is_loop = link.a.device == link.b.device;
            if is_loop && (link.waypoints.is_empty() || cable.lines()[0].len() < 3) {
                continue;
            }
            for line in cable.lines() {
                let route = drawn.next().unwrap();
                let first = Point::new(route[0].x - line[0].x, route[0].y - line[0].y);
                // La page entière est décalée d'un même pas.
                let shift = *shift.get_or_insert(first);
                let is_near = |a: &Point, b: &Point| {
                    (a.x - b.x - shift.x).abs() < 0.01 && (a.y - b.y - shift.y).abs() < 0.01
                };
                assert!(is_near(&route[0], &line[0]) && is_near(route.last().unwrap(), line.last().unwrap()));
                if cable.shape == CableShape::Curved {
                    curves += 1;
                } else {
                    exact += 1;
                    assert_eq!(route.len(), line.len());
                    assert!(route.iter().zip(line.iter()).all(|(a, b)| is_near(a, b)));
                }
            }
        }
        assert!(drawn.next().is_none());
    }
    assert!(exact > 500 && curves > 100, "{exact} {curves}");
}

#[test]
fn ce_que_visio_ne_porte_pas_est_dit() {
    let devices = vec![
        Device::new(id("a"), "switch", "A", at(0.0)),
        Device::new(id("b"), "zut", "B", at(500.0)),
    ];
    let links = [Medium::Virtual, Medium::Copper]
        .map(|medium| Link::new(id(&format!("{medium:?}")), id("a"), id("b"), medium));
    let title = "Un titre bien trop long pour le nom d'une page";
    let document = Document::new(title, devices, links.to_vec())
        .unwrap()
        .with_labels(all_labels());
    let export = check("pertes", &document, &Options::default());
    let count = |loss| export.report.count(loss);
    assert_eq!(
        (count(Loss::Title), count(Loss::Dash), count(Loss::UnknownKind)),
        (1, 1, 1)
    );
    let (_, full) = samples().nth(1).unwrap();
    assert!(
        self::export(&full, &Options::default())
            .report
            .count(Loss::LooseLabel)
            > 5
    );
    let page = read_back(&export.bytes);
    assert!(page.name.chars().count() <= 31 && title.starts_with(page.name.trim_end_matches('…')));
    assert_eq!(page.report.count(Reason::CableColor), 0);
}

/// Ce que quelqu'un corrige dans Visio : le nom se relit dans le texte, l'adresse dans les données de la forme.
#[test]
fn un_nom_corrige_dans_visio_se_relit() {
    let mut device = Device::new(id("a"), "switch", "Avant", at(0.0));
    device.address = Some("10.0.0.1".into());
    let document = Document::new("T", vec![device], Vec::new()).unwrap();
    let files = files(&export(&document, &Options::default()).bytes);
    let changed = |from: &str, to: &str| {
        let change = |(name, text): (&String, &String)| (name.clone(), text.replace(from, to));
        let files: Vec<(String, String)> = files.iter().map(change).collect();
        let page = read_back(&zip::pack(&files).unwrap());
        let device = &page.document.devices()[0];
        (
            device.name.to_string(),
            device.address.as_deref().map(str::to_owned),
        )
    };
    let address = |text: &str| Some(text.to_owned());
    assert_eq!(
        changed("/>Avant", "/>Après"),
        ("Après".to_owned(), address("10.0.0.1"))
    );
    assert_eq!(changed("V=\"10.0.0.1\"", "V=\"10.0.0.2\"").1, address("10.0.0.2"));
}

/// Deux switchs reliés, et la page de Visio où ils sont, changée par `change`.
fn changed(change: impl Fn(&str) -> String) -> crate::drawio::OnePage {
    let devices = ["a", "b"].map(|name| {
        Device::new(
            id(name),
            "switch",
            name.to_uppercase(),
            at(f64::from(name == "b") * 500.0),
        )
    });
    let links = vec![Link::new(id("l"), id("a"), id("b"), Medium::Copper)];
    let document = Document::new("T", devices.to_vec(), links).unwrap();
    let files = files(&export(&document, &Options::default()).bytes);
    let mut files: Vec<(String, String)> = files.into_iter().collect();
    let page = files
        .iter_mut()
        .find(|(name, _)| name.ends_with("page1.xml"))
        .unwrap();
    let after = change(&page.1);
    assert_ne!(page.1, after);
    page.1 = after;
    read_back(&zip::pack(&files).unwrap())
}

const MARK: &str = "<Row N=\"kyfTopo\"><Cell N=\"Value\" V=\"1\"";

/// Remplace la première fois que `from` se lit après `start`.
fn after(text: &str, start: &str, from: &str, to: &str) -> String {
    let (before, rest) = text.split_at(text.find(start).unwrap());
    assert!(rest.contains(from), "{from}");
    before.to_owned() + &rest.replacen(from, to, 1)
}

/// Ce que quelqu'un ajoute dans Visio à une de nos formes n'est pas repris, mais il est dit.
#[test]
fn ce_qui_est_ajoute_a_une_forme_marquee_est_dit() {
    const LINK: &str = "<Section N=\"Hyperlink\"><Row N=\"h\"><Cell N=\"Address\" V=\"http://exemple.test\"/></Row></Section>";
    let datum = |name: &str| {
        format!("<Row N=\"{name}\"><Cell N=\"Label\" V=\"Contrat\"/><Cell N=\"Value\" V=\"C1\"/></Row>")
    };
    // Un équipement, un câble, puis le fond, qui n'a pas de données.
    for (start, section) in [
        (" Master=", true),
        ("N=\"BeginX\"", true),
        ("<Shape ID=\"1\"", false),
    ] {
        let page = changed(|text| {
            if section {
                after(
                    text,
                    start,
                    "<Section N=\"Property\">",
                    &format!("{LINK}<Section N=\"Property\">{}", datum("Serie")),
                )
            } else {
                let added = format!(
                    "{LINK}<Section N=\"Property\">{}</Section><Section N=\"User\">",
                    datum("Serie")
                );
                after(text, start, "<Section N=\"User\">", &added)
            }
        });
        assert_eq!(page.report.count(Reason::Hyperlink), 1, "{start}");
        let note = page
            .report
            .note(Reason::Properties)
            .unwrap_or_else(|| panic!("{start}"));
        assert_eq!(
            (note.count, note.items[0].text.as_str()),
            (1, "Contrat"),
            "{start}"
        );
        assert_eq!(
            (page.document.devices().len(), page.document.links().len()),
            (2, 1)
        );
    }
    // Une seconde ligne du même nom que l'une des nôtres, et une couleur changée.
    let page = changed(|text| {
        after(
            text,
            " Master=",
            "</Row></Section><Section N=\"Connection\"",
            &format!("</Row>{}</Section><Section N=\"Connection\"", datum("nom")),
        )
    });
    assert_eq!(page.report.count(Reason::Properties), 1);
    let page = changed(|text| {
        let at = text.find("N=\"BeginX\"").unwrap();
        let color = at + text[at..].find("N=\"LineColor\" V=\"").unwrap() + 17;
        format!("{}#ff00ff{}", &text[..color], &text[color + 7..])
    });
    assert_eq!(page.report.count(Reason::CableColor), 1);
}

/// Un décor ne se lit pas : la marque d'un décor ne fait donc taire ni un équipement, ni son câble.
#[test]
fn un_equipement_marque_comme_un_decor_reste_un_equipement() {
    for decor in ["fond", "etiquette", "cercle", "brin", "autre"] {
        let word = MARK.replace("\"1\"", &format!("\"{decor}\""));
        for start in [" Master=", "N=\"BeginX\""] {
            let page = changed(|text| after(text, start, MARK, &word));
            assert_eq!(page.document.links().len(), 1, "{decor}, {start}");
            let kinds: Vec<&str> = page
                .document
                .devices()
                .iter()
                .map(|device| &*device.kind)
                .collect();
            assert_eq!(kinds, ["switch", "switch"], "{decor}, {start}");
        }
        // Sans maître ni type, un câble collé suffit.
        let page = changed(|text| {
            let text = after(text, " Master=", MARK, &word);
            let text = after(&text, " Master=", "<Row N=\"type\">", "<Row N=\"sorte\">");
            text.replacen(" Master=\"1\"", "", 1)
        });
        assert_eq!(
            (page.document.devices().len(), page.document.links().len()),
            (2, 1),
            "{decor}"
        );
    }
}

/// Un type changé dans les données, sous l'icône d'un autre : les deux ne peuvent pas être vrais.
#[test]
fn un_type_que_contredit_son_maitre_est_a_confirmer() {
    let page = changed(|text| after(text, " Master=", "V=\"switch\"", "V=\"pare-feu\""));
    let [unsure] = page.report.unsure() else {
        panic!("{:?}", page.report)
    };
    assert_eq!((unsure.kind, unsure.devices.len()), ("pare-feu", 1));
    // Un type inconnu ne cache pas ce que dit le maître.
    let page = changed(|text| after(text, " Master=", "V=\"switch\"", "V=\"zzz\""));
    assert_eq!(&*page.document.devices()[0].kind, "switch");
    assert_eq!(page.report.count(Reason::Properties), 1);
}

/// Chaque type du catalogue se relit sans doute, à ses trois tailles : le nom de son maître est le sien.
#[test]
fn chaque_type_se_relit_sans_doute() {
    use kyf_model::DeviceSize::{Large, Normal, Small};
    let kinds = kyf_catalog::all()
        .iter()
        .flat_map(|kind| [Small, Normal, Large].map(|size| (kind.key, size)));
    let devices = kinds.enumerate().map(|(rank, (kind, size))| {
        let mut device = Device::new(
            id(&format!("d{rank}")),
            kind,
            format!("N{rank}"),
            at(rank as f64 * 300.0),
        );
        device.size = size;
        device
    });
    let document = Document::new("T", devices.collect(), Vec::new()).unwrap();
    check("catalogue", &document, &Options::default());
}

#[test]
fn un_schema_vide_s_ecrit() {
    let document = Document::new("", Vec::new(), Vec::new()).unwrap();
    let page = read_back(&export(&document, &Options::default()).bytes);
    assert!(page.document.devices().is_empty() && page.name == "Page-1");
}

/// Un grand schéma se relit ; un schéma démesuré est refusé, et non écrit à moitié.
#[test]
fn un_fichier_que_la_lecture_refuserait_ne_s_ecrit_pas() {
    let document = |count: usize| {
        let devices = (0..count).map(|rank| {
            let mut device = Device::new(
                id(&format!("d{rank}")),
                "switch",
                format!("SW-{rank}"),
                at((rank % 100) as f64 * 200.0),
            );
            device.position.y = (rank / 100) as f64 * 200.0;
            device
        });
        Document::new("T", devices.collect(), Vec::new()).unwrap()
    };
    let large = document(3_000);
    assert_eq!(
        read_back(&export(&large, &Options::default()).bytes)
            .document
            .devices()
            .len(),
        3_000
    );
    let huge = document(20_000);
    let refused = write(&huge, &kyf_layout::layout(&huge), &Options::default());
    assert_eq!(refused.unwrap_err().code(), "XCH-014");
}
