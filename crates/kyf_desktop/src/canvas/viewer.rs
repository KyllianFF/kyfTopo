//! Un schéma que l'on regarde sans pouvoir le modifier, avec des objets entourés.

use super::{Brush, MARGIN, Mesh, Screen, grid, notes, on_window};
use crate::drawings::Drawings;
use crate::relief::Relief;
use crate::settings;
use crate::theme::Palette;
use eframe::egui::{Rect, Stroke, StrokeKind, Theme, Ui};
use kyf_app::device_side;
use kyf_app::focus::{Focus, Target};
use kyf_app::model::{DeviceSize, ObjectId};
use kyf_app::session::Session;
use kyf_scene::{Item, Shape, Token};
use std::collections::{HashMap, HashSet};

/// Entre un objet et le cadre qui l'entoure.
const AROUND: f32 = 4.0;
/// L'épaisseur du cadre de l'objet dont on parle, puis des autres.
const NOW: f32 = 3.0;
const OTHER: f32 = 1.5;
/// La bande sous le câble dont on parle, puis sous les autres : ce qu'elle ajoute à son trait.
const BAND: (f32, f32) = (14.0, 5.0);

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
        brush.layer(shown.iter().map(|one| (one.item, one.target, 1.0)));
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

/// La place d'un équipement ou d'un câble sur le plan. `None` s'il ne se voit pas.
pub fn place(session: &Session, id: &ObjectId) -> Option<kyf_scene::Rect> {
    let place = session.place(id)?;
    let view = session.view();
    Some(kyf_scene::Rect::from_points(
        view.to_plan(place.min),
        view.to_plan(place.max),
    ))
}
