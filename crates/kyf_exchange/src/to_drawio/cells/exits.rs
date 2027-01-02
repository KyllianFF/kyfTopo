//! Les renvois d'une page : le câble qui en part s'arrête à un cadre, et le cadre dit où il continue.
//!
//! Sur le plan, un renvoi en dit moins de loin, ou sans la place. Un dessin s'agrandit et se range : ici, il dit toujours tout, et son nom
//! n'est pas coupé.

use super::{Ink, Tag, Writer, ZOOM, square};
use crate::to_drawio::{Loss, pages::Book};
use kyf_layout::Drawing;
use kyf_model::{Lead, ObjectId, one_line};
use kyf_scene::exit::{Exit, FULL_FROM, Form, SIZES};
use kyf_scene::font::Face;
use kyf_scene::label::Line;
use kyf_scene::{Point, Rect, Shape, Stroke, Token};

/// Un renvoi.
pub struct Way<'w> {
    /// À partir de 1, sur sa page.
    pub rank: usize,
    /// Le rang de son équipement, et sa place.
    pub device: (usize, Rect),
    /// Son trait, de l'équipement au cadre.
    pub route: &'w [Point],
    pub stroke: Stroke,
    pub frame: Rect,
    /// L'autre bout, ou combien ils sont.
    pub name: &'w str,
    /// La page où il continue, et la taille de ces deux textes.
    pub page: &'w str,
    pub sizes: [f64; 2],
    /// Le rang de cette page dans le fichier, à partir de 0. `None` : elle n'y est pas.
    pub target: Option<usize>,
}

/// Où mène un renvoi, tel que le plan le dit : `None` s'il mène à plusieurs équipements.
pub fn only_end(lead: &Lead) -> Option<&ObjectId> {
    match &*lead.others {
        [only] => Some(only),
        _ => None,
    }
}

impl<I: Ink> Writer<'_, I> {
    /// Les renvois de cette page. `book` : les pages du fichier.
    pub(super) fn exits(&mut self, drawing: &Drawing, book: &Book) {
        let Some(beyond) = self.document.beyond() else {
            return;
        };
        let shapes = drawing.scene.items.iter().filter_map(|item| match &item.shape {
            Shape::Exit(exit) => Some(exit),
            _ => None,
        });
        // Le plan les dessine dans l'ordre où la page les dit.
        for (rank, (lead, exit)) in beyond.leads.iter().zip(shapes).enumerate() {
            let Some(device) = self.document.rank(&lead.device) else {
                continue;
            };
            let Some(square) = self.document.devices().get(device).map(square) else {
                continue;
            };
            let links = beyond.document.links();
            let links = lead.links.iter().filter_map(|link| links.get(*link));
            self.seen.exits.extend(links.map(|link| link.id.clone()));
            let name = match only_end(lead) {
                Some(id) => beyond
                    .document
                    .device(id)
                    .map_or_else(String::new, |own| one_line(&own.name)),
                None => format!("{} équipements", lead.others.len()),
            };
            let name = if name.is_empty() { "?" } else { &name };
            let target = book.rank(&lead.page.id);
            let page = target.map_or_else(|| one_line(&lead.page.name), |rank| book.name(rank));
            let page = if page.is_empty() { "autre page" } else { &page };
            self.report.add(Loss::DeadExit, usize::from(target.is_none()));
            let route = exit.trace(Form::Full, ZOOM);
            self.ink.exit(&Way {
                rank: rank + 1,
                device: (device, square),
                route: &route,
                stroke: exit.stroke,
                frame: frame(exit, name, page),
                name,
                page,
                sizes: [SIZES.0, SIZES.1].map(|size| size / ZOOM),
                target,
            });
            self.exit_tag(rank + 1, exit, &route);
        }
    }

    /// Le VLAN d'un câble seul, posé sur son trait.
    fn exit_tag(&mut self, rank: usize, exit: &Exit, route: &[Point]) {
        let zoom = ZOOM.max(FULL_FROM);
        let (Some(tag), Some(place)) = (&exit.tag, exit.tag_area(zoom)) else {
            return;
        };
        let line = if zoom < tag.whole_from {
            &tag.short
        } else {
            &tag.whole
        };
        let has_number = line.text().contains(|sign: char| sign.is_ascii_digit());
        self.report.shown.numbers += usize::from(has_number);
        self.report.shown.voices += usize::from(super::ends_with_voice(line.text()));
        self.ink.tag(&Tag {
            owner: super::Owner::Exit(rank),
            route,
            place,
            size: kyf_scene::label::text_size(kyf_scene::label::TEXT_SIZE, ZOOM) / ZOOM,
            token: line.token(),
            is_bold: false,
            frame: Some(tag.frame),
            // Son cadre le couvre.
            ground: self.options.theme.color(Token::Plan),
            lines: vec![one_line(line.text())],
        });
    }
}

/// Le cadre du plan, élargi si un texte y était coupé.
fn frame(exit: &Exit, name: &str, page: &str) -> Rect {
    let mut frame = exit.area(Form::Full, ZOOM);
    let width = |text: &str, face, size| Line::new(text, face, size, Token::Text).width() * size;
    let first = width("vers ", Face::Regular, SIZES.0) + width(name, Face::Strong, SIZES.0);
    // Les marges du cadre.
    let needed = (first.max(width(page, Face::Regular, SIZES.1)) + 16.0) / ZOOM;
    let more = (needed - frame.width()) / 2.0;
    if more > 0.0 {
        frame.min.x -= more;
        frame.max.x += more;
    }
    frame
}
