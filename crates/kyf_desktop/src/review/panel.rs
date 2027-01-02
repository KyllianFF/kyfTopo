//! Ce que l'écran « Revue » dessine : l'en-tête, la liste ou un point à la fois, puis le pied.
//!
//! Une liste peut avoir des milliers de points, de hauteurs différentes. Chaque hauteur se mesure une fois par résultat et par largeur,
//! un peu à chaque image ; seules les rangées qui se voient se dessinent et vont au lecteur d'écran.

use super::{Ask, Review, marks};
use crate::theme::{Palette, RADIUS_PANEL, SMALL, TEXT, regular, strong};
use crate::widgets::{Button, GAP, Glyph, announce, bound, bound_to, clip_node, scroll_edge, scroll_style};
use eframe::egui::{
    self, Color32, EventFilter, FontId, Galley, Id, Order, Rect, ScrollArea, Sense, Stroke, StrokeKind,
    TextFormat, Ui, UiBuilder, Vec2, WidgetInfo,
    accesskit::{self, Role},
    pos2,
    text::LayoutJob,
    vec2,
};
use kyf_app::review::{self as engine, Finding, ignored, texts};
use kyf_app::session::Session;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Hauteur de l'en-tête, filet compris, et côté de ses boutons.
const HEAD: f32 = 45.0;
const SQUARE: f32 = 30.0;
/// Marges de l'en-tête : à gauche, à droite.
const HEAD_PAD: (f32, f32) = (12.0, 8.0);
/// Un point : ses marges à gauche, en haut et en bas, puis ce qu'il laisse à droite, barre de défilement comprise.
const PAD: (f32, f32, f32) = (12.0, 8.0, 10.0);
const ASIDE: f32 = 20.0;
/// Au-dessus et au-dessous du titre d'un groupe.
const GROUP: (f32, f32) = (9.0, 3.0);
/// Taille de la raison, puis entre deux paragraphes d'un point.
pub(super) const REASON: f32 = 13.0;
const UNDER: f32 = 2.0;
/// Hauteurs de ligne : un titre, une raison, et le pied.
const LINES: (f32, f32, f32) = (18.0, 18.0, 17.0);
/// Entre son numéro et ses textes.
const BESIDE_NUMBER: f32 = 10.0;
/// Le trait du point choisi.
const MARK: f32 = 3.0;
/// Marges du pied, et entre ses deux paragraphes ; puis celles d'une page sans point, et entre ses paragraphes.
const FOOT: Vec2 = vec2(12.0, 10.0);
const BESIDE: f32 = 6.0;
const PAGE: f32 = 12.0;
const APART: f32 = 9.0;
/// Le retrait d'une ligne à puce.
const BULLET: f32 = 18.0;
/// Les espaces où une ligne ne se coupe pas.
const TIED: [(&str, &str); 4] = [
    ("« ", "«\u{a0}"),
    (" »", "\u{a0}»"),
    (" :", "\u{a0}:"),
    (" ;", "\u{a0};"),
];
/// La hauteur supposée d'un point pas encore mesuré.
const GUESS: f32 = 90.0;
/// Ce qu'une image peut passer à mesurer.
const BUDGET: Duration = Duration::from_millis(3);

/// Le nom de la liste pour egui.
pub fn list_id() -> Id {
    Id::unique("Points de la revue")
}

/// Les hauteurs des points, et où en est la liste.
#[derive(Default)]
pub struct List {
    /// Le résultat et la largeur pour lesquels elles valent.
    of: Option<(Arc<engine::Review>, f32, f32)>,
    heights: Vec<f32>,
    /// Combien sont mesurées, depuis le début. Plus loin, seules celles qui se sont vues le sont.
    known: usize,
    offset: f32,
    /// Le point qui montre ses boutons, et ce qu'ils ajoutent à sa hauteur.
    opened: Option<(usize, f32)>,
}

impl List {
    /// Repart de zéro pour un autre résultat ou une autre largeur.
    fn suit(&mut self, ui: &Ui, review: &Arc<engine::Review>, width: f32) {
        let density = ui.ctx().pixels_per_point();
        let is_same = self
            .of
            .as_ref()
            .is_some_and(|(own, was, scale)| Arc::ptr_eq(own, review) && (*was, *scale) == (width, density));
        if !is_same {
            self.of = Some((Arc::clone(review), width, density));
            self.heights = vec![GUESS; review.findings.len()];
            self.known = 0;
            self.opened = None;
        }
    }

    /// Le point choisi montre ses boutons : sa hauteur et celle du précédent changent. `more` : ce que les siens y ajoutent.
    fn opens(&mut self, chosen: Option<(usize, f32)>) {
        if self.opened == chosen {
            return;
        }
        for (own, sign) in [(self.opened, -1.0), (chosen, 1.0)] {
            if let Some((rank, more)) = own
                && let Some(height) = self.heights.get_mut(rank)
            {
                *height += sign * more;
            }
        }
        self.opened = chosen;
    }

    /// Où commence le point de ce rang.
    fn top(&self, rank: usize) -> f32 {
        self.heights[..rank].iter().sum()
    }

    fn measure(&mut self, ui: &Ui, all: &[Finding], rank: usize, width: f32) {
        self.heights[rank] = Laid::new(ui, (all, rank), all.len(), width, Color32::PLACEHOLDER).height();
        if let Some((_, more)) = self.opened.filter(|(own, _)| *own == rank) {
            self.heights[rank] += more;
        }
    }

    /// Mesure la suite, sans dépasser le temps d'une image. Ce qui se voit ne bouge pas : rend le défilement qui l'y garde.
    fn go_on(&mut self, ui: &Ui, all: &[Finding], width: f32) -> Option<f32> {
        if self.known == all.len() {
            return None;
        }
        let (mut first, mut top) = (0, 0.0);
        while first + 1 < all.len() && top + self.heights[first] <= self.offset {
            top += self.heights[first];
            first += 1;
        }
        let start = Instant::now();
        while self.known < all.len() && start.elapsed() < BUDGET {
            self.measure(ui, all, self.known, width);
            self.known += 1;
        }
        ui.ctx().request_repaint();
        let moved = self.top(first) - top;
        (moved != 0.0).then_some(self.offset + moved)
    }

    /// Le défilement qui montre ce point en entier, avec le titre de son groupe.
    fn reveal(&mut self, ui: &Ui, all: &[Finding], rank: usize, room: Vec2) -> Option<f32> {
        // Ses voisins aussi : ils se verront avec lui.
        let mut near = 0.0;
        for own in rank..all.len() {
            self.measure(ui, all, own, room.x);
            near += self.heights[own];
            if near > room.y {
                break;
            }
        }
        let (top, height) = (self.top(rank), self.heights[rank]);
        let offset = self.offset.max(top + height - room.y).min(top);
        (offset != self.offset).then_some(offset)
    }
}

/// Où commencent les textes des points, quand il y en a tant.
fn indent(count: usize) -> f32 {
    marks::width(&count.to_string()) + BESIDE_NUMBER
}

/// Un point mis en page.
struct Laid {
    /// Le titre du groupe, devant le premier.
    group: Option<Arc<Galley>>,
    /// Ce que son numéro prend à gauche des textes.
    indent: f32,
    title: Arc<Galley>,
    /// « Entre … », puis la raison.
    rest: Vec<Arc<Galley>>,
}

impl Laid {
    /// `count` : combien de points a la liste entière. Les textes de tous commencent au même endroit.
    fn new(ui: &Ui, (all, rank): (&[Finding], usize), count: usize, width: f32, ink: Color32) -> Self {
        let indent = indent(count);
        let finding = &all[rank];
        let topic = finding.rule.topic();
        let opens = rank == 0 || all[rank - 1].rule.topic() != topic;
        let room = width - PAD.0 - ASIDE;
        let lay = |text: &str, font, line| wrapped(ui, &[(text, font, ink)], line, room - indent);
        let rest = [&finding.between, &finding.reason];
        let rest = rest.into_iter().filter(|text| !text.is_empty());
        Self {
            indent,
            group: opens.then(|| lay(topic.name(), strong(SMALL), LINES.2)),
            title: lay(&finding.title, strong(TEXT), LINES.0),
            rest: rest.map(|text| lay(text, regular(REASON), LINES.1)).collect(),
        }
    }

    fn group_height(&self) -> f32 {
        let group = self.group.as_ref();
        group.map_or(0.0, |group| GROUP.0 + group.size().y + GROUP.1)
    }

    /// Filet compris.
    fn height(&self) -> f32 {
        let rest: f32 = self.rest.iter().map(|text| UNDER + text.size().y).sum();
        (self.group_height() + PAD.1 + self.title.size().y + rest + PAD.2 + 1.0).round()
    }
}

/// Un texte qui passe à la ligne, avec ses morceaux en gras.
pub(crate) fn wrapped(ui: &Ui, parts: &[(&str, FontId, Color32)], line: f32, width: f32) -> Arc<Galley> {
    let mut job = LayoutJob::default();
    job.wrap.max_width = width;
    for (text, font, color) in parts {
        let format = TextFormat {
            line_height: Some(line),
            ..TextFormat::simple(font.clone(), *color)
        };
        // Un guillemet ou deux-points ne reste pas seul au bout d'une ligne.
        let mut text = (*text).to_owned();
        for (loose, bound) in TIED {
            text = text.replace(loose, bound);
        }
        job.append(&text, 0.0, format);
    }
    ui.painter().layout_job(job)
}

/// Un paragraphe, et son nœud pour le lecteur d'écran. `indent` : une ligne à puce.
fn paragraph(ui: &mut Ui, parts: &[(&str, FontId, Color32)], line: f32, indent: f32) {
    let width = ui.available_width();
    let galley = wrapped(ui, parts, line, width - indent);
    let (rect, response) = ui.allocate_exact_size(vec2(width, galley.size().y), Sense::hover());
    let text: String = parts.iter().map(|(text, ..)| *text).collect();
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, &text));
    clip_node(ui, &response);
    let ink = parts.first().map_or(Color32::PLACEHOLDER, |(.., ink)| *ink);
    if indent > 0.0 {
        let center = rect.min + vec2(indent / 2.0, line / 2.0);
        ui.painter().circle_filled(center, 2.0, ink);
    }
    ui.painter().galley(rect.min + vec2(indent, 0.0), galley, ink);
}

/// « Pannes : pas vérifiées. », puis pourquoi. Rien si elles le sont.
fn outages(
    review: &engine::Review,
    size: f32,
    color: Color32,
) -> Option<[(&'static str, FontId, Color32); 3]> {
    texts::outages(review).map(|why| {
        let plain = |text| (text, regular(size), color);
        [(texts::OUTAGES, strong(size), color), plain(" "), plain(why)]
    })
}

impl Review {
    /// Le pose s'il se voit. `rises` : de combien il est encore sous sa place. Rend ce qu'il demande.
    pub fn show(&mut self, ui: &Ui, palette: &Palette, rises: f32, session: &Session) -> Option<Ask> {
        let (is_empty, now) = (session.document().devices().is_empty(), session.version());
        let is_stale = self.checker.is_stale(now);
        if is_stale {
            // « Rien trouvé » ne se lit plus : ce n'est peut-être plus vrai.
            self.said.clear();
        }
        announce(ui, "revue", ui.max_rect().min, &self.said);
        let room = self.room?;
        let found = self.checker.found().filter(|_| !is_empty);
        let rect = room.rect.translate(vec2(0.0, rises));
        let mut ask = None;
        self.own.clear();
        self.arrows.clear();
        egui::Area::new(Id::unique("Revue"))
            .accessible_name("Revue du schéma")
            .role(Role::Group)
            .order(Order::Middle)
            .fixed_pos(rect.min)
            .constrain(false)
            .fade_in(false)
            .show(ui.ctx(), |ui| {
                let (rect, _) = ui.allocate_exact_size(rect.size(), Sense::CLICK);
                let radius = if room.is_below { 0 } else { RADIUS_PANEL };
                ui.painter().rect_filled(rect, radius, palette.surface);
                let listed = found.as_ref().filter(|review| !review.findings.is_empty());
                let head = rect.with_max_y(rect.top() + HEAD);
                let count = listed.map_or(0, |review| review.findings.len());
                ask = self.head(ui, palette, head, (count, room.is_below));
                let body = rect.with_min_y(head.bottom());
                let unsaid = found.as_ref().map_or(0, |review| {
                    // Un mot que cette version ne connaît pas est bien une négociation.
                    let all = review.unsaid.iter();
                    all.filter(|own| !session.has_newer_negotiation(own)).count()
                });
                let unsaid = texts::unsaid(unsaid);
                let (body, resumed) = match &found {
                    Some(review) => {
                        // Dans une fenêtre étroite, il suit le point : la place est à lui et à ses boutons.
                        let foot = match listed.filter(|_| !room.is_below) {
                            Some(review) => {
                                let told = (&**review, unsaid.as_deref(), is_stale);
                                let top = body.bottom() - foot_height(ui, palette, body.width(), told);
                                foot(ui, palette, body.with_min_y(top.round()), told)
                            }
                            None => body.bottom(),
                        };
                        let body = body.with_max_y(foot);
                        let (top, ask) =
                            self.group(ui, palette, body, review, (session.changes(), room.is_below));
                        (body.with_max_y(top), ask)
                    }
                    None => (body, None),
                };
                ask = ask.or(resumed);
                match listed {
                    Some(_) if body.height() < 1.0 => {}
                    Some(review) => {
                        let chosen = if room.is_below {
                            self.single(
                                ui,
                                palette,
                                body,
                                (review, session),
                                (unsaid.as_deref(), is_stale),
                            )
                        } else {
                            self.list(ui, palette, body, (review, session))
                        };
                        ask = ask.or(chosen);
                    }
                    None => {
                        self.page(
                            ui,
                            palette,
                            body,
                            (found.as_deref(), unsaid.as_deref(), is_empty, is_stale),
                        );
                        let has_come = found.is_some() || is_empty || self.checker.has_failed();
                        if self.enters && has_come && !egui::Popup::is_any_open(ui.ctx()) {
                            // Pas de liste où aller : la croix est le seul arrêt.
                            self.enters = false;
                            let is_free = !ui.ctx().text_edit_focused();
                            let has_group = found.as_ref().is_some_and(|review| !review.ignored.is_empty());
                            let home = if has_group {
                                Some(super::acts::group_id())
                            } else {
                                self.cross
                            };
                            if let Some(home) = home.filter(|_| is_free) {
                                ui.memory_mut(|memory| memory.request_focus(home));
                            }
                        }
                    }
                }
                if room.is_below {
                    let line = Stroke::new(1.0, palette.border);
                    ui.painter().hline(rect.x_range(), rect.top() + 0.5, line);
                } else {
                    let line = Stroke::new(1.0, palette.outline);
                    ui.painter().rect_stroke(rect, radius, line, StrokeKind::Inside);
                }
                bound(ui);
                let is_closing = matches!(ask, Some(Ask::Close { .. }));
                self.keep_keyboard(ui, rect, listed.is_some(), is_closing);
            });
        ask
    }

    /// Un clic sur lui, même à côté d'un point, lui garde le clavier. Sans cela il irait au plan, où Suppr efface ce qu'un point vient de
    /// choisir.
    fn keep_keyboard(&mut self, ui: &Ui, rect: Rect, has_list: bool, is_closing: bool) {
        let (is_down, is_up, at) = ui.input(|input| {
            let pointer = &input.pointer;
            (
                pointer.any_pressed(),
                pointer.any_released(),
                pointer.latest_pos(),
            )
        });
        if is_down {
            let is_here = |at| rect.contains(at) && ui.ctx().layer_id_at(at) == Some(ui.layer_id());
            self.is_pressed = at.is_some_and(is_here);
        }
        // Un numéro du plan aussi. Seulement ici : plus tôt, le clic le retirerait encore à la liste.
        let returns = std::mem::take(&mut self.returns);
        let takes = (self.is_pressed && (is_down || is_up) || returns) && !is_closing;
        let focused = ui.memory(|memory| memory.focused());
        if !takes || focused.is_some_and(|id| self.holds(id)) {
            return;
        }
        let home = if has_list { Some(list_id()) } else { self.cross };
        if let Some(home) = home {
            ui.memory_mut(|memory| memory.request_focus(home));
        }
    }

    /// Le titre et le compte, les flèches d'une fenêtre étroite, et la croix.
    fn head(
        &mut self,
        ui: &mut Ui,
        palette: &Palette,
        rect: Rect,
        (count, is_below): (usize, bool),
    ) -> Option<Ask> {
        let says = match count {
            0 => String::new(),
            _ if is_below => texts::place(self.spot.rank, count),
            _ => texts::counted(count),
        };
        let lay = |text: &str, font, color| ui.painter().layout_no_wrap(text.to_owned(), font, color);
        let name = lay(texts::NAME, strong(16.0), palette.ink);
        let says_it = lay(&says, regular(TEXT), palette.second);
        let middle = rect.center().y - 0.5;
        let left = rect.left() + HEAD_PAD.0;
        let at = pos2(left, middle - name.size().y / 2.0);
        // Les deux textes ont la même ligne de base.
        let base = |galley: &Galley| {
            let row = galley.rows.first();
            let glyph = row.and_then(|row| Some(row.pos.y + row.glyphs.first()?.pos.y));
            glyph.unwrap_or(0.0)
        };
        let beside = pos2(left + name.size().x + 6.0, at.y + base(&name) - base(&says_it));
        let whole = Rect::from_min_max(at, pos2(beside.x + says_it.size().x, at.y + name.size().y));
        ui.painter().galley(at, name, palette.ink);
        ui.painter().galley(beside, says_it, palette.second);
        let node = ui.interact(whole, ui.scope_id().with("titre"), Sense::hover());
        let spoken = if says.is_empty() {
            texts::NAME.to_owned()
        } else {
            format!("{}, {says}", texts::NAME)
        };
        node.widget_info(|| WidgetInfo::labeled(Role::Heading, true, &spoken));
        let line = Stroke::new(1.0, palette.outline);
        ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, line);

        let mut ask = None;
        let by_key = !ui.input(|input| input.pointer.any_released());
        let mut square = |own: &mut Self, place: f32, button: Button<'_>| {
            let right = rect.right() - HEAD_PAD.1 - place * (SQUARE + GAP);
            let center = pos2(right - SQUARE / 2.0, middle);
            let place = Rect::from_center_size(center, Vec2::splat(SQUARE));
            let mut child = ui.new_child(UiBuilder::new().max_rect(place));
            let button = button.height(SQUARE).width(SQUARE).show(&mut child, palette);
            own.own.push(button.id);
            button
        };
        if is_below && count > 0 {
            let rank = self.spot.rank;
            let arrows = [
                (2.0, texts::BEFORE, Glyph::Back, rank.checked_sub(1)),
                (1.0, texts::AFTER, Glyph::Next, Some(rank + 1)),
            ];
            for (place, name, glyph, to) in arrows {
                let to = to.filter(|to| *to < count);
                let button = Button::glyph(name, glyph).enabled(to.is_some());
                let button = square(self, place, button);
                self.arrows.push(button.id);
                let filter = EventFilter {
                    horizontal_arrows: true,
                    ..EventFilter::default()
                };
                button
                    .ctx
                    .memory_mut(|memory| memory.set_focus_lock_filter(button.id, filter));
                if button.clicked() {
                    ask = to.map(Ask::Choose);
                }
            }
        }
        let close = Button::glyph(texts::CLOSE, Glyph::Close).tip("Fermer (Échap)");
        let close = square(self, 0.0, close);
        self.cross = Some(close.id);
        if close.clicked() {
            ask = Some(Ask::Close { by_key });
        }
        ask
    }

    /// La liste, pour un lecteur d'écran et pour Tab : un seul arrêt. Rend le contenu, et vrai si elle a le clavier.
    fn list_ui(&mut self, ui: &mut Ui, rect: Rect, count: usize) -> (Ui, bool) {
        let builder = UiBuilder::new()
            .max_rect(rect)
            .scope_id(list_id())
            .sense(Sense::focusable_noninteractive())
            .accessibility_role(Role::ListBox)
            .accessibility_label(format!("{}, {}", texts::NAME, texts::counted(count)));
        let child = ui.new_child(builder);
        bound_to(&child, rect);
        ui.ctx().accesskit_node_builder(list_id(), |node| {
            node.add_action(accesskit::Action::Focus);
        });
        // Un champ ouvert entre-temps garde le clavier. Un menu aussi, jusqu'à ce qu'il se ferme.
        let waits = egui::Popup::is_any_open(ui.ctx());
        if !waits && std::mem::take(&mut self.enters) && !ui.ctx().text_edit_focused() {
            ui.memory_mut(|memory| memory.request_focus(list_id()));
        }
        let has_keyboard = ui.memory(|memory| memory.has_focus(list_id()));
        if has_keyboard {
            let filter = EventFilter {
                vertical_arrows: true,
                horizontal_arrows: true,
                escape: true,
                ..EventFilter::default()
            };
            ui.memory_mut(|memory| memory.set_focus_lock_filter(list_id(), filter));
            // Tab y mène : le cadre se montre.
            self.rings |= ui.input(|input| input.key_pressed(egui::Key::Tab));
        }
        (child, has_keyboard)
    }

    fn list(
        &mut self,
        ui: &mut Ui,
        palette: &Palette,
        rect: Rect,
        (review, session): (&Arc<engine::Review>, &Session),
    ) -> Option<Ask> {
        let (all, count) = (&review.findings, review.findings.len());
        let (mut child, has_keyboard) = self.list_ui(ui, rect, count);
        let inner = rect.shrink2(vec2(1.0, 0.0));
        child.set_clip_rect(inner.intersect(ui.clip_rect()));
        let width = inner.width();
        self.list.suit(&child, review, width);
        let opened = self.chosen().and_then(|rank| Some((rank, all.get(rank)?)));
        let opened = opened.map(|own| {
            let room = width - PAD.0 - ASIDE - indent(count);
            (own.0, super::acts::height(&child, session.document(), own, room))
        });
        self.list.opens(opened);
        let moved = self.list.go_on(&child, all, width);
        if let Some(offset) = moved {
            self.list.offset = offset;
        }
        let shown = std::mem::take(&mut self.reveals);
        let shown = shown.then(|| {
            let room = vec2(width, rect.height());
            self.list.reveal(&child, all, self.spot.rank, room)
        });
        let wanted = shown.flatten().or(moved);
        scroll_style(&mut child, palette, 6.0);
        child.spacing_mut().item_spacing = Vec2::ZERO;
        let builder = UiBuilder::new().max_rect(inner);
        let mut child = child.new_child(builder);
        let mut scroll = ScrollArea::vertical().auto_shrink([false, false]);
        if let Some(offset) = wanted {
            // Les boutons du point choisi viennent d'allonger la liste, et egui la borne encore à sa hauteur d'avant : il la croirait tirée
            // trop loin, et la ferait rebondir pendant plus de cent images. Le doigt garde ce rebond.
            child.spacing_mut().scroll.kinetic.rubber_band = false;
            scroll = scroll.vertical_scroll_offset(offset);
        }
        let mut asked = None;
        let out = scroll.show_viewport(&mut child, |ui, seen| {
            let origin = ui.max_rect().min;
            let (mut rank, mut top) = (0, 0.0);
            while rank < count && top + self.list.heights[rank] <= seen.top() {
                top += self.list.heights[rank];
                rank += 1;
            }
            while rank < count && top < seen.bottom() {
                let place = pos2(origin.x, origin.y + top);
                let room = (place, ui.max_rect().width(), width);
                let (height, own) = self.point(ui, palette, room, (all, rank, session), has_keyboard);
                asked = asked.or(own);
                self.list.heights[rank] = height;
                top += height;
                rank += 1;
            }
            ui.allocate_rect(
                Rect::from_min_size(origin, vec2(1.0, self.list.top(count))),
                Sense::hover(),
            );
        });
        scroll_edge(&child, palette, &out);
        self.list.offset = out.state.clamped_offset().y;
        asked
    }

    /// Fenêtre étroite : un point à la fois.
    fn single(
        &mut self,
        ui: &mut Ui,
        palette: &Palette,
        rect: Rect,
        (review, session): (&Arc<engine::Review>, &Session),
        (unsaid, is_stale): (Option<&str>, bool),
    ) -> Option<Ask> {
        let all = &review.findings;
        let (mut child, has_keyboard) = self.list_ui(ui, rect, all.len());
        scroll_style(&mut child, palette, 6.0);
        child.spacing_mut().item_spacing = Vec2::ZERO;
        let mut scroll = ScrollArea::vertical().auto_shrink([false, false]);
        if std::mem::take(&mut self.reveals) {
            scroll = scroll.vertical_scroll_offset(0.0);
        }
        let rank = self.spot.rank;
        let mut asked = None;
        let out = scroll.show(&mut child, |ui| {
            let (place, width) = (ui.max_rect().min, ui.max_rect().width());
            let height;
            (height, asked) = self.point(
                ui,
                palette,
                (place, width, rect.width()),
                (all, rank, session),
                has_keyboard,
            );
            let told = (&**review, unsaid, is_stale);
            let foot_height = foot_height(ui, palette, rect.width(), told);
            // Au bas de la place s'il y tient, sinon sous le point.
            let top = (place.y + height)
                .max(place.y + rect.height() - foot_height)
                .round();
            let under = Rect::from_min_size(pos2(place.x, top), vec2(rect.width(), foot_height));
            foot(ui, palette, under, told);
            let whole = top + foot_height - place.y;
            ui.allocate_rect(Rect::from_min_size(place, vec2(1.0, whole)), Sense::hover());
        });
        scroll_edge(&child, palette, &out);
        asked
    }

    /// Un point, et le titre de son groupe s'il l'ouvre. `width` : sa largeur, puis celle où ses textes se mettent en page. Rend sa
    /// hauteur, et ce que l'on y demande : le choisir, ou l'un de ses boutons. Ils se voient quand il est choisi, et toujours dans une
    /// fenêtre étroite, où il est seul.
    fn point(
        &mut self,
        ui: &mut Ui,
        palette: &Palette,
        (at, wide, width): (egui::Pos2, f32, f32),
        (all, rank, session): (&[Finding], usize, &Session),
        has_keyboard: bool,
    ) -> (f32, Option<Ask>) {
        let finding = &all[rank];
        // Dans une fenêtre étroite, le titre de son groupe se montre toujours.
        let alone = self.room.is_some_and(|room| room.is_below);
        let laid = if alone {
            Laid::new(
                ui,
                (std::slice::from_ref(finding), 0),
                all.len(),
                width,
                Color32::PLACEHOLDER,
            )
        } else {
            Laid::new(ui, (all, rank), all.len(), width, Color32::PLACEHOLDER)
        };
        let is_current = rank == self.spot.rank;
        let is_chosen = is_current && self.spot.is_chosen;
        let acts = (is_chosen || alone).then(|| {
            let room = width - PAD.0 - ASIDE - laid.indent;
            (
                super::acts::height(ui, session.document(), (rank, finding), room),
                room,
            )
        });
        let more = acts.map_or(0.0, |(more, _)| more);
        let (height, start) = (laid.height() + more, laid.group_height());
        if let Some(group) = &laid.group {
            let at = at + vec2(PAD.0, GROUP.0);
            ui.painter().galley(at, Arc::clone(group), palette.second);
        }
        let place = Rect::from_min_max(at + vec2(0.0, start), at + vec2(wide, height));
        let id = list_id().with(&finding.id);
        let response = ui.interact(place, id, Sense::CLICK);
        let spoken = texts::spoken(rank, finding);
        response.widget_info(|| WidgetInfo::selected(Role::ListBoxOption, true, is_chosen, &spoken));
        ui.ctx().accesskit_node_builder(id, |node| {
            node.clear_toggled();
            node.set_selected(is_chosen);
            node.set_position_in_set(rank + 1);
            node.set_size_of_set(all.len());
        });
        clip_node(ui, &response);
        if is_current {
            ui.ctx().accesskit_node_builder(list_id(), |node| {
                node.set_active_descendant(id.accesskit_id());
            });
        }
        let row = place.with_max_y(place.bottom() - 1.0);
        let (ink, second) = if is_chosen {
            ui.painter().rect_filled(row, 0, palette.active);
            let mark = row.with_max_x(row.left() + MARK);
            ui.painter().rect_filled(mark, 0, palette.ink);
            (palette.on_active, palette.on_active)
        } else {
            if response.hovered() {
                palette.hover(ui.painter(), row);
            }
            (palette.ink, palette.second)
        };
        let number = (rank + 1).to_string();
        let size = vec2(marks::width(&number), marks::SIDE);
        let square = Rect::from_min_size(row.min + vec2(PAD.0, PAD.1), size);
        marks::paint(ui.painter(), square, &number, palette);
        let mut at = row.min + vec2(PAD.0 + laid.indent, PAD.1);
        let bottom = at.y + laid.title.size().y;
        ui.painter().galley(at, laid.title, ink);
        at.y = bottom;
        for text in laid.rest {
            at.y += UNDER;
            let bottom = at.y + text.size().y;
            ui.painter().galley(at, text, second);
            at.y = bottom;
        }
        let pressed = acts.and_then(|(_, room)| {
            let ink = if is_chosen { palette.on_active } else { palette.ink };
            let whole = (session.document(), session.changes());
            self.acts(ui, (palette, ink), whole, (at, room), (rank, finding))
        });
        let line = Stroke::new(1.0, palette.outline);
        ui.painter().hline(place.x_range(), place.bottom() - 0.5, line);
        if is_current && has_keyboard && self.rings {
            let ring = Stroke::new(2.0, palette.focus);
            ui.painter().rect_stroke(row, 0, ring, StrokeKind::Inside);
        }
        (
            height,
            pressed.or(response.clicked().then_some(Ask::Choose(rank))),
        )
    }

    /// Ce qui se lit quand il n'y a pas de point.
    fn page(
        &self,
        ui: &mut Ui,
        palette: &Palette,
        rect: Rect,
        (found, unsaid, is_empty, is_stale): (Option<&engine::Review>, Option<&str>, bool, bool),
    ) {
        let builder = UiBuilder::new().max_rect(rect.shrink2(vec2(1.0, 1.0)));
        let mut child = ui.new_child(builder.scope_id(Id::unique("Page de la revue")));
        scroll_style(&mut child, palette, 6.0);
        let is_long = !is_empty && found.is_none() && self.checker.is_long(ui.ctx());
        let scroll = ScrollArea::vertical().auto_shrink([false, false]);
        let out = scroll.show(&mut child, |ui| {
            egui::Frame::new().inner_margin(PAGE).show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, APART);
                let plain = |ui: &mut Ui, text: &str| {
                    paragraph(ui, &[(text, regular(TEXT), palette.ink)], LINES.0, 0.0);
                };
                let title = |ui: &mut Ui, text: &str| {
                    paragraph(ui, &[(text, strong(15.0), palette.ink)], 20.0, 0.0);
                };
                if is_empty {
                    let [first, next] = texts::EMPTY;
                    title(ui, first);
                    plain(ui, next);
                } else if found.is_some() && is_stale {
                    // Après un changement, « Rien trouvé » n'est plus sûr, même un instant.
                    plain(ui, texts::BUSY);
                } else if let Some(review) = found {
                    title(
                        ui,
                        if review.ignored.is_empty() {
                            texts::NOTHING
                        } else {
                            ignored::NOTHING_ELSE
                        },
                    );
                    let (start, all) = texts::checks(review.outages);
                    plain(ui, start);
                    ui.scope(|ui| {
                        ui.spacing_mut().item_spacing.y = 5.0;
                        for one in all {
                            paragraph(ui, &[(one, regular(TEXT), palette.ink)], LINES.0, BULLET);
                        }
                    });
                    if let Some(parts) = outages(review, TEXT, palette.ink) {
                        paragraph(ui, &parts, LINES.0, 0.0);
                    }
                    if review.is_part {
                        plain(ui, texts::PART);
                    }
                    if let Some(unsaid) = unsaid {
                        plain(ui, unsaid);
                    }
                    paragraph(
                        ui,
                        &[(texts::SILENCE, regular(TEXT), palette.second)],
                        LINES.0,
                        0.0,
                    );
                } else if self.checker.has_failed() {
                    plain(ui, texts::FAILED);
                } else if is_long {
                    plain(ui, texts::BUSY);
                }
            });
        });
        scroll_edge(&child, palette, &out);
    }
}

/// Le pied d'une liste : ce que la revue cherche, et ce qu'elle n'a pas pu vérifier. Toujours visible. Rend où il commence. `is_stale` :
/// le schéma vient de changer ; il ne dit alors que le calcul en cours, à la même hauteur, pour que la liste ne bouge pas.
fn foot(ui: &mut Ui, palette: &Palette, rect: Rect, told: Told<'_>) -> f32 {
    let builder = UiBuilder::new()
        .max_rect(rect.shrink2(FOOT))
        .scope_id(Id::unique("Pied de la revue"));
    let mut child = ui.new_child(builder);
    child.spacing_mut().item_spacing = vec2(0.0, BESIDE);
    if told.2 {
        let busy = [(texts::BUSY, regular(SMALL), palette.second)];
        paragraph(&mut child, &busy, LINES.2, 0.0);
    } else {
        foot_texts(palette, told, |parts| {
            paragraph(&mut child, parts, LINES.2, 0.0);
        });
    }
    let line = Stroke::new(1.0, palette.outline);
    ui.painter().hline(rect.x_range(), rect.top() + 0.5, line);
    rect.top()
}

/// Ce que dit le pied : la revue, le conseil sur les négociations non précisées, et si tout cela est peut-être ancien.
type Told<'a> = (&'a engine::Review, Option<&'a str>, bool);

/// Les paragraphes du pied, l'un après l'autre.
fn foot_texts(
    palette: &Palette,
    (review, unsaid, _): Told<'_>,
    mut each: impl FnMut(&[(&str, FontId, Color32)]),
) {
    if let Some(first) = outages(review, SMALL, palette.second) {
        each(&first);
    }
    if let Some(text) = unsaid {
        each(&[(text, regular(SMALL), palette.second)]);
    }
    each(&[(&texts::foot(review), regular(SMALL), palette.second)]);
}

/// Sa hauteur, marges comprises. La même quand un calcul attend : rien ne saute.
fn foot_height(ui: &Ui, palette: &Palette, width: f32, told: Told<'_>) -> f32 {
    let mut height = 2.0 * FOOT.y - BESIDE;
    foot_texts(palette, told, |parts| {
        height += wrapped(ui, parts, LINES.2, width - 2.0 * FOOT.x).size().y + BESIDE;
    });
    height.round()
}
