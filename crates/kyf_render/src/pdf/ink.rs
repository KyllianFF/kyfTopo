//! D'un dessin lu par `usvg` aux ordres d'une page de PDF.
//!
//! Un groupe sans texte, tel qu'un équipement, s'écrit à part et une seule fois : les pages le posent autant de fois qu'il le faut. Ce que
//! l'on ne sait pas écrire se refuse, plutôt que de manquer sans que rien ne le dise.

use super::font::Used;
use super::objects::{File, Fine, Number, utf16};
use crate::RenderError;
use crate::sheet::POINT;
use kyf_scene::font::Face;
use resvg::tiny_skia::{Path as Outline, PathSegment, Transform};
use resvg::usvg::{
    BaseGradient, BlendMode, Color, Fill, FillRule, Group, LineCap, LineJoin, Node, Paint, PaintOrder, Path,
    SpreadMethod, Stroke, Text, Tree,
};
use std::collections::{BTreeSet, HashMap};
use std::fmt::Write as _;

/// Un groupe plus court ne gagne rien à s'écrire à part.
const SHORT: usize = 160;
/// Un écart plus petit ne se voit pas, pour une taille de 1.
const CLOSE: f64 = 1e-4;

/// Ce qu'une page ou un dessin emploie. L'ordre est celui de ses ressources.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    /// Une police, par son rang.
    Font,
    /// Un dessin écrit à part.
    Drawing,
    /// Un dégradé.
    Shade,
    /// Une opacité, en millièmes : celle du fond, puis celle du trait.
    Clear,
}

/// Les ordres d'une page ou d'un dessin.
#[derive(Default)]
pub struct Content {
    pub bytes: Vec<u8>,
    uses: BTreeSet<(Kind, usize)>,
}

impl Content {
    fn put(&mut self, text: &str) {
        self.bytes.extend(text.bytes());
        self.bytes.push(b'\n');
    }
}

/// Ce que toutes les feuilles partagent.
#[derive(Default)]
pub struct Press {
    fonts: Vec<Used>,
    /// Les dessins déjà écrits, par leurs ordres et leur cadre.
    drawings: HashMap<Vec<u8>, usize>,
    shades: HashMap<String, usize>,
}

impl Press {
    /// Les ordres d'une feuille de cette hauteur, en points.
    pub fn page(&mut self, file: &mut File, trees: &[Tree], tall: f64) -> Result<Content, RenderError> {
        let mut out = Content::default();
        // Un PDF compte vers le haut, à partir du bas.
        let whole = Transform::from_row(POINT as f32, 0.0, 0.0, -POINT as f32, 0.0, tall as f32);
        out.put(&format!("{} cm", Matrix(whole)));
        for tree in trees {
            self.group(file, tree.root(), whole, &mut out)?;
        }
        Ok(out)
    }

    /// Ce que cette page ou ce dessin emploie, nommé comme dans ses ordres.
    pub fn resources(&self, content: &Content) -> String {
        let mut out = String::from("<<");
        for (kind, name) in [
            (Kind::Font, "Font"),
            (Kind::Drawing, "XObject"),
            (Kind::Shade, "Pattern"),
            (Kind::Clear, "ExtGState"),
        ] {
            let own: String = content
                .uses
                .iter()
                .filter(|(own, _)| *own == kind)
                .map(|(_, rank)| match kind {
                    Kind::Font => {
                        let number = self.fonts.get(*rank).map_or(0, |font| font.number);
                        format!("/F{rank} {number} 0 R")
                    }
                    Kind::Drawing => format!("/X{rank} {rank} 0 R"),
                    Kind::Shade => format!("/P{rank} {rank} 0 R"),
                    Kind::Clear => {
                        let (fill, stroke) = (rank / 1_001, rank % 1_001);
                        let part = |own: usize| Number(own as f64 / 1_000.0);
                        format!("/G{rank}<</ca {}/CA {}>>", part(fill), part(stroke))
                    }
                })
                .collect();
            if !own.is_empty() {
                let _ = write!(out, "/{name}<<{own}>>");
            }
        }
        out.push_str(">>");
        out
    }

    /// Écrit les polices, une fois connus tous les signes employés.
    pub fn finish(&self, file: &mut File) -> Result<(), RenderError> {
        self.fonts.iter().try_for_each(|font| font.write(file))
    }

    /// Ce que contient ce groupe. `whole` : de ses unités à celles de la page, ou du dessin écrit à part.
    fn group(
        &mut self,
        file: &mut File,
        group: &Group,
        whole: Transform,
        out: &mut Content,
    ) -> Result<(), RenderError> {
        for node in group.children() {
            file.going()?;
            match node {
                Node::Group(own) => self.inner(file, own, whole, out)?,
                Node::Path(path) => self.path(file, path, whole, out)?,
                Node::Text(text) => self.text(file, text, out)?,
                Node::Image(_) => return Err(RenderError::Unknown),
            }
        }
        Ok(())
    }

    fn inner(
        &mut self,
        file: &mut File,
        group: &Group,
        whole: Transform,
        out: &mut Content,
    ) -> Result<(), RenderError> {
        let is_plain = group.clip_path().is_none()
            && group.mask().is_none()
            && group.filters().is_empty()
            && group.blend_mode() == BlendMode::Normal;
        if !is_plain {
            return Err(RenderError::Unknown);
        }
        let opacity = part(group.opacity().get());
        let place = group.transform();
        if opacity == 1_000 && has_text(group) {
            out.put("q");
            if !place.is_identity() {
                out.put(&format!("{} cm", Matrix(place)));
            }
            self.group(file, group, whole.pre_concat(place), out)?;
            out.put("Q");
            return Ok(());
        }
        let mut own = Content::default();
        self.group(file, group, Transform::identity(), &mut own)?;
        out.put("q");
        if !place.is_identity() {
            out.put(&format!("{} cm", Matrix(place)));
        }
        if opacity == 1_000
            && own.bytes.len() < SHORT
            && own.uses.iter().all(|(kind, _)| *kind != Kind::Shade)
        {
            out.bytes.extend(&own.bytes);
            out.uses.extend(&own.uses);
        } else if let Some(frame) = group.stroke_bounding_box() {
            if opacity < 1_000 {
                clear(out, opacity, opacity);
            }
            let sides = [
                frame.left() - 1.0,
                frame.top() - 1.0,
                frame.right() + 1.0,
                frame.bottom() + 1.0,
            ];
            let sides = sides.map(|side| format!("{} ", Number(side.into()))).concat();
            // D'un seul tenant : ce qui se recouvre dans un groupe pâli ne se voit pas au travers.
            let blend = if opacity < 1_000 {
                "/Group<</S/Transparency/CS/DeviceRGB>>"
            } else {
                ""
            };
            let mut key = own.bytes.clone();
            key.extend(sides.bytes().chain(blend.bytes()));
            let number = match self.drawings.get(&key) {
                Some(number) => *number,
                None => {
                    let head = format!(
                        "/Type/XObject/Subtype/Form/BBox[{}]/Resources{}{blend}",
                        sides.trim_end(),
                        self.resources(&own)
                    );
                    let number = file.stream(&head, &own.bytes)?;
                    self.drawings.insert(key, number);
                    number
                }
            };
            out.uses.insert((Kind::Drawing, number));
            out.put(&format!("/X{number} Do"));
        }
        out.put("Q");
        Ok(())
    }

    fn path(
        &mut self,
        file: &mut File,
        path: &Path,
        whole: Transform,
        out: &mut Content,
    ) -> Result<(), RenderError> {
        if !path.is_visible() {
            return Ok(());
        }
        let outline = outline(path.data());
        let (fill, stroke) = (path.fill(), path.stroke());
        let (under, over) = (
            fill.map_or(1_000, |fill| part(fill.opacity().get())),
            stroke.map_or(1_000, |stroke| part(stroke.opacity().get())),
        );
        let is_clear = under < 1_000 || over < 1_000;
        if is_clear {
            out.put("q");
            clear(out, under, over);
        }
        let rule = |fill: &Fill| if fill.rule() == FillRule::EvenOdd { "*" } else { "" };
        if let Some(fill) = fill {
            self.paint(file, fill.paint(), false, whole, out)?;
        }
        if let Some(stroke) = stroke {
            self.paint(file, stroke.paint(), true, whole, out)?;
            pen(stroke, out);
        }
        match (fill, stroke) {
            // Un trait à demi transparent laisse voir le fond qu'il couvre : les deux se posent l'un après l'autre.
            (Some(fill), Some(_)) if over == 1_000 && path.paint_order() == PaintOrder::FillAndStroke => {
                out.put(&format!("{outline}B{}", rule(fill)));
            }
            (Some(fill), Some(_)) => {
                let mut both = [format!("{outline}f{}", rule(fill)), format!("{outline}S")];
                if path.paint_order() == PaintOrder::StrokeAndFill {
                    both.reverse();
                }
                both.iter().for_each(|own| out.put(own));
            }
            (Some(fill), None) => out.put(&format!("{outline}f{}", rule(fill))),
            (None, Some(_)) => out.put(&format!("{outline}S")),
            (None, None) => {}
        }
        if is_clear {
            out.put("Q");
        }
        Ok(())
    }

    /// Choisit la couleur d'un fond ou d'un trait.
    fn paint(
        &mut self,
        file: &mut File,
        paint: &Paint,
        is_stroke: bool,
        whole: Transform,
        out: &mut Content,
    ) -> Result<(), RenderError> {
        let (shape, base) = match paint {
            Paint::Color(color) => {
                let word = if is_stroke { "RG" } else { "rg" };
                out.put(&format!("{} {word}", Shade(*color)));
                return Ok(());
            }
            Paint::LinearGradient(own) => {
                let ends = [own.x1(), own.y1(), own.x2(), own.y2()];
                ((2, ends.to_vec()), &**own as &BaseGradient)
            }
            Paint::RadialGradient(own) => {
                let ends = [
                    own.fx(),
                    own.fy(),
                    own.fr().get(),
                    own.cx(),
                    own.cy(),
                    own.r().get(),
                ];
                ((3, ends.to_vec()), &**own as &BaseGradient)
            }
            Paint::Pattern(_) => return Err(RenderError::Unknown),
        };
        if base.spread_method() != SpreadMethod::Pad
            || base.stops().iter().any(|stop| part(stop.opacity().get()) < 1_000)
        {
            return Err(RenderError::Unknown);
        }
        let ends = shape.1.iter().map(|end| format!("{} ", Number((*end).into())));
        let text = format!(
            "<</Type/Pattern/PatternType 2/Matrix[{}]/Shading<</ShadingType {}/ColorSpace/DeviceRGB/Coords[{}]/Extend[true true]\
             /Function{}>>>>",
            Matrix(whole.pre_concat(base.transform())),
            shape.0,
            ends.collect::<String>().trim_end(),
            ramp(base)
        );
        let number = *self
            .shades
            .entry(text)
            .or_insert_with_key(|text| file.add(text.clone()));
        out.uses.insert((Kind::Shade, number));
        out.put(&if is_stroke {
            format!("/Pattern CS/P{number} SCN")
        } else {
            format!("/Pattern cs/P{number} scn")
        });
        Ok(())
    }

    /// Un texte. Chaque ligne s'écrit d'un seul tenant : elle se copie de même.
    fn text(&mut self, file: &mut File, text: &Text, out: &mut Content) -> Result<(), RenderError> {
        let wanted: String = text.chunks().iter().map(|chunk| chunk.text()).collect();
        let mut said = String::new();
        let mut line = Line::default();
        for span in text.layouted().iter().filter(|span| span.visible) {
            let has_line = span.underline.is_some() || span.overline.is_some() || span.line_through.is_some();
            let Some(Paint::Color(color)) = span.fill.as_ref().map(Fill::paint) else {
                return Err(RenderError::Unknown);
            };
            if has_line
                || span.stroke.is_some()
                || span
                    .fill
                    .as_ref()
                    .is_some_and(|fill| part(fill.opacity().get()) < 1_000)
            {
                return Err(RenderError::Unknown);
            }
            line.color(*color);
            let glyphs = &span.positioned_glyphs;
            let texts = shared(glyphs.iter().map(|glyph| &*glyph.text));
            for (glyph, own) in glyphs.iter().zip(&texts) {
                let face = *Face::ALL.get(glyph.font.0 as usize).ok_or(RenderError::Font)?;
                let rank = self.font(file, face);
                let (sign, width) = self
                    .fonts
                    .get_mut(rank)
                    .and_then(|font| font.sign(glyph.id.0, own))
                    .ok_or(RenderError::Font)?;
                out.uses.insert((Kind::Font, rank));
                said.push_str(own);
                line.sign(rank, glyph, sign, width);
            }
        }
        // Écrit de droite à gauche, ou par des signes qui n'ont pas de texte à eux : le vrai texte vient avec.
        let is_told = said != wanted && !wanted.is_empty();
        if is_told {
            out.put(&format!("/Span<</ActualText<{}>>>BDC", utf16(&wanted, true)));
        }
        let orders = line.finish();
        if !orders.is_empty() {
            out.put(&format!("BT\n{orders}ET"));
        }
        if is_told {
            out.put("EMC");
        }
        Ok(())
    }

    fn font(&mut self, file: &mut File, face: Face) -> usize {
        let known = self.fonts.iter().position(|font| font.face() == face);
        known.unwrap_or_else(|| {
            self.fonts.push(Used::new(face, file.reserve()));
            self.fonts.len() - 1
        })
    }
}

/// Le texte de chaque signe. Plusieurs signes faits d'un même morceau de texte l'ont tous au dernier : ils se le partagent, une lettre
/// chacun.
pub fn shared<'a>(texts: impl Iterator<Item = &'a str>) -> Vec<String> {
    let mut all: Vec<String> = Vec::new();
    let mut waiting = 0;
    for text in texts {
        if text.is_empty() {
            waiting += 1;
            all.push(String::new());
            continue;
        }
        let mut letters = text.chars();
        let first = all.len() - waiting;
        // Il en reste au moins une pour le dernier.
        let spare = text.chars().count().saturating_sub(1).min(waiting);
        for own in all.iter_mut().skip(first).take(spare) {
            own.extend(letters.next());
        }
        all.push(letters.collect());
        waiting = 0;
    }
    all
}

/// Les ordres d'un texte en cours.
#[derive(Default)]
struct Line {
    orders: String,
    /// Les signes qui attendent, et où finit le dernier.
    waiting: String,
    pen: Option<Pen>,
}

/// Où l'on en est : la police, la taille, le sens, et la place du signe suivant.
#[derive(Clone, Copy)]
struct Pen {
    font: usize,
    size: f64,
    turn: [f64; 4],
    at: (f64, f64),
}

impl Line {
    fn color(&mut self, color: Color) {
        self.flush();
        let _ = writeln!(self.orders, "{} rg", Shade(color));
    }

    fn sign(&mut self, font: usize, glyph: &resvg::usvg::layout::PositionedGlyph, sign: u16, width: f64) {
        let size = f64::from(glyph.font_size());
        let place = glyph.outline_transform();
        // Le dessin est à l'échelle de sa police ; ce qui reste est le sens du texte.
        let em = unit(place, size);
        let turn = [place.sx, place.ky, place.kx, place.sy].map(|own| f64::from(own) / em);
        let at = (f64::from(place.tx), f64::from(place.ty));
        let same = self.pen.filter(|pen| {
            let is_near = |one: f64, other: f64| (one - other).abs() < CLOSE;
            pen.font == font
                && pen.size == size
                && pen
                    .turn
                    .iter()
                    .zip(&turn)
                    .all(|(one, other)| is_near(*one, *other))
        });
        // De combien il s'écarte de sa place, le long de la ligne puis en travers, pour une taille de 1.
        let gap = same.map(|pen| {
            let (x, y) = ((at.0 - pen.at.0) / size, (at.1 - pen.at.1) / size);
            let [a, b, c, d] = turn;
            let whole = a * d - b * c;
            ((x * d - y * c) / whole, (y * a - x * b) / whole)
        });
        let mut pen = match (same, gap) {
            (Some(pen), Some((along, across))) if across.abs() < CLOSE => {
                let step = (-along * 1_000.0).round();
                if step != 0.0 {
                    let _ = write!(self.waiting, ">{step}<");
                }
                let along = -step / 1_000.0 * size;
                Pen {
                    at: (pen.at.0 + turn[0] * along, pen.at.1 + turn[1] * along),
                    ..pen
                }
            }
            _ => {
                self.flush();
                let [a, b, c, d] = turn.map(Fine);
                let _ = writeln!(
                    self.orders,
                    "/F{font} {} Tf {a} {b} {c} {d} {} {} Tm",
                    Number(size),
                    Number(at.0),
                    Number(at.1)
                );
                Pen { font, size, turn, at }
            }
        };
        let _ = write!(self.waiting, "{sign:04X}");
        pen.at.0 += turn[0] * width * size;
        pen.at.1 += turn[1] * width * size;
        self.pen = Some(pen);
    }

    fn flush(&mut self) {
        if !self.waiting.is_empty() {
            let _ = writeln!(self.orders, "[<{}>]TJ", self.waiting);
            self.waiting.clear();
        }
        self.pen = None;
    }

    fn finish(mut self) -> String {
        self.flush();
        if self.orders.contains("TJ") {
            self.orders
        } else {
            String::new()
        }
    }
}

/// Un cadratin vaut mille unités dans les polices livrées ; la taille le dit, quel que soit le sens du texte.
fn unit(place: Transform, size: f64) -> f64 {
    let across = f64::from(place.sx).hypot(f64::from(place.ky));
    if across > 0.0 { across } else { size.max(1.0) }
}

/// Une opacité en millièmes.
fn part(opacity: f32) -> usize {
    (opacity.clamp(0.0, 1.0) * 1_000.0).round() as usize
}

fn clear(out: &mut Content, fill: usize, stroke: usize) {
    let rank = fill * 1_001 + stroke;
    out.uses.insert((Kind::Clear, rank));
    out.put(&format!("/G{rank} gs"));
}

fn has_text(group: &Group) -> bool {
    group.children().iter().any(|node| match node {
        Node::Text(_) => true,
        Node::Group(own) => has_text(own),
        Node::Path(_) | Node::Image(_) => false,
    })
}

/// L'épaisseur, les bouts, les angles et les tirets d'un trait.
fn pen(stroke: &Stroke, out: &mut Content) {
    let cap = match stroke.linecap() {
        LineCap::Butt => 0,
        LineCap::Round => 1,
        LineCap::Square => 2,
    };
    let join = match stroke.linejoin() {
        LineJoin::Miter | LineJoin::MiterClip => 0,
        LineJoin::Round => 1,
        LineJoin::Bevel => 2,
    };
    let dashes = stroke.dasharray().unwrap_or_default().iter();
    let dashes: String = dashes
        .map(|dash| format!("{} ", Number((*dash).into())))
        .collect();
    out.put(&format!(
        "{} w {cap} J {join} j {} M [{}] {} d",
        Number(stroke.width().get().into()),
        Number(stroke.miterlimit().get().into()),
        dashes.trim_end(),
        Number(stroke.dashoffset().into())
    ));
}

/// Les points d'un tracé.
fn outline(path: &Outline) -> String {
    let mut out = String::new();
    let mut last = (0.0, 0.0);
    for segment in path.segments() {
        let _ = match segment {
            PathSegment::MoveTo(to) => {
                last = (to.x, to.y);
                write!(out, "{} m ", Pair(last))
            }
            PathSegment::LineTo(to) => {
                last = (to.x, to.y);
                write!(out, "{} l ", Pair(last))
            }
            // Un PDF n'a que des courbes à deux poignées : chacune est aux deux tiers du chemin vers l'unique poignée.
            PathSegment::QuadTo(by, to) => {
                let toward = |from: (f32, f32)| {
                    (
                        from.0 + (by.x - from.0) * 2.0 / 3.0,
                        from.1 + (by.y - from.1) * 2.0 / 3.0,
                    )
                };
                let (one, other) = (toward(last), toward((to.x, to.y)));
                last = (to.x, to.y);
                write!(out, "{} {} {} c ", Pair(one), Pair(other), Pair(last))
            }
            PathSegment::CubicTo(one, other, to) => {
                last = (to.x, to.y);
                write!(
                    out,
                    "{} {} {} c ",
                    Pair((one.x, one.y)),
                    Pair((other.x, other.y)),
                    Pair(last)
                )
            }
            PathSegment::Close => write!(out, "h "),
        };
    }
    out
}

/// Les couleurs d'un dégradé, de 0 à 1.
fn ramp(base: &BaseGradient) -> String {
    let stops = base.stops();
    let step = |from: Color, to: Color| {
        format!(
            "<</FunctionType 2/Domain[0 1]/C0[{}]/C1[{}]/N 1>>",
            Shade(from),
            Shade(to)
        )
    };
    let (Some(first), Some(last)) = (stops.first(), stops.last()) else {
        return step(Color::black(), Color::black());
    };
    // Avant la première couleur et après la dernière, elles continuent seules.
    let mut all = vec![(0.0, first.color())];
    all.extend(stops.iter().map(|stop| (stop.offset().get(), stop.color())));
    all.push((1.0, last.color()));
    all.dedup_by(|next, kept| next.0 <= kept.0 && next.1 == kept.1);
    let steps: Vec<String> = all.windows(2).map(|own| step(own[0].1, own[1].1)).collect();
    let inner = all.get(1..all.len() - 1).unwrap_or_default();
    let bounds: String = inner
        .iter()
        .map(|(at, _)| format!("{} ", Fine((*at).into())))
        .collect();
    format!(
        "<</FunctionType 3/Domain[0 1]/Functions[{}]/Bounds[{}]/Encode[{}]>>",
        steps.concat(),
        bounds.trim_end(),
        "0 1 ".repeat(steps.len()).trim_end()
    )
}

/// Une couleur, de 0 à 1.
struct Shade(Color);

impl std::fmt::Display for Shade {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let [red, green, blue] =
            [self.0.red, self.0.green, self.0.blue].map(|own| Number(f64::from(own) / 255.0));
        write!(f, "{red} {green} {blue}")
    }
}

struct Pair((f32, f32));

impl std::fmt::Display for Pair {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} {}", Number(self.0.0.into()), Number(self.0.1.into()))
    }
}

struct Matrix(Transform);

impl std::fmt::Display for Matrix {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let own = self.0;
        let [a, b, c, d] = [own.sx, own.ky, own.kx, own.sy].map(|own| Fine(own.into()));
        write!(
            f,
            "{a} {b} {c} {d} {} {}",
            Number(own.tx.into()),
            Number(own.ty.into())
        )
    }
}
