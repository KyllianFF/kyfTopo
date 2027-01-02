//! L'écriture du SVG.
//!
//! Il s'ouvre partout : aucun script, aucun lien vers le dehors, et des formes simples. Il ne contient que ce qui se voit : ni titre, ni
//! commentaire, ni identifiant du schéma.

mod area;
mod note;

use crate::{RenderError, font, mark, pale, relation};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use kyf_catalog::DeviceKind;
use kyf_scene::exit;
use kyf_scene::font::Face;
use kyf_scene::label::{Align, FRAME_CORNER, FRAME_LINE, Label, Line, Placed, Written};
use kyf_scene::pale as kept;
use kyf_scene::path::{Ellipse, Path, Step};
use kyf_scene::sign::Sign;
use kyf_scene::theme::{Rgb, Theme};
use kyf_scene::{Point, Rect, Scene, Shape, Stroke, Token, View};
use resvg::usvg::{Options, Resolvers, Tree};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Write as _};
use std::ops::Range;

/// Comment le SVG s'écrit.
#[derive(Clone, Copy)]
pub struct Look {
    /// Ses couleurs.
    pub theme: Theme,
    /// Vrai si la couleur du plan est derrière tout le reste.
    pub has_ground: bool,
    /// Vrai pour un fichier : les polices y sont, et chaque texte dit sa largeur. Sans elles, `resvg` prend les nôtres.
    pub is_file: bool,
}

impl Look {
    /// Sur la couleur du plan.
    pub fn of(theme: Theme, is_file: bool) -> Self {
        Self {
            theme,
            has_ground: true,
            is_file,
        }
    }
}

/// Comment un dessin est dans l'image. Hors service et hors du VLAN suivi, le second l'emporte : il est le plus pâle, ou pareil.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Tone {
    Plain,
    /// Son équipement est hors service.
    Down,
    /// Le VLAN suivi n'y passe pas.
    Pale,
}

impl Tone {
    fn of(is_pale: bool, is_down: bool) -> Self {
        match (is_pale, is_down) {
            (true, _) => Self::Pale,
            (false, true) => Self::Down,
            (false, false) => Self::Plain,
        }
    }

    /// Ce qui suit la clé du dessin dans son nom.
    fn after(self) -> &'static str {
        match self {
            Self::Plain => "",
            Self::Down => "-hors-service",
            Self::Pale => "-pale",
        }
    }
}

/// Écrit la partie visible de la scène. `pale` : pour chaque élément, s'il pâlit ; vide, rien ne pâlit.
pub fn write(scene: &Scene, view: &View, size: (u32, u32), look: Look, pale: &[bool]) -> String {
    let theme = look.theme;
    let mut body = String::new();
    let mut icons: BTreeMap<(&'static str, Tone), &'static DeviceKind> = BTreeMap::new();
    let mut faces: BTreeSet<Face> = BTreeSet::new();
    let screen = Rect::from_points(Point::default(), Point::new(f64::from(size.0), f64::from(size.1)));
    // Écrire dans une chaîne n'échoue jamais.
    let relate = |body: &mut String| _ = relation::write(body, &scene.relations, view, (&screen, theme));
    let mut waits = true;
    for (item, is_pale) in pale::in_order(&scene.items, pale) {
        // Les relations passent sur les zones, et sous tout le reste.
        if waits && !matches!(item.shape, Shape::Area(_)) {
            relate(&mut body);
            waits = false;
        }
        let is_near = item.painted(view).is_some_and(|place| place.intersects(&screen));
        let Some(place) = item.on_screen(view).filter(|_| is_near) else {
            continue;
        };
        // Écrire dans une chaîne n'échoue jamais.
        let _ = match &item.shape {
            Shape::Path { path, stroke } => {
                write_path(&mut body, view, &screen, path, stroke, (theme, is_pale))
            }
            Shape::Ring { ellipse, stroke } => write_ring(&mut body, view, ellipse, stroke, (theme, is_pale)),
            Shape::Icon { kind, rect, mark } => {
                let keeps = view.kept(mark.map(|mark| mark.sign), theme);
                let tone = Tone::of(is_pale, keeps < 1.0);
                let device = kyf_catalog::find_or_generic(kind);
                if let Some(side) = view.square_side(rect.width()) {
                    let color = pale::color(theme, device.color, kept::ICON, is_pale);
                    write_square(&mut body, &Rect::square(place.center(), side), color)
                } else {
                    icons.insert((device.key, tone), device);
                    write_icon(&mut body, (device.key, tone), &place)
                }
                .and_then(|()| {
                    let drawn = mark.and_then(|mark| view.mark(&mark, rect));
                    drawn.map_or(Ok(()), |drawn| mark::write(&mut body, &drawn, (theme, is_pale)))
                })
            }
            // Une zone est un fond : elle ne pâlit jamais.
            Shape::Area(frame) => area::frame(&mut body, view, frame, theme),
            Shape::Title(title) => {
                // Dans une image, rien ne se verrouille : pas de cadenas.
                let Some(placed) = view.title(title, false) else {
                    continue;
                };
                faces.insert(placed.name.face());
                area::title(&mut body, title, &placed, look)
            }
            Shape::Note(own) => note::write(&mut body, own, &view.note(own), look, &mut faces),
            Shape::Label(label) => {
                let Some(placed) = view.label(label) else {
                    continue;
                };
                faces.extend(label.lines.iter().map(|line| line.face()));
                write_label(&mut body, &placed, label, (look, is_pale))
            }
            Shape::Exit(exit) => {
                // Dans une image, rien ne se clique : pas de flèche.
                let placed = view.exit(exit, false);
                let lines = placed.lines(exit);
                faces.extend(lines.iter().map(|(line, _)| line.face()));
                let done = write_path(
                    &mut body,
                    view,
                    &screen,
                    &placed.path,
                    &exit.stroke,
                    (theme, is_pale),
                );
                let done = done.and_then(|()| match (&exit.tag, &placed.tag) {
                    (Some(_), Some(tag)) => view.label(tag).map_or(Ok(()), |written| {
                        faces.extend(tag.lines.iter().map(|line| line.face()));
                        write_label(&mut body, &written, tag, (look, is_pale))
                    }),
                    _ => Ok(()),
                });
                done.and_then(|()| match &placed.frame {
                    Some(frame) => write_frame(
                        &mut body,
                        frame,
                        exit::CORNER,
                        theme.color(Token::Plan),
                        (
                            pale::color(theme, theme.color(Token::Second), kept::cable(theme), is_pale),
                            FRAME_LINE,
                        ),
                    ),
                    None => Ok(()),
                })
                .and_then(|()| write_lines(&mut body, lines, (look, is_pale)))
            }
        };
    }

    if waits {
        relate(&mut body);
    }
    let words = scene.relations.iter().filter_map(|own| own.word.as_ref());
    for word in words {
        let Some(placed) = view.label(word).filter(|placed| placed.place.intersects(&screen)) else {
            continue;
        };
        faces.extend(word.lines.iter().map(|line| line.face()));
        let _ = write_label(&mut body, &placed, word, (look, false));
    }

    let (width, height) = size;
    let mut svg = String::with_capacity(body.len() + 4096);
    let _ = writeln!(
        svg,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" width=\"{width}\" \
         height=\"{height}\" viewBox=\"0 0 {width} {height}\">"
    );
    if look.is_file && !faces.is_empty() {
        svg.push_str("<style>");
        for face in faces {
            let _ = write!(
                svg,
                "@font-face{{font-family:'{}';font-weight:{};src:url(data:font/ttf;base64,{}) format('truetype')}}",
                face.family(),
                face.weight(),
                STANDARD.encode(face.bytes())
            );
        }
        svg.push_str("</style>\n");
    }
    svg.push_str("<defs>\n");
    for ((key, tone), device) in &icons {
        let own = drawing(device, tone.after());
        let own = match tone {
            Tone::Plain => own,
            Tone::Down => pale::drawing(theme, &own, view.kept(Some(Sign::Down), theme)),
            Tone::Pale => pale::drawing(theme, &own, kept::ICON),
        };
        let _ = writeln!(svg, "<g id=\"{key}{}\">{own}</g>", tone.after());
    }
    svg.push_str("</defs>\n");
    if look.has_ground {
        let _ = writeln!(
            svg,
            "<rect width=\"{width}\" height=\"{height}\" fill=\"{}\"/>",
            Color(theme.color(Token::Plan))
        );
    }
    svg.push_str(&body);
    svg.push_str("</svg>\n");
    svg
}

fn write_path(
    out: &mut String,
    view: &View,
    zone: &Rect,
    path: &Path,
    stroke: &Stroke,
    (theme, is_pale): (Theme, bool),
) -> fmt::Result {
    let stroke = &if is_pale {
        kept::stroke(theme, stroke)
    } else {
        *stroke
    };
    let pen = view.pen(stroke.width);
    let mut data = String::new();
    let mut result = Ok(());
    let flat = if let Some(dash) = view.dash(stroke) {
        // Chaque tiret est écrit : `stroke-dasharray` couperait les ponts, et partirait du début du câble.
        path.dashes(&pen, &dash, zone, |start, steps| {
            result = result.and_then(|()| write_steps(&mut data, start, steps));
        });
        if data.is_empty() {
            return Ok(());
        }
        dash.flat
    } else {
        let mut steps = Vec::with_capacity(path.legs().len());
        let start = path.draw(&pen, |step| steps.push(step));
        result = write_steps(&mut data, start, &steps);
        false
    };
    result?;
    writeln!(
        out,
        "<path fill=\"none\" stroke=\"{}\" stroke-width=\"{}\" stroke-linecap=\"{}\" stroke-linejoin=\"round\" \
         d=\"{data}\"/>",
        Color(pale::color(
            theme,
            theme.color(stroke.token),
            kept::cable(theme),
            is_pale
        )),
        Number(pen.width),
        if flat { "butt" } else { "round" }
    )
}

fn write_steps(out: &mut String, start: Point, steps: &[Step]) -> fmt::Result {
    write!(out, "M{}", Pair(start))?;
    let mut last = start;
    for step in steps {
        match *step {
            Step::Line(end) => write!(out, "L{}", Pair(end)),
            Step::Quad(corner, end) => write!(out, "Q{} {}", Pair(corner), Pair(end)),
            Step::Cubic(from, to, end) => write!(out, "C{} {} {}", Pair(from), Pair(to), Pair(end)),
            // Un demi-cercle : deux points et un rayon le fixent, et son sens le fait passer par le haut.
            Step::Arc(end) => {
                let radius = Number((end.x - last.x).abs() / 2.0);
                write!(
                    out,
                    "A{radius} {radius} 0 0 {} {}",
                    u8::from(end.x > last.x),
                    Pair(end)
                )
            }
        }?;
        last = step.end();
    }
    Ok(())
}

fn write_ring(
    out: &mut String,
    view: &View,
    ring: &Ellipse,
    stroke: &Stroke,
    (theme, is_pale): (Theme, bool),
) -> fmt::Result {
    let pen = view.pen(stroke.width);
    let ring = ring.on_pixels(pen.scale, pen.offset);
    let (x, y) = (Number(ring.center.x), Number(ring.center.y));
    writeln!(
        out,
        "<ellipse cx=\"{x}\" cy=\"{y}\" rx=\"{}\" ry=\"{}\" transform=\"rotate({} {x} {y})\" fill=\"none\" \
         stroke=\"{}\" stroke-width=\"{}\"/>",
        Number(ring.radii.0),
        Number(ring.radii.1),
        Number(ring.angle),
        Color(pale::color(
            theme,
            theme.color(stroke.token),
            kept::cable(theme),
            is_pale
        )),
        Number(pen.width)
    )
}

/// De loin, un équipement n'est plus qu'un carré de sa couleur, comme à l'écran.
fn write_square(out: &mut String, place: &Rect, color: Rgb) -> fmt::Result {
    writeln!(
        out,
        "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"{}\"/>",
        Number(place.min.x),
        Number(place.min.y),
        Number(place.width()),
        Number(place.height()),
        Color(color)
    )
}

/// `xlink:href` plutôt que `href` : des programmes plus anciens ne connaissent que lui, et les autres le lisent encore.
fn write_icon(out: &mut String, (key, tone): (&str, Tone), place: &Rect) -> fmt::Result {
    writeln!(
        out,
        "<use xlink:href=\"#{key}{}\" transform=\"translate({} {}) scale({} {})\"/>",
        tone.after(),
        Number(place.min.x),
        Number(place.min.y),
        place.width() / 64.0,
        place.height() / 64.0
    )
}

fn write_label(
    out: &mut String,
    placed: &Placed,
    label: &Label,
    (look, is_pale): (Look, bool),
) -> fmt::Result {
    let theme = look.theme;
    let faded = |color| pale::color(theme, color, kept::name(theme), is_pale);
    let ground = theme.washed(&label.ground);
    if let Some(stack) = &placed.stack {
        write_square(out, stack, ground)?;
    }
    match label.frame {
        Some(frame) => {
            let back = if frame.tinted {
                faded(theme.tint(frame.token))
            } else {
                theme.color(Token::Plan)
            };
            let line = faded(theme.color(if frame.alert { Token::Warning } else { frame.token }));
            write_frame(out, &placed.place, FRAME_CORNER, back, (line, frame.line()))?;
            if let Some(mark) = placed.mark(label) {
                write_mark(out, &mark, faded(theme.color(Token::Warning)))?;
            }
        }
        None => write_square(out, &placed.place, ground)?,
    }
    write_lines(out, placed.lines(label), (look, is_pale))
}

/// Un cadre. Son bord est au-dedans : la moitié du trait de chaque côté.
fn write_frame(
    out: &mut String,
    place: &Rect,
    corner: f64,
    back: Rgb,
    (line, thick): (Rgb, f64),
) -> fmt::Result {
    let place = place.expand(-thick / 2.0);
    writeln!(
        out,
        "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"{}\" fill=\"{}\" stroke=\"{}\" \
         stroke-width=\"{}\"/>",
        Number(place.min.x),
        Number(place.min.y),
        Number(place.width()),
        Number(place.height()),
        Number(corner - thick / 2.0),
        Color(back),
        Color(line),
        Number(thick)
    )
}

fn write_lines<'a>(
    out: &mut String,
    lines: impl IntoIterator<Item = (&'a Line, Written)>,
    (look, is_pale): (Look, bool),
) -> fmt::Result {
    let theme = look.theme;
    let faded = |color| pale::color(theme, color, kept::name(theme), is_pale);
    for (line, written) in lines {
        write_line(out, line, written, faded(theme.color(line.token())), look.is_file)?;
    }
    Ok(())
}

fn write_line(out: &mut String, line: &Line, written: Written, color: Rgb, is_file: bool) -> fmt::Result {
    let anchor = match written.align {
        Align::Start => "start",
        Align::Middle => "middle",
        Align::End => "end",
    };
    // Un programme qui n'emploie pas la police jointe resserre la sienne : le texte tient toujours sur son fond.
    let width = if is_file {
        format!(
            " textLength=\"{}\" lengthAdjust=\"spacingAndGlyphs\"",
            Number(line.width() * written.size)
        )
    } else {
        String::new()
    };
    // Sans cela, plusieurs espaces n'en font qu'une, et les colonnes d'une note ne s'alignent plus.
    let text = line.text();
    let keeps = if text.starts_with(' ') || text.contains("  ") {
        " xml:space=\"preserve\""
    } else {
        ""
    };
    writeln!(
        out,
        "<text x=\"{}\" y=\"{}\" text-anchor=\"{anchor}\"{width}{keeps} font-family=\"'{}', sans-serif\" \
         font-weight=\"{}\" font-size=\"{}\" fill=\"{}\">{}</text>",
        Number(written.at.x),
        Number(written.at.y),
        line.face().family(),
        line.face().weight(),
        Number(written.size),
        Color(color),
        Escaped(text)
    )
}

/// Le triangle d'une étiquette où l'on s'arrête : le même qu'à l'écran.
fn write_mark(out: &mut String, place: &Rect, color: Rgb) -> fmt::Result {
    let color = Color(color);
    writeln!(
        out,
        "<g transform=\"translate({} {}) scale({})\" fill=\"none\" stroke=\"{color}\" stroke-width=\"2.6\" \
         stroke-linejoin=\"round\" stroke-linecap=\"round\"><path d=\"M12 3.5L22 20.5L2 20.5Z\"/><path d=\"M12 10L12 14M12 17.3L12 17.4\"/></g>",
        Number(place.min.x),
        Number(place.min.y),
        place.width() / 24.0
    )
}

/// Le contenu d'un dessin du catalogue, avec un nom de dégradé qui lui est propre. `after` : ce qui suit sa clé dans ce nom.
fn drawing(device: &DeviceKind, after: &str) -> String {
    inside(device.svg)
        .trim()
        .replace("id=\"", &format!("id=\"{}{after}-", device.key))
        .replace("url(#", &format!("url(#{}{after}-", device.key))
}

/// Ce qui est entre les balises `<svg>` et `</svg>`.
pub(crate) fn inside(svg: &str) -> &str {
    let start = svg.find('>').map_or(0, |end| end + 1);
    let end = svg.rfind("</svg>").unwrap_or(svg.len());
    svg.get(start..end).unwrap_or_default()
}

/// Un nombre au centième : assez fin pour l'œil, et court.
#[derive(Clone, Copy)]
pub(crate) struct Number(pub f64);

impl fmt::Display for Number {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", (self.0 * 100.0).round() / 100.0)
    }
}

/// Un point, ses deux nombres séparés par une virgule.
pub struct Pair(pub Point);

impl fmt::Display for Pair {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{},{}", Number(self.0.x), Number(self.0.y))
    }
}

pub(crate) struct Color(pub Rgb);

impl fmt::Display for Color {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [red, green, blue] = self.0;
        write!(f, "#{red:02x}{green:02x}{blue:02x}")
    }
}

/// Les signes d'un texte que l'on écrit dans un fichier. Un signe qui inverse le sens d'écriture ferait lire un autre texte que celui du
/// schéma ; un signe de contrôle ne se voit pas.
pub(crate) fn seen(text: &str) -> impl Iterator<Item = char> {
    let own = text
        .chars()
        .filter(|sign| !matches!(sign, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'));
    own.map(|sign| {
        let is_hidden = sign.is_control() || matches!(sign, '\u{fffe}' | '\u{ffff}');
        if is_hidden { ' ' } else { sign }
    })
}

/// Un texte sans rien qui puisse passer pour une balise, ni caractère interdit en XML.
pub(crate) struct Escaped<'a>(pub &'a str);

impl fmt::Display for Escaped<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for c in seen(self.0) {
            match c {
                '&' => f.write_str("&amp;")?,
                '<' => f.write_str("&lt;")?,
                '>' => f.write_str("&gt;")?,
                c => f.write_char(c)?,
            }
        }
        Ok(())
    }
}

/// Ce qui sépare, dans un plan, les dessins du catalogue de ses objets.
pub(crate) const DRAWN: &str = "</defs>\n";
/// Les lignes que l'on lit d'un seul tenant : moins de cent millisecondes.
pub(crate) const LINES: usize = 4_000;

/// Lit un dessin. `usvg` ne s'arrête pas en chemin : les objets, aux lignes `plan`, se lisent `most` lignes à la fois, et `stops` est
/// demandé entre deux. Les morceaux se posent l'un sur l'autre ; `closed` ferme ceux qui ne sont pas le dernier.
pub(crate) fn read(
    svg: &str,
    plan: Range<usize>,
    closed: &str,
    most: usize,
    stops: &dyn Fn() -> bool,
) -> Result<Vec<Tree>, RenderError> {
    let read = |svg: &str| {
        if stops() {
            return Err(RenderError::Stopped);
        }
        let resolvers = Resolvers {
            font: &font::Bundled,
            ..Resolvers::default()
        };
        Tree::from_str(svg, &Options::default(), &resolvers).map_err(RenderError::Svg)
    };
    let part = |range: Range<usize>| svg.get(range).unwrap_or_default();
    let (head, rest) = (part(0..plan.start), part(plan.end..svg.len()));
    let lines: Vec<&str> = part(plan).split_inclusive('\n').collect();
    if lines.len() <= most {
        return Ok(vec![read(svg)?]);
    }
    let count = lines.len().div_ceil(most);
    let parts = lines.chunks(most).enumerate().map(|(rank, own)| {
        let end = if rank + 1 < count { closed } else { rest };
        read(&format!("{head}{}{end}", own.concat()))
    });
    parts.collect()
}
