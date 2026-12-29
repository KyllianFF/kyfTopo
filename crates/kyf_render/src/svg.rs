//! L'écriture du SVG.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use kyf_catalog::DeviceKind;
use kyf_scene::theme::{Rgb, Theme};
use kyf_scene::{Name, Point, Rect, Scene, Shape, Stroke, Token, View, font};
use std::collections::BTreeMap;
use std::fmt::{self, Write as _};

/// Écrit la partie visible de la scène.
pub fn write(scene: &Scene, view: &View, size: (u32, u32), theme: Theme, with_font: bool) -> String {
    let mut body = String::new();
    let mut icons: BTreeMap<&'static str, &'static DeviceKind> = BTreeMap::new();
    let screen = Rect::from_points(Point::default(), Point::new(f64::from(size.0), f64::from(size.1)));
    for item in &scene.items {
        let Some(place) = item.on_screen(view).filter(|place| place.intersects(&screen)) else {
            continue;
        };
        // Écrire dans une chaîne n'échoue jamais.
        let _ = match &item.shape {
            Shape::Line { points, stroke } => write_line(&mut body, view, points, stroke, theme),
            Shape::Icon { kind, rect } => {
                let device = kyf_catalog::find_or_generic(kind);
                if let Some(side) = view.square_side(rect.width()) {
                    write_square(&mut body, &Rect::square(place.center(), side), device.color)
                } else {
                    icons.insert(device.key, device);
                    write_icon(&mut body, device.key, &place)
                }
            }
            Shape::Label {
                top,
                text,
                width,
                size,
                token,
            } => {
                let Some(name) = view.name(*top, *width, *size) else {
                    continue;
                };
                write_label(&mut body, &name, text, theme.color(*token), theme)
            }
        };
    }

    let (width, height) = size;
    let mut svg = String::with_capacity(body.len() + 4096);
    let _ = writeln!(
        svg,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\" \
         viewBox=\"0 0 {width} {height}\" font-family=\"'{}', sans-serif\" font-weight=\"600\" \
         text-anchor=\"middle\">",
        font::FAMILY
    );
    if with_font {
        let _ = writeln!(
            svg,
            "<style>@font-face{{font-family:'{}';font-weight:600;\
             src:url(data:font/ttf;base64,{}) format('truetype')}}</style>",
            font::FAMILY,
            STANDARD.encode(font::BYTES)
        );
    }
    svg.push_str("<defs>\n");
    for device in icons.values() {
        let _ = writeln!(svg, "<g id=\"{}\">{}</g>", device.key, drawing(device));
    }
    let _ = writeln!(
        svg,
        "</defs>\n<rect width=\"{width}\" height=\"{height}\" fill=\"{}\"/>",
        Color(theme.color(Token::Plan))
    );
    svg.push_str(&body);
    svg.push_str("</svg>\n");
    svg
}

fn write_line(out: &mut String, view: &View, points: &[Point], stroke: &Stroke, theme: Theme) -> fmt::Result {
    let width = view.stroke_width(stroke.width);
    write!(
        out,
        "<polyline fill=\"none\" stroke=\"{}\" stroke-width=\"{}\" stroke-linejoin=\"round\"",
        Color(theme.color(stroke.token)),
        Number(width)
    )?;
    if let Some((full, gap)) = view.dash(stroke) {
        write!(out, " stroke-dasharray=\"{} {}\"", Number(full), Number(gap))?;
    }
    out.write_str(" points=\"")?;
    for (rank, point) in points.iter().enumerate() {
        let point = view.to_screen(*point);
        let space = if rank == 0 { "" } else { " " };
        write!(out, "{space}{},{}", Number(point.x), Number(point.y))?;
    }
    out.write_str("\"/>\n")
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

fn write_icon(out: &mut String, key: &str, place: &Rect) -> fmt::Result {
    writeln!(
        out,
        "<use href=\"#{key}\" transform=\"translate({} {}) scale({} {})\"/>",
        Number(place.min.x),
        Number(place.min.y),
        place.width() / 64.0,
        place.height() / 64.0
    )
}

fn write_label(out: &mut String, name: &Name, text: &str, color: Rgb, theme: Theme) -> fmt::Result {
    let place = &name.place;
    writeln!(
        out,
        "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"{}\"/>\
         <text x=\"{}\" y=\"{}\" font-size=\"{}\" fill=\"{}\">{}</text>",
        Number(place.min.x),
        Number(place.min.y),
        Number(place.width()),
        Number(place.height()),
        Color(theme.color(Token::Plan)),
        Number(place.center().x),
        Number(name.baseline),
        Number(name.size),
        Color(color),
        Escaped(text)
    )
}

/// Le contenu d'un dessin du catalogue, avec un nom de dégradé qui lui est propre.
fn drawing(device: &DeviceKind) -> String {
    let svg = device.svg;
    let start = svg.find('>').map_or(0, |end| end + 1);
    let end = svg.rfind("</svg>").unwrap_or(svg.len());
    svg.get(start..end)
        .unwrap_or_default()
        .trim()
        .replace("id=\"", &format!("id=\"{}-", device.key))
        .replace("url(#", &format!("url(#{}-", device.key))
}

/// Un nombre au centième : assez fin pour l'œil, et court.
struct Number(f64);

impl fmt::Display for Number {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", (self.0 * 100.0).round() / 100.0)
    }
}

struct Color(Rgb);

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
                '\u{fffe}' | '\u{ffff}' => f.write_char(' ')?,
                c if c.is_control() => f.write_char(' ')?,
                c => f.write_char(c)?,
            }
        }
        Ok(())
    }
}
