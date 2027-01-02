//! Les questions et les refus, dans la fenêtre : reprendre un travail, fermer sans rien garder, remplacer, choisir entre deux versions
//! (planche 3E), et un fichier qui ne s'ouvre pas (planche 3F).

use crate::canvas::miniature::Miniatures;
use crate::echo;
use crate::exporting::{self, Exporting};
use crate::importing::{self, Importing};
use crate::recovery::Recovery;
use crate::strip;
use crate::theme::{Palette, RADIUS_TOUCH, SMALL, TEXT, regular, shadow, strong};
use crate::widgets::{self, Glyph, Look, SMALL_HEIGHT, clip_node, focus_ring, panel_frame, scroll_style};
use eframe::egui::{
    self, Color32, LayerId, Modal, Order, Rect, ScrollArea, Sense, Stroke, StrokeKind, Ui, WidgetInfo,
    accesskit::{NodeId, Role},
    pos2, vec2,
};
use kyf_app::file_texts::{self, Asked, Button, Clock};
use kyf_app::files::{LeftoverId, NotOpened};
use kyf_app::tabs::{Choice, Question, Tabs};
use std::collections::VecDeque;
use std::path::PathBuf;

/// Largeur, au plus : une question, puis le choix entre deux versions.
const WIDTH: (f32, f32) = (456.0, 560.0);
/// Marge autour.
const PAD: i8 = 18;
/// La même, pour qui mesure une fenêtre.
pub const MARGIN: f32 = PAD as f32;
/// Hauteur d'un choix sur sa ligne.
const CARD: f32 = 52.0;
/// Entre deux boutons.
const BETWEEN: f32 = 8.0;
/// Côté du triangle d'un refus, et sa place.
const ICON: f32 = 20.0;

/// La réponse.
pub enum Answer {
    /// Ce bouton, à cette question.
    Question(Question, Button),
    /// Ouvrir la version gardée de ce fichier refusé, par son rang.
    Spare(usize),
    /// Le refus est lu. Faire ensuite ce que dit ce bouton.
    Read(Option<Button>),
    /// Ce qui est décidé pour chaque travail laissé par un arrêt. Aucun : plus tard.
    Recovery(Vec<(LeftoverId, Button)>),
    /// Ce que l'import demande.
    Import(importing::Answer),
    /// Ce que l'export demande.
    Export(exporting::Answer),
    /// Ce que répond la page des paramètres : ce bouton, ou y renoncer.
    Setting(Button),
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
    Recovery,
    Import(u64),
    Export(u64),
    Setting,
}

impl Shown {
    /// Vrai si l'une de ses réponses fait perdre quelque chose, même gardé dans les versions précédentes, ou l'expose.
    fn discards(&self, export: &Exporting) -> bool {
        match self {
            Self::Question(question) => match question {
                Question::Leave(_)
                | Question::Text { .. }
                | Question::Replace(..)
                | Question::Conflict(_)
                | Question::NoBin(_)
                | Question::Erase(_)
                // « Enregistrer sans protection ».
                | Question::Unprotected(..) => true,
            },
            // « Écarter ».
            Self::Recovery => true,
            // « Effacer les versions ».
            Self::Setting => true,
            Self::Export(_) => export.discards(),
            Self::Refusal(_) | Self::Import(_) => false,
        }
    }
}

/// Les questions à poser.
#[derive(Default)]
pub struct Asking {
    /// Les refus à lire, le plus ancien d'abord.
    refused: VecDeque<Refused>,
    /// La question posée : elle reste jusqu'à sa réponse.
    posed: Option<Question>,
    /// Un refus est posé.
    refuses: bool,
    /// Combien ont été lus.
    read: u64,
    shown: Option<Shown>,
    /// Une de plus à chaque question nouvelle.
    number: u64,
    /// Combien d'images de suite le clavier n'a pas été dans la question. Une seule ne dit rien : Tab, au dernier bouton, passe par
    /// là pour revenir au premier.
    lost: u8,
    /// Les travaux à reprendre après un arrêt.
    pub recovery: Recovery,
    /// Un dessin d'un autre programme.
    pub import: Importing,
    /// Le schéma vers un autre fichier.
    pub export: Exporting,
    /// Ce que demande un réglage avant de changer.
    setting: Option<Asked>,
    pictures: Miniatures,
}

impl Asking {
    /// Un refus de plus à lire.
    pub fn refuse(&mut self, refused: Refused) {
        self.refused.push_back(refused);
    }

    /// Un réglage qui efface quelque chose se confirme. Sans effet si autre chose est déjà demandé.
    pub fn confirm(&mut self, asked: Asked) {
        if !self.is_open() {
            self.setting = Some(asked);
        }
    }

    /// Vrai s'il reste à poser cette question, un refus, ou ce qu'un arrêt a laissé.
    pub fn waits(&self, question: Option<&Question>, tabs: &Tabs) -> bool {
        question.is_some_and(|question| !self.poses(question))
            || !self.refused.is_empty() && !self.refuses
            || self.recovery.waits(tabs) && !self.recovery.is_open()
            || self.import.waits()
    }

    /// Pose ce qui attend. `asks` : c'est le moment pour une question ou un refus ; `resumes` : pour ce qu'un arrêt a laissé.
    /// Une seule chose à la fois, et ce qui est posé reste. Seules les questions de la fermeture n'attendent jamais. Vrai si
    /// quelque chose vient d'arriver.
    pub fn turn(&mut self, question: Option<Question>, tabs: &Tabs, asks: bool, resumes: bool) -> bool {
        let is_free = self.setting.is_none();
        let is_clear = is_free && !self.refuses && !self.recovery.is_open() && !self.has_file();
        let is_posed = |question: &Question| {
            matches!(question, Question::Leave(_) | Question::Text { .. })
                || self.poses(question)
                || asks && is_clear
        };
        let posed = question.filter(is_posed);
        let is_new = posed.is_some() && posed != self.posed;
        self.posed = posed;
        let is_clear = is_free && self.posed.is_none() && !self.recovery.is_open() && !self.has_file();
        let refused = !self.refused.is_empty() && (self.refuses || asks && is_clear);
        let is_new = is_new || refused && !self.refuses;
        self.refuses = refused;
        let is_clear = is_free && self.posed.is_none() && !self.refuses;
        let resumes = resumes && is_clear && !self.has_file();
        let is_new = self.recovery.turn(tabs, resumes) || is_new;
        let is_clear = is_clear && !self.recovery.is_open() && !self.export.is_open();
        self.import.turn(asks && is_clear) || is_new
    }

    /// Vrai si cette question est posée.
    pub fn poses(&self, question: &Question) -> bool {
        self.posed.as_ref() == Some(question)
    }

    /// Vrai si quelque chose est posé.
    pub fn is_open(&self) -> bool {
        self.posed.is_some()
            || self.refuses
            || self.recovery.is_open()
            || self.has_file()
            || self.setting.is_some()
    }

    /// Vrai si un import ou un export est à l'écran, ou attend derrière une question.
    pub fn has_file(&self) -> bool {
        self.import.is_open() || self.export.is_open()
    }

    /// Vrai si l'import est à l'écran, et rien par-dessus.
    pub fn shows_import(&self) -> bool {
        self.import.is_open() && self.posed.is_none() && !self.refuses && !self.recovery.is_open()
    }

    /// Le refus que l'on lit, pour en prendre une version.
    pub fn refusal(&mut self) -> Option<&mut Refused> {
        self.refused.front_mut()
    }

    /// Le refus est lu.
    pub fn done(&mut self) -> Option<Refused> {
        self.read += 1;
        let read = self.refused.pop_front();
        self.refuses &= !self.refused.is_empty();
        read
    }

    /// Montre la question, s'il y en a une, sinon le plus ancien refus, sinon ce qu'un arrêt a laissé : ce qui est posé.
    pub fn show(
        &mut self,
        ui: &Ui,
        palette: &Palette,
        question: Option<(Question, Asked)>,
        tabs: &Tabs,
        clock: Clock<'_>,
    ) -> Option<Answer> {
        let next = match (&question, self.refuses) {
            (Some((question, _)), _) => Some(Shown::Question(question.clone())),
            (None, true) => Some(Shown::Refusal(self.read)),
            (None, false) if self.recovery.is_open() => Some(Shown::Recovery),
            (None, false) => {
                let imports = self.import.is_open();
                let imports = imports.then(|| Shown::Import(self.import.number()));
                let exports = self.export.is_open();
                imports
                    .or_else(|| exports.then(|| Shown::Export(self.export.number())))
                    .or_else(|| self.setting.is_some().then_some(Shown::Setting))
            }
        };
        let comes = next != self.shown;
        let is_new = comes || self.lost > 1;
        self.shown = next;
        self.number += u64::from(comes);
        let what = self.shown.is_some().then(|| layer().id.with(self.number));
        let shown = self.shown.as_ref();
        let discards = shown.is_some_and(|shown| shown.discards(&self.export));
        echo::asks(ui.ctx(), layer().id, what, discards);
        let answer = self.show_one(ui, palette, question, tabs, clock, is_new);
        // Un clic ou une touche de cette image répondait à la question d'avant : personne n'a encore lu celle-ci.
        let answer = answer.filter(|_| !comes);
        if matches!(answer, Some(Answer::Setting(_))) {
            self.setting = None;
        }
        // Un clic à côté des boutons, ou un choix qui vient d'être pris, laisse le clavier à personne : il revient au bouton qui
        // répond à Entrée.
        let is_lost = self.shown.is_some() && !has_keyboard(ui.ctx());
        self.lost = if is_lost { (self.lost + 1).min(2) } else { 0 };
        if is_lost {
            ui.ctx().request_repaint();
        }
        answer
    }

    fn show_one(
        &mut self,
        ui: &Ui,
        palette: &Palette,
        question: Option<(Question, Asked)>,
        tabs: &Tabs,
        clock: Clock<'_>,
        is_new: bool,
    ) -> Option<Answer> {
        if let Some((question, asked)) = question {
            let button = ask(ui, palette, &question, &asked, is_new);
            return button.map(|button| Answer::Question(question, button));
        }
        if self.shown == Some(Shown::Setting) {
            let asked = self.setting.as_ref()?;
            let (pressed, escaped) = window(ui, palette, &asked.title, WIDTH.0, |ui| {
                heading(ui, palette, &asked.title, None);
                write(ui, &asked.text, palette.ink);
                ui.add_space(2.0);
                answers(ui, palette, asked, is_new)
            });
            let pressed = pressed.or_else(|| escaped.then_some(Button::Cancel));
            return pressed.map(Answer::Setting);
        }
        if self.shown == Some(Shown::Recovery) {
            let decided = self.recovery.show(ui, palette, tabs, clock, is_new);
            return decided.map(Answer::Recovery);
        }
        if matches!(self.shown, Some(Shown::Import(_))) {
            let answer = self.import.show(ui, palette, clock, is_new);
            return answer.map(Answer::Import);
        }
        if matches!(self.shown, Some(Shown::Export(_))) {
            return self.export.show(ui, palette, is_new).map(Answer::Export);
        }
        let refused = self.refused.front().filter(|_| self.refuses)?;
        if let ([(path, why)], 1) = (&*refused.all, refused.asked) {
            let refusal = file_texts::refusal(path, why, clock);
            let spare = why.spare.as_ref().map(|spare| &spare.session);
            self.pictures.begin(ui.ctx());
            let pictures = &mut self.pictures;
            return refusal_window(
                ui,
                palette,
                &refusal,
                |painter, rect| {
                    if let Some(session) = spare {
                        pictures.paint(painter, rect, session);
                    }
                },
                is_new,
            );
        }
        many(ui, palette, refused, clock, is_new)
    }
}

/// La couche de la question.
fn layer() -> LayerId {
    LayerId::new(Order::Foreground, egui::Id::unique("Question"))
}

/// Où se retient la couche de la liste qu'une question a ouverte.
fn list() -> egui::Id {
    egui::Id::unique("Liste de la question")
}

/// Cette liste est à la question : elle se touche et se lit comme elle.
pub fn own_list(ctx: &egui::Context, layer: LayerId) {
    ctx.data_mut(|data| data.insert_temp(list(), layer));
}

/// Les couches de la question : la sienne, et celle de la liste ouverte.
fn layers(ctx: &egui::Context) -> impl Iterator<Item = LayerId> {
    let is_open = egui::Popup::is_any_open(ctx);
    let list = ctx.data(|data| data.get_temp::<LayerId>(list()));
    [Some(layer()), list.filter(|_| is_open)].into_iter().flatten()
}

/// Ce que contient la question, pour un lecteur d'écran. Vide à sa première image.
pub fn nodes(ctx: &egui::Context) -> Vec<NodeId> {
    let layers: Vec<LayerId> = layers(ctx).collect();
    ctx.viewport(|viewport| {
        let widgets = &viewport.prev_pass.widgets;
        let all = layers.iter().flat_map(|layer| widgets.get_layer(*layer));
        all.map(|one| one.id.accesskit_id()).collect()
    })
}

/// Vrai si le clavier est dans la question.
fn has_keyboard(ctx: &egui::Context) -> bool {
    let focused = ctx.memory(|memory| memory.focused());
    let focused = focused.and_then(|id| ctx.read_response(id));
    focused.is_some_and(|one| layers(ctx).any(|layer| layer == one.layer_id))
}

/// Une question. Rend le bouton pressé ; Échap en presse un aussi, qui ne perd rien.
fn ask(ui: &Ui, palette: &Palette, question: &Question, asked: &Asked, is_new: bool) -> Option<Button> {
    let is_choice = matches!(question, Question::Conflict(_));
    let width = if is_choice { WIDTH.1 } else { WIDTH.0 };
    let (pressed, escaped) = window(ui, palette, &asked.title, width, |ui| {
        heading(ui, palette, &asked.title, None);
        write(ui, &asked.text, palette.ink);
        ui.add_space(2.0);
        if !is_choice {
            return answers(ui, palette, asked, is_new);
        }
        let mut pressed = None;
        for button in &asked.buttons {
            let is_main = *button == asked.keyboard;
            let response = card(ui, palette, *button, is_main);
            if is_main && is_new {
                response.request_focus();
            }
            if response.clicked() {
                pressed = Some(*button);
            }
        }
        if let Some(help) = &asked.help {
            write(ui, help, palette.second);
        }
        pressed
    });
    let escape = match question {
        Question::Leave(_) => Button::Stay,
        Question::Text { .. } => Button::TextBack,
        Question::Replace(..) | Question::Unprotected(..) | Question::Erase(_) => Button::Cancel,
        Question::NoBin(_) => Button::KeepFile,
        Question::Conflict(_) => Button::Pick(Choice::Later),
    };
    pressed.or_else(|| escaped.then_some(escape))
}

/// Un seul fichier, qui ne s'ouvre pas.
fn refusal_window(
    ui: &Ui,
    palette: &Palette,
    refusal: &file_texts::Refusal,
    picture: impl FnOnce(&egui::Painter, Rect),
    is_new: bool,
) -> Option<Answer> {
    let asked = Asked {
        title: refusal.title.clone(),
        text: String::new(),
        buttons: refusal.buttons.clone(),
        keyboard: refusal.buttons.last().copied().unwrap_or(Button::Close),
        help: None,
    };
    let (pressed, escaped) = window(ui, palette, &asked.title, WIDTH.0, |ui| {
        // Rien n'est perdu quand une version est gardée.
        let tint = if refusal.spare.is_some() {
            palette.warning
        } else {
            palette.alert
        };
        heading(ui, palette, &asked.title, Some(tint));
        for text in &refusal.text {
            write(ui, text, palette.ink);
        }
        if let Some([title, date, after]) = &refusal.spare {
            kept(ui, palette, title, &format!("{date}\n{after}"), picture);
        }
        ui.add_space(4.0);
        answers(ui, palette, &asked, is_new)
    });
    match pressed {
        Some(Button::OpenSpare) => Some(Answer::Spare(0)),
        Some(Button::Close) => Some(Answer::Read(None)),
        Some(button) => Some(Answer::Read(Some(button))),
        None => escaped.then_some(Answer::Read(None)),
    }
}

/// Plusieurs fichiers demandés, dont ceux-ci ne s'ouvrent pas.
fn many(ui: &Ui, palette: &Palette, refused: &Refused, clock: Clock<'_>, is_new: bool) -> Option<Answer> {
    let texts = file_texts::refusals(&refused.all, refused.asked, clock);
    let close = Asked {
        title: String::new(),
        text: String::new(),
        buttons: vec![texts.button],
        keyboard: texts.button,
        help: None,
    };
    let (answer, escaped) = window(ui, palette, &texts.title, WIDTH.1, |ui| {
        heading(ui, palette, &texts.title, Some(palette.alert));
        if !texts.text.is_empty() {
            write(ui, &texts.text, palette.ink);
        }
        let mut answer = None;
        let room = (room(ui.ctx()).height() - 220.0).max(120.0);
        ui.scope(|ui| {
            scroll_style(ui, palette, 6.0);
            ScrollArea::vertical().max_height(room).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for (rank, line) in texts.lines.iter().enumerate() {
                    if refused_line(ui, palette, line, rank == 0) {
                        answer = Some(Answer::Spare(rank));
                    }
                }
            });
        });
        ui.add_space(4.0);
        let pressed = answers(ui, palette, &close, is_new);
        answer.or(pressed.map(|_| Answer::Read(None)))
    });
    answer.or_else(|| escaped.then_some(Answer::Read(None)))
}

/// Un fichier refusé parmi d'autres. Vrai si l'on ouvre sa version gardée.
fn refused_line(ui: &mut Ui, palette: &Palette, line: &file_texts::Refused, is_first: bool) -> bool {
    let (name, why, has_spare) = (&line.name, &line.text, line.button.is_some());
    let pad = vec2(12.0, 9.0);
    let whole = ui.available_width();
    let spoken = file_texts::open_spare(line);
    let button = line.button.map(|own| {
        let button = widgets::Button::text(&spoken, Look::Framed).shows(own.text());
        button.small()
    });
    let needs = button.as_ref().map_or(0.0, |button| button.needs(ui));
    // Trop étroit : le bouton passe sous le texte.
    let is_tall = has_spare && whole < 430.0;
    let beside = if has_spare && !is_tall { needs + pad.x } else { 0.0 };
    let room = whole - 2.0 * pad.x - beside;
    let lay = |text: &str, font, tint| ui.painter().layout(text.to_owned(), font, tint, room);
    let title = lay(name, strong(TEXT), palette.ink);
    let text = lay(why, regular(SMALL), palette.second);
    let written = title.size().y + 2.0 + text.size().y;
    let below = if is_tall { 8.0 + SMALL_HEIGHT } else { 0.0 };
    let (rect, label) = ui.allocate_exact_size(vec2(whole, written + below + 2.0 * pad.y), Sense::hover());
    label.widget_info(|| WidgetInfo::labeled(Role::Label, true, format!("{name}. {why}")));
    clip_node(ui, &label);
    // Une seule bordure entre deux lignes.
    let frame = if is_first {
        rect
    } else {
        rect.with_min_y(rect.top() - 1.0)
    };
    let line = Stroke::new(1.0, palette.border);
    ui.painter()
        .rect(frame, 0, palette.field, line, StrokeKind::Inside);
    let at = rect.min + pad;
    let below = title.size().y + 2.0;
    ui.painter().galley(at, title, palette.ink);
    ui.painter().galley(at + vec2(0.0, below), text, palette.second);
    let Some(button) = button else { return false };
    let corner = if is_tall {
        pos2(at.x, rect.bottom() - pad.y - SMALL_HEIGHT)
    } else {
        pos2(rect.right() - pad.x - needs, rect.center().y - SMALL_HEIGHT / 2.0)
    };
    let place = Rect::from_min_size(corner, vec2(needs, SMALL_HEIGHT));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(place));
    button.show(&mut child, palette).clicked()
}

/// La place d'une question : tout, sauf la barre de titre.
pub fn room(ctx: &egui::Context) -> Rect {
    let all = ctx.content_rect();
    all.with_min_y(all.top() + strip::HEIGHT)
}

/// Une fenêtre qui passe avant tout. Rend ce que rend son contenu, puis vrai si l'on y a renoncé.
pub fn window<R>(
    ui: &Ui,
    palette: &Palette,
    title: &str,
    width: f32,
    content: impl FnOnce(&mut Ui) -> Option<R>,
) -> (Option<R>, bool) {
    let size = Size {
        width,
        is_whole: false,
        stays: false,
    };
    window_of(ui, palette, title, size, content)
}

/// La taille d'une fenêtre.
#[derive(Clone, Copy)]
pub struct Size {
    /// Sa largeur, au plus.
    pub width: f32,
    /// Elle prend toute la place.
    pub is_whole: bool,
    /// Un clic à côté ne la ferme pas.
    pub stays: bool,
}

/// La même, à cette taille.
pub fn window_of<R>(
    ui: &Ui,
    palette: &Palette,
    title: &str,
    size: Size,
    content: impl FnOnce(&mut Ui) -> Option<R>,
) -> (Option<R>, bool) {
    let ctx = ui.ctx();
    let id = layer().id;
    let room = room(ctx);
    // Le voile, juste sous la fenêtre. La barre de titre reste claire : elle déplace encore la fenêtre, et ses trois boutons répondent.
    ctx.layer_painter(layer()).rect_filled(room, 0, palette.veil);
    let area = Modal::default_area(id)
        .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, strip::HEIGHT / 2.0))
        .accessible_name(title)
        .role(Role::AlertDialog);
    let mut frame = panel_frame(palette)
        .stroke(Stroke::new(1.0, palette.border))
        .shadow(shadow(palette))
        .inner_margin(PAD);
    if size.is_whole {
        frame = frame.corner_radius(0).shadow(egui::Shadow::NONE);
    }
    let modal = Modal::new(id)
        .area(area)
        .frame(frame)
        .backdrop_color(Color32::TRANSPARENT);
    let all = room.size() - 2.0 * vec2(MARGIN, MARGIN);
    let response = modal.show(ctx, |ui| {
        if size.is_whole {
            ui.set_width(all.x - 2.0);
            ui.set_min_height(all.y - 2.0);
        } else {
            ui.set_width((all.x - 26.0).min(size.width));
        }
        ui.spacing_mut().item_spacing.y = 10.0;
        content(ui)
    });
    // egui centre la fenêtre d'après sa taille à l'image d'avant : si elle vient de changer, une image de plus la remet en place.
    let (now, known) = (response.response.rect.size(), id.with("taille"));
    let before = ctx.data(|data| data.get_temp::<egui::Vec2>(known));
    if before != Some(now) {
        ctx.data_mut(|data| data.insert_temp(known, now));
        ctx.request_repaint();
    }
    // Un clic dans la barre de titre n'est pas une réponse : ses onglets attendent, et la question reste.
    let beside = &response.backdrop_response;
    let is_in_bar = beside.interact_pointer_pos().is_some_and(|at| !room.contains(at));
    let is_beside = beside.clicked() && (size.stays || is_in_bar);
    let escaped = response.should_close() && !is_beside;
    (response.inner, escaped)
}

/// Le titre, avec le triangle d'un refus dans cette couleur.
pub fn heading(ui: &mut Ui, palette: &Palette, title: &str, triangle: Option<Color32>) {
    let indent = triangle.map_or(0.0, |_| ICON + 10.0);
    let room = ui.available_width() - indent;
    let galley = ui
        .painter()
        .layout(title.to_owned(), strong(17.0), palette.ink, room);
    let size = vec2(indent + galley.size().x, galley.size().y.max(ICON));
    let (rect, label) = ui.allocate_exact_size(size, Sense::hover());
    label.widget_info(|| WidgetInfo::labeled(Role::Heading, true, title));
    if let Some(tint) = triangle {
        let place = pos2(
            rect.left() + ICON / 2.0,
            rect.top() + galley.rows[0].height() / 2.0,
        );
        Glyph::Warning.paint_in(ui.painter(), place, ICON, tint);
    }
    ui.painter()
        .galley(rect.min + vec2(indent, 0.0), galley, palette.ink);
}

/// Un paragraphe, lu d'un seul tenant.
pub fn write(ui: &mut Ui, text: &str, color: Color32) {
    let galley = ui
        .painter()
        .layout(text.to_owned(), regular(TEXT), color, ui.available_width());
    let (rect, label) = ui.allocate_exact_size(galley.size(), Sense::hover());
    label.widget_info(|| WidgetInfo::labeled(Role::Label, true, text));
    clip_node(ui, &label);
    ui.painter().galley(rect.min, galley, color);
}

/// La version gardée sur ce poste, avec son image.
fn kept(ui: &mut Ui, palette: &Palette, title: &str, text: &str, picture: impl FnOnce(&egui::Painter, Rect)) {
    let (pad, size) = (vec2(12.0, 10.0), vec2(104.0, 64.0));
    let whole = ui.available_width();
    let left = 2.0 * pad.x + size.x;
    let lay = |text: &str, font, tint| {
        let room = whole - left - pad.x;
        ui.painter().layout(text.to_owned(), font, tint, room)
    };
    let title_line = lay(title, strong(TEXT), palette.ink);
    let text_line = lay(text, regular(SMALL), palette.second);
    let written = title_line.size().y + 3.0 + text_line.size().y;
    let height = written.max(size.y) + 2.0 * pad.y;
    let (rect, label) = ui.allocate_exact_size(vec2(whole, height), Sense::hover());
    label.widget_info(|| {
        WidgetInfo::labeled(
            Role::Label,
            true,
            format!("{title}. {}", text.replace('\n', ". ")),
        )
    });
    let painter = ui.painter();
    let line = Stroke::new(1.0, palette.border);
    painter.rect(rect, RADIUS_TOUCH, palette.field, line, StrokeKind::Inside);
    let corner = pos2(rect.left() + pad.x, rect.center().y - size.y / 2.0);
    let place = Rect::from_min_size(corner, size);
    picture(painter, place);
    painter.rect_stroke(place, 0, Stroke::new(1.0, palette.rule), StrokeKind::Outside);
    let at = pos2(rect.left() + left, rect.center().y - written / 2.0);
    let below = title_line.size().y + 3.0;
    painter.galley(at, title_line, palette.ink);
    painter.galley(at + vec2(0.0, below), text_line, palette.second);
}

/// Un choix sur toute la largeur : ce qu'il fait, et ce que devient l'autre version.
fn card(ui: &mut Ui, palette: &Palette, button: Button, is_main: bool) -> egui::Response {
    let whole = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(vec2(whole, CARD), Sense::click());
    let (title, detail) = (button.text(), button.detail().unwrap_or_default());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("{title}. {detail}")));
    let (fill, ink, second) = if response.hovered() {
        (palette.active, palette.on_active, palette.on_active)
    } else {
        (palette.field, palette.ink, palette.second)
    };
    let line = if is_main {
        Stroke::new(2.0, palette.ink)
    } else {
        Stroke::new(1.0, palette.border)
    };
    let painter = ui.painter();
    painter.rect(rect, RADIUS_TOUCH, fill, line, StrokeKind::Inside);
    let glyph = match button {
        Button::Pick(Choice::Beside) => Glyph::Save,
        Button::Pick(Choice::Mine) => Glyph::Pen,
        _ => Glyph::Take,
    };
    glyph.paint_in(painter, pos2(rect.left() + 25.0, rect.center().y), 18.0, ink);
    let chevron = pos2(rect.right() - 20.0, rect.center().y);
    Glyph::Next.paint_in(painter, chevron, 16.0, ink);
    let left = rect.left() + 48.0;
    let lay = |text: &str, font, tint| painter.layout_no_wrap(text.to_owned(), font, tint);
    let title = lay(title, strong(TEXT), ink);
    let detail = lay(detail, regular(SMALL), second);
    let top = rect.center().y - (title.size().y + 2.0 + detail.size().y) / 2.0;
    let below = title.size().y + 2.0;
    painter.galley(pos2(left, top), title, ink);
    painter.galley(pos2(left, top + below), detail, second);
    focus_ring(ui, &response, rect, palette);
    response
}

/// Les boutons d'une question, celui du clavier à droite, et ce qui perd quelque chose à part, à gauche. L'un sous l'autre, celui du
/// clavier en haut, si la place manque. L'aide va dessous, ou devant un bouton seul.
pub fn answers(ui: &mut Ui, palette: &Palette, asked: &Asked, is_new: bool) -> Option<Button> {
    let look = |button: Button| match button {
        button if button == asked.keyboard => Look::Primary,
        button if button.is_dangerous() => Look::Danger,
        _ => Look::Framed,
    };
    let all = asked.buttons.iter();
    let mut all: Vec<_> = all
        .map(|button| {
            (
                widgets::Button::text(button.text(), look(*button)).small(),
                *button,
            )
        })
        .collect();
    let widths: Vec<f32> = all.iter().map(|(button, _)| button.needs(ui)).collect();
    let needs: f32 = widths.iter().sum::<f32>() + BETWEEN * (widths.len().max(1) - 1) as f32;
    let whole = ui.available_width();
    let is_tall = needs > whole;
    let rows = if is_tall { all.len() } else { 1 };
    let (help, beside) = match &asked.help {
        Some(help) if all.len() == 1 => {
            let room = whole - needs - 16.0;
            let text = ui
                .painter()
                .layout(help.clone(), regular(SMALL), palette.second, room);
            (None, Some((help, text)))
        }
        help => (help.as_ref(), None),
    };
    let tall = beside.as_ref().map_or(0.0, |(_, text)| text.size().y);
    let height = (rows as f32 * (SMALL_HEIGHT + BETWEEN) - BETWEEN).max(tall);
    let (rect, _) = ui.allocate_exact_size(vec2(whole, height), Sense::hover());
    if let Some((help, text)) = beside {
        let at = pos2(rect.left(), rect.center().y - text.size().y / 2.0);
        let place = Rect::from_min_size(at, text.size());
        let node = ui.interact(place, ui.scope_id().with("aide"), Sense::hover());
        node.widget_info(|| WidgetInfo::labeled(Role::Label, true, help));
        ui.painter().galley(at, text, palette.second);
    }
    let mut places = vec![Rect::NOTHING; all.len()];
    if is_tall {
        all.reverse();
        for (rank, place) in places.iter_mut().enumerate() {
            let top = rect.top() + rank as f32 * (SMALL_HEIGHT + BETWEEN);
            *place = Rect::from_min_size(pos2(rect.left(), top), vec2(whole, SMALL_HEIGHT));
        }
    } else {
        let top = rect.center().y - SMALL_HEIGHT / 2.0;
        let (mut left, mut right) = (rect.left(), rect.right());
        for (rank, width) in widths.iter().enumerate().rev() {
            // Dans l'ordre donné, ce qui perd quelque chose vient toujours en premier.
            let at = if all[rank].1.is_dangerous() {
                left += width + BETWEEN;
                left - width - BETWEEN
            } else {
                right -= width + BETWEEN;
                right + BETWEEN
            };
            places[rank] = Rect::from_min_size(pos2(at, top), vec2(*width, SMALL_HEIGHT));
        }
    }
    let mut pressed = None;
    for ((button, own), place) in all.into_iter().zip(places) {
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(place));
        let response = button.width(place.width()).show(&mut child, palette);
        if own == asked.keyboard && is_new {
            response.request_focus();
        }
        if response.clicked() {
            pressed = Some(own);
        }
    }
    if let Some(help) = help {
        write(ui, help, palette.second);
    }
    pressed
}
