use super::*;
use crate::drawio::cells::Area;
use crate::drawio::{Level, OnePage};
use kyf_model::{CableShape, Device, DeviceSize, Document, LineStyle, Medium, PortMode, Position, Speed};
use std::fmt::Write as _;
use std::io::Write as _;

mod hostile;

macro_rules! sample {
    ($($name:literal),* $(,)?) => {
        [$(($name, include_str!(concat!("../../../../testdata/visio/siege/", $name)))),*]
    };
}

/// L'exemple écrit à la main, fichier par fichier.
const SIEGE: [(&str, &str); 15] = sample![
    "[Content_Types].xml",
    "_rels/.rels",
    "visio/document.xml",
    "visio/_rels/document.xml.rels",
    "visio/masters/masters.xml",
    "visio/masters/_rels/masters.xml.rels",
    "visio/masters/master1.xml",
    "visio/masters/master2.xml",
    "visio/masters/master3.xml",
    "visio/masters/master4.xml",
    "visio/masters/master5.xml",
    "visio/pages/pages.xml",
    "visio/pages/_rels/pages.xml.rels",
    "visio/pages/page1.xml",
    "visio/pages/page2.xml",
];
const TYPES: &str = "[Content_Types].xml";
const PAGE: &str = "visio/pages/page1.xml";

/// Une entrée d'archive, dont chaque champ peut mentir.
#[derive(Clone)]
struct Part {
    name: Vec<u8>,
    local_name: Vec<u8>,
    data: Vec<u8>,
    method: u16,
    flags: u16,
    crc: u32,
    size: u32,
    /// Où le sommaire dit qu'elle commence, si ce n'est pas vrai.
    start: Option<u32>,
}

impl Part {
    fn new(name: &str, text: &[u8], is_packed: bool) -> Self {
        let data = if is_packed {
            let mut packer = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
            packer.write_all(text).unwrap();
            packer.finish().unwrap()
        } else {
            text.to_vec()
        };
        Self {
            name: name.into(),
            local_name: name.into(),
            data,
            method: if is_packed { 8 } else { 0 },
            flags: 0,
            crc: crc32fast::hash(text),
            size: text.len() as u32,
            start: None,
        }
    }
}

fn zip(parts: &[Part]) -> Vec<u8> {
    let (mut out, mut list) = (Vec::new(), Vec::new());
    for part in parts {
        let start = part.start.unwrap_or(out.len() as u32);
        let common = |out: &mut Vec<u8>, name: &[u8]| {
            for half in [20, part.flags, part.method, 0, 0] {
                out.extend(half.to_le_bytes());
            }
            for word in [part.crc, part.data.len() as u32, part.size] {
                out.extend(word.to_le_bytes());
            }
            out.extend((name.len() as u16).to_le_bytes());
        };
        out.extend(b"PK\x03\x04");
        common(&mut out, &part.local_name);
        out.extend([0; 2]);
        out.extend(&part.local_name);
        out.extend(&part.data);
        list.extend(b"PK\x01\x02\x14\x00");
        common(&mut list, &part.name);
        list.extend([0; 12]);
        list.extend(start.to_le_bytes());
        list.extend(&part.name);
    }
    let start = out.len() as u32;
    out.extend(&list);
    out.extend(b"PK\x05\x06\0\0\0\0");
    for _ in 0..2 {
        out.extend((parts.len() as u16).to_le_bytes());
    }
    out.extend((list.len() as u32).to_le_bytes());
    out.extend(start.to_le_bytes());
    out.extend([0; 2]);
    out
}

fn packed(files: &[(&str, &str)]) -> Vec<Part> {
    let parts = files.iter();
    parts
        .map(|(name, text)| Part::new(name, text.as_bytes(), true))
        .collect()
}

/// L'exemple, où des fichiers sont changés ou ajoutés.
fn with(changes: &[(&str, &str)]) -> Vec<u8> {
    let is_same = |(name, _): &&(&str, &str)| changes.iter().all(|(own, _)| own != name);
    let kept = SIEGE.iter().filter(is_same).chain(changes);
    zip(&packed(&kept.copied().collect::<Vec<_>>()))
}

/// Un dessin d'une page, avec les maîtres de l'exemple. `settings` : les réglages de sa feuille.
fn drawing(settings: &str, page: &str) -> Vec<u8> {
    let space = "xmlns=\"http://schemas.microsoft.com/office/visio/2012/main\"";
    let page = format!("<PageContents {space}>{page}</PageContents>");
    let pages = format!(
        "<Pages {space} xmlns:r=\"http://r\"><Page ID=\"0\" Name=\"P\"><PageSheet><Cell N=\"PageHeight\" V=\"10\"/>\
         {settings}</PageSheet><Rel r:id=\"rId1\"/></Page></Pages>"
    );
    with(&[(PAGE, &page), ("visio/pages/pages.xml", &pages)])
}

fn cells(values: &[(&str, f64)]) -> String {
    values.iter().fold(String::new(), |mut text, (name, value)| {
        let _ = write!(text, "<Cell N=\"{name}\" V=\"{value}\"/>");
        text
    })
}

/// Une forme de ce maître, à cette place, avec ce texte et ce qu'on y ajoute.
fn shape(id: usize, master: usize, x: f64, y: f64, text: &str, more: &str) -> String {
    let place = cells(&[("PinX", x), ("PinY", y)]);
    format!("<Shape ID=\"{id}\" Type=\"Group\" Master=\"{master}\">{place}{more}<Text>{text}</Text></Shape>")
}

const SWITCH: usize = 3;
const RECTANGLE: usize = 9;

/// Un câble droit d'un point à un autre.
fn cable(id: usize, [x1, y1]: [f64; 2], [x2, y2]: [f64; 2], more: &str) -> String {
    let place = cells(&[
        ("PinX", f64::midpoint(x1, x2)),
        ("PinY", f64::midpoint(y1, y2)),
        ("Width", x2 - x1),
        ("Height", y2 - y1),
        ("LocPinX", (x2 - x1) / 2.0),
        ("LocPinY", (y2 - y1) / 2.0),
        ("BeginX", x1),
        ("BeginY", y1),
        ("EndX", x2),
        ("EndY", y2),
    ]);
    format!("<Shape ID=\"{id}\" Type=\"Shape\" Master=\"8\">{place}{more}</Shape>")
}

fn trace(steps: &[(&str, f64, f64)]) -> String {
    let rows = steps.iter().enumerate().map(|(rank, (kind, x, y))| {
        let place = cells(&[("X", *x), ("Y", *y)]);
        format!("<Row T=\"{kind}\" IX=\"{}\">{place}</Row>", rank + 1)
    });
    let rows: String = rows.collect();
    format!("<Section N=\"Geometry\" IX=\"0\">{rows}</Section>")
}

fn glue(cable: usize, from: usize, to: usize) -> String {
    let one = |cell: &str, to: usize| {
        format!("<Connect FromSheet=\"{cable}\" FromCell=\"{cell}\" ToSheet=\"{to}\" ToCell=\"PinX\"/>")
    };
    one("BeginX", from) + &one("EndX", to)
}

fn page(shapes: &[String], glues: &[String]) -> String {
    let (shapes, glues) = (shapes.concat(), glues.concat());
    format!("<Shapes>{shapes}</Shapes><Connects>{glues}</Connects>")
}

fn one(bytes: &[u8]) -> OnePage {
    let import = read(bytes).unwrap_or_else(|error| panic!("{error}"));
    let [page] = <[_; 1]>::try_from(import.split()).unwrap();
    page
}

fn read_page(shapes: &[String], glues: &[String]) -> OnePage {
    one(&drawing("", &page(shapes, glues)))
}

fn code(bytes: &[u8]) -> &'static str {
    read(bytes).map(|_| ()).unwrap_err().code()
}

fn counts(report: &Report) -> Vec<(Reason, usize)> {
    report
        .notes()
        .iter()
        .map(|note| (note.reason, note.count))
        .collect()
}

fn names(document: &Document) -> Vec<(&str, &str)> {
    let devices = document.devices().iter();
    devices.map(|device| (&*device.name, &*device.kind)).collect()
}

fn at(x: f64, y: f64) -> Position {
    Position { x, y }
}

#[test]
fn le_siege_se_lit() {
    let import = read(&with(&[])).unwrap();
    assert_eq!(import.apart.count(Reason::BackgroundPage), 1);
    let pages = import.split();
    let [page] = pages.as_slice() else { panic!() };
    assert_eq!(page.name, "Siège");
    let devices = page.document.devices();
    let said: Vec<_> = devices
        .iter()
        .map(|one| (&*one.name, &*one.kind, one.address.as_deref(), one.position))
        .collect();
    // L'axe vertical de Visio monte : ce qui est à 7 pouces sur 8,5 est à 144 unités du haut.
    assert_eq!(
        said,
        [
            ("RTR-1", "routeur", Some("10.0.0.1/24"), at(288.0, 144.0)),
            ("SW-1", "switch", Some("192.0.2.10/24"), at(288.0, 432.0)),
            ("SRV-1", "serveur", None, at(672.0, 336.0)),
            ("Automate", "generique", None, at(864.0, 624.0)),
        ]
    );
    let links = page.document.links();
    let rank = |end: &kyf_model::End| page.document.rank(&end.device).unwrap();
    let ends: Vec<_> = links.iter().map(|link| [rank(&link.a), rank(&link.b)]).collect();
    // Le second câble est collé à un morceau de l'icône du serveur.
    assert_eq!(ends, [[0, 1], [1, 2], [1, 3]]);
    assert_eq!(links[0].medium, Medium::Copper);
    let port = &devices[0].interfaces[0];
    assert_eq!(port.vlans.as_ref().unwrap().mode, PortMode::Trunk);
    assert_eq!(links[1].medium, Medium::MultiModeFiber);
    assert_eq!(links[1].speed, Speed::from_mbits(10_000));
    assert_eq!(links[1].shape, Some(CableShape::Angled));
    assert_eq!(links[1].style, Some(LineStyle::Dashed));
    assert_eq!(links[1].waypoints, [at(480.0, 432.0), at(480.0, 336.0)]);
    assert_eq!(page.document.vlans()[0].name, "Voix");

    let mut counts = counts(&page.report);
    counts.sort_by_key(|(reason, _)| format!("{reason:?}"));
    assert_eq!(
        counts,
        [
            (Reason::Arrow, 1),
            (Reason::Hidden, 1),
            (Reason::LooseCable, 1),
            (Reason::Properties, 1),
        ]
    );
    // Le cadre et le texte libre sont repris.
    assert_eq!((page.document.areas().len(), page.document.notes().len()), (1, 1));
    // Le nom d'une donnée est cité, jamais sa valeur.
    let data = page.report.note(Reason::Properties).unwrap();
    assert_eq!(data.items[0].text, "Serial Number");
    assert!(!format!("{:?}", page.report).contains("TEMOIN"));
    let [unsure] = page.report.unsure() else { panic!() };
    assert_eq!((&*unsure.name, unsure.kind), ("rectangle", "generique"));
}

/// Trois pages ordinaires et une d'arrière-plan : un seul schéma, sans celle du fond. Celle qui ne se lit pas est nommée.
#[test]
fn les_pages_font_un_seul_schema() {
    let several = |changes: &[(&str, &str)]| {
        let listed = SIEGE[11].1.replace(
            "</Pages>",
            r#"<Page ID="7" Name="Étage"><PageSheet><Cell N="PageHeight" V="8.5"/></PageSheet><Rel r:id="rId3"/></Page>
               <Page ID="8" Name="Cave"><PageSheet/><Rel r:id="rId4"/></Page></Pages>"#,
        );
        let link = |id: usize| {
            format!(
                r#"<Relationship Id="rId{id}" Type="http://schemas.microsoft.com/visio/2010/relationships/page" Target="page{id}.xml"/>"#
            )
        };
        let links = SIEGE[12]
            .1
            .replace("</Relationships>", &(link(3) + &link(4) + "</Relationships>"));
        let mut all = vec![(SIEGE[11].0, &*listed), (SIEGE[12].0, &*links)];
        all.extend(changes);
        read(&with(&all)).unwrap()
    };
    let (floor, cellar) = ("visio/pages/page3.xml", "visio/pages/page4.xml");
    let page = page(&[shape(1, SWITCH, 2.0, 3.0, "SW-9", "")], &[]);
    let page = format!(
        "<PageContents xmlns=\"http://schemas.microsoft.com/office/visio/2012/main\">{page}</PageContents>"
    );
    let import = several(&[(floor, &page), (cellar, &page)]);
    let document = &import.document;
    let names: Vec<_> = document.pages().iter().map(|page| &*page.name).collect();
    assert_eq!(names, ["Siège", "Étage", "Cave"]);
    assert_eq!(document.devices().len(), 6);
    assert_eq!(document.on_page(2).devices()[0].name, "SW-9");
    assert!(*document.explicit() == **document);
    assert_eq!(import.apart.count(Reason::BackgroundPage), 1);

    // Son fichier manque, ou n'est pas du XML.
    for broken in [
        &[(floor, &*page)][..],
        &[(floor, &page), (cellar, "<PageContents>")],
    ] {
        let import = several(broken);
        let names: Vec<_> = import.pages.iter().map(|page| &*page.name).collect();
        assert_eq!(names, ["Siège", "Étage"]);
        let note = import.apart.note(Reason::UnreadPage).unwrap();
        assert_eq!((note.count, &*note.items[0].text), (1, "Cave"));
    }
}

#[test]
fn un_maitre_inconnu_au_bout_d_un_cable_est_generique_et_compte() {
    let masters = SIEGE[4]
        .1
        .replace("\"Router\"", "\"Boîte bleue\"")
        .replace("\"Routeur\"", "\"Boîte bleue\"");
    let drawing = |name: &str| {
        let shapes = SIEGE[13].1.replace("RTR-1", name);
        one(&with(&[(SIEGE[4].0, &masters), (PAGE, &shapes)]))
    };
    let page = drawing("Accueil");
    assert!(names(&page.document).contains(&("Accueil", "generique")));
    let doubts = |page: &OnePage| -> Vec<(String, &str)> {
        let unsure = page.report.unsure().iter();
        unsure.map(|one| (one.name.clone(), one.kind)).collect()
    };
    assert!(doubts(&page).contains(&("boite bleue".to_owned(), "generique")));
    // Son nom peut proposer un type, comme pour draw.io : il reste à confirmer.
    let page = drawing("RTR-1");
    assert!(names(&page.document).contains(&("RTR-1", "routeur")));
    assert!(doubts(&page).contains(&("boite bleue".to_owned(), "routeur")));
}

/// Un morceau de groupe prend la place que son groupe lui donne, tourné et retourné avec lui.
#[test]
fn un_groupe_tourne_emporte_ce_qu_il_contient() {
    let inner = shape(2, SWITCH, 1.0, 2.0, "A", "");
    let group = |more: &[(&str, f64)]| {
        let place = [("PinX", 5.0), ("PinY", 5.0), ("Width", 4.0), ("Height", 4.0)];
        let place = cells(&place) + &cells(more);
        let shapes = format!("<Shape ID=\"1\" Type=\"Group\">{place}<Shapes>{inner}</Shapes></Shape>");
        read_page(&[shapes], &[]).document.devices()[0].position
    };
    let quarter = std::f64::consts::FRAC_PI_2;
    // Dans le groupe, A est à un pouce à gauche du centre. La page fait dix pouces de haut.
    assert_eq!(group(&[]), at(384.0, 480.0));
    assert_eq!(group(&[("FlipX", 1.0)]), at(576.0, 480.0));
    assert_eq!(group(&[("FlipY", 1.0)]), at(384.0, 480.0));
    // Un quart de tour vers la gauche le met dessous.
    assert_eq!(group(&[("Angle", quarter)]), at(480.0, 576.0));
    assert_eq!(group(&[("Angle", quarter), ("FlipX", 1.0)]), at(480.0, 384.0));
}

#[test]
fn un_plan_a_l_echelle_garde_la_taille_du_papier() {
    let side = cells(&[
        ("Width", 50.0),
        ("Height", 50.0),
        ("LocPinX", 25.0),
        ("LocPinY", 25.0),
    ]);
    let shapes = [
        shape(1, SWITCH, 100.0, 400.0, "A", &side),
        shape(2, SWITCH, 200.0, 400.0, "B", &side),
    ];
    let settings = cells(&[("PageHeight", 500.0), ("PageScale", 1.0), ("DrawingScale", 50.0)]);
    let page = one(&drawing(&settings, &page(&shapes, &[])));
    let places: Vec<_> = page.document.devices().iter().map(|one| one.position).collect();
    assert_eq!(places, [at(192.0, 192.0), at(384.0, 192.0)]);
}

#[test]
fn un_cable_pose_sans_etre_colle_trouve_ce_qu_il_touche() {
    let shapes = [
        shape(1, SWITCH, 2.0, 5.0, "A", ""),
        shape(2, SWITCH, 6.0, 5.0, "B", ""),
        cable(3, [2.5, 5.0], [5.48, 5.0], ""),
        cable(4, [2.5, 5.0], [4.0, 5.0], ""),
    ];
    let page = read_page(&shapes, &[]);
    assert_eq!(page.document.links().len(), 1);
    assert_eq!(page.report.count(Reason::TouchingCable), 1);
    assert_eq!(page.report.count(Reason::LooseCable), 1);
}

#[test]
fn un_trace_garde_ses_coudes_et_perd_ses_ponts() {
    let route = |steps: &[(&str, f64, f64)], more: &str| {
        let shapes = [
            shape(1, SWITCH, 1.0, 5.0, "A", ""),
            shape(2, SWITCH, 9.0, 2.0, "B", ""),
            cable(3, [1.5, 5.0], [8.5, 2.0], &(trace(steps) + more)),
        ];
        let page = read_page(&shapes, &[glue(3, 1, 2)]);
        let link = &page.document.links()[0];
        let shape = link.shape.unwrap_or(page.document.cabling().shape);
        (shape, link.waypoints.clone())
    };
    let corners = [
        ("MoveTo", 0.0, 0.0),
        ("LineTo", 3.0, 0.0),
        ("LineTo", 3.0, -3.0),
        ("LineTo", 7.0, -3.0),
    ];
    let bends = vec![at(432.0, 480.0), at(432.0, 768.0)];
    assert_eq!(route(&corners, ""), (CableShape::Angled, bends.clone()));
    // Un pont au-dessus d'un autre câble.
    let mut bridge = corners.to_vec();
    bridge.splice(1..1, [("LineTo", 1.0, 0.0), ("ArcTo", 1.1, 0.0)]);
    assert_eq!(route(&bridge, ""), (CableShape::Angled, bends));
    let share = [
        ("RelMoveTo", 0.0, 0.0),
        ("RelLineTo", 0.5, 0.5),
        ("RelLineTo", 1.0, 0.0),
        ("RelLineTo", 1.0, 1.0),
    ];
    let bends = vec![at(480.0, 624.0), at(816.0, 480.0)];
    assert_eq!(route(&share, ""), (CableShape::Straight, bends));
    let curve = [("MoveTo", 0.0, 0.0), ("NURBSTo", 7.0, -3.0)];
    assert_eq!(route(&curve, ""), (CableShape::Curved, Vec::new()));
    let straight = [("MoveTo", 0.0, 0.0), ("LineTo", 7.0, -3.0)];
    assert_eq!(route(&straight, ""), (CableShape::Straight, Vec::new()));
    let is_curved = cells(&[("ConLineRouteExt", 2.0)]);
    assert_eq!(route(&straight, &is_curved).0, CableShape::Curved);
}

/// Un texte nettement près d'un bout parle de ce bout ; au milieu, il parle du câble.
#[test]
fn l_etiquette_d_un_cable_dit_son_bout_ou_son_milieu() {
    let page = |x: f64| {
        let more = cells(&[("TxtPinX", x), ("TxtPinY", 0.0)]) + "<Text>Gi1/0/1</Text>";
        let shapes = [
            shape(1, SWITCH, 1.0, 5.0, "A", ""),
            shape(2, SWITCH, 9.0, 5.0, "B", ""),
            cable(3, [1.5, 5.0], [8.5, 5.0], &more),
        ];
        read_page(&shapes, &[glue(3, 1, 2)])
    };
    let ports = |page: &OnePage| -> Vec<usize> {
        let devices = page.document.devices().iter();
        devices
            .map(|one| {
                one.interfaces
                    .iter()
                    .filter(|port| port.name == "Gi1/0/1")
                    .count()
            })
            .collect()
    };
    assert_eq!(ports(&page(0.5)), [1, 0]);
    assert_eq!(ports(&page(6.5)), [0, 1]);
    let middle = page(3.0);
    assert_eq!(ports(&middle), [0, 0]);
    assert_eq!(middle.report.count(Reason::CableText), 1);
}

#[test]
fn un_groupe_fait_a_la_main_au_bout_d_un_cable_est_un_equipement() {
    let place = cells(&[("PinX", 7.0), ("PinY", 5.0), ("Width", 2.0), ("Height", 2.0)]);
    let part = shape(5, RECTANGLE, 1.0, 1.0, "", "");
    let text = shape(6, RECTANGLE, 1.0, 0.2, "Badgeuse", "");
    let shapes = [
        shape(1, SWITCH, 2.0, 5.0, "A", ""),
        format!("<Shape ID=\"4\" Type=\"Group\">{place}<Shapes>{part}{text}</Shapes></Shape>"),
        cable(3, [2.5, 5.0], [6.0, 5.0], ""),
    ];
    let page = read_page(&shapes, &[glue(3, 1, 4)]);
    assert_eq!(
        names(&page.document),
        [("A", "switch"), ("Badgeuse", "generique")]
    );
    assert_eq!(page.document.links().len(), 1);
    assert_eq!(page.report.unsure()[0].name, "groupe");
}

/// Un groupe de quatre pouces, au milieu à droite, avec ce contenu.
fn group(id: usize, inside: &str) -> String {
    let place = cells(&[("PinX", 7.0), ("PinY", 5.0), ("Width", 4.0), ("Height", 4.0)]);
    format!("<Shape ID=\"{id}\" Type=\"Group\">{place}<Shapes>{inside}</Shapes></Shape>")
}

/// Un groupe où un câble relie deux formes est une zone : ses formes et son câble sont repris, qu'un autre câble mène au groupe ou non.
#[test]
fn un_groupe_qui_contient_un_cable_colle_garde_ses_formes() {
    let inside = [
        shape(5, RECTANGLE, 0.5, 1.0, "Appli", ""),
        shape(6, RECTANGLE, 3.0, 1.0, "Base", ""),
        cable(7, [0.8, 1.0], [2.8, 1.0], ""),
    ];
    // Les deux formes peuvent être rangées plus bas que le câble.
    let deeper = [group(8, &inside[..2].concat()), inside[2].clone()];
    for inside in [inside.concat(), deeper.concat()] {
        let shapes = [
            shape(1, SWITCH, 2.0, 5.0, "A", ""),
            group(4, &inside),
            cable(3, [2.5, 5.0], [5.0, 5.0], ""),
        ];
        let page = read_page(&shapes, &[glue(3, 1, 4), glue(7, 5, 6)]);
        assert_eq!(
            names(&page.document),
            [("A", "switch"), ("Appli", "generique"), ("Base", "generique")]
        );
        assert_eq!(page.document.links().len(), 1);
        assert_eq!(page.report.count(Reason::CableToDrawing), 1);
    }
}

/// Ce qu'une icône dessinée à la main contient ne va pas dans le schéma, et se compte.
#[test]
fn ce_qu_un_groupe_devenu_equipement_contient_est_compte() {
    let place = cells(&[("PinX", 1.0), ("PinY", 1.0), ("Width", 1.0), ("Height", 1.0)]);
    let secret = "<Section N=\"Property\"><Row N=\"Serie\"><Cell N=\"Label\" V=\"Numéro\"/><Cell N=\"Value\" \
                  V=\"TEMOIN\"/></Row></Section><Section N=\"Hyperlink\"><Row N=\"a\"><Cell N=\"Address\" \
                  V=\"http://temoin\"/></Row></Section>";
    let foreign = |id: usize, kind: &str, text: &str| {
        format!(
            "<Shape ID=\"{id}\" Type=\"Foreign\">{place}<ForeignData ForeignType=\"{kind}\"/><Text>{text}</Text></Shape>"
        )
    };
    let hidden = cells(&[("LayerMember", 0.0)]);
    let inside = [
        shape(5, RECTANGLE, 1.0, 1.0, "", secret),
        shape(6, RECTANGLE, 1.0, 1.0, "", &hidden),
        foreign(7, "Object", ""),
        foreign(8, "Bitmap", ""),
        // Le texte d'une image nomme l'équipement, et l'image se compte.
        foreign(9, "Bitmap", "Badgeuse"),
        // Un trait du dessin, et un câble dont un seul bout est collé.
        cable(10, [0.2, 0.2], [1.8, 0.2], ""),
        cable(11, [0.2, 0.4], [1.8, 0.4], ""),
        // Un câble rangé avec le groupe où il mène.
        cable(12, [0.2, 0.6], [1.8, 0.6], ""),
    ];
    let shapes = [
        shape(1, SWITCH, 2.0, 5.0, "A", ""),
        group(4, &inside.concat()),
        cable(3, [2.5, 5.0], [5.0, 5.0], ""),
    ];
    let half = "<Connect FromSheet=\"11\" FromCell=\"BeginX\" ToSheet=\"5\"/>".to_owned();
    let settings = "<Section N=\"Layer\"><Row IX=\"0\"><Cell N=\"Visible\" V=\"0\"/></Row></Section>";
    let page = one(&drawing(
        settings,
        &page(&shapes, &[glue(3, 1, 4), half, glue(12, 1, 5)]),
    ));
    assert_eq!(
        names(&page.document),
        [("A", "switch"), ("Badgeuse", "generique")]
    );
    assert_eq!(page.document.links().len(), 2);
    let mut counts = counts(&page.report);
    counts.sort_by_key(|(reason, _)| format!("{reason:?}"));
    assert_eq!(
        counts,
        [
            (Reason::Drawing, 2),
            (Reason::EmbeddedObject, 1),
            (Reason::Hidden, 1),
            (Reason::Hyperlink, 1),
            (Reason::LooseCable, 1),
            (Reason::Picture, 2),
            (Reason::Properties, 1),
        ]
    );
    let said = format!("{:?}", page.report);
    assert!(said.contains("Numéro") && !said.contains("TEMOIN") && !said.contains("temoin"));
}

/// Une icône dessinée à la main avec des connecteurs reste un équipement : ses morceaux n'ont pas de nom.
#[test]
fn une_icone_maison_reste_un_equipement() {
    let box_of = |id: usize, x: f64, text: &str| shape(id, RECTANGLE, x, 1.0, text, "");
    let name = shape(8, RECTANGLE, 1.0, 0.2, "Pare-feu maison", "");
    let straight = cable(7, [0.8, 1.0], [2.8, 1.0], "");
    // Avec un coude, un câble qui revient à son équipement se dessinerait.
    let bends = trace(&[("MoveTo", 0.0, 0.0), ("LineTo", 1.0, 0.5), ("LineTo", 2.0, 0.0)]);
    let bent = cable(7, [0.8, 1.0], [2.8, 1.0], &bends);
    let place = cells(&[("PinX", 1.0), ("PinY", 1.0), ("Width", 1.0), ("Height", 1.0)]);
    let nested = |id: usize, inside: &str| {
        format!("<Shape ID=\"{id}\" Type=\"Group\">{place}<Shapes>{inside}</Shapes></Shape>")
    };
    let switch = shape(1, SWITCH, 2.0, 5.0, "A", "");
    let out = cable(3, [2.5, 5.0], [5.0, 5.0], "");
    let glues = [glue(3, 1, 4), glue(7, 5, 6)];
    let mute = box_of(5, 0.5, "") + &box_of(6, 3.0, "");
    // Le connecteur peut être resté sur la page, et une seule des deux formes porter un texte.
    let half = box_of(5, 0.5, "Pare-feu maison") + &box_of(6, 3.0, "");
    for (inside, outside, drawings) in [
        (format!("{mute}{straight}{name}"), "", 3),
        (format!("{mute}{bent}{name}"), "", 3),
        (format!("{mute}{name}"), &*bent, 3),
        (format!("{half}{bent}"), "", 2),
    ] {
        let shapes = [switch.clone(), group(4, &inside), out.clone(), outside.to_owned()];
        let page = read_page(&shapes, &glues);
        assert_eq!(
            names(&page.document),
            [("A", "switch"), ("Pare-feu maison", "generique")]
        );
        assert_eq!(page.document.links().len(), 1);
        assert_eq!(counts(&page.report), [(Reason::Drawing, drawings)]);
    }
    // Deux équipements reliés, connus par leur nom ou par leur forme : le groupe reste une zone.
    for inside in [
        box_of(5, 0.5, "Baie nord") + &box_of(6, 3.0, "Baie sud"),
        nested(5, &box_of(9, 0.5, "Baie nord")) + &nested(6, &box_of(10, 0.5, "Baie sud")),
        shape(5, SWITCH, 0.5, 1.0, "", "") + &box_of(6, 3.0, "Baie sud"),
    ] {
        let page = read_page(
            &[switch.clone(), group(4, &(inside + &straight)), out.clone()],
            &glues,
        );
        assert_eq!(page.document.devices().len(), 3);
        assert_eq!(page.document.links().len(), 1);
        assert_eq!(page.report.count(Reason::CableToDrawing), 1);
    }
}

/// Une forme dont le texte nomme l'équipement d'à côté est dite par ce nom.
#[test]
fn une_forme_qui_donne_son_nom_ne_compte_qu_une_fois() {
    let inside = shape(5, SWITCH, 1.0, 1.0, "", "") + &shape(6, RECTANGLE, 1.0, 0.2, "Accueil", "");
    let page = read_page(&[group(4, &inside)], &[]);
    assert_eq!(names(&page.document), [("Accueil", "switch")]);
    assert_eq!(counts(&page.report), [(Reason::Grouping, 1)]);
}

/// Un cadre titré autour d'un équipement est une zone, même si son titre nomme l'équipement.
#[test]
fn un_cadre_qui_donne_son_nom_reste_une_zone() {
    let size = |side: f64| cells(&[("Width", side), ("Height", side)]);
    let small = size(0.5) + &cells(&[("LocPinX", 0.25), ("LocPinY", 0.25)]);
    let large = size(3.0) + &cells(&[("LocPinX", 1.5), ("LocPinY", 1.5)]);
    let frame = shape(6, RECTANGLE, 2.0, 2.0, "Baie 3", &large);
    let page = read_page(
        &[group(4, &(frame + &shape(5, SWITCH, 2.0, 2.0, "", &small)))],
        &[],
    );
    assert_eq!(names(&page.document), [("Baie 3", "switch")]);
    assert_eq!(counts(&page.report), [(Reason::Grouping, 1)]);
    let [area] = page.document.areas() else {
        panic!("{:?}", page.report);
    };
    assert_eq!((&*area.name, area.size.width), ("Baie 3", 288.0));
}

/// Le rectangle titré d'une icône faite à la main a la taille de son groupe, aux arrondis près : c'est sa plaque, pas un cadre.
#[test]
fn la_plaque_qui_remplit_son_icone_n_est_pas_une_zone() {
    let sized = |x: f64, y: f64, side: f64| {
        let half = side / 2.0;
        let place = [("PinX", x), ("PinY", y), ("Width", side), ("Height", side)];
        cells(&place) + &cells(&[("LocPinX", half), ("LocPinY", half)])
    };
    for excess in [-1e-9, 0.0, 1e-9] {
        let plate = shape(
            5,
            RECTANGLE,
            1.0,
            1.0,
            "Pare-feu maison",
            &sized(1.0, 1.0, 2.0 + excess),
        );
        let group = sized(7.0, 5.0, 2.0);
        let shapes = [
            shape(1, SWITCH, 2.0, 5.0, "A", ""),
            format!("<Shape ID=\"4\" Type=\"Group\">{group}<Shapes>{plate}</Shapes></Shape>"),
            cable(3, [2.5, 5.0], [6.0, 5.0], ""),
        ];
        let page = read_page(&shapes, &[glue(3, 1, 4)]);
        assert_eq!(names(&page.document)[1].0, "Pare-feu maison");
        assert_eq!(counts(&page.report), [], "{excess}");
    }
}

/// Ce que l'essai au hasard pose sur une page.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Sketch {
    Group,
    /// Un rectangle, avec ou sans texte.
    Box(bool),
    /// Un switch, avec ou sans texte.
    Switch(bool),
    /// Une image ou un document posé, avec ou sans texte.
    Foreign(&'static str, bool),
    Line,
}

/// Une forme de l'essai au hasard : sa sorte, le rang de son groupe, et sa place dans lui.
#[derive(Debug)]
struct Placed {
    sort: Sketch,
    parent: Option<usize>,
    pin: [f64; 2],
}

fn draw(all: &[Placed], of: Option<usize>) -> String {
    let own = all.iter().enumerate().filter(|(_, one)| one.parent == of);
    let own = own.map(|(rank, one)| {
        let (id, [x, y]) = (rank + 1, one.pin);
        let text = |has_text: bool| if has_text { format!("Forme {id}") } else { String::new() };
        let place = |side: f64| cells(&[("PinX", x), ("PinY", y), ("Width", side), ("Height", side)]);
        match one.sort {
            Sketch::Group => format!(
                "<Shape ID=\"{id}\" Type=\"Group\">{}<Shapes>{}</Shapes></Shape>",
                place(2.0),
                draw(all, Some(rank))
            ),
            Sketch::Box(has_text) => shape(id, RECTANGLE, x, y, &text(has_text), ""),
            Sketch::Switch(has_text) => {
                // Plus large qu'un rectangle : aucun ne l'entoure.
                let wide = cells(&[("Width", 1.2), ("LocPinX", 0.6)]);
                shape(id, SWITCH, x, y, &text(has_text), &wide)
            }
            Sketch::Foreign(kind, has_text) => format!(
                "<Shape ID=\"{id}\" Type=\"Foreign\">{}<ForeignData ForeignType=\"{kind}\"/><Text>{}</Text></Shape>",
                place(0.2),
                text(has_text)
            ),
            // Loin de tout : seule sa colle dit où il mène.
            Sketch::Line => cable(id, [x, 300.0 + y], [x + 0.7, 310.0 + y], &format!("<Text>fil {id}.</Text>")),
        }
    });
    own.collect()
}

/// Au hasard : chaque forme, chaque objet et chaque trait est repris ou compté, et une seule fois.
#[test]
fn rien_ne_manque_et_rien_ne_compte_deux_fois() {
    let mut state = 0x9e37_79b9_7f4a_7c15_u64;
    let mut pick = |most: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % most as u64) as usize
    };
    for turn in 0..1_500 {
        let mut all: Vec<Placed> = Vec::new();
        for rank in 0..2 + pick(8) {
            let is_group = |rank: &usize| all[*rank].sort == Sketch::Group;
            let groups: Vec<usize> = (0..rank).filter(is_group).collect();
            let parent = (!groups.is_empty() && pick(4) > 0).then(|| groups[pick(groups.len())]);
            let has_text = pick(3) > 0;
            let sort = match pick(12) {
                0..3 => Sketch::Group,
                3..6 => Sketch::Box(has_text),
                6 => Sketch::Switch(has_text),
                7 => Sketch::Foreign("Object", has_text),
                8 => Sketch::Foreign("Bitmap", has_text),
                _ => Sketch::Line,
            };
            // Chaque forme a son centre à elle, même au fond de plusieurs groupes.
            let own = rank as f64;
            let pin = if parent.is_some() {
                [0.2 + own * 0.17, 0.3 + own * own * 0.019]
            } else {
                [3.0 + own * 3.0, 5.0]
            };
            all.push(Placed { sort, parent, pin });
        }
        let is_line = |rank: &usize| all[*rank].sort == Sketch::Line;
        let (lines, others): (Vec<usize>, Vec<usize>) = (0..all.len()).partition(is_line);
        let mut glues = Vec::new();
        for line in lines.iter().filter(|_| !others.is_empty()) {
            let [from, to] = [0, 1].map(|_| others[pick(others.len())] + 1);
            match pick(6) {
                0 => {}
                1 => glues.push(format!(
                    "<Connect FromSheet=\"{}\" FromCell=\"BeginX\" ToSheet=\"{from}\"/>",
                    line + 1
                )),
                _ => glues.push(glue(line + 1, from, to)),
            }
        }
        let page = read_page(&[draw(&all, None)], &glues);
        let told = || {
            format!(
                "dessin {turn}\n{all:#?}\n{glues:#?}\n{:?}\n{:?}",
                page.document, page.report
            )
        };

        // Le centre d'une forme sur le plan : un groupe de deux pouces commence un pouce avant le sien.
        let center = |rank: usize| {
            let ([mut x, mut y], mut next) = (all[rank].pin, all[rank].parent);
            while let Some(parent) = next {
                (x, y) = (x + all[parent].pin[0] - 1.0, y + all[parent].pin[1] - 1.0);
                next = all[parent].parent;
            }
            at(x * 96.0, (10.0 - y) * 96.0)
        };
        let is_near = |a: Position, b: Position| (a.x - b.x).abs() < 1.0 && (a.y - b.y).abs() < 1.0;
        let notes = page.report.notes().iter();
        let notes =
            notes.filter(|note| note.reason.level() == Level::Left && note.reason != Reason::CableText);
        let items: Vec<_> = notes.flat_map(|note| &note.items).collect();
        let zones = page.report.note(Reason::Zone).map_or(&[][..], |note| &note.items);
        let (devices, areas) = (page.document.devices(), page.document.areas());
        for &rank in &others {
            let (place, text) = (center(rank), format!("Forme {}", rank + 1));
            let is_here = |device: &&Device| is_near(device.position, place);
            let as_device = devices.iter().filter(is_here).count();
            let is_left = |area: Area| {
                let half = at(area.width / 2.0, area.height / 2.0);
                is_near(at(area.corner.x + half.x, area.corner.y + half.y), place)
            };
            let as_area = areas.iter().filter(|area| is_near(area.position, place)).count();
            let as_left = items.iter().filter(|item| item.area.is_some_and(is_left)).count() + as_area;
            let as_zone = zones.iter().filter(|item| item.area.is_some_and(is_left)).count() + as_area;
            // Un rectangle d'un pouce ne peut entourer qu'une image, d'un cinquième de pouce, quand elle devient un équipement.
            let is_around = |other: &usize| {
                let (inside, room) = (center(*other), 0.4 * 96.0 + 0.01);
                matches!(all[*other].sort, Sketch::Foreign(..))
                    && (inside.x - place.x).abs() <= room
                    && (inside.y - place.y).abs() <= room
                    && devices.iter().any(|device| is_near(device.position, inside))
            };
            let is_frame = matches!(all[rank].sort, Sketch::Box(_)) && others.iter().any(is_around);
            if is_frame {
                // Une zone, que son titre nomme ou non ce qu'elle entoure. Sans titre, dans une icône faite à la main, c'est un dessin.
                assert_eq!((as_device, as_left), (0, 1), "cadre {}, {}", rank + 1, told());
                let has_title = all[rank].sort == Sketch::Box(true);
                assert!(as_zone == 1 || !has_title, "cadre {}, {}", rank + 1, told());
                continue;
            }
            assert!(
                as_zone == 0 || all[rank].sort == Sketch::Group,
                "forme {}, {}",
                rank + 1,
                told()
            );
            // Le texte d'une image ou d'un objet peut nommer un équipement : l'image, elle, reste laissée.
            let is_foreign = matches!(all[rank].sort, Sketch::Foreign(..));
            let is_name = |device: &&Device| !is_here(device) && *device.name == *text && !is_foreign;
            let as_name = devices.iter().filter(is_name).count();
            assert_eq!(as_device + as_left + as_name, 1, "forme {}, {}", rank + 1, told());
        }
        let mut left = 0;
        for line in &lines {
            let text = format!("fil {}.", line + 1);
            let count = items.iter().filter(|item| item.text == text).count();
            assert!(count <= 1, "{text} {}", told());
            left += count;
        }
        assert_eq!(left + page.document.links().len(), lines.len(), "{}", told());
        let is_loop = |link: &kyf_model::Link| link.a.device == link.b.device;
        assert!(!page.document.links().iter().any(is_loop), "{}", told());
    }
}

/// Une formule n'est jamais regardée : seule compte la valeur que Visio a gardée.
#[test]
fn une_formule_ne_s_execute_pas() {
    let evil = "<Cell N=\"PinX\" V=\"2\" F=\"RUNADDON(&quot;calc.exe&quot;)\"/><Cell N=\"PinY\" V=\"3\" F=\"1+1\"/>\
                <Section N=\"Property\"><Row N=\"IPAddress\"><Cell N=\"Value\" V=\"10.0.0.9\" \
                F=\"CALLTHIS(&quot;x&quot;)\"/></Row></Section>";
    let shapes = format!("<Shapes><Shape ID=\"1\" Type=\"Shape\" Master=\"3\">{evil}</Shape></Shapes>");
    let page = one(&drawing("", &shapes));
    let device = &page.document.devices()[0];
    assert_eq!(device.position, at(192.0, 672.0));
    assert_eq!(device.address.as_deref(), Some("10.0.0.9"));
    let all = format!("{:?} {:?}", page.document, page.report);
    assert!(!all.contains("RUNADDON") && !all.contains("CALLTHIS") && !all.contains("calc"));
    let sources = [
        include_str!("../visio.rs"),
        include_str!("archive.rs"),
        include_str!("names.rs"),
        include_str!("package.rs"),
        include_str!("page.rs"),
        include_str!("shape.rs"),
    ];
    for source in sources {
        for word in [
            "\"F\"",
            "std::fs",
            "std::net::Tcp",
            "std::net::Udp",
            "std::process",
            "std::env",
        ] {
            assert!(!source.contains(word), "{word}");
        }
    }
}

#[test]
fn ce_qui_vient_d_ailleurs_est_compte_sans_s_ouvrir() {
    let place = cells(&[("PinX", 7.0), ("PinY", 5.0), ("Width", 2.0), ("Height", 2.0)]);
    let foreign = |id: usize, kind: &str| {
        let data = format!(
            "<ForeignData ForeignType=\"{kind}\"><Rel xmlns:r=\"http://r\" r:id=\"rId9\"/></ForeignData>"
        );
        format!("<Shape ID=\"{id}\" Type=\"Foreign\">{place}{data}</Shape>")
    };
    let link = "<Section N=\"Hyperlink\"><Row N=\"a\"><Cell N=\"Address\" V=\"http://127.0.0.1/temoin\"/></Row></Section>";
    let shapes = [
        shape(1, SWITCH, 2.0, 5.0, "A", link),
        foreign(2, "Object"),
        foreign(3, "EnhMetaFile"),
        cable(4, [2.5, 5.0], [6.0, 5.0], ""),
    ];
    // Un câble vers un document posé, et la poignée d'un réseau dessiné en barre.
    let handle = "<Connect FromSheet=\"1\" FromCell=\"Controls.X1\" ToSheet=\"3\"/>".to_owned();
    let page = read_page(&shapes, &[glue(4, 1, 2), handle]);
    for (reason, count) in [
        (Reason::CableToDrawing, 2),
        (Reason::Hyperlink, 1),
        (Reason::EmbeddedObject, 1),
        (Reason::Picture, 1),
    ] {
        assert_eq!(page.report.count(reason), count, "{reason:?}");
    }
    assert!(!format!("{:?}", page.report).contains("temoin"));

    let secret = "Password=TEMOIN; pas même du XML";
    let import = read(&with(&[("visio/data/connections.xml", secret)])).unwrap();
    assert_eq!(import.count(Reason::DataConnection), 1);
    assert!(!format!("{import:?}").contains("Password"));
}

#[test]
fn les_tailles_se_comparent_entre_elles() {
    let sized = |id: usize, side: f64| {
        let size = cells(&[("Width", side), ("Height", side)]);
        shape(id, SWITCH, id as f64 * 2.0, 5.0, "A", &size)
    };
    let page = read_page(&[sized(1, 1.0), sized(2, 1.0), sized(3, 0.5), sized(4, 2.0)], &[]);
    let sizes: Vec<_> = page.document.devices().iter().map(|one| one.size).collect();
    let normal = DeviceSize::Normal;
    assert_eq!(sizes, [normal, normal, DeviceSize::Small, DeviceSize::Large]);
}

#[test]
fn un_dessin_repris_s_ecrit_pour_draw_io() {
    let page = one(&with(&[]));
    let layout = kyf_layout::layout(&page.document);
    let options = crate::to_drawio::Options::default();
    let export = crate::to_drawio::write(&page.document, &layout, &options).unwrap();
    let again = drawio::read(export.text.as_bytes()).unwrap();
    assert_eq!(names(&again.split()[0].document), names(&page.document));
}
