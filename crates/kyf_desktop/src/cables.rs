//! Le menu des câbles, chacun avec son trait, et la barre d'un câble choisi (planche 2B).

use crate::bar::drop_down;
use crate::rename::{Around, Beside, place_on};
use crate::theme::{self, Palette, shadow};
use crate::widgets::{Button, Glyph, HEIGHT, Line, Look, bound, menu_title, panel_frame, strip, strip_width};
use eframe::egui::{
    self, Id, Painter, Pos2, Rect, Response, ScrollArea, Shape, Stroke, Ui, accesskit::Role, pos2, vec2,
};
use kyf_app::model::{CableShape, Medium};
use kyf_app::session::Session;
use kyf_app::texts::{self, AUTOMATIC, MEDIA};
use kyf_app::{LinkSetting, medium_stroke};

/// Largeur du menu des câbles, et de la liste des types.
const MENU: f32 = 280.0;
/// Ce qu'un trait prend avant le nom, et sa longueur.
const SAMPLE: (f32, f32) = (52.0, 40.0);
/// Ce que le menu laisse de la fenêtre, au moins : la barre du bas et les marges.
const LEFT: f32 = 96.0;
/// Le titre du menu.
const TITLE: &str = "Tirer un câble";
const KIND: &str = "Type de câble";

/// Ce que demande la barre d'un câble.
#[derive(Clone, Copy, Debug)]
pub enum Change {
    Set(LinkSetting),
    Remove,
}

/// Le menu de « Connecter ». Rend le support choisi : `Some(None)` pour « Automatique ».
pub fn menu(button: &Response, palette: &Palette) -> Option<Option<Medium>> {
    let mut picked = None;
    drop_down(button, palette, TITLE, |ui| {
        menu_title(ui, palette, TITLE, MENU);
        scrolled(ui, MEDIA.len() + 1, |ui| {
            let automatic = [(None, AUTOMATIC)].into_iter();
            for (medium, name) in automatic.chain(MEDIA.map(|(medium, name)| (Some(medium), name))) {
                if line(ui, palette, (medium, name), None).clicked() {
                    picked = Some(medium);
                }
            }
        });
    });
    picked
}

/// Les lignes d'un menu plus haut que la fenêtre défilent, et celle du clavier se voit toujours.
fn scrolled(ui: &mut Ui, lines: usize, content: impl FnOnce(&mut Ui)) {
    let most = ui.ctx().content_rect().height() - LEFT - 24.0;
    ScrollArea::vertical()
        .max_height(most)
        .min_scrolled_height(most.min(lines as f32 * 30.0))
        .show(ui, content);
}

/// Une ligne : le trait, puis le nom. `on` : retenue ou non, dans une liste où l'on choisit.
fn line(
    ui: &mut Ui,
    palette: &Palette,
    (medium, name): (Option<Medium>, &str),
    on: Option<bool>,
) -> Response {
    let role = on.map_or(Role::MenuItem, |_| Role::MenuItemRadio);
    let line = Line::new(role, name, MENU).indent(SAMPLE.0).on(on == Some(true));
    let response = line.show(ui, palette);
    let from = pos2(response.rect.left() + 10.0, response.rect.center().y);
    let is_lit = response.hovered() || response.has_focus() || on == Some(true);
    sample(ui.painter(), palette, medium, from, is_lit);
    if response.gained_focus() {
        response.scroll_to_me(None);
    }
    response
}

/// Le trait d'un support, à 100 %.
fn sample(painter: &Painter, palette: &Palette, medium: Option<Medium>, from: Pos2, is_lit: bool) {
    let stroke = medium_stroke(medium);
    let color = match medium {
        // En contraste élevé, le fond du survol est blanc : les couleurs des câbles n'y tranchent plus.
        _ if is_lit && palette.scene == kyf_scene::theme::Theme::Contrast => palette.on_active,
        Some(_) => theme::color(palette.scene, stroke.token),
        None => palette.second,
    };
    let line = Stroke::new(stroke.width as f32, color);
    let ends = [from, from + vec2(SAMPLE.1, 0.0)];
    dashed(painter, &ends, line, &dashes(&stroke));
}

/// Les tirets d'un trait en pixels, plein et vide tour à tour. Rien : un trait plein.
pub fn dashes(stroke: &kyf_scene::Stroke) -> Vec<f32> {
    // Un bout rond allonge le plein et raccourcit le vide.
    let round = if stroke.flat_dashes() { 0.0 } else { stroke.width };
    let steps = stroke.dash.into_iter().flatten();
    let more = [round, -round].into_iter().cycle();
    steps.zip(more).map(|(step, more)| (step + more) as f32).collect()
}

/// Un trait droit, avec ses tirets.
pub fn dashed(painter: &Painter, ends: &[Pos2; 2], line: Stroke, dashes: &[f32]) {
    let shapes = match dashes {
        [] => vec![Shape::line(ends.to_vec(), line)],
        _ => {
            let every = |first: usize| dashes.iter().copied().skip(first).step_by(2).collect::<Vec<_>>();
            Shape::dashed_line_with_offset(ends, line, &every(0), &every(1), 0.0)
        }
    };
    painter.extend(shapes);
}

/// La barre d'un câble choisi.
#[derive(Default)]
pub struct CableBar {
    near: Beside,
}

impl CableBar {
    /// La pose près du milieu du câble, ou de ce qui s'en voit. `free` : ce que les barres laissent du plan.
    pub fn show(
        &mut self,
        ui: &Ui,
        palette: &Palette,
        session: &Session,
        corner: Pos2,
        free: Rect,
    ) -> Option<Change> {
        let links = session.chosen_cables()?;
        let first = *links.first()?;
        let inside = free.translate(-corner.to_vec2());
        let point = |pos: Pos2| kyf_scene::Point::new(f64::from(pos.x), f64::from(pos.y));
        let inside = kyf_scene::Rect::from_points(point(inside.min), point(inside.max));
        let (middle, climbs) = session.cable_spot(&first.id, &inside)?;
        let around = Around {
            object: &first.id,
            place: place_on(corner, &kyf_scene::Rect::square(middle, 2.0)),
            climbs,
            corner,
        };
        let medium = links
            .iter()
            .all(|link| link.medium == first.medium)
            .then_some(first.medium);
        let shown = medium.map_or("Types différents", texts::medium_name);
        let name = format!("{KIND} : {shown}");
        let all_angled = links.iter().all(|link| {
            let shape = link.shape.unwrap_or(session.document().cabling().shape);
            shape == CableShape::Angled
        });
        let kind = Button::text(&name, Look::Bare)
            .shows(shown)
            .opens_list()
            .tip(KIND);
        let angle = Button::glyph("Câble coudé à angle droit", Glyph::Angle).held(all_angled);
        let remove = Button::glyph("Retirer le câble", Glyph::Trash).tip("Retirer le câble (Suppr)");
        let all = [Some(&kind), Some(&angle), Some(&remove)];
        let size = vec2(strip_width(ui, all.into_iter()), HEIGHT + 10.0);
        let at = self.near.find(session, &around, size, free)?;
        let mut change = None;
        egui::Area::new(Id::unique("Câble choisi"))
            .accessible_name("Câble choisi")
            .role(Role::Group)
            .fixed_pos(at)
            .fade_in(false)
            .show(ui.ctx(), |ui| {
                panel_frame(palette).shadow(shadow(palette)).show(ui, |ui| {
                    strip(ui, |ui| {
                        let kind = kind.show(ui, palette);
                        drop_down(&kind, palette, KIND, |ui| {
                            menu_title(ui, palette, KIND, MENU);
                            scrolled(ui, MEDIA.len(), |ui| {
                                for (own, name) in MEDIA {
                                    let on = Some(medium == Some(own));
                                    if line(ui, palette, (Some(own), name), on).clicked() {
                                        change = Some(Change::Set(LinkSetting::Medium(own)));
                                    }
                                }
                            });
                        });
                        if angle.show(ui, palette).clicked() {
                            let shape = if all_angled {
                                CableShape::Straight
                            } else {
                                CableShape::Angled
                            };
                            change = Some(Change::Set(LinkSetting::Shape(shape)));
                        }
                        if remove.show(ui, palette).clicked() {
                            change = Some(Change::Remove);
                        }
                    });
                });
                bound(ui);
            });
        change
    }
}
