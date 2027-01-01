//! « Versions précédentes » (planche 3D, repère 6) : la liste à droite, ou en bas en fenêtre étroite, et le plan que l'on regarde sans
//! rien changer.

use crate::canvas::viewer::Viewer;
use crate::home::{cut, into_view, lay, say};
use crate::strip;
use crate::theme::{Palette, RADIUS_PANEL, SMALL, TEXT, regular, shadow, strong};
use crate::widgets::{
    Button, Glyph, HEIGHT, Look, announce, bound, clip_node, focus_ring, scroll_edge, scroll_style,
};
use eframe::egui::{
    self, Align, Align2, Context, Event, EventFilter, Id, Order, Rect, ScrollArea, Sense, Stroke, StrokeKind,
    Ui, UiBuilder, Vec2, WidgetInfo, accesskit::Role, pos2, vec2,
};
use kyf_app::file_texts::{self, Clock};
use kyf_app::files::{VersionId, Work};
use kyf_app::home_texts as texts;
use kyf_app::session::{Insets, Session};
use kyf_app::tabs::History;
use kyf_scene::{Point, View};
use std::collections::HashSet;
use std::time::Duration;

/// En dessous de cette largeur, la liste monte du bas.
const NARROW: f32 = 760.0;
/// Largeur du panneau, et ce qui l'entoure.
const PANEL: f32 = 340.0;
const EDGE: f32 = 12.0;
/// La part de la hauteur que prend la liste, en bas : au moins, au plus.
const SHEET: (f32, f32) = (190.0, 320.0);
/// Marge à l'intérieur.
const SIDE: f32 = 16.0;
/// Hauteur du titre, d'un groupe, d'une version.
const HEAD: f32 = 45.0;
const GROUP: f32 = 30.0;
const ROW: f32 = 52.0;
/// Entre le plan et ce qui le borde, en fenêtre étroite puis large.
const AROUND: (f32, f32) = (12.0, 28.0);

/// Ce que l'on y demande.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    /// Regarder cette version ; `None` : « Maintenant ».
    Look(Option<VersionId>),
    /// « Ouvrir à côté », ou « Revenir à cette version ».
    Press(file_texts::Button),
    /// Fermer le panneau.
    Close,
}

/// Ce que l'écran regarde.
pub struct See<'a> {
    /// La liste.
    pub history: &'a History,
    /// Le nom du schéma.
    pub name: &'a str,
    /// L'heure, et de quoi écrire les autres.
    pub now: Duration,
    /// La même, pour les dates.
    pub clock: Clock<'a>,
    /// Combien de versions se gardent.
    pub kept: &'a str,
    /// Une question est posée par-dessus.
    pub is_asking: bool,
    /// Voir [`kyf_app::tabs::Tabs::can_go_back`].
    pub can_go_back: bool,
}

/// L'écran, d'une image à l'autre.
#[derive(Default)]
pub struct Versions {
    /// Chaque schéma, sa vue et la taille de sa zone avant : elles lui sont rendues. Plusieurs si « Ouvrir à côté » a mené ailleurs.
    before: Vec<(Work, View, Point)>,
    /// La vue commune à toutes les versions : on compare le même endroit.
    view: Option<View>,
    /// La place pour laquelle elle a été choisie, tant que l'on n'y a pas touché.
    fitted: Option<Vec2>,
    /// « Revenir à cette version » attend sa réponse : fermé alors, l'écran laisse le plan où il est.
    goes_back: bool,
    /// La taille de sa zone.
    size: Vec2,
    /// Quand l'écran s'est ouvert, pour monter du bas.
    opened: Option<f64>,
    arrives: bool,
    viewer: Viewer,
}

/// Où va chaque chose.
struct Places {
    all: Rect,
    panel: Rect,
    /// Le plan, sans ce qui le couvre.
    free: Rect,
    is_narrow: bool,
}

impl Places {
    fn of(ui: &Ui) -> Self {
        let all = ui.max_rect();
        let all = all.with_min_y(all.top() + strip::HEIGHT);
        let is_narrow = all.width() < NARROW;
        let (panel, free) = if is_narrow {
            let height = (all.height() * 0.4).clamp(SHEET.0, SHEET.1).round();
            let top = all.bottom() - height;
            (all.with_min_y(top), all.with_max_y(top))
        } else {
            let edge = all.shrink(EDGE);
            let left = edge.right() - PANEL;
            (edge.with_min_x(left), all.with_max_x(left))
        };
        Self {
            all,
            panel,
            free,
            is_narrow,
        }
    }
}

/// Une ligne de la liste.
struct Line {
    version: Option<VersionId>,
    title: String,
    under: String,
    is_today: bool,
}

fn row_id(version: Option<VersionId>) -> Id {
    Id::unique(("Version", version))
}

impl Versions {
    /// L'écran s'ouvre : le clavier va sur « Maintenant ».
    pub fn open(&mut self, work: Work, session: &Session) {
        let mut before = std::mem::take(&mut self.before);
        before.retain(|(own, ..)| *own != work);
        before.push((work, session.view(), session.size()));
        *self = Self {
            before,
            arrives: true,
            ..Self::default()
        };
    }

    /// Retient si l'on est en train de revenir à une version. `None` : on a fermé l'écran.
    pub fn note(&mut self, history: Option<&History>) {
        self.goes_back = history.is_some_and(History::is_going_back);
    }

    /// Ce que la liste ne couvre pas.
    pub fn room(ui: &Ui) -> Rect {
        Places::of(ui).free
    }

    /// Rend à ce schéma la vue et la taille qu'il avait avant, une fois. La taille d'abord : la fenêtre recentre le plan d'après la
    /// dernière qu'elle lui connaît. S'il est revenu à une version, il garde celle où on la regardait : l'image ne bouge pas.
    pub fn give_back(&mut self, work: Work, session: &mut Session) {
        let Some(rank) = self.before.iter().position(|(own, ..)| *own == work) else {
            return;
        };
        let (_, view, size) = self.before.remove(rank);
        match self.view.filter(|_| std::mem::take(&mut self.goes_back)) {
            Some(mut seen) => {
                // La zone du plan passe aussi sous les onglets ; celle de cet écran, non.
                let strip = f64::from(strip::HEIGHT);
                session.resize(self.size.x.into(), f64::from(self.size.y) + strip);
                seen.origin.y -= strip / seen.zoom;
                session.set_view(seen);
            }
            None => {
                session.resize(size.x, size.y);
                session.set_view(view);
            }
        }
    }

    /// Le plan : on le déplace et on le grossit, sans rien y choisir.
    pub fn plan(&mut self, ui: &mut Ui, session: &mut Session) {
        let places = Places::of(ui);
        let rect = places.all;
        self.size = rect.size();
        let size = places.free.size();
        if self.view.is_none() || self.fitted.is_some_and(|fitted| fitted != size) {
            session.resize(size.x.into(), size.y.into());
            // Le bandeau a toujours sa place : le plan ne saute pas quand il arrive.
            let (banner, around) = if places.is_narrow {
                (104.0, AROUND.0)
            } else {
                (56.0, AROUND.1)
            };
            session.fit(Insets {
                left: around.into(),
                right: around.into(),
                top: (around + banner).into(),
                bottom: around.into(),
            });
            (self.view, self.fitted) = (Some(session.view()), Some(size));
        }
        session.resize(rect.width().into(), rect.height().into());
        if let Some(view) = self.view {
            session.set_view(view);
        }
        let plan = ui.interact(rect, Id::unique("Version regardée"), Sense::DRAG);
        plan.widget_info(|| WidgetInfo::labeled(Role::Image, true, file_texts::VERSIONS));
        let by = plan.drag_delta();
        if by != Vec2::ZERO {
            session.pan_by(by.x.into(), by.y.into());
            self.fitted = None;
        }
        if let Some(at) = plan.hover_pos() {
            let turned = ui.input(|input| input.smooth_scroll_delta().y);
            if turned != 0.0 {
                let at = at - rect.min;
                session.zoom_by(
                    f64::from(turned / 200.0).exp(),
                    Point::new(at.x.into(), at.y.into()),
                );
                self.fitted = None;
            }
        }
        self.view = Some(session.view());
        self.viewer.paint(ui, rect, session, &HashSet::new(), None);
    }

    /// Le bandeau et la liste, par-dessus le plan.
    pub fn show(&mut self, ui: &Ui, palette: &Palette, see: &See<'_>) -> Vec<Ask> {
        let mut asks = Vec::new();
        let places = Places::of(ui);
        let mut lines = vec![Line {
            version: None,
            title: texts::version(see.now, see.clock),
            under: texts::NOW.to_owned(),
            is_today: true,
        }];
        lines.extend(see.history.lines().iter().map(|past| Line {
            version: Some(past.id),
            title: texts::version(past.taken, see.clock),
            under: file_texts::version_line(past),
            is_today: texts::is_today(past.taken, see.clock),
        }));
        let chosen = see.history.chosen();
        let now = chosen.map(|past| past.id);
        if !see.is_asking && !see.history.is_going_back() {
            listen(ui.ctx(), &lines, now, &mut asks);
        }
        self.list(ui, palette, see, &places, &lines, &mut asks);
        let mut said = String::new();
        if let Some(past) = chosen {
            let words = file_texts::viewing(past, see.clock);
            said = format!("{}. {}", words.title, words.text);
            banner(ui, palette, &places, &words, see, &mut asks);
        }
        announce(ui, "version", places.all.min, &said);
        asks
    }

    fn list(
        &mut self,
        ui: &Ui,
        palette: &Palette,
        see: &See<'_>,
        places: &Places,
        lines: &[Line],
        asks: &mut Vec<Ask>,
    ) {
        let mut place = places.panel;
        if places.is_narrow {
            // Elle monte du bas ; d'un coup si les animations sont réduites.
            let (now, lasts) = (ui.input(|input| input.time), ui.global_style().animation_time);
            let since = now - *self.opened.get_or_insert(now);
            let share = if lasts > 0.0 {
                (since as f32 / lasts).min(1.0)
            } else {
                1.0
            };
            let left = (1.0 - share).powi(3);
            place = place.translate(vec2(0.0, (place.height() * left).round()));
            if share < 1.0 {
                ui.ctx().request_repaint();
            }
        }
        let radius = if places.is_narrow { 0 } else { RADIUS_PANEL };
        let name = texts::versions_of(see.name);
        egui::Area::new(Id::unique("Versions précédentes"))
            .accessible_name(&name)
            .role(Role::Group)
            .order(Order::Middle)
            .fixed_pos(place.min)
            .constrain(false)
            .fade_in(false)
            .show(ui.ctx(), |ui| {
                let (rect, _) = ui.allocate_exact_size(place.size(), Sense::CLICK);
                let painter = ui.painter().clone();
                painter.rect_filled(rect, radius, palette.surface);
                let head = rect.with_max_y(rect.top() + HEAD);
                let title = lay(
                    ui,
                    file_texts::VERSIONS.trim_end_matches('…'),
                    strong(17.0),
                    palette.ink,
                    f32::INFINITY,
                    Align::LEFT,
                );
                let at = Align2::LEFT_CENTER.anchor_size(head.left_center() + vec2(SIDE, 0.0), title.size());
                let node = ui.interact(at, ui.scope_id().with("titre"), Sense::hover());
                node.widget_info(|| WidgetInfo::labeled(Role::Heading, true, texts::VERSIONS));
                painter.galley(at.min, title, palette.ink);
                let foot = lay(
                    ui,
                    see.kept,
                    regular(SMALL),
                    palette.second,
                    rect.width() - 2.0 * SIDE,
                    Align::LEFT,
                );
                // En bas de l'écran, la place va aux versions.
                let foot_height = if places.is_narrow {
                    0.0
                } else {
                    foot.size().y + 24.0
                };
                let body = Rect::from_min_max(
                    head.left_bottom(),
                    pos2(rect.right(), rect.bottom() - foot_height),
                );
                painter.hline(
                    rect.x_range(),
                    head.bottom() - 0.5,
                    Stroke::new(1.0, palette.rule),
                );
                let shown = body.shrink2(vec2(1.0, 0.0));
                let builder = UiBuilder::new()
                    .max_rect(shown)
                    .scope_id(Id::unique("Liste des versions"))
                    .accessibility_role(Role::ListBox)
                    .accessibility_label(name.clone());
                let mut child = ui.new_child(builder);
                scroll_style(&mut child, palette, 6.0);
                child.spacing_mut().item_spacing.y = 0.0;
                let out = ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(&mut child, |ui| {
                        let chosen = see.history.chosen().map(|past| past.id);
                        let mut group = None;
                        for line in lines {
                            if group.replace(line.is_today) != Some(line.is_today) {
                                let name = if line.is_today {
                                    texts::TODAY
                                } else {
                                    texts::EARLIER
                                };
                                heading(ui, palette, name);
                            }
                            if self.row(ui, palette, line, line.version == chosen) {
                                asks.push(Ask::Look(line.version));
                            }
                        }
                        if see.history.is_known() && see.history.lines().is_empty() {
                            ui.add_space(12.0);
                            ui.horizontal(|ui| {
                                ui.add_space(SIDE);
                                let text = if see.history.is_unreadable() {
                                    texts::UNREADABLE_VERSIONS
                                } else {
                                    texts::NO_VERSION
                                };
                                say(ui, text, regular(TEXT), palette.second, Role::Label);
                            });
                        }
                    });
                scroll_edge(&child, palette, &out);
                if foot_height > 0.0 {
                    let top = rect.bottom() - foot_height;
                    painter.hline(rect.x_range(), top + 0.5, Stroke::new(1.0, palette.rule));
                    let at = pos2(rect.left() + SIDE, top + 12.0);
                    let place = Rect::from_min_size(at, foot.size());
                    let node = ui.interact(place, ui.scope_id().with("pied"), Sense::hover());
                    node.widget_info(|| WidgetInfo::labeled(Role::Label, true, see.kept));
                    painter.galley(at, foot, palette.second);
                }
                let side = 28.0;
                let at = pos2(rect.right() - SIDE + 6.0 - side, head.center().y - side / 2.0);
                let mut child =
                    ui.new_child(UiBuilder::new().max_rect(Rect::from_min_size(at, Vec2::splat(side))));
                let close = Button::glyph(texts::CLOSE, Glyph::Close).small();
                if close.show(&mut child, palette).clicked() {
                    asks.push(Ask::Close);
                }
                let line = Stroke::new(1.0, palette.border);
                if places.is_narrow {
                    painter.hline(rect.x_range(), rect.top() + 0.5, line);
                } else {
                    painter.rect_stroke(rect, radius, line, StrokeKind::Inside);
                }
                bound(ui);
            });
    }

    /// Une version. Rend vrai si l'on veut la regarder.
    fn row(&mut self, ui: &mut Ui, palette: &Palette, line: &Line, is_chosen: bool) -> bool {
        let (_, rect) = ui.allocate_space(vec2(ui.available_width(), ROW));
        // Celle où les flèches viennent d'aller a déjà le clavier : elle n'est choisie qu'à l'image suivante.
        let is_reached = ui.memory(|memory| memory.has_focus(row_id(line.version)));
        let stop = if is_chosen || is_reached {
            Sense::FOCUSABLE
        } else {
            Sense::empty()
        };
        let response = ui.interact(rect, row_id(line.version), Sense::CLICK | stop);
        let spoken = format!("{}, {}", line.title, line.under);
        let spoken = spoken.trim_end_matches(", ");
        response.widget_info(|| WidgetInfo::selected(Role::ListBoxOption, true, is_chosen, spoken));
        ui.ctx().accesskit_node_builder(response.id, |node| {
            node.clear_toggled();
            node.set_selected(is_chosen);
        });
        clip_node(ui, &response);
        if is_chosen && std::mem::take(&mut self.arrives) {
            response.request_focus();
        }
        if response.has_focus() {
            let filter = EventFilter {
                vertical_arrows: true,
                escape: true,
                ..EventFilter::default()
            };
            ui.memory_mut(|memory| memory.set_focus_lock_filter(response.id, filter));
        }
        into_view(&response);
        let painter = ui.painter();
        let (ink, second) = if is_chosen {
            painter.rect_filled(rect, 0, palette.active);
            (palette.on_active, palette.on_active)
        } else {
            if response.hovered() {
                palette.hover(painter, rect);
            }
            (palette.ink, palette.second)
        };
        painter.hline(
            rect.x_range(),
            rect.bottom() - 0.5,
            Stroke::new(1.0, palette.rule),
        );
        let room = rect.width() - 2.0 * SIDE;
        let title = cut(ui, &line.title, strong(TEXT), ink, room);
        let under = cut(ui, &line.under, regular(12.5), second, room);
        // Ses équipements se comptent après : leur place est gardée, rien ne bouge quand ils arrivent.
        let height = title.size().y + under.size().y + 1.0;
        let at = pos2(rect.left() + SIDE - 1.0, rect.center().y - height / 2.0);
        let below = vec2(0.0, title.size().y + 1.0);
        ui.painter().galley(at, title, ink);
        ui.painter().galley(at + below, under, second);
        focus_ring(ui, &response, rect.shrink(3.0), palette);
        if response.clicked() {
            response.request_focus();
        }
        response.clicked() && !is_chosen
    }
}

/// Les flèches montrent chaque version tour à tour ; Échap ferme.
fn listen(ctx: &Context, lines: &[Line], chosen: Option<VersionId>, asks: &mut Vec<Ask>) {
    let focused = ctx.memory(|memory| memory.focused());
    let is_in_list = lines.iter().any(|line| Some(row_id(line.version)) == focused);
    let mut at = lines
        .iter()
        .position(|line| line.version == chosen)
        .unwrap_or_default();
    let (was, last) = (at, lines.len() - 1);
    ctx.input_mut(|input| {
        input.events.retain(|event| {
            let Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } = event
            else {
                return true;
            };
            if !modifiers.is_none() {
                return true;
            }
            at = match key {
                egui::Key::Escape => {
                    asks.push(Ask::Close);
                    return false;
                }
                egui::Key::ArrowDown if is_in_list => (at + 1).min(last),
                egui::Key::ArrowUp if is_in_list => at.saturating_sub(1),
                egui::Key::Home if is_in_list => 0,
                egui::Key::End if is_in_list => last,
                _ => return true,
            };
            false
        });
    });
    if at != was
        && let Some(line) = lines.get(at)
    {
        asks.push(Ask::Look(line.version));
        ctx.memory_mut(|memory| memory.request_focus(row_id(line.version)));
    }
}

fn heading(ui: &mut Ui, palette: &Palette, name: &str) {
    let (rect, node) = ui.allocate_exact_size(vec2(ui.available_width(), GROUP), Sense::hover());
    node.widget_info(|| WidgetInfo::labeled(Role::Heading, true, name));
    clip_node(ui, &node);
    let at = rect.left_center() + vec2(SIDE - 1.0, 0.0);
    let painter = ui.painter();
    painter.text(at, Align2::LEFT_CENTER, name, strong(SMALL), palette.second);
    painter.hline(
        rect.x_range(),
        rect.bottom() - 0.5,
        Stroke::new(1.0, palette.rule),
    );
}

/// Au-dessus du plan : quelle version on regarde, et ce que l'on peut en faire.
fn banner(
    ui: &Ui,
    palette: &Palette,
    places: &Places,
    words: &file_texts::Banner,
    see: &See<'_>,
    asks: &mut Vec<Ask>,
) {
    let room = places.free.shrink(EDGE);
    let room = if places.is_narrow {
        room
    } else {
        room.with_max_x(places.free.right() - EDGE)
    };
    // Elle est à l'écran, et rien n'attend.
    let is_ready = !see.history.is_opening() && !see.history.is_going_back();
    let buttons: Vec<_> = words
        .buttons
        .iter()
        .map(|button| {
            let is_main = *button == file_texts::Button::GoBack;
            let look = if is_main { Look::Primary } else { Look::Framed };
            let shown = Button::text(button.text(), look);
            let shown = if is_main && is_ready && !see.can_go_back {
                shown.tip(texts::CANNOT_GO_BACK)
            } else {
                shown
            };
            (*button, shown.enabled(is_ready && (!is_main || see.can_go_back)))
        })
        .collect();
    let widths: Vec<f32> = buttons.iter().map(|(_, button)| button.needs(ui)).collect();
    let taken = widths.iter().sum::<f32>() + 8.0 * widths.len().saturating_sub(1) as f32;
    let inner = room.width() - 2.0 * 14.0;
    let title = lay(ui, &words.title, strong(TEXT), palette.ink, inner, Align::LEFT);
    let text = lay(ui, &words.text, regular(13.0), palette.second, inner, Align::LEFT);
    let written = title.size().x.max(text.size().x);
    let below = title.size().y + 2.0;
    let tall = below + text.size().y;
    // Les boutons vont dessous quand ils ne tiennent pas à côté du texte.
    let is_stacked = written + 24.0 + taken > inner;
    let height = if is_stacked {
        tall + 10.0 + HEIGHT + 22.0
    } else {
        tall.max(HEIGHT) + 20.0
    };
    let place = Rect::from_min_size(room.min, vec2(room.width(), height));
    egui::Area::new(Id::unique("Version regardée, bandeau"))
        .accessible_name(&words.title)
        .role(Role::Group)
        .order(Order::Middle)
        .fixed_pos(place.min)
        .constrain(false)
        .fade_in(true)
        .show(ui.ctx(), |ui| {
            let (rect, _) = ui.allocate_exact_size(place.size(), Sense::CLICK);
            let painter = ui.painter().clone();
            painter.add(shadow(palette).as_shape(rect, RADIUS_PANEL));
            let line = Stroke::new(1.0, palette.border);
            painter.rect(rect, RADIUS_PANEL, palette.surface, line, StrokeKind::Inside);
            let top = if is_stacked {
                rect.top() + 11.0
            } else {
                rect.center().y - tall / 2.0
            };
            let at = pos2(rect.left() + 14.0, top);
            let said = Rect::from_min_size(at, vec2(written, tall));
            let node = ui.interact(said, ui.scope_id().with("texte"), Sense::hover());
            node.widget_info(|| {
                WidgetInfo::labeled(Role::Label, true, format!("{}. {}", words.title, words.text))
            });
            painter.galley(at, title, palette.ink);
            painter.galley(at + vec2(0.0, below), text, palette.second);
            let mut left = if is_stacked {
                at.x
            } else {
                rect.right() - 10.0 - taken
            };
            let top = if is_stacked {
                rect.bottom() - 11.0 - HEIGHT
            } else {
                rect.center().y - HEIGHT / 2.0
            };
            for ((asked, button), width) in buttons.into_iter().zip(widths) {
                let place = Rect::from_min_size(pos2(left, top), vec2(width, HEIGHT));
                left += width + 8.0;
                let mut child = ui.new_child(UiBuilder::new().max_rect(place));
                if button.show(&mut child, palette).clicked() {
                    asks.push(Ask::Press(asked));
                }
            }
            bound(ui);
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Sample;

    /// L'écran prête la session à une autre zone : elle revient avec sa vue et sa taille, une seule fois, et au bon schéma.
    #[test]
    fn la_vue_et_la_taille_reviennent_ensemble() {
        let mut session = Session::new(Sample::Siege.document());
        session.resize(900.0, 700.0);
        session.pan_by(40.0, 25.0);
        let (view, size) = (session.view(), session.size());
        let (work, other) = (Work::start(), Work::start());
        let mut versions = Versions::default();
        versions.open(work, &session);
        session.resize(470.0, 320.0);
        session.pan_by(-300.0, 80.0);
        let lent = session.view();
        versions.give_back(other, &mut session);
        assert_eq!(session.view(), lent);
        versions.give_back(work, &mut session);
        assert_eq!((session.view(), session.size()), (view, size));
        session.pan_by(5.0, 5.0);
        let moved = session.view();
        versions.give_back(work, &mut session);
        assert_eq!(session.view(), moved);
    }
}
