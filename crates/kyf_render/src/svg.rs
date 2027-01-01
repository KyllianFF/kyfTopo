//! L'écriture du SVG.
//!
//! Il s'ouvre partout : aucun script, aucun lien vers le dehors, et des formes simples. Il ne contient que ce qui se voit : ni titre, ni
//! commentaire, ni identifiant du schéma.

use crate::mark;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use kyf_catalog::DeviceKind;
use kyf_scene::font::Face;
use kyf_scene::label::{Align, FRAME_CORNER, FRAME_LINE, Label, Placed};
use kyf_scene::path::{Ellipse, Path, Step};
use kyf_scene::sign::Sign;
use kyf_scene::theme::{Rgb, Theme};
use kyf_scene::{Point, Rect, Scene, Shape, Stroke, Token, View};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Write as _};

/// Ce qui suit le nom d'un dessin pâle.
const PALE: &str = "-pale";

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

/// Écrit la partie visible de la scène.
pub fn write(scene: &Scene, view: &View, size: (u32, u32), look: Look) -> String {
    let theme = look.theme;
    let mut body = String::new();
    let mut icons: BTreeMap<(&'static str, bool), &'static DeviceKind> = BTreeMap::new();
    let mut faces: BTreeSet<Face> = BTreeSet::new();
    let screen = Rect::from_points(Point::default(), Point::new(f64::from(size.0), f64::from(size.1)));
    for item in &scene.items {
        let is_near = item.painted(view).is_some_and(|place| place.intersects(&screen));
        let Some(place) = item.on_screen(view).filter(|_| is_near) else {
            continue;
        };
        // Écrire dans une chaîne n'échoue jamais.
        let _ = match &item.shape {
            Shape::Path { path, stroke } => write_path(&mut body, view, &screen, path, stroke, theme),
            Shape::Ring { ellipse, stroke } => write_ring(&mut body, view, ellipse, stroke, theme),
            Shape::Icon { kind, rect, mark } => {
                let device = kyf_catalog::find_or_generic(kind);
                if let Some(side) = view.square_side(rect.width()) {
                    write_square(&mut body, &Rect::square(place.center(), side), device.color)
                } else {
                    let is_pale = view.kept(mark.map(|mark| mark.sign), theme) < 1.0;
                    icons.insert((device.key, is_pale), device);
                    write_icon(&mut body, device.key, is_pale, &place)
                }
                .and_then(|()| {
                    let drawn = mark.and_then(|mark| view.mark(&mark, rect));
                    drawn.map_or(Ok(()), |drawn| mark::write(&mut body, &drawn, theme))
                })
            }
            Shape::Label(label) => {
                let Some(placed) = view.label(label) else {
                    continue;
                };
                faces.extend(label.lines.iter().map(|line| line.face()));
                write_label(&mut body, &placed, label, look)
            }
        };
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
    for ((key, is_pale), device) in &icons {
        let _ = if *is_pale {
            let id = format!("{key}{PALE}");
            let drawing = mark::pale(&drawing(device, &id), theme, view.kept(Some(Sign::Down), theme));
            writeln!(svg, "<g id=\"{id}\">{drawing}</g>")
        } else {
            writeln!(svg, "<g id=\"{key}\">{}</g>", drawing(device, key))
        };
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
    theme: Theme,
) -> fmt::Result {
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
        Color(theme.color(stroke.token)),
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

fn write_ring(out: &mut String, view: &View, ring: &Ellipse, stroke: &Stroke, theme: Theme) -> fmt::Result {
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
        Color(theme.color(stroke.token)),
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
fn write_icon(out: &mut String, key: &str, is_pale: bool, place: &Rect) -> fmt::Result {
    let pale = if is_pale { PALE } else { "" };
    writeln!(
        out,
        "<use xlink:href=\"#{key}{pale}\" transform=\"translate({} {}) scale({} {})\"/>",
        Number(place.min.x),
        Number(place.min.y),
        place.width() / 64.0,
        place.height() / 64.0
    )
}

fn write_label(out: &mut String, placed: &Placed, label: &Label, look: Look) -> fmt::Result {
    let theme = look.theme;
    if let Some(stack) = &placed.stack {
        write_square(out, stack, theme.color(Token::Plan))?;
    }
    match label.frame {
        Some(frame) => {
            let back = if frame.tinted {
                theme.tint(frame.token)
            } else {
                theme.color(Token::Plan)
            };
            // Le bord est au-dedans : la moitié du trait de chaque côté.
            let place = placed.place.expand(-FRAME_LINE / 2.0);
            writeln!(
                out,
                "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"{}\" fill=\"{}\" stroke=\"{}\" \
                 stroke-width=\"{}\"/>",
                Number(place.min.x),
                Number(place.min.y),
                Number(place.width()),
                Number(place.height()),
                Number(FRAME_CORNER - FRAME_LINE / 2.0),
                Color(back),
                Color(theme.color(frame.token)),
                Number(FRAME_LINE)
            )?;
        }
        None => write_square(out, &placed.place, theme.color(Token::Plan))?,
    }
    for (line, written) in placed.lines(label) {
        let anchor = match written.align {
            Align::Start => "start",
            Align::Middle => "middle",
            Align::End => "end",
        };
        // Un programme qui n'emploie pas la police jointe resserre la sienne : le texte tient toujours sur son fond.
        let width = if look.is_file {
            format!(
                " textLength=\"{}\" lengthAdjust=\"spacingAndGlyphs\"",
                Number(line.width() * written.size)
            )
        } else {
            String::new()
        };
        writeln!(
            out,
            "<text x=\"{}\" y=\"{}\" text-anchor=\"{anchor}\"{width} font-family=\"'{}', sans-serif\" \
             font-weight=\"{}\" font-size=\"{}\" fill=\"{}\">{}</text>",
            Number(written.at.x),
            Number(written.at.y),
            line.face().family(),
            line.face().weight(),
            Number(written.size),
            Color(theme.color(line.token())),
            Escaped(line.text())
        )?;
    }
    Ok(())
}

/// Le contenu d'un dessin du catalogue, avec un nom de dégradé qui lui est propre.
fn drawing(device: &DeviceKind, id: &str) -> String {
    let svg = device.svg;
    let start = svg.find('>').map_or(0, |end| end + 1);
    let end = svg.rfind("</svg>").unwrap_or(svg.len());
    svg.get(start..end)
        .unwrap_or_default()
        .trim()
        .replace("id=\"", &format!("id=\"{id}-"))
        .replace("url(#", &format!("url(#{id}-"))
}

/// Un nombre au centième : assez fin pour l'œil, et court.
#[derive(Clone, Copy)]
pub struct Number(pub f64);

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

pub struct Color(pub Rgb);

impl fmt::Display for Color {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [red, green, blue] = self.0;
        write!(f, "#{red:02x}{green:02x}{blue:02x}")
    }
}

/// Un texte sans rien qui puisse passer pour une balise, ni caractère interdit en XML.
struct Escaped<'a>(&'a str);

impl fmt::Display for Escaped<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for c in self.0.chars() {
            match c {
                '&' => f.write_str("&amp;")?,
                '<' => f.write_str("&lt;")?,
                '>' => f.write_str("&gt;")?,
                // Un signe qui inverse le sens d'écriture ferait lire un autre texte que celui du schéma.
                '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' => {}
                '\u{fffe}' | '\u{ffff}' => f.write_char(' ')?,
                c if c.is_control() => f.write_char(' ')?,
                c => f.write_char(c)?,
            }
        }
        Ok(())
    }
}
