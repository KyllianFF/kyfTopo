//! Le message bref en bas du plan, et son bouton : « Annuler » (planche 3D), ou celui d'une phrase sur un fichier (1G).

use crate::bar::EDGE;
use crate::echo;
use crate::theme::{Palette, TEXT, regular, shadow, strong};
use crate::widgets::{Button, Glyph, Look, SMALL_HEIGHT, announce, bound, panel_frame};
use eframe::egui::{
    self, Align2, Color32, Margin, Rect, Sense, Stroke, Ui, WidgetInfo, accesskit::Role, pos2,
    text::LayoutJob, vec2,
};
use kyf_app::exporting;
use kyf_app::file_texts::{self, Phrase};
use kyf_app::files::{RecentId, Work};
use kyf_app::plan::Version;
use kyf_app::shortcuts::{self, Action};
use kyf_app::tabs;
use kyf_app::texts::Notice;
use std::collections::VecDeque;

/// Temps à l'écran, en secondes, sans compter celui où le pointeur ou le clavier est dessus.
pub const STAYS: f64 = 5.0;
/// Celui qui sort un fichier de la Corbeille reste plus longtemps : après, il faut l'y chercher soi-même.
const RESTORES: f64 = 10.0;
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
    /// Copier la saisie que le tiroir n'a pas pu garder.
    CopyLost,
    /// Copier les textes de notes que le schéma a refusés.
    CopyUnkept,
}

/// Quand une phrase se dit, si une autre est à l'écran.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    /// Tout de suite, à sa place.
    Now,
    /// De même, mais elle laisse finir celle qui passe en dernier.
    Polite,
    /// Tout de suite, mais celle qui passe en dernier la redit : elle prend sa place.
    Repeated,
    /// Après toutes les autres. Rien d'autre ne le dira : si une autre passe devant, elle revient, une fois.
    Last,
}

impl Turn {
    /// Celui de cette phrase. Un échec n'attend pas.
    pub fn of(notice: &tabs::Notice) -> Self {
        match notice {
            tabs::Notice::Saved(_) => Self::Polite,
            tabs::Notice::AlreadyOpen(_) => Self::Repeated,
            tabs::Notice::VersionsStayed(..) | tabs::Notice::EraseCut(..) | tabs::Notice::Unshown => {
                Self::Last
            }
            _ => Self::Now,
        }
    }
}

struct Shown {
    notice: Notice,
    /// Son bouton, s'il ne vient pas du dessin.
    button: Option<Pressed>,
    /// Le temps passé, il attend encore le prochain geste.
    lingers: bool,
    turn: Turn,
    /// Le fichier dont elle parle, si elle peut cesser d'être vraie.
    about: Option<RecentId>,
    /// Elle est déjà revenue une fois.
    came_back: bool,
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

    /// Vrai s'il reste jusqu'à ce que l'on y réponde.
    fn stays(&self) -> bool {
        self.button == Some(Pressed::CopyUnkept)
    }
}

/// Le message à l'écran, s'il y en a un.
#[derive(Default)]
pub struct Notices {
    shown: Option<Shown>,
    /// « Annuler » d'une ligne retirée, quand un autre bouton est passé devant. Il revient ensuite, s'il lui reste du temps.
    behind: Option<Shown>,
    /// Un message sans bouton, arrivé pendant qu'une ligne se rendait encore, ou « est enregistré » : il attend son tour.
    next: Option<Shown>,
    /// Les phrases qui passent après toutes les autres, chacune à son tour.
    last: VecDeque<Shown>,
    /// Où il était à la dernière image.
    place: Option<Rect>,
    /// Ce qu'il disait, et son bouton. Une fois de plus à chaque changement.
    said: Option<(String, Option<Pressed>)>,
    number: u64,
}

impl Notices {
    /// Montre un message, à la place de l'autre ; sans bouton, il laisse passer celui qui peut rendre une ligne. `version` : l'état du document.
    pub fn say(&mut self, notice: Notice, version: Version) {
        self.put(notice, None, Some(version), Turn::Now, None);
    }

    /// Montre une phrase sur le fichier de cet onglet, à son tour.
    pub fn tell(&mut self, notice: &tabs::Notice, work: Work) {
        let about = match notice {
            tabs::Notice::EraseCut(_, file) | tabs::Notice::VersionsStayed(_, _, file) => Some(*file),
            _ => None,
        };
        self.phrase(file_texts::notice(notice), work, Turn::of(notice), about);
    }

    /// Montre une phrase qui n'est pas la réponse du disque.
    pub fn remind(&mut self, phrase: Phrase, work: Work) {
        self.phrase(phrase, work, Turn::Now, None);
    }

    fn phrase(&mut self, phrase: Phrase, work: Work, turn: Turn, about: Option<RecentId>) {
        let notice = Notice {
            before: "",
            name: phrase.name,
            text: phrase.text,
            undoes: None,
            removes: false,
        };
        let button = phrase.button.map(|button| Pressed::File(button, work));
        self.put(notice, button, None, turn, about);
    }

    /// Dit qu'un export est fait.
    pub fn exported(&mut self, phrase: Phrase) {
        let notice = Notice {
            before: "",
            name: phrase.name,
            text: phrase.text,
            undoes: None,
            removes: false,
        };
        self.put(notice, Some(Pressed::Reveal), None, Turn::Now, None);
    }

    /// Dit qu'une saisie n'a pas été gardée. Son bouton la copie.
    pub fn lost(&mut self, text: String) {
        let notice = Notice {
            before: "",
            name: None,
            text,
            undoes: None,
            removes: false,
        };
        self.put(notice, Some(Pressed::CopyLost), None, Turn::Now, None);
    }

    /// Dit qu'un texte de note n'a pas été gardé. Il reste à l'écran, ou y revient, tant que son bouton ne l'a pas copié.
    pub fn unkept(&mut self, text: String) {
        let notice = Notice {
            before: "",
            name: None,
            text,
            undoes: None,
            removes: false,
        };
        // Le même bouton copie aussi ceux d'avant.
        self.no_longer_unkept();
        self.put(notice, Some(Pressed::CopyUnkept), None, Turn::Now, None);
    }

    /// Plus aucun texte de note n'attend.
    pub fn no_longer_unkept(&mut self) {
        self.shown.take_if(|shown| shown.stays());
        self.last.retain(|shown| !shown.stays());
    }

    /// Vrai si son bouton copie encore une saisie perdue.
    pub fn copies_lost(&self) -> bool {
        let button = self.shown.as_ref().and_then(|shown| shown.button);
        button == Some(Pressed::CopyLost)
    }

    /// Dit qu'une ligne est partie de l'accueil. `lingers` : il dure deux fois plus, puis attend encore le prochain geste.
    /// Il remplace celui de la ligne d'avant : il les rend toutes.
    pub fn removed(&mut self, notice: Notice, lingers: bool) {
        self.behind = None;
        self.shown.take_if(|shown| shown.puts_back());
        self.put(notice, Some(Pressed::PutBack), None, Turn::Now, None);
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
        self.put(notice, None, None, Turn::Now, None);
    }

    /// La même chose, quand rien d'autre ne le redira : elle attend son tour, et aucun changement de schéma ne l'efface.
    pub fn insist(&mut self, notice: Notice) {
        self.put(notice, None, None, Turn::Last, None);
    }

    fn put(
        &mut self,
        notice: Notice,
        button: Option<Pressed>,
        version: Option<Version>,
        turn: Turn,
        about: Option<RecentId>,
    ) {
        let acts = button.is_some() || notice.undoes.is_some();
        let shown = Shown {
            notice,
            button,
            lingers: false,
            turn,
            about,
            came_back: false,
            version,
            left: match button {
                Some(Pressed::File(file_texts::Button::Restore, _)) => RESTORES,
                _ => STAYS,
            },
            before: None,
            was_held: false,
        };
        if turn == Turn::Last {
            // Plusieurs fichiers ouverts d'un coup : la même phrase ne se dit pas plusieurs fois de suite.
            let waits = self
                .last
                .iter()
                .chain(&self.shown)
                .any(|own| own.turn == turn && own.about.is_none() && own.notice == shown.notice);
            if waits {
                return;
            }
            for own in [&mut self.shown, &mut self.next] {
                own.take_if(|own| own.turn == Turn::Repeated);
            }
            self.last.push_back(shown);
            return;
        }
        match self.shown.take() {
            Some(own) if own.stays() => {
                self.shown = Some(shown);
                self.last.push_front(own);
            }
            Some(own) if own.puts_back() && acts => {
                (self.behind, self.shown) = (Some(own), Some(shown));
            }
            Some(own) if own.puts_back() || own.turn == Turn::Last && turn == Turn::Polite => {
                (self.shown, self.next) = (Some(own), Some(shown));
            }
            Some(own) if own.turn == Turn::Last => {
                // Elle reviendra le temps de se lire, une seule fois. « est enregistré », dit avant, ne se dit plus après.
                let again = (!own.came_back).then_some(Shown {
                    came_back: true,
                    left: STAYS,
                    before: None,
                    was_held: false,
                    ..own
                });
                (self.shown, self.next) = (Some(shown), None);
                if let Some(again) = again {
                    self.last.push_front(again);
                }
            }
            _ => self.shown = Some(shown),
        }
    }

    /// Vrai si un message est à l'écran, ou attend d'y être.
    pub fn is_shown(&self) -> bool {
        self.shown.is_some() || !self.last.is_empty()
    }

    /// Où il est, s'il a déjà été dessiné.
    pub fn place(&self) -> Option<Rect> {
        self.place.filter(|_| self.is_shown())
    }

    /// Efface le message, sauf s'il peut encore rendre une ligne, ou si rien d'autre ne le redira.
    pub fn clear(&mut self) {
        self.shown
            .take_if(|shown| !shown.puts_back() && !shown.stays() && shown.turn != Turn::Last);
        self.next.take_if(|next| next.version.is_some());
    }

    /// L'utilisateur efface ce fichier : ce qui en a été interrompu, ou y est resté, n'est plus vrai. Un autre du même nom garde sa phrase.
    pub fn withdraw(&mut self, file: RecentId) {
        self.shown.take_if(|shown| shown.about == Some(file));
        self.last.retain(|shown| shown.about != Some(file));
    }

    /// Une question est posée : le message attend la réponse sans se montrer, avec le temps qui lui reste.
    pub fn wait(&mut self, ui: &Ui) {
        announce(ui, "message", ui.max_rect().min, "");
        let all = [&mut self.shown, &mut self.behind, &mut self.next];
        for shown in all.into_iter().flatten().chain(&mut self.last) {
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
            let next = self.behind.take().or_else(|| self.next.take());
            self.shown = next.or_else(|| self.last.pop_front());
        }
    }

    /// Pose le message en bas de `room`, au milieu. `hint` : ce qui se dit quand il n'y en a pas,
    /// tant qu'il le faut. Rend le bouton cliqué, puis vrai s'il avait le clavier. `version` : le dessin que l'on voit. `None` quand une
    /// page le couvre : un geste du plan s'y raconte encore, mais ne s'y annule pas.
    pub fn show(
        &mut self,
        ui: &Ui,
        palette: &Palette,
        version: Option<Version>,
        hint: Option<Notice>,
        room: Rect,
    ) -> (Option<Pressed>, bool) {
        let now = ui.input(|input| input.time);
        let acts = |event: &egui::Event| {
            matches!(event, egui::Event::Key { .. } | egui::Event::PointerButton { .. })
        };
        let is_quiet = !ui.input(|input| input.events.iter().any(acts));
        let is_over = |shown: &Shown| {
            shown.left <= 0.0 && !shown.stays() && !(shown.lingers && (is_quiet || shown.was_held))
        };
        let is_past = |shown: &Shown| {
            let both = shown.version.zip(version);
            both.is_some_and(|(own, seen)| own != seen)
        };
        self.shown.take_if(|shown| is_past(shown) || is_over(shown));
        self.turn(ui, now);
        let button = self.shown.as_ref().and_then(|shown| shown.button);
        // Le nœud existe toujours : seul son changement est annoncé.
        let notice = self.shown.as_ref().map(|shown| shown.notice.clone()).or(hint);
        let undoes = version.is_some() && notice.as_ref().is_some_and(|notice| notice.undoes == version);
        let said = notice.as_ref().map(|notice| {
            // Le bouton est loin au clavier : la touche se dit avec le message.
            let undo = shortcuts::of(Action::Undo).filter(|_| undoes);
            let undo = undo.map_or_else(String::new, |line| format!(" {} annule.", line.key()));
            let again =
                button.filter(|button| matches!(button, Pressed::File(file_texts::Button::Reopen, _)));
            let again = again.and_then(|_| shortcuts::of(Action::ReopenTab));
            let again = again.map_or_else(String::new, |line| format!(" {} rouvre.", line.key()));
            format!("{notice}{undo}{again}")
        });
        announce(ui, "message", ui.max_rect().min, &said.unwrap_or_default());
        let Some(notice) = notice else {
            (self.place, self.said) = (None, None);
            return (None, false);
        };
        let pressed = match button {
            Some(button) => Some(button),
            None => undoes.then_some(Pressed::Undo),
        };
        let has_button = pressed.is_some();
        let own = egui::Id::unique("Message");
        let said = Some((notice.to_string(), pressed));
        let comes = self.said != said;
        (self.said, self.number) = (said, self.number + u64::from(comes));
        echo::shows(ui.ctx(), own, Some(own.with(self.number)));
        let from = room.center_bottom() - ui.ctx().content_rect().center_bottom();
        let area = egui::Area::new(own)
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
                (inner, ui.is_sizing_pass())
            });
        let ((clicked, has_focus), is_sizing) = area.inner;
        // Le clic de cette image allait au message d'avant.
        let clicked = clicked && !comes;
        if is_sizing {
            // Il se mesure : il n'est pas encore à sa place.
            self.place = None;
            ui.ctx().request_repaint();
        } else if self.place.replace(area.response.rect) != Some(area.response.rect) {
            // Ce qui se pose au-dessus de lui en a besoin.
            ui.ctx().request_repaint();
        }
        let Some(shown) = &mut self.shown else {
            return (None, false);
        };
        // Le temps s'arrête tant que l'on est dessus.
        let is_held = has_focus || area.response.contains_pointer();
        let before = shown.before.replace(now).unwrap_or(now);
        if !std::mem::replace(&mut shown.was_held, is_held) {
            shown.left -= now - before;
        }
        if !shown.stays() && (shown.left > 0.0 && !is_held || shown.left <= 0.0 && !shown.lingers) {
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
        Pressed::CopyLost | Pressed::CopyUnkept => Button::text("Copier", Look::Framed).small(),
        Pressed::Reveal => Button::text(exporting::texts::REVEAL, Look::Framed).small(),
    });
    let button = shown.as_ref().map_or(0.0, |button| button.needs(ui) + GAP);
    let removes = does == Some(Pressed::PutBack) || does == Some(Pressed::Undo) && notice.removes;
    let is_done = does == Some(Pressed::Reveal);
    let icon = if removes || is_done { 16.0 + GAP } else { 0.0 };
    // Le cadre : ses marges et son trait.
    let frame = if does.is_some() { 19.0 } else { 26.0 };
    let room = room - 2.0 * EDGE - frame - button - icon;
    let mut job = LayoutJob::default();
    job.wrap.max_width = room.min(WIDTH);
    let mut write = |text: &str, font| {
        job.append(text, 0.0, egui::TextFormat::simple(font, Color32::PLACEHOLDER));
    };
    if !notice.before.is_empty() {
        write(notice.before, regular(TEXT));
    }
    if let Some(name) = &notice.name {
        write(name, strong(TEXT));
    }
    write(&notice.text, regular(TEXT));
    let galley = ui.painter().layout_job(job);
    let height = galley.size().y.max(SMALL_HEIGHT);
    // Sur deux lignes dans une petite fenêtre, il va d'un bord à l'autre.
    let is_wide = galley.rows.len() > 1 && room < WIDTH;
    let width = icon + if is_wide { room } else { galley.size().x } + button;
    let (rect, text) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    text.widget_info(|| WidgetInfo::labeled(Role::Label, true, notice.to_string()));
    if removes || is_done {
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

#[cfg(test)]
mod tests {
    use super::*;
    use kyf_app::files::Failure;
    use kyf_app::session::Session;
    use kyf_app::tabs::Notice as Said;

    /// Ce qui arrive : une phrase sur un fichier, un geste sur le plan, ou une ligne retirée de l'accueil.
    enum Come {
        File(Said),
        Plan,
        Removed,
        /// Un autre onglet se montre.
        Clear,
        /// Ce fichier s'efface.
        Erase(RecentId),
        Nothing,
    }

    /// Dit tout cela, à une demi-seconde d'écart, puis laisse passer le temps. Rend ce qui s'est vu, dans l'ordre, et combien de
    /// demi-secondes.
    fn seen(all: Vec<Come>) -> Vec<(String, usize)> {
        let halves = |(text, images): (String, usize)| (text, images.div_ceil(5).min(10));
        counted(all).into_iter().map(halves).collect()
    }

    /// Pareil, en images.
    fn counted(all: Vec<Come>) -> Vec<(String, usize)> {
        let ctx = egui::Context::default();
        crate::theme::install(&ctx);
        let palette = Palette::of(egui::Theme::Light);
        let version = Session::new(crate::app::Sample::Empty.document()).version();
        let (mut notices, mut seen) = (Notices::default(), Vec::<(String, usize)>::new());
        let mut all = all.into_iter();
        for step in 0..400 {
            if step % 5 == 0 {
                let plain = |text: &str| Notice {
                    before: "",
                    name: None,
                    text: text.to_owned(),
                    undoes: None,
                    removes: false,
                };
                match all.next() {
                    Some(Come::File(said)) => {
                        notices.tell(&said, Work::start());
                    }
                    Some(Come::Plan) => notices.say(plain("geste"), version),
                    Some(Come::Removed) => notices.removed(plain("retiré"), false),
                    Some(Come::Clear) => notices.clear(),
                    Some(Come::Erase(file)) => notices.withdraw(file),
                    Some(Come::Nothing) | None => {}
                }
            }
            let input = egui::RawInput {
                time: Some(f64::from(step) / 10.0),
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(800.0, 600.0))),
                ..Default::default()
            };
            let mut drawn = ctx.run_ui(input, |ui| {
                notices.show(ui, &palette, Some(version), None, ui.max_rect());
            });
            drawn.textures_delta.clear();
            let now = notices.shown.as_ref().map(|shown| shown.notice.to_string());
            match (now, seen.last_mut()) {
                (Some(now), Some((last, images))) if now == *last => *images += 1,
                (Some(now), _) => seen.push((now, 1)),
                (None, _) => {}
            }
        }
        seen
    }

    /// Des clics au milieu de « Annuler », chacun à son heure. Le message arrive à 1 seconde, et un autre à 3. Rend ceux qui l'ont eu.
    fn clicked(all: &[f64]) -> Vec<f64> {
        let ctx = egui::Context::default();
        crate::theme::install(&ctx);
        let palette = Palette::of(egui::Theme::Light);
        let version = Session::new(crate::app::Sample::Empty.document()).version();
        let (mut notices, mut got) = (Notices::default(), Vec::new());
        // Là où sera le bouton, à droite du message.
        let at = pos2(440.0, 580.0);
        for step in 0..300 {
            let time = f64::from(step) / 50.0;
            if step == 50 || step == 150 {
                let text = if step == 50 { "retiré" } else { "enlevé" };
                let notice = Notice {
                    before: "",
                    name: None,
                    text: text.to_owned(),
                    undoes: None,
                    removes: false,
                };
                notices.removed(notice, true);
            }
            let button = |pressed| egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            let is = |wanted: f64| all.iter().any(|one| (one + wanted - time).abs() < 0.001);
            let events = if is(0.0) {
                vec![button(true)]
            } else if is(0.02) {
                vec![button(false)]
            } else {
                Vec::new()
            };
            let input = egui::RawInput {
                time: Some(time),
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(800.0, 600.0))),
                events,
                ..Default::default()
            };
            let mut drawn = ctx.run_ui(input, |ui| {
                if notices
                    .show(ui, &palette, Some(version), None, ui.max_rect())
                    .0
                    .is_some()
                {
                    got.push(time - 0.02);
                }
            });
            drawn.textures_delta.clear();
        }
        got.iter().map(|time| (time * 100.0).round() / 100.0).collect()
    }

    /// « Annuler » arrive sous la souris : le second clic d'un double clic n'y répond pas, un clic voulu, si.
    #[test]
    fn un_message_ne_prend_pas_le_second_clic() {
        assert!(clicked(&[0.9, 1.1]).is_empty());
        assert_eq!(clicked(&[0.9, 1.5]), [1.5]);
        assert_eq!(clicked(&[1.5]), [1.5]);
        // L'autre message le remplace entre les deux clics, puis à l'image même du relâcher.
        assert_eq!(clicked(&[2.94, 3.1]), [2.94]);
        assert!(clicked(&[2.98]).is_empty());
        assert_eq!(clicked(&[2.98, 3.6]), [3.6]);
    }

    fn stayed() -> Said {
        Said::VersionsStayed("Copie".to_owned(), false, file("Plan"))
    }

    fn file(name: &str) -> RecentId {
        RecentId::of(std::path::Path::new(name))
    }

    fn failed() -> Said {
        Said::Failed("Copie".to_owned(), Failure::Crash)
    }

    fn text(said: &Said) -> String {
        let phrase = file_texts::notice(said);
        format!("{}{}", phrase.name.unwrap_or_default(), phrase.text)
    }

    /// Cette phrase peut attendre : elle n'efface ni « Rouvrir », ni un échec, ni ce qui se rend, et se dit après.
    #[test]
    fn des_versions_restees_se_disent_apres_le_reste() {
        let name = || "Copie".to_owned();
        let others = [
            Said::Waiting(name()),
            Said::ClosedUnsaved(name(), Failure::Crash),
            Said::InClear(name()),
            Said::Saved(name()),
            failed(),
        ];
        for other in others {
            let own = text(&other);
            let told = seen(vec![Come::File(other), Come::File(stayed())]);
            assert_eq!(told, [(own, 10), (text(&stayed()), 10)]);
        }
        // Elle redit celle-ci, et prend sa place.
        let open = Said::AlreadyOpen(name());
        let own = text(&open);
        let told = seen(vec![Come::File(open), Come::File(stayed())]);
        assert_eq!(told, [(own, 1), (text(&stayed()), 10)]);
        let open = Said::AlreadyOpen(name());
        let told = seen(vec![Come::Removed, Come::File(open), Come::File(stayed())]);
        assert_eq!(told, [("retiré".to_owned(), 10), (text(&stayed()), 10)]);
        let expected = [
            ("retiré".to_owned(), 10),
            (text(&failed()), 10),
            (text(&stayed()), 10),
        ];
        let told = seen(vec![Come::Removed, Come::File(failed()), Come::File(stayed())]);
        assert_eq!(told, expected);
        let told = seen(vec![Come::Removed, Come::File(stayed()), Come::File(failed())]);
        assert_eq!(told, expected);
    }

    /// Pendant qu'elle se lit, seul « est enregistré » attend. Le reste passe devant, et elle revient.
    #[test]
    fn un_echec_n_attend_pas_des_versions_restees() {
        let name = || "Copie".to_owned();
        let saved = || Said::Saved("Autre".to_owned());
        let stay = |halves: usize| (text(&stayed()), halves);
        let told = seen(vec![Come::File(stayed()), Come::File(saved())]);
        assert_eq!(told, [stay(10), (text(&saved()), 10)]);
        for other in [
            failed(),
            Said::Blocked(name()),
            Said::InClear(name()),
            Said::Waiting(name()),
        ] {
            let own = text(&other);
            let told = seen(vec![Come::File(stayed()), Come::File(other)]);
            assert_eq!(told, [stay(1), (own, 10), stay(10)]);
        }
        let told = seen(vec![Come::File(stayed()), Come::Plan]);
        assert_eq!(told, [stay(1), ("geste".to_owned(), 10), stay(10)]);
        // Un seul retour : elle ne revient pas entre deux gestes tant que l'on dessine.
        let mut all = vec![Come::File(stayed()), Come::Plan];
        for _ in 0..3 {
            all.extend((0..11).map(|_| Come::Nothing));
            all.push(Come::Plan);
        }
        let gesture = || ("geste".to_owned(), 10);
        assert_eq!(seen(all), [stay(1), gesture(), stay(2), gesture()]);
        // Un échec s'est vu, même si autre chose s'enregistre ensuite.
        let told = seen(vec![
            Come::File(stayed()),
            Come::File(failed()),
            Come::File(saved()),
        ]);
        assert_eq!(
            told,
            [stay(1), (text(&failed()), 1), (text(&saved()), 10), stay(10)]
        );
        // Un enregistrement d'avant l'échec ne se raconte pas après lui.
        let told = seen(vec![
            Come::File(stayed()),
            Come::File(saved()),
            Come::File(failed()),
        ]);
        assert_eq!(told, [stay(2), (text(&failed()), 10), stay(10)]);
    }

    /// Deux phrases que rien d'autre ne redira : chacune a son tour, et un autre onglet qui se montre n'en efface aucune.
    #[test]
    fn deux_phrases_qui_attendent_se_disent_toutes() {
        let cut = |name: &str| Said::EraseCut(name.to_owned(), file(name));
        let whole = |said: &Said| (text(said), 10);
        let all = [stayed(), cut("Un"), cut("Deux")];
        for turn in 0..3 {
            let mut all = all.clone();
            all.rotate_left(turn);
            let told = seen(all.iter().cloned().map(Come::File).collect());
            assert_eq!(told, all.each_ref().map(whole));
            let mut comes: Vec<Come> = all.iter().cloned().map(Come::File).collect();
            comes.push(Come::Clear);
            assert_eq!(seen(comes), all.each_ref().map(whole));
            // Un échec passe devant, et la première revient avant les autres.
            let mut comes: Vec<Come> = all.iter().cloned().map(Come::File).collect();
            comes.push(Come::File(failed()));
            let mut expected = vec![(text(&all[0]), 3), whole(&failed())];
            expected.extend(all.each_ref().map(whole));
            assert_eq!(seen(comes), expected);
        }
    }

    /// Deux fichiers du même nom, dans deux dossiers : effacer l'un ne retire pas la phrase de l'autre, à l'écran ou en attente.
    #[test]
    fn un_effacement_fini_ne_retire_que_sa_phrase() {
        let cut = |folder: &str| Said::EraseCut("Lab".to_owned(), file(folder));
        let whole = (text(&cut("a")), 10);
        // Celle qui se voit laisse sa place à l'autre, qui dit la même chose.
        let both = || vec![Come::File(cut("a")), Come::File(cut("b"))];
        for (gone, halves) in [("a", 12), ("b", 10), ("c", 20)] {
            let mut comes = both();
            comes.push(Come::Erase(file(gone)));
            let phrase = text(&cut("a"));
            let mut images = 0;
            for (said, one) in counted(comes) {
                assert_eq!(said, phrase);
                images += one;
            }
            assert_eq!(images / 5, halves, "{gone}");
        }
        assert_eq!(seen(vec![Come::File(cut("a"))]), [whole]);
    }
}
