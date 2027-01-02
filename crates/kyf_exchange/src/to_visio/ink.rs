//! Le plan, dessiné en formes de Visio.
//!
//! Visio mesure en pouces, depuis le bas de la page. Une cellule garde sa valeur (`V`) et sa formule (`F`) : nos formules ne servent qu'à
//! ce qui doit suivre un équipement qu'on déplace, et leur valeur est toujours écrite à côté.

use super::icon::{self, Paint, Piece};
use super::zip;
use super::{Loss, Options, Report};
use crate::drawio::{MAX_BYTES, MAX_ELEMENTS};
use crate::to_drawio::cells::{
    self, Arc, Data, Entry, Ink, LEGEND_LINE, LEGEND_WIDTH, Node, Note, Tag, Title, Way, Wire, Zone, draw,
    note_lines,
};
use crate::to_drawio::pages::{Book, Look, Past, Sheet};
use crate::to_drawio::xml::{Color, Escaped};
use kyf_catalog::DeviceKind;
use kyf_layout::{Drawing, Layout, Texts, medium_stroke};
use kyf_model::{CableShape, Document, Medium, fold, one_line, shorten};
use kyf_scene::label::{Side, TEXT_SIZE};
use kyf_scene::path::Ellipse;
use kyf_scene::theme::{Theme, WASH};
use kyf_scene::{Dash, Point, Rect, Token};
use std::collections::{HashMap, HashSet};
use std::fmt::{self, Display, Write as _};

/// Unités du plan dans un pouce.
const INCH: f64 = 96.0;
/// Autour du plan, et le pas où commence la page : les places restent des nombres ronds.
const MARGIN: f64 = 40.0;
const STEP: f64 = 10.0;
/// Caractères du nom d'une page, au plus : Visio n'en prend pas davantage.
const MAX_NAME: usize = 31;
/// Rayon des coins d'un câble à angle.
const ROUNDING: f64 = 8.0;
/// Sous cette taille, une courbe s'écrit en petits traits : ses points sont une part de sa largeur et de sa hauteur.
const THIN: f64 = 1.0;
/// Petits traits entre deux points d'une telle courbe.
const PARTS: usize = 4;
/// Une police remplace la nôtre : la place d'un texte est un peu plus large, pour qu'il tienne sur sa ligne.
const LOOSE: f64 = 1.3;

const HEAD: &str = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n";
const SPACE: &str = "xmlns=\"http://schemas.microsoft.com/office/visio/2012/main\" \
                     xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xml:space=\"preserve\"";
const LINKS: &str = "http://schemas.microsoft.com/visio/2010/relationships";
const FIXED: [(&str, &str); 2] = [
    (
        "_rels/.rels",
        "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
         <Relationship Id=\"rId1\" Type=\"http://schemas.microsoft.com/visio/2010/relationships/document\" \
         Target=\"visio/document.xml\"/></Relationships>",
    ),
    (
        "visio/_rels/document.xml.rels",
        "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
         <Relationship Id=\"rId1\" Type=\"http://schemas.microsoft.com/visio/2010/relationships/masters\" \
         Target=\"masters/masters.xml\"/>\
         <Relationship Id=\"rId2\" Type=\"http://schemas.microsoft.com/visio/2010/relationships/pages\" \
         Target=\"pages/pages.xml\"/></Relationships>",
    ),
];
/// Les tirets d'une relation, dans la liste de Visio : courts et serrés.
const RELATION_DASH: u8 = 9;
/// Sa flèche : deux traits, sans fond.
const OPEN_ARROW: u8 = 1;
/// Le style de départ : un trait fin, sans flèche ni marge.
const STYLES: &str = "<DocumentSettings TopPage=\"0\" DefaultTextStyle=\"0\" DefaultLineStyle=\"0\" DefaultFillStyle=\"0\"/>\
    <FaceNames><FaceName NameU=\"Arial\"/><FaceName NameU=\"Courier New\"/></FaceNames><StyleSheets>\
    <StyleSheet ID=\"0\" NameU=\"No Style\" Name=\"No Style\"><Cell N=\"EnableLineProps\" V=\"1\"/>\
    <Cell N=\"EnableFillProps\" V=\"1\"/><Cell N=\"EnableTextProps\" V=\"1\"/><Cell N=\"LineWeight\" V=\"0.01\"/>\
    <Cell N=\"LineColor\" V=\"#000000\"/><Cell N=\"LinePattern\" V=\"1\"/><Cell N=\"Rounding\" V=\"0\"/>\
    <Cell N=\"BeginArrow\" V=\"0\"/><Cell N=\"EndArrow\" V=\"0\"/><Cell N=\"LineCap\" V=\"0\"/>\
    <Cell N=\"FillForegnd\" V=\"#ffffff\"/><Cell N=\"FillBkgnd\" V=\"#ffffff\"/><Cell N=\"FillPattern\" V=\"1\"/>\
    <Cell N=\"ShdwPattern\" V=\"0\"/><Cell N=\"LeftMargin\" V=\"0\"/><Cell N=\"RightMargin\" V=\"0\"/>\
    <Cell N=\"TopMargin\" V=\"0\"/><Cell N=\"BottomMargin\" V=\"0\"/><Cell N=\"VerticalAlign\" V=\"1\"/>\
    <Cell N=\"TextBkgnd\" V=\"0\"/><Section N=\"Character\"><Row IX=\"0\"><Cell N=\"Font\" V=\"Arial\"/>\
    <Cell N=\"Color\" V=\"#000000\"/><Cell N=\"Style\" V=\"0\"/><Cell N=\"Size\" V=\"0.125\"/></Row></Section>\
    <Section N=\"Paragraph\"><Row IX=\"0\"><Cell N=\"HorzAlign\" V=\"1\"/></Row></Section></StyleSheet></StyleSheets>";

/// La police à chasse fixe de ce style.
const MONO: &str = "Courier New";

/// Un nombre, assez précis pour retrouver le centième d'unité du plan au bout d'une grande page.
struct Exact(f64);

impl Display for Exact {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", (self.0 * 1e7).round() / 1e7 + 0.0)
    }
}

/// Une longueur du plan, en pouces.
fn inches(value: f64) -> Exact {
    Exact(value / INCH)
}

fn cell(out: &mut String, name: &str, value: impl Display) {
    // Écrire dans une chaîne n'échoue jamais.
    let _ = write!(out, "<Cell N=\"{name}\" V=\"{value}\"/>");
}

fn formula(out: &mut String, name: &str, value: impl Display, formula: &str) {
    let _ = write!(out, "<Cell N=\"{name}\" V=\"{value}\" F=\"{formula}\"/>");
}

/// Un rectangle dont le centre est donné, en pouces.
fn placed(out: &mut String, [x, y]: [Exact; 2], [width, height]: [f64; 2]) {
    cell(out, "PinX", x);
    cell(out, "PinY", y);
    cell(out, "Width", inches(width));
    cell(out, "Height", inches(height));
    formula(out, "LocPinX", inches(width / 2.0), "Width*0.5");
    formula(out, "LocPinY", inches(height / 2.0), "Height*0.5");
}

/// Une ligne d'un tracé.
fn row(out: &mut String, rank: usize, kind: &str, values: &[(&str, Exact)]) {
    let _ = write!(out, "<Row T=\"{kind}\" IX=\"{rank}\">");
    for (name, value) in values {
        cell(out, name, value);
    }
    out.push_str("</Row>");
}

/// Un tracé dont les nombres sont une part de la taille de sa forme.
fn geometry(out: &mut String, steps: &[icon::Step], is_filled: bool) {
    out.push_str("<Section N=\"Geometry\" IX=\"0\">");
    cell(out, "NoFill", u8::from(!is_filled));
    for (rank, step) in steps.iter().enumerate() {
        let end = |point: &Point| [("X", Exact(point.x)), ("Y", Exact(point.y))];
        match step {
            icon::Step::Move(point) => row(out, rank + 1, "RelMoveTo", &end(point)),
            icon::Step::Line(point) => row(out, rank + 1, "RelLineTo", &end(point)),
            icon::Step::Curve([a, b, to]) => {
                let [x, y] = end(to);
                let others = [
                    ("A", Exact(a.x)),
                    ("B", Exact(a.y)),
                    ("C", Exact(b.x)),
                    ("D", Exact(b.y)),
                ];
                let [c, d, e, f] = others;
                row(out, rank + 1, "RelCubBezTo", &[x, y, c, d, e, f]);
            }
        }
    }
    out.push_str("</Section>");
}

/// Un rectangle qui occupe toute sa forme.
fn frame(out: &mut String) {
    use icon::Step::{Line, Move};
    let point = |x, y| Point::new(x, y);
    let (start, others) = (point(0.0, 0.0), [(1.0, 0.0), (1.0, 1.0), (0.0, 1.0), (0.0, 0.0)]);
    let steps: Vec<icon::Step> = [Move(start)]
        .into_iter()
        .chain(others.map(|(x, y)| Line(point(x, y))))
        .collect();
    geometry(out, &steps, true);
}

/// Un caractère : sa taille, sa couleur, et s'il est gras.
struct Font(f64, Color, bool);

/// Les caractères d'un texte, et de quel côté il s'aligne : 0 à gauche, 1 au milieu, 2 à droite.
fn fonts(out: &mut String, fonts: &[Font], align: u8) {
    letters(out, "Arial", fonts, align);
}

/// La même chose, dans une autre police.
fn letters(out: &mut String, face: &str, fonts: &[Font], align: u8) {
    out.push_str("<Section N=\"Character\">");
    for (rank, Font(size, color, is_bold)) in fonts.iter().enumerate() {
        let _ = write!(out, "<Row IX=\"{rank}\">");
        cell(out, "Font", face);
        cell(out, "Color", color);
        cell(out, "Style", u8::from(*is_bold));
        cell(out, "Size", inches(*size));
        out.push_str("</Row>");
    }
    out.push_str("</Section><Section N=\"Paragraph\"><Row IX=\"0\">");
    cell(out, "HorzAlign", align);
    out.push_str("</Row></Section>");
}

/// Dit à notre lecture ce qu'est une forme : `1` si ses données parlent pour elle, sinon la sorte de décor qu'elle est.
fn mark(out: &mut String, word: &str) {
    let _ = write!(
        out,
        "<Section N=\"User\"><Row N=\"kyfTopo\"><Cell N=\"Value\" V=\"{word}\" U=\"STR\"/></Row></Section>"
    );
}

/// Les données d'une forme, telles que Visio les montre dans « Données de forme ».
fn properties(out: &mut String, data: &Data) {
    mark(out, "1");
    out.push_str("<Section N=\"Property\">");
    for (name, value) in data {
        let label = match *name {
            "type" => "Type",
            "nom" => "Nom",
            "ip" => "Adresse",
            "support" => "Support",
            "portA" => "Port, premier bout",
            "portB" => "Port, second bout",
            "vlanA" => "VLAN, premier bout",
            "vlanB" => "VLAN, second bout",
            "debit" => "Débit",
            "vlan" => "Numéro",
            "couleur" => "Couleur",
            "genre" => "Relation",
            "statut" => "État",
            other => other,
        };
        let _ = write!(
            out,
            "<Row N=\"{name}\"><Cell N=\"Label\" V=\"{label}\"/><Cell N=\"Value\" V=\"{}\" U=\"STR\"/></Row>",
            Escaped(value)
        );
    }
    out.push_str("</Section>");
}

/// Le tiret de Visio le plus proche. 2 et 3 disent un choix de l'auteur du schéma : ceux d'un support en ont un autre.
fn pattern(dash: Option<Dash>) -> u8 {
    let usual = |medium| medium_stroke(Some(medium)).dash;
    match dash {
        None => 1,
        Some(own) if Some(own) == usual(Medium::FibreChannel) => 4,
        Some(own) if Some(own) == usual(Medium::HighAvailability) => 18,
        Some(own) if Some(own) == usual(Medium::Radio) => 17,
        Some(own) if Some(own) == usual(Medium::Console) => 23,
        Some(own)
            if [Medium::MultiModeFiber, Medium::Wan]
                .iter()
                .any(|one| Some(own) == usual(*one)) =>
        {
            16
        }
        Some(own)
            if [Medium::Aoc, Medium::Virtual]
                .iter()
                .any(|one| Some(own) == usual(*one)) =>
        {
            9
        }
        Some([full, ..]) if full <= 1.0 => 3,
        Some(_) => 2,
    }
}

/// Écrit tout le fichier. `None` si la lecture le refuserait : trop d'octets, ou trop d'éléments.
pub fn write(
    document: &Document,
    layout: &Layout,
    drawing: &Drawing,
    options: &Options,
) -> Option<(Vec<u8>, Report)> {
    let page = Page::new(cells::bounds(document, drawing));
    let ink = Shapes::new(page, options.theme, document.devices().len());
    let (ink, past) = draw(document, layout, drawing, options, ink, (Past::default(), None))?;
    let mut report = past.finish();
    report.add(Loss::LooseLabel, ink.loose);
    report.add(Loss::Dash, ink.dashed.len());
    let title = one_line(document.title());
    let (title, is_cut) = shorten(&title, MAX_NAME);
    report.add(Loss::Title, usize::from(is_cut));
    let page = ink.leaf(if title.is_empty() { "Page-1" } else { &title });
    Some((pack(&files(&[page], &ink.masters))?, report))
}

/// Écrit toutes ces pages. Comme [`write`], `None` si le fichier est trop gros.
pub fn write_pages(sheets: &[Sheet], look: Look) -> Option<(Vec<u8>, Report)> {
    let (options, book) = (look.options(), Book::new(sheets));
    let (names, changed) = names(&book, sheets.len());
    let (mut past, mut leaves) = (Past::default(), Vec::<Leaf>::new());
    let (mut masters, mut ranks) = (Vec::new(), HashMap::new());
    // Un câble dessiné sur deux pages ne compte qu'une fois.
    let (mut loose, mut dashed) = (0, HashSet::new());
    for (sheet, name) in sheets.iter().zip(&names) {
        let drawing = sheet
            .layout
            .clone()
            .write(sheet.document, &Texts::of(sheet.document));
        let page = Page::new(cells::bounds(sheet.document, &drawing));
        let ink = Shapes {
            masters,
            ranks,
            names: names.clone(),
            before: leaves.iter().map(|leaf| leaf.contents.len()).sum(),
            ..Shapes::new(page, look.theme, sheet.document.devices().len())
        };
        let (ink, told) = draw(
            sheet.document,
            sheet.layout,
            &drawing,
            &options,
            ink,
            (past, Some(&book)),
        )?;
        leaves.push(ink.leaf(name));
        loose += ink.loose;
        let links = sheet.document.links();
        let own = ink.dashed.iter().filter_map(|rank| links.get(*rank));
        dashed.extend(own.map(|link| &link.id));
        (past, masters, ranks) = (told, ink.masters, ink.ranks);
    }
    let has_title = sheets
        .iter()
        .any(|sheet| !one_line(sheet.document.title()).is_empty());
    let mut report = past.finish();
    report.add(Loss::LooseLabel, loose);
    report.add(Loss::Dash, dashed.len());
    report.add(Loss::PageName, changed);
    report.add(Loss::TitleOff, usize::from(has_title));
    Some((pack(&files(&leaves, &masters))?, report))
}

/// Les noms des pages, et combien ont changé. Visio les veut courts, et tous différents : un lien ne connaît une page que par son nom.
fn names(book: &Book, count: usize) -> (Vec<String>, usize) {
    let mut seen = HashSet::new();
    let (mut names, mut changed) = (Vec::with_capacity(count), 0);
    for rank in 0..count {
        let own = book.name(rank);
        let wanted = if own.is_empty() {
            format!("Page-{}", rank + 1)
        } else {
            own.clone()
        };
        let (mut name, _) = shorten(&wanted, MAX_NAME);
        let mut number = 1;
        // Au plus un essai par page déjà nommée.
        while !seen.insert(fold(&name)) {
            number += 1;
            let end = format!(" ({number})");
            name = shorten(&wanted, MAX_NAME - end.len()).0 + &end;
        }
        changed += usize::from(!own.is_empty() && name != own);
        names.push(name);
    }
    (names, changed)
}

/// L'archive, si notre lecture l'accepte.
fn pack(files: &[(String, String)]) -> Option<Vec<u8>> {
    let texts = || files.iter().map(|(_, text)| text.as_bytes());
    let elements = texts().flat_map(|text| text.windows(2));
    let elements = elements.filter(|pair| pair[0] == b'<' && pair[1] != b'/');
    if texts().any(|text| text.len() > MAX_BYTES) || elements.count() > MAX_ELEMENTS {
        return None;
    }
    zip::pack(files).filter(|bytes| bytes.len() <= MAX_BYTES)
}

/// La page : ce qu'elle montre du plan.
struct Page(Rect);

impl Page {
    fn new(bounds: Option<Rect>) -> Self {
        let bounds = bounds.unwrap_or(Rect::from_points(Point::default(), Point::new(800.0, 600.0)));
        let bounds = bounds.expand(MARGIN);
        let low = |value: f64| (value / STEP).floor() * STEP;
        let high = |value: f64| (value / STEP).ceil() * STEP;
        Self(Rect::from_points(
            Point::new(low(bounds.min.x), low(bounds.min.y)),
            Point::new(high(bounds.max.x), high(bounds.max.y)),
        ))
    }

    /// Un point du plan, sur la page.
    fn at(&self, point: Point) -> [Exact; 2] {
        [inches(point.x - self.0.min.x), inches(self.0.max.y - point.y)]
    }
}

/// L'icône d'un type, à une taille.
struct Master {
    kind: &'static DeviceKind,
    side: f64,
    /// Combien de morceaux elle a.
    pieces: usize,
    text: String,
}

struct Shapes {
    page: Page,
    theme: Theme,
    /// Le prochain identifiant. La page de fond a le premier, puis chaque équipement le sien : un câble le cite avant qu'il soit écrit.
    next: usize,
    /// Du fond vers l'avant.
    zones: String,
    relations: String,
    wires: String,
    rings: String,
    titles: String,
    nodes: String,
    tags: String,
    connects: String,
    masters: Vec<Master>,
    /// Le rang de chaque maître, par type et par taille.
    ranks: HashMap<(&'static str, u64), usize>,
    /// Où des câbles touchent chaque équipement, depuis son coin en bas à gauche.
    touches: Vec<Vec<Point>>,
    loose: usize,
    /// Les rangs des câbles en tirets de cette page.
    dashed: Vec<usize>,
    /// Le nom de chaque page du fichier : un renvoi y mène.
    names: Vec<String>,
    /// Octets des pages d'avant.
    before: usize,
}

/// Une page écrite.
struct Leaf {
    name: String,
    /// Ce que la liste des pages en dit.
    sheet: String,
    contents: String,
}

impl Shapes {
    fn new(page: Page, theme: Theme, devices: usize) -> Self {
        Self {
            page,
            theme,
            next: devices + 2,
            zones: String::new(),
            relations: String::new(),
            wires: String::new(),
            rings: String::new(),
            titles: String::new(),
            nodes: String::new(),
            tags: String::new(),
            connects: String::new(),
            masters: Vec::new(),
            ranks: HashMap::new(),
            touches: vec![Vec::new(); devices],
            loose: 0,
            dashed: Vec::new(),
            names: Vec::new(),
            before: 0,
        }
    }

    fn color(&self, token: Token) -> Color {
        Color(self.theme.color(token))
    }

    fn id(&mut self) -> usize {
        self.next += 1;
        self.next - 1
    }

    /// Le maître de cette icône, écrit la première fois.
    fn master(&mut self, kind: &'static DeviceKind, side: f64) -> usize {
        let count = self.masters.len();
        let rank = *self.ranks.entry((kind.key, side.to_bits())).or_insert(count);
        if rank == count {
            let pieces = icon::pieces(kind.svg).unwrap_or_else(|| vec![plain(kind)]);
            let half = || [side / 2.0, side / 2.0].map(inches);
            let mut text = String::from(
                "<Shapes><Shape ID=\"5\" Type=\"Group\" LineStyle=\"0\" FillStyle=\"0\" TextStyle=\"0\">",
            );
            placed(&mut text, half(), [side, side]);
            text.push_str("<Shapes>");
            for (rank, piece) in pieces.iter().enumerate() {
                let _ = write!(
                    text,
                    "<Shape ID=\"{}\" Type=\"Shape\" LineStyle=\"0\" FillStyle=\"0\" TextStyle=\"0\">",
                    rank + 6
                );
                formula(&mut text, "PinX", inches(side / 2.0), "Sheet.5!Width*0.5");
                formula(&mut text, "PinY", inches(side / 2.0), "Sheet.5!Height*0.5");
                formula(&mut text, "Width", inches(side), "Sheet.5!Width*1");
                formula(&mut text, "Height", inches(side), "Sheet.5!Height*1");
                formula(&mut text, "LocPinX", inches(side / 2.0), "Width*0.5");
                formula(&mut text, "LocPinY", inches(side / 2.0), "Height*0.5");
                draw_piece(&mut text, piece, side);
                text.push_str("</Shape>");
            }
            text.push_str("</Shapes></Shape></Shapes>");
            self.masters.push(Master {
                kind,
                side,
                pieces: pieces.len(),
                text,
            });
        }
        rank
    }

    /// Le début d'un trait collé à ses deux équipements, de ce point à cet autre.
    fn connector(&mut self, ends: [(usize, Rect); 2], [from, to]: [Point; 2]) -> String {
        let id = self.id();
        let mut out =
            format!("<Shape ID=\"{id}\" Type=\"Shape\" LineStyle=\"0\" FillStyle=\"0\" TextStyle=\"0\">");
        // Vers la droite et vers le haut, comme Visio.
        let (wide, high) = (to.x - from.x, from.y - to.y);
        let [x, y] = self
            .page
            .at(Point::new((from.x + to.x) / 2.0, (from.y + to.y) / 2.0));
        formula(&mut out, "PinX", x, "GUARD((BeginX+EndX)/2)");
        formula(&mut out, "PinY", y, "GUARD((BeginY+EndY)/2)");
        formula(&mut out, "Width", inches(wide), "GUARD(EndX-BeginX)");
        formula(&mut out, "Height", inches(high), "GUARD(EndY-BeginY)");
        formula(&mut out, "LocPinX", inches(wide / 2.0), "GUARD(Width*0.5)");
        formula(&mut out, "LocPinY", inches(high / 2.0), "GUARD(Height*0.5)");
        cell(&mut out, "Angle", 0);
        // Chaque bout est collé à un point de son équipement, au même endroit que sur le plan.
        for ((end, part), ((rank, square), point)) in [("Begin", 9), ("End", 12)]
            .into_iter()
            .zip(ends.iter().zip([from, to]))
        {
            let sheet = rank + 2;
            let place = self.touches.get_mut(*rank).map_or(0, |touches| {
                touches.push(Point::new(point.x - square.min.x, square.max.y - point.y));
                touches.len()
            });
            let glue =
                format!("PAR(PNT(Sheet.{sheet}!Connections.X{place},Sheet.{sheet}!Connections.Y{place}))");
            let [x, y] = self.page.at(point);
            formula(&mut out, &format!("{end}X"), x, &glue);
            formula(&mut out, &format!("{end}Y"), y, &glue);
            let _ = write!(
                self.connects,
                "<Connect FromSheet=\"{id}\" FromCell=\"{end}X\" FromPart=\"{part}\" ToSheet=\"{sheet}\" \
                 ToCell=\"Connections.X{place}\" ToPart=\"{}\"/>",
                99 + place
            );
        }
        out
    }

    /// La page, avec son fond.
    fn leaf(&self, name: &str) -> Leaf {
        let size = [self.page.0.width(), self.page.0.height()];
        let mut back =
            String::from("<Shape ID=\"1\" Type=\"Shape\" LineStyle=\"0\" FillStyle=\"0\" TextStyle=\"0\">");
        placed(&mut back, self.page.at(self.page.0.center()), size);
        cell(&mut back, "LinePattern", 0);
        cell(&mut back, "FillForegnd", self.color(Token::Plan));
        cell(&mut back, "LayerMember", 0);
        mark(&mut back, "fond");
        frame(&mut back);
        back.push_str("</Shape>");

        let mut sheet = String::new();
        cell(&mut sheet, "PageWidth", inches(size[0]));
        cell(&mut sheet, "PageHeight", inches(size[1]));
        for name in ["PageScale", "DrawingScale"] {
            let _ = write!(sheet, "<Cell N=\"{name}\" V=\"1\" U=\"IN\"/>");
        }
        // Le fond est sur un calque verrouillé : il ne se prend pas à la place d'un équipement.
        sheet.push_str("<Section N=\"Layer\"><Row IX=\"0\"><Cell N=\"Name\" V=\"Fond\"/><Cell N=\"Visible\" V=\"1\"/>\
                        <Cell N=\"Print\" V=\"1\"/><Cell N=\"Active\" V=\"0\"/><Cell N=\"Lock\" V=\"1\"/></Row></Section>");

        let connects = if self.connects.is_empty() {
            String::new()
        } else {
            format!("<Connects>{}</Connects>", self.connects)
        };
        Leaf {
            name: name.to_owned(),
            sheet,
            contents: format!(
                "{HEAD}<PageContents {SPACE}><Shapes>{back}{}{}{}{}{}{}{}</Shapes>{connects}</PageContents>",
                self.zones, self.relations, self.wires, self.rings, self.titles, self.nodes, self.tags
            ),
        }
    }
}

/// Tous les fichiers de l'archive.
fn files(pages: &[Leaf], masters: &[Master]) -> Vec<(String, String)> {
    let mut types = String::from(
        "<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
             <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
             <Default Extension=\"xml\" ContentType=\"application/xml\"/>",
    );
    let mut add_type = |name: &str, kind: &str| {
        let _ = write!(
            types,
            "<Override PartName=\"/visio/{name}.xml\" ContentType=\"application/vnd.ms-visio.{kind}+xml\"/>"
        );
    };
    add_type("document", "drawing.main");
    add_type("masters/masters", "masters");
    add_type("pages/pages", "pages");
    let mut rels = String::from(
        "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">",
    );
    let mut book = String::new();
    for (rank, page) in pages.iter().enumerate() {
        let number = rank + 1;
        add_type(&format!("pages/page{number}"), "page");
        let _ = write!(
            rels,
            "<Relationship Id=\"rId{number}\" Type=\"{LINKS}/page\" Target=\"page{number}.xml\"/>"
        );
        let _ = write!(
            book,
            "<Page ID=\"{rank}\" NameU=\"Page-{number}\" Name=\"{}\"><PageSheet LineStyle=\"0\" FillStyle=\"0\" \
                 TextStyle=\"0\">{}</PageSheet><Rel r:id=\"rId{number}\"/></Page>",
            Escaped(&page.name),
            page.sheet
        );
    }
    rels.push_str("</Relationships>");
    let mut list = String::new();
    let mut links = String::from(
        "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">",
    );
    let mut files = Vec::new();
    let mut seen: HashMap<&str, usize> = HashMap::new();
    for (rank, master) in masters.iter().enumerate() {
        let number = rank + 1;
        add_type(&format!("masters/master{number}"), "master");
        // Un même type à deux tailles donne deux maîtres, et deux noms.
        let same = seen.entry(master.kind.key).or_default();
        *same += 1;
        let name = if *same > 1 {
            format!("{} {same}", master.kind.name)
        } else {
            master.kind.name.to_owned()
        };
        let _ = write!(
            list,
            "<Master ID=\"{number}\" NameU=\"{0}\" Name=\"{0}\"><PageSheet LineStyle=\"0\" FillStyle=\"0\" \
                 TextStyle=\"0\">",
            Escaped(&name)
        );
        cell(&mut list, "PageWidth", inches(master.side));
        cell(&mut list, "PageHeight", inches(master.side));
        let _ = write!(list, "</PageSheet><Rel r:id=\"rId{number}\"/></Master>");
        let _ = write!(
            links,
            "<Relationship Id=\"rId{number}\" Type=\"{LINKS}/master\" Target=\"master{number}.xml\"/>"
        );
        files.push((
            format!("visio/masters/master{number}.xml"),
            format!("{HEAD}<MasterContents {SPACE}>{}</MasterContents>", master.text),
        ));
    }
    types.push_str("</Types>");
    links.push_str("</Relationships>");
    let mut all = vec![("[Content_Types].xml".to_owned(), HEAD.to_owned() + &types)];
    all.extend(FIXED.map(|(name, text)| (name.to_owned(), HEAD.to_owned() + text)));
    all.push((
        "visio/pages/_rels/pages.xml.rels".to_owned(),
        HEAD.to_owned() + &rels,
    ));
    all.push((
        "visio/document.xml".to_owned(),
        format!("{HEAD}<VisioDocument {SPACE}>{STYLES}</VisioDocument>"),
    ));
    all.push((
        "visio/masters/masters.xml".to_owned(),
        format!("{HEAD}<Masters {SPACE}>{list}</Masters>"),
    ));
    all.push((
        "visio/masters/_rels/masters.xml.rels".to_owned(),
        HEAD.to_owned() + &links,
    ));
    all.push((
        "visio/pages/pages.xml".to_owned(),
        format!("{HEAD}<Pages {SPACE}>{book}</Pages>"),
    ));
    for (rank, page) in pages.iter().enumerate() {
        all.push((format!("visio/pages/page{}.xml", rank + 1), page.contents.clone()));
    }
    all.extend(files);
    all
}

/// Un carré de la couleur du type, si son icône ne se lit pas.
fn plain(kind: &DeviceKind) -> Piece {
    let color = Color(kind.color).to_string();
    let corners = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0), (0.0, 0.0)];
    let mut steps: Vec<icon::Step> = corners.map(|(x, y)| icon::Step::Line(Point::new(x, y))).to_vec();
    if let Some(first) = steps.first_mut() {
        *first = icon::Step::Move(Point::default());
    }
    Piece {
        steps,
        fill: Some(Paint {
            color: color.trim_start_matches('#').to_owned(),
            clear: 0.0,
        }),
        line: None,
        width: 0.0,
        is_dashed: false,
    }
}

fn draw_piece(out: &mut String, piece: &Piece, side: f64) {
    match &piece.line {
        Some(line) => {
            cell(out, "LineWeight", inches(piece.width * side));
            cell(out, "LineColor", format_args!("#{}", line.color));
            cell(out, "LinePattern", if piece.is_dashed { 2 } else { 1 });
            if line.clear > 0.0 {
                cell(out, "LineColorTrans", Exact(line.clear));
            }
            cell(out, "Rounding", 0);
        }
        None => cell(out, "LinePattern", 0),
    }
    match &piece.fill {
        Some(fill) => {
            cell(out, "FillForegnd", format_args!("#{}", fill.color));
            cell(out, "FillPattern", 1);
            if fill.clear > 0.0 {
                cell(out, "FillForegndTrans", Exact(fill.clear));
            }
        }
        None => cell(out, "FillPattern", 0),
    }
    geometry(out, &piece.steps, piece.fill.is_some());
}

/// Les deux points de contrôle de chaque morceau d'une courbe qui passe par tous ces points, puis son arrivée.
fn curves(route: &[Point]) -> Vec<[Point; 3]> {
    let at = |rank: usize| route.get(rank).or(route.last()).copied().unwrap_or_default();
    let toward = |from: Point, a: Point, b: Point, share: f64| {
        Point::new(from.x + (b.x - a.x) * share, from.y + (b.y - a.y) * share)
    };
    (1..route.len())
        .map(|rank| {
            let (from, to) = (at(rank - 1), at(rank));
            let (before, after) = (at(rank.saturating_sub(2)), at(rank + 1));
            [
                toward(from, before, to, 1.0 / 6.0),
                toward(to, after, from, 1.0 / 6.0),
                to,
            ]
        })
        .collect()
}

/// Une courbe, depuis ce point, morceau par morceau. Elle suit la taille de sa forme, sauf si celle-ci est trop plate pour cela.
fn bent(out: &mut String, from: Point, pieces: &[[Point; 3]]) {
    let to = pieces.last().map_or(from, |piece| piece[2]);
    let (wide, high) = (to.x - from.x, from.y - to.y);
    if wide.abs() > THIN && high.abs() > THIN {
        let part = |point: Point| Point::new((point.x - from.x) / wide, (from.y - point.y) / high);
        let steps = pieces.iter().map(|points| icon::Step::Curve(points.map(part)));
        let steps: Vec<icon::Step> = [icon::Step::Move(Point::default())]
            .into_iter()
            .chain(steps)
            .collect();
        geometry(out, &steps, false);
        return;
    }
    // Seul, un morceau fait tout l'arc : il lui en faut plus.
    let parts = if let [_] = pieces { 4 * PARTS } else { PARTS };
    let (mut points, mut last) = (vec![from], from);
    for piece in pieces {
        points.extend((1..=parts).map(|part| along(last, *piece, part as f64 / parts as f64)));
        last = piece[2];
    }
    broken(out, &points);
}

/// Une ligne brisée. Son dernier point suit la taille de sa forme.
fn broken(out: &mut String, points: &[Point]) {
    let from = points.first().copied().unwrap_or_default();
    out.push_str("<Section N=\"Geometry\" IX=\"0\"><Cell N=\"NoFill\" V=\"1\"/>");
    let last = points.len();
    for (rank, point) in points.iter().enumerate() {
        let (x, y) = (inches(point.x - from.x), inches(from.y - point.y));
        let kind = if rank == 0 { "MoveTo" } else { "LineTo" };
        if rank + 1 == last {
            let _ = write!(out, "<Row T=\"{kind}\" IX=\"{last}\">");
            formula(out, "X", x, "Width*1");
            formula(out, "Y", y, "Height*1");
            out.push_str("</Row>");
        } else {
            row(out, rank + 1, kind, &[("X", x), ("Y", y)]);
        }
    }
    out.push_str("</Section>");
}

/// Un point d'un morceau de courbe, de 0 à 1.
fn along(from: Point, [a, b, to]: [Point; 3], share: f64) -> Point {
    let left = 1.0 - share;
    let parts = [
        left.powi(3),
        3.0 * left * left * share,
        3.0 * left * share * share,
        share.powi(3),
    ];
    let sum = |pick: fn(&Point) -> f64| {
        [from, a, b, to]
            .iter()
            .zip(parts)
            .map(|(point, part)| pick(point) * part)
            .sum()
    };
    Point::new(sum(|point| point.x), sum(|point| point.y))
}

impl Ink for Shapes {
    fn len(&self) -> usize {
        let all = [
            &self.zones,
            &self.relations,
            &self.wires,
            &self.rings,
            &self.titles,
            &self.nodes,
        ];
        let last = [&self.tags, &self.connects];
        all.iter().chain(&last).map(|text| text.len()).sum::<usize>() + self.before
    }

    fn zone(&mut self, zone: &Zone) {
        let id = self.id();
        let mut out =
            format!("<Shape ID=\"{id}\" Type=\"Shape\" LineStyle=\"0\" FillStyle=\"0\" TextStyle=\"0\">");
        let place = zone.place;
        placed(
            &mut out,
            self.page.at(place.center()),
            [place.width(), place.height()],
        );
        cell(&mut out, "LineWeight", inches(1.0));
        cell(&mut out, "LineColor", self.color(zone.token));
        if zone.is_filled {
            cell(&mut out, "FillForegnd", self.color(zone.token));
            cell(&mut out, "FillForegndTrans", Exact(1.0 - WASH));
        } else {
            cell(&mut out, "FillPattern", 0);
        }
        cell(&mut out, "Rounding", inches(zone.corner));
        mark(&mut out, "zone");
        frame(&mut out);
        out.push_str("</Shape>");
        self.zones.push_str(&out);
    }

    /// Son signe est une forme à part, juste au-dessus d'elle.
    fn note(&mut self, note: &Note) {
        let (place, inside) = (note.place, note.inside);
        let size = [place.width(), place.height()];
        let id = self.id();
        let mut out =
            format!("<Shape ID=\"{id}\" Type=\"Shape\" LineStyle=\"0\" FillStyle=\"0\" TextStyle=\"0\">");
        placed(&mut out, self.page.at(place.center()), size);
        match note.line {
            Some(line) => {
                cell(&mut out, "LineWeight", inches(1.0));
                cell(&mut out, "LineColor", self.color(line));
                cell(&mut out, "Rounding", inches(note.corner));
            }
            None => cell(&mut out, "LinePattern", 0),
        }
        match note.ground {
            Some(ground) => cell(&mut out, "FillForegnd", self.color(ground)),
            None => cell(&mut out, "FillPattern", 0),
        }
        // Le texte commence au même endroit que sur le plan, et va à la ligne dans la même largeur.
        let high = size[1] - inside.corner.y;
        cell(&mut out, "TxtPinX", inches(inside.corner.x));
        cell(&mut out, "TxtPinY", inches(high));
        // La chasse fixe de Visio est plus large : une route ne se coupe pas en deux.
        let wide = if note.is_mono { 1.25 } else { 1.0 };
        cell(&mut out, "TxtWidth", inches(wide * inside.width));
        cell(&mut out, "TxtHeight", inches(high));
        cell(&mut out, "TxtLocPinX", 0);
        cell(&mut out, "TxtLocPinY", inches(high));
        cell(&mut out, "VerticalAlign", 0);
        let color = self.color(Token::Text);
        if note.is_mono {
            letters(&mut out, MONO, &[Font(inside.size, color, false)], 0);
        } else {
            fonts(&mut out, &[Font(inside.size, color, false)], 0);
        }
        mark(&mut out, "note");
        frame(&mut out);
        let lines: Vec<String> = note_lines(note.text)
            .map(|line| Escaped(&line).to_string())
            .collect();
        let _ = write!(out, "<Text>{}</Text></Shape>", lines.join("\n"));
        if let Some(sign) = &note.sign {
            let id = self.id();
            let center = Point::new(place.min.x + inside.center.x, place.min.y + inside.center.y);
            let _ = write!(
                out,
                "<Shape ID=\"{id}\" Type=\"Shape\" LineStyle=\"0\" FillStyle=\"0\" TextStyle=\"0\">"
            );
            placed(&mut out, self.page.at(center), [inside.sign; 2]);
            cell(
                &mut out,
                "LineWeight",
                inches(sign.width * inside.sign / cells::SIGN),
            );
            cell(&mut out, "LineColor", self.color(sign.token));
            mark(&mut out, "signe");
            let part = |point: &Point| Point::new(point.x / cells::SIGN, 1.0 - point.y / cells::SIGN);
            // Un arc d'un signe si petit se contente d'un point sur deux : le fichier a deux fois moins de lignes.
            let steps = sign.strokes.iter().flat_map(|stroke| {
                let last = stroke.len() - 1;
                let kept = stroke.iter().enumerate();
                let kept = kept.filter(move |(rank, _)| last < 6 || rank % 2 == 0 || *rank == last);
                kept.map(|(rank, point)| match rank {
                    0 => icon::Step::Move(part(point)),
                    _ => icon::Step::Line(part(point)),
                })
            });
            geometry(&mut out, &steps.collect::<Vec<_>>(), false);
            out.push_str("</Shape>");
        }
        self.titles.push_str(&out);
    }

    fn title(&mut self, title: &Title) {
        let id = self.id();
        let mut out =
            format!("<Shape ID=\"{id}\" Type=\"Shape\" LineStyle=\"0\" FillStyle=\"0\" TextStyle=\"0\">");
        let size = [title.place.width(), title.place.height()];
        placed(&mut out, self.page.at(title.place.center()), size);
        cell(&mut out, "LinePattern", 0);
        cell(&mut out, "FillPattern", 0);
        cell(&mut out, "TextBkgnd", Color(title.ground));
        // Le texte part de la gauche et peut dépasser : notre police n'est pas celle de Visio.
        cell(&mut out, "TxtPinX", 0);
        formula(&mut out, "TxtPinY", inches(size[1] / 2.0), "Height*0.5");
        cell(&mut out, "TxtWidth", inches(size[0] * LOOSE));
        cell(&mut out, "TxtHeight", inches(size[1]));
        cell(&mut out, "TxtLocPinX", 0);
        cell(&mut out, "TxtLocPinY", inches(size[1] / 2.0));
        fonts(&mut out, &[Font(title.size, Color(title.color), true)], 0);
        mark(&mut out, "titre");
        frame(&mut out);
        let _ = write!(out, "<Text>{}</Text></Shape>", Escaped(title.text));
        self.titles.push_str(&out);
    }

    /// Une icône n'est écrite qu'une fois, dans son maître.
    fn has_room(&self, _: &mut dyn Iterator<Item = &'static DeviceKind>) -> bool {
        true
    }

    /// Un trait fin en tirets, sous les câbles, avec une flèche ouverte. Il suit ses deux équipements, et garde sa courbe.
    fn relation(&mut self, arc: &Arc) {
        let [from, bend, to] = arc.curve;
        let mut out = self.connector(arc.ends, [from, to]);
        cell(&mut out, "ObjType", 2);
        cell(&mut out, "ConFixedCode", 2);
        cell(&mut out, "ShapeRouteStyle", 2);
        cell(&mut out, "ConLineRouteExt", 2);
        cell(&mut out, "LineWeight", inches(cells::LINE));
        cell(&mut out, "LineColor", self.color(Token::Second));
        cell(&mut out, "LinePattern", RELATION_DASH);
        for (end, has_arrow) in [("Begin", arc.arrows[0]), ("End", arc.arrows[1])] {
            if has_arrow {
                cell(&mut out, &format!("{end}Arrow"), OPEN_ARROW);
                cell(&mut out, &format!("{end}ArrowSize"), 2);
            }
        }
        properties(&mut out, arc.data);
        let toward = |end: Point| Point::new((end.x + 2.0 * bend.x) / 3.0, (end.y + 2.0 * bend.y) / 3.0);
        bent(&mut out, from, &[[toward(from), toward(to), to]]);
        out.push_str("</Shape>");
        self.relations.push_str(&out);
    }

    fn wire(&mut self, wire: &Wire) {
        let route = wire.route;
        let (Some(from), Some(to)) = (route.first().copied(), route.last().copied()) else {
            return;
        };
        let mut out = self.connector(wire.ends, [from, to]);
        let shape = wire.cable.shape;
        // Un connecteur que Visio ne retrace jamais de lui-même : le tracé est celui du plan.
        cell(&mut out, "ObjType", 2);
        cell(&mut out, "ConFixedCode", 2);
        cell(
            &mut out,
            "ShapeRouteStyle",
            if shape == CableShape::Angled { 1 } else { 2 },
        );
        cell(
            &mut out,
            "ConLineRouteExt",
            if shape == CableShape::Curved { 2 } else { 1 },
        );
        let stroke = &wire.cable.stroke;
        cell(&mut out, "LineWeight", inches(stroke.width));
        cell(&mut out, "LineColor", self.color(stroke.token));
        cell(&mut out, "LinePattern", pattern(stroke.dash));
        if stroke.dash.is_some() && wire.strand.is_none() {
            self.dashed.push(wire.link);
        }
        if shape == CableShape::Angled {
            cell(&mut out, "Rounding", inches(ROUNDING));
        }
        match wire.data.iter().find(|(name, _)| *name == "decor") {
            Some((_, word)) => mark(&mut out, word),
            None => properties(&mut out, wire.data),
        }
        if shape == CableShape::Curved && route.len() > 2 {
            bent(&mut out, from, &curves(route));
        } else {
            broken(&mut out, route);
        }
        out.push_str("</Shape>");
        self.wires.push_str(&out);
    }

    /// Une forme posée sur la page : Visio ne sait donner qu'un texte à un câble.
    fn tag(&mut self, tag: &Tag) {
        self.loose += 1;
        let id = self.id();
        let mut out =
            format!("<Shape ID=\"{id}\" Type=\"Shape\" LineStyle=\"0\" FillStyle=\"0\" TextStyle=\"0\">");
        let size = [tag.place.width(), tag.place.height()];
        placed(&mut out, self.page.at(tag.place.center()), size);
        match tag.frame {
            Some(frame) => {
                cell(&mut out, "LineWeight", inches(1.0));
                cell(&mut out, "LineColor", self.color(frame.token));
                cell(&mut out, "FillForegnd", Color(cells::back(self.theme, frame)));
                cell(&mut out, "Rounding", inches(3.0));
            }
            None => {
                cell(&mut out, "LinePattern", 0);
                cell(&mut out, "FillForegnd", Color(tag.ground));
            }
        }
        // Le texte peut dépasser de son cadre, mais pas aller à la ligne.
        formula(&mut out, "TxtPinX", inches(size[0] / 2.0), "Width*0.5");
        formula(&mut out, "TxtPinY", inches(size[1] / 2.0), "Height*0.5");
        cell(&mut out, "TxtWidth", inches(size[0] * LOOSE));
        cell(&mut out, "TxtHeight", inches(size[1]));
        cell(&mut out, "TxtLocPinX", inches(size[0] * LOOSE / 2.0));
        cell(&mut out, "TxtLocPinY", inches(size[1] / 2.0));
        fonts(&mut out, &[Font(tag.size, self.color(tag.token), tag.is_bold)], 1);
        mark(&mut out, "etiquette");
        frame(&mut out);
        let _ = write!(out, "<Text>{}</Text></Shape>", Lines(&tag.lines));
        self.tags.push_str(&out);
    }

    fn ring(&mut self, _: usize, ring: &Ellipse, token: Token) {
        let id = self.id();
        let mut out =
            format!("<Shape ID=\"{id}\" Type=\"Shape\" LineStyle=\"0\" FillStyle=\"0\" TextStyle=\"0\">");
        let (x, y) = ring.radii;
        placed(&mut out, self.page.at(ring.center), [2.0 * x, 2.0 * y]);
        cell(&mut out, "Angle", Exact(-ring.angle.to_radians()));
        cell(&mut out, "LineWeight", inches(1.6));
        cell(&mut out, "LineColor", self.color(token));
        cell(&mut out, "FillPattern", 0);
        mark(&mut out, "cercle");
        out.push_str("<Section N=\"Geometry\" IX=\"0\"><Cell N=\"NoFill\" V=\"1\"/>");
        let values = [
            ("X", x),
            ("Y", y),
            ("A", 2.0 * x),
            ("B", y),
            ("C", x),
            ("D", 2.0 * y),
        ];
        row(
            &mut out,
            1,
            "Ellipse",
            &values.map(|(name, value)| (name, inches(value))),
        );
        out.push_str("</Section></Shape>");
        self.rings.push_str(&out);
    }

    fn node(&mut self, node: &Node) {
        let square = node.square;
        let side = square.width();
        let rank = self.master(node.kind, side);
        let mut out = format!(
            "<Shape ID=\"{}\" Type=\"Group\" Master=\"{}\">",
            node.rank + 2,
            rank + 1
        );
        let [x, y] = self.page.at(square.center());
        cell(&mut out, "PinX", x);
        cell(&mut out, "PinY", y);

        // La place du nom, depuis le coin en bas à gauche de l'icône. Il part du bord qui la regarde.
        let place = node.place.unwrap_or_else(|| {
            let top = Point::new(square.center().x - side, square.max.y);
            (
                Side::Below,
                Rect::from_points(top, Point::new(top.x + 2.0 * side, top.y + 40.0)),
            )
        });
        let (width, height) = (place.1.width() * LOOSE, place.1.height());
        let middle = place.1.center();
        // Le point fixe du texte, puis sa part de la largeur et de la hauteur, l'alignement et la hauteur du texte.
        let (pin, shares, align, vertical) = match place.0 {
            Side::Right => (Point::new(place.1.min.x, middle.y), [0.0, 0.5], 0, 1),
            Side::Left => (Point::new(place.1.max.x, middle.y), [1.0, 0.5], 2, 1),
            Side::Above => (Point::new(middle.x, place.1.max.y), [0.5, 0.0], 1, 2),
            Side::Below | Side::Center => (Point::new(middle.x, place.1.min.y), [0.5, 1.0], 1, 0),
        };
        cell(&mut out, "TxtPinX", inches(pin.x - square.min.x));
        cell(&mut out, "TxtPinY", inches(square.max.y - pin.y));
        cell(&mut out, "TxtWidth", inches(width));
        cell(&mut out, "TxtHeight", inches(height));
        cell(&mut out, "TxtLocPinX", inches(width * shares[0]));
        cell(&mut out, "TxtLocPinY", inches(height * shares[1]));
        cell(&mut out, "VerticalAlign", vertical);
        cell(&mut out, "TextBkgnd", Color(node.ground));
        let [size, small] = node.sizes;
        let all = [
            Font(size, self.color(Token::Text), true),
            Font(small, self.color(Token::Second), false),
        ];
        fonts(&mut out, &all, align);
        properties(&mut out, node.data);
        let touches = self
            .touches
            .get_mut(node.rank)
            .map(std::mem::take)
            .unwrap_or_default();
        if !touches.is_empty() {
            out.push_str("<Section N=\"Connection\">");
            for (rank, touch) in touches.iter().enumerate() {
                let _ = write!(out, "<Row T=\"Connection\" IX=\"{rank}\">");
                formula(
                    &mut out,
                    "X",
                    inches(touch.x),
                    &format!("Width*{}", Exact(touch.x / side)),
                );
                formula(
                    &mut out,
                    "Y",
                    inches(touch.y),
                    &format!("Height*{}", Exact(touch.y / side)),
                );
                out.push_str("</Row>");
            }
            out.push_str("</Section>");
        }
        let _ = write!(out, "<Text><cp IX=\"0\"/>{}", Escaped(node.name));
        if let Some(address) = node.address {
            let _ = write!(out, "\n<cp IX=\"1\"/>{}", Escaped(address));
        }
        out.push_str("</Text><Shapes>");
        for piece in 0..self.masters.get(rank).map_or(0, |master| master.pieces) {
            let id = self.id();
            let _ = write!(
                out,
                "<Shape ID=\"{id}\" Type=\"Shape\" MasterShape=\"{}\"/>",
                piece + 6
            );
        }
        out.push_str("</Shapes></Shape>");
        self.nodes.push_str(&out);
    }

    fn entry(&mut self, entry: &Entry) {
        let id = self.id();
        let mut out =
            format!("<Shape ID=\"{id}\" Type=\"Shape\" LineStyle=\"0\" FillStyle=\"0\" TextStyle=\"0\">");
        let center = Point::new(
            entry.corner.x + LEGEND_WIDTH / 2.0,
            entry.corner.y + LEGEND_LINE / 2.0,
        );
        placed(&mut out, self.page.at(center), [LEGEND_WIDTH, LEGEND_LINE]);
        cell(&mut out, "LinePattern", 0);
        cell(&mut out, "FillPattern", 0);
        fonts(&mut out, &[Font(TEXT_SIZE, self.color(entry.token), false)], 0);
        properties(&mut out, entry.data);
        let _ = write!(out, "<Text>{}</Text></Shape>", Escaped(entry.text));
        self.tags.push_str(&out);
    }

    /// Le trait part d'un point de l'équipement et le suit ; le cadre reste où il est, et y mène d'un clic.
    fn exit(&mut self, way: &Way) {
        let (Some(from), Some(to)) = (way.route.first().copied(), way.route.last().copied()) else {
            return;
        };
        let (rank, square) = way.device;
        let id = self.id();
        let mut out =
            format!("<Shape ID=\"{id}\" Type=\"Shape\" LineStyle=\"0\" FillStyle=\"0\" TextStyle=\"0\">");
        let (wide, high) = (to.x - from.x, from.y - to.y);
        let [x, y] = self.page.at(Point::new(
            f64::midpoint(from.x, to.x),
            f64::midpoint(from.y, to.y),
        ));
        formula(&mut out, "PinX", x, "GUARD((BeginX+EndX)/2)");
        formula(&mut out, "PinY", y, "GUARD((BeginY+EndY)/2)");
        formula(&mut out, "Width", inches(wide), "GUARD(EndX-BeginX)");
        formula(&mut out, "Height", inches(high), "GUARD(EndY-BeginY)");
        formula(&mut out, "LocPinX", inches(wide / 2.0), "GUARD(Width*0.5)");
        formula(&mut out, "LocPinY", inches(high / 2.0), "GUARD(Height*0.5)");
        cell(&mut out, "Angle", 0);
        let sheet = rank + 2;
        let place = self.touches.get_mut(rank).map_or(0, |touches| {
            touches.push(Point::new(from.x - square.min.x, square.max.y - from.y));
            touches.len()
        });
        let glue = format!("PAR(PNT(Sheet.{sheet}!Connections.X{place},Sheet.{sheet}!Connections.Y{place}))");
        let [x, y] = self.page.at(from);
        formula(&mut out, "BeginX", x, &glue);
        formula(&mut out, "BeginY", y, &glue);
        let [x, y] = self.page.at(to);
        cell(&mut out, "EndX", x);
        cell(&mut out, "EndY", y);
        let _ = write!(
            self.connects,
            "<Connect FromSheet=\"{id}\" FromCell=\"BeginX\" FromPart=\"9\" ToSheet=\"{sheet}\" \
             ToCell=\"Connections.X{place}\" ToPart=\"{}\"/>",
            99 + place
        );
        cell(&mut out, "ObjType", 2);
        cell(&mut out, "ConFixedCode", 2);
        cell(&mut out, "ShapeRouteStyle", 1);
        cell(&mut out, "ConLineRouteExt", 1);
        cell(&mut out, "LineWeight", inches(way.stroke.width));
        cell(&mut out, "LineColor", self.color(way.stroke.token));
        cell(&mut out, "LinePattern", pattern(way.stroke.dash));
        cell(&mut out, "Rounding", inches(ROUNDING));
        mark(&mut out, "brin");
        out.push_str("<Section N=\"Geometry\" IX=\"0\"><Cell N=\"NoFill\" V=\"1\"/>");
        let last = way.route.len();
        for (rank, point) in way.route.iter().enumerate() {
            let (x, y) = (inches(point.x - from.x), inches(from.y - point.y));
            if rank + 1 == last {
                let _ = write!(out, "<Row T=\"LineTo\" IX=\"{last}\">");
                formula(&mut out, "X", x, "Width*1");
                formula(&mut out, "Y", y, "Height*1");
                out.push_str("</Row>");
            } else {
                let kind = if rank == 0 { "MoveTo" } else { "LineTo" };
                row(&mut out, rank + 1, kind, &[("X", x), ("Y", y)]);
            }
        }
        out.push_str("</Section></Shape>");
        self.wires.push_str(&out);

        let id = self.id();
        let mut out =
            format!("<Shape ID=\"{id}\" Type=\"Shape\" LineStyle=\"0\" FillStyle=\"0\" TextStyle=\"0\">");
        let size = [way.frame.width(), way.frame.height()];
        placed(&mut out, self.page.at(way.frame.center()), size);
        cell(&mut out, "LineWeight", inches(1.0));
        cell(&mut out, "LineColor", self.color(Token::Second));
        cell(&mut out, "FillForegnd", self.color(Token::Plan));
        cell(&mut out, "Rounding", inches(2.0));
        formula(&mut out, "TxtPinX", inches(size[0] / 2.0), "Width*0.5");
        formula(&mut out, "TxtPinY", inches(size[1] / 2.0), "Height*0.5");
        cell(&mut out, "TxtWidth", inches(size[0] * LOOSE));
        cell(&mut out, "TxtHeight", inches(size[1]));
        cell(&mut out, "TxtLocPinX", inches(size[0] * LOOSE / 2.0));
        cell(&mut out, "TxtLocPinY", inches(size[1] / 2.0));
        let [first, second] = way.sizes;
        let all = [
            Font(first, self.color(Token::Text), false),
            Font(first, self.color(Token::Text), true),
            Font(second, self.color(Token::Second), false),
        ];
        fonts(&mut out, &all, 1);
        mark(&mut out, "renvoi");
        if let Some(name) = way.target.and_then(|page| self.names.get(page)) {
            let _ = write!(
                out,
                "<Section N=\"Hyperlink\"><Row N=\"kyfTopo\"><Cell N=\"Description\" V=\"\"/><Cell N=\"Address\" V=\"\"/>\
                 <Cell N=\"SubAddress\" V=\"{}\"/><Cell N=\"NewWindow\" V=\"0\"/><Cell N=\"Default\" V=\"1\"/></Row></Section>",
                Escaped(name)
            );
        }
        frame(&mut out);
        let _ = write!(
            out,
            "<Text><cp IX=\"0\"/>vers <cp IX=\"1\"/>{}\n<cp IX=\"2\"/>{}</Text></Shape>",
            Escaped(way.name),
            Escaped(way.page)
        );
        self.tags.push_str(&out);
    }
}

/// Des lignes, l'une sous l'autre.
struct Lines<'a>(&'a [String]);

impl Display for Lines<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (rank, line) in self.0.iter().enumerate() {
            let start = if rank > 0 { "\n" } else { "" };
            write!(f, "{start}{}", Escaped(line))?;
        }
        Ok(())
    }
}
