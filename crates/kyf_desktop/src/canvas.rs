//! Le plan : ce qu'on y voit. Les gestes et le clavier passent par [`kyf_app::tools`].
//!
//! La scène est peinte telle quelle à chaque image, à la taille finale en pixels physiques : le texte est mis en
//! page à cette taille, jamais agrandi. Rien n'est repeint tant que rien ne bouge.

mod areas;
mod exits;
pub mod miniature;
mod notes;
pub mod relations;
pub mod signs;
pub mod stage;
pub mod viewer;

use crate::drawings::{Drawings, WHITE, push_quad};
use crate::input;
use crate::menu;
use crate::plug;
use crate::relief::{self, FRAME, MARKS, Raised, Relief, kept};
use crate::settings;
use crate::still::{self, Still};
use crate::theme::{self, Palette};
use eframe::egui::{
    self, Color32, CursorIcon, Event, EventFilter, Id, Pos2, Rect, Response, Sense, Shape, Stroke,
    StrokeKind, TextureId, Ui, Vec2, WidgetInfo, accesskit, epaint::Mesh, pos2, text::LayoutJob, vec2,
};
use kyf_app::catalog::DeviceKind;
use kyf_app::clipboard::Clipboard;
use kyf_app::focus::{Focus, Mark, Target};
use kyf_app::model::{DeviceSize, ObjectId};
use kyf_app::session::{Insets, Session, Shown};
use kyf_app::shortcuts::{self, Action, Chord, Key, Mods};
use kyf_app::texts;
use kyf_app::tools::{Cursor, Effect, Grip, Input, Tools};
use kyf_app::{device_mark, device_side};
use kyf_scene::font::Face;
use kyf_scene::label::{Align, FRAME_CORNER, Label, Line, NAME_SIZE, Side, TEXT_SIZE, Written, text_size};
use kyf_scene::pale;
use kyf_scene::path::{Ellipse, Pen, Step};
use kyf_scene::sign::Mark as Badge;
use kyf_scene::{Item, NAMES_FROM, Point, SIMPLE_BELOW, Token, View};

/// Ce qui touche presque l'écran est peint aussi : les places sont arrondies au pixel, et un carré simplifié peut
/// dépasser d'un pixel de son dessin. En pixels logiques.
const MARGIN: f64 = 2.0;
/// Ce dont un relief dépasse de son dessin, au plus : liseré, forme décalée et soulèvement. En pixels logiques.
const RELIEF: f32 = 12.0;
/// Temps sans événement après lequel un geste de pavé tactile est fini, en secondes.
const GESTURE: f64 = 0.3;
/// Temps sans zoom après lequel le plan est rendu à sa taille exacte, en secondes.
const SETTLE: f64 = 0.12;
/// Zoom par pixel de molette. Un cran de 40 pixels fait environ 20 %.
const WHEEL: f64 = 0.0045;
/// Épaisseur, en pixels physiques, à partir de laquelle un bout rond se distingue d'un bout droit.
const ROUND_FROM: f32 = 3.0;
/// Cosinus de l'angle au-delà duquel un point d'un trait est un angle vif.
const SHARP: f32 = 0.7;
/// Entre un équipement de couleur et le cadre de ce qui est choisi, en pixels.
const FRAME_AWAY: f32 = 6.0;
/// Épaisseur de ce cadre au-dehors.
const FRAME_LINE: f32 = 2.0;
/// Le côté d'un coin plein de ce cadre.
const CORNER: f32 = 7.0;
/// Le relief d'un équipement choisi, entier.
const CHOSEN: Raised = {
    let mut shares = [0.0; MARKS];
    shares[Mark::Selected as usize] = 1.0;
    Raised {
        shares,
        settled: true,
    }
};
/// Entre un équipement en main et le nom de sa tuile, en pixels.
const PREVIEW_NAME: f32 = 6.0;
/// Le double contour d'un câble choisi : ce que chaque passage ajoute à son trait, en pixels.
const CABLE_OUTLINE: [(f32, Token); 2] = [(8.0, Token::Selection), (4.0, Token::Plan)];
/// Entre un objet et le cadre du clavier, puis l'épaisseur de celui-ci.
const KEYBOARD: (f32, f32) = (2.0, 2.0);
/// Part de la couleur du choix dans le fond du cadre de sélection.
const FRAME_FILL: f32 = 0.1;
/// Les tirets d'un alignement : trait, vide, et écart avec les deux dessins.
const GUIDE: (f32, f32, f32) = (6.0, 4.0, 4.0);
/// Largeur et hauteur d'une bulle, au plus : signes par ligne en pixels, puis lignes.
const BUBBLE: (f32, usize) = (360.0, 14);
/// Marges dans une bulle, puis entre elle et son étiquette.
const BUBBLE_PAD: (Vec2, f32) = (vec2(8.0, 6.0), 5.0);
/// Pas du quadrillage dans l'unité du plan.
const GRID: f64 = 24.0;

/// L'état du plan d'une image à l'autre.
#[derive(Default)]
pub struct Canvas {
    zoom: Option<f64>,
    zoomed_at: Option<f64>,
    /// Heure du dernier défilement d'un pavé tactile, tant que son geste dure.
    touchpad: Option<f64>,
    relief: Relief,
    still: Still,
    /// Les objets que le clavier peut atteindre à la prochaine touche, tels qu'egui les connaît.
    zones: Vec<(Id, ObjectId)>,
    /// Un menu ou une question avait le clavier à la dernière image.
    was_held: bool,
    /// Où est le pointeur, s'il survole quelque chose.
    pointer: Option<Point>,
    /// Ce qui se touche sur le plan sans être à lui, à cette image.
    pub taken: Vec<Rect>,
    /// Les numéros de la revue, à cette image. Faire glisser le plan peut partir de l'un d'eux.
    pub numbers: Vec<Rect>,
    /// Le dernier appui du premier bouton sur le plan.
    last: Option<Pressed>,
    /// Un appui ou un relâchement de cette image suit un autre clic au même endroit : il ne choisit pas un numéro de plus.
    pub is_again: bool,
    /// Et le premier de ces clics était sur un numéro, même s'il n'y est plus.
    pub repeats_number: bool,
    pasting: input::Pasting,
    /// Le clavier est au plan, mais son cadre attend une flèche ou Tab.
    is_quiet: bool,
    /// Un bouton de la souris vient d'être enfoncé sur le plan.
    pub pressed: bool,
    /// Nombre d'éléments peints à la dernière image.
    pub painted: usize,
    /// Le plan que l'on présente : sans quadrillage, quel que soit le réglage, et sans rien à dire d'un choix.
    is_bare: bool,
}

/// Un appui du premier bouton.
#[derive(Clone, Copy)]
struct Pressed {
    owner: Owner,
    pos: Pos2,
    /// Son heure, puis celle de son relâchement.
    at: f64,
    /// Il suit un autre appui au même endroit, assez vite pour faire un double clic.
    is_again: bool,
}

/// À qui va un appui. Ceux d'un même double clic vont au même : le premier a pu déplacer ce qui était sous le pointeur.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Owner {
    Plan,
    /// Un bouton posé dessus.
    Button,
    /// Un numéro de la revue.
    Number,
}

/// Ce que la fenêtre dit au plan.
#[derive(Clone, Copy, Debug, Default)]
pub struct Around {
    /// La place des barres.
    pub insets: Insets,
    /// Les gestes sont ignorés : un essai est en cours.
    pub locked: bool,
    /// Un menu ou une question a le clavier.
    pub held: bool,
    /// Échap est pour un menu ou un champ, avant la tuile en main.
    pub escapes: bool,
    /// Le catalogue est ouvert : les touches sans Ctrl ne visent plus le plan, sauf F2.
    pub covered: bool,
    /// Le menu des ports est ouvert : la même chose, F2 compris.
    pub ports: bool,
    /// Le clavier est dans un champ où rien n'est tapé, et Ctrl+Z est pour le plan.
    pub undoes: bool,
    /// Ctrl+Y est pour le plan, même si un menu ou un tel champ a le clavier.
    pub redoes: bool,
    /// Le clavier est dans le tiroir : Suppr n'y retire pas l'équipement.
    pub spares: bool,
    /// Une question ou une fenêtre est devant tout le reste.
    pub veiled: bool,
    /// Un équipement se montre déjà relié à un autre : son câble part d'où seraient les poignées.
    pub previews: bool,
}

impl Canvas {
    /// Pose le plan sur toute la place, et rend ce que les outils demandent à la fenêtre.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        (session, clipboard): (&mut Session, &mut Clipboard),
        drawings: &mut Drawings,
        tools: &mut Tools,
        around: Around,
    ) -> Vec<Effect> {
        // Pas d'arrêt du clavier ici : il va aux objets, voir `keyboard`.
        let (rect, response) = ui.allocate_exact_size(ui.available_size(), Sense::CLICK | Sense::DRAG);
        response.widget_info(|| {
            let document = session.sheet();
            let title = document.title();
            let said = match session.neighbours() {
                Some(near) => format!("Plan : {title}. {}", near.spoken()),
                None => format!(
                    "Plan : {title}, {} équipements, {} câbles",
                    document.devices().len(),
                    document.links().len()
                ),
            };
            WidgetInfo::labeled(accesskit::Role::Canvas, true, said)
        });
        ui.ctx().accesskit_node_builder(response.id, |node| {
            // Une « image » de toute la place qui se clique prendrait les clics demandés à ce qui est posé dessus. Les équipements, eux,
            // ont chacun leur bouton.
            node.remove_action(accesskit::Action::Click);
            if around.veiled {
                node.set_hidden();
            }
        });
        self.keep_keyboard(ui, session, around);
        let before = session.current().cloned();
        let mut effects = self.events(ui, rect, (session, clipboard), tools, around);
        if before.is_some()
            && session.current() != before.as_ref()
            && let Some(id) = session.current()
        {
            // L'objet qui avait le clavier vient de partir, ou la souris en a choisi un autre : le clavier suit.
            let zone = zone(ui, id);
            ui.memory_mut(|memory| memory.request_focus(zone));
        }
        if !around.locked {
            self.scrolling(ui, &response, rect, session);
            if tools.is_busy() || response.hovered() {
                ui.ctx().set_cursor_icon(match tools.cursor(session) {
                    Cursor::Arrow => CursorIcon::Default,
                    Cursor::Open => CursorIcon::Grab,
                    Cursor::Closed => CursorIcon::Grabbing,
                    Cursor::Move => CursorIcon::Move,
                    Cursor::Plug => CursorIcon::Crosshair,
                    Cursor::Point => CursorIcon::PointingHand,
                    Cursor::Cross => CursorIcon::Crosshair,
                    Cursor::Text => CursorIcon::Text,
                    Cursor::Size(handle) => match (handle.x, handle.y) {
                        (0, _) => CursorIcon::ResizeVertical,
                        (_, 0) => CursorIcon::ResizeHorizontal,
                        (x, y) if x == y => CursorIcon::ResizeNwSe,
                        _ => CursorIcon::ResizeNeSw,
                    },
                });
            }
            if tools.scrolls() {
                ui.ctx().request_repaint();
            }
        }
        if !around.held && !around.ports && ui.input(|input| input.events.iter().any(walks)) {
            self.is_quiet = false;
        }
        let (current, clicked) = self.keyboard(ui, rect, response.id, session, tools, around);
        let current = current.filter(|_| !self.is_quiet);
        if clicked {
            // Le lecteur d'écran clique : comme Entrée sur cet objet.
            push(&mut effects, tools.act(Action::Choose, session, clipboard));
        }
        let moving = self.zooming(ui, session.view().zoom);
        let busy = moving
            || around.locked
            || tools.is_busy()
            || tools.placing().is_some()
            || tools.tracing().is_some();
        let has_line = tools.cable().is_some() || tools.relating().is_some();
        self.hover(&response, rect, session, busy, has_line);
        // Sur la pastille d'un équipement, c'est lui qui ressort, pas le câble qui passe dessous.
        if let Some(Grip::Device(id)) = tools.grip(session)
            && let Some(place) = session.place(id)
        {
            self.pointer = None;
            session.hover_at(Some(place.center()));
        }
        tools.look(session);
        tools.mark(session);
        let exit = tools.exit(session);
        self.paint(ui, rect, session, drawings, tools.preview(), (exit, moving));
        marks(ui, rect, session, tools, (current, around.insets.top as f32));
        if !around.previews {
            grips(
                &ui.painter_at(rect),
                rect,
                (session, tools),
                &Palette::now(ui.ctx()),
            );
        }
        effects
    }

    /// Donne le clavier à un objet, et le montre. Un objet arrivé depuis la dernière image est déjà connu.
    pub fn give_keyboard(&mut self, ui: &Ui, session: &mut Session, id: &ObjectId, insets: Insets) {
        session.go_to(Some(id), insets);
        self.take_keyboard(ui, id);
    }

    /// La même chose, pour l'objet courant : la vue ne bouge pas.
    pub fn take_keyboard(&mut self, ui: &Ui, id: &ObjectId) {
        let zone = zone(ui, id);
        ui.memory_mut(|memory| memory.request_focus(zone));
        self.zones.push((zone, id.clone()));
        self.is_quiet = false;
        ui.ctx().request_repaint();
    }

    /// Le clavier revient d'un menu : son cadre ne se voit sur le plan que s'il s'y voyait déjà (`rings`). Sinon il attend une flèche ou
    /// Tab. À dire après [`Canvas::give_keyboard`].
    pub fn comes_back(&mut self, rings: bool) {
        self.is_quiet = !rings;
    }

    /// Vrai si l'objet courant du plan a le clavier.
    pub fn has_keyboard(&self, ui: &Ui) -> bool {
        let focused = ui.memory(|memory| memory.focused());
        focused.is_some_and(|focused| self.zones.iter().any(|(id, _)| *id == focused))
    }

    /// Le clavier quitte le plan, s'il y est.
    pub fn leave_keyboard(&self, ui: &Ui) {
        if self.has_keyboard(ui) {
            ui.memory_mut(|memory| {
                if let Some(focused) = memory.focused() {
                    memory.surrender_focus(focused);
                }
            });
        }
    }

    /// Vrai si le cadre du clavier se voit autour de l'objet courant.
    pub fn rings(&self, ui: &Ui) -> bool {
        !self.is_quiet && self.has_keyboard(ui)
    }

    /// Avant les événements : le clavier a pu quitter le plan, ou y revenir d'un menu qui s'est fermé.
    fn keep_keyboard(&mut self, ui: &Ui, session: &mut Session, around: Around) {
        let was_held = std::mem::replace(&mut self.was_held, around.held || around.ports);
        if around.held || around.ports || session.current().is_none() || self.has_keyboard(ui) {
            return;
        }
        let is_free = ui.memory(|memory| memory.focused().is_none());
        if was_held && is_free {
            if let Some(id) = session.current() {
                let zone = zone(ui, id);
                ui.memory_mut(|memory| memory.request_focus(zone));
            }
        } else {
            session.go_to(None, around.insets);
        }
    }

    /// Donne aux outils les événements de cette image, dans leur ordre, puis la fin de celle-ci.
    fn events(
        &mut self,
        ui: &Ui,
        rect: Rect,
        (session, clipboard): (&mut Session, &mut Clipboard),
        tools: &mut Tools,
        around: Around,
    ) -> Vec<Effect> {
        (self.pressed, self.is_again, self.repeats_number) = (false, false, false);
        let ctx = ui.ctx();
        let (events, now, held, seconds, buttons, latest, twice) = ctx.input(|input| {
            (
                input.events.clone(),
                input.time,
                input.modifiers,
                f64::from(input.stable_dt),
                input::buttons(&input.pointer),
                input.pointer.latest_pos(),
                input.pointer.button_double_clicked(egui::PointerButton::Primary),
            )
        });
        let (delay, away) = ctx.options(|options| {
            let input = &options.input_options;
            (input.max_double_click_delay, input.max_click_dist)
        });
        let (taken, numbers) = (std::mem::take(&mut self.taken), self.numbers.clone());
        let owner = |pos: Pos2| {
            let holds = |places: &[Rect]| places.iter().any(|place| place.contains(pos));
            match () {
                () if holds(&taken) => Owner::Button,
                () if holds(&numbers) => Owner::Number,
                () => Owner::Plan,
            }
        };
        // Une barre, un panneau ou un menu couvre le plan.
        let is_plan = |pos: Pos2| {
            let layer = ctx.layer_id_at(pos);
            rect.contains(pos) && layer.is_none_or(|layer| layer == ui.layer_id())
        };
        let ways = |pos: Pos2| {
            let leaves = (!is_plan(pos)).then_some(Input::Leave);
            let at = local(rect, pos);
            [Some(Input::Move { at }), leaves].into_iter().flatten()
        };
        let is_typing = ctx.text_edit_focused();
        let pastes = !is_typing && !around.held && !around.locked;
        // Avant la boucle, qui peut s'arrêter en chemin.
        let events = self.pasting.complete(events, now, pastes);
        // Sur un bouton, Entrée, Espace et les flèches sont à lui.
        let mut is_elsewhere = ui.memory(|memory| memory.focused().is_some()) && !self.has_keyboard(ui);
        let mut effects = Vec::new();
        // Une souris rapide envoie dix places par image : seule la dernière compte.
        let mut moved = None;
        let shows_ports = |tools: &Tools| tools.asks().is_some();
        let had_ports = shows_ports(tools);
        for (rank, event) in events.into_iter().enumerate() {
            let mut second = None;
            let input = match event {
                Event::PointerMoved(pos) => {
                    moved = Some(pos);
                    continue;
                }
                Event::PointerButton {
                    pos,
                    button,
                    pressed,
                    modifiers,
                } => {
                    let Some(button) = input::button(button) else {
                        continue;
                    };
                    let (at, mods) = (local(rect, pos), input::mods(modifiers));
                    let is_first = button == kyf_app::tools::Button::Primary;
                    let mut own = owner(pos);
                    if is_first && pressed {
                        let before = self
                            .last
                            .filter(|last| now - last.at < delay && last.pos.distance(pos) < away);
                        if let Some(before) = before.filter(|_| own != Owner::Button) {
                            own = before.owner;
                        }
                        self.last = is_plan(pos).then_some(Pressed {
                            owner: own,
                            pos,
                            at: now,
                            is_again: before.is_some(),
                        });
                    } else if is_first && let Some(last) = &mut self.last {
                        (last.pos, last.at) = (pos, now);
                    }
                    if is_first && let Some(last) = self.last {
                        // Un relâchement et un appui dans la même image : le premier clic compte encore.
                        self.is_again |= last.is_again && !pressed;
                        self.repeats_number |= last.is_again && last.owner == Owner::Number;
                    }
                    if !pressed {
                        if is_plan(pos) && !tools.is_over() {
                            // Une tuile prise à l'image d'avant n'a pas encore vu le plan.
                            moved = Some(pos);
                        }
                        let is_ours = self.last.is_none_or(|last| last.owner == Owner::Plan);
                        let is_second = twice && is_first && is_ours && is_plan(pos);
                        second = is_second.then_some(Input::DoubleClick { at });
                        Input::Release { at, button, mods }
                    } else if is_plan(pos)
                        && (own == Owner::Plan || own == Owner::Number && tools.pans(button))
                    {
                        self.pressed = true;
                        menu::close(ctx);
                        if is_elsewhere {
                            ui.memory_mut(|memory| {
                                if let Some(focused) = memory.focused() {
                                    memory.surrender_focus(focused);
                                }
                            });
                            is_elsewhere = false;
                        }
                        Input::Press { at, button, mods }
                    } else {
                        continue;
                    }
                }
                Event::Text(text) if !is_typing && !around.held && !around.ports && !around.locked => {
                    for chord in input::typed(&text) {
                        let input = Input::KeyDown { chord, repeat: false };
                        push(&mut effects, tools.handle(input, session, clipboard));
                    }
                    if opens_field(&effects) || shows_ports(tools) && !had_ports {
                        // La suite de ce qui est tapé va au champ qui s'ouvre, pas cette lettre.
                        ctx.input_mut(|input| drop(input.events.drain(..=rank)));
                        break;
                    }
                    continue;
                }
                // Windows garde les noms copiés, pour un autre logiciel. Ce qu'il rend ici n'est jamais lu : c'est la copie de
                // l'application qui se colle.
                Event::Copy | Event::Paste(_) | Event::PasteImage(_) if pastes => {
                    let sign = if matches!(event, Event::Copy) { 'c' } else { 'v' };
                    let chord = Chord::new(Mods::CTRL, Key::Char(sign));
                    Input::KeyDown { chord, repeat: false }
                }
                Event::Key {
                    key,
                    physical_key,
                    pressed,
                    repeat,
                    modifiers,
                } => {
                    let Some(key) = input::key(key, physical_key, modifiers) else {
                        continue;
                    };
                    let is_for_all = matches!(key, Key::Escape | Key::F12);
                    let is_for_focus = matches!(key, Key::Arrow(_) | Key::Enter | Key::Space | Key::Menu);
                    if pressed && key == Key::Escape && around.escapes && !tools.is_busy() {
                        if !repeat {
                            effects.push(Effect::Window(Action::Cancel));
                        }
                        continue;
                    }
                    let is_covered = !modifiers.command && (around.ports || around.covered && key != Key::F2);
                    let line = shortcuts::find(Chord::new(input::mods(modifiers), key));
                    let action = line.map(|line| line.action);
                    let goes_back = match action {
                        Some(Action::Undo) => around.undoes,
                        Some(Action::Redo) => around.redoes,
                        _ => false,
                    };
                    if !pressed {
                        Input::KeyUp(key)
                    } else if is_covered && !is_for_all || around.spares && action == Some(Action::Delete) {
                        continue;
                    } else if is_for_all
                        || goes_back
                        || !(is_typing || around.held || around.locked || is_for_focus && is_elsewhere)
                    {
                        let chord = Chord::new(input::mods(modifiers), key);
                        Input::KeyDown { chord, repeat }
                    } else {
                        continue;
                    }
                }
                Event::WindowFocused(false) => Input::FocusLost,
                _ => continue,
            };
            if around.locked && !matches!(input, Input::KeyDown { .. }) {
                continue;
            }
            for input in moved.take().into_iter().flat_map(ways) {
                push(&mut effects, tools.handle(input, session, clipboard));
            }
            for input in [Some(input), second].into_iter().flatten() {
                push(&mut effects, tools.handle(input, session, clipboard));
            }
            if opens_field(&effects) || shows_ports(tools) && !had_ports {
                ctx.input_mut(|input| drop(input.events.drain(..=rank)));
                break;
            }
        }
        if !around.locked {
            // Une barre a pu s'ouvrir ou se fermer sous un pointeur immobile.
            let moved = moved.or(latest.filter(|pos| is_plan(*pos) != tools.is_over()));
            for input in moved.into_iter().flat_map(ways) {
                push(&mut effects, tools.handle(input, session, clipboard));
            }
            if latest.is_none() && tools.is_over() {
                push(&mut effects, tools.handle(Input::Leave, session, clipboard));
            }
            let mods = input::mods(held);
            let tick = Input::Tick {
                seconds,
                mods,
                buttons,
            };
            push(&mut effects, tools.handle(tick, session, clipboard));
        }
        effects
    }

    /// Repart de rien, pour un autre schéma. Les touches tenues le sont encore.
    pub fn reset(&mut self) {
        *self = Self {
            pasting: self.pasting,
            ..Self::default()
        };
    }

    /// Déclare à egui l'objet qui a le clavier et ses deux voisins : Tab passe de l'un à l'autre, puis sort du plan. Un lecteur
    /// d'écran, s'il y en a un, trouve aussi tous les autres équipements à l'écran. `plan` : le plan, pour egui. Rend la place de
    /// l'objet qui a le clavier, et vrai si le lecteur d'écran vient de cliquer dessus.
    fn keyboard(
        &mut self,
        ui: &Ui,
        rect: Rect,
        plan: Id,
        session: &mut Session,
        tools: &Tools,
        around: Around,
    ) -> (Option<Rect>, bool) {
        let spots = session.stops(tools.cable().is_some() || tools.relating().is_some());
        let is_read = ui.ctx().accesskit_node_builder(plan, |_| ()).is_some();
        let spots: Vec<_> = if is_read {
            session.in_sight(spots)
        } else {
            let stops = [spots.previous, spots.current, spots.next].into_iter().flatten();
            stops.map(|spot| (spot, true)).collect()
        };
        self.zones.clear();
        let mut reached = None;
        let mut is_clicked = false;
        for (spot, is_stop) in spots {
            let id = zone(ui, &spot.id);
            let place = on_window(rect, &spot.place);
            let place = place.intersect(rect);
            let place = if place.is_positive() {
                place
            } else {
                Rect::from_min_size(rect.min, vec2(1.0, 1.0))
            };
            let sense = if is_stop {
                Sense::focusable_noninteractive()
            } else {
                Sense::hover()
            };
            let node = ui.interact(place, id, sense);
            node.widget_info(|| WidgetInfo::labeled(accesskit::Role::Button, true, &spot.name));
            ui.ctx().accesskit_node_builder(id, |node| {
                node.add_action(accesskit::Action::Click);
                node.add_action(accesskit::Action::Focus);
                if around.veiled {
                    node.set_hidden();
                }
            });
            let asks = |action| ui.input(|input| input.has_accesskit_action_request(id, action));
            let is_asked = asks(accesskit::Action::Click);
            if is_asked || asks(accesskit::Action::Focus) {
                (reached, is_clicked) = (Some(spot.id.clone()), is_asked);
            }
            if is_stop {
                self.zones.push((id, spot.id));
            }
        }
        if around.held {
            return (None, false);
        }
        if let Some(object) = reached {
            // Le lecteur d'écran y va, comme Tab.
            let id = zone(ui, &object);
            ui.memory_mut(|memory| memory.request_focus(id));
            session.go_to(Some(&object), around.insets);
            self.is_quiet = false;
            self.zones.push((id, object));
            ui.ctx().request_repaint();
        }
        let focused = ui.memory(|memory| memory.focused());
        let reached = self.zones.iter().find(|(id, _)| Some(*id) == focused);
        let Some((id, object)) = reached.cloned() else {
            return (None, false);
        };
        let filter = EventFilter {
            horizontal_arrows: true,
            vertical_arrows: true,
            escape: true,
            ..EventFilter::default()
        };
        ui.memory_mut(|memory| memory.set_focus_lock_filter(id, filter));
        if session.current() != Some(&object) {
            session.go_to(Some(&object), around.insets);
            // Ses voisins ne sont pas les mêmes.
            ui.ctx().request_repaint();
        }
        let place = session.surrounds(&object);
        (place.map(|place| on_window(rect, &place)), is_clicked)
    }

    /// La molette et le pavé tactile.
    fn scrolling(&mut self, ui: &Ui, response: &Response, rect: Rect, session: &mut Session) {
        let local = |pos| local(rect, pos);
        let Some(pointer) = response.hover_pos() else {
            return;
        };
        self.wheel(ui);
        // Les événements, pas le défilement : adouci, il dure encore après l'ouverture du menu.
        let has_turned = |event: &Event| matches!(event, Event::MouseWheel { .. } | Event::Zoom(_));
        if ui.input(|input| input.events.iter().any(has_turned)) {
            menu::close(ui.ctx());
        }
        let (scroll, pinch) = ui.input(|input| (input.smooth_scroll_delta(), input.zoom_delta()));
        // Pincer, ou Ctrl et la molette. egui met alors le défilement à zéro.
        if pinch != 1.0 {
            session.zoom_by(f64::from(pinch), local(pointer));
        }
        if self.touchpad.is_some() {
            session.pan_by(f64::from(scroll.x), f64::from(scroll.y));
        } else {
            session.pan_by(f64::from(scroll.x), 0.0);
            if scroll.y != 0.0 {
                session.zoom_by((f64::from(scroll.y) * WHEEL).exp(), local(pointer));
            }
        }
    }

    /// Reconnaît un pavé tactile à ses événements.
    ///
    /// Windows compte tout en crans : une molette ordinaire en envoie des entiers, un pavé des fractions. Un geste de
    /// pavé peut tomber juste sur un cran entier : d'où la mémoire de quelques dixièmes de seconde. Certaines souris
    /// à défilement fin envoient aussi des fractions : leur molette déplace le plan, et Ctrl la fait zoomer.
    fn wheel(&mut self, ui: &Ui) {
        let (now, scrolled, fine) = ui.input(|input| {
            let (mut scrolled, mut fine) = (false, false);
            for event in &input.events {
                if let egui::Event::MouseWheel { unit, delta, .. } = event {
                    scrolled = true;
                    fine |= match unit {
                        egui::MouseWheelUnit::Point => true,
                        egui::MouseWheelUnit::Line => (*delta - delta.round()).length() > 1e-3,
                        egui::MouseWheelUnit::Page => false,
                    };
                }
            }
            (input.time, scrolled, fine)
        });
        if scrolled {
            let going = self.touchpad.is_some_and(|at| now - at < GESTURE);
            self.touchpad = (fine || going).then_some(now);
        }
    }

    /// Vrai pendant un zoom et juste après. Demande une dernière image pour le rendu exact.
    fn zooming(&mut self, ui: &Ui, zoom: f64) -> bool {
        let now = ui.input(|input| input.time);
        if self.zoom.replace(zoom).is_some_and(|before| before != zoom) {
            self.zoomed_at = Some(now);
        }
        let left = self.zoomed_at.map_or(0.0, |at| at + SETTLE - now);
        if left > 0.0 {
            ui.ctx().request_repaint_after_secs(left as f32);
            true
        } else {
            self.zoomed_at = None;
            false
        }
    }

    /// Ce qui est sous le pointeur, sauf pendant un geste ou un zoom, et hors du plan. `devices` : les câbles ne comptent pas.
    fn hover(&mut self, response: &Response, rect: Rect, session: &mut Session, busy: bool, devices: bool) {
        let now = response.ctx.input(|input| input.time);
        // Un pavé ne dit pas quand ses doigts se lèvent : le survol revient après un court silence.
        let gesture = self.touchpad.map_or(0.0, |at| GESTURE - (now - at));
        if gesture > 0.0 {
            response.ctx.request_repaint_after_secs(gesture as f32);
        }
        let still = !busy && gesture <= 0.0;
        // Sous un numéro, rien ne se survole : le nom qui s'écrirait là ferait partir le numéro de sous le pointeur.
        let is_free = |pos: &Pos2| !self.numbers.iter().any(|place| place.contains(*pos));
        let pointer = response.hover_pos().filter(|pos| still && is_free(pos));
        let pointer = pointer.map(|pos| local(rect, pos));
        self.pointer = pointer.filter(|at| !devices || session.device_at(*at).is_some());
        session.hover_at(self.pointer);
    }

    fn paint(
        &mut self,
        ui: &Ui,
        rect: Rect,
        session: &Session,
        drawings: &mut Drawings,
        preview: Option<(&'static DeviceKind, Point)>,
        (exit, moving): (Option<usize>, bool),
    ) {
        let ctx = ui.ctx();
        let view = session.view();
        // Zéro : l'utilisateur ne veut pas d'animations. Windows le dit, ou le réglage ; et lui peut ne vouloir que les essentielles.
        let still = ui.style().animation_time == 0.0 || !settings::has_relief(ctx);
        self.relief.update(
            session.plan(),
            session.focus(),
            ui.input(|input| input.time),
            still,
        );
        self.relief.hide(session.aside(), still);
        // Un renvoi dit où il mène, sous son cadre ; un texte coupé se donne en entier.
        let hint = session.hovered().and_then(|hovered| match hovered {
            Target::Exit(rank) => Some((session.place(session.objects(hovered).first()?)?, rank)),
            _ => None,
        });
        let hint = hint.filter(|(_, rank)| exit == Some(*rank));
        let hint = hint.and_then(|(place, rank)| Some((place, session.exit_hint(rank)?)));
        let entire = match &hint {
            Some((place, hint)) => Some((*place, hint.as_str())),
            None => session.entire(self.pointer),
        };
        // Le texte d'une note de loin, sauf de celle que l'on tire.
        let far = self.pointer.filter(|_| hint.is_none() && !moving);
        let far = far.and_then(|point| session.entire_note(point));
        let has_bubble = entire.is_some() || far.is_some();
        let shown = session.hovered().filter(|_| has_bubble);
        self.relief
            .reveal(session.revealed().map(|(_, target)| target), shown, still);
        let screen = Screen::new(&view, rect, f64::from(ctx.pixels_per_point()));
        let sides = [DeviceSize::Small, DeviceSize::Normal, DeviceSize::Large];
        drawings.begin(sides.map(|size| device_side(size) * screen.scale), moving);

        let mut brush = Brush {
            ctx,
            rect,
            view,
            screen,
            colors: Palette::now(ctx).scene,
            session: Some(session),
            focus: session.focus(),
            relief: &self.relief,
            drawings,
            exit,
            moving,
            still,
            words: notes::WORDS,
            shapes: Vec::new(),
            signs: Vec::new(),
            quads: Mesh::default(),
            points: Vec::new(),
            steps: Vec::new(),
        };
        let painter = ui.painter_at(rect);
        if settings::has_grid(ctx) && !self.is_bare {
            painter.add(grid(&brush.screen, rect, brush.color(Token::Grid)));
        }
        let relief = &self.relief;
        let plan = session.plan();
        let uncovered = relief.uncovered();
        let shown = session.shown(MARGIN, f64::from(RELIEF), |target| {
            relief.raised(target).is_some()
        });
        let shown = shown.filter(|shown| !shown.covered || uncovered > 0.0);
        let shown = shown.map(|shown| {
            let Shown {
                item,
                target,
                covered,
            } = shown;
            let share = if covered { uncovered } else { 1.0 };
            (item, target, share * relief.written(target))
        });
        let is_area = |item: &Item| matches!(item.shape, kyf_scene::Shape::Area(_));
        let (areas, shown): (Vec<_>, Vec<_>) = shown.partition(|(item, ..)| is_area(item));
        // Une zone dont le plan ne sait pas encore la place passe sous tout le reste, comme les autres.
        let late = |item: &'_ Item| plan.target(&item.object);
        for item in session.late_frames() {
            brush.item(item, late(item), 1.0);
        }
        let mut painted = brush.layer(areas.into_iter());
        brush.flush();
        // Sur les zones, sous les câbles et les équipements, et hors de ce que garde la couche vivante.
        let related = relations::Related::of(session);
        painted += brush.relations(&related.all);
        painter.extend(std::mem::take(&mut brush.shapes));
        if let Some(live) = session.live() {
            let only = |wanted: fn(&kyf_scene::Shape) -> bool| {
                shown
                    .iter()
                    .filter(move |(item, ..)| wanted(&item.shape))
                    .copied()
            };
            // Rien ne vient du plan que ses étiquettes : le reste est dans la couche vivante, sans elles.
            let area = kyf_scene::Rect::from_points(Point::default(), session.size());
            let is_near = |item: &&Item| {
                let place = item.painted(&view).filter(|_| !session.hides(&item.object));
                place.is_some_and(|place| place.intersects(&area.expand(f64::from(RELIEF))))
            };
            let of = |item: &Item| plan.target(&item.object);
            let key = still::Key {
                stamp: live.stamp(),
                view,
                rect,
                density: ctx.pixels_per_point(),
                theme: brush.colors,
                following: plan.following().map(|own| own.vlan.number),
                focus: std::sync::Arc::clone(session.focus()),
            };
            if let Some((count, shapes)) = self.still.get(&key) {
                painted += count;
                brush.shapes.extend(shapes);
            } else {
                let items = live.still().items.iter().filter(is_near);
                let count = brush.layer(items.map(|item| (item, of(item), 1.0)));
                brush.flush();
                painted += count;
                if moving || brush.drawings.late() || relief.next().is_some() {
                    self.still.forget();
                } else {
                    let shapes = std::mem::take(&mut brush.shapes);
                    let shapes = self.still.keep(ctx, key, count, shapes);
                    brush.shapes.extend(shapes);
                }
            }
            painted += brush.layer(only(|shape| {
                matches!(shape, kyf_scene::Shape::Title(_) | kyf_scene::Shape::Note(_))
            }));
            for item in session.late_titles().iter().chain(session.late_notes()) {
                brush.item(item, late(item), 1.0);
            }
            let items = live.moving().items.iter().filter(is_near);
            painted += brush.layer(items.map(|item| (item, of(item), 1.0)));
            painted += brush.layer(only(|shape| {
                matches!(shape, kyf_scene::Shape::Label(_) | kyf_scene::Shape::Exit(_))
            }));
            for (item, target, by) in session.carried() {
                painted += 1;
                match &item.shape {
                    kyf_scene::Shape::Label(label) => brush.label(label, Some(target), 1.0, by),
                    kyf_scene::Shape::Exit(exit) => brush.carried_exit(exit, target, by),
                    _ => {}
                }
            }
        } else {
            self.still.forget();
            painted += brush.layer(shown.into_iter());
            for item in session.late_titles().iter().chain(session.late_notes()) {
                brush.item(item, late(item), 1.0);
            }
        }
        painted += session.late_frames().len() + session.late_notes().len();
        // De trop loin pour lire une alerte, son triangle dit au moins où elle est.
        for item in plan.halts().filter(|item| !session.hides(&item.object)) {
            let id = ObjectId::new(&*item.object);
            if let kyf_scene::Shape::Label(label) = &item.shape
                && session.live().is_none_or(|live| !live.touches(&id))
            {
                painted += usize::from(brush.lone_warning(label, plan.target(&item.object)));
            }
        }
        // Le plan ne les montre pas encore : leur nom et leurs câbles viendront avec lui.
        for device in session.arriving() {
            let center = Point::new(device.position.x, device.position.y);
            let place = kyf_scene::Rect::square(center, device_side(device.size));
            let raised = session.is_selected(&device.id).then_some(CHOSEN);
            painted += 1;
            let badge = device_mark(device);
            brush.drawing(&device.kind, &place, badge.as_ref(), raised, Faded::NOT);
        }
        brush.relation_words(&related.all);
        brush.leading(related.leading);
        // Par-dessus tout : ce que le survol révèle.
        for (item, target) in session.revealed() {
            painted += 1;
            brush.item(item, Some(target), relief.arrived(target));
        }
        if let Some((kind, at)) = preview {
            brush.preview(kind, at);
        }
        brush.flush();
        painter.extend(brush.shapes);
        let (screen, colors, signs) = (brush.screen, brush.colors, brush.signs);
        if let Some((place, text)) = entire {
            let place = screen.place(&view, &place);
            let galley = bubble(&painter, rect, text);
            bubble_over(&painter, rect, place, galley, self.relief.bubble());
        } else if let Some((place, note)) = far {
            let place = screen.place(&view, &place);
            let galley = notes::bubble(&painter, rect, note);
            bubble_over(&painter, rect, place, galley, self.relief.bubble());
        }
        self.painted = painted;
        if drawings.late() {
            ctx.request_repaint();
        }
        match self.relief.next() {
            Some(left) if left > 0.0 => ctx.request_repaint_after_secs(left as f32),
            Some(_) => ctx.request_repaint(),
            None => {}
        }
        if !self.is_bare {
            selection(ui, rect, session, drawings, &screen, colors);
        }
        painter.extend(signs);
    }
}

fn rgb([red, green, blue]: kyf_scene::theme::Rgb) -> Color32 {
    Color32::from_rgb(red, green, blue)
}

/// Vrai si l'un de ces effets ouvre un champ : ce qui se tape ensuite est pour lui.
fn opens_field(effects: &[Effect]) -> bool {
    let last = effects.last();
    last.is_some_and(|effect| {
        matches!(
            effect,
            Effect::Insert(_) | Effect::Rename(_) | Effect::Window(Action::Add)
        )
    })
}

fn push(effects: &mut Vec<Effect>, effect: Effect) {
    if effect != Effect::None {
        effects.push(effect);
    }
}

/// Le nom d'un objet pour egui.
fn zone(ui: &Ui, id: &ObjectId) -> Id {
    ui.scope_id().with(("objet", id.as_str()))
}

/// Une place donnée depuis le coin du plan, dans la fenêtre.
fn on_window(rect: Rect, place: &kyf_scene::Rect) -> Rect {
    let pos = |point: Point| rect.min + vec2(point.x as f32, point.y as f32);
    Rect::from_min_max(pos(place.min), pos(place.max))
}

/// Une position de la fenêtre, depuis le coin du plan.
fn local(rect: Rect, pos: Pos2) -> Point {
    Point::new(f64::from(pos.x - rect.left()), f64::from(pos.y - rect.top()))
}

/// Ce qu'un équipement garde de ses couleurs : son dessin, le carré qui le remplace de trop loin, et le signe de son statut.
#[derive(Clone, Copy)]
struct Faded {
    drawing: f32,
    square: f32,
    sign: f32,
}

impl Faded {
    /// Rien ne pâlit.
    const NOT: Self = Self {
        drawing: 1.0,
        square: 1.0,
        sign: 1.0,
    };
}

/// De quoi peindre une image du plan.
struct Brush<'a> {
    ctx: &'a egui::Context,
    rect: Rect,
    view: View,
    screen: Screen,
    colors: kyf_scene::theme::Theme,
    /// Il dit ce que pâlit le VLAN suivi. `None` : une miniature, qui n'en suit pas.
    session: Option<&'a Session>,
    focus: &'a Focus,
    relief: &'a Relief,
    drawings: &'a mut Drawings,
    /// Le renvoi qu'un clic suivrait.
    exit: Option<usize>,
    /// Un zoom est en cours.
    moving: bool,
    /// Aucune animation : les icônes ne se soulèvent pas.
    still: bool,
    /// Ce que les notes de cette image peuvent encore mettre en page.
    words: usize,
    shapes: Vec<Shape>,
    /// Les signes de ce qui ressort, à repeindre par-dessus le cadre de ce qui est choisi : il les couperait.
    signs: Vec<Shape>,
    quads: Mesh,
    /// Les points et les étapes du câble en cours : les mêmes listes servent à tous.
    points: Vec<Pos2>,
    steps: Vec<Step>,
}

impl Brush<'_> {
    fn color(&self, token: Token) -> Color32 {
        theme::color(self.colors, token)
    }

    /// Vrai si le VLAN suivi ne passe pas par là.
    fn is_pale(&self, target: Option<Target>) -> bool {
        self.session.is_some_and(|session| session.is_pale(target))
    }

    /// Peint des éléments, du fond vers l'avant, avec la part visible de chaque étiquette. Les câbles qui ressortent, et ceux du VLAN
    /// suivi, passent devant les autres : aucun câble pâli ne les coupe. Rend leur nombre.
    fn layer<'i>(&mut self, items: impl Iterator<Item = (&'i Item, Option<Target>, f32)>) -> usize {
        let mut count = 0;
        let mut raised = Vec::new();
        let follows = self
            .session
            .is_some_and(|session| session.plan().following().is_some());
        for (item, target, share) in items {
            count += 1;
            let is_cable = matches!(
                item.shape,
                kyf_scene::Shape::Path { .. } | kyf_scene::Shape::Ring { .. }
            );
            if is_cable && (self.relief.extra(target) > 0.0 || follows && !self.is_pale(target)) {
                raised.push((item, target));
                continue;
            }
            if !is_cable {
                self.raised(&mut raised);
            }
            self.item(item, target, share);
        }
        self.raised(&mut raised);
        count
    }

    /// Les câbles qui ressortent, et le double contour de ceux qui sont choisis : tous les contours d'abord, pour que ceux d'un
    /// agrégat n'en fassent qu'un.
    fn raised(&mut self, cables: &mut Vec<(&Item, Option<Target>)>) {
        for (more, token) in CABLE_OUTLINE {
            for (item, target) in &*cables {
                if matches!(target, Some(Target::Cable(rank)) if self.focus.is_chosen_cable(*rank)) {
                    let color = self.color(token);
                    self.outline(item, *target, more, color);
                }
            }
        }
        // Ce que l'on survole reste par-dessus ce que porte le VLAN suivi.
        cables.sort_by_key(|(_, target)| self.relief.extra(*target) > 0.0);
        for (item, target) in cables.drain(..) {
            self.item(item, target, 1.0);
        }
    }

    /// Le trait d'un câble, plein et plus large de `more`.
    fn outline(&mut self, item: &Item, target: Option<Target>, more: f32, color: Color32) {
        let extra = self.relief.extra(target);
        match &item.shape {
            kyf_scene::Shape::Path { path, stroke } => {
                let pen = self.screen.pen(&self.view, stroke.width, extra);
                let line = Stroke::new(self.screen.width(&pen) + more, color);
                self.steps.clear();
                let steps = &mut self.steps;
                let start = path.draw(&pen, |step| steps.push(step));
                self.screen.flatten(start, &self.steps, &mut self.points);
                trace(&mut self.shapes, &mut self.points, line, Tips::Flat, true, 0.0);
            }
            kyf_scene::Shape::Ring { ellipse, stroke } => {
                let pen = self.screen.pen(&self.view, stroke.width, extra);
                let line = Stroke::new(self.screen.width(&pen) + more, color);
                let outline = self.screen.outline(ellipse, &pen);
                self.shapes.push(Shape::closed_line(outline, line));
            }
            kyf_scene::Shape::Exit(exit) => self.exit_outline(exit, target, more, color),
            kyf_scene::Shape::Icon { .. }
            | kyf_scene::Shape::Label { .. }
            | kyf_scene::Shape::Area(_)
            | kyf_scene::Shape::Note(_)
            | kyf_scene::Shape::Title(_) => {}
        }
    }

    /// Une couleur pâlie : mêlée à celle du plan, donc opaque. `kept` : ce qu'elle garde d'elle-même au plus pâle, à côté de ce que
    /// l'on survole, puis là où le VLAN suivi ne passe pas. Le plus pâle des deux l'emporte.
    fn faded(&self, color: Color32, target: Option<Target>, kept: (f32, f64)) -> Color32 {
        self.pale(color, self.share(target, kept))
    }

    fn share(&self, target: Option<Target>, (hover, follow): (f32, f64)) -> f32 {
        let share = 1.0 - self.relief.paleness(target) * (1.0 - hover);
        if self.is_pale(target) {
            share.min(follow as f32)
        } else {
            share
        }
    }

    fn pale(&self, color: Color32, share: f32) -> Color32 {
        if share < 1.0 {
            color.lerp_to_gamma(self.color(Token::Plan), 1.0 - share)
        } else {
            color
        }
    }

    fn flush(&mut self) {
        flush(&mut self.shapes, &mut self.quads);
    }

    /// Pose un rectangle de cette texture, à la suite des précédents.
    fn quad(&mut self, texture: TextureId, place: Rect, uv: Rect, tint: Color32) {
        if self.quads.texture_id != texture {
            self.flush();
            self.quads.texture_id = texture;
        }
        push_quad(&mut self.quads, place, uv, tint);
    }

    /// `share` : la part visible d'une étiquette ; tout le reste se dessine en entier.
    fn item(&mut self, item: &kyf_scene::Item, target: Option<Target>, share: f32) {
        match &item.shape {
            kyf_scene::Shape::Path { path, stroke } => self.cable(path, stroke, target),
            kyf_scene::Shape::Ring { ellipse, stroke } => {
                let pen = self
                    .screen
                    .pen(&self.view, stroke.width, self.relief.extra(target));
                let color = self.faded(self.color(stroke.token), target, self.cable_kept());
                let line = Stroke::new(self.screen.width(&pen), color);
                let outline = self.screen.outline(ellipse, &pen);
                self.shapes.push(Shape::closed_line(outline, line));
            }
            kyf_scene::Shape::Icon { kind, rect, mark } => self.icon(kind, rect, mark.as_ref(), target),
            kyf_scene::Shape::Label(label) => self.label(label, target, share, Point::default()),
            kyf_scene::Shape::Exit(exit) => self.exit(exit, target),
            kyf_scene::Shape::Area(frame) => self.area(frame),
            kyf_scene::Shape::Title(title) => self.title(title, share),
            kyf_scene::Shape::Note(note) => self.note(note),
        }
    }

    fn cable_kept(&self) -> (f32, f64) {
        (kept::DRAWING, pale::cable(self.colors))
    }

    fn cable(&mut self, path: &kyf_scene::path::Path, stroke: &kyf_scene::Stroke, target: Option<Target>) {
        let dotted = pale::stroke(self.colors, stroke);
        let stroke = if self.is_pale(target) { &dotted } else { stroke };
        let screen = &self.screen;
        let pen = screen.pen(&self.view, stroke.width, self.relief.extra(target));
        let color = self.faded(self.color(stroke.token), target, self.cable_kept());
        let line = Stroke::new(screen.width(&pen), color);
        let round = (pen.width + pen.extra) as f32 >= ROUND_FROM;
        let fringe = 0.5 / screen.density as f32;
        let (shapes, points, steps) = (&mut self.shapes, &mut self.points, &mut self.steps);
        if let Some(dash) = self.view.dash(stroke) {
            let tips = match (dash.flat, round) {
                (true, _) => Tips::Flat,
                (false, true) => Tips::Round,
                (false, false) => Tips::Longer,
            };
            path.dashes(
                &pen,
                &dash.scaled(screen.density),
                &screen.zone(self.rect),
                |start, steps| {
                    screen.flatten(start, steps, points);
                    trace(shapes, points, line, tips, round, fringe);
                },
            );
        } else {
            steps.clear();
            let start = path.draw(&pen, |step| steps.push(step));
            screen.flatten(start, steps, points);
            let tips = if round { Tips::Round } else { Tips::Flat };
            trace(shapes, points, line, tips, round, fringe);
        }
    }

    fn icon(&mut self, kind: &str, rect: &kyf_scene::Rect, badge: Option<&Badge>, target: Option<Target>) {
        let raised = self.relief.raised(target);
        let share = |hover, follow| self.share(target, (hover, follow));
        let faded = Faded {
            drawing: share(kept::DRAWING, pale::ICON),
            square: share(kept::SQUARE, pale::ICON),
            // Hors du VLAN suivi, le signe d'un statut pâlit comme un nom : il se lit encore.
            sign: share(kept::DRAWING, pale::name(self.colors)),
        };
        self.drawing(kind, rect, badge, raised, faded);
    }

    /// L'équipement en main, là où il tomberait, avec le nom de sa tuile.
    fn preview(&mut self, kind: &DeviceKind, at: Point) {
        self.drawings.learn([kind.key]);
        let rect = kyf_scene::Rect::square(at, device_side(DeviceSize::Normal));
        self.drawing(kind.key, &rect, None, Some(CHOSEN), Faded::NOT);
        self.flush();
        let is_small = self.view.square_side(rect.width()).is_some();
        let place = self.screen.drawing(&rect, true);
        let ink = self.color(Token::Selection);
        if is_small || self.colors == kyf_scene::theme::Theme::Contrast {
            let frame = Rect::from_center_size(
                place.center(),
                Vec2::splat(place.width().max(SIMPLE_BELOW as f32)),
            );
            let line = Stroke::new(FRAME_LINE, ink);
            let frame = self.screen.snap(frame).expand(FRAME_AWAY);
            self.shapes
                .push(Shape::rect_stroke(frame, 0, line, StrokeKind::Outside));
        }
        if self.view.zoom < NAMES_FROM {
            return;
        }
        let font = theme::written(Face::Strong, text_size(NAME_SIZE, self.view.zoom) as f32);
        let galley = self
            .ctx
            .fonts_mut(|fonts| fonts.layout_no_wrap(kind.short.to_owned(), font, Color32::PLACEHOLDER));
        let corner = pos2(
            place.center().x - galley.size().x / 2.0,
            place.bottom() + PREVIEW_NAME,
        );
        let corner = self.screen.round(corner);
        let back = Rect::from_min_size(corner, galley.size()).expand2(vec2(3.0, 0.0));
        let (plan, text) = (self.color(Token::Plan), self.color(Token::Text));
        self.shapes.push(Shape::rect_filled(back, 0, plan));
        self.shapes.push(Shape::galley(corner, galley, text));
    }

    /// Peint un équipement et le signe de son statut.
    fn drawing(
        &mut self,
        kind: &str,
        rect: &kyf_scene::Rect,
        badge: Option<&Badge>,
        raised: Option<Raised>,
        faded: Faded,
    ) {
        let drawn = badge.and_then(|badge| self.view.mark(badge, rect));
        // Hors service et hors du VLAN suivi : le plus pâle des deux l'emporte.
        let keeps = self.view.kept(badge.map(|badge| badge.sign), self.colors) as f32;
        let shares = [faded.drawing.min(keeps), faded.square.min(keeps)];
        let Some(place) = self.picture(kind, rect, raised, shares, drawn.is_some()) else {
            return;
        };
        if let Some(drawn) = drawn {
            self.flush();
            // Il suit son dessin au pixel près, même soulevé.
            let center = self.view.to_screen(rect.center());
            let shift = place.center() - pos2(center.x as f32, center.y as f32);
            let ink = |token| self.pale(self.color(token), faded.sign);
            let shapes = signs::shapes(&drawn, shift, ink);
            if raised.is_some() {
                self.signs.extend(shapes.iter().cloned());
            }
            self.shapes.extend(shapes);
        }
    }

    /// Peint le dessin seul, et rend sa place. `None` s'il ne se voit pas. Ce que ses couleurs gardent d'elles-mêmes : pour son dessin,
    /// puis pour son carré. `is_marked` : il a un signe, qui dépasse de lui.
    fn picture(
        &mut self,
        kind: &str,
        rect: &kyf_scene::Rect,
        raised: Option<Raised>,
        [share, square_share]: [f32; 2],
        is_marked: bool,
    ) -> Option<Rect> {
        let place = self.screen.drawing(rect, !self.moving);
        // Un relief dépasse de son dessin.
        let reach = if raised.is_some() { RELIEF } else { 0.0 };
        let reach = if is_marked {
            f32::max(reach, kyf_scene::sign::REACH as f32)
        } else {
            reach
        };
        if !place.expand(reach).intersects(self.rect) {
            return None;
        }
        // Trop petit, ou illisible : un carré de sa couleur.
        let small = self.view.square_side(rect.width());
        let side = rect.width() * self.screen.scale;
        let sprite = if small.is_some() {
            None
        } else {
            self.drawings.sprite(self.ctx, kind, side)
        };
        let Some(sprite) = sprite else {
            let side = small.map_or(rect.width(), |side| side / self.view.zoom);
            let square = kyf_scene::Rect::square(rect.center(), side);
            let square = self.screen.drawing(&square, true);
            let color = self.pale(self.drawings.color(kind), square_share);
            self.quad(TextureId::default(), square, WHITE, color);
            // Trop petit pour un relief : un cadre. Celui de ce qui est choisi se dessine par-dessus tout.
            for mark in [Mark::Hovered, Mark::Plugged] {
                let share = raised.map_or(0.0, |raised| raised.shares[mark as usize]);
                if share <= 0.0 || !self.has_relief(mark) {
                    continue;
                }
                let (away, width) = FRAME;
                let width = if mark == Mark::Plugged { 1.5 * width } else { width };
                let line = Stroke::new(width, self.color(Token::Text).gamma_multiply(share));
                self.flush();
                let frame = Shape::rect_stroke(square.expand(away), 0, line, StrokeKind::Middle);
                self.shapes.push(frame);
            }
            return Some(square);
        };
        let place = match raised {
            Some(raised) => self.relief(kind, place, side, raised),
            None => place,
        };
        if share < 1.0 {
            // Un fond de la couleur du plan et de la même forme : rien ne se voit au travers d'une icône pâlie.
            self.quad(sprite.texture, place, sprite.shade, self.color(Token::Plan));
        }
        self.quad(
            sprite.texture,
            place,
            sprite.uv,
            Color32::WHITE.gamma_multiply(share),
        );
        Some(place)
    }

    /// En contraste élevé, quatre coins remplacent le relief de ce que l'on branche : voir [`plug::corners`].
    fn has_relief(&self, mark: Mark) -> bool {
        mark != Mark::Plugged || self.colors != kyf_scene::theme::Theme::Contrast
    }

    /// Peint le relief d'une icône, et rend la place où la poser.
    fn relief(&mut self, kind: &str, place: Rect, side: f64, raised: Raised) -> Rect {
        let density = self.screen.density as f32;
        let mut lift = Vec2::ZERO;
        if !self.still {
            for (mark, share) in Mark::ALL.into_iter().zip(raised.shares) {
                if self.has_relief(mark) {
                    lift += relief::style(mark).lift * share;
                }
            }
            if raised.settled {
                // L'icône reste posée pixel pour pixel.
                lift = (lift * density).round() / density;
            }
        }
        let place = place.translate(lift);
        for (mark, share) in Mark::ALL.into_iter().zip(raised.shares) {
            if share <= 0.0 || !self.has_relief(mark) {
                continue;
            }
            let style = relief::style(mark);
            let radii = [style.gap, style.gap + style.line].map(|radius| radius * density);
            let Some(rim) = self.drawings.rim(self.ctx, kind, side, radii) else {
                continue;
            };
            let whole = place.expand(place.width() * rim.margin);
            let [inside, outside] = rim.uv;
            let (line, plan) = (self.color(style.token), self.color(Token::Plan));
            if let Some((away, part)) = style.shadow {
                let color = plan.lerp_to_gamma(line, part);
                let away = if self.still { away } else { away * share };
                self.quad(
                    rim.texture,
                    whole.translate(away),
                    outside,
                    color.gamma_multiply(share),
                );
            }
            self.quad(rim.texture, whole, outside, line.gamma_multiply(share));
            self.quad(rim.texture, whole, inside, plan.gamma_multiply(share));
        }
        place
    }

    /// Le triangle d'une étiquette où l'on s'arrête, sur une grille de 24 : le même que dans une image.
    fn warning(&mut self, corner: Pos2, scale: f32, color: Color32) {
        let line = Stroke::new(2.6 * scale, color);
        let at = |x: f32, y: f32| corner + vec2(x, y) * scale;
        let points = vec![at(12.0, 3.5), at(22.0, 20.5), at(2.0, 20.5)];
        self.shapes.push(Shape::closed_line(points, line));
        self.shapes
            .push(Shape::line_segment([at(12.0, 9.5), at(12.0, 14.5)], line));
        self.shapes
            .push(Shape::circle_filled(at(12.0, 17.3), 1.3 * scale, color));
    }

    /// Le triangle seul, sur la couleur du plan : l'étiquette ne s'écrit pas d'aussi loin. Rend s'il est dans la fenêtre.
    fn lone_warning(&mut self, label: &Label, target: Option<Target>) -> bool {
        let Some(mark) = self.view.lone_mark(label) else {
            return false;
        };
        let corner = self.rect.min + vec2(mark.min.x as f32, mark.min.y as f32);
        let side = mark.width() as f32;
        let place = Rect::from_min_size(corner, vec2(side, side));
        if !self.rect.intersects(place) {
            return false;
        }
        self.flush();
        let scale = side / 24.0;
        let names = (kept::NAME, pale::name(self.colors));
        let at = |x: f32, y: f32| corner + vec2(x, y) * scale;
        // Le câble ne le traverse pas.
        let back = vec![at(12.0, 0.0), at(25.0, 22.5), at(-1.0, 22.5)];
        let plan = self.color(Token::Plan);
        self.shapes
            .push(Shape::convex_polygon(back, plan, Stroke::new(2.0, plan)));
        let color = self.faded(self.color(Token::Warning), target, names);
        self.warning(corner, scale, color);
        true
    }

    /// `by` : le décalage de son équipement, dans l'unité du plan.
    fn label(&mut self, label: &Label, target: Option<Target>, share: f32, by: Point) {
        let Some(placed) = self.view.label(label) else {
            return;
        };
        self.flush();
        let zoom = self.view.zoom;
        let moved = vec2((by.x * zoom) as f32, (by.y * zoom) as f32);
        let back = self.screen.place(&self.view, &placed.place).translate(moved);
        let shift = back.min.to_vec2() - vec2(placed.place.min.x as f32, placed.place.min.y as f32);
        let plan = self.color(Token::Plan).gamma_multiply(share);
        let ground = rgb(self.colors.washed(&label.ground)).gamma_multiply(share);
        if let Some(stack) = &placed.stack {
            let stack = self.screen.place(&self.view, stack).translate(moved);
            let stack = self.screen.snap(stack);
            self.shapes.push(Shape::rect_filled(stack, 0, ground));
        }
        let back = self.screen.snap(back);
        let names = (kept::NAME, pale::name(self.colors));
        if let Some(frame) = label.frame {
            let faded = |color| self.faded(color, target, names).gamma_multiply(share);
            let fill = if frame.tinted {
                faded(rgb(self.colors.tint(frame.token)))
            } else {
                plan
            };
            let warning = faded(self.color(Token::Warning));
            let edge = if frame.alert {
                warning
            } else {
                faded(self.color(frame.token))
            };
            let line = Stroke::new(frame.line() as f32, edge);
            self.shapes.push(Shape::Rect(egui::epaint::RectShape::new(
                back,
                FRAME_CORNER as f32,
                fill,
                line,
                StrokeKind::Inside,
            )));
            if let Some(mark) = placed.mark(label) {
                let corner = pos2(mark.min.x as f32, mark.min.y as f32) + shift;
                self.warning(corner, (mark.width() / 24.0) as f32, warning);
            }
        } else {
            self.shapes.push(Shape::rect_filled(back, 0, ground));
        }
        self.lines(placed.lines(label), shift, target, share);
    }

    /// Des textes, décalés de `shift` depuis le coin de l'écran.
    fn lines<'l>(
        &mut self,
        lines: impl IntoIterator<Item = (&'l Line, Written)>,
        shift: Vec2,
        target: Option<Target>,
        share: f32,
    ) {
        let names = (kept::NAME, pale::name(self.colors));
        let part = self.share(target, names);
        let plan = self.color(Token::Plan);
        self.texts(lines, shift, |color| {
            let color = if part < 1.0 {
                color.lerp_to_gamma(plan, 1.0 - part)
            } else {
                color
            };
            color.gamma_multiply(share)
        });
    }

    /// Des textes, dans la couleur que `tinted` fait de la leur.
    fn texts<'l>(
        &mut self,
        lines: impl IntoIterator<Item = (&'l Line, Written)>,
        shift: Vec2,
        tinted: impl Fn(Color32) -> Color32,
    ) {
        for (line, written) in lines {
            // Pendant un zoom, la taille avance par pixels entiers : les lettres déjà rendues resservent. Elle est
            // arrondie en dessous : un texte ne sort jamais de sa place.
            let pixels = written.size * self.screen.density;
            let pixels = if self.moving { pixels.floor() } else { pixels };
            let font = theme::written(line.face(), (pixels / self.screen.density) as f32);
            // Mis en page sans couleur : un nom qui pâlit n'est pas remis en page.
            let galley = self
                .ctx
                .fonts_mut(|fonts| fonts.layout_no_wrap(line.text().to_owned(), font, Color32::PLACEHOLDER));
            let before = match written.align {
                Align::Start => 0.0,
                Align::Middle => galley.size().x / 2.0,
                Align::End => galley.size().x,
            };
            let at = pos2(
                written.at.x as f32 - before,
                written.at.y as f32 - baseline(&galley),
            );
            let corner = self.screen.round(at + shift);
            let color = tinted(self.color(line.token()));
            self.shapes.push(Shape::galley(corner, galley, color));
        }
    }
}

/// Le passage du plan aux pixels physiques. Le décalage est entier : au déplacement, tout glisse ensemble.
struct Screen {
    corner: Pos2,
    /// Pixels physiques par pixel logique.
    density: f64,
    /// Pixels physiques par unité du plan.
    scale: f64,
    offset: Point,
}

impl Screen {
    fn new(view: &View, rect: Rect, density: f64) -> Self {
        let scale = view.zoom * density;
        Self {
            corner: rect.min,
            density,
            scale,
            offset: Point::new((view.origin.x * scale).round(), (view.origin.y * scale).round()),
        }
    }

    fn logical(&self, x: f64, y: f64) -> Pos2 {
        self.corner + vec2((x / self.density) as f32, (y / self.density) as f32)
    }

    /// Comment un trait se pose sur les pixels physiques. `extra` : ce que le survol lui ajoute, en pixels logiques.
    fn pen(&self, view: &View, width: f64, extra: f64) -> Pen {
        Pen {
            scale: self.scale,
            offset: self.offset,
            width: view.stroke_width(width) * self.density,
            extra: extra * self.density,
        }
    }

    /// L'épaisseur d'un trait en pixels logiques.
    fn width(&self, pen: &Pen) -> f32 {
        ((pen.width + pen.extra) / self.density) as f32
    }

    /// Une zone de la fenêtre, en pixels physiques depuis son coin.
    fn zone(&self, rect: Rect) -> kyf_scene::Rect {
        let place = |point: Pos2| {
            let from = point - self.corner;
            Point::new(f64::from(from.x) * self.density, f64::from(from.y) * self.density)
        };
        kyf_scene::Rect::from_points(place(rect.min), place(rect.max))
    }

    /// Met des étapes à plat, en pixels logiques. `out` est vidée d'abord.
    fn flatten(&self, start: Point, steps: &[Step], out: &mut Vec<Pos2>) {
        out.clear();
        out.push(self.logical(start.x, start.y));
        let mut last = start;
        for step in steps {
            step.flatten(last, |point| out.push(self.logical(point.x, point.y)));
            last = step.end();
        }
    }

    fn outline(&self, ellipse: &Ellipse, pen: &Pen) -> Vec<Pos2> {
        let ellipse = ellipse.on_pixels(pen.scale, pen.offset);
        ellipse
            .outline()
            .map(|point| self.logical(point.x, point.y))
            .collect()
    }

    /// Amène un point sur un pixel physique.
    fn round(&self, pos: Pos2) -> Pos2 {
        let snap =
            |value: f32, origin: f32| (f64::from(value - origin) * self.density).round() / self.density;
        self.corner
            + vec2(
                snap(pos.x, self.corner.x) as f32,
                snap(pos.y, self.corner.y) as f32,
            )
    }

    /// La place d'un dessin. `exact` : un carré entier, pour poser l'image pixel pour pixel.
    fn drawing(&self, rect: &kyf_scene::Rect, exact: bool) -> Rect {
        let side = rect.width() * self.scale;
        let center = rect.center();
        let (x, y) = (
            center.x * self.scale - self.offset.x,
            center.y * self.scale - self.offset.y,
        );
        if exact {
            let side = side.round();
            let (left, top) = ((x - side / 2.0).round(), (y - side / 2.0).round());
            Rect::from_min_max(self.logical(left, top), self.logical(left + side, top + side))
        } else {
            let half = side / 2.0;
            Rect::from_min_max(self.logical(x - half, y - half), self.logical(x + half, y + half))
        }
    }

    /// Un rectangle donné par `view` en pixels logiques, avec le même décalage entier que le reste.
    fn place(&self, view: &View, rect: &kyf_scene::Rect) -> Rect {
        let shift = |origin: f64, offset: f64| origin * view.zoom - offset / self.density;
        let (x, y) = (
            shift(view.origin.x, self.offset.x),
            shift(view.origin.y, self.offset.y),
        );
        let pos = |point: Point| self.corner + vec2((point.x + x) as f32, (point.y + y) as f32);
        Rect::from_min_max(pos(rect.min), pos(rect.max))
    }

    /// Amène les bords d'un rectangle sur des pixels physiques.
    fn snap(&self, rect: Rect) -> Rect {
        Rect::from_min_max(self.round(rect.min), self.round(rect.max))
    }
}

/// Le texte entier d'une étiquette coupée, à l'encre, sous elle ; au-dessus s'il n'y a pas la place. `share` : sa part
/// visible.
fn bubble_over(
    painter: &egui::Painter,
    rect: Rect,
    label: Rect,
    galley: std::sync::Arc<egui::Galley>,
    share: f32,
) {
    if share <= 0.0 {
        return;
    }
    let size = galley.size() + 2.0 * BUBBLE_PAD.0;
    let gap = BUBBLE_PAD.1;
    let below = label.bottom() + gap;
    let top = if below + size.y <= rect.bottom() - gap {
        below
    } else {
        label.top() - gap - size.y
    };
    let inside = |value: f32, low: f32, high: f32| value.min(high).max(low);
    let corner = pos2(
        inside(
            label.center().x - size.x / 2.0,
            rect.left() + gap,
            rect.right() - gap - size.x,
        ),
        inside(top, rect.top() + gap, rect.bottom() - gap - size.y),
    );
    paint_bubble(painter, corner, galley, share);
}

/// Le texte d'une bulle.
fn bubble(painter: &egui::Painter, rect: Rect, text: &str) -> std::sync::Arc<egui::Galley> {
    let (pad, gap) = BUBBLE_PAD;
    let font = theme::regular(TEXT_SIZE as f32);
    let width = BUBBLE.0.min(rect.width() - 2.0 * (pad.x + gap)).max(1.0);
    let mut job = LayoutJob::simple(text.to_owned(), font, Color32::PLACEHOLDER, width);
    job.wrap.max_rows = BUBBLE.1;
    painter.layout_job(job)
}

fn paint_bubble(painter: &egui::Painter, corner: Pos2, galley: std::sync::Arc<egui::Galley>, share: f32) {
    let palette = Palette::now(painter.ctx());
    let pad = BUBBLE_PAD.0;
    let place = Rect::from_min_size(corner, galley.size() + 2.0 * pad);
    painter.rect_filled(place, theme::RADIUS_TOUCH, palette.ink.gamma_multiply(share));
    painter.galley(corner + pad, galley, palette.on_ink.gamma_multiply(share));
}

/// Hauteur de la ligne d'écriture dans un texte mis en page.
fn baseline(galley: &egui::Galley) -> f32 {
    galley
        .rows
        .first()
        .and_then(|row| row.glyphs.first().map(|glyph| row.pos.y + glyph.pos.y))
        .unwrap_or_default()
}

fn flush(shapes: &mut Vec<Shape>, quads: &mut Mesh) {
    if !quads.is_empty() {
        let texture_id = quads.texture_id;
        shapes.push(Shape::mesh(std::mem::replace(
            quads,
            Mesh::with_texture(texture_id),
        )));
    }
}

/// Le quadrillage : des traits d'un pixel physique, dont le pas double quand on s'éloigne.
fn grid(screen: &Screen, rect: Rect, color: Color32) -> Shape {
    let mut step = GRID;
    while step * screen.scale / screen.density < GRID {
        step *= 2.0;
    }
    let step = step * screen.scale;
    let pixel = 1.0 / screen.density as f32;
    let mut mesh = Mesh::default();
    let lines = |offset: f64, length: f32| {
        let end = f64::from(length) * screen.density;
        let first = (offset / step).ceil();
        (0..)
            .map(move |rank| (((first + f64::from(rank)) * step) - offset).round())
            .take_while(move |place| *place < end)
            .map(|place| (place / screen.density) as f32)
    };
    for x in lines(screen.offset.x, rect.width()) {
        let line = Rect::from_min_size(rect.min + vec2(x, 0.0), vec2(pixel, rect.height()));
        push_quad(&mut mesh, line, WHITE, color);
    }
    for y in lines(screen.offset.y, rect.height()) {
        let line = Rect::from_min_size(rect.min + vec2(0.0, y), vec2(rect.width(), pixel));
        push_quad(&mut mesh, line, WHITE, color);
    }
    Shape::mesh(mesh)
}

/// Les bouts d'un tiret.
#[derive(Clone, Copy, PartialEq)]
enum Tips {
    /// Droits, à la longueur exacte.
    Flat,
    /// Un disque à chaque bout.
    Round,
    /// Trop fins pour un disque : le tiret est allongé d'autant.
    Longer,
}

/// Dessine un trait plein. `round` : il est assez épais pour que ses angles vifs se voient. Ils sont alors ronds, comme
/// dans les images : egui en ferait des pointes, ou des entailles au pied des ponts. `fringe` : un demi-pixel, dont egui
/// allonge chaque bout pour l'adoucir ; il est retiré, sinon les vides des tirets se resserreraient.
fn trace(shapes: &mut Vec<Shape>, points: &mut [Pos2], line: Stroke, tips: Tips, round: bool, fringe: f32) {
    // Un disque couvre autant qu'un bout droit de cette longueur.
    let more = match tips {
        Tips::Flat => 0.0,
        Tips::Round => fringe,
        Tips::Longer => line.width * std::f32::consts::FRAC_PI_8,
    } - fringe;
    if more != 0.0 {
        let tip = |end: Pos2, next: Pos2| {
            let along = end - next;
            along.normalized() * more.max(-along.length() / 2.0)
        };
        if let [first, second, ..] = points {
            *first += tip(*first, *second);
        }
        if let [.., second, last] = points {
            *last += tip(*last, *second);
        }
    }
    let disc = |place: &Pos2| Shape::circle_filled(*place, line.width / 2.0, line.color);
    if tips == Tips::Round {
        shapes.extend([points.first(), points.last()].into_iter().flatten().map(disc));
    }
    // `Shape::line` même pour deux points : egui déplacerait un segment seul d'un demi-pixel, à côté des autres.
    let mut start = 0;
    if round {
        for (rank, ends) in points.windows(3).enumerate() {
            let (before, after) = ((ends[1] - ends[0]).normalized(), (ends[2] - ends[1]).normalized());
            if before.dot(after) < SHARP {
                shapes.push(Shape::line(points[start..=rank + 1].to_vec(), line));
                shapes.push(disc(&ends[1]));
                start = rank + 1;
            }
        }
    }
    shapes.push(Shape::line(points[start..].to_vec(), line));
}

/// Le cadre des équipements choisis trop petits pour avoir un relief, et ce que dit le lecteur d'écran de ce qui est choisi.
fn selection(
    ui: &Ui,
    rect: Rect,
    session: &Session,
    drawings: &Drawings,
    screen: &Screen,
    colors: kyf_scene::theme::Theme,
) {
    let painter = ui.painter_at(rect);
    let view = session.view();
    notes::chosen(&painter, rect, session, screen, colors);
    areas::chosen(&painter, rect, session, screen, colors);
    let is_alone = session.selection().len() == 1;
    // En contraste élevé, le relief ne suffit pas : le cadre est toujours là.
    let always = colors == kyf_scene::theme::Theme::Contrast;
    let [ink, plan] = [Token::Selection, Token::Plan].map(|token| theme::color(colors, token));
    for id in session.selection() {
        let Some(device) = session.sheet().device(id) else {
            continue;
        };
        let is_small = view.square_side(device_side(device.size)).is_some();
        if !(always || is_small || !drawings.draws(&device.kind)) {
            continue;
        }
        let Some(place) = session.place(id) else {
            continue;
        };
        let place = kyf_scene::Rect::square(place.center(), place.width().max(SIMPLE_BELOW));
        let place = screen.snap(on_window(rect, &place));
        if !place.expand(2.0 * FRAME_AWAY).intersects(rect) {
            continue;
        }
        if !is_alone && is_small {
            // Serrés les uns contre les autres : un seul trait, au plus près.
            painter.rect_stroke(place.expand(1.0), 0, Stroke::new(1.0, plan), StrokeKind::Inside);
            painter.rect_stroke(
                place.expand(1.0),
                0,
                Stroke::new(FRAME_LINE, ink),
                StrokeKind::Outside,
            );
            continue;
        }
        let mut frame = place.expand(FRAME_AWAY);
        let name = session.name_place(id);
        let name = name.map(|(side, back)| (side, screen.place(&view, &back)));
        // Le cadre s'arrête au nom, même quand celui-ci touche un dessin moins haut ou moins large que sa place.
        if let Some((side, back)) = name {
            let (back, middle) = (back.expand(FRAME_LINE), place.center());
            match side {
                Side::Right => frame.max.x = frame.max.x.min(back.min.x.max(middle.x)),
                Side::Left => frame.min.x = frame.min.x.max(back.max.x.min(middle.x)),
                Side::Below => frame.max.y = frame.max.y.min(back.min.y.max(middle.y)),
                Side::Above => frame.min.y = frame.min.y.max(back.max.y.min(middle.y)),
                Side::Center => {}
            }
        }
        // Un double contour et des coins pleins : le choix se voit aussi sans la couleur.
        painter.rect_stroke(frame, 0, Stroke::new(FRAME_LINE, ink), StrokeKind::Outside);
        painter.rect_stroke(frame, 0, Stroke::new(2.0, plan), StrokeKind::Inside);
        painter.rect_stroke(frame.shrink(2.0), 0, Stroke::new(1.0, ink), StrokeKind::Inside);
        for corner in [
            frame.left_top(),
            frame.right_top(),
            frame.left_bottom(),
            frame.right_bottom(),
        ] {
            let corner = Rect::from_center_size(corner, Vec2::splat(CORNER));
            // Du côté du nom, un coin ne dépasse pas du trait.
            let over = CORNER / 2.0 - FRAME_LINE;
            let by = match name {
                Some((side, back)) if back.intersects(corner) => match side {
                    Side::Right => vec2(-over, 0.0),
                    Side::Left => vec2(over, 0.0),
                    Side::Below => vec2(0.0, -over),
                    Side::Above => vec2(0.0, over),
                    Side::Center => Vec2::ZERO,
                },
                _ => Vec2::ZERO,
            };
            painter.rect_filled(corner.translate(by), 0, ink);
        }
    }

    // Un seul nœud pour ce qui est choisi, pas un par objet. Il existe toujours, pour que son changement soit annoncé.
    // Dans le coin, comme les autres annonces : sur l'objet, il cacherait son bouton au lecteur d'écran.
    let place = Rect::from_min_size(rect.min, vec2(1.0, 1.0));
    let node = ui.interact(place, ui.scope_id().with("selection"), Sense::hover());
    let label = match (session.selected(), session.selection()) {
        (_, []) => "Aucun équipement choisi".to_owned(),
        (Some(device), _) => format!("Équipement choisi : {}", device.name),
        (None, [other]) => session.name(other).unwrap_or_default(),
        (None, all) => format!("{} choisis", texts::elements(all.len())),
    };
    node.widget_info(|| WidgetInfo::labeled(accesskit::Role::Status, true, &label));
    ui.ctx().accesskit_node_builder(node.id, |node| {
        node.set_live(accesskit::Live::Polite);
    });
}

/// Les poignées : d'où tirer un câble, et ses bouts à détacher.
fn grips(painter: &egui::Painter, rect: Rect, (session, tools): (&Session, &Tools), palette: &Palette) {
    let [ink, plan] = [Token::Selection, Token::Plan].map(|token| theme::color(palette.scene, token));
    let held = tools.grip(session).cloned();
    for (grip, place) in tools.grips() {
        let center = rect.min + vec2(place.x as f32, place.y as f32);
        let is_lit = held.as_ref() == Some(grip);
        let (fill, line) = if is_lit { (ink, plan) } else { (plan, ink) };
        match grip {
            Grip::Device(_) => {
                painter.circle(center, 8.0, fill, Stroke::new(1.5, ink));
                for size in [vec2(8.0, 1.5), vec2(1.5, 8.0)] {
                    painter.rect_filled(Rect::from_center_size(center, size), 0, line);
                }
            }
            Grip::End(..) => {
                painter.circle(
                    center,
                    if is_lit { 6.0 } else { 5.0 },
                    fill,
                    Stroke::new(2.0, ink),
                );
            }
        }
    }
}

/// Vrai pour une flèche ou Tab : le clavier se promène.
fn walks(event: &Event) -> bool {
    let Event::Key {
        key,
        pressed: true,
        modifiers,
        ..
    } = event
    else {
        return false;
    };
    let is_arrow = matches!(
        key,
        egui::Key::ArrowLeft | egui::Key::ArrowRight | egui::Key::ArrowUp | egui::Key::ArrowDown
    );
    is_arrow || *key == egui::Key::Tab && !modifiers.command
}

/// Par-dessus le plan : les tirets d'alignement, le cadre de sélection, le cadre du clavier et le câble en main. `top` :
/// la place de l'en-tête.
fn marks(ui: &Ui, rect: Rect, session: &Session, tools: &Tools, (current, top): (Option<Rect>, f32)) {
    let colors = Palette::now(ui.ctx()).scene;
    let painter = ui.painter_at(rect);
    let view = session.view();
    let on_window = |point: Point| {
        let point = view.to_screen(point);
        rect.min + vec2(point.x as f32, point.y as f32)
    };
    let (dash, hole, away) = GUIDE;
    let away = away + (device_side(DeviceSize::Normal) * view.zoom / 2.0) as f32;
    for (from, to) in tools.guides() {
        let (from, to) = (on_window(from), on_window(to));
        // Entre les deux dessins, sans passer dessus.
        let along = (to - from).normalized() * away;
        if (to - from).length() > 2.0 * away {
            let line = Stroke::new(1.0, theme::color(colors, Token::Text));
            let ends = [from + along, to - along];
            painter.extend(Shape::dashed_line(&ends, line, dash, hole));
        }
    }
    if let Some(frame) = tools.frame() {
        let color = theme::color(colors, Token::Selection);
        let frame = Rect::from_two_pos(on_window(frame.min), on_window(frame.max));
        painter.rect(
            frame,
            0,
            color.gamma_multiply(FRAME_FILL),
            Stroke::new(1.0, color),
            StrokeKind::Inside,
        );
    }
    areas::going(&painter, rect, session, tools);
    let palette = Palette::now(ui.ctx());
    let below = rect.with_min_y(rect.top() + top);
    let tag = plug::Tag::of(ui, below, session, tools);
    // Sous les poignées : un nom large peut mener le cadre jusqu'à elles.
    let ring = |place: Rect| {
        let (away, line) = KEYBOARD;
        let line = Stroke::new(line, theme::color(colors, Token::Selection));
        painter.rect_stroke(place.expand(away), theme::RADIUS_PANEL, line, StrokeKind::Outside);
    };
    // L'équipement de départ se voit déjà à son relief : le cadre n'entoure que son étiquette.
    let own_tag = tag.as_ref().filter(|tag| session.current() == Some(&tag.device));
    // Une zone ou une note choisie a déjà son trait et ses poignées : deux cadres l'un dans l'autre ne diraient rien de plus.
    let area = session.selected_area().map(|area| &area.id);
    let framed = area.or_else(|| session.selected_note().map(|note| &note.id));
    let is_framed = framed.is_some() && framed == session.current();
    if let (Some(place), None) = (current.filter(|_| !is_framed), own_tag) {
        ring(place);
    }
    plug::corners(&painter, rect, session, &palette);
    if let (Some(_), Some(tag)) = (current, own_tag) {
        ring(tag.place);
    }
    plug::cable(&painter, rect, session, tools, &palette);
    plug::relation(&painter, rect, session, tools, &palette);
    if let Some(tag) = &tag {
        tag.show(ui, &painter, &palette);
    }
}
