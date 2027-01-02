//! Le volet d'un PDF (planche 3J) : la feuille telle qu'elle sortira, un avis au plus, puis ce qui se règle.

use super::{Exporting, Picture, SIZE, fold, title};
use crate::asking::own_list;
use crate::bar::menu_frame;
use crate::importing::into_view;
use crate::preferences::rows::{joined, joined_widths, ticks};
use crate::theme::{Palette, RADIUS_TOUCH, SMALL, TEXT, regular, strong};
use crate::widgets::{
    Button, Field, Glyph, Look, SMALL_HEIGHT, announce, clip_node, focus_ring, menu_rule, scroll_edge,
    scroll_style, written,
};
use eframe::egui::{
    self, Color32, Context, Id, Popup, PopupCloseBehavior, Rect, Response, ScrollArea, Sense, Stroke,
    StrokeKind, Ui, UiBuilder, Vec2, WidgetInfo,
    accesskit::{Role, Toggled},
    pos2, vec2,
};
use kyf_app::exporting::sheets::{Album, MAX_FIELD, Notice, PageLine, Remedy, Turning};
use kyf_app::exporting::{Shot, Sight, texts};
use std::collections::BTreeSet;
use std::sync::Arc;

/// À partir de cette largeur, les trois champs sont côte à côte, et l'aperçu est grand.
pub const ABREAST: f32 = 440.0;
/// Autour de la feuille.
const AROUND: f32 = 10.0;
/// La part de texte dans le fond, derrière la feuille : elle est blanche, lui non.
const GROUND: f32 = 0.16;
/// Hauteur d'un avis, au moins, et ce qui le borde.
const NOTICE: f32 = 42.0;
const PAD: f32 = 12.0;
/// La largeur du bouton des pages, au plus, puis celle de sa liste.
pub(super) const PAGES: (f32, f32) = (150.0, 280.0);
/// La hauteur d'une page dans la liste, puis celle de la liste, au plus.
const LINE: (f32, f32) = (30.0, 300.0);
/// Le côté d'une case, ce qui la précède, et ce qui la sépare de son nom.
const CHECK: (f32, f32, f32) = (16.0, 8.0, 9.0);
/// Entre deux champs.
const BETWEEN: f32 = 8.0;
/// Le nom d'un champ, au-dessus de lui.
const NAMED: f32 = 18.0;

/// La feuille que l'on regarde.
#[derive(Default)]
pub struct Turned {
    /// Son rang, à partir de 0.
    rank: usize,
    /// Un de plus à chaque nouvel export prêt.
    version: u64,
    /// L'avis de cet export.
    notice: Option<Notice>,
    /// Ce qui est dessiné, ou en train de l'être : l'export, la feuille, sa place, et la finesse de l'écran.
    asked: Option<(u64, usize, [u32; 3])>,
    turning: Option<Turning>,
    /// Le rang et l'export de la feuille à l'écran.
    drawn: Option<(u64, usize)>,
    /// Le dernier dessin a échoué.
    is_lost: bool,
    /// La liste des pages était ouverte à la dernière image.
    has_list: bool,
}

impl Turned {
    /// Un export est prêt. `first` : la feuille à montrer d'abord, celle de la page que l'on regardait. Vrai si un avis arrive ou s'en
    /// va : la place de l'aperçu change.
    pub fn arrives(&mut self, album: Option<&Album>, is_same: bool, first: usize) -> bool {
        let Some(album) = album.filter(|_| is_same || album.is_some()) else {
            *self = Self::default();
            return false;
        };
        if !is_same {
            *self = Self {
                rank: first,
                ..Self::default()
            };
        }
        self.version += 1;
        let said = |notice: &Option<Notice>| notice.as_ref().map(|own| own.text.clone());
        let before = std::mem::replace(&mut self.notice, album.notice.clone());
        // Un nouvel avis montre la feuille dont il parle. Le même ne ramène pas qui regarde ailleurs.
        if let Some(notice) = &self.notice
            && said(&before) != said(&self.notice)
        {
            self.rank = notice.sheet;
        }
        self.rank = self.rank.min(album.count().saturating_sub(1));
        before.is_some() != self.notice.is_some()
    }

    /// La feuille, si elle vient d'être dessinée. `Some(None)` : son dessin a échoué, et sa place le dit.
    pub fn answer(&mut self) -> Option<Option<Shot>> {
        let answer = self.turning.as_ref()?.answer()?;
        let rank = self.turning.take()?.rank;
        let own = (self.asked?.0, rank);
        let shot = answer.ok();
        self.is_lost = shot.is_none();
        self.drawn = shot.is_some().then_some(own);
        Some(shot)
    }

    /// Fait dessiner la feuille que l'on regarde à cette place, si ce n'est pas fait.
    fn turn(&mut self, ctx: &Context, album: &Arc<Album>, room: Vec2) {
        let dense = ctx.pixels_per_point();
        let asked = [room.x, room.y, 100.0].map(|own| (own * dense).round() as u32);
        let asked = (self.version, self.rank, asked);
        if self.asked == Some(asked) {
            return;
        }
        self.asked = Some(asked);
        self.is_lost = false;
        let sight = Sight {
            density: dense.into(),
            side: ctx.input(|input| input.max_texture_side).min(8_192) as u32,
            room: (room.x.into(), room.y.into()),
        };
        let wake = ctx.clone();
        let turning = Turning::start(Arc::clone(album), self.rank, sight, move || {
            wake.request_repaint()
        });
        self.turning = Some(turning);
    }
}

impl Exporting {
    /// La feuille, l'avis, puis ce qui se règle.
    pub(super) fn sheets(&mut self, ui: &mut Ui, palette: &Palette, height: f32) {
        let Some(Ok(made)) = &self.made else { return };
        let Some(album) = made.album.clone() else { return };
        self.head(ui, palette, album.count());
        self.sheet(ui, palette, &album, height);
        let remedy = self
            .paper
            .notice
            .as_ref()
            .and_then(|notice| said(ui, palette, notice));
        let node = self.paper.notice.as_ref().map_or("", |notice| &notice.text);
        announce(ui, "avis sur les feuilles", ui.next_widget_position(), node);
        let before = self.wish.sheets.clone();
        match remedy {
            Some(Remedy::Larger) => self.wish.sheets.paper = kyf_app::exporting::sheets::Paper::A3,
            Some(Remedy::Leave(page)) => _ = self.wish.sheets.apart.insert(page),
            None => {}
        }
        self.choices(ui, palette, remedy);
        let all = [self.wish.sheets.has_block, self.wish.sheets.has_legend];
        let named = [(texts::PARTS[0], all[0]), (texts::PARTS[1], all[1])];
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
        match ticks(ui, palette, rect, texts::EACH, &named) {
            Some(0) => self.wish.sheets.has_block ^= true,
            Some(_) => self.wish.sheets.has_legend ^= true,
            None => {}
        }
        if before != self.wish.sheets {
            ui.ctx().request_repaint();
        }
        if self.wish.sheets.has_block && self.fields(ui, palette) {
            self.typed = ui.input(|input| input.time);
            ui.ctx().request_repaint();
        }
        if let Some(Ok(made)) = &self.made
            && !(made.changes.is_empty() && made.lacks.is_none())
        {
            ui.add_space(4.0);
            fold::told(ui, palette, made, false, &mut self.place.fold);
        }
        ui.add_space(4.0);
    }

    /// « Aperçu », et de quoi aller d'une feuille à l'autre.
    fn head(&mut self, ui: &mut Ui, palette: &Palette, count: usize) {
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), SMALL_HEIGHT), Sense::hover());
        let mut own = ui.new_child(UiBuilder::new().max_rect(row.with_min_y(row.top() + 5.0)));
        title(&mut own, palette, texts::PREVIEW, "");
        let lay = |text: String| ui.painter().layout_no_wrap(text, regular(TEXT), palette.ink);
        // La largeur du plus long : les flèches ne bougent pas sous la souris.
        let widest = lay(texts::sheet(count.saturating_sub(1), count)).size().x.ceil();
        let text = texts::sheet(self.paper.rank, count);
        let galley = lay(text.clone());
        let middle = Rect::from_min_max(
            pos2(row.right() - SMALL_HEIGHT - 4.0 - widest, row.top()),
            pos2(row.right() - SMALL_HEIGHT - 4.0, row.bottom()),
        );
        let arrows = [
            (
                Glyph::Back,
                middle.left() - 4.0 - SMALL_HEIGHT,
                self.paper.rank.checked_sub(1),
            ),
            (
                Glyph::Next,
                row.right() - SMALL_HEIGHT,
                Some(self.paper.rank + 1).filter(|rank| *rank < count),
            ),
        ];
        let mut picked = None;
        for ((glyph, left, to), name) in arrows.into_iter().zip(texts::TURN) {
            let place = Rect::from_min_size(pos2(left, row.top()), Vec2::splat(SMALL_HEIGHT));
            let mut own = ui.new_child(UiBuilder::new().max_rect(place));
            let button = Button::glyph(name, glyph).enabled(to.is_some());
            let button = button.small().width(SMALL_HEIGHT).show(&mut own, palette);
            clip_node(ui, &button);
            into_view(&button);
            if button.clicked() {
                picked = to;
            }
        }
        let node = ui.interact(middle, ui.scope_id().with("rang de la feuille"), Sense::hover());
        node.widget_info(|| WidgetInfo::labeled(Role::Label, true, &text));
        clip_node(ui, &node);
        let at = pos2(
            middle.center().x - galley.size().x / 2.0,
            middle.center().y - galley.size().y / 2.0,
        );
        ui.painter().galley(at, galley, palette.ink);
        if let Some(rank) = picked {
            self.paper.rank = rank;
            announce(ui, "feuille montrée", row.min, &texts::sheet(rank, count));
            ui.ctx().request_repaint();
        } else {
            announce(ui, "feuille montrée", row.min, &text);
        }
    }

    /// La feuille, entière, blanche dans tous les thèmes.
    pub(super) fn sheet(&mut self, ui: &mut Ui, palette: &Palette, album: &Arc<Album>, height: f32) {
        let (rect, node) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
        let room = rect.shrink(AROUND);
        self.paper.turn(ui.ctx(), album, room.size());
        // Son rang n'est dit qu'une fois la feuille à l'écran.
        let is_drawn = self.paper.drawn == Some((self.paper.version, self.paper.rank));
        let lost_text = if self.paper.is_lost { texts::LOST_SHEET } else { "" };
        announce(ui, "feuille perdue", rect.min, lost_text);
        let name = if self.paper.is_lost {
            lost_text.to_owned()
        } else if is_drawn {
            texts::shown_sheet(self.paper.rank, album.count())
        } else {
            texts::PREVIEW.to_owned()
        };
        node.widget_info(|| WidgetInfo::labeled(Role::Image, true, &name));
        clip_node(ui, &node);
        if ui.is_rect_visible(rect) {
            let ground = palette.surface.lerp_to_gamma(palette.ink, GROUND);
            ui.painter().rect_filled(rect, 0, ground);
            if let Some(picture) = &self.picture {
                lay_sheet(ui, palette, picture, room);
            }
            if self.paper.is_lost {
                lost(ui, palette, room);
            }
            let line = Stroke::new(1.0, palette.border);
            ui.painter().rect_stroke(rect, 0, line, StrokeKind::Inside);
        }
    }

    /// Les pages, puis le papier. `remedy` : le bouton d'avis que l'on vient de presser va disparaître, le clavier suit ce qu'il a changé.
    fn choices(&mut self, ui: &mut Ui, palette: &Palette, remedy: Option<Remedy>) {
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), SMALL_HEIGHT), Sense::hover());
        let names = texts::PAPERS.map(|(name, _)| name.to_owned());
        let needs: f32 = joined_widths(ui, &names).iter().sum();
        let papers = Rect::from_min_max(pos2(row.right() - needs, row.top()), row.max);
        let has_pages = self.pages.len() > 1;
        // Sans choix de pages, le papier vient à gauche, sous l'aperçu.
        let papers = if has_pages {
            papers
        } else {
            let left = row.left() + named_width(ui, texts::PAPER);
            Rect::from_min_size(pos2(left, row.top()), papers.size())
        };
        if has_pages {
            let start = named(ui, palette, texts::PAGES, pos2(row.left(), row.top()));
            let end = papers.left() - named_width(ui, texts::PAPER) - PAD;
            let width = (end - start).min(PAGES.0);
            let place = Rect::from_min_size(pos2(start, row.top()), vec2(width, SMALL_HEIGHT));
            self.page_list(ui, palette, place, matches!(remedy, Some(Remedy::Leave(_))));
        }
        let left = papers.left() - named_width(ui, texts::PAPER);
        named(ui, palette, texts::PAPER, pos2(left, row.top()));
        let own = self.wish.sheets.paper;
        let own = texts::PAPERS.iter().position(|(_, paper)| *paper == own);
        let is_entered = remedy == Some(Remedy::Larger);
        let picked = ui.scope(|ui| {
            let picked = joined(ui, palette, papers, texts::PAPER, &names, own, is_entered);
            picked.and_then(|rank| texts::PAPERS.get(rank))
        });
        if let Some((_, paper)) = picked.inner {
            self.wish.sheets.paper = *paper;
        }
    }

    /// Le bouton des pages, et sa liste à cocher. Elle reste ouverte.
    pub(super) fn page_list(&mut self, ui: &mut Ui, palette: &Palette, place: Rect, is_entered: bool) {
        let apart = &mut self.wish.sheets.apart;
        let text = texts::chosen_pages(&self.pages, apart);
        let spoken = format!("{}\u{a0}: {text}", texts::PAGES);
        // Un nom trop long se coupe ici ; la liste et le lecteur d'écran l'ont en entier.
        let fits = place.width() - 48.0;
        let shown = shorten(ui, &text, fits);
        // Un avis de plus ou de moins au-dessus ne change pas son identité : le clavier et la liste y restent.
        let builder = UiBuilder::new()
            .max_rect(place)
            .scope_id(Id::unique("Pages à imprimer"));
        let mut own = ui.new_child(builder);
        let button = Button::text(&spoken, Look::Framed).shows(&shown).opens_list();
        let button = button.small().width(place.width()).show(&mut own, palette);
        clip_node(ui, &button);
        into_view(&button);
        if is_entered {
            button.request_focus();
        }
        let is_new = !self.paper.has_list;
        let pages = &self.pages;
        let shown = Popup::menu(&button)
            .accessible_name(texts::PAGES)
            .gap(3.0)
            .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
            .frame(menu_frame(palette))
            .show(|ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                list(ui, palette, pages, apart, is_new)
            });
        if let Some(shown) = shown {
            own_list(ui.ctx(), shown.response.layer_id);
            if shown.inner {
                ui.ctx().request_repaint();
            }
        }
        let is_open = Popup::is_id_open(ui.ctx(), Popup::default_response_id(&button));
        // Refermée au clavier, la liste le rend à son bouton.
        if std::mem::replace(&mut self.paper.has_list, is_open) && !is_open {
            button.request_focus();
        }
    }

    /// Les champs du cartouche. Vrai si l'un a changé.
    fn fields(&mut self, ui: &mut Ui, palette: &Palette) -> bool {
        let whole = ui.available_width();
        let sheets = &mut self.wish.sheets;
        let texts = [&mut sheets.title, &mut sheets.author, &mut sheets.date];
        let half = (whole - BETWEEN) / 2.0;
        // Trois de front, le titre plus large ; sinon le titre seul, puis les deux autres.
        let places = if whole >= ABREAST {
            let date = 104.0;
            let title = ((whole - date - 2.0 * BETWEEN) * 0.555).round();
            let author = whole - date - title - 2.0 * BETWEEN;
            [(0.0, title), (title + BETWEEN, author), (whole - date, date)].map(|own| (own, 0.0))
        } else {
            [
                ((0.0, whole), 0.0),
                ((0.0, half), 1.0),
                ((half + BETWEEN, half), 1.0),
            ]
        };
        let each = NAMED + SMALL_HEIGHT;
        let rows = if whole >= ABREAST { 1.0 } else { 2.0 };
        let size = vec2(whole, rows * each + (rows - 1.0) * 6.0);
        let (area, _) = ui.allocate_exact_size(size, Sense::hover());
        let mut is_changed = false;
        for (((left, width), row), (name, text)) in
            places.into_iter().zip(texts::FIELDS.into_iter().zip(texts))
        {
            let corner = area.min + vec2(left, row * (each + 6.0));
            written(
                ui,
                name,
                regular(SMALL),
                palette.second,
                corner,
                vec2(width, NAMED),
            );
            let place = Rect::from_min_size(corner + vec2(0.0, NAMED), vec2(width, SMALL_HEIGHT));
            let field = Field::new(Id::unique(("Cartouche", name)), name).most(MAX_FIELD);
            let field = field.show(ui, palette, place, text);
            clip_node(ui, &field);
            into_view(&field);
            is_changed |= field.changed();
        }
        is_changed
    }
}

/// Pose la feuille au milieu de sa place, à ses propres pixels quand ils conviennent.
fn lay_sheet(ui: &Ui, palette: &Palette, picture: &Picture, room: Rect) {
    let dense = ui.ctx().pixels_per_point();
    let fit = (room.size() / picture.plan).min_elem().min(1.0);
    let own = picture.density / dense;
    // La place vient de changer : l'ancienne image s'étire le temps que la nouvelle arrive.
    let zoom = if (fit - own).abs() * picture.plan.max_elem() < 1.5 {
        own
    } else {
        fit
    };
    let size = picture.plan * zoom;
    let corner = ((room.center() - size / 2.0).to_vec2() * dense).round() / dense;
    let place = Rect::from_min_size(corner.to_pos2(), size);
    let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    ui.painter()
        .image(picture.texture.id(), place, whole, Color32::WHITE);
    let line = Stroke::new(1.0, palette.outline);
    ui.painter().rect_stroke(place, 0, line, StrokeKind::Outside);
}

/// À la place de la feuille : elle n'a pas pu se dessiner.
fn lost(ui: &Ui, palette: &Palette, room: Rect) {
    let text = texts::LOST_SHEET.to_owned();
    let galley = ui
        .painter()
        .layout(text, regular(TEXT), palette.ink, room.width());
    let place = Rect::from_center_size(room.center(), galley.size());
    ui.painter().galley(place.min, galley, palette.ink);
}

/// La largeur d'un nom devant ce qu'il règle, avec ce qui les sépare.
fn named_width(ui: &Ui, text: &str) -> f32 {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), strong(TEXT), Color32::PLACEHOLDER);
    galley.size().x.ceil() + 9.0
}

/// Un nom devant ce qu'il règle. Rend où cela commence.
pub(super) fn named(ui: &Ui, palette: &Palette, text: &str, at: egui::Pos2) -> f32 {
    let width = named_width(ui, text);
    written(ui, text, strong(TEXT), palette.ink, at, vec2(width, SMALL_HEIGHT));
    at.x + width
}

/// Ce texte, coupé à cette largeur.
fn shorten(ui: &Ui, text: &str, width: f32) -> String {
    let mut job =
        egui::text::LayoutJob::simple_singleline(text.to_owned(), regular(TEXT), Color32::PLACEHOLDER);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width);
    let galley = ui.painter().layout_job(job);
    if !galley.elided {
        return text.to_owned();
    }
    let kept = galley.rows.first().map_or(0, |row| row.glyphs.len());
    let kept: String = text.chars().take(kept.saturating_sub(1)).collect();
    format!("{}…", kept.trim_end())
}

/// Un avis : sa phrase, et ce que l'on peut y faire. Rend ce que l'on vient de presser.
fn said(ui: &mut Ui, palette: &Palette, notice: &Notice) -> Option<Remedy> {
    let button = notice.remedy.map(|remedy| {
        let button = Button::text(texts::remedy(remedy), Look::Framed).small();
        (remedy, button.needs(ui), button)
    });
    let whole = ui.available_width();
    let beside = button.as_ref().map_or(0.0, |(_, width, _)| width + PAD);
    let left = PAD + 17.0 + 9.0;
    let galley = ui.painter().layout(
        notice.text.clone(),
        regular(TEXT),
        palette.ink,
        whole - left - beside - PAD,
    );
    let height = NOTICE.max(galley.size().y + 20.0);
    let (rect, label) = ui.allocate_exact_size(vec2(whole, height), Sense::hover());
    label.widget_info(|| WidgetInfo::labeled(Role::Label, true, &notice.text));
    clip_node(ui, &label);
    let (edge, glyph, tint) = if notice.warns {
        (palette.warning, Glyph::Warning, palette.warning)
    } else {
        (palette.border, Glyph::Info, palette.ink)
    };
    let line = Stroke::new(1.0, edge);
    ui.painter()
        .rect(rect, RADIUS_TOUCH, palette.surface, line, StrokeKind::Inside);
    let middle = rect.center().y;
    glyph.paint_in(ui.painter(), pos2(rect.left() + PAD + 8.5, middle), 17.0, tint);
    let at = pos2(rect.left() + left, middle - galley.size().y / 2.0);
    ui.painter().galley(at, galley, palette.ink);
    let (remedy, width, button) = button?;
    let corner = pos2(rect.right() - 7.0 - width, middle - SMALL_HEIGHT / 2.0);
    let place = Rect::from_min_size(corner, vec2(width, SMALL_HEIGHT));
    let mut own = ui.new_child(UiBuilder::new().max_rect(place));
    let button = button.show(&mut own, palette);
    clip_node(ui, &button);
    into_view(&button);
    button.clicked().then_some(remedy)
}

/// Toutes les pages, puis chacune. Vrai si l'une vient de changer.
fn list(
    ui: &mut Ui,
    palette: &Palette,
    pages: &[PageLine],
    apart: &mut BTreeSet<usize>,
    is_new: bool,
) -> bool {
    ui.set_width(PAGES.1);
    let chosen = pages.len() - apart.len();
    let state = if apart.is_empty() {
        Toggled::True
    } else {
        Toggled::Mixed
    };
    let all = texts::all_pages(pages.len());
    let first = tick(ui, palette, (&all, ""), state);
    if is_new {
        first.request_focus();
    }
    let before = apart.clone();
    if first.clicked() {
        if apart.is_empty() {
            // Tout décocher ne laisserait rien : la première reste.
            apart.extend(1..pages.len());
        } else {
            apart.clear();
        }
    }
    menu_rule(ui, palette, PAGES.1);
    scroll_style(ui, palette, 6.0);
    let area = ScrollArea::vertical()
        .max_height(LINE.1)
        .auto_shrink([false, true]);
    let shown = area.show(ui, |ui| {
        for (rank, page) in pages.iter().enumerate() {
            let is_on = !apart.contains(&rank);
            let line = tick(
                ui,
                palette,
                (&page.name, &texts::devices(page.devices)),
                is_on.into(),
            );
            let is_last = is_on && chosen == 1;
            if is_last {
                ui.ctx().accesskit_node_builder(line.id, |node| {
                    node.set_description(texts::LAST_PAGE.to_owned())
                });
            }
            if line.clicked() {
                if !is_on {
                    apart.remove(&rank);
                } else if !is_last {
                    apart.insert(rank);
                }
            }
            if is_last {
                line.on_hover_text(texts::LAST_PAGE);
            }
        }
    });
    scroll_edge(ui, palette, &shown);
    *apart != before
}

/// Une ligne à cocher : son nom, et ce qui se dit à droite.
fn tick(ui: &mut Ui, palette: &Palette, (name, note): (&str, &str), state: Toggled) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), LINE.0), Sense::click());
    let is_on = state != Toggled::False;
    let spoken = if note.is_empty() {
        name.to_owned()
    } else {
        texts::page_aloud(name, note)
    };
    response.widget_info(|| WidgetInfo::selected(Role::MenuItemCheckBox, true, is_on, &spoken));
    ui.ctx()
        .accesskit_node_builder(response.id, |node| node.set_toggled(state));
    clip_node(ui, &response);
    into_view(&response);
    let is_lit = response.hovered() || response.has_focus();
    let (ink, second) = if is_lit {
        ui.painter().rect_filled(rect, RADIUS_TOUCH, palette.active);
        (palette.on_active, palette.on_active)
    } else {
        (palette.ink, palette.second)
    };
    let middle = rect.center().y;
    let square = Rect::from_center_size(
        pos2(rect.left() + CHECK.1 + CHECK.0 / 2.0, middle),
        Vec2::splat(CHECK.0),
    );
    // Sur une ligne choisie, le fond a changé : la case prend l'encre de la ligne.
    let (mark, field) = if is_lit {
        (palette.active, palette.active)
    } else {
        (palette.on_ink, palette.field)
    };
    let fill = if is_on { ink } else { field };
    let line = Stroke::new(1.0, ink);
    ui.painter()
        .rect(square, RADIUS_TOUCH, fill, line, StrokeKind::Inside);
    match state {
        Toggled::True => Glyph::Check.paint_in(ui.painter(), square.center(), CHECK.0 - 2.0, mark),
        Toggled::Mixed => {
            let bar = Rect::from_center_size(square.center(), vec2(8.0, 2.0));
            _ = ui.painter().rect_filled(bar, 0, mark);
        }
        Toggled::False => {}
    }
    let note = ui
        .painter()
        .layout_no_wrap(note.to_owned(), regular(SMALL), second);
    let right = rect.right() - 10.0 - note.size().x;
    let left = square.right() + CHECK.2;
    let room = vec2(right - 8.0 - left, rect.height());
    written(ui, name, regular(TEXT), ink, pos2(left, rect.top()), room);
    let at = pos2(right, middle - note.size().y / 2.0);
    ui.painter().galley(at, note, second);
    focus_ring(ui, &response, rect.shrink(1.0), palette);
    response
}

/// Plus large que la moyenne des fenêtres, la partie droite montre une grande feuille.
const _: () = assert!(SIZE[1].0 - 2.0 * crate::asking::MARGIN - SIZE[1].1 - SIZE[1].2 >= ABREAST);
