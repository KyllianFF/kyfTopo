//! La légende du plan (planche 2H), en haut à gauche, sous les étapes. C'est un choix de la fenêtre : ni le schéma ni son fichier ne
//! changent. Fermée au départ, elle s'ouvre depuis le menu « Affichage », et se plie d'un clic sur son titre.

use crate::bar::EDGE;
use crate::cables::sample;
use crate::canvas::{relations, signs};
use crate::ports::is_low;
use crate::theme::{self, Palette, RADIUS_TOUCH, TEXT, regular, strong};
use crate::widgets::{Button, Look, clip_node, faint, focus_ring, island, menu_rule, scroll_style, written};
use eframe::egui::{
    self, Align2, CornerRadius, EventFilter, Key, Modifiers, PointerButton, Rect, Response, ScrollArea,
    Sense, Stroke, StrokeKind, Ui, WidgetInfo, accesskit::Role, pos2, vec2,
};
use kyf_app::details;
use kyf_app::legend::{self as words, Carried, Legend};
use kyf_app::plan::Version;
use kyf_app::session::Session;
use kyf_scene::{Token, label};

/// Sa largeur, son cadre et ses marges compris.
pub const WIDTH: f32 = 232.0;
/// Ce que son cadre et sa marge prennent de chaque côté.
const FRAME: f32 = 5.0;
/// La place du plan, au moins, pour que « Tout voir » se fasse à côté d'elle. En dessous, elle en couvre un coin.
const ROOM: f32 = 320.0;
/// Hauteur de son titre, et d'une ligne.
const TITLE: f32 = 24.0;
const ROW: f32 = 23.0;
/// Hauteur de sa partie qui défile, au moins. S'il n'y a pas cette place, elle se montre pliée.
const LEAST: f32 = 3.0 * ROW;
/// Avant un signe, sa largeur au moins, et ce qui le sépare de son nom.
const SIGN: (f32, f32, f32) = (7.0, 44.0, 10.0);
/// Autour du texte d'une étiquette.
const TAG: (f32, f32) = (5.0, 18.0);
/// La flèche du titre.
const CHEVRON: f32 = 14.0;

/// Ce que la fenêtre retient de la légende.
#[derive(Default)]
pub struct Panel {
    is_on: bool,
    is_folded: bool,
    /// Le panneau de droite ne lui laisse pas sa place.
    is_squeezed: bool,
    /// Pliée pour cela, par l'application : elle se rouvre quand ce panneau s'en va. Ce n'est pas un choix de l'utilisateur.
    gives_way: bool,
    /// Ouverte à la main à côté de ce panneau : elle le reste tant qu'il est là.
    is_kept: bool,
    /// Tous les VLAN se montrent, même au-delà de [`words::MOST`].
    is_whole: bool,
    /// Le bouton qui vient de remplacer un autre prend le clavier.
    takes: bool,
    /// La dernière, et l'état du schéma dont elle vient.
    known: Option<(Version, Legend)>,
    /// Ce qui dépasse de sa partie qui défile, à la dernière image.
    hidden: f32,
}

impl Panel {
    /// Vrai si elle est cochée dans le menu.
    pub fn is_on(&self) -> bool {
        self.is_on
    }

    /// La montre ou la retire. Dans une fenêtre étroite elle arrive pliée : ouverte, elle cacherait le plan.
    pub fn turn(&mut self, is_on: bool, window: f32) {
        *self = Self {
            is_on,
            is_folded: is_low(window),
            is_kept: true,
            ..Self::default()
        };
    }

    /// Ce qu'elle prend au plan à gauche, avec sa marge. `right` : ce qui est déjà pris à droite. Zéro si elle est fermée ou pliée,
    /// ou s'il ne resterait pas assez de plan à côté d'elle.
    pub fn takes(&self, window: f32, right: f32) -> f32 {
        let opens = self.is_on && !self.is_folded;
        if opens && has_room(window, right) {
            WIDTH + EDGE
        } else {
            0.0
        }
    }

    /// Où elle est posée, d'après la dernière image qui l'a montrée.
    pub fn place(ui: &Ui) -> Option<Rect> {
        ui.memory(|memory| memory.area_rect(egui::Id::unique(words::NAME)))
    }

    /// À chaque image, avant de la poser. `beside` : ce que prend à droite le panneau ouvert à côté du plan, quel qu'il soit ; zéro s'il est
    /// en bas. Elle se plie avec lui s'il ne lui laisse pas sa place, et se rouvre quand il s'en va.
    pub fn give_way(&mut self, window: f32, beside: Option<f32>) {
        let is_squeezed = beside.is_some_and(|right| !has_room(window, right));
        self.is_kept &= beside.is_some();
        if is_squeezed != self.is_squeezed {
            self.is_squeezed = is_squeezed;
            self.gives_way = is_squeezed && !self.is_kept;
        }
    }

    /// La pose sous les barres du haut. `bottom` : où commence ce qui est posé en bas de la fenêtre, qu'elle ne couvre jamais.
    pub fn show(&mut self, ui: &Ui, palette: &Palette, session: &Session, top: f32, bottom: f32) {
        if !self.is_on {
            return;
        }
        let version = session.seen();
        if self.known.as_ref().map(|(known, _)| *known) != Some(version) {
            self.known = Some((version, Legend::of(session.sheet())));
        }
        let Some((_, legend)) = self.known.take() else {
            return;
        };
        let legend = legend.relating(session);
        // Trop longue, elle défile à partir de la moitié de la fenêtre.
        let tall = (ui.max_rect().height() / 2.0).min(bottom - top) - TITLE - 2.0 * FRAME;
        let is_stuck = tall < LEAST;
        let is_shut = self.is_folded || self.gives_way || is_stuck;
        island(
            ui,
            palette,
            words::NAME,
            Align2::LEFT_TOP,
            vec2(EDGE, top),
            |ui| {
                ui.set_max_width(WIDTH - 2.0 * FRAME);
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                let title = self.title(ui, palette, is_shut, is_stuck);
                if title.clicked() {
                    (self.is_folded, self.gives_way, self.is_kept) = (!is_shut, false, is_shut);
                    ui.ctx().request_repaint();
                }
                if is_shut {
                    return;
                }
                menu_rule(ui, palette, WIDTH - 2.0 * FRAME);
                let by = self.walk(ui, &title, tall);
                scroll_style(ui, palette, 6.0);
                let area = ScrollArea::vertical()
                    .max_height(tall - 7.0)
                    .min_scrolled_height(tall - 7.0);
                let shown = area.show(ui, |ui| {
                    if by != 0.0 {
                        ui.scroll_with_delta_animation(vec2(0.0, by), egui::style::ScrollAnimation::none());
                    }
                    self.content(ui, palette, &legend);
                });
                self.hidden = (shown.content_size.y - shown.inner_rect.height()).max(0.0);
            },
        );
        self.known = Some((version, legend));
    }

    /// Le titre, qui la plie et la déplie. Pliée, elle n'a que sa largeur. `is_stuck` : rien ne tiendrait dessous, il ne fait rien.
    fn title(&self, ui: &mut Ui, palette: &Palette, is_shut: bool, is_stuck: bool) -> Response {
        let galley = ui
            .painter()
            .layout_no_wrap(words::NAME.to_owned(), strong(TEXT), palette.ink);
        let least = SIGN.0 + galley.size().x + 8.0 + CHEVRON + 4.0;
        let width = if is_shut { least } else { WIDTH - 2.0 * FRAME };
        let sense = if is_stuck {
            Sense::focusable_noninteractive()
        } else {
            Sense::click()
        };
        let (rect, response) = ui.allocate_exact_size(vec2(width, TITLE), sense);
        response.widget_info(|| WidgetInfo::labeled(Role::Button, !is_stuck, words::NAME));
        ui.ctx()
            .accesskit_node_builder(response.id, |node| node.set_expanded(!is_shut));
        let ink = if response.hovered() && !is_stuck {
            ui.painter().rect_filled(rect, RADIUS_TOUCH, palette.active);
            palette.on_active
        } else {
            palette.ink
        };
        let at = pos2(rect.left() + SIGN.0, rect.center().y - galley.size().y / 2.0);
        ui.painter().galley_with_override_text_color(at, galley, ink);
        let middle = pos2(rect.right() - 4.0 - CHEVRON / 2.0, rect.center().y);
        // La flèche dit ce que fera le clic : vers le bas, elle se déplie.
        let (side, tip) = if is_shut { (-1.75, 1.75) } else { (1.75, -1.75) };
        let line = Stroke::new(1.5, if is_stuck { faint(palette).1 } else { ink });
        for across in [-3.5, 3.5] {
            let ends = [middle + vec2(across, side), middle + vec2(0.0, tip)];
            ui.painter().line_segment(ends, line);
        }
        focus_ring(ui, &response, rect.shrink(1.0), palette);
        response
    }

    /// Au clavier, les flèches la font défiler depuis son titre : ses lignes ne se choisissent pas. Rend de combien.
    fn walk(&self, ui: &Ui, title: &Response, tall: f32) -> f32 {
        if !title.has_focus() || self.hidden <= 0.0 {
            return 0.0;
        }
        let filter = EventFilter {
            vertical_arrows: true,
            ..EventFilter::default()
        };
        ui.memory_mut(|memory| memory.set_focus_lock_filter(title.id, filter));
        let count = |key| ui.input_mut(|input| input.count_and_consume_key(Modifiers::NONE, key)) as f32;
        (count(Key::ArrowUp) - count(Key::ArrowDown)) * 2.0 * ROW
            + (count(Key::PageUp) - count(Key::PageDown)) * (tall - 2.0 * ROW)
    }

    fn content(&mut self, ui: &mut Ui, palette: &Palette, legend: &Legend) {
        let width = ui.available_width();
        if legend.media.is_empty() && legend.statuses.is_empty() && legend.relations == [false; 2] {
            row(ui, palette, words::EMPTY, (width, SIGN.0), |_, _| {});
        }
        let shown: Vec<&Carried> = if self.is_whole {
            legend.vlans.iter().collect()
        } else {
            legend.first()
        };
        let signs: Vec<String> = shown.iter().map(|one| one.sign()).collect();
        let font = || strong(label::TEXT_SIZE as f32);
        let wide = |text: &String| {
            let galley = ui.painter().layout_no_wrap(text.clone(), font(), palette.ink);
            galley.size().x + 2.0 * TAG.0
        };
        let sign = signs.iter().map(wide).fold(SIGN.1, f32::max);
        let left = SIGN.0 + sign + SIGN.2;
        for own in &legend.media {
            let name = words::medium(*own);
            row(ui, palette, &name, (width, left), |ui, rect| {
                let from = pos2(rect.left() + SIGN.0, rect.center().y);
                sample(ui.painter(), palette, Some(*own), from, false);
            });
        }
        if !shown.is_empty() {
            menu_rule(ui, palette, width);
        }
        for (one, text) in shown.iter().zip(&signs) {
            row(ui, palette, &one.line(), (width, left), |ui, rect| {
                tag(ui, palette, rect, text, one.tint)
            });
        }
        if let Some(more) = legend.more() {
            self.more(ui, palette, &more, left);
        }
        if legend.letters.contains(&true) {
            menu_rule(ui, palette, width);
        }
        for ((letter, name), _) in words::LETTERS.iter().zip(legend.letters).filter(|(_, is)| *is) {
            row(ui, palette, name, (width, left), |ui, rect| {
                tag(ui, palette, rect, letter, None)
            });
        }
        if !legend.statuses.is_empty() && !legend.media.is_empty() {
            menu_rule(ui, palette, width);
        }
        for status in &legend.statuses {
            row(
                ui,
                palette,
                details::status_name(*status),
                (width, left),
                |ui, rect| {
                    let at = pos2(rect.left() + SIGN.0 + SIGN.1 / 2.0, rect.center().y);
                    signs::paint(ui.painter(), palette, palette.ink, at, *status);
                },
            );
        }
        if legend.relations.contains(&true) && !(legend.media.is_empty() && legend.statuses.is_empty()) {
            menu_rule(ui, palette, width);
        }
        for (is_mutual, name) in [false, true].into_iter().zip(words::RELATIONS) {
            if legend.relations[usize::from(is_mutual)] {
                row(ui, palette, name, (width, left), |ui, rect| {
                    let from = pos2(rect.left() + SIGN.0, rect.center().y);
                    relations::sample(ui.painter(), palette, from, is_mutual);
                });
            }
        }
    }

    /// Ouvre la liste complète des VLAN, ou la referme.
    fn more(&mut self, ui: &mut Ui, palette: &Palette, more: &str, left: f32) {
        ui.horizontal(|ui| {
            ui.add_space(left - 10.0);
            let button = if self.is_whole {
                Button::text(words::FEWER, Look::Bare).small()
            } else {
                Button::text(more, Look::Bare).small().opens_list()
            };
            let button = button.show(ui, palette);
            clip_node(ui, &button);
            if std::mem::take(&mut self.takes) {
                button.request_focus();
                button.scroll_to_me(None);
            }
            if button.gained_focus() {
                button.scroll_to_me(None);
            }
            if button.clicked() {
                self.is_whole = !self.is_whole;
                self.takes = !button.clicked_by(PointerButton::Primary);
                ui.ctx().request_repaint();
            }
        });
    }
}

/// Vrai s'il reste assez de plan à côté d'elle. `right` : ce qui est pris à droite.
fn has_room(window: f32, right: f32) -> bool {
    window - 4.0 * EDGE - right - WIDTH - EDGE >= ROOM
}

/// Une ligne : son signe, peint par `sign`, puis son nom. `left` : où commence le nom. Trop long, il finit par des points, et se lit entier
/// au survol.
fn row(ui: &mut Ui, palette: &Palette, name: &str, (width, left): (f32, f32), sign: impl FnOnce(&Ui, Rect)) {
    let (rect, response) = ui.allocate_exact_size(vec2(width, ROW), Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, name));
    clip_node(ui, &response);
    // La liste complète peut avoir mille lignes.
    if !ui.is_rect_visible(rect) {
        return;
    }
    sign(ui, rect);
    let at = pos2(rect.left() + left, rect.top());
    let room = vec2(width - left - 2.0, ROW);
    written(ui, name, regular(TEXT), palette.ink, at, room);
    let whole = ui
        .painter()
        .layout_no_wrap(name.to_owned(), regular(TEXT), palette.ink);
    if whole.size().x > room.x {
        response.on_hover_text(name);
    }
}

/// Une étiquette de VLAN, dessinée comme sur le plan.
fn tag(ui: &Ui, palette: &Palette, rect: Rect, text: &str, tint: Option<Token>) {
    let galley = ui.painter().layout_no_wrap(
        text.to_owned(),
        strong(label::TEXT_SIZE as f32),
        theme::color(palette.scene, Token::Text),
    );
    let size = vec2(galley.size().x + 2.0 * TAG.0, TAG.1);
    let corner = pos2(rect.left() + SIGN.0, (rect.center().y - size.y / 2.0).round());
    let place = Rect::from_min_size(corner, size);
    let fill = match tint {
        Some(tint) => theme::tint(palette.scene, tint),
        None => theme::color(palette.scene, Token::Plan),
    };
    let edge = theme::color(palette.scene, tint.unwrap_or(Token::Second));
    ui.painter().rect(
        place,
        CornerRadius::same(label::FRAME_CORNER as u8),
        fill,
        Stroke::new(label::FRAME_LINE as f32, edge),
        StrokeKind::Inside,
    );
    let at = place.center() - galley.size() / 2.0;
    ui.painter().galley(at, galley, palette.ink);
}
