//! Nos icônes, du SVG aux tracés de Visio : chacune reste un dessin net à toute taille, sans image. Ce n'est pas un lecteur de SVG : il ne
//! connaît que ce qu'emploie le catalogue, et rend `None` pour le reste.

use kyf_scene::Point;
use roxmltree::Node;

/// Le côté du carré où chaque icône est dessinée.
const SIDE: f64 = 64.0;
/// Pour faire un quart de tour avec une courbe.
const QUARTER: f64 = 0.552_284_75;

/// Un pas d'un tracé. Les points vont de 0 à 1 dans le carré, l'axe vertical montant.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Move(Point),
    Line(Point),
    /// Ses deux points de contrôle, puis son arrivée.
    Curve([Point; 3]),
}

impl Step {
    /// Où il arrive.
    fn end(&self) -> Point {
        match self {
            Self::Move(point) | Self::Line(point) | Self::Curve([_, _, point]) => *point,
        }
    }
}

/// Une couleur `rrggbb`, et ce qu'elle laisse voir, de 0 à 1.
#[derive(Clone, Debug, PartialEq)]
pub struct Paint {
    pub color: String,
    pub clear: f64,
}

/// Un morceau d'icône.
#[derive(Clone, Debug)]
pub struct Piece {
    pub steps: Vec<Step>,
    pub fill: Option<Paint>,
    pub line: Option<Paint>,
    /// L'épaisseur de son trait, en part du carré.
    pub width: f64,
    pub is_dashed: bool,
}

/// Les morceaux d'une icône, du fond vers l'avant.
pub fn pieces(svg: &str) -> Option<Vec<Piece>> {
    let xml = roxmltree::Document::parse(svg).ok()?;
    let nodes = xml.root_element().descendants().skip(1).filter(Node::is_element);
    let is_drawn = |node: &Node| {
        let is_paint =
            |node: Node| ["defs", "g"].contains(&node.tag_name().name()) && !node.has_tag_name("g");
        !node.has_tag_name("g") && !node.has_tag_name("defs") && !node.ancestors().any(is_paint)
    };
    nodes.filter(is_drawn).map(piece).collect()
}

/// Un attribut de cet élément, ou du groupe où il est.
fn style<'a>(node: Node<'a, '_>, name: &str) -> Option<&'a str> {
    node.ancestors().find_map(|node| node.attribute(name))
}

fn number(node: Node, name: &str) -> Option<f64> {
    node.attribute(name).map_or(Some(0.0), |text| text.parse().ok())
}

fn paint(node: Node, name: &str, usual: Option<&str>) -> Option<Option<Paint>> {
    let Some(value) = style(node, name).or(usual) else {
        return Some(None);
    };
    if value == "none" {
        return Some(None);
    }
    let opacity =
        style(node, &format!("{name}-opacity")).map_or(Some(1.0), |text| text.parse::<f64>().ok())?;
    let color = match value.strip_prefix("url(#") {
        Some(id) => mean(node, id.strip_suffix(')')?)?,
        None => value.strip_prefix('#')?.to_owned(),
    };
    let color = if color == "fff" {
        "ffffff".to_owned()
    } else {
        color
    };
    let is_color = color.len() == 6 && color.bytes().all(|byte| byte.is_ascii_hexdigit());
    let clear = 1.0 - opacity;
    is_color.then_some(Some(Paint { color, clear }))
}

/// Un dégradé devient sa couleur moyenne.
fn mean(node: Node, id: &str) -> Option<String> {
    let gradient = node
        .document()
        .descendants()
        .find(|node| node.attribute("id") == Some(id))?;
    let stops: Vec<u32> = gradient
        .children()
        .filter_map(|stop| u32::from_str_radix(stop.attribute("stop-color")?.strip_prefix('#')?, 16).ok())
        .collect();
    let count = u32::try_from(stops.len()).ok().filter(|count| *count > 0)?;
    let part = |shift: u32| stops.iter().map(|stop| stop >> shift & 0xff).sum::<u32>() / count;
    Some(format!("{:02x}{:02x}{:02x}", part(16), part(8), part(0)))
}

/// Ce que son groupe déplace et agrandit : « translate(22 31) scale(0.58) ».
fn placed(node: Node) -> Option<(Point, f64)> {
    let Some(text) = style(node, "transform") else {
        return Some((Point::default(), 1.0));
    };
    let inside = |name: &str| text.split_once(name)?.1.split_once(')').map(|(inside, _)| inside);
    let (x, y) = inside("translate(")?.split_once(' ')?;
    let scale = inside("scale(").map_or(Some(1.0), |text| text.parse().ok())?;
    Some((Point::new(x.parse().ok()?, y.parse().ok()?), scale))
}

fn piece(node: Node) -> Option<Piece> {
    let steps = match node.tag_name().name() {
        "polygon" => {
            let numbers = numbers(node.attribute("points")?)?;
            let points = numbers.as_chunks().0.iter().map(|[x, y]| Point::new(*x, *y));
            closed(points.collect())
        }
        "rect" => {
            let [x, y, width, height] = ["x", "y", "width", "height"].map(|name| number(node, name));
            let corner = number(node, "rx")?;
            rounded(Point::new(x?, y?), [width?, height?], [corner, corner])
        }
        "circle" | "ellipse" => {
            let radii = if node.has_tag_name("circle") {
                [number(node, "r")?; 2]
            } else {
                [number(node, "rx")?, number(node, "ry")?]
            };
            let corner = Point::new(number(node, "cx")? - radii[0], number(node, "cy")? - radii[1]);
            rounded(corner, radii.map(|radius| 2.0 * radius), radii)
        }
        "line" => vec![
            Step::Move(Point::new(number(node, "x1")?, number(node, "y1")?)),
            Step::Line(Point::new(number(node, "x2")?, number(node, "y2")?)),
        ],
        "path" => path(node.attribute("d")?)?,
        _ => return None,
    };
    let (shift, scale) = placed(node)?;
    let place = |point: Point| {
        let point = Point::new(point.x * scale + shift.x, point.y * scale + shift.y);
        Point::new(point.x / SIDE, 1.0 - point.y / SIDE)
    };
    let steps = steps.into_iter().map(|step| match step {
        Step::Move(point) => Step::Move(place(point)),
        Step::Line(point) => Step::Line(place(point)),
        Step::Curve(points) => Step::Curve(points.map(place)),
    });
    let mut steps: Vec<Step> = steps.collect();
    let is_line = node.has_tag_name("line");
    let width = style(node, "stroke-width").map_or(Some(1.0), |text| text.parse::<f64>().ok())?;
    let fill = paint(node, "fill", Some("#000000"))?.filter(|_| !is_line);
    let line = paint(node, "stroke", None)?;
    if fill.is_some() && line.is_none() {
        close(&mut steps);
    }
    Some(Piece {
        steps,
        fill,
        line,
        width: width * scale / SIDE,
        is_dashed: style(node, "stroke-dasharray").is_some(),
    })
}

/// Ferme le dernier contour : Visio ne remplit pas un tracé ouvert, un SVG oui.
fn close(steps: &mut Vec<Step>) {
    let start = steps.iter().rev().find_map(|step| match step {
        Step::Move(point) => Some(*point),
        _ => None,
    });
    let end = steps.last().map(Step::end);
    if let Some(start) = start.filter(|start| end != Some(*start)) {
        steps.push(Step::Line(start));
    }
}

/// Un contour fermé.
fn closed(points: Vec<Point>) -> Vec<Step> {
    let Some(first) = points.first().copied() else {
        return Vec::new();
    };
    let lines = points.into_iter().skip(1).chain([first]).map(Step::Line);
    [Step::Move(first)].into_iter().chain(lines).collect()
}

/// Un rectangle aux coins ronds ; une ellipse quand ils se touchent.
fn rounded(corner: Point, [width, height]: [f64; 2], [x, y]: [f64; 2]) -> Vec<Step> {
    let (x, y) = (x.min(width / 2.0), y.min(height / 2.0));
    let (left, top) = (corner.x, corner.y);
    let (right, bottom) = (left + width, top + height);
    if x <= 0.0 || y <= 0.0 {
        let points = [(left, top), (right, top), (right, bottom), (left, bottom)];
        return closed(points.map(|(x, y)| Point::new(x, y)).to_vec());
    }
    let start = Point::new(left + x, top);
    let mut steps = vec![Step::Move(start)];
    // Chaque coin, et les deux points où il commence et finit.
    let corners = [
        ((right, top), (right - x, top), (right, top + y)),
        ((right, bottom), (right, bottom - y), (right - x, bottom)),
        ((left, bottom), (left + x, bottom), (left, bottom - y)),
        ((left, top), (left, top + y), (left + x, top)),
    ];
    for (corner, from, to) in corners {
        let toward =
            |(x, y): (f64, f64)| Point::new(x + (corner.0 - x) * QUARTER, y + (corner.1 - y) * QUARTER);
        steps.push(Step::Line(Point::new(from.0, from.1)));
        steps.push(Step::Curve([toward(from), toward(to), Point::new(to.0, to.1)]));
    }
    steps
}

/// Les nombres d'une liste. « 1-2 » en fait deux, « .5.5 » aussi.
fn numbers(text: &str) -> Option<Vec<f64>> {
    let mut all = Vec::new();
    let mut own = String::new();
    for one in text.chars().chain([' ']) {
        let is_end =
            [' ', ',', '\n', '\r', '\t'].contains(&one) || one == '-' || (one == '.' && own.contains('.'));
        if is_end && !own.is_empty() {
            all.push(own.parse().ok()?);
            own.clear();
        }
        if one.is_ascii_digit() || one == '-' || one == '.' {
            own.push(one);
        } else if !is_end {
            return None;
        }
    }
    Some(all)
}

/// Les pas d'un tracé SVG.
fn path(text: &str) -> Option<Vec<Step>> {
    let mut steps = Vec::new();
    let (mut at, mut start) = (Point::default(), Point::default());
    // Le second point de contrôle de la dernière courbe.
    let mut last: Option<Point> = None;
    let mut rest = text.trim();
    while let Some(command) = rest.chars().next() {
        if !command.is_ascii_alphabetic() {
            return None;
        }
        let after = &rest[1..];
        let end = after
            .find(|one: char| one.is_ascii_alphabetic())
            .unwrap_or(after.len());
        let list = numbers(&after[..end])?;
        rest = &after[end..];
        let count = match command.to_ascii_lowercase() {
            'z' => {
                steps.push(Step::Line(start));
                (at, last) = (start, None);
                continue;
            }
            'h' | 'v' => 1,
            'm' | 'l' => 2,
            's' => 4,
            'c' => 6,
            'a' => 7,
            _ => return None,
        };
        if list.is_empty() || list.len() % count != 0 {
            return None;
        }
        for (rank, own) in list.chunks_exact(count).enumerate() {
            let from = if command.is_ascii_lowercase() {
                at
            } else {
                Point::default()
            };
            let point = |rank: usize| Point::new(own[rank] + from.x, own[rank + 1] + from.y);
            let mut control = None;
            let to = match command.to_ascii_lowercase() {
                'h' => Point::new(own[0] + from.x, at.y),
                'v' => Point::new(at.x, own[0] + from.y),
                's' => {
                    let first = last.map_or(at, |last| Point::new(2.0 * at.x - last.x, 2.0 * at.y - last.y));
                    control = Some(point(0));
                    steps.push(Step::Curve([first, point(0), point(2)]));
                    point(2)
                }
                'c' => {
                    control = Some(point(2));
                    steps.push(Step::Curve([point(0), point(2), point(4)]));
                    point(4)
                }
                'a' => {
                    arc(
                        &mut steps,
                        at,
                        [own[0], own[1]],
                        own[2],
                        [own[3] != 0.0, own[4] != 0.0],
                        point(5),
                    );
                    point(5)
                }
                _ => point(0),
            };
            match command.to_ascii_lowercase() {
                'm' if rank == 0 => {
                    steps.push(Step::Move(to));
                    start = to;
                }
                'm' | 'l' | 'h' | 'v' => steps.push(Step::Line(to)),
                _ => {}
            }
            (at, last) = (to, control);
        }
    }
    Some(steps)
}

/// Un arc d'ellipse, en courbes d'un quart de tour au plus. La norme SVG donne ce calcul : le centre, puis les deux angles.
fn arc(
    steps: &mut Vec<Step>,
    from: Point,
    radii: [f64; 2],
    turn: f64,
    [is_large, is_clockwise]: [bool; 2],
    to: Point,
) {
    let [mut wide, mut high] = radii.map(f64::abs);
    if wide == 0.0 || high == 0.0 {
        steps.push(Step::Line(to));
        return;
    }
    let (sin, cos) = turn.to_radians().sin_cos();
    let half = Point::new((from.x - to.x) / 2.0, (from.y - to.y) / 2.0);
    let own = Point::new(cos * half.x + sin * half.y, cos * half.y - sin * half.x);
    let far = (own.x / wide).powi(2) + (own.y / high).powi(2);
    if far > 1.0 {
        // Trop petite pour joindre les deux points : elle grandit juste assez.
        (wide, high) = (wide * far.sqrt(), high * far.sqrt());
    }
    let below = (wide * own.y).powi(2) + (high * own.x).powi(2);
    let share = if below > 0.0 {
        (((wide * high).powi(2) - below) / below).max(0.0).sqrt()
    } else {
        0.0
    };
    let share = if is_large == is_clockwise { -share } else { share };
    let middle = Point::new(share * wide * own.y / high, -share * high * own.x / wide);
    let center = Point::new(
        cos * middle.x - sin * middle.y + (from.x + to.x) / 2.0,
        sin * middle.x + cos * middle.y + (from.y + to.y) / 2.0,
    );
    let angle = |sign: f64| ((sign * own.y - middle.y) / high).atan2((sign * own.x - middle.x) / wide);
    let (first, full) = (angle(1.0), std::f64::consts::TAU);
    let mut sweep = angle(-1.0) - first;
    if is_clockwise && sweep < 0.0 {
        sweep += full;
    } else if !is_clockwise && sweep > 0.0 {
        sweep -= full;
    }
    let count = (sweep.abs() / std::f64::consts::FRAC_PI_2 - 1e-9).ceil().max(1.0);
    let own = sweep / count;
    let pull = 4.0 / 3.0 * (own / 4.0).tan();
    let at = |x: f64, y: f64| {
        Point::new(
            center.x + cos * wide * x - sin * high * y,
            center.y + sin * wide * x + cos * high * y,
        )
    };
    for rank in 0..count as usize {
        let (a, b) = (first + own * rank as f64, first + own * (rank + 1) as f64);
        let (sin_a, cos_a) = a.sin_cos();
        let (sin_b, cos_b) = b.sin_cos();
        steps.push(Step::Curve([
            at(cos_a - pull * sin_a, sin_a + pull * cos_a),
            at(cos_b + pull * sin_b, sin_b - pull * cos_b),
            at(cos_b, sin_b),
        ]));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chaque_icone_du_catalogue_se_dessine_dans_son_carre() {
        for kind in kyf_catalog::all() {
            let pieces = pieces(kind.svg).unwrap_or_else(|| panic!("{}", kind.key));
            assert!(!pieces.is_empty(), "{}", kind.key);
            for piece in &pieces {
                assert!(piece.fill.is_some() || piece.line.is_some(), "{}", kind.key);
                assert!(
                    matches!(piece.steps[0], Step::Move(_)) && piece.steps.len() > 1,
                    "{}",
                    kind.key
                );
                // Visio ne remplit qu'un contour fermé.
                let mut start = Point::default();
                for (rank, step) in piece.steps.iter().enumerate() {
                    if let Step::Move(point) = step {
                        start = *point;
                    }
                    let is_last = matches!(piece.steps.get(rank + 1), None | Some(Step::Move(_)));
                    let gap = (step.end().x - start.x).hypot(step.end().y - start.y);
                    assert!(
                        piece.fill.is_none() || !is_last || gap < 1e-6,
                        "{} : ouvert",
                        kind.key
                    );
                }
                let points = piece.steps.iter().flat_map(|step| match step {
                    Step::Move(point) | Step::Line(point) => vec![*point],
                    Step::Curve(points) => points.to_vec(),
                });
                for point in points {
                    let is_inside = |value: f64| (-0.1..=1.1).contains(&value);
                    assert!(
                        is_inside(point.x) && is_inside(point.y),
                        "{} : {point:?}",
                        kind.key
                    );
                }
            }
        }
    }

    /// Un arc passe par le bon côté : comparé au cercle dont il vient.
    #[test]
    fn un_arc_suit_son_cercle() {
        for (text, center) in [
            ("M0 10A10 10 0 0 1 10 0", (10.0, 10.0)),
            ("M0 10a10 10 0 0 0 10-10", (0.0, 0.0)),
            ("M0 10A10 10 0 1 1 10 20", (10.0, 10.0)),
        ] {
            let steps = path(text).unwrap();
            let mut at = Point::new(0.0, 10.0);
            for step in &steps[1..] {
                let Step::Curve([a, b, to]) = *step else {
                    panic!("{text}")
                };
                let middle = |from: f64, a: f64, b: f64, to: f64| (from + 3.0 * a + 3.0 * b + to) / 8.0;
                let middle = (middle(at.x, a.x, b.x, to.x), middle(at.y, a.y, b.y, to.y));
                for (x, y) in [middle, (to.x, to.y)] {
                    let far = (x - center.0).hypot(y - center.1);
                    assert!((far - 10.0).abs() < 0.01, "{text} : {far}");
                }
                at = to;
            }
            assert_eq!(steps.len(), if text.contains(" 1 1 ") { 4 } else { 2 }, "{text}");
        }
    }

    #[test]
    fn ce_qui_n_est_pas_connu_n_est_pas_devine() {
        assert!(path("M0 0Q1 1 2 2").is_none() && path("M0").is_none() && path("5").is_none());
        assert!(pieces("<svg><text>a</text></svg>").is_none());
        assert_eq!(numbers("1-2.5.5,3").unwrap(), [1.0, -2.5, 0.5, 3.0]);
    }
}
