//! Le message bref en bas du plan, et son bouton : « Annuler » (planche 3D), ou celui d'une phrase sur un fichier (1G).

use crate::bar::EDGE;
use crate::theme::{Palette, TEXT, regular, shadow, strong};
use crate::widgets::{Button, Glyph, Look, SMALL_HEIGHT, announce, bound, panel_frame};
use eframe::egui::{
    self, Align2, Color32, Margin, Rect, Sense, Stroke, Ui, WidgetInfo, accesskit::Role, pos2,
    text::LayoutJob, vec2,
};
use kyf_app::exporting;
use kyf_app::file_texts::{self, Phrase};
use kyf_app::files::Work;
use kyf_app::plan::Version;
use kyf_app::shortcuts::{self, Action};
use kyf_app::texts::Notice;

/// Temps à l'écran, en secondes, sans compter celui où le pointeur ou le clavier est dessus.
pub const STAYS: f64 = 5.0;
/// Largeur du texte, au plus.
const WIDTH: f32 = 540.0;
/// Entre le dessin, le texte et le bouton.
const GAP: f32 = 11.0;

/// Ce que le bouton d'un message demande.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pressed {
    /// Annuler le dernier pas.
    Undo,
    /// Faire ce que dit cette phrase, pour cet onglet.
    File(file_texts::Button, Work),
    /// Ouvrir le dossier de ce qui vient d'être exporté.
    Reveal,
}

struct Shown {
    notice: Notice,
    /// Le bouton d'une phrase sur un fichier.
    button: Option<(file_texts::Button, Work)>,
    /// Le message d'un export : il ouvre son dossier.
    reveals: bool,
    /// L'état du document qu'il raconte. Un autre : il n'a plus lieu d'être. `None` : il ne parle pas du dessin.
    version: Option<Version>,
    left: f64,
    /// L'heure de l'image d'avant.
    before: Option<f64>,
    /// Le pointeur ou le clavier était dessus à l'image d'avant : le temps passé depuis ne compte pas.
    was_held: bool,
}

/// Le message à l'écran, s'il y en a un.
#[derive(Default)]
pub struct Notices {
    shown: Option<Shown>,
}

impl Notices {
    /// Montre un message, à la place de l'autre. `version` : l'état du document.
    pub fn say(&mut self, notice: Notice, version: Version) {
        self.put(notice, None, Some(version));
    }

    /// Montre une phrase sur le fichier de cet onglet.
    pub fn tell(&mut self, phrase: Phrase, work: Work) {
        let notice = Notice {
            name: phrase.name,
            text: phrase.text,
            undoes: None,
        };
        self.put(notice, phrase.button.map(|button| (button, work)), None);
    }

    /// Dit qu'un export est fait.
    pub fn exported(&mut self, phrase: Phrase) {
        let notice = Notice {
            name: phrase.name,
            text: phrase.text,
            undoes: None,
        };
        self.put(notice, None, None);
        if let Some(shown) = &mut self.shown {
            shown.reveals = true;
        }
    }

    fn put(&mut self, notice: Notice, button: Option<(file_texts::Button, Work)>, version: Option<Version>) {
        self.shown = Some(Shown {
            notice,
            button,
            reveals: false,
            version,
            left: STAYS,
            before: None,
            was_held: false,
        });
    }

    /// Vrai si un message est à l'écran, ou attend d'y être.
    pub fn is_shown(&self) -> bool {
        self.shown.is_some()
    }

    /// Efface le message.
    pub fn clear(&mut self) {
        self.shown = None;
    }

    /// Une question est posée : le message attend la réponse sans se montrer, avec le temps qui lui reste.
    pub fn wait(&mut self, ui: &Ui) {
        announce(ui, "message", ui.max_rect().min, "");
        if let Some(shown) = &mut self.shown {
            (shown.before, shown.was_held) = (None, false);
        }
    }

    /// Pose le message au-dessus de la barre, `bottom` pixels plus haut que le bord. `hint` : ce qui se dit quand il n'y en a pas,
    /// tant qu'il le faut. Rend le bouton cliqué, puis vrai s'il avait le clavier.
    pub fn show(
        &mut self,
        ui: &Ui,
        palette: &Palette,
        version: Version,
        hint: Option<Notice>,
        bottom: f32,
    ) -> (Option<Pressed>, bool) {
        let now = ui.input(|input| input.time);
        self.shown
            .take_if(|shown| shown.version.is_some_and(|own| own != version) || shown.left <= 0.0);
        let button = self.shown.as_ref().and_then(|shown| shown.button);
        // Le nœud existe toujours : seul son changement est annoncé.
        let notice = self.shown.as_ref().map(|shown| shown.notice.clone()).or(hint);
        let said = notice.as_ref().map(|notice| {
            // Le bouton est loin au clavier : la touche se dit avec le message.
            let undo = shortcuts::of(Action::Undo).filter(|_| notice.undoes == Some(version));
            let undo = undo.map_or_else(String::new, |line| format!(" {} annule.", line.key()));
            let again = button.filter(|(button, _)| *button == file_texts::Button::Reopen);
            let again = again.and_then(|_| shortcuts::of(Action::ReopenTab));
            let again = again.map_or_else(String::new, |line| format!(" {} rouvre.", line.key()));
            format!("{notice}{undo}{again}")
        });
        announce(ui, "message", ui.max_rect().min, &said.unwrap_or_default());
        let Some(notice) = notice else {
            return (None, false);
        };
        let undoes = notice.undoes == Some(version);
        let pressed = match button {
            Some((button, work)) => Some(Pressed::File(button, work)),
            None if self.shown.as_ref().is_some_and(|shown| shown.reveals) => Some(Pressed::Reveal),
            None => undoes.then_some(Pressed::Undo),
        };
        let has_button = pressed.is_some();
        let area = egui::Area::new(egui::Id::unique("Message"))
            .accessible_name("Message")
            .role(Role::Group)
            .order(egui::Order::Foreground)
            .anchor(Align2::CENTER_BOTTOM, vec2(0.0, -bottom))
            .fade_in(false)
            .show(ui.ctx(), |ui| {
                let frame = panel_frame(palette)
                    .stroke(Stroke::new(1.0, palette.border))
                    .shadow(shadow(palette))
                    .inner_margin(Margin {
                        left: 12,
                        right: if has_button { 5 } else { 12 },
                        top: 5,
                        bottom: 5,
                    });
                let inner = frame.show(ui, |ui| content(ui, palette, &notice, pressed)).inner;
                bound(ui);
                inner
            });
        let (clicked, has_focus) = area.inner;
        let Some(shown) = &mut self.shown else {
            return (None, false);
        };
        // Le temps s'arrête tant que l'on est dessus.
        let is_held = has_focus || area.response.contains_pointer();
        let before = shown.before.replace(now).unwrap_or(now);
        if !std::mem::replace(&mut shown.was_held, is_held) {
            shown.left -= now - before;
        }
        if !is_held || shown.left <= 0.0 {
            ui.ctx().request_repaint_after_secs(shown.left.max(0.0) as f32);
        }
        if clicked {
            self.shown = None;
        }
        (pressed.filter(|_| clicked), has_focus)
    }
}

/// Le dessin, la phrase et le bouton. Rend vrai s'il est cliqué, puis s'il a le clavier.
fn content(ui: &mut Ui, palette: &Palette, notice: &Notice, does: Option<Pressed>) -> (bool, bool) {
    let shown = does.map(|does| match does {
        Pressed::Undo => Button::text("Annuler", Look::Framed)
            .with(Glyph::Undo)
            .tip("Annuler (Ctrl+Z)")
            .small(),
        Pressed::File(button, _) => Button::text(button.text(), Look::Framed).small(),
        Pressed::Reveal => Button::text(exporting::texts::REVEAL, Look::Framed).small(),
    });
    let button = shown.as_ref().map_or(0.0, |button| button.needs(ui) + GAP);
    let undoes = does == Some(Pressed::Undo);
    let is_done = does == Some(Pressed::Reveal);
    let icon = if undoes || is_done { 16.0 + GAP } else { 0.0 };
    let room = ui.ctx().content_rect().width() - 2.0 * EDGE - 26.0 - button - icon;
    let mut job = LayoutJob::default();
    job.wrap.max_width = room.min(WIDTH);
    let mut write = |text: &str, font| {
        job.append(text, 0.0, egui::TextFormat::simple(font, Color32::PLACEHOLDER));
    };
    if let Some(name) = &notice.name {
        write(name, strong(TEXT));
    }
    write(&notice.text, regular(TEXT));
    let galley = ui.painter().layout_job(job);
    let height = galley.size().y.max(SMALL_HEIGHT);
    let width = icon + galley.size().x + button;
    let (rect, text) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    text.widget_info(|| WidgetInfo::labeled(Role::Label, true, notice.to_string()));
    if undoes || is_done {
        let place = pos2(rect.left() + 8.0, rect.center().y);
        let glyph = if is_done { Glyph::Check } else { Glyph::Trash };
        glyph.paint(ui.painter(), place, palette.second);
    }
    let corner = pos2(rect.left() + icon, rect.center().y - galley.size().y / 2.0);
    ui.painter().galley(corner, galley, palette.ink);
    let Some(shown) = shown else {
        return (false, false);
    };
    let place = Rect::from_min_max(pos2(rect.right() - button + GAP, rect.top()), rect.max);
    let place = Rect::from_center_size(place.center(), vec2(place.width(), SMALL_HEIGHT));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(place));
    let response = shown.show(&mut child, palette);
    (response.clicked(), response.has_focus())
}
