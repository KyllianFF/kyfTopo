//! Les questions et les refus, dans la fenêtre : fermer sans rien garder, remplacer, choisir entre deux versions, et un fichier qui
//! ne s'ouvre pas (planche 3F).

use crate::theme::{Palette, RADIUS_TOUCH, TEXT, regular, shadow, strong};
use crate::widgets::{Button, Glyph, Look, SMALL_HEIGHT, clip_node, panel_frame, scroll_style};
use eframe::egui::{
    self, Color32, Modal, Rect, ScrollArea, Sense, Stroke, StrokeKind, Ui, WidgetInfo, accesskit::Role, pos2,
    vec2,
};
use kyf_app::file_texts::{self, Asked, Clock};
use kyf_app::files::{NotOpened, Work};
use kyf_app::tabs::{Choice, Question};
use std::collections::VecDeque;
use std::path::PathBuf;

/// Largeur, au plus.
const WIDTH: f32 = 440.0;
/// Marge autour.
const PAD: i8 = 18;
/// Entre deux boutons.
const BETWEEN: f32 = 8.0;
/// Côté du triangle d'un refus, et sa place.
const ICON: f32 = 20.0;

/// La réponse.
pub enum Answer {
    /// Fermer, et perdre ce qui n'est écrit nulle part.
    CloseAnyway(Work),
    /// Enregistrer ailleurs, sans fermer.
    Elsewhere(Work),
    /// Ne rien fermer.
    Stay,
    /// Remplacer le fichier qui porte déjà ce nom.
    Replace,
    /// Ne rien écrire.
    KeepOther,
    /// L'une des deux versions, ou plus tard.
    Choose(Work, Choice),
    /// Ouvrir la version gardée de ce fichier refusé, par son rang.
    Spare(usize),
    /// Le refus est lu. Faire ensuite ce que dit ce bouton.
    Read(Option<file_texts::Button>),
}

/// Des fichiers qui ne s'ouvrent pas, sur tant de demandés.
pub struct Refused {
    /// Chacun, et pourquoi.
    pub all: Vec<(PathBuf, NotOpened)>,
    /// Combien étaient demandés.
    pub asked: usize,
}

/// Ce qui est à l'écran.
#[derive(Clone, PartialEq)]
enum Shown {
    Question(Question),
    Refusal(u64),
}

/// Les questions à poser.
#[derive(Default)]
pub struct Asking {
    /// Les refus à lire, le plus ancien d'abord.
    refused: VecDeque<Refused>,
    /// Combien ont été lus.
    read: u64,
    shown: Option<Shown>,
}

impl Asking {
    /// Un refus de plus à lire.
    pub fn refuse(&mut self, refused: Refused) {
        self.refused.push_back(refused);
    }

    /// Vrai s'il y a un refus à lire.
    pub fn has_refusals(&self) -> bool {
        !self.refused.is_empty()
    }

    /// Le refus que l'on lit, pour en prendre une version.
    pub fn refusal(&mut self) -> Option<&mut Refused> {
        self.refused.front_mut()
    }

    /// Le refus est lu.
    pub fn done(&mut self) -> Option<Refused> {
        self.read += 1;
        self.refused.pop_front()
    }

    /// Pose la question, s'il y en a une, sinon montre le plus ancien refus. `name` : l'onglet dont parle la question.
    pub fn show(
        &mut self,
        ui: &Ui,
        palette: &Palette,
        question: Option<(Question, Asked)>,
        clock: Clock<'_>,
    ) -> Option<Answer> {
        let next = match (&question, self.refused.is_empty()) {
            (Some((question, _)), _) => Some(Shown::Question(question.clone())),
            (None, false) => Some(Shown::Refusal(self.read)),
            (None, true) => None,
        };
        let is_new = next != self.shown;
        self.shown = next;
        if let Some((question, asked)) = question {
            return ask(ui, palette, &question, &asked, is_new);
        }
        let refused = self.refused.front()?;
        if let ([(path, why)], 1) = (&*refused.all, refused.asked) {
            let refusal = file_texts::refusal(path, why, clock);
            return refusal_window(ui, palette, &refusal, is_new);
        }
        many(ui, palette, refused, clock, is_new)
    }
}

/// Une question, ses réponses, et celle d'Échap.
fn ask(ui: &Ui, palette: &Palette, question: &Question, asked: &Asked, is_new: bool) -> Option<Answer> {
    let danger = |text| Button::text(text, Look::Danger).small();
    let plain = |text| Button::text(text, Look::Framed).small();
    let main = |text| Button::text(text, Look::Primary).small();
    let (answers, escape) = match *question {
        Question::Leave(work) => (
            vec![
                (danger("Fermer sans garder"), Answer::CloseAnyway(work)),
                (plain("Enregistrer ailleurs…"), Answer::Elsewhere(work)),
                (main("Rester"), Answer::Stay),
            ],
            Answer::Stay,
        ),
        Question::Replace(..) => (
            vec![
                (plain("Remplacer"), Answer::Replace),
                (main("Ne pas remplacer"), Answer::KeepOther),
            ],
            Answer::KeepOther,
        ),
        Question::Conflict(work) => (
            vec![
                (
                    plain("Prendre celle du disque"),
                    Answer::Choose(work, Choice::Theirs),
                ),
                (plain("Garder la mienne"), Answer::Choose(work, Choice::Mine)),
                (
                    main("Enregistrer la mienne à côté"),
                    Answer::Choose(work, Choice::Beside),
                ),
            ],
            Answer::Choose(work, Choice::Later),
        ),
    };
    let note = matches!(question, Question::Conflict(_))
        .then_some("Celle que vous ne gardez pas va dans les versions précédentes.");
    let (answer, escaped) = window(ui, palette, "Question", &asked.title, |ui| {
        heading(ui, palette, &asked.title, false);
        write(ui, &asked.text, palette.ink);
        if let Some(note) = note {
            write(ui, note, palette.second);
        }
        ui.add_space(4.0);
        choose(ui, palette, answers, is_new)
    });
    answer.or_else(|| escaped.then_some(escape))
}

/// Un seul fichier, qui ne s'ouvre pas.
fn refusal_window(ui: &Ui, palette: &Palette, refusal: &file_texts::Refusal, is_new: bool) -> Option<Answer> {
    let (answer, escaped) = window(ui, palette, "Question", &refusal.title, |ui| {
        heading(ui, palette, &refusal.title, true);
        write(ui, &refusal.text, palette.ink);
        if let Some([title, text]) = &refusal.spare {
            card(ui, palette, title, text);
        }
        ui.add_space(4.0);
        let close = Button::text("Fermer", Look::Framed).small();
        let main = |text| Button::text(text, Look::Primary).small();
        let answers = match (&refusal.spare, refusal.button) {
            (Some(_), _) => vec![
                (close, Answer::Read(None)),
                (main("Ouvrir cette version"), Answer::Spare(0)),
            ],
            (None, Some(button)) => vec![
                (close, Answer::Read(None)),
                (main(button.text()), Answer::Read(Some(button))),
            ],
            (None, None) => vec![(main("Fermer"), Answer::Read(None))],
        };
        choose(ui, palette, answers, is_new)
    });
    answer.or_else(|| escaped.then_some(Answer::Read(None)))
}

/// Plusieurs fichiers demandés, dont ceux-ci ne s'ouvrent pas.
fn many(ui: &Ui, palette: &Palette, refused: &Refused, clock: Clock<'_>, is_new: bool) -> Option<Answer> {
    let texts = file_texts::refusals(&refused.all, refused.asked, clock);
    let (answer, escaped) = window(ui, palette, "Question", &texts.title, |ui| {
        heading(ui, palette, &texts.title, true);
        if !texts.text.is_empty() {
            write(ui, &texts.text, palette.ink);
        }
        let mut answer = None;
        let room = (ui.ctx().content_rect().height() - 220.0).max(120.0);
        ui.scope(|ui| {
            scroll_style(ui, palette, 6.0);
            ScrollArea::vertical().max_height(room).show(ui, |ui| {
                for (rank, ((name, why), (_, refused))) in texts.lines.iter().zip(&refused.all).enumerate() {
                    write(ui, name, palette.ink);
                    write(ui, why, palette.second);
                    if refused.spare.is_some() {
                        let spoken = format!("Ouvrir la version gardée de {name}");
                        let button = Button::text(&spoken, Look::Framed).shows("Ouvrir cette version");
                        if button.small().show(ui, palette).clicked() {
                            answer = Some(Answer::Spare(rank));
                        }
                    }
                }
            });
        });
        ui.add_space(4.0);
        let close = Button::text("Fermer", Look::Primary).small();
        answer.or_else(|| choose(ui, palette, vec![(close, Answer::Read(None))], is_new))
    });
    answer.or_else(|| escaped.then_some(Answer::Read(None)))
}

/// Une fenêtre qui passe avant tout. Rend ce que rend son contenu, puis vrai si l'on y a renoncé.
fn window<R>(
    ui: &Ui,
    palette: &Palette,
    id: &str,
    title: &str,
    content: impl FnOnce(&mut Ui) -> Option<R>,
) -> (Option<R>, bool) {
    let ctx = ui.ctx();
    let area = Modal::default_area(egui::Id::unique(id))
        .accessible_name(title)
        .role(Role::AlertDialog);
    let frame = panel_frame(palette)
        .stroke(Stroke::new(1.0, palette.border))
        .shadow(shadow(palette))
        .inner_margin(PAD);
    let modal = Modal::new(egui::Id::unique(id))
        .area(area)
        .frame(frame)
        .backdrop_color(palette.veil);
    let room = ctx.content_rect().width() - 2.0 * f32::from(PAD) - 26.0;
    let response = modal.show(ctx, |ui| {
        ui.set_width(room.min(WIDTH));
        ui.spacing_mut().item_spacing.y = 10.0;
        content(ui)
    });
    let escaped = response.should_close();
    (response.inner, escaped)
}

/// Le titre, avec le triangle d'un refus.
fn heading(ui: &mut Ui, palette: &Palette, title: &str, is_refusal: bool) {
    let indent = if is_refusal { ICON + 10.0 } else { 0.0 };
    let room = ui.available_width() - indent;
    let galley = ui
        .painter()
        .layout(title.to_owned(), strong(17.0), palette.ink, room);
    let size = vec2(indent + galley.size().x, galley.size().y.max(ICON));
    let (rect, label) = ui.allocate_exact_size(size, Sense::hover());
    label.widget_info(|| WidgetInfo::labeled(Role::Heading, true, title));
    if is_refusal {
        let place = pos2(
            rect.left() + ICON / 2.0,
            rect.top() + galley.rows[0].height() / 2.0,
        );
        Glyph::Warning.paint_in(ui.painter(), place, ICON, palette.alert);
    }
    ui.painter()
        .galley(rect.min + vec2(indent, 0.0), galley, palette.ink);
}

/// Un paragraphe, lu d'un seul tenant.
fn write(ui: &mut Ui, text: &str, color: Color32) {
    let galley = ui
        .painter()
        .layout(text.to_owned(), regular(TEXT), color, ui.available_width());
    let (rect, label) = ui.allocate_exact_size(galley.size(), Sense::hover());
    label.widget_info(|| WidgetInfo::labeled(Role::Label, true, text));
    clip_node(ui, &label);
    ui.painter().galley(rect.min, galley, color);
}

/// La version gardée sur ce poste.
fn card(ui: &mut Ui, palette: &Palette, title: &str, text: &str) {
    let pad = vec2(12.0, 9.0);
    let room = ui.available_width() - 2.0 * pad.x;
    let title_line = ui
        .painter()
        .layout(title.to_owned(), strong(TEXT), palette.ink, room);
    let text_line = ui
        .painter()
        .layout(text.to_owned(), regular(TEXT), palette.second, room);
    let height = title_line.size().y + 3.0 + text_line.size().y + 2.0 * pad.y;
    let (rect, label) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    label.widget_info(|| WidgetInfo::labeled(Role::Label, true, format!("{title}. {text}")));
    ui.painter().rect(
        rect,
        RADIUS_TOUCH,
        palette.field,
        Stroke::new(1.0, palette.rule),
        StrokeKind::Inside,
    );
    let below = title_line.size().y + 3.0;
    ui.painter().galley(rect.min + pad, title_line, palette.ink);
    let at = rect.min + pad + vec2(0.0, below);
    ui.painter().galley(at, text_line, palette.second);
}

/// Les réponses, la dernière à droite : elle a le clavier. L'une sous l'autre, la dernière en haut, si la place manque.
fn choose(
    ui: &mut Ui,
    palette: &Palette,
    mut answers: Vec<(Button<'_>, Answer)>,
    is_new: bool,
) -> Option<Answer> {
    let widths: Vec<f32> = answers.iter().map(|(button, _)| button.needs(ui)).collect();
    let needs: f32 = widths.iter().sum::<f32>() + BETWEEN * (widths.len().max(1) - 1) as f32;
    let whole = ui.available_width();
    let is_tall = needs > whole;
    let last = answers.len().saturating_sub(1);
    let rows = if is_tall { answers.len() } else { 1 };
    let height = rows as f32 * (SMALL_HEIGHT + BETWEEN) - BETWEEN;
    let (rect, _) = ui.allocate_exact_size(vec2(whole, height), Sense::hover());
    let mut left = rect.left();
    let mut clicked = None;
    // Dans l'ordre de lecture : la première réponse est celle du dessus, ou de gauche.
    if is_tall {
        answers.reverse();
    }
    for (rank, (button, answer)) in answers.into_iter().enumerate() {
        let is_main = rank == if is_tall { 0 } else { last };
        let place = if is_tall {
            let top = rect.top() + rank as f32 * (SMALL_HEIGHT + BETWEEN);
            Rect::from_min_size(pos2(rect.left(), top), vec2(whole, SMALL_HEIGHT))
        } else {
            let width = widths[rank];
            if is_main {
                left = rect.right() - width;
            }
            let place = Rect::from_min_size(pos2(left, rect.top()), vec2(width, SMALL_HEIGHT));
            left += width + BETWEEN;
            place
        };
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(place));
        let response = button.width(place.width()).show(&mut child, palette);
        if is_main && is_new {
            response.request_focus();
        }
        if response.clicked() {
            clicked = Some(answer);
        }
    }
    clicked
}
