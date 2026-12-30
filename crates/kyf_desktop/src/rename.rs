//! Changer le nom d'un équipement : sur place (F2, double clic), ou dans la petite barre près de lui (planche 2C).

use crate::theme::{Palette, SMALL, TEXT, background, regular, shadow, strong};
use crate::widgets::{Button, Field, Glyph, HEIGHT, Look, announce, bound, enter_field, panel_frame, strip};
use eframe::egui::{
    self, Color32, Id, Key, Modifiers, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, accesskit::Role, pos2, vec2,
};
use kyf_app::model::{MAX_NAME, ObjectId};
use kyf_app::plan::Version;
use kyf_app::session::Session;
use kyf_scene::label::{NAME_SIZE, Side, text_size};
use kyf_scene::{Point, View};

/// Taille du nom dans le champ, au moins : de loin, il reste lisible.
const SMALLEST: f32 = 12.0;
/// Largeur du champ : au moins, au plus.
const FIELD: (f32, f32) = (96.0, 260.0);
/// Ce que le champ ajoute au texte : de chaque côté, puis en haut et en bas.
const FIELD_PAD: (f32, f32) = (4.0, 5.0);
/// Largeur du nom dans la petite barre.
const BAR_FIELD: f32 = 116.0;
/// Entre un équipement et la petite barre : son relief et son cadre, puis sa poignée quand elle est de côté.
const AWAY: (f32, f32) = (20.0, 28.0);
/// Entre le champ et la phrase du refus.
const REFUSAL: f32 = 5.0;
/// Ce que dit le champ au lecteur d'écran.
const NAME: &str = "Nom de l'équipement";
/// La bulle de « Connecter ».
const CONNECT: &str = "Connecter : tirer un câble de cet équipement (C)";

/// Où l'on écrit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Spot {
    /// À la place du nom, sur le plan.
    Plan,
    /// Dans la petite barre.
    Bar,
}

struct Editing {
    device: ObjectId,
    spot: Spot,
    text: String,
    /// Pourquoi le nom est refusé.
    refusal: Option<String>,
    is_new: bool,
    /// Le champ est à l'écran depuis la dernière image.
    is_shown: bool,
    /// Sa place.
    field: Rect,
}

/// Ce qui se passe ensuite.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Then {
    /// Le clavier revient à l'équipement.
    Back,
    /// Le nom de l'équipement suivant s'ouvre, ou du précédent.
    Next { forward: bool },
    /// Un clic ailleurs : le clavier ne revient pas.
    Leave,
}

/// Un nom à garder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Named {
    pub device: ObjectId,
    pub name: String,
    pub then: Then,
}

/// Le nom en train de changer, s'il y en a un.
#[derive(Default)]
pub struct Rename {
    editing: Option<Editing>,
    /// Où est la petite barre.
    near: Beside,
}

/// La place d'une petite barre près de ce qui est choisi.
#[derive(Default)]
pub struct Beside(Option<Near>);

/// De quel côté de l'objet est la petite barre, et pour quoi ce côté a été choisi.
struct Near {
    object: ObjectId,
    seen: (Version, View, Rect, Rect),
    side: usize,
}

/// Près de quoi une petite barre se pose.
pub struct Around<'a> {
    pub object: &'a ObjectId,
    /// Sa place dans la fenêtre.
    pub place: Rect,
    /// Il monte : dessus ou dessous, la barre serait sur lui.
    pub climbs: bool,
    /// Le coin du plan.
    pub corner: Pos2,
}

impl Beside {
    /// Où tient la petite barre : du côté où elle cache le moins d'équipements, puis d'étiquettes. Elle y reste tant que rien ne
    /// bouge, et à égalité. `None` si l'objet n'est pas à l'écran, ou si aucun côté n'a la place.
    pub fn find(
        &mut self,
        session: &Session,
        around: &Around<'_>,
        size: egui::Vec2,
        free: Rect,
    ) -> Option<Pos2> {
        let Around {
            object,
            place: device,
            corner,
            climbs,
        } = *around;
        if !free.intersects(device) {
            return None;
        }
        let mut sides = sides(device, size, free);
        if climbs && (sides[2].is_some() || sides[3].is_some()) {
            sides[..2].fill(None);
        }
        let before = self.0.take_if(|near| near.object == *object);
        let seen = (session.plan().version(), session.view(), device, free);
        let known = before.as_ref().map(|near| near.side);
        if let Some(near) = before.filter(|near| near.seen == seen) {
            return sides[self.0.insert(near).side];
        }
        // Un équipement qui vient d'arriver attend le plan qui place son nom.
        if known.is_none() && session.draft().is_some() {
            return None;
        }
        let hides = |at: Pos2| {
            let place = Rect::from_min_size(at, size).translate(-corner.to_vec2());
            let point = |pos: Pos2| Point::new(f64::from(pos.x), f64::from(pos.y));
            session.hidden_by(&kyf_scene::Rect::from_points(point(place.min), point(place.max)))
        };
        let costs = sides.iter().enumerate();
        let costs = costs.filter_map(|(side, at)| Some((side, hides((*at)?))));
        let (side, _) = costs.min_by(|(one, (a, b)), (two, (c, d))| {
            let moves = |side: &usize| known.is_some_and(|known| known != *side);
            let order = a.total_cmp(c).then(b.total_cmp(d));
            order.then(moves(one).cmp(&moves(two)))
        })?;
        self.0 = Some(Near {
            object: object.clone(),
            seen,
            side,
        });
        sides[side]
    }
}

impl Rename {
    /// Vrai si l'on écrit un nom.
    pub fn is_open(&self) -> bool {
        self.editing.is_some()
    }

    /// Vrai si l'on écrit un nom sur le plan.
    pub fn is_on_plan(&self) -> bool {
        self.editing
            .as_ref()
            .is_some_and(|editing| editing.spot == Spot::Plan)
    }

    /// Ouvre le nom d'un équipement sur le plan, tout choisi.
    pub fn open(&mut self, device: &ObjectId, name: &str) {
        self.start(device, name, Spot::Plan);
    }

    fn start(&mut self, device: &ObjectId, name: &str, spot: Spot) {
        self.editing = Some(Editing {
            device: device.clone(),
            spot,
            text: name.to_owned(),
            refusal: None,
            is_new: true,
            is_shown: false,
            field: Rect::NOTHING,
        });
    }

    /// Revient à l'ancien nom. Rend l'équipement dont on changeait le nom.
    pub fn close(&mut self) -> Option<ObjectId> {
        self.editing.take().map(|editing| editing.device)
    }

    /// À la fin d'une image : un champ qui n'a plus sa place à l'écran se ferme, et le nom d'avant reste.
    pub fn sweep(&mut self) {
        self.editing
            .take_if(|editing| !std::mem::take(&mut editing.is_shown) && !editing.is_new);
    }

    /// Le nom est refusé : le champ reste ouvert, et dit pourquoi.
    pub fn refuse(&mut self, why: String) {
        if let Some(editing) = &mut self.editing {
            editing.refusal = Some(why);
            editing.is_new = true;
        }
    }

    /// À donner avant que le plan ne voie le clic : appuyer ailleurs garde le nom, ou l'ancien s'il ne reste rien.
    pub fn left(&mut self, ui: &Ui) -> Option<Named> {
        let editing = self.editing.as_ref()?;
        let is_away = ui.input(|input| {
            input.events.iter().any(|event| {
                let egui::Event::PointerButton { pos, pressed, .. } = event else {
                    return false;
                };
                *pressed && !editing.field.contains(*pos)
            })
        });
        if is_away { self.leave() } else { None }
    }

    /// Ferme le champ. Rend le nom à garder ; s'il ne reste rien d'écrit, l'ancien reste.
    pub fn leave(&mut self) -> Option<Named> {
        let editing = self.editing.take()?;
        (!editing.text.trim().is_empty()).then_some(Named {
            device: editing.device,
            name: editing.text,
            then: Then::Leave,
        })
    }

    /// Les touches du champ, prises avant lui.
    fn keys(&self, ui: &Ui, id: Id) -> Option<Named> {
        let editing = self.editing.as_ref()?;
        if !ui.memory(|memory| memory.has_focus(id)) {
            return None;
        }
        let then = ui.input_mut(|input| {
            if input.consume_key(Modifiers::NONE, Key::Enter) {
                Some(Then::Back)
            } else if input.consume_key(Modifiers::SHIFT, Key::Tab) {
                Some(Then::Next { forward: false })
            } else if input.consume_key(Modifiers::NONE, Key::Tab) {
                Some(Then::Next { forward: true })
            } else {
                None
            }
        });
        Some(Named {
            device: editing.device.clone(),
            name: editing.text.clone(),
            then: then?,
        })
    }

    /// Pose le champ sur le plan, s'il est ouvert. `corner` : le coin du plan. Rend le nom à garder.
    pub fn show(&mut self, ui: &Ui, palette: &Palette, session: &Session, corner: Pos2) -> Option<Named> {
        let id = Id::unique("Nom sur le plan");
        let is_known = |editing: &Editing| session.document().device(&editing.device).is_some();
        self.editing.take_if(|editing| !is_known(editing));
        let named = self.keys(ui, id);
        let editing = self
            .editing
            .as_mut()
            .filter(|editing| editing.spot == Spot::Plan)?;
        let size = (text_size(NAME_SIZE, session.view().zoom) as f32).max(SMALLEST);
        let font = strong(size);
        let wide = ui
            .painter()
            .layout_no_wrap(editing.text.clone(), font.clone(), Color32::PLACEHOLDER);
        let (pad, over) = FIELD_PAD;
        let width = (wide.size().x + 2.0 * pad + 4.0).clamp(FIELD.0, FIELD.1);
        let line = wide.size().y;
        let field = vec2(width, line + 2.0 * over);
        let on_window = |place: &kyf_scene::Rect| place_on(corner, place);
        // Le texte ne bouge pas : il est dans le champ là où il était sur le plan.
        let name = session
            .name_place()
            .map(|(side, place)| (side, on_window(&place)));
        let device = session.place(&editing.device).map(|place| on_window(&place))?;
        let at = match name {
            Some((Side::Right, name)) => pos2(name.left() - pad, name.top() - over),
            Some((Side::Left, name)) => pos2(name.right() + pad - width, name.top() - over),
            Some((_, name)) => pos2(name.center().x - width / 2.0, name.top() - over),
            None => pos2(device.center().x - width / 2.0, device.bottom() + 4.0),
        };
        let screen = ui.max_rect().shrink(4.0);
        let at = pos2(
            at.x.min(screen.right() - width).max(screen.left()),
            at.y.min(screen.bottom() - field.y).max(screen.top()),
        );
        let place = Rect::from_min_size(at, field);
        editing.field = place;
        let refusal = editing.refusal.clone();
        egui::Area::new(Id::unique("Renommer"))
            .accessible_name("Renommer")
            .role(Role::Group)
            .fixed_pos(at)
            .constrain(false)
            .fade_in(false)
            .show(ui.ctx(), |ui| {
                ui.allocate_exact_size(field, Sense::hover());
                if let Some((_, name)) = name {
                    // L'adresse, sous le nom, ne dépasse pas du champ.
                    let painter = ui.ctx().layer_painter(ui.layer_id());
                    painter.rect_filled(name, 0, background(ui.ctx()));
                }
                write(ui, palette, editing, id, place, font);
                if let Some(why) = &refusal {
                    refused(ui, palette, place, why);
                }
            });
        announce(
            ui,
            "refusé",
            ui.max_rect().min,
            refusal.as_deref().unwrap_or_default(),
        );
        named
    }

    /// Pose la petite barre près de l'équipement choisi, s'il est seul. `free` : ce que les barres laissent du plan. Rend le nom à
    /// garder, et vrai si « Connecter » est cliqué.
    pub fn bar(
        &mut self,
        ui: &Ui,
        palette: &Palette,
        session: &Session,
        corner: Pos2,
        free: Rect,
    ) -> Option<(Option<Named>, bool)> {
        let device = session.selected()?;
        let around = Around {
            object: &device.id,
            place: place_on(corner, &session.place(&device.id)?),
            climbs: false,
            corner,
        };
        let id = Id::unique("Nom dans la barre");
        let connect = Button::text("Connecter", Look::Bare)
            .with(Glyph::Cable)
            .tip(CONNECT);
        let size = vec2(BAR_FIELD + 9.0 + connect.needs(ui), HEIGHT) + egui::Vec2::splat(10.0);
        let is_writing = self
            .editing
            .as_ref()
            .is_some_and(|editing| editing.spot == Spot::Bar);
        let at = self.near.find(session, &around, size, free)?;
        let named = if is_writing { self.keys(ui, id) } else { None };
        let mut connects = false;
        egui::Area::new(Id::unique("Équipement choisi"))
            .accessible_name("Équipement choisi")
            .role(Role::Group)
            .fixed_pos(at)
            .fade_in(false)
            .show(ui.ctx(), |ui| {
                panel_frame(palette).shadow(shadow(palette)).show(ui, |ui| {
                    strip(ui, |ui| {
                        let (place, _) = ui.allocate_exact_size(vec2(BAR_FIELD, HEIGHT), Sense::hover());
                        let place = place.shrink2(vec2(0.0, 2.0));
                        if let Some(editing) = self.editing.as_mut().filter(|_| is_writing) {
                            editing.field = place;
                            write(ui, palette, editing, id, place, regular(TEXT));
                            if let Some(why) = editing.refusal.clone() {
                                refused(ui, palette, place, &why);
                                announce(ui, "refusé", place.min, &why);
                            }
                        } else {
                            let mut text = device.name.clone();
                            let field = Field::new(id, NAME).most(MAX_NAME).keeps_tab();
                            let response = field.show(ui, palette, place, &mut text);
                            if response.has_focus() {
                                self.start(&device.id, &device.name, Spot::Bar);
                                ui.ctx().request_repaint();
                            }
                        }
                        ui.add_space(8.0);
                        connects = connect.show(ui, palette).clicked();
                    });
                });
                bound(ui);
            });
        Some((named, connects))
    }
}

/// Une place de l'écran, dans la fenêtre.
pub fn place_on(corner: Pos2, place: &kyf_scene::Rect) -> Rect {
    let pos = |point: Point| corner + vec2(point.x as f32, point.y as f32);
    Rect::from_min_max(pos(place.min), pos(place.max))
}

/// Les places de la petite barre autour d'un équipement : dessus, dessous, à droite, à gauche. `None` là où elle ne tient pas.
fn sides(device: Rect, size: egui::Vec2, free: Rect) -> [Option<Pos2>; 4] {
    let middle = device.center() - size / 2.0;
    // Au-dessus ou au-dessous, elle peut glisser de côté.
    let across = middle.x.min(free.right() - size.x).max(free.left());
    let all = [
        pos2(across, device.top() - AWAY.0 - size.y),
        pos2(across, device.bottom() + AWAY.0),
        pos2(device.right() + AWAY.1, middle.y),
        pos2(device.left() - AWAY.1 - size.x, middle.y),
    ];
    all.map(|at| Some(at).filter(|at| free.contains_rect(Rect::from_min_size(*at, size))))
}

/// Le champ, son texte tout choisi la première fois.
fn write(ui: &mut Ui, palette: &Palette, editing: &mut Editing, id: Id, place: Rect, font: egui::FontId) {
    if editing.is_new && !ui.is_sizing_pass() {
        // Le clic qui l'ouvre est hors de lui : à cette image, le champ rendrait aussitôt le clavier.
        if !ui.input(|input| input.pointer.any_click()) {
            editing.is_new = false;
            enter_field(ui, id, &editing.text, true);
        }
        ui.ctx().request_repaint();
    }
    editing.is_shown = true;
    let (pad, _) = FIELD_PAD;
    let field = Field::new(id, NAME)
        .font(font)
        .room(pad, pad)
        .most(MAX_NAME)
        .keeps_tab();
    let field = field.wrong(editing.refusal.is_some());
    if field.show(ui, palette, place, &mut editing.text).changed() {
        editing.refusal = None;
    }
}

/// La phrase du refus, sous le champ ; au-dessus en bas de la fenêtre.
fn refused(ui: &Ui, palette: &Palette, field: Rect, why: &str) {
    let screen = ui.ctx().content_rect().shrink(4.0);
    let painter = ui.ctx().layer_painter(ui.layer_id());
    let galley = painter.layout_no_wrap(why.to_owned(), regular(SMALL), palette.alert);
    let size = galley.size() + vec2(16.0, 10.0);
    let below = field.bottom() + REFUSAL;
    let top = if below + size.y <= screen.bottom() {
        below
    } else {
        field.top() - REFUSAL - size.y
    };
    let left = field.left().min(screen.right() - size.x).max(screen.left());
    let place = Rect::from_min_size(pos2(left, top), size);
    let line = Stroke::new(1.0, palette.alert);
    painter.rect(
        place,
        crate::theme::RADIUS_TOUCH,
        palette.surface,
        line,
        StrokeKind::Inside,
    );
    painter.galley(place.min + vec2(8.0, 5.0), galley, palette.alert);
}
