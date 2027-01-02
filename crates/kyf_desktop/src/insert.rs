//! La ligne « / » : quelques lettres, Entrée, et l'équipement est posé sous le pointeur (planche 2A). Si un équipement est choisi, sa
//! dernière ligne propose de s'y relier : Ctrl+Entrée (planche 2F).

use crate::bar::{EDGE, FOOTER};
use crate::drawings::Drawings;
use crate::ghost::{self, Ghost};
use crate::plug::{crosses, places};
use crate::ports::is_low;
use crate::strip;
use crate::theme::{Palette, RADIUS_TOUCH, SMALL, TEXT, regular, shadow, strong};
use crate::widgets::{
    Field, Glyph, HEIGHT, Keyed, MOST_SEARCHED, announce, bound, enter_field, panel_frame, written,
};
use eframe::egui::{
    self, Align, Align2, CornerRadius, Event, Id, Key, Modifiers, Pos2, Rect, RichText, Sense, Stroke,
    StrokeKind, Ui, Vec2, WidgetInfo, accesskit::Role, pos2, vec2,
};
use kyf_app::catalog::{self, DeviceKind};
use kyf_app::model::ObjectId;
use kyf_app::session::Session;
use kyf_app::tools::{Here, Offer, landing, offer};
use kyf_scene::Point;

/// Largeur de la ligne.
const WIDTH: f32 = 340.0;
/// Résultats, au plus.
const RESULTS: usize = 6;
/// Hauteur d'un résultat, et côté de son dessin.
const ROW: (f32, f32) = (34.0, 28.0);
/// Hauteur de l'aide.
const FOOT: f32 = 26.0;
/// Marge, puis écart avec le pointeur.
const PAD: f32 = 4.0;
const AWAY: egui::Vec2 = vec2(10.0, 22.0);
/// La ligne qui relie : sa hauteur, son écart avec les résultats, et du pointeur à la ligne ouverte à sa gauche.
const LINK: (f32, f32, f32) = (46.0, 4.0, 12.0);
/// Entre la ligne et ce qu'elle ne doit pas cacher.
const CLEAR: f32 = 8.0;
/// Résultats, au moins, quand elle prend toute la largeur d'une petite fenêtre.
const FEW: usize = 3;
/// Ce que le champ demande.
const NAME: &str = "Insérer un équipement";
const HINT: &str = "switch, pare-feu, serveur…";
const NOBODY: &str = "Aucun équipement ne correspond.";
/// La liste, pour un lecteur d'écran.
const FOUND: &str = "Équipements trouvés";

struct Open {
    here: Option<Here>,
    /// L'équipement à qui l'on propose de se relier.
    from: Option<ObjectId>,
    text: String,
    chosen: usize,
    is_new: bool,
}

/// Ce que l'on demande de poser.
pub struct Wanted {
    pub kind: &'static DeviceKind,
    /// Sa place. `None` : au milieu du plan.
    pub at: Option<Point>,
    /// L'équipement à qui le relier.
    pub from: Option<ObjectId>,
}

/// La ligne, ouverte ou non.
#[derive(Default)]
pub struct Insert {
    open: Option<Open>,
    ghost: Option<Ghost>,
    /// Vrai si elle vient de relier, et si rien d'autre n'a été pressé depuis.
    has_linked: bool,
}

/// Ce que rend le contenu de la ligne.
struct Content {
    /// Le type voulu, et s'il se relie.
    wanted: Option<(&'static DeviceKind, bool)>,
    /// Le type que Ctrl+Entrée relierait, et ses ports, tant que Ctrl est tenu ou que la souris est sur cette ligne.
    aimed: Option<(&'static DeviceKind, [String; 2])>,
    /// Vrai si le champ a le clavier, ou va l'avoir.
    has_keyboard: bool,
}

impl Insert {
    /// Vrai si elle est ouverte.
    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    /// L'aperçu à montrer sur le plan.
    pub fn ghost(&self) -> Option<&Ghost> {
        self.ghost.as_ref()
    }

    /// L'ouvre. `from` : l'équipement à qui l'on propose de se relier ; `text` : ce qui est déjà tapé.
    pub fn open(&mut self, here: Option<Here>, from: Option<ObjectId>, text: String) {
        self.ghost = None;
        self.has_linked = false;
        self.open = Some(Open {
            here,
            from,
            text,
            chosen: 0,
            is_new: true,
        });
    }

    /// La ferme. Faux si elle ne l'était pas.
    pub fn close(&mut self) -> bool {
        self.ghost = None;
        self.open.take().is_some()
    }

    /// Un second Ctrl+Entrée, juste après avoir relié, ne fait rien : il retirerait du choix l'équipement que l'on vient de poser.
    pub fn calm(&mut self, ctx: &egui::Context) {
        if !self.has_linked {
            return;
        }
        ctx.input_mut(|input| {
            input.events.retain(|event| {
                let is_echo = match event {
                    Event::Key {
                        key,
                        pressed: true,
                        modifiers,
                        ..
                    } => *key == Key::Enter && modifiers.command,
                    Event::PointerButton { pressed: true, .. } => false,
                    _ => return true,
                };
                self.has_linked &= is_echo;
                !self.has_linked
            });
        });
    }

    /// Pose la ligne. Rend ce que l'on demande de poser.
    pub fn show(
        &mut self,
        ui: &Ui,
        palette: &Palette,
        session: &Session,
        drawings: &mut Drawings,
    ) -> Option<Wanted> {
        self.ghost = None;
        let open = self.open.as_mut()?;
        let corner = ui.max_rect().min;
        // Entre l'en-tête et le pied.
        let mut screen = ui.max_rect().shrink(EDGE);
        screen.min.y += strip::HEIGHT;
        screen.max.y -= FOOTER;
        let start = open.from.as_ref().and_then(|id| session.sheet().device(id));
        // Où tomberait l'équipement. Sans départ, personne ne le montre.
        let fall = start.map(|start| landing(open.here.map(|here| here.plan), Some(&start.id), session));
        let around = fall.map(|fall| {
            let new = ghost::place(fall, session, corner);
            let own = open.from.as_ref().and_then(|id| places(session, id, corner));
            let own = own.map(|(icon, text)| {
                let path = ghost::route((ghost::framed(icon, palette), text), new);
                (text.map_or(icon, |text| icon.union(text)), path)
            });
            (own.unzip(), new)
        });
        let here = open.here.map(|here| {
            let at = vec2(here.screen.x as f32, here.screen.y as f32);
            corner + at
        });
        let spot = match around {
            None => Spot::plain(screen, here),
            Some(((own, _), new)) if is_low(ui.max_rect().width()) => Spot::across(screen, own, new),
            Some(((own, path), new)) => {
                let path = path.unwrap_or_default();
                Spot::beside(screen, here.unwrap_or(new.center()), own, (new, &path))
            }
        };
        let frame = panel_frame(palette)
            .stroke(Stroke::new(1.0, palette.border))
            .shadow(shadow(palette))
            .inner_margin(PAD);
        let area = egui::Area::new(Id::unique("Insérer"))
            .accessible_name("Insérer")
            .role(Role::Group)
            .order(egui::Order::Foreground)
            .fixed_pos(spot.at)
            .fade_in(false)
            .show(ui.ctx(), |ui| {
                let content = |ui: &mut Ui| {
                    ui.set_width(spot.width - 2.0 * PAD - 2.0);
                    ui.spacing_mut().item_spacing.y = 0.0;
                    let offer = |kind| start.map(|start| offer(kind, start, session));
                    open.content(ui, palette, drawings, (spot.results, &offer))
                };
                let inner = frame.show(ui, content).inner;
                bound(ui);
                inner
            });
        let Content {
            wanted,
            aimed,
            has_keyboard,
        } = area.inner;
        let pointed = open.here.map(|here| here.plan);
        if let (Some((kind, ports)), Some(fall), Some(start)) = (aimed, fall, start) {
            self.ghost = Some(Ghost {
                kind,
                at: fall,
                from: start.id.clone(),
                ports,
            });
        }
        let from = start.map(|start| start.id.clone());
        // Un clic ailleurs la ferme, une autre fenêtre aussi ; sur elle, il choisit, ou ne change rien.
        let is_over = area.response.contains_pointer();
        let is_left = !has_keyboard && !is_over;
        let is_behind = ui.input(|input| input.events.contains(&Event::WindowFocused(false)));
        if wanted.is_some() || is_left || is_behind {
            self.close();
        } else if !has_keyboard && ui.memory(|memory| memory.focused().is_none()) {
            ui.memory_mut(|memory| memory.request_focus(field()));
            ui.ctx().request_repaint();
        }
        let wanted = wanted.map(|(kind, is_linked)| Wanted {
            kind,
            // Relié, il tombe là où l'aperçu le montre.
            at: if is_linked { fall } else { pointed },
            from: from.filter(|_| is_linked),
        })?;
        self.has_linked = wanted.from.is_some();
        Some(wanted)
    }
}

/// Où se pose la ligne, sa largeur, et combien de résultats elle montre.
#[derive(Debug, PartialEq)]
struct Spot {
    at: Pos2,
    width: f32,
    results: usize,
}

impl Spot {
    /// La hauteur de la ligne avec tous ses résultats : elle ne bouge pas pendant que l'on tape.
    fn height(results: usize) -> f32 {
        HEIGHT + results as f32 * ROW.0 + FOOT + 4.0 * PAD
    }

    /// Près du pointeur, ou au milieu. Rien à ne pas cacher.
    fn plain(screen: Rect, here: Option<Pos2>) -> Self {
        let full = vec2(WIDTH, Self::height(RESULTS));
        let at = here.map_or(screen.center() - full / 2.0, |here| here + AWAY);
        Self::within(screen, at, full)
    }

    fn within(screen: Rect, at: Pos2, full: Vec2) -> Self {
        let at = pos2(
            at.x.min(screen.right() - full.x).max(screen.left()),
            at.y.min(screen.bottom() - full.y).max(screen.top()),
        );
        Self {
            at,
            width: full.x,
            results: RESULTS,
        }
    }

    /// Près de `here`, du côté opposé à l'équipement de départ (`own`), et sans cacher l'aperçu : l'équipement neuf et son câble. S'il
    /// n'y a pas la place, elle descend sous tout cela, ou passe à côté, et ne cache le câble, puis l'équipement neuf, qu'en dernier.
    fn beside(screen: Rect, here: Pos2, own: Option<Rect>, (new, path): (Rect, &[Pos2])) -> Self {
        let full = vec2(WIDTH, Self::height(RESULTS) + LINK.0 + LINK.1);
        let is_right = own.is_some_and(|own| own.center().x > here.x);
        let down = (here.y + AWAY.y).max(new.bottom() + PAD);
        let up = (here.y - AWAY.y).min(new.top() - PAD) - full.y;
        // Le câble arrive au milieu de l'équipement neuf : la ligne reste à côté de lui aussi.
        let middle = new.center().x;
        let both = own.map_or(new, |own| own.union(new));
        let left = (here.x.min(middle) - LINK.2 - full.x, both.left() - CLEAR - full.x);
        let right = (here.x.max(middle) + AWAY.x, both.right() + CLEAR);
        let sides = if is_right { [left, right] } else { [right, left] };
        let below = sides.map(|(near, _)| pos2(near, down));
        let level = sides.map(|(_, far)| pos2(far, here.y - full.y / 2.0));
        let above = sides.map(|(near, _)| pos2(near, up));
        let under = sides.map(|(near, _)| pos2(near, both.bottom() + CLEAR));
        let all = [below, under, level, above].into_iter().flatten();
        let all: Vec<Self> = all.map(|at| Self::within(screen, at, full)).collect();
        let hidden = |spot: &Self| {
            let height = Self::height(spot.results) + LINK.0 + LINK.1;
            let line = Rect::from_min_size(spot.at, vec2(WIDTH, height)).expand(1.0);
            let has_own = own.is_some_and(|own| line.intersects(own));
            let has_cable = path.windows(2).any(|ends| crosses([ends[0], ends[1]], line));
            (has_own, line.intersects(new), has_cable)
        };
        // À égalité, la première.
        let best = all.into_iter().min_by_key(&hidden);
        let best = best.unwrap_or_else(|| Self::plain(screen, Some(here)));
        // Une fenêtre trop basse : moins de résultats, comme dans une petite.
        let low = Self::across(screen, own, new);
        let low = Self {
            at: pos2(best.at.x, low.at.y),
            width: WIDTH,
            ..low
        };
        let is_better = hidden(&low) < hidden(&best);
        if is_better { low } else { best }
    }

    /// Sur toute la largeur d'une petite fenêtre, sous l'équipement de départ, ou au-dessus s'il est trop bas. Elle montre moins de
    /// résultats plutôt que de le cacher.
    fn across(screen: Rect, own: Option<Rect>, new: Rect) -> Self {
        let own = own.filter(|own| own.intersects(screen)).unwrap_or(new);
        let bare = Self::height(0) + LINK.0 + LINK.1;
        let rows = |room: f32| ((room - bare) / ROW.0).floor().clamp(0.0, RESULTS as f32) as usize;
        let below = |top: f32| {
            let results = rows(screen.bottom() - top);
            (top, results)
        };
        let above = |bottom: f32| {
            let results = rows(bottom - screen.top());
            (bottom - bare - results as f32 * ROW.0, results)
        };
        let both = own.union(new);
        // Dessous d'abord. Pour laisser voir l'aperçu, un résultat de moins suffit.
        let choices = [(both, FEW), (both, FEW - 1), (own, FEW)].into_iter();
        let mut fits = choices.filter_map(|(place, few)| {
            let sides = [below(place.bottom() + CLEAR), above(place.top() - CLEAR)];
            sides.into_iter().find(|(_, results)| *results >= few)
        });
        // Un équipement qui prend toute la hauteur : tant pis pour lui.
        let (top, results) = fits.next().unwrap_or_else(|| {
            let height = bare + FEW as f32 * ROW.0;
            ((screen.bottom() - height).max(screen.top()), FEW)
        });
        Self {
            at: pos2(screen.left(), top),
            width: screen.width(),
            results,
        }
    }
}

impl Open {
    /// `results` : combien en montrer ; `offer` : ce que ferait Ctrl+Entrée d'un type, si un équipement de départ est choisi.
    fn content(
        &mut self,
        ui: &mut Ui,
        palette: &Palette,
        drawings: &mut Drawings,
        (results, offer): (usize, &dyn Fn(&'static DeviceKind) -> Option<Offer>),
    ) -> Content {
        let id = field();
        let found = |text: &str| catalog::search(text).take(results).collect::<Vec<_>>();
        let (mut accepted, mut linked) = (false, false);
        let arrives = self.is_new && !ui.is_sizing_pass();
        if arrives {
            // Avant le champ : une lettre tapée à cette image est déjà pour lui.
            self.is_new = false;
            enter_field(ui, id, &self.text, false);
        }
        if ui.memory(|memory| memory.has_focus(id)) {
            // Prises avant le champ, qui s'en servirait pour bouger le curseur.
            let (down, up, both, enter) = ui.input_mut(|input| {
                (
                    input.consume_key(Modifiers::NONE, Key::ArrowDown),
                    input.consume_key(Modifiers::NONE, Key::ArrowUp),
                    input.consume_key(Modifiers::COMMAND, Key::Enter),
                    input.consume_key(Modifiers::NONE, Key::Enter),
                )
            });
            let count = found(&self.text).len().max(1);
            if down {
                self.chosen = (self.chosen + 1) % count;
            }
            if up {
                self.chosen = (self.chosen + count - 1) % count;
            }
            (accepted, linked) = (enter, both);
        }
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), HEIGHT), Sense::hover());
        let field = Field::new(id, NAME)
            .hint(HINT)
            .most(MOST_SEARCHED)
            .room(24.0, 58.0)
            .keeps_tab();
        let response = field
            .arrives(arrives)
            .show(ui, palette, rect.shrink(2.0), &mut self.text);
        let slash = pos2(rect.left() + 12.0, rect.center().y);
        let painter = ui.painter();
        painter.text(slash, Align2::LEFT_CENTER, "/", strong(TEXT), palette.ink);
        let escape = Keyed::new(painter, " `Échap`", 12.0, f32::INFINITY, Align::Min);
        let place = pos2(
            rect.right() - 12.0 - escape.size().x,
            rect.center().y - escape.size().y / 2.0,
        );
        escape.paint(painter, palette, place, palette.second);
        if response.changed() {
            self.chosen = 0;
        }
        let found = found(&self.text);
        self.chosen = self.chosen.min(found.len().saturating_sub(1));
        let offer = found.get(self.chosen).and_then(|kind| offer(kind));
        let said = match (found.get(self.chosen), found.len()) {
            (None, _) => NOBODY.to_owned(),
            (Some(kind), 1) => format!("1 équipement, {}", kind.name),
            (Some(kind), count) => format!("{count} équipements, {}", kind.name),
        };
        // Les ports changent avec le type : ils se disent avec lui.
        let said = match &offer {
            Some(offer) => format!("{said}. {}", offer.detail),
            None => said,
        };
        announce(ui, "found", rect.min, &said);
        ui.add_space(PAD);

        let mut wanted = found.get(self.chosen).copied().filter(|_| accepted);
        let list = ui.scope(|ui| {
            for (rank, kind) in found.iter().enumerate() {
                let is_on = rank == self.chosen;
                let row = row(ui, palette, kind, is_on, drawings);
                if is_on {
                    // Le clavier reste dans le champ : c'est lui qui désigne la ligne retenue.
                    ui.ctx().accesskit_node_builder(id, |node| {
                        node.set_active_descendant(row.id.accesskit_id());
                    });
                }
                if row.clicked() {
                    wanted = Some(*kind);
                }
            }
        });
        ui.ctx().accesskit_node_builder(list.response.id, |node| {
            node.set_role(Role::ListBox);
            node.set_label(FOUND);
        });
        if found.is_empty() {
            let text = RichText::new(NOBODY).color(palette.second);
            ui.add_sized(vec2(ui.available_width(), ROW.0), egui::Label::new(text));
        }
        let mut aimed = None;
        let mut links = false;
        if let (Some(offer), Some(kind)) = (&offer, found.get(self.chosen)) {
            let is_held = ui.input(|input| input.modifiers.command && !input.modifiers.alt);
            let row = link(ui, palette, offer, is_held);
            links = offer.ports.is_some() && (linked || row.clicked());
            let is_aimed = is_held || row.hovered();
            aimed = offer
                .ports
                .clone()
                .filter(|_| is_aimed)
                .map(|ports| (*kind, ports));
        }
        let (foot, _) = ui.allocate_exact_size(vec2(ui.available_width(), FOOT), Sense::hover());
        let place = pos2(foot.left() + 10.0, foot.center().y);
        let pose = match (&offer, self.here) {
            (_, None) => "Entrée : poser sur le plan",
            (Some(_), _) => "Entrée : poser seul",
            (None, Some(_)) => "Entrée : poser sous le pointeur",
        };
        let painter = ui.painter();
        for (glyph, x) in [(Glyph::Up, 6.0), (Glyph::ArrowDown, 18.0)] {
            glyph.paint_in(painter, place + vec2(x, 0.0), 13.0, palette.second);
        }
        let write = |x: f32, text: &str| {
            let at = place + vec2(x, 0.0);
            painter.text(at, Align2::LEFT_CENTER, text, regular(12.0), palette.second)
        };
        let end = write(28.0, "choisir").right() - place.x;
        write(end + 16.0, pose);
        ui.ctx().accesskit_node_builder(id, |node| {
            let also = match &offer {
                Some(Offer {
                    title,
                    detail,
                    ports: Some(_),
                }) => format!(". Ctrl+Entrée : {}. {detail}", title.replacen('P', "p", 1)),
                Some(Offer { title, detail, .. }) => format!(". {title}. {detail}"),
                None => String::new(),
            };
            node.set_description(format!("Flèches haut et bas : choisir. {pose}{also}"));
        });
        if self.is_new {
            ui.ctx().request_repaint();
        }
        let kind = found.get(self.chosen).copied();
        Content {
            wanted: match kind.filter(|_| links) {
                Some(kind) => Some((kind, true)),
                None => wanted.map(|kind| (kind, false)),
            },
            aimed,
            has_keyboard: self.is_new || ui.memory(|memory| memory.has_focus(id)),
        }
    }
}

/// La dernière ligne : ce que ferait Ctrl+Entrée. Grisée, elle dit pourquoi le type ne se relie pas.
fn link(ui: &mut Ui, palette: &Palette, offer: &Offer, is_held: bool) -> egui::Response {
    let is_open = offer.ports.is_some();
    ui.add_space(LINK.1);
    let sense = if is_open { Sense::CLICK } else { Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), LINK.0), sense);
    let name = format!("{}. {}", offer.title, offer.detail);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, is_open, &name));
    let painter = ui.painter();
    let line = Stroke::new(1.0, palette.rule);
    painter.hline(rect.x_range(), rect.top() + 0.5, line);
    if is_open && (is_held || response.hovered()) {
        let lit = rect.with_min_y(rect.top() + 1.0);
        painter.rect(
            lit,
            0,
            palette.soft,
            Stroke::new(1.0, palette.border),
            StrokeKind::Inside,
        );
    }
    let ink = if is_open { palette.ink } else { palette.second };
    let middle = rect.center().y;
    Glyph::Cable.paint_in(painter, pos2(rect.left() + 23.0, middle), 18.0, ink);
    let mut right = rect.right() - 8.0;
    if is_open {
        let key = Keyed::new(painter, " `Ctrl+Entrée`", 12.0, f32::INFINITY, Align::Min);
        let place = pos2(right - 4.0 - key.size().x, middle - key.size().y / 2.0);
        right = place.x - 4.0;
        key.paint(painter, palette, place, palette.second);
    }
    let left = rect.left() + 42.0;
    let room = vec2(right - left, 17.0);
    written(
        ui,
        &offer.title,
        strong(TEXT),
        ink,
        pos2(left, middle - 17.0),
        room,
    );
    written(
        ui,
        &offer.detail,
        regular(SMALL),
        palette.second,
        pos2(left, middle),
        room,
    );
    response
}

/// Le nom du champ pour egui.
fn field() -> Id {
    Id::unique("Insérer").with("champ")
}

/// Un résultat : son dessin et son nom entier.
fn row(
    ui: &mut Ui,
    palette: &Palette,
    kind: &DeviceKind,
    is_on: bool,
    drawings: &mut Drawings,
) -> egui::Response {
    let (height, side) = ROW;
    let size = vec2(ui.available_width(), height);
    let (rect, response) = ui.allocate_exact_size(size, Sense::CLICK);
    response.widget_info(|| WidgetInfo::labeled(Role::ListBoxOption, true, kind.name));
    ui.ctx()
        .accesskit_node_builder(response.id, |node| node.set_selected(is_on));
    let is_lit = is_on || response.hovered();
    let painter = ui.painter();
    if is_lit {
        painter.rect_filled(rect, CornerRadius::same(RADIUS_TOUCH), palette.active);
    }
    let ink = if is_lit { palette.on_active } else { palette.ink };
    drawings.paint(painter, kind.key, pos2(rect.left() + 28.0, rect.center().y), side);
    let font = if is_on { strong(TEXT) } else { regular(TEXT) };
    let place = pos2(rect.left() + 52.0, rect.center().y);
    painter.text(place, Align2::LEFT_CENTER, kind.name, font, ink);
    if is_on {
        let place = pos2(rect.right() - 8.0, rect.center().y);
        painter.text(place, Align2::RIGHT_CENTER, "Entrée", regular(SMALL), ink);
    }
    response
}
