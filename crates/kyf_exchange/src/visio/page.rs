//! Une page de Visio, mise à plat : chaque forme à sa place sur le plan, avec ce que son maître lui donne. La suite est la même que pour
//! draw.io.

use super::names;
use super::shape::{Cells, Property, Shape, Sheet, Sort, Step, trace};
use crate::drawio::cells::{self, Area, Cell, Given};
use crate::drawio::shapes::{self, Look};
use crate::drawio::{ImportError, Reason, Report, text};
use crate::kyfrev::known_medium;
use crate::to_drawio::xml::Color;
use kyf_model::{Position, fold, one_line};
use kyf_scene::theme::Theme;
use std::collections::{HashMap, HashSet};

/// Unités du plan dans un pouce, l'unité de tout fichier Visio, quelle que soit celle qui s'affiche.
const INCH: f64 = 96.0;
/// Deux points plus proches n'en font qu'un, et un point plus proche d'un trait droit n'est pas un coude.
const FLAT: f64 = 0.5;
/// Ce que les maîtres peuvent recopier dans les formes de tout un fichier, en octets de texte et en pas de calcul.
pub const MAX_COPIED: usize = 64 * 1024 * 1024;
/// Ce que compte un point d'un tracé.
const POINT: usize = 16;
/// Octets de texte lus entre deux demandes d'arrêt.
const WATCHED: usize = 256 * 1024;
/// Ce que compte une forme, en plus de son texte.
const SHAPE: usize = 256;
/// Styles qui se suivent, au plus : ils peuvent tourner en rond.
const MAX_STYLES: usize = 16;

/// Un maître : ce que dit son nom, cherché une fois pour toutes ses copies, et ses formes.
#[derive(Default)]
pub struct Master {
    /// Son nom, comme on le lit. Vide s'il n'en a pas.
    name: String,
    look: Option<Look>,
    /// Un nuage : c'est l'étiquette de chaque copie qui dit lequel.
    is_cloud: bool,
    /// Le type dont il a exactement le nom, comme les maîtres que nous écrivons.
    kind: Option<&'static str>,
    sheet: Sheet,
    /// Le rang de chaque forme, par identifiant.
    ranks: HashMap<String, usize>,
}

impl Master {
    pub fn new(name: &str, sheet: Sheet) -> Self {
        let mut ranks = HashMap::with_capacity(sheet.shapes.len());
        for (rank, shape) in sheet.shapes.iter().enumerate() {
            ranks.entry(shape.id.clone()).or_insert(rank);
        }
        Self {
            name: if names::is_unnamed(name) {
                String::new()
            } else {
                names::shown(name)
            },
            look: names::look(name, ""),
            is_cloud: names::is_cloud(name),
            kind: exact_kind(name),
            sheet,
            ranks,
        }
    }

    fn part(&self, id: &str) -> Option<&Shape> {
        self.sheet.shapes.get(*self.ranks.get(id)?)
    }
}

/// Une feuille de style.
#[derive(Default)]
pub struct Style {
    pub cells: Cells,
    /// Celles dont elle vient, pour le trait et pour le fond.
    pub from: [Option<String>; 2],
}

/// Ce que tout le dessin partage.
#[derive(Default)]
pub struct Shared {
    pub masters: HashMap<String, Master>,
    pub styles: HashMap<String, Style>,
}

/// Passe du repère d'une forme à celui du plan.
#[derive(Clone, Copy)]
struct Frame {
    x: [f64; 3],
    y: [f64; 3],
}

impl Frame {
    /// Le repère d'une page. L'axe vertical de Visio monte, celui du plan descend.
    fn page(cells: &Cells) -> Self {
        let mut is_wrong = false;
        let mut number = |name: &str, usual: f64| cells.number(name, &mut is_wrong).unwrap_or(usual);
        // Un plan à l'échelle : ses formes ont leur taille réelle, la feuille celle du papier.
        let scale = number("PageScale", 1.0) / number("DrawingScale", 1.0);
        let scale = if (1e-6..=1e6).contains(&scale) { scale } else { 1.0 };
        let unit = scale * INCH;
        Self {
            x: [unit, 0.0, 0.0],
            y: [0.0, -unit, number("PageHeight", 11.0) * unit],
        }
    }

    fn at(&self, point: Position) -> Position {
        let place = |[a, b, c]: [f64; 3]| a * point.x + b * point.y + c;
        Position {
            x: place(self.x),
            y: place(self.y),
        }
    }

    /// Le repère d'une forme posée dans celui-ci, tournée et retournée autour de son point d'attache.
    fn inner(&self, pin: Position, attach: Position, angle: f64, flips: [bool; 2]) -> Self {
        let (sin, cos) = angle.sin_cos();
        let [across, up] = flips.map(|is_flipped| if is_flipped { -1.0 } else { 1.0 });
        let own = [[cos * across, -sin * up], [sin * across, cos * up]];
        let shift = own.map(|[a, b]| -(a * attach.x + b * attach.y));
        let shift = [shift[0] + pin.x, shift[1] + pin.y];
        let combine = |[a, b, c]: [f64; 3]| {
            [
                a * own[0][0] + b * own[1][0],
                a * own[0][1] + b * own[1][1],
                a * shift[0] + b * shift[1] + c,
            ]
        };
        Self {
            x: combine(self.x),
            y: combine(self.y),
        }
    }
}

/// Une forme mise à plat. Ce qu'elle tient du fichier est emprunté : recopié dans chaque forme, un long texte en ferait un immense.
struct Drawn<'a> {
    id: &'a str,
    parent: &'a str,
    is_line: bool,
    look: Look,
    name: String,
    area: Area,
    label: &'a str,
    style: String,
    ends: [Option<&'a str>; 2],
    points: [Option<Position>; 2],
    waypoints: Vec<Position>,
    /// Où est son texte le long d'un trait, de −1 à 1.
    along: f64,
    data: Vec<(&'static str, String)>,
    cited: Vec<String>,
    is_hidden: bool,
    /// Une image, un objet ou une plaque dans un groupe devenu équipement.
    is_label: bool,
    is_wrong: bool,
}

/// Une page mise à plat.
pub struct Flat<'a> {
    all: Vec<Drawn<'a>>,
    /// Ce qu'un groupe devenu équipement contient et que le schéma n'aura pas, et pourquoi.
    left: Vec<(Reason, Drawn<'a>)>,
    strangers: usize,
    /// Poignées collées à une forme : les branches d'un réseau dessiné en barre ou en anneau.
    handles: usize,
}

/// Ce que notre marque dit d'une forme.
#[derive(Clone, Copy, PartialEq)]
enum Ours {
    /// Rien : elle vient d'ailleurs, ou sa marque ne tient pas.
    No,
    /// Ses données parlent pour elle.
    Data,
    /// Un décor, qui répète ce que d'autres formes disent.
    Decor(&'static str),
}

/// Une forme, complétée par son maître.
#[derive(Clone, Copy)]
struct Seen<'a> {
    ours: Ours,
    own: &'a Shape,
    base: Option<&'a Shape>,
    shared: &'a Shared,
}

impl<'a> Seen<'a> {
    fn get(&self, name: &str) -> Option<&'a str> {
        let base = || self.base.and_then(|base| base.cells.get(name));
        self.own.cells.get(name).or_else(base)
    }

    fn number(&self, name: &str, is_wrong: &mut bool) -> Option<f64> {
        let own = self.own.cells.number(name, is_wrong);
        own.or_else(|| self.base?.cells.number(name, &mut false))
    }

    /// Une cellule que peut aussi donner une feuille de style. `side` : 0 pour le trait, 1 pour le fond.
    fn styled(&self, name: &str, side: usize) -> Option<&'a str> {
        if let Some(own) = self.get(name) {
            return Some(own);
        }
        let first = self.own.styles[side].as_ref();
        let mut next = first.or_else(|| self.base?.styles[side].as_ref());
        for _ in 0..MAX_STYLES {
            let style = self.shared.styles.get(next?)?;
            if let Some(own) = style.cells.get(name) {
                return Some(own);
            }
            next = style.from[side].as_ref();
        }
        None
    }

    fn text(&self) -> &'a str {
        let own = self.own.text.as_ref().or_else(|| self.base?.text.as_ref());
        own.map(|text| text.trim()).unwrap_or_default()
    }

    /// Une donnée, telle que son maître ou elle-même la porte.
    fn property(&self, key: &str) -> Option<&'a str> {
        let own = self.own.properties.iter().find(|own| own.key == key)?;
        own.value.as_deref()
    }

    /// Ce que son maître lui recopie, et ce que coûte de les réunir.
    fn copied(&self) -> usize {
        let routes = |shape: &Shape| if self.is_line() { shape.geometries.len() } else { 0 };
        let Some(base) = self.base else {
            return routes(self.own).saturating_pow(2);
        };
        let text = base.text.as_ref().filter(|_| self.own.text.is_none());
        let names = base
            .properties
            .iter()
            .map(|one| 1 + one.label.as_ref().map_or(0, String::len));
        let data = names.sum::<usize>().saturating_mul(1 + self.own.properties.len());
        let points = if self.is_line() { base.points() } else { 0 };
        let count = routes(self.own) + routes(base);
        let route = count.saturating_pow(2).saturating_add(points * POINT);
        route
            .saturating_add(data)
            .saturating_add(text.map_or(0, String::len))
    }

    fn is_line(&self) -> bool {
        self.get("BeginX").is_some() && self.get("EndX").is_some()
    }

    /// Vrai si l'on voit un cadre ou un fond.
    fn has_outline(&self) -> bool {
        let is_drawn = |name: &str, side: usize| self.styled(name, side).is_none_or(|pattern| pattern != "0");
        let has_geometry = self.own.has_geometry() || self.base.is_some_and(Shape::has_geometry);
        has_geometry && (is_drawn("LinePattern", 0) || is_drawn("FillPattern", 1))
    }
}

/// Met une page à plat. `page` : les réglages de sa feuille. `hidden` : ses calques cachés. `left` : ce qui reste de [`MAX_COPIED`].
/// `watch` : s'il rend faux, tout s'arrête.
///
/// # Errors
/// Ses maîtres recopient trop, ou l'arrêt est demandé.
pub fn flatten<'a>(
    sheet: &'a Sheet,
    page: &Cells,
    hidden: &HashSet<String>,
    shared: &'a Shared,
    left: &mut usize,
    watch: &mut dyn FnMut() -> bool,
) -> Result<Flat<'a>, ImportError> {
    let mut done = 0;
    let mut go_on = |shape: &Seen| {
        done += SHAPE + shape.text().len();
        if done < WATCHED {
            return Ok(());
        }
        done = 0;
        if watch() {
            Ok(())
        } else {
            Err(ImportError::Stopped)
        }
    };
    let shapes = &sheet.shapes;
    let mut ranks: HashMap<&str, usize> = HashMap::with_capacity(shapes.len());
    for (rank, shape) in shapes.iter().enumerate() {
        ranks.entry(&shape.id).or_insert(rank);
    }
    let bases = bases(shapes, shared);
    let taken = taken(sheet, &ranks);
    let ours: Vec<Ours> = (0..shapes.len())
        .map(|rank| ours(&shapes[rank], bases[rank].1.is_some(), taken[rank]))
        .collect();
    let seen = |rank: usize| Seen {
        ours: ours[rank],
        own: &shapes[rank],
        base: bases[rank].1,
        shared,
    };

    for rank in 0..shapes.len() {
        let one = seen(rank);
        go_on(&one)?;
        let copied = left.checked_sub(one.copied());
        *left = copied.ok_or(ImportError::TooComplex)?;
    }

    // Un morceau d'icône, venu du maître avec elle, n'est gardé que s'il porte un texte écrit sur cette page.
    let is_part = |rank: usize| shapes[rank].master_shape.is_some() && shapes[rank].master.is_none();
    let mut kept: Vec<bool> = (0..shapes.len())
        .map(|rank| {
            !is_part(rank)
                || shapes[rank]
                    .text
                    .as_ref()
                    .is_some_and(|text| !text.trim().is_empty())
        })
        .collect();
    let mut looks = Vec::with_capacity(shapes.len());
    for (rank, (master, _)) in bases.iter().enumerate() {
        let one = seen(rank);
        go_on(&one)?;
        looks.push(look(&one, *master, is_part(rank)));
    }

    // La forme gardée la plus proche, elle-même comprise.
    let kept_above = |kept: &[bool], mut rank: usize| loop {
        if kept[rank] {
            return Some(rank);
        }
        rank = shapes[rank].parent?;
    };
    let mut glued = HashSet::new();
    let mut cables: HashMap<&str, [Option<usize>; 2]> = HashMap::new();
    for glue in &sheet.glues {
        let Some(side) = glue.side else { continue };
        let to = ranks.get(glue.to.as_str());
        let to = to.and_then(|rank| kept_above(&kept, *rank));
        glued.extend(to);
        let own = &mut cables.entry(&glue.line).or_default()[side];
        *own = own.or(to);
    }
    let lines: Vec<bool> = (0..shapes.len())
        .map(|rank| seen(rank).is_line() && !is_part(rank))
        .collect();
    let has_text = |rank: usize| !seen(rank).text().is_empty();
    let told = draw_groups(shapes, &glued, (&lines, &cables), has_text, &mut looks, &mut kept);

    let mut ends: HashMap<&str, [Option<&str>; 2]> = HashMap::new();
    let mut handles = 0;
    for glue in &sheet.glues {
        let Some(side) = glue.side else {
            handles += 1;
            continue;
        };
        let to = ranks
            .get(glue.to.as_str())
            .and_then(|rank| kept_above(&kept, *rank));
        let own = &mut ends.entry(&glue.line).or_default()[side];
        if own.is_none() {
            *own = to.map(|rank| shapes[rank].id.as_str());
        }
    }

    let mut frames: Vec<Frame> = Vec::with_capacity(shapes.len());
    let (mut all, mut left) = (Vec::new(), Vec::new());
    let mut hides: Vec<bool> = Vec::with_capacity(shapes.len());
    for (rank, shape) in shapes.iter().enumerate() {
        let one = seen(rank);
        go_on(&one)?;
        let outer = shape
            .parent
            .map_or_else(|| Frame::page(page), |parent| frames[parent]);
        let mut is_wrong = false;
        let (frame, size) = frame(&one, &outer, &mut is_wrong);
        frames.push(frame);
        let is_inside = shape.parent.is_some_and(|parent| hides[parent]);
        hides.push(is_inside || is_hidden(one.get("LayerMember"), hidden));
        if !kept[rank] && !matches!(told[rank], Told::Left(_)) {
            continue;
        }
        let is_line = lines[rank] && kept[rank];
        let parent = shape.parent.and_then(|parent| kept_above(&kept, parent));
        let mut drawn = Drawn {
            id: &shape.id,
            parent: parent.map_or("", |parent| &shapes[parent].id),
            is_line,
            look: looks[rank],
            name: shown_name(shape, bases[rank].0, looks[rank]),
            area: Area::default(),
            label: one.text(),
            style: String::new(),
            ends: [None, None],
            points: [None; 2],
            waypoints: Vec::new(),
            along: 0.0,
            data: Vec::new(),
            cited: Vec::new(),
            is_hidden: hides[rank],
            is_label: told[rank] == Told::Label,
            is_wrong: false,
        };
        if is_line {
            drawn.ends = ends.remove(shape.id.as_str()).unwrap_or_default();
            draw_line(&one, &outer, &frame, size, &mut drawn, &mut is_wrong);
        } else {
            drawn.area = bounds(&frame, size);
        }
        drawn.is_wrong = is_wrong;
        read_data(&one, &mut drawn);
        match told[rank] {
            Told::Left(reason) => left.push((reason, drawn)),
            Told::No | Told::Label => all.push(drawn),
        }
    }
    Ok(Flat {
        all,
        left,
        strangers: sheet.strangers,
        handles,
    })
}

/// Les formes où quelque chose est collé, et les groupes où elles sont.
fn taken(sheet: &Sheet, ranks: &HashMap<&str, usize>) -> Vec<bool> {
    let mut taken = vec![false; sheet.shapes.len()];
    for glue in &sheet.glues {
        let mut next = ranks.get(glue.to.as_str()).copied();
        while let Some(rank) = next.filter(|rank| !taken[*rank]) {
            taken[rank] = true;
            next = sheet.shapes[rank].parent;
        }
    }
    taken
}

/// Lit notre marque. Quelqu'un a pu la copier ou la changer dans Visio : un décor n'est cru que s'il ressemble à ceux que nous écrivons,
/// car il ne se lit pas.
fn ours(shape: &Shape, has_base: bool, is_taken: bool) -> Ours {
    let Some(mark) = shape.mark.as_deref() else {
        return Ours::No;
    };
    if mark == "1" {
        return Ours::Data;
    }
    let Some(decor) = DECORS.iter().find(|decor| **decor == mark) else {
        return Ours::No;
    };
    let is_line = shape.cells.get("BeginX").is_some() && shape.cells.get("EndX").is_some();
    let has_data = shape
        .properties
        .iter()
        .any(|own| OURS.contains(&own.key.as_str()));
    let is_plain = !has_base && shape.master.is_none() && !is_taken && !has_data && shape.sort == Sort::Shape;
    if is_plain && is_line == (*decor == "brin") {
        Ours::Decor(decor)
    } else {
        Ours::No
    }
}

/// Le type qui a exactement ce nom, avec ou sans le numéro qui distingue deux tailles.
fn exact_kind(name: &str) -> Option<&'static str> {
    let is_rank = |end: &str| !end.is_empty() && end.bytes().all(|byte| byte.is_ascii_digit());
    let short = name.rsplit_once(' ').filter(|(_, end)| is_rank(end));
    let find = |name: &str| kyf_catalog::all().iter().find(|kind| kind.name == name);
    let kind = find(name).or_else(|| find(short?.0))?;
    Some(kind.key)
}

/// Le maître de chaque forme, et la forme du maître dont elle vient.
fn bases<'a>(shapes: &[Shape], shared: &'a Shared) -> Vec<(Option<&'a Master>, Option<&'a Shape>)> {
    let mut found: Vec<(Option<&Master>, Option<&'a Master>, Option<&'a Shape>)> =
        Vec::with_capacity(shapes.len());
    for shape in shapes {
        if let Some(master) = shape.master.as_ref().and_then(|id| shared.masters.get(id)) {
            found.push((Some(master), Some(master), master.sheet.shapes.first()));
            continue;
        }
        // Un morceau vient du maître de son groupe.
        let master = shape.parent.and_then(|parent| found[parent].0);
        let base = master.zip(shape.master_shape.as_deref());
        found.push((master, None, base.and_then(|(master, id)| master.part(id))));
    }
    found.into_iter().map(|(_, own, base)| (own, base)).collect()
}

/// Ce qu'est une forme.
fn look(shape: &Seen, master: Option<&Master>, is_part: bool) -> Look {
    if is_part {
        // Gardée pour son texte seul.
        return Look::Text;
    }
    if shape.own.sort == Sort::Object {
        return Look::Object;
    }
    if let Ours::Decor(_) = shape.ours {
        return Look::Text;
    }
    if shape.ours == Ours::Data {
        // Une forme sans type est une ligne de la légende. Un type inconnu, ou le type d'une forme à maître, se lit plus bas.
        match (shape.property("type"), master) {
            (None, None) => return Look::Text,
            (Some(given), _) => {
                if let Some(kind) = kyf_catalog::find(given) {
                    // Le maître dit un autre type : l'un des deux a été changé, c'est à l'utilisateur de choisir.
                    let drawn = master.and_then(|master| {
                        master.kind.or(match master.look {
                            Some(Look::Device(kind, _)) => kind,
                            _ => None,
                        })
                    });
                    let is_unsure = drawn.is_some_and(|drawn| drawn != kind.key);
                    return Look::Device(Some(kind.key), is_unsure);
                }
            }
            _ => {}
        }
    }
    let label = shape.text();
    let role = shape
        .own
        .structure
        .as_ref()
        .or_else(|| shape.base?.structure.as_ref());
    if role.is_some_and(|role| role == "Container" || role == "List") {
        return Look::Frame(false);
    }
    // Une icône détachée de son maître garde souvent son nom : le type est alors à confirmer.
    let named = match master {
        Some(master) if master.is_cloud => Some(shapes::cloud(label)),
        Some(master) => master.look,
        None => names::look(&shape.own.name, label).map(|look| match look {
            Look::Device(kind, _) => Look::Device(kind, true),
            look => look,
        }),
    };
    if let Some(look) = named {
        return look;
    }
    match shape.own.sort {
        Sort::Picture => Look::Picture,
        Sort::Group if master.is_none() => Look::Frame(label.is_empty()),
        // L'icône d'un maître inconnu est un groupe : son dessin est dans ses morceaux.
        Sort::Group => Look::Drawing,
        _ if !label.is_empty() && !shape.has_outline() => Look::Text,
        _ => Look::Drawing,
    }
}

/// Le groupe le plus proche qui contient ces deux formes. Un parent est toujours avant ce qu'il contient.
fn common_group(shapes: &[Shape], [a, b]: [usize; 2]) -> Option<usize> {
    let (mut a, mut b) = (shapes[a].parent?, shapes[b].parent?);
    while a != b {
        if a > b {
            a = shapes[a].parent?;
        } else {
            b = shapes[b].parent?;
        }
    }
    Some(a)
}

/// Ce que devient une forme rangée dans un groupe devenu équipement.
#[derive(Clone, Copy, PartialEq)]
enum Told {
    /// Elle n'est pas dans un tel groupe, ou se lit comme ailleurs.
    No,
    /// Laissée, pour cette raison.
    Left(Reason),
    /// Elle se lit comme ailleurs, sans être un équipement, et son texte peut nommer celui où elle est.
    Label,
}

/// Un groupe fait à la main où un câble est collé, sans équipement connu dedans ni câble entre deux formes qui ont un nom : c'est lui
/// l'équipement. Il devient une forme simple, et n'en restent que les textes et les câbles qui en sortent. `lines` : les traits, et où
/// mènent ceux qui sont collés.
fn draw_groups(
    shapes: &[Shape],
    glued: &HashSet<usize>,
    (lines, cables): (&[bool], &HashMap<&str, [Option<usize>; 2]>),
    has_text: impl Fn(usize) -> bool,
    looks: &mut [Look],
    kept: &mut [bool],
) -> Vec<Told> {
    /// Ce qui est vrai d'une forme l'est de tous les groupes où elle est.
    fn spread(shapes: &[Shape], mut own: Vec<bool>) -> Vec<bool> {
        for rank in (0..shapes.len()).rev() {
            if let Some(parent) = shapes[rank].parent.filter(|_| own[rank]) {
                own[parent] = true;
            }
        }
        own
    }
    // Où mène un câble collé à deux formes.
    let cable = |rank: usize| {
        let ends = cables.get(shapes[rank].id.as_str()).filter(|_| lines[rank])?;
        ends[0].zip(ends[1]).filter(|(a, b)| a != b)
    };
    let is_device = |rank: usize| kept[rank] && matches!(looks[rank], Look::Device(..));
    let ranks = 0..shapes.len();
    let named = ranks
        .clone()
        .map(|rank| is_device(rank) || (kept[rank] && !lines[rank] && has_text(rank)));
    let is_named = spread(shapes, named.collect());
    let mut has_device: Vec<bool> = ranks.clone().map(is_device).collect();
    for (a, b) in ranks.clone().filter_map(cable) {
        // Sans nom aux deux bouts, ce câble est un trait d'une icône.
        if is_named[a]
            && is_named[b]
            && let Some(group) = common_group(shapes, [a, b])
        {
            has_device[group] = true;
        }
    }
    let has_device = spread(shapes, has_device);
    // L'équipement que devient le groupe où est chaque forme.
    let mut drawn: Vec<Option<usize>> = vec![None; shapes.len()];
    for rank in ranks.clone() {
        drawn[rank] = shapes[rank].parent.and_then(|parent| drawn[parent]);
        if drawn[rank].is_none()
            && matches!(looks[rank], Look::Frame(_))
            && shapes[rank].sort == Sort::Group
            && shapes[rank].master.is_none()
            && glued.contains(&rank)
            && !has_device[rank]
        {
            drawn[rank] = Some(rank);
        }
    }
    let mut told = vec![Told::No; shapes.len()];
    for rank in ranks {
        // Un morceau d'icône ne se compte pas.
        if !kept[rank] {
            continue;
        }
        if let Some((a, b)) = cable(rank) {
            // Un trait entre deux morceaux du même équipement, même resté sur la page.
            if drawn[a].is_some() && drawn[a] == drawn[b] {
                (kept[rank], told[rank]) = (false, Told::Left(Reason::Drawing));
            }
        } else if drawn[rank] == Some(rank) {
            looks[rank] = Look::Drawing;
        } else if drawn[rank].is_some() {
            let text = shapes[rank].text.as_ref();
            let has_text = text.is_some_and(|text| !text.trim().is_empty());
            told[rank] = match looks[rank] {
                _ if lines[rank] && cables.contains_key(shapes[rank].id.as_str()) => {
                    Told::Left(Reason::LooseCable)
                }
                Look::Object | Look::Picture if !lines[rank] => Told::Label,
                _ if lines[rank] || !has_text => Told::Left(Reason::Drawing),
                Look::Drawing => Told::Label,
                _ => Told::No,
            };
            match told[rank] {
                Told::Left(_) => kept[rank] = false,
                Told::No => looks[rank] = Look::Text,
                Told::Label => {}
            }
        }
    }
    told
}

/// Le repère d'une forme, et sa taille.
fn frame(shape: &Seen, outer: &Frame, is_wrong: &mut bool) -> (Frame, [f64; 2]) {
    let mut number = |name: &str| shape.number(name, is_wrong);
    let size = ["Width", "Height"].map(|name| number(name).unwrap_or_default());
    let attach = Position {
        x: number("LocPinX").unwrap_or(size[0] / 2.0),
        y: number("LocPinY").unwrap_or(size[1] / 2.0),
    };
    let pin = Position {
        x: number("PinX").unwrap_or_default(),
        y: number("PinY").unwrap_or_default(),
    };
    let angle = number("Angle").unwrap_or_default();
    let flips = ["FlipX", "FlipY"].map(|name| shape.get(name) == Some("1"));
    (outer.inner(pin, attach, angle, flips), size)
}

/// Le rectangle droit qui entoure une forme, même tournée.
fn bounds(frame: &Frame, [width, height]: [f64; 2]) -> Area {
    let corners = [(0.0, 0.0), (width, 0.0), (0.0, height), (width, height)];
    let corners = corners.map(|(x, y)| frame.at(Position { x, y }));
    let least = |values: [f64; 4]| values.into_iter().fold(f64::INFINITY, f64::min);
    let most = |values: [f64; 4]| values.into_iter().fold(f64::NEG_INFINITY, f64::max);
    let (xs, ys) = (corners.map(|one| one.x), corners.map(|one| one.y));
    let corner = Position {
        x: least(xs),
        y: least(ys),
    };
    Area {
        corner,
        width: most(xs) - corner.x,
        height: most(ys) - corner.y,
    }
}

fn is_hidden(member: Option<&str>, hidden: &HashSet<String>) -> bool {
    // Une forme sur plusieurs calques se voit si l'un d'eux se voit.
    let mut layers = member
        .unwrap_or_default()
        .split(';')
        .map(str::trim)
        .filter(|layer| !layer.is_empty());
    let first = layers.next();
    first.is_some_and(|first| hidden.contains(first) && layers.all(|layer| hidden.contains(layer)))
}

fn shown_name(shape: &Shape, master: Option<&Master>, look: Look) -> String {
    match master {
        Some(master) if !master.name.is_empty() => return master.name.clone(),
        None if !names::is_unnamed(&shape.name) => return names::shown(&shape.name),
        _ => {}
    }
    let name = match (look, shape.sort) {
        (Look::Picture, _) => "image",
        (_, Sort::Group) => "groupe",
        _ => "forme",
    };
    name.to_owned()
}

/// Le tracé d'un trait, ses bouts, et la place de son texte.
fn draw_line(
    shape: &Seen,
    outer: &Frame,
    frame: &Frame,
    size: [f64; 2],
    drawn: &mut Drawn,
    is_wrong: &mut bool,
) {
    let mut end = |x: &str, y: &str| {
        let (x, y) = (shape.number(x, is_wrong)?, shape.number(y, is_wrong)?);
        Some(outer.at(Position { x, y }))
    };
    drawn.points = [end("BeginX", "BeginY"), end("EndX", "EndY")];
    let steps = trace(shape.own, shape.base, size);
    // Un second départ commence un autre trait.
    let first = steps.iter().skip(1).position(|(step, _)| *step == Step::Move);
    let steps = &steps[..first.map_or(steps.len(), |at| at + 1)];
    let has = |step: Step| steps.iter().any(|(own, _)| *own == step);
    let is_curved =
        has(Step::Curve) || shape.get("ConLineRouteExt") == Some("2") || (has(Step::Arc) && !has(Step::Line));
    let mut route: Vec<Position> = steps.iter().map(|(_, point)| frame.at(*point)).collect();
    if let [Some(from), Some(to)] = drawn.points {
        // Les bouts sont sûrs, même quand le tracé enregistré ne les suit plus.
        match route.as_mut_slice() {
            [first, .., last] => (*first, *last) = (from, to),
            _ => route = vec![from, to],
        }
    }
    let route = without_flat(route);
    let is_square =
        |two: &[Position]| (two[0].x - two[1].x).abs() < FLAT || (two[0].y - two[1].y).abs() < FLAT;
    let is_angled = !is_curved && route.len() > 2 && route.windows(2).all(is_square);
    let dash = match shape.styled("LinePattern", 0).unwrap_or("1") {
        "3" | "10" | "17" => 2,
        "0" | "1" => 0,
        pattern => usize::from(pattern.parse::<u8>().is_ok()),
    };
    let has_arrow = ["BeginArrow", "EndArrow"].into_iter().any(|name| {
        shape
            .styled(name, 0)
            .is_some_and(|arrow| arrow != "0" && arrow != "Themed")
    });
    // Un câble de kyfTopo dit sa forme, même si son tracé est droit ; tout autre tiret y est celui de son support.
    let is_ours = shape.ours != Ours::No;
    let is_angled = if is_ours {
        shape.get("ShapeRouteStyle") == Some("1")
    } else {
        is_angled
    };
    let dash = if is_ours && !["2", "3"].contains(&shape.get("LinePattern").unwrap_or("1")) {
        0
    } else {
        dash
    };
    let shape_rank = if is_curved { 2 } else { usize::from(is_angled) };
    let color = shape.own.cells.get("LineColor");
    let usual = shape.base.and_then(|base| base.cells.get("LineColor"));
    let has_color = if shape.ours == Ours::Data {
        color.is_some_and(|own| !is_medium_color(shape.property("support"), own))
    } else {
        color.is_some_and(|own| !["Themed", "0", "#000000"].contains(&own) && Some(own) != usual)
    };
    // Les mots de draw.io, que lit la suite.
    drawn.style = [
        ["", "edgeStyle=orthogonalEdgeStyle;", "curved=1;"][shape_rank],
        ["", "dashed=1;", "dashed=1;dashPattern=1 3;"][dash],
        if has_arrow {
            "endArrow=classic;"
        } else {
            "endArrow=none;"
        },
        if has_color { "strokeColor=other;" } else { "" },
    ]
    .concat();
    if let (Some(x), Some(y)) = (
        shape.number("TxtPinX", &mut false),
        shape.number("TxtPinY", &mut false),
    ) {
        drawn.along = along(&route, frame.at(Position { x, y }));
    }
    if let [_, inner @ .., _] = route.as_slice() {
        drawn.waypoints = inner.to_vec();
    }
}

fn distance(a: Position, b: Position) -> f64 {
    (a.x - b.x).hypot(a.y - b.y)
}

/// L'endroit de `a`–`b` le plus proche d'un point, de 0 à 1, et à quelle distance.
fn nearest(a: Position, b: Position, to: Position) -> (f64, f64) {
    let length = distance(a, b);
    let dot = (to.x - a.x) * (b.x - a.x) + (to.y - a.y) * (b.y - a.y);
    let share = if length > 0.0 {
        (dot / (length * length)).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let point = Position {
        x: a.x + (b.x - a.x) * share,
        y: a.y + (b.y - a.y) * share,
    };
    (share, distance(point, to))
}

/// Un tracé sans ses points inutiles : ceux qui se répètent, et ceux d'un trait droit, comme les ponts des croisements.
fn without_flat(route: Vec<Position>) -> Vec<Position> {
    let mut kept: Vec<Position> = Vec::with_capacity(route.len());
    let count = route.len();
    for (rank, point) in route.into_iter().enumerate() {
        while let [.., before, last] = kept.as_slice() {
            let is_flat = nearest(*before, point, *last).1 < FLAT;
            if !is_flat {
                break;
            }
            kept.pop();
        }
        let is_same = kept.last().is_some_and(|last| distance(*last, point) < FLAT);
        if is_same && kept.len() > 1 && rank + 1 == count {
            kept.pop();
        }
        if !is_same || kept.is_empty() || rank + 1 == count {
            kept.push(point);
        }
    }
    kept
}

/// Où est un point le long d'un tracé, de −1 au départ à 1 à l'arrivée. Zéro s'il n'est pas nettement plus près d'un bout : Visio pose
/// un texte au milieu de son tracé, qui n'est pas toujours celui de sa longueur.
fn along(route: &[Position], to: Position) -> f64 {
    let (mut length, mut best, mut at) = (0.0, f64::INFINITY, 0.0);
    for two in route.windows(2) {
        let own = distance(two[0], two[1]);
        let (share, gap) = nearest(two[0], two[1], to);
        if gap < best {
            (best, at) = (gap, length + share * own);
        }
        length += own;
    }
    let place = if length > 0.0 {
        at / length * 2.0 - 1.0
    } else {
        0.0
    };
    if place.abs() > 0.5 { place } else { 0.0 }
}

/// Les données que kyfTopo écrit pour se relire, les mêmes que dans draw.io.
const OURS: [&str; 13] = [
    "type", "nom", "ip", "support", "portA", "portB", "vlanA", "vlanB", "debit", "vlan", "couleur", "genre",
    "statut",
];

/// Les décors que kyfTopo écrit.
const DECORS: [&str; 9] = [
    "fond",
    "etiquette",
    "cercle",
    "brin",
    "renvoi",
    "zone",
    "titre",
    "note",
    "signe",
];

/// Vrai si un câble de ce support a cette couleur, dans l'un de nos thèmes.
fn is_medium_color(support: Option<&str>, color: &str) -> bool {
    let medium = support.and_then(known_medium).unwrap_or_default();
    let token = kyf_layout::medium_stroke(Some(medium)).token;
    let themes = [Theme::Light, Theme::Dark, Theme::Contrast];
    let mut usual = themes.iter().map(|theme| Color(theme.color(token)).to_string());
    usual.any(|usual| usual.eq_ignore_ascii_case(color))
}

/// Le masque de sous-réseau d'une adresse, en nombre de bits : 24 pour 255.255.255.0.
fn prefix(mask: &str) -> Option<u32> {
    let mask = u32::from(mask.trim().parse::<std::net::Ipv4Addr>().ok()?);
    (mask.leading_ones() + mask.trailing_zeros() == 32 && mask != 0).then(|| mask.leading_ones())
}

/// Les données de forme : l'adresse et le nom sont repris s'ils se lisent, les autres sont citées par leur nom.
fn read_data(shape: &Seen, drawn: &mut Drawn) {
    // Nos données, chacune une fois : ce qui a été ajouté dans Visio se lit et se compte comme ailleurs.
    let mut known: Vec<&Property> = Vec::new();
    match shape.ours {
        Ours::No => {}
        Ours::Data => {
            for name in OURS {
                let own = shape.own.properties.iter().find(|own| own.key == name);
                if let Some((own, value)) = own.and_then(|own| Some((own, own.value.clone()?))) {
                    known.push(own);
                    drawn.data.push((name, value));
                }
            }
        }
        Ours::Decor(decor) => drawn.data.push(("decor", decor.to_owned())),
    }
    let is_ours = shape.ours != Ours::No;
    let bases = shape
        .base
        .map(|base| base.properties.as_slice())
        .unwrap_or_default();
    let label = |own: &Property| {
        let base = || bases.iter().find(|base| base.key == own.key)?.label.clone();
        let label = own.label.clone().or_else(base).map(|label| one_line(&label));
        label
            .filter(|label| !label.is_empty())
            .unwrap_or_else(|| own.key.clone())
    };
    // Une donnée que le maître remplit n'est pas de l'auteur du dessin.
    let filled: Vec<(&Property, String, &str)> = shape
        .own
        .properties
        .iter()
        .filter(|own| !known.iter().any(|known| std::ptr::eq(*known, *own)))
        .filter_map(|own| {
            let value = own.value.as_deref().filter(|value| !value.trim().is_empty())?;
            let is_usual = bases
                .iter()
                .any(|base| base.key == own.key && base.value.as_deref() == Some(value));
            (!is_usual).then(|| (own, label(own), value))
        })
        .collect();
    let is_called = |(own, label, _): &(&Property, String, &str), names: &[&str]| {
        let plain =
            |text: &str| -> String { fold(text).chars().filter(|one| one.is_alphanumeric()).collect() };
        names.contains(&plain(&own.key).as_str()) || names.contains(&plain(label).as_str())
    };
    let find = |names: &[&str]| filled.iter().position(|one| is_called(one, names));
    let mut taken = Vec::new();
    if !drawn.is_line
        && !is_ours
        && let Some(at) = find(&["ipaddress", "ip", "adresseip", "managementip"])
    {
        let (rest, address) = text::split_address(&one_line(filled[at].2));
        if let Some(address) = address.filter(|_| rest.is_empty()) {
            taken.push(at);
            let mask =
                find(&["subnetmask", "masque", "masquedesousreseau"]).filter(|_| !address.contains('/'));
            let bits = mask.and_then(|mask| Some((mask, prefix(filled[mask].2)?)));
            let address = match bits {
                Some((mask, bits)) => {
                    taken.push(mask);
                    format!("{address}/{bits}")
                }
                None => address,
            };
            drawn.data.push(("ip_address", address));
        }
    }
    // Le nom ne sert que sans étiquette, ou s'il la répète.
    if !drawn.is_line
        && !is_ours
        && let Some(at) = find(&["networkname", "hostname", "nomreseau", "nomdhote"])
    {
        let name = one_line(filled[at].2);
        if drawn.label.is_empty() || one_line(drawn.label) == name {
            taken.push(at);
            drawn.data.push(("hostname", name));
        }
    }
    let left = filled
        .into_iter()
        .enumerate()
        .filter(|(at, _)| !taken.contains(at));
    drawn.cited = left.map(|(_, (_, label, _))| label).collect();
    if shape.own.links > 0 {
        // Son adresse n'est pas gardée.
        drawn.data.push(("link", "x".to_owned()));
    }
}

impl Drawn<'_> {
    fn cell(&self) -> Cell<'_> {
        let sort = if self.is_line {
            cells::Sort::Edge
        } else {
            cells::Sort::Vertex
        };
        let given = Given {
            look: self.look,
            name: &self.name,
            data: &self.cited,
            is_label: self.is_label,
        };
        let data = self.data.iter().map(|(key, value)| (*key, value.as_str()));
        let mut cell = Cell::given(self.id, self.parent, sort, self.area, given);
        cell.label = self.label;
        cell.style = cells::Style(&self.style);
        cell.ends = self.ends;
        cell.points = self.points;
        cell.waypoints.clone_from(&self.waypoints);
        if self.is_line {
            (cell.x, cell.is_relative) = (self.along, true);
        }
        cell.is_visible = !self.is_hidden;
        cell.data = data.collect();
        cell.is_wrong = self.is_wrong;
        cell
    }
}

impl Flat<'_> {
    /// Les cellules que lit la suite, commune à draw.io.
    pub fn cells(&self) -> cells::Cells<'_> {
        cells::Cells::new(self.all.iter().map(Drawn::cell).collect(), self.strangers)
    }

    /// Compte ce que ces cellules ne disent pas.
    pub fn tell(&self, report: &mut Report) {
        report.add_count(Reason::CableToDrawing, self.handles);
        for (reason, drawn) in &self.left {
            let (reason, area) = (
                if drawn.is_hidden { Reason::Hidden } else { *reason },
                Some(drawn.area),
            );
            report.add(reason, || one_line(drawn.label), None, area);
            if !drawn.is_hidden {
                report.add_data(&drawn.cell(), &[], area);
            }
        }
    }
}
