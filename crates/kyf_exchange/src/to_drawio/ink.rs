//! Le plan, dessiné en cellules de draw.io.

use super::cells::{
    self, Arc, Data, Entry, Ink, LEGEND_LINE, LEGEND_WIDTH, Node, Note, Owner, SIGN, Tag, Title, Way, Wire,
    Zone, note_lines,
};
use super::pages::{Book, Look, Past, Sheet};
use super::xml::{At, Color, Escaped, Number, Style, attribute};
use super::{Loss, Options, Report, cells::draw};
use crate::drawio::{MAX_BYTES, MAX_ELEMENTS};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use kyf_catalog::DeviceKind;
use kyf_layout::{Drawing, Layout, Texts};
use kyf_model::{CableShape, Document, one_line};
use kyf_scene::label::{Side, TEXT_SIZE};
use kyf_scene::path::Ellipse;
use kyf_scene::sign::Drawn;
use kyf_scene::theme::{Theme, WASH};
use kyf_scene::{Point, Token};
use std::collections::HashMap;
use std::fmt::Write as _;

/// Le calque des relations.
pub const RELATIONS_LAYER: &str = "relations";
/// Celui des zones, sous lui : sans relation, elles n'en ont pas besoin.
pub const ZONES_LAYER: &str = "zones";
/// Octets de toutes les images, au plus. Chaque équipement porte la sienne : draw.io n'a pas de dessin partagé.
const MAX_IMAGES: usize = 16 * 1024 * 1024;

/// Écrit tout le fichier. `None` si la lecture le refuserait : trop d'octets, ou trop d'éléments.
pub fn write(
    document: &Document,
    layout: &Layout,
    drawing: &Drawing,
    options: &Options,
) -> Option<(String, Report)> {
    let ink = Cells::new(options.theme);
    let (ink, past) = draw(document, layout, drawing, options, ink, (Past::default(), None))?;
    let title = one_line(document.title());
    let name = if title.is_empty() { "Page-1" } else { &title };
    let text = bounded(file(&ink.diagram(1, name)))?;
    Some((text, past.finish()))
}

/// Écrit toutes ces pages. Comme [`write`], `None` si le fichier est trop gros.
pub fn write_pages(sheets: &[Sheet], look: Look) -> Option<(String, Report)> {
    let (options, book) = (look.options(), Book::new(sheets));
    let (mut past, mut body, mut images) = (Past::default(), String::new(), HashMap::new());
    let weight = |sheet: &Sheet| {
        weight(
            sheet
                .document
                .devices()
                .iter()
                .map(|device| kyf_catalog::find_or_generic(&device.kind)),
        )
    };
    let all: usize = sheets.iter().map(weight).sum();
    for (rank, sheet) in sheets.iter().enumerate() {
        let drawing = sheet
            .layout
            .clone()
            .write(sheet.document, &Texts::of(sheet.document));
        let ink = Cells {
            images,
            before: body.len(),
            others: all - weight(sheet),
            ..Cells::new(look.theme)
        };
        let (ink, told) = draw(
            sheet.document,
            sheet.layout,
            &drawing,
            &options,
            ink,
            (past, Some(&book)),
        )?;
        let name = book.name(rank);
        let name = if name.is_empty() {
            format!("Page-{}", rank + 1)
        } else {
            name
        };
        body.push_str(&ink.diagram(rank + 1, &name));
        (past, images) = (told, ink.images);
    }
    past.report.add(
        Loss::TitleOff,
        usize::from(
            sheets
                .iter()
                .any(|sheet| !one_line(sheet.document.title()).is_empty()),
        ),
    );
    Some((bounded(file(&body))?, past.finish()))
}

/// Le fichier, une fois ses pages écrites.
fn file(pages: &str) -> String {
    format!("<mxfile host=\"kyfTopo\">\n{pages}</mxfile>\n")
}

/// Ce que pèsent les images de ces types.
fn weight(kinds: impl Iterator<Item = &'static DeviceKind>) -> usize {
    kinds.map(|kind| kind.svg.len() * 4 / 3).sum()
}

/// Ce texte, si notre lecture l'accepte.
fn bounded(text: String) -> Option<String> {
    let bytes = text.as_bytes();
    let elements = bytes.windows(2).filter(|pair| pair[0] == b'<' && pair[1] != b'/');
    (text.len() <= MAX_BYTES && elements.count() <= MAX_ELEMENTS).then_some(text)
}

struct Cells {
    theme: Theme,
    /// Les cadres des zones, au fond.
    zones: String,
    /// Les relations, sur leur calque.
    under: String,
    body: String,
    /// L'image de chaque type déjà employé.
    images: HashMap<&'static str, String>,
    /// Octets des pages d'avant.
    before: usize,
    /// Octets des images des autres pages.
    others: usize,
}

fn cable_id(link: usize) -> String {
    format!("c{}", link + 1)
}

/// Le cadre d'un renvoi.
fn exit_id(rank: usize) -> String {
    format!("r{rank}")
}

/// Un arc de relation.
fn relation_id(rank: usize) -> String {
    format!("s{}", rank + 1)
}

/// Son trait.
fn exit_line(rank: usize) -> String {
    format!("r{rank}-trait")
}

fn attributes(data: &Data) -> String {
    data.iter().fold(String::new(), |mut text, (name, value)| {
        attribute(&mut text, name, Some(value));
        text
    })
}

impl Cells {
    fn new(theme: Theme) -> Self {
        Self {
            theme,
            zones: String::new(),
            under: String::new(),
            body: String::new(),
            images: HashMap::new(),
            before: 0,
            others: 0,
        }
    }

    fn color(&self, token: Token) -> Color {
        Color(self.theme.color(token))
    }

    /// L'image d'un signe.
    fn sign(&self, sign: &Drawn) -> String {
        let mut data = String::new();
        for stroke in &sign.strokes {
            for (rank, point) in stroke.iter().enumerate() {
                let step = if rank == 0 { 'M' } else { 'L' };
                let _ = write!(data, "{step}{} {}", Number(point.x), Number(point.y));
            }
        }
        format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {SIGN} {SIGN}\"><path d=\"{data}\" fill=\"none\" \
             stroke=\"{}\" stroke-width=\"{}\" stroke-linejoin=\"round\"/></svg>",
            self.color(sign.token),
            Number(sign.width)
        )
    }

    /// La page, à ce rang à partir de 1.
    fn diagram(&self, rank: usize, name: &str) -> String {
        // Leur calque vient avant celui des câbles : elles passent dessous, et se cachent d'un clic.
        // Une zone pleine cacherait leurs clics : elle passe encore dessous, sur son propre calque.
        let mut under = String::new();
        let mut zones = self.zones.as_str();
        if !self.under.is_empty() {
            if !zones.is_empty() {
                // Un nom n'a pas de guillemet nu : ceci n'est jamais que le calque.
                let own = zones.replace(" parent=\"1\">", &format!(" parent=\"{ZONES_LAYER}\">"));
                let _ = write!(
                    under,
                    "        <mxCell id=\"{ZONES_LAYER}\" value=\"Zones\" parent=\"0\"/>\n{own}"
                );
                zones = "";
            }
            let _ = write!(
                under,
                "        <mxCell id=\"{RELATIONS_LAYER}\" value=\"Relations\" parent=\"0\"/>\n{}",
                self.under
            );
        }
        format!(
            "  <diagram id=\"page-{rank}\" name=\"{}\">\n    \
             <mxGraphModel dx=\"1200\" dy=\"800\" grid=\"1\" gridSize=\"10\" guides=\"1\" tooltips=\"1\" connect=\"1\" \
             arrows=\"1\" fold=\"1\" page=\"0\" pageScale=\"1\" pageWidth=\"1169\" pageHeight=\"827\" \
             background=\"{}\" math=\"0\" shadow=\"0\">\n      <root>\n        <mxCell id=\"0\"/>\n{under}        \
             <mxCell id=\"1\" parent=\"0\"/>\n{zones}{}      </root>\n    </mxGraphModel>\n  </diagram>\n",
            Escaped(name),
            self.color(Token::Plan),
            self.body
        )
    }
}

impl Ink for Cells {
    fn len(&self) -> usize {
        self.before + self.zones.len() + self.under.len() + self.body.len()
    }

    /// Toutes les pages ont leurs icônes, ou aucune.
    fn has_room(&self, kinds: &mut dyn Iterator<Item = &'static DeviceKind>) -> bool {
        self.others + weight(kinds) <= MAX_IMAGES
    }

    /// Un seul point de passage : draw.io en fait exactement la même courbe. Ses bouts tiennent à leur équipement, même à côté de lui.
    fn relation(&mut self, arc: &Arc) {
        let mut style = Style::new("html=1;rounded=0;curved=1;endFill=0;startFill=0;endSize=7;startSize=7;")
            .with("strokeColor", self.color(Token::Second))
            .with("strokeWidth", Number(cells::LINE))
            .with("dashed", 1)
            .with(
                "dashPattern",
                format!("{} {}", Number(cells::DASH.0), Number(cells::DASH.1)),
            )
            .with("fixDash", 1);
        let [from, bend, to] = arc.curve;
        for (end, has_arrow) in [("startArrow", arc.arrows[0]), ("endArrow", arc.arrows[1])] {
            style = style.with(end, if has_arrow { "open" } else { "none" });
        }
        for (side, (_, square), point) in [("exit", arc.ends[0], from), ("entry", arc.ends[1], to)] {
            let parts = [
                ("X", point.x - square.min.x, square.width()),
                ("Y", point.y - square.min.y, square.height()),
            ];
            for (axis, at, size) in parts {
                let inside = at.clamp(0.0, size);
                style = style
                    .with(&format!("{side}{axis}"), Fraction(inside / size))
                    .with(&format!("{side}D{}", axis.to_lowercase()), Fraction(at - inside));
            }
            style = style.with(&format!("{side}Perimeter"), 0);
        }
        let [source, target] = arc.ends.map(|(rank, _)| rank + 1);
        let _ = writeln!(
            self.under,
            "        <object id=\"{}\" label=\"\"{}><mxCell style=\"{style}\" edge=\"1\" parent=\"{RELATIONS_LAYER}\" \
             source=\"d{source}\" target=\"d{target}\"><mxGeometry relative=\"1\" as=\"geometry\"><Array as=\"points\">\
             <mxPoint {}/></Array></mxGeometry></mxCell></object>",
            relation_id(arc.rank),
            attributes(arc.data),
            At(bend)
        );
    }

    fn zone(&mut self, zone: &Zone) {
        let style = Style::new("rounded=1;absoluteArcSize=1;html=1;")
            // draw.io prend le double du rayon.
            .with("arcSize", Number(2.0 * zone.corner))
            .with("strokeColor", self.color(zone.token));
        let style = if zone.is_filled {
            style
                .with("fillColor", self.color(zone.token))
                .with("fillOpacity", Number(100.0 * WASH))
        } else {
            style.with("fillColor", "none")
        };
        let place = zone.place;
        let _ = writeln!(
            self.zones,
            "        <object id=\"z{}\" label=\"\" decor=\"zone\" nom=\"{}\"><mxCell style=\"{style}\" vertex=\"1\" parent=\"1\">\
             <mxGeometry {} width=\"{}\" height=\"{}\" as=\"geometry\"/></mxCell></object>",
            zone.rank,
            Escaped(zone.name),
            At(place.min),
            Number(place.width()),
            Number(place.height())
        );
    }

    /// Un texte à part : dans le cadre, il serait sous les câbles.
    fn title(&mut self, title: &Title) {
        let style = Style::new(
            "text;html=1;align=left;verticalAlign=middle;whiteSpace=nowrap;spacing=0;strokeColor=none;fillColor=none;\
             fontStyle=1;",
        )
        .with("fontSize", Number(title.size))
        .with("fontColor", Color(title.color))
        .with("labelBackgroundColor", Color(title.ground));
        let place = title.place;
        let _ = writeln!(
            self.body,
            "        <object id=\"z{}-titre\" label=\"{}\" decor=\"titre\"><mxCell style=\"{style}\" vertex=\"1\" \
             parent=\"1\"><mxGeometry {} width=\"{}\" height=\"{}\" as=\"geometry\"/></mxCell></object>",
            title.rank,
            Escaped(&Escaped(title.text).to_string()),
            At(place.min),
            Number(place.width()),
            Number(place.height())
        );
    }

    fn note(&mut self, note: &Note) {
        let inside = note.inside;
        // Une autre police ne coupe pas une route en deux.
        let mut style = Style::new(if note.is_mono {
            "html=1;whiteSpace=nowrap;align=left;verticalAlign=top;spacing=0;"
        } else {
            "html=1;whiteSpace=wrap;align=left;verticalAlign=top;spacing=0;"
        });
        style = match (note.line, note.ground) {
            (Some(line), Some(ground)) => style
                .with("rounded", 1)
                .with("absoluteArcSize", 1)
                .with("arcSize", Number(2.0 * note.corner))
                .with("strokeColor", self.color(line))
                .with("fillColor", self.color(ground)),
            _ => style.with("strokeColor", "none").with("fillColor", "none"),
        };
        if note.is_mono {
            style = style.with("fontFamily", "monospace");
        }
        let place = note.place;
        let right = place.width() - inside.corner.x - inside.width;
        let style = style
            .with("spacingLeft", Number(inside.corner.x))
            .with("spacingTop", Number(inside.corner.y))
            .with("spacingRight", Number(right))
            .with("fontSize", Number(inside.size))
            .with("fontColor", self.color(Token::Text));
        let lines: Vec<String> = note_lines(note.text)
            .map(|line| Escaped(&line).to_string().replace('\u{a0}', "&nbsp;"))
            .collect();
        let rank = note.rank;
        let _ = writeln!(
            self.body,
            "        <object id=\"n{rank}\" label=\"{}\" decor=\"note\"><mxCell style=\"{style}\" vertex=\"1\" parent=\"1\">\
             <mxGeometry {} width=\"{}\" height=\"{}\" as=\"geometry\"/></mxCell></object>",
            Escaped(&lines.join("<br>")),
            At(place.min),
            Number(place.width()),
            Number(place.height())
        );
        if let Some(sign) = &note.sign {
            let style = Style::new("shape=image;aspect=fixed;imageAspect=0;pointerEvents=0;")
                .with("image", image(&self.sign(sign)));
            let corner = Point::new(
                inside.center.x - inside.sign / 2.0,
                inside.center.y - inside.sign / 2.0,
            );
            let (corner, side) = (At(corner), Number(inside.sign));
            let _ = writeln!(
                self.body,
                "        <object id=\"n{rank}-signe\" label=\"\" decor=\"signe\"><mxCell style=\"{style}\" vertex=\"1\" \
                 connectable=\"0\" parent=\"n{rank}\"><mxGeometry {corner} width=\"{side}\" height=\"{side}\" \
                 as=\"geometry\"/></mxCell></object>"
            );
        }
    }

    fn wire(&mut self, wire: &Wire) {
        let stroke = &wire.cable.stroke;
        let shape = match wire.cable.shape {
            CableShape::Straight => "endArrow=none;startArrow=none;html=1;rounded=0;",
            // La forme est dite, et `noEdgeStyle` empêche draw.io de refaire la route.
            CableShape::Angled => {
                "endArrow=none;startArrow=none;html=1;rounded=1;edgeStyle=orthogonalEdgeStyle;noEdgeStyle=1;"
            }
            CableShape::Curved => "endArrow=none;startArrow=none;html=1;rounded=0;curved=1;",
        };
        let mut style = Style::new(shape)
            .with("strokeColor", self.color(stroke.token))
            .with("strokeWidth", Number(stroke.width));
        if let Some(dash) = stroke.dash {
            style = style
                .with("dashed", 1)
                .with("dashPattern", dash_pattern(dash))
                .with("fixDash", 1);
        }
        let route = wire.route;
        for (side, (_, square), point) in [
            ("exit", wire.ends[0], route.first()),
            ("entry", wire.ends[1], route.last()),
        ] {
            let Some(point) = point else { continue };
            style = style
                .with(
                    &format!("{side}X"),
                    Fraction((point.x - square.min.x) / square.width()),
                )
                .with(
                    &format!("{side}Y"),
                    Fraction((point.y - square.min.y) / square.height()),
                )
                .with(&format!("{side}Dx"), 0)
                .with(&format!("{side}Dy"), 0)
                .with(&format!("{side}Perimeter"), 0);
        }
        let mut id = cable_id(wire.link);
        if let Some(strand) = wire.strand {
            let _ = write!(id, "-brin-{strand}");
        }
        let [source, target] = wire.ends.map(|(rank, _)| rank + 1);
        let _ = write!(
            self.body,
            "        <object id=\"{id}\" label=\"\"{}><mxCell style=\"{style}\" edge=\"1\" parent=\"1\" \
             source=\"d{source}\" target=\"d{target}\"><mxGeometry relative=\"1\" as=\"geometry\">",
            attributes(wire.data)
        );
        if let Some(inner) = route
            .get(1..route.len().saturating_sub(1))
            .filter(|inner| !inner.is_empty())
        {
            self.body.push_str("<Array as=\"points\">");
            for point in inner {
                let _ = write!(self.body, "<mxPoint {}/>", At(*point));
            }
            self.body.push_str("</Array>");
        }
        self.body.push_str("</mxGeometry></mxCell></object>\n");
    }

    /// L'étiquette est posée sur son câble : elle le suivra dans draw.io.
    fn tag(&mut self, tag: &Tag) {
        let center = tag.place.center();
        let (place, point) = nearest(tag.route, center);
        let mut style =
            Style::new("edgeLabel;html=1;align=center;verticalAlign=middle;resizable=0;points=[];")
                .with("fontSize", Number(tag.size))
                .with("fontColor", self.color(tag.token));
        if tag.is_bold {
            style = style.with("fontStyle", 1);
        }
        style = match tag.frame {
            Some(frame) => style
                .with("labelBackgroundColor", Color(cells::back(self.theme, frame)))
                .with("labelBorderColor", self.color(frame.token)),
            None => style.with("labelBackgroundColor", Color(tag.ground)),
        };
        let lines = tag.lines.iter().map(|line| Escaped(line).to_string());
        let lines = lines.collect::<Vec<String>>().join("<br>");
        let offset = Point::new(center.x - point.x, center.y - point.y);
        let owner = match tag.owner {
            Owner::Cable(link) => cable_id(link),
            Owner::Exit(rank) => exit_line(rank),
            Owner::Relation(rank) => relation_id(rank),
        };
        let body = match tag.owner {
            Owner::Relation(_) => &mut self.under,
            Owner::Cable(_) | Owner::Exit(_) => &mut self.body,
        };
        let (cable, number) = (owner, body.len());
        let _ = writeln!(
            body,
            "        <object id=\"{cable}-t{number}\" label=\"{}\" decor=\"etiquette\"><mxCell style=\"{style}\" \
             vertex=\"1\" connectable=\"0\" parent=\"{cable}\"><mxGeometry x=\"{}\" relative=\"1\" as=\"geometry\">\
             <mxPoint {} as=\"offset\"/></mxGeometry></mxCell></object>",
            Escaped(&lines),
            Fraction(place),
            At(offset)
        );
    }

    fn ring(&mut self, link: usize, ring: &Ellipse, token: Token) {
        let (x, y) = ring.radii;
        let corner = Point::new(ring.center.x - x, ring.center.y - y);
        let style = Style::new("ellipse;html=1;fillColor=none;pointerEvents=0;strokeWidth=1.6;")
            .with("strokeColor", self.color(token))
            .with("rotation", Number(ring.angle));
        let _ = writeln!(
            self.body,
            "        <object id=\"{}-ellipse\" label=\"\" decor=\"cercle\"><mxCell style=\"{style}\" vertex=\"1\" \
             connectable=\"0\" parent=\"1\"><mxGeometry {} width=\"{}\" height=\"{}\" as=\"geometry\"/></mxCell></object>",
            cable_id(link),
            At(corner),
            Number(2.0 * x),
            Number(2.0 * y)
        );
    }

    fn node(&mut self, node: &Node) {
        let square = node.square;
        let look = if node.has_icon {
            let kind = node.kind;
            let image = self.images.entry(kind.key).or_insert_with(|| image(kind.svg));
            Style::new("shape=image;aspect=fixed;imageAspect=0;").with("image", image)
        } else {
            Style::new("rounded=1;strokeColor=none;").with("fillColor", Color(node.kind.color))
        };
        let [size, small] = node.sizes;
        let mut html = format!("<b>{}</b>", Escaped(node.name));
        if let Some(address) = node.address {
            let _ = write!(
                html,
                "<br><span style=\"font-family:monospace;font-size:{}px;color:{}\">{}</span>",
                Number(small),
                self.color(Token::Second),
                Escaped(address)
            );
        }
        let (words, offset) = match node.place {
            Some((Side::Right, place)) => (
                "labelPosition=right;align=left;verticalLabelPosition=middle;verticalAlign=middle;",
                Point::new(place.min.x - square.max.x, place.center().y - square.center().y),
            ),
            Some((Side::Left, place)) => (
                "labelPosition=left;align=right;verticalLabelPosition=middle;verticalAlign=middle;",
                Point::new(place.max.x - square.min.x, place.center().y - square.center().y),
            ),
            Some((Side::Above, place)) => (
                "labelPosition=center;align=center;verticalLabelPosition=top;verticalAlign=bottom;",
                Point::new(place.center().x - square.center().x, place.max.y - square.min.y),
            ),
            Some((Side::Below | Side::Center, place)) => (
                "labelPosition=center;align=center;verticalLabelPosition=bottom;verticalAlign=top;",
                Point::new(place.center().x - square.center().x, place.min.y - square.max.y),
            ),
            None => (
                "labelPosition=center;align=center;verticalLabelPosition=bottom;verticalAlign=top;",
                Point::default(),
            ),
        };
        let style = format!("{look}html=1;whiteSpace=nowrap;spacing=0;{words}");
        let _ = writeln!(
            self.body,
            "        <object id=\"d{}\" label=\"{}\"{}><mxCell style=\"{style}fontSize={};fontColor={};\
             labelBackgroundColor={};\" vertex=\"1\" parent=\"1\"><mxGeometry {} width=\"{}\" height=\"{}\" \
             as=\"geometry\"><mxPoint {} as=\"offset\"/></mxGeometry></mxCell></object>",
            node.rank + 1,
            Escaped(&html),
            attributes(node.data),
            Number(size),
            self.color(Token::Text),
            Color(node.ground),
            At(square.min),
            Number(square.width()),
            Number(square.height()),
            At(offset)
        );
    }

    fn entry(&mut self, entry: &Entry) {
        let style = Style::new(
            "text;html=1;align=left;verticalAlign=middle;whiteSpace=nowrap;strokeColor=none;fillColor=none;",
        )
        .with("fontSize", TEXT_SIZE)
        .with("fontColor", self.color(entry.token));
        let _ = writeln!(
            self.body,
            "        <object id=\"v{}\" label=\"{}\"{}><mxCell style=\"{style}\" vertex=\"1\" parent=\"1\">\
             <mxGeometry {} width=\"{LEGEND_WIDTH}\" height=\"{LEGEND_LINE}\" as=\"geometry\"/></mxCell></object>",
            entry.rank,
            Escaped(&Escaped(entry.text).to_string()),
            attributes(entry.data),
            At(entry.corner)
        );
    }

    fn exit(&mut self, way: &Way) {
        let (id, line) = (exit_id(way.rank), exit_line(way.rank));
        let style = exit_style(way, self.color(way.stroke.token));
        let _ = write!(
            self.body,
            "        <object id=\"{line}\" label=\"\" decor=\"renvoi\"><mxCell style=\"{style}\" edge=\"1\" parent=\"1\" \
             source=\"d{}\" target=\"{id}\"><mxGeometry relative=\"1\" as=\"geometry\">",
            way.device.0 + 1
        );
        let inner = way
            .route
            .get(1..way.route.len().saturating_sub(1))
            .unwrap_or_default();
        if !inner.is_empty() {
            self.body.push_str("<Array as=\"points\">");
            for point in inner {
                let _ = write!(self.body, "<mxPoint {}/>", At(*point));
            }
            self.body.push_str("</Array>");
        }
        self.body.push_str("</mxGeometry></mxCell></object>\n");

        let [size, small] = way.sizes;
        let html = format!(
            "vers <b>{}</b><br><span style=\"font-size:{}px;color:{}\">{}</span>",
            Escaped(way.name),
            Number(small),
            self.color(Token::Second),
            Escaped(way.page)
        );
        let style = Style::new("rounded=1;absoluteArcSize=1;arcSize=4;html=1;whiteSpace=nowrap;align=center;verticalAlign=middle;spacing=0;")
            .with("fillColor", self.color(Token::Plan))
            .with("strokeColor", self.color(Token::Second))
            .with("fontSize", Number(size))
            .with("fontColor", self.color(Token::Text));
        // draw.io nomme ainsi un lien vers une page du même fichier.
        let link = way.target.map_or_else(String::new, |page| {
            format!(" link=\"data:page/id,page-{}\"", page + 1)
        });
        let _ = writeln!(
            self.body,
            "        <object id=\"{id}\" label=\"{}\" decor=\"renvoi\"{link}><mxCell style=\"{style}\" vertex=\"1\" parent=\"1\">\
             <mxGeometry {} width=\"{}\" height=\"{}\" as=\"geometry\"/></mxCell></object>",
            Escaped(&html),
            At(way.frame.min),
            Number(way.frame.width()),
            Number(way.frame.height())
        );
    }
}

/// Le trait d'un renvoi est collé à son équipement et à son cadre : l'un et l'autre se déplacent sans le perdre. Ni l'un ni l'autre ne se
/// relisent : le câble est dit par les pages où il est entier.
fn exit_style(way: &Way, color: Color) -> Style {
    let mut style = Style::new(
        "endArrow=none;startArrow=none;html=1;rounded=1;edgeStyle=orthogonalEdgeStyle;noEdgeStyle=1;",
    )
    .with("strokeColor", color)
    .with("strokeWidth", Number(way.stroke.width));
    if let Some(dash) = way.stroke.dash {
        style = style
            .with("dashed", 1)
            .with("dashPattern", dash_pattern(dash))
            .with("fixDash", 1);
    }
    for (side, square, point) in [
        ("exit", way.device.1, way.route.first()),
        ("entry", way.frame, way.route.last()),
    ] {
        let Some(point) = point else { continue };
        style = style
            .with(
                &format!("{side}X"),
                Fraction((point.x - square.min.x) / square.width()),
            )
            .with(
                &format!("{side}Y"),
                Fraction((point.y - square.min.y) / square.height()),
            )
            .with(&format!("{side}Perimeter"), 0);
    }
    style
}

/// Une part d'une longueur : le plan peut mesurer cent mille unités, trois décimales n'y suffiraient pas.
struct Fraction(f64);

impl std::fmt::Display for Fraction {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", (self.0 * 1e6).round() / 1e6 + 0.0)
    }
}

/// Des tirets, en unités du plan : `fixDash` dit à draw.io de ne pas les multiplier par l'épaisseur.
pub fn dash_pattern([full, gap, next, last]: kyf_scene::Dash) -> String {
    if (full, gap) == (next, last) {
        format!("{} {}", Number(full), Number(gap))
    } else {
        format!(
            "{} {} {} {}",
            Number(full),
            Number(gap),
            Number(next),
            Number(last)
        )
    }
}

/// L'image d'un type. Sans « ;base64 » : le point-virgule finirait la clé, et draw.io la lit ainsi.
fn image(svg: &str) -> String {
    // Sans taille à elle, une image vectorielle se dessine mal dans certains navigateurs.
    let svg = svg.replacen("<svg ", "<svg width=\"64\" height=\"64\" ", 1);
    format!("data:image/svg+xml,{}", STANDARD.encode(svg))
}

/// L'endroit d'un tracé le plus proche d'un point : de −1 au départ à 1 à l'arrivée, puis le point où draw.io y pose une étiquette. Il
/// arrondit la distance à l'unité.
fn nearest(route: &[Point], to: Point) -> (f64, Point) {
    let far = |a: Point, b: Point| (b.x - a.x).hypot(b.y - a.y);
    let at =
        |a: Point, b: Point, share: f64| Point::new(a.x + (b.x - a.x) * share, a.y + (b.y - a.y) * share);
    let (mut length, mut best, mut along) = (0.0, f64::INFINITY, 0.0);
    for pair in route.windows(2) {
        let &[a, b] = pair else { continue };
        let own = far(a, b);
        let dot = (to.x - a.x) * (b.x - a.x) + (to.y - a.y) * (b.y - a.y);
        let share = if own > 0.0 {
            (dot / (own * own)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let gap = far(at(a, b, share), to);
        if gap < best {
            (best, along) = (gap, length + share * own);
        }
        length += own;
    }
    let first = route.first().copied().unwrap_or_default();
    if length <= 0.0 {
        return (0.0, first);
    }
    let mut left = along.round();
    let mut point = first;
    for pair in route.windows(2) {
        let &[a, b] = pair else { continue };
        let own = far(a, b);
        point = at(a, b, if own > 0.0 { (left / own).min(1.0) } else { 0.0 });
        if left <= own {
            break;
        }
        left -= own;
    }
    (along.round() / length * 2.0 - 1.0, point)
}
