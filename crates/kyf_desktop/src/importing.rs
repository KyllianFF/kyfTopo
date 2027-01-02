//! Importer un schéma de kyfRev, de draw.io ou de Visio (planche 3B) : choisir le fichier, le lire, voir le compte rendu, puis garder.
//!
//! La lecture se fait sur son fil, et n'est montrée que si elle dure. Rien n'est posé avant « Garder ».

use crate::asking::{self, heading, own_list, write};
use crate::canvas::miniature::Miniatures;
use crate::canvas::viewer::{Viewer, place};
use crate::drawings::Drawings;
use crate::theme::{Palette, RADIUS_TOUCH, SMALL, TEXT, regular, strong};
use crate::widgets::{
    Button, Glyph, Line, Look, SMALL_HEIGHT, announce, clip_node, focus_ring, scroll_edge, scroll_style,
};
use eframe::egui::{
    self, Align2, Color32, Context, Popup, Rect, Response, ScrollArea, Sense, Shape, Stroke, StrokeKind, Ui,
    WidgetInfo, accesskit::Role, pos2, vec2,
};
use kyf_app::catalog::{self, GENERIC};
use kyf_app::file_texts::Clock;
use kyf_app::import::{self, Draft, Kept, Making, Program, Reading, Refused, Seen, Source, Stop, texts};
use kyf_app::session::{Insets, Session};
use std::collections::{HashSet, VecDeque};
use std::path::PathBuf;
use std::time::Duration;

/// Une lecture plus courte ne se montre pas.
const SHOWN_AFTER: Duration = Duration::from_millis(500);
/// Largeur, au plus : le choix du fichier et la lecture, puis le compte rendu.
const WIDTH: (f32, f32) = (456.0, 644.0);
/// Ce que le compte rendu laisse au-dessus et en dessous de lui.
const AROUND: f32 = 22.0;
/// Sous cette largeur de fenêtre, le compte rendu prend toute la place.
const NARROW: f32 = 560.0;
/// L'aperçu d'une page parmi d'autres.
const PICTURE: egui::Vec2 = vec2(104.0, 64.0);
/// Hauteur de l'aperçu d'une page seule, en fenêtre étroite ou basse, puis ailleurs.
const PREVIEW: (f32, f32) = (110.0, 170.0);
/// Marge d'une ligne.
const PAD: egui::Vec2 = vec2(12.0, 8.0);
/// Côté du dessin d'un type.
const ICON: f32 = 24.0;
/// En dessous de ce zoom, les noms d'une page montrée en entier se lisent mal.
const READABLE: f64 = 0.6;
/// Largeur du bouton d'un type.
const KINDS: f32 = 200.0;
/// Retrait des phrases, sous le dessin de leur titre.
const INDENT: f32 = 26.0;

/// Ce qui est à l'écran, ou va l'être.
enum Step {
    /// Choisir ou déposer un fichier.
    Choosing,
    /// La lecture dure.
    Reading(PathBuf),
    /// Le compte rendu.
    Report(Box<Draft>),
    /// Le schéma des pages cochées se refait, et cela dure. Le compte rendu attend, pour qui arrête.
    Making(Box<Draft>),
    /// Ce dessin ne s'importe pas.
    Refused(PathBuf, Box<Refused>),
}

/// Ce que l'écran demande à la fenêtre.
pub enum Answer {
    /// Ouvrir la fenêtre de Windows qui choisit un dessin.
    Choose,
    /// Poser ces schémas.
    Keep(Kept),
    /// La lecture est arrêtée, et ce nombre d'autres dessins avec elle.
    Stopped(usize),
}

/// L'import en cours.
pub struct Importing {
    source: Source,
    /// Les dessins à lire ensuite, l'un après l'autre.
    waiting: VecDeque<PathBuf>,
    /// La lecture, et l'heure où elle a commencé.
    reading: Option<(Reading, Duration)>,
    /// Le schéma des pages cochées qui se refait, et l'heure où cela a commencé. Le compte rendu reste à l'écran, et ne répond plus.
    making: Option<(Making, Duration)>,
    /// L'heure de la dernière image.
    now: Duration,
    step: Option<Step>,
    /// Ce qui attend de ne gêner personne.
    next: Option<Step>,
    /// Une étape de plus à chaque fois : le clavier y va alors.
    number: u64,
    /// La liste des types ouverte à la dernière image, par le rang de sa forme.
    list: Option<(usize, u32)>,
    /// Ce que l'on regarde sur le plan, depuis le compte rendu.
    look: Option<Watch>,
    /// La ligne d'où l'on regardait : le clavier y revient.
    back: Option<Seen>,
    /// Le compte rendu défile jusqu'à ce qui n'est pas repris tel quel.
    goes: bool,
    viewer: Viewer,
    pictures: Miniatures,
    drawings: Drawings,
}

impl Default for Importing {
    fn default() -> Self {
        Self {
            source: import::disk(),
            waiting: VecDeque::new(),
            reading: None,
            making: None,
            now: Duration::ZERO,
            step: None,
            next: None,
            number: 0,
            list: None,
            look: None,
            back: None,
            goes: false,
            viewer: Viewer::default(),
            pictures: Miniatures::default(),
            drawings: Drawings::default(),
        }
    }
}

impl Importing {
    /// Lit autre chose que le disque, pour les essais.
    pub fn set_source(&mut self, source: Source) {
        self.source = source;
    }

    /// « Importer un schéma… » : la fenêtre qui fait choisir. Elle répond à un geste, et n'attend donc pas.
    pub fn begin(&mut self) {
        if self.step.is_none() {
            self.put(Step::Choosing);
        }
    }

    /// Des dessins à lire, l'un après l'autre.
    pub fn read(&mut self, paths: impl IntoIterator<Item = PathBuf>) {
        self.waiting.extend(paths);
    }

    /// Vrai si un dessin déposé est attendu ici.
    pub fn is_choosing(&self) -> bool {
        matches!(self.step, Some(Step::Choosing)) && self.reading.is_none()
    }

    /// Vrai si quelque chose est à l'écran.
    pub fn is_open(&self) -> bool {
        self.step.is_some()
    }

    /// Vrai si une étape attend son moment.
    pub fn waits(&self) -> bool {
        self.next.is_some()
    }

    /// Quelle étape est à l'écran.
    pub fn number(&self) -> u64 {
        self.number
    }

    fn put(&mut self, step: Step) {
        (self.step, self.list) = (Some(step), None);
        (self.look, self.back) = (None, None);
        self.number += 1;
    }

    /// Avance la lecture. À appeler à chaque image.
    pub fn tick(&mut self, ctx: &Context, now: Duration) {
        self.now = now;
        if let Some((reading, since)) = &self.reading {
            if let Some(answer) = reading.answer() {
                let path = reading.path().to_owned();
                self.reading = None;
                self.next = Some(match answer {
                    Ok(draft) => Step::Report(Box::new(draft)),
                    Err(refused) => Step::Refused(path, Box::new(refused)),
                });
                ctx.request_repaint();
            } else if !matches!(self.step, Some(Step::Reading(_))) && self.next.is_none() {
                let until = *since + SHOWN_AFTER;
                if now >= until {
                    self.next = Some(Step::Reading(reading.path().to_owned()));
                } else {
                    ctx.request_repaint_after(until - now);
                }
            }
        }
        if let Some((_, since)) = &self.making
            && matches!(self.step, Some(Step::Report(_)))
        {
            let until = *since + SHOWN_AFTER;
            if now < until {
                ctx.request_repaint_after(until - now);
            } else if let Some(Step::Report(draft)) = self.step.take() {
                self.put(Step::Making(draft));
            }
        }
        let is_free = matches!(self.step, None | Some(Step::Choosing));
        if is_free
            && self.reading.is_none()
            && self.next.is_none()
            && let Some(path) = self.waiting.pop_front()
        {
            let wake = ctx.clone();
            let source = Source::clone(&self.source);
            let reading = Reading::start(path, source, move || wake.request_repaint());
            self.reading = Some((reading, now));
            ctx.request_repaint_after(SHOWN_AFTER);
        }
    }

    /// Montre ce qui attend, si c'est le moment. Vrai si quelque chose vient d'arriver.
    pub fn turn(&mut self, is_free: bool) -> bool {
        let Some(next) = self.next.take_if(|_| is_free) else {
            return false;
        };
        self.put(next);
        true
    }

    /// Renonce au dessin en cours. Le suivant, s'il y en a un, se lit.
    fn drop_one(&mut self) {
        (self.reading, self.next, self.step) = (None, None, None);
        self.making = None;
    }

    /// Renonce à tout ce qui était demandé.
    fn stop(&mut self) -> Option<Answer> {
        let others = std::mem::take(&mut self.waiting).len();
        self.drop_one();
        (others > 0).then_some(Answer::Stopped(others))
    }

    /// Le schéma refait, s'il l'est : il se pose. Refusé, il le dit.
    fn made(&mut self) -> Option<Answer> {
        let answer = self.making.as_ref()?.0.answer()?;
        let step = self.step.take();
        self.drop_one();
        let Some(Step::Report(draft) | Step::Making(draft)) = step else {
            return None;
        };
        match answer {
            Ok(kept) => Some(Answer::Keep(kept)),
            Err(refused) => {
                self.put(Step::Refused(draft.path().to_owned(), Box::new(refused)));
                None
            }
        }
    }

    /// Montre l'étape.
    pub fn show(&mut self, ui: &Ui, palette: &Palette, clock: Clock<'_>, is_new: bool) -> Option<Answer> {
        if let Some(answer) = self.made() {
            return Some(answer);
        }
        match self.step.as_mut()? {
            Step::Choosing => {
                let is_busy = self.reading.is_some() || !self.waiting.is_empty() || self.next.is_some();
                let (pressed, gives_up) = choose(ui, palette, is_busy, is_new);
                if gives_up {
                    return self.stop();
                }
                pressed.then_some(Answer::Choose)
            }
            Step::Reading(path) => {
                let reading = self.reading.as_ref().map(|(reading, _)| reading);
                let progress = reading.and_then(Reading::progress);
                let progress = progress.as_ref();
                let wait = Wait {
                    title: texts::reading(path),
                    page: Some(texts::page(progress)),
                    done: progress.map_or(0.0, |now| {
                        now.page.saturating_sub(1) as f32 / now.pages.max(1) as f32
                    }),
                    so_far: texts::so_far(progress),
                };
                if !wait.show(ui, palette, is_new) {
                    return None;
                }
                self.stop()
            }
            Step::Making(draft) => {
                let wait = Wait {
                    title: texts::making(draft.path()),
                    page: None,
                    done: 0.0,
                    so_far: texts::MAKING.to_owned(),
                };
                if wait.show(ui, palette, is_new)
                    && let Some(Step::Making(draft)) = self.step.take()
                {
                    self.making = None;
                    self.put(Step::Report(draft));
                    ui.ctx().request_repaint();
                }
                None
            }
            Step::Report(draft) => {
                if let Some(look) = &mut self.look {
                    if look.show(ui, palette, draft, &mut self.viewer, is_new) {
                        self.back = Some(look.seen);
                        self.look = None;
                        ui.ctx().request_repaint();
                    }
                    return None;
                }
                let mut report = Report {
                    is_still: self.making.is_some(),
                    palette,
                    list: &mut self.list,
                    pictures: &mut self.pictures,
                    drawings: &mut self.drawings,
                    back: self.back.take(),
                    goes: &mut self.goes,
                    sees: None,
                };
                let keeps = report.show(ui, draft, is_new);
                if let Some((seen, line)) = report.sees {
                    self.look = Some(Watch::new(draft, seen, line));
                    ui.ctx().request_repaint();
                }
                // Un second clic sur « Garder » ne recommence rien ; « Annuler l'import » renonce encore.
                let keeps = keeps.filter(|keeps| !*keeps || self.making.is_none())?;
                if keeps && let Some(order) = draft.order() {
                    let wake = ui.ctx().clone();
                    let making = Making::start(order, move || wake.request_repaint());
                    self.making = Some((making, self.now));
                    ui.ctx().request_repaint_after(SHOWN_AFTER);
                    return None;
                }
                let Some(Step::Report(draft)) = self.step.take() else {
                    return None;
                };
                let path = draft.path().to_owned();
                self.drop_one();
                match keeps.then(|| draft.finish())? {
                    Ok(kept) => Some(Answer::Keep(kept)),
                    Err(refused) => {
                        self.put(Step::Refused(path, Box::new(refused)));
                        None
                    }
                }
            }
            Step::Refused(path, refused) => {
                let Some(refusal) = texts::refusal(path, refused, clock) else {
                    self.drop_one();
                    return None;
                };
                let path = path.clone();
                match refuse(ui, palette, &refusal, is_new)? {
                    Pressed::Close => self.drop_one(),
                    Pressed::Retry => {
                        self.drop_one();
                        self.waiting.push_front(path);
                    }
                    Pressed::Other => {
                        self.drop_one();
                        self.put(Step::Choosing);
                        return Some(Answer::Choose);
                    }
                }
                None
            }
        }
    }
}

/// Des mots lus d'un seul tenant, sur la largeur qui reste.
pub fn say(ui: &mut Ui, text: &str, font: egui::FontId, color: Color32) -> Response {
    let galley = ui
        .painter()
        .layout(text.to_owned(), font, color, ui.available_width());
    let (rect, label) = ui.allocate_exact_size(galley.size(), Sense::hover());
    // Sans mots, sa place reste, mais il n'y a rien à lire.
    if !text.is_empty() {
        label.widget_info(|| WidgetInfo::labeled(Role::Label, true, text));
        clip_node(ui, &label);
    }
    ui.painter().galley(rect.min, galley, color);
    label
}

/// Des boutons à droite, le dernier au bord. Rend chacun.
pub fn at_right(ui: &mut Ui, palette: &Palette, buttons: Vec<Button<'_>>) -> Vec<Response> {
    let widths: Vec<f32> = buttons.iter().map(|button| button.needs(ui)).collect();
    let needs = widths.iter().sum::<f32>() + 8.0 * (widths.len().max(1) - 1) as f32;
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), SMALL_HEIGHT), Sense::hover());
    let mut left = rect.right() - needs;
    let all = buttons.into_iter().zip(widths);
    all.map(|(button, width)| {
        let place = Rect::from_min_size(pos2(left, rect.top()), vec2(width, SMALL_HEIGHT));
        left += width + 8.0;
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(place));
        button.show(&mut child, palette)
    })
    .collect()
}

/// Choisir ou déposer. Rend vrai si l'on veut la fenêtre de Windows, puis vrai si l'on renonce.
fn choose(ui: &Ui, palette: &Palette, is_busy: bool, is_new: bool) -> (bool, bool) {
    let (pressed, escaped) = asking::window(ui, palette, texts::TITLE, WIDTH.0, |ui| {
        heading(ui, palette, texts::TITLE, None);
        ui.add_space(-6.0);
        say(ui, texts::PROMISE, regular(SMALL), palette.second);
        let size = vec2(ui.available_width(), 184.0);
        let (frame, _) = ui.allocate_exact_size(size, Sense::hover());
        let painter = ui.painter();
        painter.rect_filled(frame, RADIUS_TOUCH, palette.field);
        let is_over = ui.input(|input| !input.raw.hovered_files.is_empty());
        let line = if is_over {
            Stroke::new(2.0, palette.focus)
        } else {
            Stroke::new(1.0, palette.border)
        };
        let corners = [
            frame.left_top(),
            frame.right_top(),
            frame.right_bottom(),
            frame.left_bottom(),
            frame.left_top(),
        ];
        painter.extend(Shape::dashed_line(&corners, line, 4.0, 3.0));
        let center = frame.center().x;
        Glyph::Take.paint_in(painter, pos2(center, frame.top() + 38.0), 30.0, palette.ink);
        let child = ui.new_child(egui::UiBuilder::new().max_rect(frame));
        let center_text = |text: &str, font, color, top: f32| {
            let galley = child.painter().layout_no_wrap(text.to_owned(), font, color);
            let place = Align2::CENTER_CENTER.anchor_size(pos2(center, frame.top() + top), galley.size());
            let label = child.interact(place, child.scope_id().with(text), Sense::hover());
            label.widget_info(|| WidgetInfo::labeled(Role::Label, true, text));
            child.painter().galley(place.min, galley, color);
        };
        center_text(texts::DROP, strong(TEXT + 1.0), palette.ink, 78.0);
        center_text(texts::OR, regular(SMALL), palette.second, 106.0);
        let button = Button::text(texts::CHOOSE, Look::Primary)
            .with(Glyph::Folder)
            .enabled(!is_busy);
        let place = vec2(button.needs(ui), crate::widgets::HEIGHT);
        let place = Align2::CENTER_CENTER.anchor_size(pos2(center, frame.top() + 144.0), place);
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(place));
        let pressed = button.show(&mut child, palette);
        if is_new {
            pressed.request_focus();
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
            for format in texts::FORMATS {
                chip(ui, palette, format);
            }
        });
        say(ui, texts::OLD, regular(SMALL), palette.second);
        let cancel = at_right(ui, palette, vec![Button::text("Annuler", Look::Framed).small()]);
        let gives_up = cancel.iter().any(Response::clicked);
        Some((pressed.clicked() && !is_busy, gives_up))
    });
    let (pressed, gives_up) = pressed.unwrap_or_default();
    (pressed, gives_up || escaped)
}

/// Un petit texte dans son cadre.
fn chip(ui: &mut Ui, palette: &Palette, text: &str) {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), regular(SMALL), palette.ink);
    let (rect, label) = ui.allocate_exact_size(galley.size() + vec2(14.0, 6.0), Sense::hover());
    label.widget_info(|| WidgetInfo::labeled(Role::Label, true, text));
    let line = Stroke::new(1.0, palette.border);
    ui.painter()
        .rect(rect, RADIUS_TOUCH, palette.field, line, StrokeKind::Inside);
    ui.painter()
        .galley(rect.min + vec2(7.0, 3.0), galley, palette.ink);
}

/// Ce que l'on attend.
struct Wait {
    title: String,
    /// La page en cours, s'il y en a une.
    page: Option<String>,
    /// La part faite.
    done: f32,
    so_far: String,
}

impl Wait {
    /// Vrai si on l'arrête.
    fn show(&self, ui: &Ui, palette: &Palette, is_new: bool) -> bool {
        let Self {
            title,
            page,
            done,
            so_far,
        } = self;
        let size = asking::Size {
            width: WIDTH.0,
            is_whole: false,
            stays: true,
        };
        let (stops, escaped) = asking::window_of(ui, palette, title, size, |ui| {
            heading(ui, palette, title, None);
            if let Some(page) = page {
                ui.add_space(-6.0);
                say(ui, page, regular(SMALL), palette.second);
            }
            // Entrée ne fait rien : le clavier est sur l'avancement, pas sur « Arrêter ».
            let size = vec2(ui.available_width(), 9.0);
            let (bar, node) = ui.allocate_exact_size(size, Sense::focusable_noninteractive());
            let under = page.as_ref().unwrap_or(so_far);
            node.widget_info(|| {
                WidgetInfo::labeled(Role::ProgressIndicator, true, format!("{title}. {under}"))
            });
            ui.ctx().accesskit_node_builder(node.id, |node| {
                node.set_numeric_value(f64::from(done * 100.0).round());
                node.set_min_numeric_value(0.0);
                node.set_max_numeric_value(100.0);
            });
            if is_new {
                node.request_focus();
            }
            let line = Stroke::new(1.0, palette.border);
            let painter = ui.painter();
            painter.rect(bar, RADIUS_TOUCH, palette.field, line, StrokeKind::Inside);
            // Un début se voit toujours : la première page peut être longue.
            let inside = bar.shrink(1.0);
            let full = inside.with_max_x(inside.left() + inside.width() * done.max(0.04));
            painter.rect_filled(full, 0, palette.ink);
            say(ui, so_far, regular(TEXT), palette.ink);
            let stop = at_right(ui, palette, vec![Button::text(texts::STOP, Look::Framed).small()]);
            Some(stop.iter().any(Response::clicked))
        });
        stops.unwrap_or_default() || escaped
    }
}

/// La réponse à un refus.
enum Pressed {
    Close,
    Retry,
    Other,
}

fn refuse(ui: &Ui, palette: &Palette, refusal: &texts::Refusal, is_new: bool) -> Option<Pressed> {
    let (pressed, escaped) = asking::window(ui, palette, &refusal.title, WIDTH.0, |ui| {
        heading(ui, palette, &refusal.title, Some(palette.warning));
        for text in &refusal.text {
            write(ui, text, palette.ink);
        }
        if !refusal.left.is_empty() {
            let room = (asking::room(ui.ctx()).height() - 220.0).max(100.0);
            ui.scope(|ui| {
                scroll_style(ui, palette, 6.0);
                let shown = ScrollArea::vertical().max_height(room).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 5.0;
                    part(ui, palette, Glyph::Minus, palette.ink, texts::LEFT);
                    for line in &refusal.left {
                        sentence(ui, palette, line, 0.0);
                    }
                });
                scroll_edge(ui, palette, &shown);
            });
        }
        ui.add_space(4.0);
        let again = if refusal.retries {
            ("Réessayer", Pressed::Retry)
        } else {
            ("Choisir un autre fichier…", Pressed::Other)
        };
        let buttons = vec![
            Button::text("Fermer", Look::Framed).small(),
            Button::text(again.0, Look::Primary).small(),
        ];
        let all = at_right(ui, palette, buttons);
        if is_new && let Some(main) = all.last() {
            main.request_focus();
        }
        match all.iter().position(Response::clicked) {
            Some(0) => Some(Pressed::Close),
            Some(_) => Some(again.1),
            None => None,
        }
    });
    pressed.or(escaped.then_some(Pressed::Close))
}

/// Le titre d'une partie, derrière son dessin.
fn part(ui: &mut Ui, palette: &Palette, glyph: Glyph, tint: Color32, text: &str) -> Rect {
    let room = ui.available_width() - INDENT;
    let galley = ui
        .painter()
        .layout(text.to_owned(), strong(TEXT), palette.ink, room);
    let size = vec2(INDENT + galley.size().x, galley.size().y);
    let (rect, label) = ui.allocate_exact_size(size, Sense::hover());
    label.widget_info(|| WidgetInfo::labeled(Role::Heading, true, text));
    clip_node(ui, &label);
    let middle = rect.top() + galley.rows.first().map_or(0.0, |row| row.height()) / 2.0;
    glyph.paint_in(ui.painter(), pos2(rect.left() + 8.0, middle), 17.0, tint);
    ui.painter()
        .galley(rect.min + vec2(INDENT, 0.0), galley, palette.ink);
    rect.with_max_x(rect.left() + ui.available_width())
}

/// Une phrase en retrait, qui laisse cette place à sa droite. Rend sa première ligne.
fn sentence(ui: &mut Ui, palette: &Palette, text: &str, beside: f32) -> Rect {
    let whole = ui.available_width();
    let room = whole - INDENT - beside;
    let galley = ui
        .painter()
        .layout(text.to_owned(), regular(TEXT), palette.ink, room);
    let (rect, label) = ui.allocate_exact_size(vec2(whole, galley.size().y), Sense::hover());
    label.widget_info(|| WidgetInfo::labeled(Role::Label, true, text));
    clip_node(ui, &label);
    let first = galley.rows.first().map_or(0.0, |row| row.height());
    ui.painter()
        .galley(rect.min + vec2(INDENT, 0.0), galley, palette.ink);
    rect.with_max_y(rect.top() + first)
}

/// Un lien souligné, au bord droit de cette ligne. `spoken` : son nom, qui dit de quoi il parle.
fn link(ui: &Ui, palette: &Palette, row: Rect, text: &str, spoken: &str) -> Response {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), regular(TEXT), palette.ink);
    let place = Align2::RIGHT_CENTER.anchor_size(row.right_center(), galley.size());
    let response = ui.interact(place, ui.scope_id().with(spoken), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Link, true, spoken));
    clip_node(ui, &response);
    into_view(&response);
    let width = if response.hovered() { 2.0 } else { 1.0 };
    let under = Stroke::new(width, palette.ink);
    ui.painter().hline(place.x_range(), place.bottom() - 1.0, under);
    ui.painter().galley(place.min, galley, palette.ink);
    focus_ring(ui, &response, place.expand2(vec2(2.0, 0.0)), palette);
    response
}

/// Des objets regardés sur le plan avant de garder (planche 3B, repère 4). Le plan ne se modifie pas.
struct Watch {
    seen: Seen,
    /// La phrase du compte rendu, s'il s'agit d'une raison.
    line: Option<String>,
    stops: Vec<Stop>,
    at: usize,
    /// Celui que la vue montre, et son nom.
    shown: Option<(usize, String)>,
    /// Les objets entourés de sa page.
    marks: HashSet<String>,
    /// Vrai si toute la page se voit.
    is_whole: bool,
    is_new: bool,
}

impl Watch {
    fn new(draft: &Draft, seen: Seen, line: Option<String>) -> Self {
        Self {
            seen,
            line,
            stops: draft.stops(seen),
            at: 0,
            shown: None,
            marks: HashSet::new(),
            is_whole: false,
            is_new: true,
        }
    }

    /// Montre toute la page de l'objet, ou l'amène au centre à 100 %.
    fn reach(&mut self, draft: &mut Draft, size: egui::Vec2) {
        let Some(stop) = self.stops.get(self.at) else {
            return;
        };
        let before = self.shown.take().and_then(|(at, _)| self.stops.get(at));
        let is_same = before.is_some_and(|before| before.page == stop.page);
        let name = draft.name(stop);
        let Some(session) = draft.session_mut(stop.page) else {
            return;
        };
        let insets = Insets {
            left: 16.0,
            right: 16.0,
            top: 16.0,
            bottom: 16.0,
        };
        session.reframe(f64::from(size.x), f64::from(size.y), insets, false);
        // Toute la page, si elle reste lisible ainsi : rien ne bouge alors d'un objet à l'autre.
        if !is_same {
            session.fit(insets);
            self.is_whole = session.view().zoom >= READABLE;
            if !self.is_whole {
                session.zoom_reset();
            }
            let here = self.stops.iter().filter(|one| one.page == stop.page);
            self.marks = here.map(|one| one.id.as_str().to_owned()).collect();
        }
        if !self.is_whole
            && let Some(mark) = place(session, &stop.id)
        {
            let at = session.view().to_screen(mark.center());
            let center = size / 2.0;
            session.pan_by(f64::from(center.x) - at.x, f64::from(center.y) - at.y);
        }
        self.shown = Some((self.at, name));
    }

    /// Montre le plan. Vrai si l'on revient au compte rendu.
    fn show(
        &mut self,
        ui: &Ui,
        palette: &Palette,
        draft: &mut Draft,
        viewer: &mut Viewer,
        is_new: bool,
    ) -> bool {
        let Some(page) = self.stops.get(self.at).map(|stop| stop.page) else {
            return true;
        };
        let is_new = std::mem::take(&mut self.is_new) || is_new;
        let count = self.stops.len();
        // Les flèches vont d'un objet à l'autre, et non d'un bouton à l'autre.
        let [before, after] = ui.input_mut(|input| {
            [egui::Key::ArrowLeft, egui::Key::ArrowRight]
                .map(|key| input.count_and_consume_key(egui::Modifiers::NONE, key))
        });
        self.at = (self.at + after + count - before % count) % count;
        let name = draft.pages().get(page).map_or("", |page| &page.name).to_owned();
        let height = asking::room(ui.ctx()).height();
        let size = asking::Size {
            width: 0.0,
            is_whole: true,
            stays: true,
        };
        let (pressed, escaped) = asking::window_of(ui, palette, &name, size, |ui| {
            let top = ui.next_widget_position();
            let whole = ui.available_width();
            let back = Button::text(texts::GO_BACK, Look::Framed).small();
            let needs = back.needs(ui);
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(
                pos2(top.x + whole - needs, top.y),
                vec2(needs, SMALL_HEIGHT),
            )));
            let back = back.show(&mut child, palette);
            let mut child = ui.new_child(
                egui::UiBuilder::new().max_rect(Rect::from_min_size(top, vec2(whole - needs - 16.0, 0.0))),
            );
            child.spacing_mut().item_spacing.y = 2.0;
            heading(&mut child, palette, &name, None);
            let circled = texts::circled(self.marks.len(), self.line.as_deref());
            say(&mut child, &circled, regular(SMALL), palette.second);
            let title = child.min_rect().height().max(SMALL_HEIGHT);
            ui.allocate_exact_size(vec2(whole, title), Sense::hover());
            let foot = SMALL_HEIGHT + 10.0;
            let room = height - 2.0 * asking::MARGIN - 2.0 - title - 10.0 - foot;
            // Il n'obéit qu'à la souris : le clavier ne s'y arrête pas.
            let (rect, plan) = ui.allocate_exact_size(vec2(whole, room.max(80.0)), Sense::DRAG);
            plan.widget_info(|| WidgetInfo::labeled(Role::Image, true, texts::PLAN));
            self.plan(ui, (rect, &plan), draft, viewer);
            painter_frame(ui, palette, rect);
            let (_, name) = self.shown.clone().unwrap_or_default();
            let said = texts::rank(&name, self.at, count);
            announce(ui, "objet regardé", rect.min, &said);
            let row = Rect::from_min_size(ui.next_widget_position(), vec2(whole, SMALL_HEIGHT));
            let [previous, next] = texts::AROUND.map(|text| Button::text(text, Look::Framed).small());
            let needs = previous.needs(ui) + next.needs(ui) + 24.0;
            let mut job = egui::text::LayoutJob::simple_singleline(said, strong(TEXT), palette.ink);
            let left = if count > 1 { needs } else { 0.0 };
            job.wrap = egui::text::TextWrapping::truncate_at_width(whole - left);
            let galley = ui.painter().layout_job(job);
            let at = Align2::LEFT_CENTER.anchor_size(row.left_center(), galley.size());
            ui.painter().galley(at.min, galley, palette.ink);
            let mut all = vec![back];
            if count > 1 {
                all.extend(at_right(ui, palette, vec![previous, next]));
            }
            let arrows = egui::EventFilter {
                horizontal_arrows: true,
                ..egui::EventFilter::default()
            };
            for one in &all {
                ui.memory_mut(|memory| memory.set_focus_lock_filter(one.id, arrows));
            }
            if is_new && let Some(back) = all.first() {
                back.request_focus();
            }
            all.iter().position(Response::clicked)
        });
        match pressed {
            Some(1) => self.at = (self.at + count - 1) % count,
            Some(2) => self.at = (self.at + 1) % count,
            _ => {}
        }
        let shown = self.shown.as_ref().map(|(at, _)| *at);
        if shown != Some(self.at) {
            ui.ctx().request_repaint();
        }
        pressed == Some(0) || escaped
    }

    /// Le plan : il se déplace et se rapproche, et rien d'autre.
    fn plan(&mut self, ui: &Ui, (rect, plan): (Rect, &Response), draft: &mut Draft, viewer: &mut Viewer) {
        let is_reached = self.shown.as_ref().is_some_and(|(at, _)| *at == self.at);
        let Some(page) = self.stops.get(self.at).map(|stop| stop.page) else {
            return;
        };
        let wanted = kyf_scene::Point::new(rect.width().into(), rect.height().into());
        let has_room = draft
            .session(page)
            .is_some_and(|session| session.size() == wanted);
        if !is_reached || !has_room {
            self.reach(draft, rect.size());
        }
        let Some(session) = draft.session_mut(page) else {
            return;
        };
        let by = plan.drag_delta();
        if by != egui::Vec2::ZERO {
            session.pan_by(by.x.into(), by.y.into());
        }
        if let Some(at) = plan.hover_pos() {
            let turned = ui.input(|input| input.smooth_scroll_delta().y);
            if turned != 0.0 {
                let at = at - rect.min;
                let anchor = kyf_scene::Point::new(at.x.into(), at.y.into());
                session.zoom_by(f64::from(turned / 200.0).exp(), anchor);
            }
        }
        let now = self.stops.get(self.at).map(|stop| &stop.id);
        viewer.paint(ui, rect, session, &self.marks, now);
    }
}

/// Le bord du plan.
fn painter_frame(ui: &Ui, palette: &Palette, rect: Rect) {
    let line = Stroke::new(1.0, palette.border);
    ui.painter().rect_stroke(rect, 0, line, StrokeKind::Inside);
}

/// De quoi peindre le compte rendu.
struct Report<'a> {
    /// Vrai si l'on vient de garder : ce que l'on coche ou choisit n'y changerait plus rien.
    is_still: bool,
    palette: &'a Palette,
    list: &'a mut Option<(usize, u32)>,
    pictures: &'a mut Miniatures,
    drawings: &'a mut Drawings,
    /// La ligne qui reprend le clavier.
    back: Option<Seen>,
    /// Vrai si l'on vient de demander ce qui n'est pas repris tel quel : le compte rendu y défile.
    goes: &'a mut bool,
    /// Ce que l'on vient de demander à voir, et la phrase dont il s'agit.
    sees: Option<(Seen, Option<String>)>,
}

impl Report<'_> {
    /// Rend vrai pour « Garder », faux pour « Annuler l'import ».
    fn show(&mut self, ui: &Ui, draft: &mut Draft, is_new: bool) -> Option<bool> {
        let palette = self.palette;
        let screen = asking::room(ui.ctx());
        let is_narrow = screen.width() < NARROW;
        self.pictures.begin(ui.ctx());
        let density = f64::from(ui.ctx().pixels_per_point());
        self.drawings.begin([f64::from(ICON) * density; 3], false);
        let height = if is_narrow {
            screen.height()
        } else {
            screen.height() - 2.0 * AROUND
        };
        let size = asking::Size {
            width: WIDTH.1,
            is_whole: is_narrow,
            stays: true,
        };
        let (pressed, escaped) = asking::window_of(ui, palette, texts::REPORT, size, |ui| {
            let top = ui.next_widget_position().y;
            heading(ui, palette, texts::REPORT, None);
            ui.add_space(-6.0);
            say(ui, &texts::origin(draft), regular(SMALL), palette.second);
            let could_keep = draft.count() > 0;
            let title = ui.next_widget_position().y - top;
            let foot = SMALL_HEIGHT + 14.0;
            let room = (height - 2.0 * asking::MARGIN - 2.0 - title - foot).max(80.0);
            ui.scope(|ui| {
                scroll_style(ui, palette, 6.0);
                let shown = ScrollArea::vertical()
                    .max_height(room)
                    .min_scrolled_height(room.min(80.0))
                    .auto_shrink([false, !is_narrow])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 6.0;
                        self.content(ui, draft, is_narrow, is_new);
                    });
                scroll_edge(ui, palette, &shown);
            });
            ui.add_space(4.0);
            let can_keep = draft.count() > 0;
            if !can_keep {
                let rect = Rect::from_min_size(
                    ui.next_widget_position(),
                    vec2(ui.available_width(), SMALL_HEIGHT),
                );
                let text =
                    ui.painter()
                        .layout_no_wrap(texts::NO_PAGE.to_owned(), regular(SMALL), palette.second);
                // En fenêtre étroite, les boutons n'en laissent pas la place : la bulle du bouton le dit.
                if text.size().x + 250.0 < rect.width() {
                    let at = pos2(rect.left(), rect.center().y - text.size().y / 2.0);
                    let node = ui.interact(
                        Rect::from_min_size(at, text.size()),
                        ui.scope_id().with("aucune page"),
                        Sense::hover(),
                    );
                    node.widget_info(|| WidgetInfo::labeled(Role::Label, true, texts::NO_PAGE));
                    ui.painter().galley(at, text, palette.second);
                }
            }
            if is_narrow
                && can_keep
                && let Some(apart) = texts::apart(draft)
            {
                let row = Rect::from_min_size(
                    ui.next_widget_position(),
                    vec2(ui.available_width(), SMALL_HEIGHT),
                );
                let text = ui
                    .painter()
                    .layout_no_wrap(apart.clone(), regular(TEXT), palette.ink);
                // Trop de choses : les boutons passent avant.
                if text.size().x + 210.0 < row.width()
                    && link(
                        ui,
                        palette,
                        row.with_max_x(row.left() + text.size().x),
                        &apart,
                        &apart,
                    )
                    .clicked()
                {
                    *self.goes = true;
                    ui.ctx().request_repaint();
                }
            }
            let mut keep = Button::text(texts::KEEP, Look::Primary).small().enabled(can_keep);
            if !can_keep {
                keep = keep.tip(texts::NO_PAGE);
            }
            let give_up = Button::text(texts::GIVE_UP, Look::Framed).small();
            let all = at_right(ui, palette, vec![give_up, keep]);
            // Le clavier ne va pas de lui-même sur un bouton grisé : « Tout cocher » le prend, voir [`Self::pages`].
            if is_new
                && can_keep
                && let Some(main) = all.last()
            {
                main.request_focus();
            }
            // Il vient d'être grisé sous le clavier : la question le reprend, et le donne à « Tout cocher ».
            if could_keep
                && !can_keep
                && let Some(main) = all.last()
            {
                main.surrender_focus();
            }
            match all.iter().position(Response::clicked) {
                Some(0) => Some(false),
                Some(_) if can_keep => Some(true),
                _ => None,
            }
        });
        if self.drawings.late() {
            ui.ctx().request_repaint();
        }
        pressed.or(escaped.then_some(false))
    }

    fn content(&mut self, ui: &mut Ui, draft: &mut Draft, is_narrow: bool, is_new: bool) {
        let palette = self.palette;
        self.pages(ui, draft, is_narrow, is_new);
        ui.add_space(6.0);
        part(ui, palette, Glyph::Check, palette.ink, texts::TAKEN);
        sentence(ui, palette, &texts::taken(draft), 0.0);
        self.drawings.learn(draft.shapes().iter().map(|shape| shape.kind));
        if !draft.shapes().is_empty() {
            ui.add_space(6.0);
            let title = texts::to_choose(draft.shapes());
            let row = part(ui, palette, Glyph::Question, palette.ink, &title);
            // Trop étroit : le lien passe dessous, comme sur la planche.
            let row = if is_narrow {
                let size = vec2(ui.available_width(), 18.0);
                let (row, _) = ui.allocate_exact_size(size, Sense::hover());
                let needs =
                    ui.painter()
                        .layout_no_wrap(texts::SEE_ALL.to_owned(), regular(TEXT), palette.ink);
                row.with_max_x(row.left() + INDENT + needs.size().x)
            } else {
                row
            };
            self.see(ui, row, texts::SEE_ALL, Seen::Shapes, None);
            self.shapes(ui, draft, is_narrow);
        }
        let mut goes = std::mem::take(self.goes);
        for (all, glyph, tint, title) in [
            (
                draft.approximate(),
                Glyph::Warning,
                palette.warning,
                texts::APPROXIMATE,
            ),
            (draft.left(), Glyph::Minus, palette.ink, texts::LEFT),
        ] {
            if all.is_empty() {
                continue;
            }
            ui.add_space(6.0);
            let row = part(ui, palette, glyph, tint, title);
            if std::mem::take(&mut goes) {
                ui.scroll_to_rect(row, Some(egui::Align::TOP));
            }
            for line in all {
                let beside = if line.is_shown { 50.0 } else { 0.0 };
                let row = sentence(ui, palette, &line.text, beside);
                if line.is_shown {
                    let seen = Seen::Reason(line.reason);
                    self.see(ui, row, texts::SEE, seen, Some(&line.text));
                }
            }
        }
    }

    /// Le lien qui montre des objets sur le plan.
    fn see(&mut self, ui: &Ui, row: Rect, text: &str, seen: Seen, line: Option<&str>) {
        let spoken = line.map_or_else(|| text.to_owned(), |line| format!("{text}\u{a0}: {line}"));
        let response = link(ui, self.palette, row, text, &spoken);
        if self.back == Some(seen) {
            response.request_focus();
        }
        if response.clicked() && !self.is_still {
            self.sees = Some((seen, line.map(str::to_owned)));
        }
    }

    /// Les pages, à cocher s'il y en a plusieurs.
    fn pages(&mut self, ui: &mut Ui, draft: &mut Draft, is_narrow: bool, is_new: bool) {
        let palette = self.palette;
        if let [page] = draft.pages() {
            let is_low = is_narrow || asking::room(ui.ctx()).height() < 700.0;
            let height = if is_low { PREVIEW.0 } else { PREVIEW.1 };
            let (rect, node) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
            let spoken = format!("Aperçu. {}", texts::holds(page));
            node.widget_info(|| WidgetInfo::labeled(Role::Image, true, &spoken));
            clip_node(ui, &node);
            if ui.is_rect_visible(rect) {
                self.picture(ui.painter(), rect, draft.session(0));
                let line = Stroke::new(1.0, palette.border);
                ui.painter().rect_stroke(rect, 0, line, StrokeKind::Inside);
            }
            return;
        }
        say(ui, texts::PAGES, regular(TEXT), palette.ink);
        if draft.can_keep_more() {
            let all = Button::text(texts::KEEP_ALL, Look::Framed).small();
            let all = all.show(ui, palette);
            into_view(&all);
            if is_new && draft.count() == 0 {
                all.request_focus();
            }
            if all.clicked() && !self.is_still {
                draft.keep_all();
            }
        }
        let mut ticked = None;
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for (rank, page) in draft.pages().iter().enumerate() {
                if self.page(ui, page, draft.session(rank), rank, is_narrow) {
                    ticked = Some((rank, !page.is_kept()));
                }
            }
        });
        if let Some((rank, is_kept)) = ticked.filter(|_| !self.is_still) {
            draft.keep(rank, is_kept);
        }
    }

    /// Une page : sa case, son aperçu, son nom et ses comptes. Vrai si l'on vient de la cocher ou de la décocher.
    fn page(
        &mut self,
        ui: &mut Ui,
        page: &import::Page,
        session: Option<&Session>,
        rank: usize,
        is_narrow: bool,
    ) -> bool {
        let palette = self.palette;
        let picture = if is_narrow { PICTURE * 0.75 } else { PICTURE };
        let size = vec2(ui.available_width(), picture.y + 2.0 * PAD.y);
        // Un nom à elle : le clavier y reste quand « Tout cocher » apparaît au-dessus.
        let (_, rect) = ui.allocate_space(size);
        let response = ui.interact(rect, ui.scope_id().with(("page", rank)), Sense::click());
        let holds = texts::holds(page);
        let spoken = format!("{}, {holds}", page.name);
        response.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, page.is_kept(), &spoken));
        clip_node(ui, &response);
        into_view(&response);
        if !ui.is_rect_visible(rect) {
            return false;
        }
        let painter = ui.painter().clone();
        // Une seule bordure entre deux lignes.
        let frame = if rank == 0 {
            rect
        } else {
            rect.with_min_y(rect.top() - 1.0)
        };
        let border = Stroke::new(1.0, palette.border);
        painter.rect(frame, 0, palette.field, border, StrokeKind::Inside);
        let middle = rect.center().y;
        let square = Rect::from_center_size(pos2(rect.left() + PAD.x + 9.0, middle), vec2(18.0, 18.0));
        let edge = Stroke::new(if response.hovered() { 2.0 } else { 1.0 }, palette.ink);
        let fill = if page.is_kept() {
            palette.ink
        } else {
            palette.field
        };
        painter.rect(square, RADIUS_TOUCH, fill, edge, StrokeKind::Inside);
        if page.is_kept() {
            Glyph::Check.paint_in(&painter, square.center(), 16.0, palette.on_ink);
        }
        let corner = pos2(square.right() + PAD.x, middle - picture.y / 2.0);
        let place = Rect::from_min_size(corner, picture);
        self.picture(&painter, place, session);
        painter.rect_stroke(place, 0, Stroke::new(1.0, palette.rule), StrokeKind::Outside);
        let left = place.right() + PAD.x;
        let room = rect.right() - PAD.x - left;
        let lay = |text: &str, font, color| {
            let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
            job.wrap = egui::text::TextWrapping::truncate_at_width(room);
            painter.layout_job(job)
        };
        let name = lay(&page.name, strong(TEXT), palette.ink);
        let holds = lay(&holds, regular(SMALL), palette.second);
        let top = middle - (name.size().y + 2.0 + holds.size().y) / 2.0;
        let below = name.size().y + 2.0;
        painter.galley(pos2(left, top), name, palette.ink);
        painter.galley(pos2(left, top + below), holds, palette.second);
        focus_ring(ui, &response, rect.shrink(2.0), palette);
        response.clicked()
    }

    /// L'aperçu d'une page. Le fond du plan seul, si elle n'en a pas.
    fn picture(&mut self, painter: &egui::Painter, rect: Rect, session: Option<&Session>) {
        match session {
            Some(session) => self.pictures.paint(painter, rect, session),
            None => {
                let ground = crate::theme::color(self.palette.scene, kyf_scene::Token::Plan);
                painter.rect_filled(rect, 0, ground);
            }
        }
    }

    /// Les formes à confirmer : un tableau, ou l'une sous l'autre en fenêtre étroite.
    fn shapes(&mut self, ui: &mut Ui, draft: &mut Draft, is_narrow: bool) {
        let palette = self.palette;
        let mut chosen = None;
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            if !is_narrow {
                columns(ui, palette, draft.program());
            }
            let (shapes, height) = (draft.shapes(), shape_height(is_narrow));
            let (first, end) = seen_rows(ui, shapes.len(), height);
            ui.add_space(first as f32 * height);
            // Chaque forme garde son nom quand d'autres s'en vont : le clavier y reste.
            ui.skip_ahead_auto_ids(first);
            for (rank, shape) in shapes.iter().enumerate().take(end).skip(first) {
                let row = ui.push_id(rank, |ui| self.shape(ui, shape, rank, is_narrow));
                if let Some(kind) = row.inner {
                    chosen = Some((rank, kind));
                }
            }
            ui.add_space((shapes.len() - end) as f32 * height);
        });
        if let Some((rank, kind)) = chosen.filter(|_| !self.is_still) {
            draft.choose(rank, kind);
        }
    }

    fn shape(
        &mut self,
        ui: &mut Ui,
        shape: &import::Shape,
        rank: usize,
        is_narrow: bool,
    ) -> Option<&'static str> {
        let palette = self.palette;
        let size = vec2(ui.available_width(), shape_height(is_narrow));
        let (rect, node) = ui.allocate_exact_size(size, Sense::hover());
        let note = if shape.kind == shape.first && shape.first != GENERIC {
            texts::PROPOSED
        } else {
            ""
        };
        let cited = texts::cited(shape);
        let spoken = format!("{}. {} sur le plan. {cited}", shape.name, shape.count);
        node.widget_info(|| WidgetInfo::labeled(Role::Label, true, &spoken));
        clip_node(ui, &node);
        let painter = ui.painter().clone();
        painter.hline(rect.x_range(), rect.top(), Stroke::new(1.0, palette.rule));
        let places = Places::of(rect, is_narrow);
        let lay = |text: &str, font, color, room: f32| {
            let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
            job.wrap = egui::text::TextWrapping::truncate_at_width(room);
            painter.layout_job(job)
        };
        let (at, room) = places.name;
        let name = lay(&shape.name, strong(TEXT), palette.ink, room);
        let below = name.size().y + 1.0;
        let cited = lay(&cited, regular(SMALL), palette.second, room);
        let written = below + cited.size().y;
        painter.galley(pos2(at.x, at.y - written / 2.0), name, palette.ink);
        painter.galley(pos2(at.x, at.y - written / 2.0 + below), cited, palette.second);
        let number = if is_narrow {
            format!("{} sur le plan", shape.count)
        } else {
            shape.count.to_string()
        };
        let number = lay(&number, regular(TEXT), palette.ink, 120.0);
        let at = places.count;
        painter.galley(
            at - vec2(number.size().x, number.size().y / 2.0),
            number,
            palette.ink,
        );
        if ui.is_rect_visible(rect) {
            self.drawings.paint(&painter, shape.kind, places.icon, ICON);
        }
        if !note.is_empty() {
            let note = lay(note, regular(SMALL), palette.second, 80.0);
            painter.galley(places.note - vec2(0.0, note.size().y / 2.0), note, palette.second);
        }
        let kind = catalog::find_or_generic(shape.kind);
        let spoken = format!("{} devient\u{a0}: {}", shape.name, kind.name);
        let button = Button::text(&spoken, Look::Framed)
            .shows(kind.name)
            .small()
            .opens_list();
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(places.button));
        let response = button.width(places.button.width()).show(&mut child, palette);
        clip_node(ui, &response);
        into_view(&response);
        let since = self
            .list
            .filter(|(open, _)| *open == rank)
            .map_or(0, |(_, since)| since);
        let picked = kinds(&response, palette, shape.kind, places.button.width(), since);
        let is_open = Popup::is_id_open(ui.ctx(), Popup::default_response_id(&response));
        if is_open {
            *self.list = Some((rank, since.saturating_add(1)));
        } else if self.list.is_some_and(|(open, _)| open == rank) {
            // Choisie ou refermée au clavier, la liste le rend à son bouton.
            *self.list = None;
            response.request_focus();
        }
        picked
    }
}

/// La hauteur d'une forme à confirmer.
fn shape_height(is_narrow: bool) -> f32 {
    if is_narrow { 92.0 } else { 50.0 }
}

/// Au-delà de ce nombre de formes, seules celles que l'on voit se posent.
const ALL_POSED: usize = 100;
/// Combien se posent encore de chaque côté : le clavier y va, et la liste défile jusqu'à elles.
const BEYOND: usize = 3;

/// Les lignes à poser à partir d'ici : la première, et celle d'après la dernière.
fn seen_rows(ui: &Ui, count: usize, height: f32) -> (usize, usize) {
    if count <= ALL_POSED {
        return (0, count);
    }
    let (clip, top) = (ui.clip_rect(), ui.next_widget_position().y);
    // Un nombre négatif devient zéro.
    let row = |at: f32| ((at - top) / height) as usize;
    let first = row(clip.top()).saturating_sub(BEYOND).min(count);
    (first, (row(clip.bottom()) + 1 + BEYOND).clamp(first, count))
}

/// La place de chaque chose, pour une forme.
struct Places {
    /// Le nom : au milieu de sa hauteur, et la largeur permise.
    name: (egui::Pos2, f32),
    /// Le bord droit du compte.
    count: egui::Pos2,
    icon: egui::Pos2,
    button: Rect,
    note: egui::Pos2,
}

impl Places {
    fn of(rect: Rect, is_narrow: bool) -> Self {
        let row = |left: f32, right: f32, middle: f32| {
            Rect::from_x_y_ranges(
                left..=right,
                middle - SMALL_HEIGHT / 2.0..=middle + SMALL_HEIGHT / 2.0,
            )
        };
        if is_narrow {
            let (first, second) = (rect.top() + 24.0, rect.bottom() - SMALL_HEIGHT / 2.0 - 8.0);
            let button = row(rect.left() + ICON + 10.0, rect.right() - 76.0, second);
            return Self {
                name: (pos2(rect.left(), first), rect.width() - 110.0),
                count: pos2(rect.right(), first),
                icon: pos2(rect.left() + ICON / 2.0, second),
                button,
                note: pos2(button.right() + 10.0, second),
            };
        }
        let middle = rect.center().y;
        let button = row(rect.right() - KINDS - 80.0, rect.right() - 80.0, middle);
        let icon = button.left() - 8.0 - ICON / 2.0;
        let count = icon - ICON / 2.0 - 18.0;
        Self {
            name: (pos2(rect.left() + 8.0, middle), count - 60.0 - rect.left() - 8.0),
            count: pos2(count, middle),
            icon: pos2(icon, middle),
            button,
            note: pos2(button.right() + 14.0, middle),
        }
    }
}

/// Le haut du tableau des formes.
fn columns(ui: &mut Ui, palette: &Palette, program: Program) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::hover());
    let places = Places::of(rect, false);
    let [name, count, becomes] = texts::columns(program);
    let middle = rect.center().y;
    for (text, at, side) in [
        (name, pos2(places.name.0.x, middle), Align2::LEFT_CENTER),
        (count, places.count, Align2::RIGHT_CENTER),
        (
            becomes,
            pos2(places.icon.x - ICON / 2.0, middle),
            Align2::LEFT_CENTER,
        ),
    ] {
        ui.painter().text(at, side, text, regular(SMALL), palette.second);
    }
}

/// La liste des types, sur celui d'à présent. `since` : le nombre d'images depuis qu'elle est ouverte. Rend celui que l'on prend.
fn kinds(button: &Response, palette: &Palette, now: &str, width: f32, since: u32) -> Option<&'static str> {
    let mut picked = None;
    // Le plus long nom tient en entier.
    let names = catalog::all().iter().map(|kind| {
        let name = kind.name.to_owned();
        let galley = button
            .ctx
            .fonts_mut(|fonts| fonts.layout_no_wrap(name, regular(TEXT), palette.ink));
        galley.size().x + 40.0
    });
    let width = names.fold(width, f32::max);
    let room = (button.ctx.content_rect().height() * 0.45).clamp(150.0, 360.0);
    let shown = Popup::menu(button)
        .accessible_name("Type de la forme")
        .gap(3.0)
        .frame(crate::bar::menu_frame(palette))
        .show(|ui| {
            scroll_style(ui, palette, 6.0);
            ui.spacing_mut().item_spacing.y = 0.0;
            let shown = ScrollArea::vertical().max_height(room).show(ui, |ui| {
                // Haut et bas, Début et Fin : la liste les prend elle-même, une ligne hors de vue comprise.
                let count =
                    |key| ui.input_mut(|input| input.count_and_consume_key(egui::Modifiers::NONE, key));
                let [up, down, first, last] = [
                    egui::Key::ArrowUp,
                    egui::Key::ArrowDown,
                    egui::Key::Home,
                    egui::Key::End,
                ]
                .map(count);
                let mut lines = Vec::with_capacity(catalog::all().len());
                for kind in catalog::all() {
                    let is_on = kind.key == now;
                    let line = Line::new(Role::MenuItemRadio, kind.name, width);
                    let line = line.on(is_on).show(ui, palette);
                    clip_node(ui, &line);
                    into_view(&line);
                    // Sa première image sert à egui pour la mesurer, et ne défile pas.
                    if is_on && since < 3 {
                        line.request_focus();
                        line.scroll_to_me(Some(egui::Align::Center));
                    }
                    if line.clicked() {
                        picked = Some(kind.key);
                    }
                    lines.push(line);
                }
                let arrows = egui::EventFilter {
                    vertical_arrows: true,
                    ..egui::EventFilter::default()
                };
                if let Some(at) = lines.iter().position(Response::has_focus) {
                    ui.memory_mut(|memory| memory.set_focus_lock_filter(lines[at].id, arrows));
                    let end = lines.len() - 1;
                    let to = (at + down).min(end).saturating_sub(up);
                    let to = if first > 0 { 0 } else { to };
                    let to = if last > 0 { end } else { to };
                    if to != at {
                        lines[to].request_focus();
                    }
                }
            });
            scroll_edge(ui, palette, &shown);
        });
    if let Some(shown) = shown {
        own_list(&button.ctx, shown.response.layer_id);
    }
    picked
}

/// Ce que le clavier vient d'atteindre se voit.
pub fn into_view(response: &Response) {
    if response.gained_focus() {
        response.scroll_to_me(None);
    }
}
