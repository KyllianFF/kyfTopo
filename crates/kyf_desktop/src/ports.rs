//! Le menu des ports d'un équipement, pour le câble en main (planches 2B et 2E), ou pour changer le port d'un câble branché (2F).

pub(crate) mod glide;
mod spot;

use crate::bar::{BETWEEN, EDGE, FOOTER};
use crate::cables;
use crate::catalog::is_repeated;
use crate::theme::{Palette, RADIUS_TOUCH, SMALL, TEXT, regular, shadow, strong};
use crate::widgets::{
    Button, Field, Glyph, HEIGHT, Look, MOST_SEARCHED, announce, bound, clip_node, enter_field, focus_ring,
    panel_frame, written,
};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, Event, EventFilter, FocusDirection, Id, Key, Modifiers,
    PointerButton, Rect, RectAlign, Response, ScrollArea, Sense, Stroke, StrokeKind, Tooltip, Ui, Vec2,
    WidgetInfo,
    accesskit::Role,
    pos2,
    text::{LayoutJob, TextFormat, TextWrapping},
    text_edit::TextEditState,
    vec2,
};
use glide::Glide;
use kyf_app::files::Work;
use kyf_app::model::{Device, ObjectId, fold};
use kyf_app::session::Session;
use kyf_app::{PlugPort, PortChoice, PortMenu, texts};
use kyf_scene::{Point, View};
use spot::Scene;

/// Dans une fenêtre moins large, le menu se pose en bas, d'un bord à l'autre.
const NARROW: f32 = 620.0;
/// Le trait qui relie le menu à son équipement, et le bord du port proposé.
const TIE: f32 = 2.0;
const NEXT: f32 = 2.0;

/// Largeur du menu, et sa marge.
const WIDTH: f32 = 332.0;
const PAD: f32 = 10.0;
/// Les ports : colonnes, hauteur de chacun, écart entre deux.
const COLUMNS: usize = 3;
const CELL: (f32, f32) = (40.0, 4.0);
/// Rangées visibles : au plus, au moins, et au moins en bas d'une fenêtre étroite, où l'équipement se voit au-dessus.
const ROWS: (f32, f32, f32) = (6.0, 1.5, 1.0);
/// Hauteur d'une ligne de texte.
const TEXT_LINE: f32 = 18.0;
/// Largeur de la barre de défilement, et sa marge.
const BAR: f32 = 6.0;
/// Côté de la flèche devant un nom.
const ARROW: f32 = 11.0;
/// Côté de la case à cocher.
const BOX: f32 = 16.0;
/// Largeur de la phrase d'un port pris, au plus.
const TAKEN: f32 = 270.0;
const FILTER: &str = "Filtrer (1/5, eth0…)";
const FREE_ONLY: &str = "Libres seulement";
const ADD: &str = "Ajouter un port et y brancher";
const NONE_FREE: &str = "Aucun port libre : ajouter un port et y brancher";
const NO_PORT: &str = "Cet équipement n'a pas encore de port.";
const NOBODY: &str = "Aucun port ne correspond.";
const CLOSE: &str = "Fermer le menu des ports";

/// Ce qui est demandé.
#[derive(Clone, Debug)]
pub enum Pick {
    Plug(PlugPort),
    /// La croix : rien ne change, et un câble en main le reste.
    Close,
}

/// Ce qui entoure le menu, en pixels de la fenêtre.
#[derive(Clone, Copy, Debug)]
pub struct Near {
    /// L'icône de son équipement, puis la place de ce qui s'écrit à côté.
    pub icon: Rect,
    pub text: Option<Rect>,
    /// L'autre bout du câble : son icône, puis tout ce qu'il occupe.
    pub other: Option<(Rect, Rect)>,
    /// La barre du câble dont on change le port.
    pub bar: Option<Rect>,
    /// Ce que les barres laissent du plan.
    pub free: Rect,
    /// La fenêtre entière, et la hauteur du message qui s'y montre.
    pub all: Rect,
    pub message: f32,
    /// De combien le plan a glissé pour ce menu, puis ce qu'il lui reste à faire.
    pub slid: (Vec2, Vec2),
}

/// Vrai si le menu se pose en bas dans une fenêtre de cette largeur.
pub fn is_low(width: f32) -> bool {
    width < NARROW
}

/// Où va le clavier.
#[derive(Clone, Copy, PartialEq)]
enum To {
    Filter,
    Port,
    Add,
}

/// Le menu des ports. Ouvert tant qu'un équipement en montre.
#[derive(Default)]
pub struct Ports {
    device: Option<ObjectId>,
    text: String,
    free_only: bool,
    /// Le port où le clavier s'arrête.
    active: Option<ObjectId>,
    /// Vrai s'il se voit : le filtre peut tout cacher.
    is_lit: bool,
    asks: Option<To>,
    /// Il faut faire voir ce port.
    shows: bool,
    /// Tout ce qui peut avoir le clavier.
    ids: Vec<Id>,
    /// Le clavier a bougé depuis l'ouverture : son cadre se voit.
    is_moved: bool,
    /// Le menu ne fait que s'ouvrir : les touches de cette image ne sont pas pour lui.
    is_new: bool,
    /// La place pour laquelle le plan a déjà glissé : la fenêtre, ce que les barres en laissent, et le message.
    settled: Option<(Rect, Rect, f32)>,
    /// Un bandeau déplace le plan : la place est à revoir.
    is_shaken: bool,
    /// De combien il doit encore glisser, et si c'est d'un coup.
    wants: Option<(Vec2, bool)>,
    glide: Option<Glide>,
    /// Où commence le menu, s'il est posé en bas.
    low: Option<f32>,
    /// Il couvre la barre du câble là où le plan s'arrête, puis là où il est.
    cuts: [bool; 2],
}

impl Ports {
    /// Le ferme. Le plan revient d'où il a glissé.
    pub fn close(&mut self) {
        if self.device.is_some() {
            let mut glide = self.glide.take();
            if let Some(glide) = &mut glide {
                glide.go_back(Point::default());
            }
            *self = Self {
                glide,
                ..Self::default()
            };
        }
    }

    /// Le ferme, et le clavier va au plan. Le plan revient d'où il a glissé, puis là où le mène `goes`, d'un seul mouvement.
    pub fn close_to(&mut self, work: Option<Work>, session: &mut Session, goes: impl FnOnce(&mut Session)) {
        self.lift(work, session);
        let home = session.view();
        goes(session);
        if let Some(mut glide) = self.glide.take() {
            let to = session.view().origin;
            let by = |from: f64, to: f64| (from - to) * home.zoom;
            glide.go_back(Point::new(by(home.origin.x, to.x), by(home.origin.y, to.y)));
            session.set_view(home);
            glide.lay(session);
            self.glide = Some(glide);
        }
        self.close();
    }

    /// Avant que la fenêtre ne change la vue, pour sa taille ou un bandeau : lui rend celle de départ. [`Ports::lay`] repose le
    /// glissement.
    pub fn lift(&mut self, work: Option<Work>, session: &mut Session) {
        glide::lift(&mut self.glide, work, session);
    }

    /// Repose le glissement. `shakes` : un bandeau déplace encore le plan.
    pub fn lay(&mut self, session: &mut Session, shakes: bool) {
        if let Some(glide) = &mut self.glide {
            glide.lay(session);
        }
        self.is_shaken = shakes && self.is_open();
    }

    /// On va ailleurs : le plan ne revient pas.
    pub fn stay(&mut self) {
        self.glide = None;
    }

    /// On quitte ce schéma : le menu se ferme, et le plan revient d'un coup.
    pub fn give_back(&mut self, work: Option<Work>, session: &mut Session) {
        self.close();
        if let Some((mut glide, work)) = self.glide.take().zip(work) {
            glide.turn(work, session, (0.0, 0.0));
        }
    }

    /// Vrai si le cadre du clavier se voit dans le menu.
    pub fn rings(&self) -> bool {
        self.is_moved
    }

    /// Vrai si le menu couvre la barre du câble, même en partie. Elle se cache alors jusqu'à ce qu'il se ferme : coupée en deux, elle se
    /// lirait mal.
    pub fn cuts_bar(&self) -> bool {
        self.cuts.contains(&true)
    }

    /// Où commence le menu, s'il est posé en bas.
    pub fn low(&self) -> Option<f32> {
        self.low
    }

    /// De combien le plan a glissé, puis ce qu'il lui reste à faire.
    pub fn slid(&self, work: Option<Work>, view: View) -> (Vec2, Vec2) {
        let glide = self.glide.as_ref().zip(work);
        glide.map_or((Vec2::ZERO, Vec2::ZERO), |(glide, work)| glide.slid(work, view))
    }

    /// Fait glisser le plan, ou le ramène. À appeler à chaque image, menu ouvert ou non.
    pub fn turn_plan(&mut self, ui: &Ui, work: Option<Work>, session: &mut Session) {
        let Some(work) = work else { return };
        if let Some(by) = self.wants.take() {
            self.glide = Some(Glide::new(work, session.view(), by, self.glide.take()));
        }
        glide::turn(&mut self.glide, ui, Some(work), session);
    }

    /// Vrai si cet objet d'egui est à lui.
    pub fn holds(&self, id: Id) -> bool {
        self.ids.contains(&id)
    }

    /// Le port en évidence : le proposé, ou celui où les flèches sont allées.
    pub fn active(&self) -> Option<&ObjectId> {
        self.active.as_ref().filter(|_| self.is_lit)
    }

    /// Vrai s'il est ouvert.
    pub fn is_open(&self) -> bool {
        self.device.is_some()
    }

    /// Vrai si le clavier est dans le filtre, et que rien n'y est tapé.
    pub fn is_blank(&self, ctx: &egui::Context) -> bool {
        self.is_open() && self.text.is_empty() && ctx.memory(|memory| memory.has_focus(filter_id()))
    }

    /// Vrai si le filtre peut remettre ce que Ctrl+Z vient d'y défaire.
    pub fn redoes(&self, ctx: &egui::Context) -> bool {
        let state = TextEditState::load(ctx, filter_id());
        state.is_some_and(|state| {
            let cursor = state.cursor.char_range().unwrap_or_default();
            state.undoer().has_redo(&(cursor, self.text.clone()))
        })
    }

    /// Le clavier vient, ou revient : au filtre si l'on vient d'y taper, sinon là où il était dans les ports.
    pub fn take_keyboard(&mut self, is_typed: bool) {
        if self.asks.is_none() || is_typed {
            self.asks = Some(if is_typed { To::Filter } else { To::Port });
        }
    }

    /// Tab fait le tour du menu sans en sortir. À donner avant que rien ne soit posé : egui l'enverrait au voisin.
    pub fn turn(&mut self, ctx: &egui::Context) {
        let step: isize = ctx.input(|input| {
            let steps = input.events.iter().map(|event| match event {
                Event::Key {
                    key: Key::Tab,
                    pressed: true,
                    modifiers,
                    ..
                } if !modifiers.command && !modifiers.alt => 1 - 2 * isize::from(modifiers.shift),
                _ => 0,
            });
            steps.sum()
        });
        let count = self.ids.len() as isize;
        if step == 0 || count == 0 {
            return;
        }
        self.is_moved = true;
        ctx.memory_mut(|memory| {
            let own = memory.focused();
            let own = own.and_then(|own| self.ids.iter().position(|id| *id == own));
            // D'ailleurs, Tab entre par le premier, et Maj+Tab par le dernier.
            let from = own.map_or(if step > 0 { -1 } else { count }, |own| own as isize);
            memory.move_focus(FocusDirection::None);
            memory.request_focus(self.ids[(from + step).rem_euclid(count) as usize]);
        });
    }

    /// Prêt pour cet équipement : le port proposé a le clavier, sinon le bouton qui en ajoute un.
    fn open(&mut self, device: &Device, menu: &PortMenu) {
        if self.device.as_ref() == Some(&device.id) {
            return;
        }
        let asks = if menu.proposed.is_some() {
            To::Port
        } else {
            To::Add
        };
        *self = Self {
            device: Some(device.id.clone()),
            active: menu.proposed.clone(),
            asks: Some(asks),
            shows: true,
            is_new: true,
            glide: self.glide.take(),
            ..Self::default()
        };
    }

    /// Pose le menu près de l'équipement, ou en bas d'une fenêtre étroite. `title` : ce que l'on y fait. Rend ce qui est demandé, et vrai si c'est à la souris.
    pub fn show(
        &mut self,
        ui: &Ui,
        palette: &Palette,
        (device, title): (&Device, &str),
        menu: &PortMenu,
        near: &Near,
    ) -> Option<(Pick, bool)> {
        self.open(device, menu);
        let is_new = std::mem::take(&mut self.is_new);
        if is_new && let Some(mut state) = TextEditState::load(ui.ctx(), filter_id()) {
            // Ce qui a été tapé et défait dans un autre menu n'y revient pas.
            state.clear_undoer();
            state.store(ui.ctx(), filter_id());
        }
        self.is_moved |= !is_new && ui.input(|input| input.events.iter().any(moves_keyboard));
        // Sa hauteur ne suit pas le filtre : rien ne saute pendant que l'on écrit.
        let has_ports = !menu.ports.is_empty();
        let head = HEIGHT
            + if has_ports {
                BETWEEN + HEIGHT + BETWEEN + TEXT_LINE
            } else {
                TEXT_LINE + BETWEEN
            };
        let around = 2.0 * PAD + 2.0 + head + BETWEEN + HEIGHT;
        let rows = menu.ports.len().div_ceil(COLUMNS) as f32;
        let tall = |rows: f32| rows * (CELL.0 + CELL.1) - CELL.1;
        let height = |most: f32| {
            let grid = if has_ports {
                BETWEEN + tall(rows.min(most))
            } else {
                0.0
            };
            around + grid
        };
        // Le plan ne glisse que pour un menu qui s'ouvre, ou pour une autre place : jamais contre la main qui le déplace.
        let message = self.low.map_or(0.0, |_| near.message);
        let before = self.settled.replace((near.all, near.free, message));
        let is_shaken = std::mem::take(&mut self.is_shaken);
        let slides = is_shaken || self.settled != before;
        // Pour une autre place, on repart de la vue sans menu : le plan ne reste pas décalé pour rien.
        let (slid, rest) = near.slid;
        let from = if slides && before.is_some() { -slid } else { rest };
        let scene = Scene {
            icon: near.icon.translate(from),
            text: near.text.map(|text| text.translate(from)),
            other: near
                .other
                .map(|(icon, all)| (icon.translate(from), all.translate(from))),
            bar: near.bar.map(|bar| bar.translate(from)),
            free: near.free,
            width: WIDTH.min(near.free.width()),
            heights: (height(ROWS.1), height(ROWS.0)),
            is_narrow: is_low(near.all.width()),
            low: (near.all.bottom() - FOOTER - EDGE, height(ROWS.2), near.message),
        };
        let spot = spot::find(&scene, slides);
        let rest = from + spot.slide;
        if rest != near.slid.1 {
            // La fenêtre ou le bandeau bougent déjà : le plan les suit sans traîner.
            let at_once = is_shaken || before.is_some_and(|(all, ..)| all != near.all);
            self.wants = Some((rest, at_once));
        }
        self.low = spot.is_low.then_some(spot.menu.top());
        let covers = |bar: Option<Rect>| bar.is_some_and(|bar| bar.intersects(spot.menu));
        // Une fois cachée, elle ne revient pas parce que le plan bouge : elle clignoterait.
        let was_cut = self.cuts[0] && !slides;
        let last = scene.bar.map(|bar| bar.translate(spot.slide));
        self.cuts = [was_cut || covers(last), covers(near.bar)];
        // Tant que le plan glisse, le trait n'aurait pas de bout.
        if let Some(tie) = spot.tie.filter(|_| rest.length() < 0.5) {
            ui.painter().line_segment(tie, Stroke::new(TIE, palette.ink));
        }
        let (at, width) = (spot.menu.min.round(), spot.menu.width());
        let grid = (spot.menu.height() - around - BETWEEN).max(0.0);
        let frame = panel_frame(palette)
            .stroke(Stroke::new(1.0, palette.border))
            .shadow(shadow(palette))
            .inner_margin(PAD);
        egui::Area::new(Id::unique("Ports"))
            .accessible_name(title)
            .role(Role::Dialog)
            .order(egui::Order::Foreground)
            .fixed_pos(at)
            .fade_in(false)
            .show(ui.ctx(), |ui| {
                let inner = frame.show(ui, |ui| {
                    // Réduite, une fenêtre n'a plus de largeur.
                    ui.set_width((width - 2.0 * PAD - 2.0).max(0.0));
                    ui.spacing_mut().item_spacing = vec2(BETWEEN, BETWEEN);
                    self.content(ui, palette, title, menu, grid)
                });
                bound(ui);
                inner.inner
            })
            .inner
    }

    fn content(
        &mut self,
        ui: &mut Ui,
        palette: &Palette,
        title: &str,
        menu: &PortMenu,
        grid: f32,
    ) -> Option<(Pick, bool)> {
        let mut pick = None;
        let mut ids = Vec::new();
        let is_ready = !ui.is_sizing_pass();
        let has_ports = !menu.ports.is_empty();
        let filter = filter_id();
        if !has_ports {
            self.asks.take_if(|to| *to == To::Filter);
        }
        let mut home = None;
        let arrives = is_ready && self.asks.take_if(|to| *to == To::Filter).is_some();
        if arrives {
            enter_field(ui, filter, &self.text, false);
        }

        // Le titre et la croix.
        let width = ui.available_width();
        let (row, label) = ui.allocate_exact_size(vec2(width, HEIGHT), Sense::hover());
        label.widget_info(|| WidgetInfo::labeled(Role::Label, true, title));
        written(
            ui,
            title,
            strong(TEXT),
            palette.ink,
            row.min + vec2(2.0, 0.0),
            vec2(width - HEIGHT - 6.0, HEIGHT),
        );
        let close = Rect::from_min_max(pos2(row.right() - HEIGHT, row.top()), row.max);
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(close));
        let close = Button::glyph(CLOSE, Glyph::Close).show(&mut child, palette);
        ids.push(close.id);
        if close.clicked() {
            pick = Some((Pick::Close, close.clicked_by(PointerButton::Primary)));
        }

        if has_ports {
            self.filter(ui, palette, (filter, arrives), &mut ids);
            let count = texts::free_ports(menu.free, menu.ports.len());
            let (row, label) = ui.allocate_exact_size(vec2(width, TEXT_LINE), Sense::hover());
            label.widget_info(|| WidgetInfo::labeled(Role::Label, true, &count));
            written(
                ui,
                &count,
                regular(SMALL),
                palette.second,
                row.min + vec2(2.0, 0.0),
                row.size(),
            );
            let found = self.found(menu);
            let said = match &*found {
                _ if self.text.trim().is_empty() => String::new(),
                [] => NOBODY.to_owned(),
                [port] => texts::spoken_port(port),
                [port, ..] => format!("{} ports, {}", found.len(), texts::spoken_port(port)),
            };
            announce(ui, "trouvés", row.min, &said);
            let plugged = self.grid(ui, palette, (&found, menu.proposed.as_ref()), grid, &mut ids);
            // Quand le filtre cache tout, le clavier reste au filtre.
            home = Some(
                self.active
                    .as_ref()
                    .filter(|_| !found.is_empty())
                    .map_or(filter, cell),
            );
            pick = pick.or(plugged);
        } else {
            let (row, label) = ui.allocate_exact_size(vec2(width, TEXT_LINE), Sense::hover());
            label.widget_info(|| WidgetInfo::labeled(Role::Label, true, NO_PORT));
            written(
                ui,
                NO_PORT,
                regular(TEXT),
                palette.second,
                row.min + vec2(2.0, 0.0),
                row.size(),
            );
        }

        let add = if menu.free == 0 {
            // Plus rien d'autre à faire ici : c'est le bouton principal.
            Button::text(NONE_FREE, Look::Primary)
        } else {
            Button::text(ADD, Look::Framed).with(Glyph::Plus)
        };
        // Le menu s'ouvre avec le clavier sur ce bouton : son cadre attend que le clavier bouge.
        let add = add.width(width).rings(self.is_moved).show(ui, palette);
        ids.push(add.id);
        if add.clicked() {
            let by_mouse = add.clicked_by(PointerButton::Primary);
            pick = Some((Pick::Plug(PlugPort::New(menu.new_kind)), by_mouse));
        }

        if is_ready {
            let home = home
                .filter(|_| menu.free > 0 || !self.text.is_empty())
                .unwrap_or(add.id);
            let to = match self.asks.take_if(|to| *to != To::Filter) {
                Some(To::Port) => Some(home),
                Some(To::Add) => Some(add.id),
                _ => None,
            };
            // Un clic à côté des boutons, ou sur l'équipement, a pu laisser le clavier à personne : une lettre irait au plan.
            let is_lost =
                ui.memory(|memory| memory.focused().is_none() && memory.top_modal_layer().is_none());
            let is_lost = is_lost && !egui::Popup::is_any_open(ui.ctx());
            if let Some(to) = to.or_else(|| is_lost.then_some(home)) {
                ui.memory_mut(|memory| memory.request_focus(to));
                ui.ctx().request_repaint();
            }
            self.ids = ids;
        } else {
            ui.ctx().request_repaint();
        }
        // Une touche tenue n'en choisit pas deux de suite.
        pick.filter(|_| !is_repeated(ui))
    }

    /// Le champ, et la case « Libres seulement ». `arrives` : le clavier vient d'aller au champ.
    fn filter(&mut self, ui: &mut Ui, palette: &Palette, (filter, arrives): (Id, bool), ids: &mut Vec<Id>) {
        if ui.memory(|memory| memory.has_focus(filter)) {
            // Prises avant le champ : depuis lui, on descend dans les ports.
            let goes_down = ui.input_mut(|input| {
                let down = input.consume_key(Modifiers::NONE, Key::ArrowDown);
                input.consume_key(Modifiers::NONE, Key::Enter) || down
            });
            if goes_down {
                self.asks = Some(To::Port);
            }
        }
        let undoes = ui.memory(|memory| memory.has_focus(filter))
            && ui.input(|input| input.modifiers.command && input.key_pressed(Key::Z));
        let before = undoes.then(|| self.text.clone());
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), HEIGHT), Sense::hover());
        let text = ui
            .painter()
            .layout_no_wrap(FREE_ONLY.to_owned(), regular(SMALL), Color32::PLACEHOLDER);
        let check = BOX + 6.0 + text.size().x + 4.0;
        let mut field = row;
        field.max.x -= check + BETWEEN;
        ids.push(filter);
        let field = Field::new(filter, "Filtrer les ports")
            .hint(FILTER)
            .most(MOST_SEARCHED)
            .arrives(arrives)
            .show(ui, palette, field, &mut self.text);
        if before.is_some_and(|before| before == self.text) {
            // Le champ ne se souvient plus de ce qui a été tapé avant qu'on le quitte.
            self.text.clear();
            self.shows = true;
        }
        if field.changed() {
            (self.shows, self.is_moved) = (true, false);
        }

        let place = Rect::from_min_max(pos2(row.right() - check, row.top()), row.max);
        let id = Id::unique("Ports").with("libres");
        let response = ui.interact(place, id, Sense::click());
        if response.clicked() {
            self.free_only = !self.free_only;
            self.shows = true;
        }
        response.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, self.free_only, FREE_ONLY));
        ids.push(id);
        let square = Rect::from_center_size(
            pos2(place.left() + 2.0 + BOX / 2.0, place.center().y),
            egui::Vec2::splat(BOX),
        );
        let fill = if self.free_only {
            palette.ink
        } else {
            palette.field
        };
        let edge = if response.hovered() {
            palette.ink
        } else {
            palette.border
        };
        ui.painter()
            .rect(square, 1, fill, Stroke::new(1.0, edge), StrokeKind::Inside);
        if self.free_only {
            Glyph::Check.paint_in(ui.painter(), square.center(), BOX - 2.0, palette.on_ink);
        }
        let at = pos2(square.right() + 6.0, place.center().y - text.size().y / 2.0);
        ui.painter().galley(at, text, palette.ink);
        focus_ring(ui, &response, place.shrink2(vec2(0.0, 5.0)), palette);
    }

    /// Les ports que montre le filtre.
    fn found<'a>(&self, menu: &'a PortMenu) -> Vec<&'a PortChoice> {
        let text = fold(self.text.trim());
        let ports = menu.ports.iter();
        let ports = ports.filter(|port| !self.free_only || port.block.is_none());
        let holds = |port: &&PortChoice| {
            let towards = port.towards.iter().any(|name| fold(name).contains(&text));
            text.is_empty() || fold(&port.name).contains(&text) || towards
        };
        ports.filter(holds).collect()
    }

    fn grid(
        &mut self,
        ui: &mut Ui,
        palette: &Palette,
        (found, proposed): (&[&PortChoice], Option<&ObjectId>),
        tall: f32,
        ids: &mut Vec<Id>,
    ) -> Option<(Pick, bool)> {
        // Le port du clavier est caché par le filtre : le premier libre, sinon le premier.
        let known = found
            .iter()
            .position(|port| Some(&port.id) == self.active.as_ref());
        let first = || found.iter().position(|port| port.block.is_none());
        let active = known.or_else(first).unwrap_or(0);
        let active = self.keys(ui, found, active);
        self.is_lit = !found.is_empty();
        self.active = found
            .get(active)
            .map(|port| port.id.clone())
            .or(self.active.take());
        let width = ui.available_width();
        crate::widgets::scroll_style(ui, palette, BAR);
        let area = ScrollArea::vertical()
            .id_salt("ports")
            .max_height(tall)
            .min_scrolled_height(tall)
            .auto_shrink(false);
        let mut pick = None;
        area.show(ui, |ui| {
            if found.is_empty() {
                let (row, label) = ui.allocate_exact_size(vec2(width, CELL.0), Sense::hover());
                label.widget_info(|| WidgetInfo::labeled(Role::Label, true, NOBODY));
                written(
                    ui,
                    NOBODY,
                    regular(TEXT),
                    palette.second,
                    row.min + vec2(2.0, 0.0),
                    row.size(),
                );
                return;
            }
            let (height, gap) = CELL;
            let count = COLUMNS as f32;
            let room = width - BAR - ui.spacing().scroll.bar_inner_margin;
            let side = (room - (count - 1.0) * gap) / count;
            let rows = found.len().div_ceil(COLUMNS) as f32;
            let whole = vec2(room, rows * (height + gap) - gap);
            let (whole, _) = ui.allocate_exact_size(whole, Sense::hover());
            for (rank, port) in found.iter().enumerate() {
                let (row, column) = ((rank / COLUMNS) as f32, (rank % COLUMNS) as f32);
                let corner = whole.min + vec2(column * (side + gap), row * (height + gap));
                let rect = Rect::from_min_size(corner, vec2(side, height));
                let is_active = rank == active;
                // Le port proposé garde son bord épais quand le clavier est allé ailleurs.
                let is_next = if self.is_moved {
                    Some(&port.id) == proposed
                } else {
                    is_active
                };
                let response = port_at(ui, palette, rect, port, (is_active, is_next, self.is_moved));
                if is_active {
                    ids.push(response.id);
                    if std::mem::take(&mut self.shows) {
                        ui.scroll_to_rect(rect, None);
                    }
                }
                if response.clicked() {
                    let by_mouse = response.clicked_by(PointerButton::Primary);
                    pick = Some((Pick::Plug(PlugPort::Existing(port.id.clone())), by_mouse));
                }
            }
        });
        pick
    }

    /// Les touches prises par un port. Rend celui où va le clavier.
    fn keys(&mut self, ui: &Ui, found: &[&PortChoice], active: usize) -> usize {
        let Some(own) = found.get(active) else {
            return active;
        };
        if !ui.memory(|memory| memory.has_focus(cell(&own.id))) {
            return active;
        }
        let last = found.len() - 1;
        let mut next = active;
        ui.input(|input| {
            for event in &input.events {
                if let Event::Key {
                    key, pressed: true, ..
                } = event
                {
                    next = match key {
                        Key::ArrowLeft => next.saturating_sub(1),
                        Key::ArrowRight => (next + 1).min(last),
                        Key::ArrowDown if next + COLUMNS <= last => next + COLUMNS,
                        Key::ArrowDown if next / COLUMNS < last / COLUMNS => last,
                        Key::ArrowUp if next >= COLUMNS => next - COLUMNS,
                        Key::ArrowUp => {
                            self.asks = Some(To::Filter);
                            next
                        }
                        Key::Home => 0,
                        Key::End => last,
                        _ => next,
                    };
                }
            }
        });
        if next != active {
            ui.memory_mut(|memory| memory.request_focus(cell(&found[next].id)));
            self.shows = true;
        }
        next
    }
}

/// Le filtre, pour egui.
fn filter_id() -> Id {
    Id::unique("Ports").with("filtre")
}

/// Le nom d'un port pour egui.
fn cell(id: &ObjectId) -> Id {
    Id::unique("Ports").with(id.as_str())
}

/// Vrai si cette touche peut mener le clavier ailleurs dans le menu.
fn moves_keyboard(event: &Event) -> bool {
    let Event::Key {
        key, pressed: true, ..
    } = event
    else {
        return false;
    };
    matches!(
        key,
        Key::Tab | Key::ArrowLeft | Key::ArrowRight | Key::ArrowUp | Key::ArrowDown | Key::Home | Key::End
    )
}

/// Pose un port. `is_active` : le clavier s'y arrête, et sur lui seul. `is_next` : c'est le port proposé. `rings` : le cadre du clavier se voit.
fn port_at(
    ui: &Ui,
    palette: &Palette,
    rect: Rect,
    port: &PortChoice,
    (is_active, is_next, rings): (bool, bool, bool),
) -> Response {
    let stops = if is_active {
        Sense::FOCUSABLE
    } else {
        Sense::empty()
    };
    let response = ui.interact(rect, cell(&port.id), Sense::CLICK | stops);
    let is_free = port.block.is_none();
    let name = texts::spoken_port(port);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, is_free, &name));
    if response.has_focus() {
        let filter = EventFilter {
            horizontal_arrows: true,
            vertical_arrows: true,
            ..EventFilter::default()
        };
        ui.memory_mut(|memory| memory.set_focus_lock_filter(response.id, filter));
    }
    clip_node(ui, &response);
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let painter = ui.painter();
    let corner = CornerRadius::same(RADIUS_TOUCH);
    let is_next = is_free && is_next;
    let is_lit = is_free && response.hovered();
    let (fill, ink, second) = match (is_free, is_lit) {
        (true, true) => (palette.active, palette.on_active, palette.on_active),
        (true, false) => (palette.field, palette.ink, palette.second),
        (false, _) => (palette.surface, palette.second, palette.second),
    };
    painter.rect_filled(rect, corner, fill);
    if is_free {
        let edge = if is_next {
            Stroke::new(NEXT, palette.ink)
        } else {
            Stroke::new(1.0, palette.border)
        };
        painter.rect_stroke(rect, corner, edge, StrokeKind::Inside);
    } else {
        // Pris : un tour en tirets, sans compter sur la couleur.
        let line = Stroke::new(1.0, palette.border);
        let edge = rect.shrink(0.5);
        for ends in [
            [edge.left_top(), edge.right_top()],
            [edge.right_top(), edge.right_bottom()],
            [edge.left_bottom(), edge.right_bottom()],
            [edge.left_top(), edge.left_bottom()],
        ] {
            cables::dashed(painter, &ends, line, &[3.0, 3.0]);
        }
    }
    let font = if is_next { strong(TEXT) } else { regular(TEXT) };
    // `before` : la place d'une flèche, devant le texte.
    let line = |text: &str, font: egui::FontId, color: Color32, y: f32, before: f32| {
        let mut job = LayoutJob::simple_singleline(text.to_owned(), font, color);
        job.wrap = TextWrapping::truncate_at_width(rect.width() - 12.0 - before);
        let galley = painter.layout_job(job);
        let middle = pos2(rect.center().x + before / 2.0, y);
        let at = Align2::CENTER_CENTER.anchor_size(middle, galley.size());
        painter.galley(at.min, galley, color);
        at.min.x - before
    };
    line(&port.name, font, ink, rect.top() + 13.0, 0.0);
    let leads = texts::port_towards(port).is_some();
    let before = if leads { ARROW + 3.0 } else { 0.0 };
    let state = texts::port_state(port);
    let y = rect.top() + 28.0;
    let left = line(state, regular(SMALL), second, y, before);
    if leads {
        Glyph::Right.paint_in(painter, pos2(left + ARROW / 2.0, y), ARROW, second);
    }
    if rings {
        // Au bord du port : le bord épais reste entier dedans.
        focus_ring(ui, &response, rect.shrink(1.0), palette);
    }
    if !is_free {
        // Au-dessus : dessous, elle couvrirait le bouton qui ajoute un port.
        let mut tip = Tooltip::for_enabled(&response);
        tip.popup = tip.popup.align(RectAlign::TOP_START);
        tip.show(|ui| {
            let mut job = LayoutJob::default();
            job.wrap.max_width = TAKEN;
            let taken = texts::port_taken(port);
            let (start, rest) = match &taken {
                Some(taken) => (taken.name.as_deref().unwrap_or_default(), &*taken.text),
                None => ("", &*name),
            };
            for (text, font) in [(start, strong(TEXT)), (rest, regular(TEXT))] {
                job.append(text, 0.0, TextFormat::simple(font, palette.ink));
            }
            ui.label(job);
        });
    }
    response
}
