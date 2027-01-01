//! La petite barre d'une zone choisie : son nom, sa sorte, sa couleur et sa forme, son cadenas, sa corbeille (planche 2L).

use super::{Named, Near, Rename, Spot, place_on, refused, write};
use crate::areas::{self, SAMPLE};
use crate::theme::{Palette, TEXT, regular, shadow};
use crate::widgets::{
    Button, Field, GAP, Glyph, HEIGHT, ISLAND_PAD, Look, announce, bound, panel_frame, rule, strip,
    strip_width,
};
use eframe::egui::{self, Context, Id, Pos2, Rect, Response, Sense, Ui, Vec2, accesskit::Role, pos2, vec2};
use kyf_app::AreaSetting;
use kyf_app::area_texts;
use kyf_app::model::{Area, ObjectId};
use kyf_app::session::Session;
use kyf_scene::Point;

/// Largeur du nom.
const FIELD: f32 = 150.0;
/// Entre le nom et la sorte.
const AFTER: f32 = 4.0;
/// Entre la zone et la barre.
const AWAY: f32 = 12.0;
/// Au moins, quand la place manque dessous.
const CLOSE: f32 = 4.0;
/// En dessous de cette largeur de fenêtre, elle a deux rangées, et cette largeur.
const NARROW: f32 = 620.0;
const DOUBLE: f32 = 240.0;

/// Ce que demande la petite barre.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Change {
    /// Régler la zone.
    Set(AreaSetting),
    /// La retirer.
    Remove,
}

impl Rename {
    /// Ouvre le nom d'une zone dans sa petite barre, tout choisi. Ce qui reste à lire de cette image est pour lui.
    pub fn open_area(&mut self, ctx: &Context, area: &ObjectId, name: &str) -> Option<Named> {
        self.open_in(ctx, area, name, Spot::Area)
    }

    /// Où est la petite barre d'une zone, si elle se voit.
    pub fn area_place(&self) -> Option<Rect> {
        self.area_bar
    }

    /// Elle ne se voit pas, jusqu'à ce que [`Rename::area_bar`] la pose.
    pub fn hide_area(&mut self) {
        self.area_bar = None;
    }

    /// Pose la petite barre de la zone choisie, si elle est seule. `free` : ce que les barres laissent du plan. Rend le nom à garder, et
    /// ce que demande un bouton.
    pub fn area_bar(
        &mut self,
        ui: &Ui,
        palette: &Palette,
        session: &Session,
        (corner, free): (Pos2, Rect),
    ) -> Option<(Option<Named>, Option<Change>)> {
        let area = session.selected_area()?;
        let is_writing = self
            .editing
            .as_ref()
            .is_some_and(|editing| editing.spot == Spot::Area && editing.device == area.id);
        let is_double = ui.max_rect().width() < NARROW;
        let parts = Parts::new(area);
        let others = strip_width(ui, parts.all().iter().map(Option::as_ref));
        let size = if is_double {
            vec2(DOUBLE, 2.0 * HEIGHT + 2.0 * ISLAND_PAD + AFTER)
        } else {
            vec2(others + FIELD + AFTER + GAP, HEIGHT + 2.0 * ISLAND_PAD)
        };
        let place = place_on(corner, &session.place_of_area(area));
        let at = self.beside_area(&area.id, session, (corner, place), size, (free, is_writing))?;
        self.area_bar = Some(Rect::from_min_size(at, size));
        let named = if is_writing { self.keys(ui.ctx()) } else { None };
        let mut change = None;
        egui::Area::new(Id::unique("Zone choisie"))
            .accessible_name("Zone choisie")
            .role(Role::Group)
            .fixed_pos(at)
            .fade_in(false)
            .show(ui.ctx(), |ui| {
                panel_frame(palette).shadow(shadow(palette)).show(ui, |ui| {
                    if is_double {
                        ui.spacing_mut().item_spacing.y = AFTER;
                        ui.vertical(|ui| {
                            let width = DOUBLE - 2.0 * ISLAND_PAD;
                            self.area_name(ui, palette, area, width, is_writing);
                            strip(ui, |ui| change = parts.show(ui, palette, area));
                        });
                    } else {
                        strip(ui, |ui| {
                            self.area_name(ui, palette, area, FIELD, is_writing);
                            ui.add_space(AFTER);
                            change = parts.show(ui, palette, area);
                        });
                    }
                });
                bound(ui);
            });
        Some((named, change))
    }

    fn area_name(&mut self, ui: &mut Ui, palette: &Palette, area: &Area, width: f32, is_writing: bool) {
        let (place, _) = ui.allocate_exact_size(vec2(width, HEIGHT), Sense::hover());
        let place = place.shrink2(vec2(0.0, 2.0));
        if let Some(editing) = self.editing.as_mut().filter(|_| is_writing) {
            editing.field = place;
            write(ui, palette, editing, place, regular(TEXT));
            if let Some(why) = editing.refusal.clone() {
                refused(ui, palette, place, &why);
                announce(ui, "refusé", place.min, &why);
            }
            return;
        }
        let mut text = area.name.clone();
        let field = Field::new(Spot::Area.id(), Spot::Area.label()).most(Spot::Area.most());
        if field.show(ui, palette, place, &mut text).has_focus() {
            self.start(&area.id, &area.name, Spot::Area);
            ui.ctx().request_repaint();
        }
    }

    /// Où tient la barre : dessous, dessus, puis à l'intérieur, là où elle cache le moins. Elle y reste tant que rien ne bouge. `stays` :
    /// on y écrit, elle se montre même sans aucune de ces places.
    pub(super) fn beside_area(
        &mut self,
        id: &ObjectId,
        session: &Session,
        (corner, area): (Pos2, Rect),
        size: Vec2,
        (free, stays): (Rect, bool),
    ) -> Option<Pos2> {
        if !free.intersects(area) && !stays {
            return None;
        }
        let most = (free.right() - size.x).max(free.left());
        let across = area.left().clamp(free.left(), most);
        let seen = area.intersect(free);
        // Son titre est parfois au-dessus d'elle : on y lit encore son nom.
        let zone = session.selected_area();
        let title = zone.and_then(|area| session.title_place(area));
        let title = title.map_or(area.top(), |title| place_on(corner, &title).top());
        let all = [
            pos2(across, area.bottom() + AWAY),
            pos2(across, area.top().min(title) - AWAY - size.y),
            pos2(seen.left() + AWAY, seen.bottom() - AWAY - size.y),
        ];
        let fits = |at: Pos2| free.contains_rect(Rect::from_min_size(at, size));
        let mut all = all.map(|at| Some(at).filter(|at| fits(*at)));
        // Dans une note, elle cacherait le texte que l'on vient de choisir.
        if zone.is_none() && seen.height() < 4.0 * size.y {
            all[2] = None;
        }
        if all[0].is_none() {
            // Un peu plus serrée, au ras de la barre du bas, plutôt qu'au-dessus de ce qui s'y lit.
            let at = pos2(across, free.bottom() + AWAY - CLOSE - size.y);
            let gap = at.y - area.bottom();
            all[0] = Some(at).filter(|at| (CLOSE..AWAY).contains(&gap) && fits(pos2(at.x, at.y - AWAY)));
        }
        let fallback = || {
            let low = (free.bottom() - size.y).max(free.top());
            pos2(across, (area.bottom() + AWAY).clamp(free.top(), low))
        };
        let before = self.near.take_if(|near| near.device == *id);
        let seen = (session.plan().version(), session.view(), area, free, [size; 2]);

        if let Some(near) = before.filter(|near| near.seen == seen) {
            let at = self.near.insert(near).at.and_then(|(side, _)| all[side]);
            return Some(at.unwrap_or_else(fallback));
        }
        let hides = |at: Pos2| {
            let place = Rect::from_min_size(at, size).translate(-corner.to_vec2());
            let point = |pos: Pos2| Point::new(f64::from(pos.x), f64::from(pos.y));
            session.hidden_by(&kyf_scene::Rect::from_points(point(place.min), point(place.max)))
        };
        let costs = all.iter().enumerate();
        let costs = costs.filter_map(|(side, at)| Some((side, hides((*at)?))));
        // Autant d'un côté que de l'autre : le premier, dessous.
        let best = costs.min_by(|(_, (a, b)), (_, (c, d))| a.total_cmp(c).then(b.total_cmp(d)));
        let at = best.map(|(side, _)| (side, true));
        self.near = Some(Near {
            device: id.clone(),
            seen,
            at,
        });
        Some(at.and_then(|(side, _)| all[side]).unwrap_or_else(fallback))
    }
}

/// Les boutons après le nom.
struct Parts {
    color: String,
    kind: (String, &'static str),
    locked: bool,
}

impl Parts {
    fn new(area: &Area) -> Self {
        Self {
            color: area_texts::color_of(area),
            kind: (area_texts::kind_of(area), area_texts::kind(area.kind)),
            locked: area.locked,
        }
    }

    /// Dans l'ordre ; `None` : un filet.
    fn all(&self) -> [Option<Button<'_>>; 5] {
        let (glyph, hold) = if self.locked {
            (Glyph::Lock, area_texts::UNLOCK)
        } else {
            (Glyph::Unlock, area_texts::LOCK)
        };
        [
            Some(
                Button::text(&self.kind.0, Look::Bare)
                    .shows(self.kind.1)
                    .tip(area_texts::KIND)
                    .opens_list(),
            ),
            Some(
                Button::text(&self.color, Look::Bare)
                    .shows("")
                    .indent(SAMPLE.x)
                    .tip(&self.color)
                    .opens_list(),
            ),
            None,
            Some(Button::glyph(hold, glyph)),
            Some(Button::glyph("Retirer la zone", Glyph::Trash).tip("Retirer la zone (Suppr)")),
        ]
    }

    fn show(&self, ui: &mut Ui, palette: &Palette, area: &Area) -> Option<Change> {
        let mut shown: Vec<Response> = Vec::new();
        for (rank, button) in self.all().into_iter().enumerate() {
            let Some(button) = button else {
                rule(ui, palette);
                continue;
            };
            let response = button.show(ui, palette);
            if rank == 1 {
                let center = pos2(
                    response.rect.left() + 9.0 + SAMPLE.x / 2.0,
                    response.rect.center().y,
                );
                let token = kyf_app::area_token(area);
                areas::sample(ui.painter(), palette, token, center, response.hovered());
            }
            shown.push(response);
        }
        let [kind, color, lock, remove] = &shown[..] else {
            return None;
        };
        let setting = areas::kinds(kind, palette, area);
        let setting = setting.or_else(|| areas::colors(color, palette, area));
        let lock = lock.clicked().then_some(AreaSetting::Locked(!area.locked));
        let setting = setting.or(lock).map(Change::Set);
        setting.or_else(|| remove.clicked().then_some(Change::Remove))
    }
}
