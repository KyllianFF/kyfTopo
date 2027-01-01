//! Les textes et les notes : les poser, les écrire à leur place, les régler (planche 2L).

use super::App;
use crate::bar::Bars;
use crate::input;
use crate::notes::Pick;
use crate::rename::NoteChange;
use crate::writing::{Home, Then, Written};
use eframe::egui::{Context, Ui};
use kyf_app::model::{NoteKind, ObjectId};
use kyf_app::session::{Pen, Refused};
use kyf_app::shortcuts::Action;
use kyf_app::{details, note_texts, texts};

impl App {
    /// Fait ce que demande le menu « Texte ».
    pub(super) fn take_note(&mut self, ui: &Ui, (kind, is_by_key): Pick, bars: &Bars) {
        self.keep_typing(ui.ctx());
        self.put_away();
        self.notices.clear();
        if is_by_key {
            input::spend_enter(ui.ctx());
            self.pose_with(
                ui,
                |tools, session| tools.write_in_sight(kind, session),
                false,
                bars,
            );
            return;
        }
        let session = self.open.session_mut();
        // La reprendre dans le menu ne la repose pas.
        self.tools.disarm(session);
        self.tools.take_note(kind, session);
    }

    /// Ouvre le texte de cette note. Faux si ce n'en est pas une.
    pub(super) fn write_note(&mut self, ctx: &Context, id: &ObjectId, bars: &Bars) -> bool {
        let Some((pen, text)) = self.session().pen(id) else {
            return false;
        };
        self.session_mut().select_only([id.clone()]);
        self.session_mut().go_to(Some(id), bars.insets());
        self.begin_note(ctx, pen, text);
        true
    }

    /// Ouvre le champ.
    pub(super) fn begin_note(&mut self, ctx: &Context, pen: Pen, text: String) {
        self.keep_note(ctx);
        self.catalog.close();
        self.insert.close();
        self.rename.close();
        self.notices.clear();
        if pen.note.is_none() {
            self.session_mut().select(None);
        }
        let note = pen.note.clone();
        self.session_mut().set_writing(note.as_ref());
        let home = self.home();
        self.writing.open(ctx, pen, text, home);
        ctx.request_repaint();
    }

    fn home(&self) -> Home {
        let page = self.session().document().pages().get(self.session().page());
        (self.open.shown(), page.map(|page| page.id.clone()))
    }

    /// Garde le texte que l'on écrit, comme un clic ailleurs.
    pub(super) fn keep_note(&mut self, ctx: &Context) {
        if let Some(written) = self.writing.leave(ctx, usize::MAX) {
            self.end_note(written, ctx);
        }
    }

    /// Écrit ce texte dans le schéma. Refusé, il se copie depuis un message qui l'attend : rien ne se perd. Rend la note, si elle est là.
    pub(super) fn end_note(&mut self, written: Written, ctx: &Context) -> Option<ObjectId> {
        let Written { pen, text, home, .. } = written;
        self.session_mut().set_writing(None);
        ctx.request_repaint();
        let is_home = home == self.home();
        let is_known = pen
            .note
            .as_ref()
            .is_none_or(|note| self.session().note(note).is_some());
        if !(is_home && is_known) {
            self.lose_note(text, false);
            return None;
        }
        match self.session_mut().write(&pen, &text) {
            Ok(report) => {
                if let Some(report) = &report
                    && let Some(notice) = texts::removed(report, self.session().version())
                {
                    self.say(notice);
                }
                let drawn = report.and_then(|report| report.drawn.first().cloned());
                drawn
                    .or(pen.note)
                    .filter(|note| self.session().note(note).is_some())
            }
            Err(Refused::ReadOnly) => {
                self.lose_note(text, true);
                None
            }
            Err(refused) => {
                self.lose_note_text(texts::refused(&refused).to_string(), text);
                None
            }
        }
    }

    fn lose_note(&mut self, text: String, is_locked: bool) {
        if text.trim().is_empty() {
            return;
        }
        let first = text.lines().find(|line| !line.trim().is_empty());
        let first = first.unwrap_or_default().trim();
        let why = if is_locked {
            details::not_kept_read_only(first)
        } else {
            details::not_kept(first)
        };
        self.lose_note_text(why, text);
    }

    /// Dit pourquoi ce texte n'est pas dans le schéma, et le garde jusqu'à ce qu'il soit copié.
    fn lose_note_text(&mut self, why: String, text: String) {
        self.unkept.push(text);
        self.notices.unkept(why);
    }

    /// Le champ où l'on écrit, et ce qu'il demande.
    pub(super) fn show_note(&mut self, ui: &Ui, palette: &crate::theme::Palette, bars: &Bars) {
        let all = ui.max_rect();
        let free = super::between(all, bars);
        let session = self.open.session();
        let done = self.writing.show(ui, palette, session, (all.min, free));
        let done = done.or_else(|| self.writing.sweep(ui.ctx()));
        if let Some(written) = done {
            let then = written.then;
            let note = self.end_note(written, ui.ctx());
            if let Some(note) = note.filter(|_| then == Then::Back) {
                self.give_keyboard(ui, &note, bars);
            }
        }
        if let Some(signs) = self.writing.take_refused() {
            self.say(note_texts::too_long(signs));
        }
    }

    /// Échap : l'ancien texte revient. Faux si l'on n'écrivait pas.
    pub(super) fn drop_note(&mut self, ui: &Ui, bars: &Bars) -> bool {
        let Some(note) = self.writing.close() else {
            return false;
        };
        self.session_mut().set_writing(None);
        if let Some(note) = note {
            self.give_keyboard(ui, &note, bars);
        }
        ui.ctx().request_repaint();
        true
    }

    /// Ce que demande la petite barre d'une note.
    pub(super) fn change_note(&mut self, ui: &Ui, change: NoteChange, bars: &Bars) {
        match change {
            NoteChange::Remove => self.act(Action::Delete, bars, ui),
            NoteChange::Write => {
                input::spend_enter(ui.ctx());
                self.act(Action::Rename, bars, ui);
            }
            NoteChange::Kind(kind) => self.set_note_kind(kind, ui.ctx()),
        }
    }

    /// Donne cette sorte aux notes choisies.
    pub(super) fn set_note_kind(&mut self, kind: NoteKind, ctx: &Context) {
        if let Err(refused) = self.session_mut().set_note_kind(kind) {
            self.refuse(&refused, ctx);
        }
        ctx.request_repaint();
    }

    /// Montre une note trouvée. Faux si ce n'en est pas une.
    pub(super) fn go_to_note(&mut self, id: &ObjectId, ctx: &Context) -> bool {
        let document = self.session().document();
        let Some(note) = document.notes().iter().find(|note| note.id == *id) else {
            return false;
        };
        if let Some(page) = document.page_rank(note.page.as_ref()) {
            self.turn_page(page, ctx);
        }
        self.session_mut().reveal_note(id);
        true
    }
}
