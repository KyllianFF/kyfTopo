//! Les cellules d'un schéma : ses câbles et leurs étiquettes, les ellipses de ses agrégats, ses équipements, et la légende.

use super::said::SaidPorts;
use super::xml::{At, Color, Escaped, Number, Style, attribute};
use super::{Loss, Options, Report};
use crate::drawio::{MAX_BYTES, MAX_ELEMENTS};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use kyf_layout::{
    Cable, CableLabels, Drawing, GroupKind, Layout, Speaker, cable_labels, cut_vlans, device_label, side,
    tint,
};
use kyf_model::{
    CableShape, Device, Document, Interface, Link, Medium, PortKind, PortMode, PortNature, PortVlans, VlanId,
    VlanLabels, VlanList, one_line,
};
use kyf_scene::label::{Label, NAME_SIZE, Side, TEXT_SIZE, text_size};
use kyf_scene::path::Ellipse;
use kyf_scene::theme::Theme;
use kyf_scene::{Point, Rect, Token, View};
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

/// Le plan s'écrit comme on le voit à ce zoom : les ports y sont, et aucun texte n'en touche un autre. Les textes sont donc un peu plus
/// petits qu'à 100 %.
const ZOOM: f64 = 1.5;
/// Points d'une courbe sans point de passage. draw.io les longe sans tout à fait y passer : avec moins, il s'écarterait du tracé ; avec
/// plus, la courbe ne se retoucherait plus.
const CURVE_POINTS: usize = 7;
/// Points de toute autre courbe, au plus : ce qu'un câble de kyfTopo peut relire.
const MAX_CURVE_POINTS: usize = 60;
/// Octets de toutes les images, au plus. Chaque équipement porte la sienne : draw.io n'a pas de dessin partagé.
const MAX_IMAGES: usize = 16 * 1024 * 1024;
/// Hauteur d'une ligne de la légende.
const LEGEND_LINE: f64 = 18.0;
/// Entre le plan et la légende.
const LEGEND_GAP: f64 = 32.0;

/// Le support d'un câble, avec le mot de kyfRev.
pub fn medium_word(medium: Medium) -> &'static str {
    match medium {
        Medium::Copper => "cuivre",
        Medium::SingleModeFiber => "fibre-monomode",
        Medium::MultiModeFiber => "fibre-multimode",
        Medium::Dac => "dac",
        Medium::Aoc => "aoc",
        Medium::FibreChannel => "fibre-channel",
        Medium::Radio => "radio",
        Medium::Cellular => "cellulaire",
        Medium::Virtual => "virtuel",
        Medium::Wan => "operateur",
        Medium::HighAvailability => "haute-disponibilite",
        Medium::Console => "console",
        Medium::Usb => "usb",
        Medium::Custom => "personnalise",
    }
}

/// Une ligne de la légende. `name` : sur une ligne, vide s'il n'en a pas.
pub fn legend_text(number: VlanId, name: &str) -> String {
    if name.is_empty() {
        format!("VLAN {number}")
    } else {
        format!("VLAN {number} : {name}")
    }
}

/// Les VLAN d'un port, comme la lecture les attend : « Trunk 10,20 natif 99 », ou « tagged 10,20 natif 99 » si le plan tait le mode.
fn vlan_text(mode: Option<PortMode>, untagged: Option<VlanId>, tagged: Option<&str>) -> String {
    let mut words = Vec::new();
    match (mode, untagged, tagged) {
        (Some(PortMode::Access), Some(own), _) => return format!("Access {own}"),
        (None, Some(own), None) => return format!("VLAN {own}"),
        (None, ..) => words.push("tagged".to_owned()),
        (Some(_), ..) => words.push("Trunk".to_owned()),
    }
    words.extend(tagged.map(str::to_owned));
    words.extend(untagged.map(|own| format!("natif {own}")));
    words.join(" ")
}

/// Les VLAN d'un port : celui sans étiquette, puis les autres.
type Numbers<'a> = (Option<VlanId>, Option<&'a VlanList>);

fn numbers(vlans: &PortVlans) -> Numbers<'_> {
    let tagged = vlans.tagged.as_ref().filter(|_| vlans.mode != PortMode::Access);
    (vlans.untagged, tagged)
}

/// Ce que l'étiquette d'un câble dit de ses VLAN.
#[derive(Clone, Copy)]
struct SaidVlans<'a> {
    /// `None` : elle tait le mode.
    mode: Option<PortMode>,
    numbers: Numbers<'a>,
}

impl SaidVlans<'_> {
    /// Vrai si elle parle aussi pour ce bout.
    fn is_about(&self, vlans: &PortVlans) -> bool {
        self.mode.is_none_or(|mode| mode == vlans.mode) && self.numbers == numbers(vlans)
    }

    /// Le texte à écrire, et vrai si le plan coupe la liste : elle s'arrête alors au même numéro.
    fn text(&self) -> (String, bool) {
        let (untagged, tagged) = self.numbers;
        let mode = self.mode.map(|mode| match mode {
            PortMode::Access => "Access".to_owned(),
            _ => "Trunk".to_owned(),
        });
        let parts = [
            mode,
            untagged.map(|own| format!("U {own}")),
            tagged.map(|list| format!("T {list}")),
        ];
        let label: Vec<String> = parts.into_iter().flatten().collect();
        let (label, was_cut) = cut_vlans(label.join(" · "));
        let list = label
            .rsplit_once("T ")
            .map(|(_, list)| list.trim_end_matches(['…', ',']));
        let list = list.filter(|list| tagged.is_some() && !list.is_empty());
        (vlan_text(self.mode, untagged, list), was_cut)
    }
}

/// Écrit tout le fichier. Aucune date, aucun auteur, aucun identifiant du schéma : un identifiant peut venir d'un nom.
/// `None` si la lecture le refuserait : trop d'octets, ou trop d'éléments.
pub fn write(
    document: &Document,
    layout: &Layout,
    drawing: &Drawing,
    options: &Options,
) -> Option<(String, Report)> {
    let mut writer = Writer::new(document, options);
    writer.cables(layout, drawing);
    writer.devices(drawing);
    if let Some(bounds) = drawing.scene.on_screen(&writer.view) {
        writer.legend(&bounds);
    } else {
        writer.report.add(Loss::Vlan, document.vlans().len());
    }
    if writer.is_full() {
        return None;
    }
    let (text, report) = writer.finish();
    let bytes = text.as_bytes();
    let elements = bytes.windows(2).filter(|pair| pair[0] == b'<' && pair[1] != b'/');
    (text.len() <= MAX_BYTES && elements.count() <= MAX_ELEMENTS).then_some((text, report))
}

struct Writer<'a> {
    document: &'a Document,
    options: &'a Options,
    view: View,
    body: String,
    report: Report,
}

impl<'a> Writer<'a> {
    fn new(document: &'a Document, options: &'a Options) -> Self {
        Self {
            document,
            options,
            view: View {
                zoom: ZOOM,
                origin: Point::default(),
            },
            body: String::new(),
            report: Report::default(),
        }
    }

    /// Vrai si le fichier est déjà trop gros : inutile de continuer, il ne sera pas rendu.
    fn is_full(&self) -> bool {
        self.body.len() > MAX_BYTES
    }

    fn theme(&self) -> Theme {
        self.options.theme
    }

    fn color(&self, token: Token) -> Color {
        Color(self.theme().color(token))
    }

    /// Un rectangle de l'écran, sur le plan.
    fn on_plan(&self, rect: &Rect) -> Rect {
        Rect::from_points(self.view.to_plan(rect.min), self.view.to_plan(rect.max))
    }

    fn finish(self) -> (String, Report) {
        let title = Some(one_line(self.document.title())).filter(|title| !title.is_empty());
        let text = format!(
            "<mxfile host=\"kyfTopo\">\n  <diagram id=\"page-1\" name=\"{}\">\n    \
             <mxGraphModel dx=\"1200\" dy=\"800\" grid=\"1\" gridSize=\"10\" guides=\"1\" tooltips=\"1\" connect=\"1\" \
             arrows=\"1\" fold=\"1\" page=\"0\" pageScale=\"1\" pageWidth=\"1169\" pageHeight=\"827\" \
             background=\"{}\" math=\"0\" shadow=\"0\">\n      <root>\n        <mxCell id=\"0\"/>\n        \
             <mxCell id=\"1\" parent=\"0\"/>\n{}      </root>\n    </mxGraphModel>\n  </diagram>\n</mxfile>\n",
            Escaped(title.as_deref().unwrap_or("Page-1")),
            self.color(Token::Plan),
            self.body
        );
        (text, self.report)
    }

    // --- Les câbles.

    fn cables(&mut self, layout: &Layout, drawing: &Drawing) {
        let ports = Ports::new(self.document);
        let all = cable_labels(self.document, layout);
        let mut labels = self.placed_labels(&all, drawing);
        let mut told = Told::default();
        let mut rings = Vec::new();
        let speeds = says_speed(layout, &all);
        let names = SaidPorts::new(self.document, layout, &all);
        let said = self.said_vlans(layout, &ports);
        for (rank, ((cable, said), says_speed)) in layout.cables.iter().zip(&said).zip(speeds).enumerate() {
            if self.is_full() {
                return;
            }
            let Some(link) = self.document.links().get(cable.link) else {
                continue;
            };
            let ends = [&link.a, &link.b].map(|end| self.document.rank(&end.device));
            let [Some(a), Some(b)] = ends else { continue };
            let lines = cable.lines();
            let Some((first, others)) = lines.split_first() else {
                continue;
            };
            let route = route(cable, link, first);
            if a == b && (link.waypoints.is_empty() || route.len() < 3) {
                self.report.add(Loss::LoopCable, 1);
                continue;
            }
            self.report.shown.links += 1;
            if link.waypoints.is_empty() && route.len() > 2 {
                self.report.add(Loss::FixedRoute, 1);
            }
            let id = format!("c{}", cable.link + 1);
            let says_ports = [&link.a, &link.b].map(|end| names.has(rank, end));
            let data = self.cable_data(link, *said, says_speed, says_ports, &ports, &mut told);
            self.edge(&id, &data, cable, [a, b], &route);
            for label in labels.remove(&cable.link).unwrap_or_default() {
                self.cable_label(&id, label, &route);
            }
            for (rank, line) in others.iter().enumerate() {
                let id = format!("{id}-brin-{}", rank + 2);
                self.edge(
                    &id,
                    " decor=\"brin\"",
                    cable,
                    [a, b],
                    &self::route(cable, link, line),
                );
            }
            rings.extend(cable.ring.map(|ring| (id, ring, cable.stroke.token)));
        }
        for (id, ring, token) in rings {
            self.ring(&id, &ring, token);
        }
        self.count_ports(&ports, &told);
    }

    /// Les étiquettes de câble qui s'écrivent, rangées par câble. Celles qui n'ont pas de place sont comptées.
    fn placed_labels<'d>(
        &mut self,
        all: &[CableLabels],
        drawing: &'d Drawing,
    ) -> HashMap<usize, Vec<&'d Label>> {
        let mut labels: HashMap<usize, Vec<&Label>> = HashMap::new();
        let mut written = 0;
        for (speaker, label) in drawing.labels.placed().filter(|(_, label)| label.shows(ZOOM)) {
            let cable = match speaker {
                Speaker::Device(_) => continue,
                Speaker::Cable(cable) => Some(cable),
                Speaker::Cables(set) => drawing
                    .labels
                    .sets()
                    .get(set)
                    .and_then(|set| set.first().copied()),
            };
            if let Some(cable) = cable {
                written += 1;
                labels.entry(cable).or_default().push(label);
            }
        }
        let wanted = all
            .iter()
            .map(|own| own.ports.iter().flatten().count() + usize::from(own.vlan.is_some()));
        self.report
            .add(Loss::WaitingLabel, wanted.sum::<usize>().saturating_sub(written));
        labels
    }

    /// Les données d'un câble : son support, et ce que ses étiquettes disent, un bout après l'autre. Rien que le schéma ne montre pas.
    /// `said` : ce que son étiquette dit des VLAN. Elle ne le dit qu'une fois : l'autre bout l'écrit s'il a les mêmes. `says_speed` :
    /// elle dit aussi le débit. `says_ports` : une étiquette dit le nom du port de ce bout.
    fn cable_data(
        &mut self,
        link: &Link,
        said: Option<SaidVlans>,
        says_speed: bool,
        says_ports: [bool; 2],
        ports: &Ports<'a>,
        told: &mut Told,
    ) -> String {
        let mut data = String::new();
        attribute(&mut data, "support", Some(medium_word(link.medium)));
        let mut slowest = None;
        for ((end, [port_key, vlan_key]), says_port) in [&link.a, &link.b]
            .into_iter()
            .zip([["portA", "vlanA"], ["portB", "vlanB"]])
            .zip(says_ports)
        {
            let Some(place) = end.interface.as_ref().and_then(|id| ports.find(&end.device, id)) else {
                continue;
            };
            let port = ports.all[place];
            told.wired.insert(place);
            slowest = [slowest, port.speed].into_iter().flatten().min();
            let name = one_line(&port.name);
            if !name.is_empty() {
                if says_port {
                    attribute(&mut data, port_key, Some(&name));
                    self.report.shown.ports += 1;
                    told.named.insert(place);
                } else {
                    self.report.add(Loss::PortOff, 1);
                }
            }
            let Some(vlans) = ports.vlans[place] else { continue };
            if let Some(said) = said.filter(|said| said.is_about(vlans)) {
                let (text, was_cut) = said.text();
                attribute(&mut data, vlan_key, Some(&text));
                self.report.shown.port_vlans += 1;
                self.report.add(Loss::VlanOff, usize::from(was_cut));
                self.report.add(Loss::ModeOff, usize::from(said.mode.is_none()));
            } else if vlans.mode != PortMode::Access || vlans.untagged.is_some() {
                self.report.add(Loss::VlanOff, 1);
            }
        }
        if let Some(speed) = link.speed.or(slowest) {
            if says_speed {
                attribute(&mut data, "debit", Some(&format!("{} Mb/s", speed.mbits())));
            } else {
                self.report.add(Loss::SpeedOff, 1);
            }
        }
        data
    }

    /// Ce que l'étiquette de chaque câble dit de ses VLAN.
    fn said_vlans(&self, layout: &Layout, ports: &Ports<'a>) -> Vec<Option<SaidVlans<'a>>> {
        let links = self.document.links();
        let cables = layout.cables.iter();
        let mut said: Vec<Option<SaidVlans>> = cables
            .map(|cable| self.own_vlans(links.get(cable.link)?, ports))
            .collect();
        // Un agrégat n'a qu'une étiquette : celle de son premier câble qui a quelque chose à dire.
        for group in layout
            .groups
            .iter()
            .filter(|group| group.kind == GroupKind::Aggregate)
        {
            let members = || group.cables.iter().copied();
            let first = members().find_map(|member| *said.get(member)?);
            for member in members() {
                if let Some(own) = said.get_mut(member) {
                    *own = first;
                }
            }
        }
        said
    }

    /// Ce que dit un câble seul : les VLAN de son premier bout qui en a. S'il ne montre que les modes, il se tait quand les deux bouts ne
    /// s'accordent pas.
    fn own_vlans(&self, link: &Link, ports: &Ports<'a>) -> Option<SaidVlans<'a>> {
        let settings = self.document.labels();
        if settings.compact || settings.vlans == VlanLabels::Hidden {
            return None;
        }
        let ends = [&link.a, &link.b].map(|end| {
            let place = ports.find(&end.device, end.interface.as_ref()?)?;
            ports.vlans[place]
        });
        let both = || ends.into_iter().flatten();
        let first = both().map(numbers).find(|own| *own != (None, None));
        let is_trunk = both().filter(|vlans| vlans.mode == PortMode::Trunk).count() == 2;
        let is_access = both().all(|vlans| vlans.mode == PortMode::Access);
        let (mode, numbers) = if is_trunk {
            // Deux trunks sans VLAN : l'étiquette dit au moins « Trunk ».
            (Some(PortMode::Trunk), first.unwrap_or_default())
        } else if is_access {
            (Some(PortMode::Access), first?)
        } else if settings.vlans == VlanLabels::All {
            (None, first?)
        } else {
            return None;
        };
        Some(SaidVlans { mode, numbers })
    }

    fn count_ports(&mut self, ports: &Ports, told: &Told) {
        let mut names = HashSet::new();
        let mut twins = 0;
        for (place, port) in ports.all.iter().enumerate() {
            let is_wired = told.wired.contains(&place);
            self.report.add(Loss::SparePort, usize::from(!is_wired));
            self.report
                .add(Loss::PortAddress, usize::from(port.address.is_some()));
            if told.named.contains(&place) {
                let has_detail = port.role.is_some()
                    || port.disabled
                    || !matches!(port.kind, PortKind::Copper | PortKind::Fiber)
                    || port.nature != PortNature::Physical;
                self.report.add(Loss::PortDetail, usize::from(has_detail));
                twins += usize::from(!names.insert((ports.owners[place], kyf_model::fold(&port.name))));
            }
        }
        self.report.add(Loss::TwinPort, twins);
        self.report.add(Loss::Aggregate, self.document.aggregates().len());
    }

    /// Un trait, collé à ses deux équipements, qui passe où il passe sur le plan.
    fn edge(&mut self, id: &str, data: &str, cable: &Cable, ends: [usize; 2], route: &[Point]) {
        let stroke = &cable.stroke;
        let shape = match cable.shape {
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
        for (side, rank, point) in [("exit", ends[0], route.first()), ("entry", ends[1], route.last())] {
            if let Some((device, point)) = self.document.devices().get(rank).zip(point) {
                let square = square(device);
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
        }
        let [source, target] = ends.map(|rank| rank + 1);
        let _ = write!(
            self.body,
            "        <object id=\"{id}\" label=\"\"{data}><mxCell style=\"{style}\" edge=\"1\" parent=\"1\" \
             source=\"d{source}\" target=\"d{target}\"><mxGeometry relative=\"1\" as=\"geometry\">"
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

    /// Une étiquette posée sur son câble : elle le suivra dans draw.io.
    fn cable_label(&mut self, cable: &str, label: &Label, route: &[Point]) {
        let Some(placed) = self.view.label(label) else {
            return;
        };
        let center = self.on_plan(&placed.place).center();
        let (place, point) = nearest(route, center);
        let mut style =
            Style::new("edgeLabel;html=1;align=center;verticalAlign=middle;resizable=0;points=[];");
        let line = label.lines.first();
        let (token, size) = placed
            .lines(label)
            .next()
            .map_or((Token::Text, TEXT_SIZE), |(line, written)| {
                (line.token(), written.size / ZOOM)
            });
        style = style
            .with("fontSize", Number(size))
            .with("fontColor", self.color(token));
        if line.is_some_and(|line| line.face().weight() > 400) {
            style = style.with("fontStyle", 1);
        }
        style = match label.frame {
            Some(frame) => {
                let back = if frame.tinted {
                    Color(self.theme().tint(frame.token))
                } else {
                    self.color(Token::Plan)
                };
                style
                    .with("labelBackgroundColor", back)
                    .with("labelBorderColor", self.color(frame.token))
            }
            None => style.with("labelBackgroundColor", self.color(Token::Plan)),
        };
        let lines: Vec<String> = label
            .lines
            .iter()
            .map(|line| Escaped(&one_line(line.text())).to_string())
            .collect();
        let offset = Point::new(center.x - point.x, center.y - point.y);
        let number = self.body.len();
        let _ = writeln!(
            self.body,
            "        <object id=\"{cable}-t{number}\" label=\"{}\" decor=\"etiquette\"><mxCell style=\"{style}\" \
             vertex=\"1\" connectable=\"0\" parent=\"{cable}\"><mxGeometry x=\"{}\" relative=\"1\" as=\"geometry\">\
             <mxPoint {} as=\"offset\"/></mxGeometry></mxCell></object>",
            Escaped(&lines.join("<br>")),
            Fraction(place),
            At(offset)
        );
    }

    /// L'ellipse d'un agrégat.
    fn ring(&mut self, cable: &str, ring: &Ellipse, token: Token) {
        let (x, y) = ring.radii;
        let corner = Point::new(ring.center.x - x, ring.center.y - y);
        let style = Style::new("ellipse;html=1;fillColor=none;pointerEvents=0;strokeWidth=1.6;")
            .with("strokeColor", self.color(token))
            .with("rotation", Number(ring.angle));
        let _ = writeln!(
            self.body,
            "        <object id=\"{cable}-ellipse\" label=\"\" decor=\"cercle\"><mxCell style=\"{style}\" vertex=\"1\" \
             connectable=\"0\" parent=\"1\"><mxGeometry {} width=\"{}\" height=\"{}\" as=\"geometry\"/></mxCell></object>",
            At(corner),
            Number(2.0 * x),
            Number(2.0 * y)
        );
    }

    // --- Les équipements.

    fn devices(&mut self, drawing: &Drawing) {
        let mut labels: HashMap<usize, &Label> = HashMap::new();
        for (speaker, label) in drawing.labels.placed().filter(|(_, label)| label.shows(ZOOM)) {
            if let Speaker::Device(rank) = speaker {
                labels.insert(rank, label);
            }
        }
        let devices = self.document.devices();
        let mut images: HashMap<&str, String> = HashMap::new();
        let weight = |device: &Device| kyf_catalog::find_or_generic(&device.kind).svg.len() * 4 / 3;
        let has_images = devices.iter().map(weight).sum::<usize>() <= MAX_IMAGES;
        self.report
            .add(Loss::PlainIcon, if has_images { 0 } else { devices.len() });
        for (rank, device) in devices.iter().enumerate() {
            if self.is_full() {
                return;
            }
            let kind = kyf_catalog::find_or_generic(&device.kind);
            self.report
                .add(Loss::UnknownKind, usize::from(kind.key != &*device.kind));
            self.report.add(Loss::Lock, usize::from(device.locked));
            let look = if has_images {
                let image = images.entry(kind.key).or_insert_with(|| image(kind.svg));
                Style::new("shape=image;aspect=fixed;imageAspect=0;").with("image", image)
            } else {
                Style::new("rounded=1;strokeColor=none;").with("fillColor", Color(kind.color))
            };
            self.device(rank, device, kind.key, look, labels.get(&rank).copied());
        }
    }

    fn device(&mut self, rank: usize, device: &Device, kind: &str, look: Style, label: Option<&Label>) {
        let square = square(device);
        let text = device_label(self.document, device);
        self.report.shown.devices += 1;
        self.report.shown.addresses += usize::from(text.address.is_some());
        let is_off = text.address.is_none() && device.shown_address().is_some();
        self.report.add(Loss::AddressOff, usize::from(is_off));

        let (size, small) = (
            text_size(NAME_SIZE, ZOOM) / ZOOM,
            text_size(TEXT_SIZE, ZOOM) / ZOOM,
        );
        let name = one_line(text.name);
        let address = text.address.map(one_line).filter(|address| !address.is_empty());
        let mut html = format!("<b>{}</b>", Escaped(&name));
        if let Some(address) = &address {
            let _ = write!(
                html,
                "<br><span style=\"font-family:monospace;font-size:{}px;color:{}\">{}</span>",
                Number(small),
                self.color(Token::Second),
                Escaped(address)
            );
        }
        // Le nom reste du côté où il est sur le plan. Sans place à lui, il va dessous.
        let place = label.and_then(|label| Some((label.side, self.on_plan(&self.view.label(label)?.place))));
        let (words, offset) = match place {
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
        let mut data = String::new();
        attribute(&mut data, "type", Some(kind));
        attribute(&mut data, "nom", Some(&name));
        attribute(&mut data, "ip", address.as_deref());
        let style = format!("{look}html=1;whiteSpace=nowrap;spacing=0;{words}");
        let _ = writeln!(
            self.body,
            "        <object id=\"d{}\" label=\"{}\"{data}><mxCell style=\"{style}fontSize={};fontColor={};\
             labelBackgroundColor={};\" vertex=\"1\" parent=\"1\"><mxGeometry {} width=\"{}\" height=\"{}\" \
             as=\"geometry\"><mxPoint {} as=\"offset\"/></mxGeometry></mxCell></object>",
            rank + 1,
            Escaped(&html),
            Number(size),
            self.color(Token::Text),
            self.color(Token::Plan),
            At(square.min),
            Number(square.width()),
            Number(square.height()),
            At(offset)
        );
    }

    // --- La légende.

    /// Les VLAN et leurs noms, l'un sous l'autre. Le premier d'un même numéro compte, comme pour les couleurs.
    fn legend(&mut self, bounds: &Rect) {
        let vlans = self.document.vlans();
        let settings = self.document.labels();
        let is_wanted = self.options.legend && settings.vlans != VlanLabels::Hidden && !settings.compact;
        let mut seen = HashSet::new();
        let left = self.on_plan(bounds);
        for vlan in vlans.iter().filter(|_| is_wanted) {
            if !seen.insert(vlan.number) {
                continue;
            }
            let name = one_line(&vlan.name);
            let label = legend_text(vlan.number, &name);
            let number = vlan.number.to_string();
            let color = vlan.color.map(|color| color.to_string());
            let mut data = String::new();
            attribute(&mut data, "vlan", Some(&number));
            attribute(&mut data, "nom", Some(&name));
            attribute(&mut data, "couleur", color.as_deref());
            let style = Style::new("text;html=1;align=left;verticalAlign=middle;whiteSpace=nowrap;strokeColor=none;fillColor=none;")
                .with("fontSize", TEXT_SIZE)
                .with("fontColor", self.color(vlan.color.map_or(Token::Text, tint)));
            let row = seen.len() as f64 - 1.0;
            let corner = Point::new(left.min.x, left.max.y + LEGEND_GAP + row * LEGEND_LINE);
            let _ = writeln!(
                self.body,
                "        <object id=\"v{}\" label=\"{}\"{data}><mxCell style=\"{style}\" vertex=\"1\" parent=\"1\">\
                 <mxGeometry {} width=\"240\" height=\"{LEGEND_LINE}\" as=\"geometry\"/></mxCell></object>",
                seen.len(),
                Escaped(&Escaped(&label).to_string()),
                At(corner)
            );
        }
        self.report.shown.vlans = seen.len();
        self.report.add(Loss::Vlan, vlans.len() - seen.len());
    }
}

/// Si le plan dit le débit de chaque câble. L'étiquette d'un faisceau parle pour tous les siens.
fn says_speed(layout: &Layout, labels: &[CableLabels]) -> Vec<bool> {
    let mut says: Vec<bool> = labels.iter().map(|label| label.says_speed).collect();
    for label in labels.iter().filter(|label| label.says_speed) {
        let group = label.group.and_then(|group| layout.groups.get(group));
        let group = group.filter(|group| group.kind == GroupKind::Aggregate);
        let others = group.map(|group| &group.cables).into_iter().flatten();
        for cable in others.chain(&label.cables) {
            if let Some(own) = says.get_mut(*cable) {
                *own = true;
            }
        }
    }
    says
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

fn square(device: &Device) -> Rect {
    let center = Point::new(device.position.x, device.position.y);
    Rect::square(center, side(device.size))
}

/// Les points d'un trait, bouts compris. Une courbe n'en garde que quelques-uns, également répartis.
fn route(cable: &Cable, link: &Link, line: &[Point]) -> Vec<Point> {
    let most = match (cable.shape, link.waypoints.is_empty()) {
        (CableShape::Curved, true) => CURVE_POINTS,
        (CableShape::Curved, false) => MAX_CURVE_POINTS,
        _ => usize::MAX,
    };
    let inner = line.len().saturating_sub(2);
    if inner <= most {
        return line.to_vec();
    }
    let step = (inner + 1) as f64 / (most + 1) as f64;
    let ranks = (0..=most + 1).map(|rank| (rank as f64 * step).round() as usize);
    ranks.filter_map(|rank| line.get(rank).copied()).collect()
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

/// Ce que les câbles ont déjà dit des ports, par leur rang.
#[derive(Default)]
struct Told {
    wired: HashSet<usize>,
    named: HashSet<usize>,
}

/// Tous les ports d'un schéma.
struct Ports<'a> {
    all: Vec<&'a Interface>,
    /// L'équipement de chacun.
    owners: Vec<usize>,
    /// Ses VLAN : ceux de son agrégat, s'il en a un.
    vlans: Vec<Option<&'a PortVlans>>,
    index: HashMap<(&'a str, &'a str), usize>,
}

impl<'a> Ports<'a> {
    fn new(document: &'a Document) -> Self {
        let mut ports = Self {
            all: Vec::new(),
            owners: Vec::new(),
            vlans: Vec::new(),
            index: HashMap::new(),
        };
        for (rank, device) in document.devices().iter().enumerate() {
            for port in &device.interfaces {
                ports
                    .index
                    .insert((device.id.as_str(), port.id.as_str()), ports.all.len());
                ports.all.push(port);
                ports.owners.push(rank);
                ports.vlans.push(port.vlans.as_ref());
            }
        }
        // Le premier agrégat d'un port compte, comme sur le plan.
        for aggregate in document.aggregates().iter().rev() {
            for member in &aggregate.members {
                if let Some(place) = ports.index.get(&(aggregate.device.as_str(), member.as_str())) {
                    ports.vlans[*place] = aggregate.vlans.as_ref();
                }
            }
        }
        ports
    }

    fn find(&self, device: &kyf_model::ObjectId, port: &kyf_model::ObjectId) -> Option<usize> {
        self.index.get(&(device.as_str(), port.as_str())).copied()
    }
}
