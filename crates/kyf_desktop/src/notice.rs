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
    /// Rendre la ligne que l'on vient de retirer de l'accueil.
    PutBack,
}

struct Shown {
    notice: Notice,
    /// Son bouton, s'il ne vient pas du dessin.
    button: Option<Pressed>,
    /// Le temps passé, il attend encore le prochain geste.
    lingers: bool,
    /// L'état du document qu'il raconte. Un autre : il n'a plus lieu d'être. `None` : il ne parle pas du dessin.
    version: Option<Version>,
    left: f64,
    /// L'heure de l'image d'avant.
    before: Option<f64>,
    /// Le pointeur ou le clavier était dessus à l'image d'avant : le temps passé depuis ne compte pas.
    was_held: bool,
}

impl Shown {
    fn puts_back(&self) -> bool {
        self.button == Some(Pressed::PutBack)
    }
}

/// Le message à l'écran, s'il y en a un.
#[derive(Default)]
pub struct Notices {
    shown: Option<Shown>,
    /// « Annuler » d'une ligne retirée, quand un autre bouton est passé devant. Il revient ensuite, s'il lui reste du temps.
    behind: Option<Shown>,
    /// Un message sans bouton, arrivé pendant qu'une ligne se rendait encore : il attend son tour.
    next: Option<Shown>,
    /// Où il était à la dernière image.
    place: Option<Rect>,
}

impl Notices {
    /// Montre un message, à la place de l'autre ; sans bouton, il laisse passer celui qui peut rendre une ligne. `version` : l'état du document.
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
        self.put(
            notice,
            phrase.button.map(|button| Pressed::File(button, work)),
            None,
        );
    }

    /// Dit qu'un export est fait.
    pub fn exported(&mut self, phrase: Phrase) {
        let notice = Notice {
            name: phrase.name,
            text: phrase.text,
            undoes: None,
        };
        self.put(notice, Some(Pressed::Reveal), None);
    }

    /// Dit qu'une ligne est partie de l'accueil. `lingers` : il dure deux fois plus, puis attend encore le prochain geste.
    /// Il remplace celui de la ligne d'avant : il les rend toutes.
    pub fn removed(&mut self, notice: Notice, lingers: bool) {
        self.behind = None;
        self.shown.take_if(|shown| shown.puts_back());
        self.put(notice, Some(Pressed::PutBack), None);
        if let Some(shown) = self.shown.as_mut().filter(|_| lingers) {
            (shown.left, shown.lingers) = (2.0 * STAYS, true);
        }
    }

    /// Vrai si une ligne retirée peut encore se rendre, même si un autre message est devant.
    pub fn puts_back(&self) -> bool {
        self.behind.is_some() || self.shown.as_ref().is_some_and(Shown::puts_back)
    }

    /// Moins de lignes sont à rendre : leur message change de mots, et garde le temps qui lui reste.
    pub fn reword(&mut self, notice: Notice) {
        let mut all = [&mut self.shown, &mut self.behind].into_iter().flatten();
        if let Some(own) = all.find(|own| own.puts_back()) {
            own.notice = notice;
        }
    }

    /// Plus aucune ligne n'est à rendre : « Annuler » s'en va.
    pub fn no_longer_puts_back(&mut self) {
        self.behind = None;
        self.shown.take_if(|shown| shown.puts_back());
    }

    /// Dit ce qui est arrivé à un fichier, sans bouton. Le dessin peut changer entre-temps : la phrase reste vraie, et se dit même tard.
    pub fn warn(&mut self, notice: Notice) {
        self.put(notice, None, None);
    }

    fn put(&mut self, notice: Notice, button: Option<Pressed>, version: Option<Version>) {
        let acts = button.is_some() || notice.undoes.is_some();
        let shown = Shown {
            notice,
            button,
            lingers: false,
            version,
            left: STAYS,
            before: None,
            was_held: false,
        };
        if !self.shown.as_ref().is_some_and(Shown::puts_back) {
            self.shown = Some(shown);
        } else if acts {
            self.behind = self.shown.replace(shown);
        } else {
            self.next = Some(shown);
        }
    }

    /// Vrai si un message est à l'écran, ou attend d'y être.
    pub fn is_shown(&self) -> bool {
        self.shown.is_some()
    }

    /// Où il est, s'il a déjà été dessiné.
    pub fn place(&self) -> Option<Rect> {
        self.place.filter(|_| self.is_shown())
    }

    /// Efface le message, sauf s'il peut encore rendre une ligne.
    pub fn clear(&mut self) {
        self.shown.take_if(|shown| !shown.puts_back());
        self.next.take_if(|next| next.version.is_some());
    }

    /// Une question est posée : le message attend la réponse sans se montrer, avec le temps qui lui reste.
    pub fn wait(&mut self, ui: &Ui) {
        announce(ui, "message", ui.max_rect().min, "");
        for shown in [&mut self.shown, &mut self.behind, &mut self.next]
            .into_iter()
            .flatten()
        {
            (shown.before, shown.was_held) = (None, false);
        }
    }

    /// Le temps passe aussi pour ceux qui attendent. À la fin de celui qui se voyait, l'un d'eux prend sa place.
    fn turn(&mut self, ui: &Ui, now: f64) {
        for waiting in [&mut self.behind, &mut self.next] {
            // Une phrase sur un fichier se dit toujours, même tard. Celle d'un geste n'a plus de sens après.
            let Some(one) = waiting
                .as_mut()
                .filter(|one| one.button.is_some() || one.version.is_some())
            else {
                continue;
            };
            one.left -= now - one.before.replace(now).unwrap_or(now);
            if one.left > 0.0 {
                ui.ctx().request_repaint_after_secs(one.left as f32);
            } else {
                *waiting = None;
            }
        }
        if self.shown.is_none() {
            self.shown = self.behind.take().or_else(|| self.next.take());
        }
    }

    /// Pose le message en bas de `room`, au milieu. `hint` : ce qui se dit quand il n'y en a pas,
    /// tant qu'il le faut. Rend le bouton cliqué, puis vrai s'il avait le clavier.
    pub fn show(
        &mut self,
        ui: &Ui,
        palette: &Palette,
        version: Version,
        hint: Option<Notice>,
        room: Rect,
    ) -> (Option<Pressed>, bool) {
        let now = ui.input(|input| input.time);
        let acts = |event: &egui::Event| {
            matches!(event, egui::Event::Key { .. } | egui::Event::PointerButton { .. })
        };
        let is_quiet = !ui.input(|input| input.events.iter().any(acts));
        let is_over = |shown: &Shown| shown.left <= 0.0 && !(shown.lingers && (is_quiet || shown.was_held));
        self.shown
            .take_if(|shown| shown.version.is_some_and(|own| own != version) || is_over(shown));
        self.turn(ui, now);
        let button = self.shown.as_ref().and_then(|shown| shown.button);
        // Le nœud existe toujours : seul son changement est annoncé.
        let notice = self.shown.as_ref().map(|shown| shown.notice.clone()).or(hint);
        let said = notice.as_ref().map(|notice| {
            // Le bouton est loin au clavier : la touche se dit avec le message.
            let undo = shortcuts::of(Action::Undo).filter(|_| notice.undoes == Some(version));
            let undo = undo.map_or_else(String::new, |line| format!(" {} annule.", line.key()));
            let again =
                button.filter(|button| matches!(button, Pressed::File(file_texts::Button::Reopen, _)));
            let again = again.and_then(|_| shortcuts::of(Action::ReopenTab));
            let again = again.map_or_else(String::new, |line| format!(" {} rouvre.", line.key()));
            format!("{notice}{undo}{again}")
        });
        announce(ui, "message", ui.max_rect().min, &said.unwrap_or_default());
        let Some(notice) = notice else {
            self.place = None;
            return (None, false);
        };
        let undoes = notice.undoes == Some(version);
        let pressed = match button {
            Some(button) => Some(button),
            None => undoes.then_some(Pressed::Undo),
        };
        let has_button = pressed.is_some();
        let from = room.center_bottom() - ui.ctx().content_rect().center_bottom();
        let area = egui::Area::new(egui::Id::unique("Message"))
            .accessible_name("Message")
            .role(Role::Group)
            .order(egui::Order::Foreground)
            .anchor(Align2::CENTER_BOTTOM, from)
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
                let inner = frame
                    .show(ui, |ui| content(ui, palette, &notice, pressed, room.width()))
                    .inner;
                bound(ui);
                inner
            });
        if self.place.replace(area.response.rect) != Some(area.response.rect) {
            // Ce qui se pose au-dessus de lui en a besoin.
            ui.ctx().request_repaint();
        }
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
        if shown.left > 0.0 && !is_held || shown.left <= 0.0 && !shown.lingers {
            ui.ctx().request_repaint_after_secs(shown.left.max(0.0) as f32);
        }
        if clicked {
            self.shown = None;
        }
        (pressed.filter(|_| clicked), has_focus)
    }
}

/// Le dessin, la phrase et le bouton, dans cette largeur. Rend vrai s'il est cliqué, puis s'il a le clavier.
fn content(
    ui: &mut Ui,
    palette: &Palette,
    notice: &Notice,
    does: Option<Pressed>,
    room: f32,
) -> (bool, bool) {
    let shown = does.map(|does| match does {
        Pressed::Undo => Button::text("Annuler", Look::Framed)
            .with(Glyph::Undo)
            .tip("Annuler (Ctrl+Z)")
            .small(),
        Pressed::PutBack => Button::text(file_texts::Button::Cancel.text(), Look::Framed).small(),
        Pressed::File(button, _) => Button::text(button.text(), Look::Framed).small(),
        Pressed::Reveal => Button::text(exporting::texts::REVEAL, Look::Framed).small(),
    });
    let button = shown.as_ref().map_or(0.0, |button| button.needs(ui) + GAP);
    let undoes = matches!(does, Some(Pressed::Undo | Pressed::PutBack));
    let is_done = does == Some(Pressed::Reveal);
    let icon = if undoes || is_done { 16.0 + GAP } else { 0.0 };
    let room = room - 2.0 * EDGE - 26.0 - button - icon;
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
