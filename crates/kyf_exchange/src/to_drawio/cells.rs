//! Les cellules d'un schéma : ses câbles et leurs étiquettes, les ellipses de ses agrégats, ses équipements, et la légende.

mod exits;
mod relations;

pub use exits::{Way, only_end};
pub use relations::{Arc, DASH, LINE};

use super::pages::{Book, Past, Seen};
use super::said::SaidPorts;
use super::{Loss, Options, Report};
use crate::drawio::MAX_BYTES;
use kyf_catalog::DeviceKind;
use kyf_layout::{
    Cable, CableLabels, Drawing, GroupKind, Layout, Speaker, cable_labels, cut_vlans, device_label, side,
    tint,
};
use kyf_model::{
    Area, CableShape, Device, Document, Interface, Link, Medium, PortKind, PortMode, PortNature, PortVlans,
    VlanId, VlanLabels, VlanList, one_line,
};

use kyf_scene::font::Face;
use kyf_scene::label::{Frame, Label, NAME_SIZE, Side, TEXT_SIZE, text_size};
use kyf_scene::note::Inside;
use kyf_scene::path::Ellipse;
use kyf_scene::sign::Drawn;
use kyf_scene::theme::{Rgb, Theme};
use kyf_scene::{Point, Rect, Shape, Token, View};
use std::collections::{HashMap, HashSet};

/// Le plan s'écrit comme on le voit à ce zoom : les ports y sont, et aucun texte n'en touche un autre. Les textes sont donc un peu plus
/// petits qu'à 100 %.
const ZOOM: f64 = 1.5;
/// Points d'une courbe sans point de passage. draw.io les longe sans tout à fait y passer : avec moins, il s'écarterait du tracé ; avec
/// plus, la courbe ne se retoucherait plus.
const CURVE_POINTS: usize = 7;
/// Points de toute autre courbe, au plus : ce qu'un câble de kyfTopo peut relire.
const MAX_CURVE_POINTS: usize = 60;
/// Hauteur d'une ligne de la légende.
pub const LEGEND_LINE: f64 = 18.0;
/// Largeur d'une ligne de la légende.
pub const LEGEND_WIDTH: f64 = 240.0;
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

/// Vrai si cette étiquette de câble finit par « voix 30 ». Celles des VLAN ont un cadre, pas celles des ports : un nom n'y trompe pas.
fn says_voice(label: &Label) -> bool {
    label.frame.is_some() && label.lines.iter().any(|line| ends_with_voice(line.text()))
}

/// Vrai si ce texte de VLAN finit par « voix 30 ».
fn ends_with_voice(text: &str) -> bool {
    let is_number = |text: &str| !text.is_empty() && text.bytes().all(|sign| sign.is_ascii_digit());
    text.rsplit_once("voix ")
        .is_some_and(|(_, number)| is_number(number))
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

/// Les données attachées à une forme : leur nom, puis leur valeur, jamais vide.
pub type Data = Vec<(&'static str, String)>;

fn datum(data: &mut Data, name: &'static str, value: Option<&str>) {
    data.extend(
        value
            .filter(|value| !value.is_empty())
            .map(|value| (name, value.to_owned())),
    );
}

/// Un trait, collé à ses deux équipements, qui passe où il passe sur le plan.
pub struct Wire<'w> {
    /// Le rang de son câble dans le document.
    pub link: usize,
    /// Un trait de plus d'un agrégat, à partir de 2.
    pub strand: Option<usize>,
    pub data: &'w Data,
    pub cable: &'w Cable,
    /// Le rang de ses deux équipements, et leur place.
    pub ends: [(usize, Rect); 2],
    pub route: &'w [Point],
}

/// Le trait qu'une étiquette accompagne.
#[derive(Clone, Copy)]
pub enum Owner {
    /// Un câble, par son rang dans le document.
    Cable(usize),
    /// Un renvoi, par son rang sur sa page.
    Exit(usize),
    /// Une relation, par le rang de son arc.
    Relation(usize),
}

/// Une étiquette de câble.
pub struct Tag<'w> {
    pub owner: Owner,
    /// Le tracé de son câble.
    pub route: &'w [Point],
    pub place: Rect,
    pub size: f64,
    pub token: Token,
    pub is_bold: bool,
    pub frame: Option<Frame>,
    /// Ce qui est derrière lui, sans cadre : le plan, ou les zones où il est.
    pub ground: Rgb,
    pub lines: Vec<String>,
}

/// Un équipement.
pub struct Node<'w> {
    pub rank: usize,
    pub square: Rect,
    pub kind: &'static DeviceKind,
    /// Sinon, un carré de la couleur de son type.
    pub has_icon: bool,
    pub name: &'w str,
    pub address: Option<&'w str>,
    /// La taille du nom, puis celle de l'adresse.
    pub sizes: [f64; 2],
    /// Où est son nom. `None` : sans place à lui, il va dessous.
    pub place: Option<(Side, Rect)>,
    /// Ce qui est derrière son nom.
    pub ground: Rgb,
    pub data: &'w Data,
}

/// Une ligne de la légende.
pub struct Entry<'w> {
    /// À partir de 1.
    pub rank: usize,
    pub text: &'w str,
    pub corner: Point,
    pub token: Token,
    pub data: &'w Data,
}

/// Le cadre d'une zone, sous tout le reste.
pub struct Zone<'w> {
    /// À partir de 1, du fond vers l'avant.
    pub rank: usize,
    pub place: Rect,
    /// Le rayon de ses coins.
    pub corner: f64,
    pub token: Token,
    /// Vrai si son fond a une teinte légère de sa couleur. En contraste élevé, elle n'a que son trait.
    pub is_filled: bool,
    /// Sur une ligne.
    pub name: &'w str,
}

/// Le titre d'une zone, au-dessus des câbles.
pub struct Title<'w> {
    pub rank: usize,
    pub place: Rect,
    pub size: f64,
    pub color: Rgb,
    pub ground: Rgb,
    /// Entier, même si le plan le coupe.
    pub text: &'w str,
}

/// Un texte ou une note, au-dessus des câbles et des titres.
pub struct Note<'w> {
    /// À partir de 1, du fond vers l'avant.
    pub rank: usize,
    pub place: Rect,
    /// Le rayon de ses coins.
    pub corner: f64,
    pub ground: Option<Token>,
    pub line: Option<Token>,
    /// Où va son texte dans son cadre, et sa taille.
    pub inside: Inside,
    /// Vrai si ses colonnes s'alignent.
    pub is_mono: bool,
    /// Son signe, dans un carré de [`SIGN`].
    pub sign: Option<Drawn>,
    /// Ligne par ligne.
    pub text: &'w str,
}

/// Le côté du carré où un signe se dessine.
pub const SIGN: f64 = 24.0;

/// Les lignes d'une note. Une espace de plus que la première deviendrait rien : elle est insécable.
pub fn note_lines(text: &str) -> impl Iterator<Item = String> {
    text.lines().map(|line| {
        let mut signs = line.chars().peekable();
        let mut is_start = true;
        let mut own = String::with_capacity(line.len());
        while let Some(one) = signs.next() {
            let is_last = signs.peek() != Some(&' ');
            own.push(if one == ' ' && (is_start || !is_last) {
                '\u{a0}'
            } else {
                one
            });
            is_start = is_start && one == ' ';
        }
        own
    })
}

/// Ce qui dessine dans un format. Il ne reçoit que ce que le plan montre, et ne voit jamais le document.
pub trait Ink {
    /// Octets déjà écrits.
    fn len(&self) -> usize;
    fn zone(&mut self, zone: &Zone);
    fn title(&mut self, title: &Title);
    fn note(&mut self, note: &Note);
    /// Vrai si ces dessins de types tiennent dans le fichier.
    fn has_room(&self, kinds: &mut dyn Iterator<Item = &'static DeviceKind>) -> bool;
    /// Une relation. Toujours avant les câbles : elle passe dessous.
    fn relation(&mut self, arc: &Arc);
    fn wire(&mut self, wire: &Wire);
    fn tag(&mut self, tag: &Tag);
    fn ring(&mut self, link: usize, ring: &Ellipse, token: Token);
    fn node(&mut self, node: &Node);
    fn entry(&mut self, entry: &Entry);
    /// Un renvoi : son trait, puis son cadre. Toujours avant son équipement.
    fn exit(&mut self, way: &Way);
}

/// Dessine tout le plan. Aucune date, aucun auteur, aucun identifiant du schéma : un identifiant peut venir d'un nom.
/// `None` si le fichier est trop gros. `past` : ce que les pages d'avant ont déjà dit. `book` : les pages du fichier ; sans elles, les
/// renvois ne s'écrivent pas.
pub fn draw<I: Ink>(
    document: &Document,
    layout: &Layout,
    drawing: &Drawing,
    options: &Options,
    ink: I,
    (past, book): (Past, Option<&Book>),
) -> Option<(I, Past)> {
    let mut writer = Writer {
        document,
        options,
        view: view(),
        ink,
        report: past.report,
        seen: past.seen,
    };
    writer.zones(drawing);
    writer.relations(drawing);
    writer.cables(layout, drawing);
    writer.titles(drawing);
    if let Some(book) = book {
        writer.exits(drawing, book);
    }
    writer.notes(drawing);
    writer.devices(drawing);
    if let Some(bounds) = drawing.scene.on_screen(&writer.view) {
        writer.legend(&bounds);
    } else {
        writer.seen.unsaid_vlans = document.vlans().len();
    }
    (!writer.is_full()).then_some((
        writer.ink,
        Past {
            report: writer.report,
            seen: writer.seen,
        },
    ))
}

/// Le fond d'une étiquette encadrée.
pub fn back(theme: Theme, frame: Frame) -> Rgb {
    if frame.tinted {
        theme.tint(frame.token)
    } else {
        theme.color(Token::Plan)
    }
}

/// Le plan, vu à [`ZOOM`].
fn view() -> View {
    View {
        zoom: ZOOM,
        origin: Point::default(),
    }
}

/// Ce qu'occupe le plan, légende comprise.
pub fn bounds(document: &Document, drawing: &Drawing) -> Option<Rect> {
    let view = view();
    let mut bounds = drawing.scene.on_screen(&view)?;
    bounds = Rect::from_points(view.to_plan(bounds.min), view.to_plan(bounds.max));
    let legend = LEGEND_GAP + (document.vlans().len() + 1) as f64 * LEGEND_LINE;
    bounds.max.y += legend;
    bounds.max.x = bounds.max.x.max(bounds.min.x + LEGEND_WIDTH);
    Some(bounds)
}

struct Writer<'a, I> {
    document: &'a Document,
    options: &'a Options,
    view: View,
    ink: I,
    report: Report,
    seen: Seen,
}

impl<'a, I: Ink> Writer<'a, I> {
    /// Vrai si le fichier est déjà trop gros : inutile de continuer, il ne sera pas rendu.
    fn is_full(&self) -> bool {
        self.ink.len() > MAX_BYTES
    }

    /// Un rectangle de l'écran, sur le plan.
    fn on_plan(&self, rect: &Rect) -> Rect {
        Rect::from_points(self.view.to_plan(rect.min), self.view.to_plan(rect.max))
    }

    // --- Les zones.

    /// Leurs cadres, de la plus grande à la plus petite, comme sur le plan.
    fn zones(&mut self, drawing: &Drawing) {
        let areas = self.document.areas();
        if areas.is_empty() {
            return;
        }
        let known: HashMap<&str, &Area> = areas.iter().map(|area| (area.id.as_str(), area)).collect();
        let items = drawing.scene.items.iter();
        let frames = items.filter_map(|item| match &item.shape {
            Shape::Area(frame) => Some((&*item.object, frame)),
            _ => None,
        });
        for (rank, (id, frame)) in frames.enumerate() {
            if self.is_full() {
                return;
            }
            let Some(area) = known.get(id) else { continue };
            self.ink.zone(&Zone {
                rank: rank + 1,
                place: frame.rect,
                corner: frame.corner(),
                token: frame.token,
                is_filled: self.options.theme != Theme::Contrast,
                name: &one_line(&area.name),
            });
        }
    }

    fn titles(&mut self, drawing: &Drawing) {
        let titles = drawing.scene.items.iter().filter_map(|item| match &item.shape {
            Shape::Title(title) => Some(title),
            _ => None,
        });
        for (rank, title) in titles.enumerate() {
            // Un dessin n'a pas de cadenas.
            let Some(placed) = self.view.title(title, false) else {
                continue;
            };
            let theme = self.options.theme;
            let under = if placed.is_inside {
                &title.inside
            } else {
                &title.above
            };
            let text = one_line(title.name.text());
            self.ink.title(&Title {
                rank: rank + 1,
                place: self.on_plan(&placed.place),
                size: placed.written.size / ZOOM,
                color: theme.title(title.name.token()),
                ground: theme.washed(under),
                text: &text,
            });
        }
    }

    // --- Les textes et les notes.

    fn notes(&mut self, drawing: &Drawing) {
        let notes = drawing.scene.items.iter().filter_map(|item| match &item.shape {
            Shape::Note(note) => Some(note),
            _ => None,
        });
        for (rank, note) in notes.enumerate() {
            if self.is_full() {
                return;
            }
            self.ink.note(&Note {
                rank: rank + 1,
                place: note.rect,
                corner: kyf_scene::note::CORNER,
                ground: note.look.ground(),
                line: note.look.line(),
                inside: note.inside(1.0),
                is_mono: note.look.face() == Face::Mono,
                sign: note.look.sign(Point::new(SIGN / 2.0, SIGN / 2.0), SIGN),
                text: &note.text,
            });
        }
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
            // Un câble que la page d'avant montrait déjà n'a rien à dire de plus.
            let before = (!self.seen.links.insert(link.id.clone())).then(|| self.report.clone());
            if a == b && (link.waypoints.is_empty() || route.len() < 3) {
                self.report.add(Loss::LoopCable, 1);
                self.back_to(before);
                continue;
            }
            self.report.shown.links += 1;
            if link.waypoints.is_empty() && route.len() > 2 {
                self.report.add(Loss::FixedRoute, 1);
            }
            let says_ports = [&link.a, &link.b].map(|end| names.has(rank, end));
            let data = self.cable_data(link, *said, says_speed, says_ports, &ports, &mut told);
            self.back_to(before);
            let devices = self.document.devices();
            let ends = [a, b].map(|rank| {
                (
                    rank,
                    devices
                        .get(rank)
                        .map(square)
                        .unwrap_or(Rect::from_points(Point::default(), Point::default())),
                )
            });
            let wire = Wire {
                link: cable.link,
                strand: None,
                data: &data,
                cable,
                ends,
                route: &route,
            };
            self.ink.wire(&wire);
            for label in labels.remove(&cable.link).unwrap_or_default() {
                self.cable_label(cable.link, label, &route);
            }
            let data = vec![("decor", "brin".to_owned())];
            for (rank, line) in others.iter().enumerate() {
                let route = self::route(cable, link, line);
                self.ink.wire(&Wire {
                    strand: Some(rank + 2),
                    data: &data,
                    route: &route,
                    ..wire
                });
            }
            rings.extend(cable.ring.map(|ring| (cable.link, ring, cable.stroke.token)));
        }
        for (link, ring, token) in rings {
            self.ink.ring(link, &ring, token);
        }
        self.count_ports(&ports, &told);
    }

    /// Oublie ce qui vient de se compter, s'il l'était déjà.
    fn back_to(&mut self, before: Option<Report>) {
        if let Some(before) = before {
            self.report = before;
        }
    }

    /// Les étiquettes de câble qui s'écrivent, rangées par câble. Celles qui n'ont pas de place sont comptées.
    fn placed_labels<'d>(
        &mut self,
        all: &[CableLabels],
        drawing: &'d Drawing,
    ) -> HashMap<usize, Vec<&'d Label>> {
        let mut labels: HashMap<usize, Vec<&Label>> = HashMap::new();
        let mut written = 0;
        for (speaker, label) in drawing.written().filter(|(_, label)| label.shows(ZOOM)) {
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
    ) -> Data {
        let mut data = Data::new();
        datum(&mut data, "support", Some(medium_word(link.medium)));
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
                    datum(&mut data, port_key, Some(&name));
                    self.report.shown.ports += 1;
                    told.named.insert(place);
                } else {
                    self.report.add(Loss::PortOff, 1);
                }
            }
            let Some(vlans) = ports.vlans[place] else { continue };
            if let Some(said) = said.filter(|said| said.is_about(vlans)) {
                let (text, was_cut) = said.text();
                datum(&mut data, vlan_key, Some(&text));
                self.report.shown.port_vlans += 1;
                let has_number = text.contains(|sign: char| sign.is_ascii_digit());
                self.report.shown.numbers += usize::from(has_number);
                self.report.add(Loss::VlanOff, usize::from(was_cut));
                self.report.add(Loss::ModeOff, usize::from(said.mode.is_none()));
            } else if vlans.mode != PortMode::Access || vlans.untagged.is_some() {
                self.report.add(Loss::VlanOff, 1);
            }
        }
        if let Some(speed) = link.speed.or(slowest) {
            if says_speed {
                datum(&mut data, "debit", Some(&format!("{} Mb/s", speed.mbits())));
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
            let Some(owner) = self.document.devices().get(ports.owners[place]) else {
                continue;
            };
            let is_new = !self.seen.devices.contains(&owner.id);
            let is_wired = told.wired.contains(&place);
            // Son câble mène à une autre page : c'est son renvoi qui se dit.
            let leaves = port.wired_elsewhere && self.document.beyond().is_some();
            self.report
                .add(Loss::SparePort, usize::from(is_new && !is_wired && !leaves));
            self.report
                .add(Loss::PortAddress, usize::from(is_new && port.address.is_some()));
            if told.named.contains(&place) && self.seen.ports.insert((owner.id.clone(), port.id.clone())) {
                let has_detail = port.role.is_some()
                    || port.disabled
                    || !matches!(port.kind, PortKind::Copper | PortKind::Fiber)
                    || port.nature != PortNature::Physical;
                self.report.add(Loss::PortDetail, usize::from(has_detail));
                twins += usize::from(!names.insert((ports.owners[place], kyf_model::fold(&port.name))));
            }
        }
        self.report.add(Loss::TwinPort, twins);
        let groups = self.document.aggregates().iter();
        let groups: Vec<_> = groups
            .filter(|group| self.seen.aggregates.insert(group.id.clone()))
            .collect();
        self.report.add(Loss::Aggregate, groups.len());
        let told = groups.iter().filter(|group| group.lacp.is_some());
        self.report.add(Loss::Negotiation, told.count());
    }

    /// Une étiquette posée près de son câble.
    fn cable_label(&mut self, link: usize, label: &Label, route: &[Point]) {
        self.report.shown.voices += usize::from(says_voice(label));
        self.label(Owner::Cable(link), label, route);
    }

    fn label(&mut self, owner: Owner, label: &Label, route: &[Point]) {
        let Some(placed) = self.view.label(label) else {
            return;
        };
        let (token, size) = placed
            .lines(label)
            .next()
            .map_or((Token::Text, TEXT_SIZE), |(line, written)| {
                (line.token(), written.size / ZOOM)
            });
        let first = label.lines.first();
        self.ink.tag(&Tag {
            owner,
            route,
            place: self.on_plan(&placed.place),
            size,
            token,
            is_bold: first.is_some_and(|line| line.face().weight() > 400),
            frame: label.frame,
            ground: self.options.theme.washed(&label.ground),
            lines: label.lines.iter().map(|line| one_line(line.text())).collect(),
        });
    }

    // --- Les équipements.

    fn devices(&mut self, drawing: &Drawing) {
        let mut labels: HashMap<usize, &Label> = HashMap::new();
        for (speaker, label) in drawing.written().filter(|(_, label)| label.shows(ZOOM)) {
            if let Speaker::Device(rank) = speaker {
                labels.insert(rank, label);
            }
        }
        let devices = self.document.devices();
        let has_icons = self.ink.has_room(
            &mut devices
                .iter()
                .map(|device| kyf_catalog::find_or_generic(&device.kind)),
        );
        let new = devices
            .iter()
            .filter(|device| !self.seen.devices.contains(&device.id));
        let plain = if has_icons { 0 } else { new.count() };
        self.report.add(Loss::PlainIcon, plain);
        for (rank, device) in devices.iter().enumerate() {
            if self.is_full() {
                return;
            }
            let kind = kyf_catalog::find_or_generic(&device.kind);
            let is_new = self.seen.devices.insert(device.id.clone());
            let before = (!is_new).then(|| self.report.clone());
            if !is_new {
                self.seen.again.insert(device.id.clone());
            }
            self.report
                .add(Loss::UnknownKind, usize::from(kind.key != &*device.kind));
            self.report.add(Loss::Lock, usize::from(device.locked));
            self.device(rank, device, kind, has_icons, labels.get(&rank).copied());
            self.back_to(before);
        }
    }

    fn device(
        &mut self,
        rank: usize,
        device: &Device,
        kind: &'static DeviceKind,
        has_icon: bool,
        label: Option<&Label>,
    ) {
        let text = device_label(self.document, device);
        self.report.shown.devices += 1;
        self.report.shown.addresses += usize::from(text.address.is_some());
        let is_off = text.address.is_none() && device.shown_address().is_some();
        self.report.add(Loss::AddressOff, usize::from(is_off));

        let name = one_line(text.name);
        let address = text.address.map(one_line).filter(|address| !address.is_empty());
        let mut data = Data::new();
        datum(&mut data, "type", Some(kind.key));
        datum(&mut data, "nom", Some(&name));
        datum(&mut data, "ip", address.as_deref());
        // Le nom reste du côté où il est sur le plan.
        let place = label.and_then(|label| Some((label.side, self.on_plan(&self.view.label(label)?.place))));
        self.ink.node(&Node {
            rank,
            square: square(device),
            kind,
            has_icon,
            name: &name,
            address: address.as_deref(),
            sizes: [NAME_SIZE, TEXT_SIZE].map(|size| text_size(size, ZOOM) / ZOOM),
            place,
            ground: self
                .options
                .theme
                .washed(label.map_or(&[], |label| &label.ground)),
            data: &data,
        });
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
            let mut data = Data::new();
            datum(&mut data, "vlan", Some(&number));
            datum(&mut data, "nom", Some(&name));
            datum(&mut data, "couleur", color.as_deref());
            let row = seen.len() as f64 - 1.0;
            self.ink.entry(&Entry {
                rank: seen.len(),
                text: &label,
                corner: Point::new(left.min.x, left.max.y + LEGEND_GAP + row * LEGEND_LINE),
                token: vlan.color.map_or(Token::Text, tint),
                data: &data,
            });
        }
        // Les VLAN sont les mêmes sur toutes les pages.
        if std::mem::replace(&mut self.seen.vlans, true) {
            return;
        }
        self.report.shown.vlans = seen.len();
        self.report.shown.numbers += seen.len();
        // Sans légende, c'est le plan qui les tait : aucun n'a le numéro d'un autre.
        let loss = if is_wanted { Loss::Vlan } else { Loss::VlanOff };
        self.report.add(loss, vlans.len() - seen.len());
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
