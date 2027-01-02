//! Un schéma que l'on regarde sans pouvoir le modifier, avec des objets entourés, ou qui glissent vers leur place.

use super::relations::Related;
use super::{Brush, MARGIN, Mesh, Screen, grid, notes, on_window};
use crate::drawings::Drawings;
use crate::relief::Relief;
use crate::settings;
use crate::theme::Palette;
use eframe::egui::{self, Rect, Stroke, StrokeKind, Theme, Ui};
use kyf_app::device_side;
use kyf_app::focus::{Focus, Target};
use kyf_app::model::{DeviceSize, ObjectId};
use kyf_app::session::{Session, Shown};
use kyf_scene::note::NoteFrame;
use kyf_scene::sign::Mark;
use kyf_scene::{Item, Point, Shape, Token};
use std::collections::{HashMap, HashSet};

/// Entre un objet et le cadre qui l'entoure.
const AROUND: f32 = 4.0;
/// L'épaisseur du cadre de l'objet dont on parle, puis des autres.
const NOW: f32 = 3.0;
const OTHER: f32 = 1.5;
/// La bande sous le câble dont on parle, puis sous les autres : ce qu'elle ajoute à son trait.
const BAND: (f32, f32) = (14.0, 5.0);

/// Ce qui se voit avec le plan quand on le remet en ordre.
#[derive(Default)]
pub struct Tidied<'a> {
    /// Sous les câbles et les équipements.
    pub under: Vec<egui::Shape>,
    /// Ceux qui glissent encore.
    pub glide: Option<Glide<'a>>,
}

/// Des équipements en route vers leur place. Leurs câbles viennent peu à peu.
pub struct Glide<'a> {
    /// D'où vient chacun, par son identifiant : son décalage au départ, dans l'unité du plan.
    pub from: &'a HashMap<String, Point>,
    /// La part du chemin déjà faite.
    pub share: f32,
}

/// De quoi peindre un plan entier, sans survol ni choix.
#[derive(Default)]
pub struct Viewer {
    drawings: Drawings,
    focus: Focus,
    relief: Relief,
    /// Toujours dans ce thème. `None` : dans celui de la fenêtre.
    theme: Option<Theme>,
}

impl Viewer {
    /// Dans ce thème, quel que soit celui de la fenêtre : un export est toujours en clair.
    pub fn in_theme(theme: Theme) -> Self {
        Self {
            theme: Some(theme),
            ..Self::default()
        }
    }

    /// Peint ce que montre la vue du schéma dans ce cadre, et entoure ces objets : un équipement avec son nom, un câble par une bande sous
    /// son tracé. `now` : celui dont on parle, au trait plus épais.
    pub fn paint(
        &mut self,
        ui: &Ui,
        rect: Rect,
        session: &Session,
        marked: &HashSet<String>,
        now: Option<&ObjectId>,
    ) {
        self.draw(ui, rect, session, (marked, now), Tidied::default());
    }

    /// Peint la même chose, sans rien entourer, avec ce que l'aperçu d'un rangement y ajoute.
    pub fn paint_tidied(&mut self, ui: &Ui, rect: Rect, session: &Session, with: Tidied<'_>) {
        self.draw(ui, rect, session, (&HashSet::new(), None), with);
    }

    fn draw(
        &mut self,
        ui: &Ui,
        rect: Rect,
        session: &Session,
        (marked, now): (&HashSet<String>, Option<&ObjectId>),
        with: Tidied<'_>,
    ) {
        let ctx = ui.ctx();
        let palette = self.theme.map_or_else(|| Palette::now(ctx), Palette::of);
        let view = session.view();
        let screen = Screen::new(&view, rect, f64::from(ctx.pixels_per_point()));
        let sides = [DeviceSize::Small, DeviceSize::Normal, DeviceSize::Large];
        self.drawings
            .begin(sides.map(|size| device_side(size) * screen.scale), false);
        let devices = session.sheet().devices();
        self.drawings.learn(devices.iter().map(|device| &*device.kind));
        let mut brush = Brush {
            ctx,
            rect,
            view,
            screen,
            colors: palette.scene,
            session: None,
            focus: &self.focus,
            relief: &self.relief,
            drawings: &mut self.drawings,
            exit: None,
            moving: false,
            still: true,
            words: notes::WORDS,
            shapes: Vec::new(),
            signs: Vec::new(),
            quads: Mesh::default(),
            points: Vec::new(),
            steps: Vec::new(),
        };
        let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        painter.rect_filled(rect, 0, brush.color(Token::Plan));
        if settings::has_grid(ctx) {
            painter.add(grid(&brush.screen, rect, brush.color(Token::Grid)));
        }
        painter.extend(with.under);
        let shown = session
            .shown(MARGIN, 0.0, |_| false)
            .filter(|shown| !shown.covered);
        let shown: Vec<_> = shown.collect();
        let is_now = |item: &Item| now.is_some_and(|now| *item.object == *now.as_str());
        let mut places: HashMap<&str, (kyf_scene::Rect, bool)> = HashMap::new();
        let mut cables = Vec::new();
        for one in shown.iter().filter(|one| marked.contains(&*one.item.object)) {
            let (item, id) = (one.item, &*one.item.object);
            if matches!(
                item.shape,
                Shape::Path { .. } | Shape::Ring { .. } | Shape::Exit(_)
            ) {
                cables.push((one, is_now(item)));
            } else if matches!(
                one.target,
                Some(Target::Device(_) | Target::Area(_) | Target::Note(_))
            ) && let Some(place) = item.on_screen(&view)
            {
                let known = places.entry(id).or_insert((place, is_now(item)));
                known.0 = known.0.union(&place);
            }
        }
        // Celui dont on parle passe par-dessus les autres.
        cables.sort_by_key(|(_, is_now)| *is_now);
        // Éclaircie vers le plan : le trait du câble tranche encore sur elle.
        let band = palette.warning.lerp_to_gamma(brush.color(Token::Plan), 0.35);
        for (one, is_now) in cables {
            let more = if is_now { BAND.0 } else { BAND.1 };
            brush.outline(one.item, one.target, more, band);
        }
        match with.glide {
            // Les relations, comme les mots, n'ont de sens qu'à l'arrivée.
            Some(glide) => brush.glide(&shown, &glide),
            None => {
                let related = Related::of(session);
                let is_area = |one: &&Shown<'_>| matches!(one.item.shape, Shape::Area(_));
                let (areas, others): (Vec<_>, Vec<_>) = shown.iter().partition(is_area);
                brush.layer(areas.iter().map(|one: &&Shown<'_>| (one.item, one.target, 1.0)));
                brush.flush();
                brush.relations(&related.all);
                brush.layer(others.iter().map(|one: &&Shown<'_>| (one.item, one.target, 1.0)));
                brush.relation_words(&related.all);
            }
        }
        brush.flush();
        painter.extend(brush.shapes);
        for (place, is_now) in places.values() {
            let place = on_window(rect, place).expand(AROUND);
            if place.intersects(rect) {
                let line = Stroke::new(if *is_now { NOW } else { OTHER }, palette.warning);
                painter.rect_stroke(place, 2, line, StrokeKind::Outside);
            }
        }
        if self.drawings.late() {
            ctx.request_repaint();
        }
    }
}

impl Brush<'_> {
    /// Peint chaque équipement entre son ancienne place et la nouvelle. Les câbles et les zones, qui n'ont de sens qu'à la fin, se
    /// découvrent pendant ce temps.
    fn glide(&mut self, shown: &[Shown<'_>], glide: &Glide<'_>) {
        let comes = |one: &&Shown<'_>| {
            matches!(
                one.item.shape,
                Shape::Path { .. } | Shape::Ring { .. } | Shape::Area(_)
            )
        };
        self.layer(shown.iter().filter(comes).map(|one| (one.item, one.target, 1.0)));
        self.flush();
        let veil = self.color(Token::Plan).gamma_multiply(1.0 - glide.share);
        self.shapes.push(egui::Shape::rect_filled(self.rect, 0, veil));
        for one in shown.iter().filter(|one| !comes(one)) {
            let left = f64::from(1.0 - glide.share);
            let by = glide.from.get(&*one.item.object).copied().unwrap_or_default();
            let by = Point::new(by.x * left, by.y * left);
            match &one.item.shape {
                Shape::Icon { kind, rect, mark } => {
                    let at = |point: Point| Point::new(point.x + by.x, point.y + by.y);
                    let moved =
                        |rect: &kyf_scene::Rect| kyf_scene::Rect::from_points(at(rect.min), at(rect.max));
                    let mark = mark.map(|mark| Mark {
                        body: moved(&mark.body),
                        ..mark
                    });
                    self.icon(kind, &moved(rect), mark.as_ref(), one.target);
                }
                // Il tient à son équipement, et glisse avec lui.
                Shape::Exit(exit) => {
                    if let Some(target) = one.target {
                        self.carried_exit(exit, target, by);
                    }
                }
                Shape::Label(label) => {
                    let is_name = matches!(one.target, Some(Target::Device(_)));
                    let share = if is_name { 1.0 } else { glide.share };
                    self.label(label, one.target, share, by);
                }
                Shape::Title(title) => self.title(title, glide.share),
                // Un texte ou une note glisse aussi, s'il change de place.
                Shape::Note(note) => {
                    let at = |point: Point| Point::new(point.x + by.x, point.y + by.y);
                    let rect = kyf_scene::Rect::from_points(at(note.rect.min), at(note.rect.max));
                    self.note(&NoteFrame {
                        rect,
                        ..(**note).clone()
                    });
                }
                Shape::Path { .. } | Shape::Ring { .. } | Shape::Area(_) => {}
            }
        }
    }
}

/// La place d'un équipement ou d'un câble sur le plan. `None` s'il ne se voit pas.
pub fn place(session: &Session, id: &ObjectId) -> Option<kyf_scene::Rect> {
    let place = session.place(id)?;
    let view = session.view();
    Some(kyf_scene::Rect::from_points(
        view.to_plan(place.min),
        view.to_plan(place.max),
    ))
}
