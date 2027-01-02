//! Changer le nom d'un équipement : sur place (F2, double clic), ou dans la petite barre près de lui (planche 2C).

use crate::theme::{Palette, SMALL, TEXT, background, regular, shadow, strong};
use crate::widgets::{
    Button, Field, GAP, Glyph, HEIGHT, Look, announce, bound, catch_up, enter_field, panel_frame, strip,
};
use eframe::egui::{
    self, Color32, Context, Event, Id, Key, LayerId, Modifiers, Order, Pos2, Rect, Sense, Stroke, StrokeKind,
    Ui,
    accesskit::Role,
    pos2,
    text::{CCursor, CCursorRange},
    vec2,
};
use kyf_app::model::{MAX_AREA_NAME, MAX_NAME, ObjectId};
use kyf_app::plan::Version;
use kyf_app::session::Session;
use kyf_app::shortcuts::{self, Action};
use kyf_scene::label::{NAME_SIZE, Side, text_size};
use kyf_scene::{Point, View};

mod area;
mod note;

pub use area::Change as AreaChange;
pub use note::Change as NoteChange;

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
/// La petite barre.
const BAR: &str = "Équipement choisi";
/// La bulle de « Connecter ».
const CONNECT: &str = "Connecter : tirer un câble de cet équipement (C)";

/// Où l'on écrit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Spot {
    /// À la place du nom, sur le plan.
    Plan,
    /// Dans la petite barre.
    Bar,
    /// Dans celle d'une zone.
    Area,
}

impl Spot {
    /// Le nom du champ pour egui.
    fn id(self) -> Id {
        Id::unique(match self {
            Self::Plan => "Nom sur le plan",
            Self::Bar => "Nom dans la barre",
            Self::Area => "Nom de la zone",
        })
    }

    /// Ce que dit le champ au lecteur d'écran.
    fn label(self) -> &'static str {
        match self {
            Self::Plan | Self::Bar => NAME,
            Self::Area => "Nom de la zone",
        }
    }

    /// Les signes qu'il prend, au plus.
    fn most(self) -> usize {
        match self {
            Self::Plan | Self::Bar => MAX_NAME,
            Self::Area => MAX_AREA_NAME,
        }
    }
}

struct Editing {
    device: ObjectId,
    spot: Spot,
    text: String,
    /// Le nom du schéma.
    value: String,
    /// Pourquoi le nom est refusé.
    refusal: Option<String>,
    is_new: bool,
    /// Son texte a été tapé avant qu'il n'arrive : le curseur va à la fin, au lieu de tout choisir.
    is_typed: bool,
    /// Le champ est à l'écran depuis la dernière image, ou vient de s'ouvrir.
    is_shown: bool,
    /// Sa place.
    field: Rect,
}

impl Editing {
    /// Écrit ce qui est tapé dans ces événements, que le champ ne verra pas : il n'est pas encore là, ou il se ferme.
    fn catch_up(&mut self, ctx: &Context, events: &[Event]) {
        let id = self.spot.id();
        let end = CCursor::new(self.text.chars().count());
        let chosen = if self.is_new {
            let start = if self.is_typed { end } else { CCursor::new(0) };
            Some(CCursorRange::two(start, end))
        } else if ctx.memory(|memory| memory.has_focus(id)) {
            None
        } else {
            return;
        };
        self.is_typed |= catch_up(ctx, id, &mut self.text, chosen, self.spot.most(), events);
    }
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
    /// Le dernier champ quitté avait changé.
    had_typed: bool,
    /// Où est la petite barre.
    near: Option<Near>,
    /// Celle d'une zone, si elle se voit.
    area_bar: Option<Rect>,
}

/// Ce que montre la petite barre.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Small {
    /// Le nom et « Connecter », puis « Propriétés » s'il y a la place.
    Offers,
    /// Le nom et « Connecter ».
    Usual,
    /// Le tiroir est ouvert et dit déjà tout : rien ne doit être caché. Le dessin de « Connecter » seul s'il le faut, ou rien.
    Discreet,
}

/// De quel côté de l'équipement est la petite barre, et pour quoi ce côté a été choisi.
struct Near {
    device: ObjectId,
    seen: (Version, View, Rect, Rect, [egui::Vec2; 2]),
    /// Le côté, et s'il est pour la première de ses deux tailles. `None` : elle cacherait quelque chose partout.
    at: Option<(usize, bool)>,
    /// Dessus ou dessous, où est son bord gauche depuis le milieu de l'équipement : elle le garde quand un bouton s'en va ou revient.
    left: Option<f32>,
}

impl Rename {
    /// Vrai si l'on écrit un nom.
    pub fn is_open(&self) -> bool {
        self.editing.is_some()
    }

    /// Vrai si un nom a changé sans être encore écrit.
    pub fn is_typing(&self) -> bool {
        self.editing
            .as_ref()
            .is_some_and(|editing| editing.text != editing.value)
    }

    /// Vrai si le dernier champ quitté avait changé, que cela se soit écrit ou non.
    pub fn had_typed(&self) -> bool {
        self.had_typed
    }

    /// Vrai si l'on écrit un nom sur le plan.
    pub fn is_on_plan(&self) -> bool {
        self.editing
            .as_ref()
            .is_some_and(|editing| editing.spot == Spot::Plan)
    }

    /// La place du nom qui s'écrit, et du refus s'il y en a un.
    pub fn place(&self) -> Option<(&ObjectId, Rect)> {
        let editing = self.editing.as_ref()?;
        let refusal = if editing.refusal.is_some() { 32.0 } else { 0.0 };
        Some((&editing.device, editing.field.expand2(vec2(0.0, refusal))))
    }

    /// Ouvre le nom d'un équipement sur le plan, tout choisi. Ce qui reste à lire de cette image est pour lui. Rend le nom à garder,
    /// si Entrée ou Tab est déjà venue.
    pub fn open(&mut self, ctx: &Context, device: &ObjectId, name: &str) -> Option<Named> {
        self.open_in(ctx, device, name, Spot::Plan)
    }

    fn open_in(&mut self, ctx: &Context, device: &ObjectId, name: &str, spot: Spot) -> Option<Named> {
        self.start(device, name, spot);
        let named = self.keys(ctx);
        if named.is_none()
            && let Some(editing) = &mut self.editing
        {
            let is_typed = |event: &Event| {
                let is_text = matches!(event, Event::Text(_) | Event::Paste(_));
                is_text || matches!(event, Event::Key { pressed: true, .. })
            };
            let events = ctx.input_mut(|input| {
                let (typed, rest): (Vec<_>, Vec<_>) =
                    std::mem::take(&mut input.events).into_iter().partition(is_typed);
                input.events = rest;
                typed
            });
            editing.catch_up(ctx, &events);
        }
        named
    }

    fn start(&mut self, device: &ObjectId, name: &str, spot: Spot) {
        self.editing = Some(Editing {
            device: device.clone(),
            spot,
            text: name.to_owned(),
            value: name.to_owned(),
            refusal: None,
            is_new: true,
            is_typed: false,
            is_shown: true,
            field: Rect::NOTHING,
        });
    }

    /// Revient à l'ancien nom. Rend l'équipement dont on changeait le nom.
    pub fn close(&mut self) -> Option<ObjectId> {
        self.editing.take().map(|editing| editing.device)
    }

    /// À la fin d'une image : un champ qui n'a plus sa place à l'écran se ferme. Rend le nom à garder, comme pour un clic ailleurs.
    pub fn sweep(&mut self, ctx: &Context) -> Option<Named> {
        let is_shown = std::mem::take(&mut self.editing.as_mut()?.is_shown);
        if is_shown {
            None
        } else {
            self.leave(ctx, usize::MAX)
        }
    }

    /// Le nom est refusé : le champ reste ouvert, et dit pourquoi.
    pub fn refuse(&mut self, why: String) {
        if let Some(editing) = &mut self.editing {
            editing.refusal = Some(why);
            (editing.is_new, editing.is_typed) = (true, false);
        }
    }

    /// À donner avant que le plan ne voie le clic : appuyer ailleurs garde le nom, ou l'ancien s'il ne reste rien.
    pub fn left(&mut self, ui: &Ui) -> Option<Named> {
        let editing = self.editing.as_ref()?;
        let away = ui.input(|input| {
            input.events.iter().position(|event| {
                let Event::PointerButton { pos, pressed, .. } = event else {
                    return false;
                };
                *pressed && !editing.field.contains(*pos)
            })
        });
        self.leave(ui.ctx(), away?)
    }

    /// Ferme le champ, avec ce qui est tapé dans les `count` premiers événements de cette image. Rend le nom à garder ; s'il ne reste
    /// rien d'écrit, l'ancien reste.
    pub fn leave(&mut self, ctx: &Context, count: usize) -> Option<Named> {
        let mut editing = self.editing.take()?;
        let events: Vec<Event> = ctx.input(|input| input.events.iter().take(count).cloned().collect());
        editing.catch_up(ctx, &events);
        self.had_typed = editing.text != editing.value;
        // Une zone peut ne pas avoir de nom.
        (!editing.text.trim().is_empty() || editing.spot == Spot::Area).then_some(Named {
            device: editing.device,
            name: editing.text,
            then: Then::Leave,
        })
    }

    /// Les touches du champ, prises avant lui, avec ce qui est tapé à la même image juste avant elles.
    fn keys(&mut self, ctx: &Context) -> Option<Named> {
        let editing = self.editing.as_mut()?;
        let spot = editing.spot;
        if !editing.is_new && !ctx.memory(|memory| memory.has_focus(spot.id())) {
            return None;
        }
        let closes = |event: &Event| match event {
            Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } if modifiers.matches_logically(Modifiers::NONE) => match (key, spot) {
                (Key::Enter, _) => Some(Then::Back),
                (Key::Tab, Spot::Plan) => Some(Then::Next {
                    forward: !modifiers.shift,
                }),
                // Le clavier passe au bouton suivant, ou au précédent : egui s'en charge.
                (Key::Tab, Spot::Bar | Spot::Area) => Some(Then::Leave),
                _ => None,
            },
            _ => None,
        };
        let (events, then) = ctx.input_mut(|input| {
            let mut all = input.events.iter().enumerate();
            let (rank, then) = all.find_map(|(rank, event)| Some((rank, closes(event)?)))?;
            Some((input.events.drain(..=rank).collect::<Vec<_>>(), then))
        })?;
        editing.catch_up(ctx, &events[..events.len() - 1]);
        Some(Named {
            device: editing.device.clone(),
            name: editing.text.clone(),
            then,
        })
    }

    /// Pose le champ sur le plan, s'il est ouvert. `corner` : le coin du plan. Rend le nom à garder.
    pub fn show(&mut self, ui: &Ui, palette: &Palette, session: &Session, corner: Pos2) -> Option<Named> {
        let is_known = |editing: &Editing| {
            session.document().device(&editing.device).is_some() || session.area(&editing.device).is_some()
        };
        self.editing.take_if(|editing| !is_known(editing));
        let named = self.keys(ui.ctx());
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
            .name_place(&editing.device)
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
                write(ui, palette, editing, place, font);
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

    /// Où tient la petite barre : du côté où elle cache le moins d'équipements, puis d'étiquettes. Elle y reste tant que rien ne
    /// bouge, et à égalité. `None` si l'équipement n'est pas à l'écran, ou si aucun côté n'a la place. Rend aussi vrai si elle prend la
    /// première de ces deux tailles, la plus grande : à condition de ne cacher aucun équipement de plus. `spares` : elle ne cache rien
    /// du tout, ou ne se montre pas.
    fn beside(
        &mut self,
        id: &ObjectId,
        session: &Session,
        (corner, device): (Pos2, Rect),
        sizes: [egui::Vec2; 2],
        (free, spares): (Rect, bool),
    ) -> Option<(Pos2, bool)> {
        if !free.intersects(device) {
            return None;
        }
        let before = self.near.take_if(|near| near.device == *id);
        let left = before.as_ref().and_then(|near| near.left);
        let sides = sizes.map(|size| sides(device, size, free, left));
        let seen = (session.plan().version(), session.view(), device, free, sizes);
        let placed = |(side, is_wide): (usize, bool)| Some((sides[usize::from(!is_wide)][side]?, is_wide));
        let known = before.as_ref().and_then(|near| near.at).map(|(side, _)| side);
        if let Some(near) = before.filter(|near| near.seen == seen) {
            return self.near.insert(near).at.and_then(placed);
        }
        // Un équipement qui vient d'arriver attend le plan qui place son nom.
        if known.is_none() && session.draft().is_some() {
            return None;
        }
        let hides = |at: Pos2, size: egui::Vec2| {
            let place = Rect::from_min_size(at, size).translate(-corner.to_vec2());
            let point = |pos: Pos2| Point::new(f64::from(pos.x), f64::from(pos.y));
            session.hidden_by(&kyf_scene::Rect::from_points(point(place.min), point(place.max)))
        };
        let best = |rank: usize| {
            let costs = sides[rank].iter().enumerate();
            let costs = costs.filter_map(|(side, at)| Some((side, hides((*at)?, sizes[rank]))));
            costs.min_by(|(one, (a, b)), (two, (c, d))| {
                let moves = |side: &usize| known.is_some_and(|known| known != *side);
                let order = a.total_cmp(c).then(b.total_cmp(d));
                order.then(moves(one).cmp(&moves(two)))
            })
        };
        let (wide, small) = (best(0), best(1));
        let at = if spares {
            let clean = |(side, cost): (usize, (f64, f64))| (cost == (0.0, 0.0)).then_some(side);
            let wide = wide.and_then(clean).map(|side| (side, true));
            wide.or_else(|| small.and_then(clean).map(|side| (side, false)))
        } else {
            let (small, cost) = small?;
            let wide = wide.filter(|(_, (devices, _))| *devices <= cost.0);
            Some(wide.map_or((small, false), |(side, _)| (side, true)))
        };
        let width = at.map(|(_, is_wide)| sizes[usize::from(!is_wide)].x);
        self.near = Some(Near {
            device: id.clone(),
            seen,
            at,
            left: left.or(width.map(|width| -width / 2.0)),
        });
        at.and_then(placed)
    }

    /// Ce que couvre la petite barre en ce moment.
    pub fn bar_place(ctx: &Context) -> Option<Rect> {
        let id = Id::unique(BAR);
        ctx.memory(|memory| {
            let is_seen = memory.areas().is_visible(&LayerId::new(Order::Middle, id));
            memory.area_rect(id).filter(|_| is_seen)
        })
    }

    /// À chaque image : un équipement qui n'est plus choisi n'a plus de bord à garder.
    pub fn follows(&mut self, session: &Session) {
        if let Some(near) = &mut self.near
            && !session.selection().contains(&near.device)
        {
            near.left = None;
        }
    }

    /// Pose la petite barre près de l'équipement choisi, s'il est seul. `free` : ce que les barres laissent du plan. Rend le nom à
    /// garder, et ce que demande le bouton cliqué.
    pub fn bar(
        &mut self,
        ui: &Ui,
        palette: &Palette,
        session: &Session,
        (corner, free): (Pos2, Rect),
        small: Small,
    ) -> Option<(Option<Named>, Option<Action>)> {
        let device = session.selected()?;
        let place = place_on(corner, &session.place(&device.id)?);
        let connect = Button::text("Connecter", Look::Bare)
            .with(Glyph::Cable)
            .tip(CONNECT);
        let line = shortcuts::of(Action::Properties);
        let (name, tip) = line.map_or(("", ""), |line| (line.name, line.tip));
        let open = Button::text(name, Look::Bare).tip(tip);
        let size = vec2(BAR_FIELD + 9.0 + connect.needs(ui), HEIGHT) + egui::Vec2::splat(10.0);
        let wide = size + vec2(open.needs(ui) + GAP, 0.0);
        let sign = Button::glyph(CONNECT, Glyph::Cable);
        let sizes = match small {
            Small::Offers => [wide, size],
            Small::Usual => [size, size],
            Small::Discreet => [size, vec2(sign.needs(ui), HEIGHT) + egui::Vec2::splat(10.0)],
        };
        let is_writing = self
            .editing
            .as_ref()
            .is_some_and(|editing| editing.spot == Spot::Bar);
        // Sans la place, « Propriétés » reste au clic droit.
        let (at, is_wide) = self.beside(
            &device.id,
            session,
            (corner, place),
            sizes,
            (free, small == Small::Discreet),
        )?;
        let offers = small == Small::Offers && is_wide;
        let is_sign = small == Small::Discreet && !is_wide;
        let named = if is_writing { self.keys(ui.ctx()) } else { None };
        // Tab sort du champ, même vide : l'ancien nom reste, comme pour un clic ailleurs.
        let is_blank = |named: &Named| named.then == Then::Leave && named.name.trim().is_empty();
        let named = named.map(|named| Named {
            name: if is_blank(&named) {
                device.name.clone()
            } else {
                named.name
            },
            ..named
        });
        let mut asked = None;
        egui::Area::new(Id::unique(BAR))
            .accessible_name(BAR)
            .role(Role::Group)
            .fixed_pos(at)
            .fade_in(false)
            .show(ui.ctx(), |ui| {
                panel_frame(palette).shadow(shadow(palette)).show(ui, |ui| {
                    strip(ui, |ui| {
                        if is_sign {
                            if sign.show(ui, palette).clicked() {
                                asked = Some(Action::Connect);
                            }
                            return;
                        }
                        let (place, _) = ui.allocate_exact_size(vec2(BAR_FIELD, HEIGHT), Sense::hover());
                        let place = place.shrink2(vec2(0.0, 2.0));
                        if let Some(editing) = self.editing.as_mut().filter(|_| is_writing) {
                            editing.field = place;
                            write(ui, palette, editing, place, regular(TEXT));
                            if let Some(why) = editing.refusal.clone() {
                                refused(ui, palette, place, &why);
                                announce(ui, "refusé", place.min, &why);
                            }
                        } else {
                            let mut text = device.name.clone();
                            let field = Field::new(Spot::Bar.id(), NAME).most(MAX_NAME);
                            let response = field.show(ui, palette, place, &mut text);
                            if response.has_focus() {
                                self.start(&device.id, &device.name, Spot::Bar);
                                ui.ctx().request_repaint();
                            }
                        }
                        ui.add_space(8.0);
                        if connect.show(ui, palette).clicked() {
                            asked = Some(Action::Connect);
                        }
                        if offers && open.show(ui, palette).clicked() {
                            asked = Some(Action::Properties);
                        }
                    });
                });
                bound(ui);
            });
        Some((named, asked))
    }
}

/// Une place de l'écran, dans la fenêtre.
pub fn place_on(corner: Pos2, place: &kyf_scene::Rect) -> Rect {
    let pos = |point: Point| corner + vec2(point.x as f32, point.y as f32);
    Rect::from_min_max(pos(place.min), pos(place.max))
}

/// Les places de la petite barre autour d'un équipement : dessus, dessous, à droite, à gauche. `None` là où elle ne tient pas.
/// `left` : son bord gauche depuis le milieu de l'équipement, s'il est déjà connu.
fn sides(device: Rect, size: egui::Vec2, free: Rect, left: Option<f32>) -> [Option<Pos2>; 4] {
    let middle = device.center() - size / 2.0;
    // Au-dessus ou au-dessous, elle peut glisser de côté.
    let wanted = left.map_or(middle.x, |left| device.center().x + left);
    let across = wanted.min(free.right() - size.x).max(free.left());
    let all = [
        pos2(across, device.top() - AWAY.0 - size.y),
        pos2(across, device.bottom() + AWAY.0),
        pos2(device.right() + AWAY.1, middle.y),
        pos2(device.left() - AWAY.1 - size.x, middle.y),
    ];
    all.map(|at| Some(at).filter(|at| free.contains_rect(Rect::from_min_size(*at, size))))
}

/// Le champ, son texte tout choisi la première fois, sauf si l'on a déjà tapé.
fn write(ui: &mut Ui, palette: &Palette, editing: &mut Editing, place: Rect, font: egui::FontId) {
    let id = editing.spot.id();
    let arrives = editing.is_new && !ui.is_sizing_pass();
    if arrives {
        editing.is_new = false;
        enter_field(ui, id, &editing.text, !editing.is_typed);
        ui.ctx().request_repaint();
    }
    editing.is_shown = true;
    let (pad, _) = FIELD_PAD;
    let field = Field::new(id, editing.spot.label())
        .font(font)
        .room(pad, pad)
        .most(editing.spot.most())
        .arrives(arrives);
    // Sur le plan, Tab passe au nom suivant.
    let field = if editing.spot == Spot::Plan {
        field.keeps_tab()
    } else {
        field
    };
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
