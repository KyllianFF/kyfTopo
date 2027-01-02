//! Les textes de notes que leur schéma a refusés : un message les garde, et fermer demande d'abord ce qu'ils deviennent.

use super::App;
use crate::input;
use crate::writing::{self, Home};
use eframe::egui::{Context, ViewportCommand};
use kyf_app::file_texts::{self, Asked, Button};
use kyf_app::files::Work;
use kyf_app::session::Pen;
use kyf_app::tabs::Question;
use std::time::Duration;

/// Un texte refusé. Il n'est qu'ici.
pub(super) struct Refused {
    pub text: String,
    /// Ce que dit son message.
    pub why: String,
    pub pen: Pen,
    /// Là où il s'écrivait.
    pub home: Home,
}

/// Ce que l'on ferme.
enum Closing {
    /// kyfTopo.
    All,
    Tabs(Vec<Work>),
}

impl Closing {
    fn takes(&self, one: &Refused) -> bool {
        match self {
            Self::All => true,
            Self::Tabs(works) => one.home.0.is_some_and(|work| works.contains(&work)),
        }
    }
}

/// Les textes refusés, et la fermeture qui attend de savoir quoi en faire.
#[derive(Default)]
pub(super) struct RefusedTexts {
    all: Vec<Refused>,
    closing: Option<Closing>,
    /// On a demandé à copier, et rien n'est copié.
    is_stuck: bool,
}

impl RefusedTexts {
    /// Ceux que cette fermeture perdrait.
    fn lost(&self) -> impl Iterator<Item = &Refused> {
        let closing = self.closing.as_ref();
        let all = self.all.iter();
        all.filter(move |one| closing.is_some_and(|closing| closing.takes(one)))
    }

    /// La question à poser, s'il y en a une. Elle parle du dernier.
    pub fn question(&self) -> Option<Question> {
        Some(Question::Text {
            work: self.lost().last()?.home.0?,
            quits: matches!(self.closing, Some(Closing::All)),
            is_stuck: self.is_stuck,
        })
    }

    /// Ses mots.
    pub fn asked(&self) -> Asked {
        let texts: Vec<&str> = self.lost().map(|one| one.text.as_str()).collect();
        file_texts::leave_text(&texts, self.is_stuck)
    }
}

fn joined<'a>(all: impl Iterator<Item = &'a Refused>) -> String {
    all.map(|one| one.text.as_str()).collect::<Vec<_>>().join("\n\n")
}

impl App {
    /// La question due : un texte refusé passe devant celles des fichiers.
    pub(super) fn question(&self, now: Duration) -> Option<Question> {
        let text = self.refused_texts.question();
        text.or_else(|| self.open.tabs.question(now))
    }

    /// Garde ce texte, et le dit.
    pub(super) fn refuse_text(&mut self, refused: Refused) {
        self.refused_texts.all.push(refused);
        self.tell_refused();
    }

    /// Le message du dernier texte refusé. Plus aucun : il s'en va.
    fn tell_refused(&mut self) {
        match self.refused_texts.all.last() {
            Some(last) => self.notices.unkept(last.why.clone()),
            None => self.notices.no_longer_unkept(),
        }
    }

    /// « Copier », dans ce message : tous les textes refusés.
    pub(super) fn copy_refused(&mut self, ctx: &Context) {
        let all = &self.refused_texts.all;
        if self.files.dialogs.copy(ctx, &joined(all.iter())) {
            self.refused_texts.all.clear();
        } else {
            self.notices.unkept(file_texts::not_copied());
        }
        ctx.request_repaint();
    }

    /// Avant de fermer kyfTopo. Vrai s'il faut d'abord répondre : la fenêtre reste.
    pub(super) fn holds_window(&mut self, ctx: &Context) -> bool {
        if self.refused_texts.all.is_empty() {
            return false;
        }
        self.ask_about_texts(Closing::All, ctx);
        // Demandée depuis la barre des tâches, la fenêtre est peut-être réduite, et personne ne présente en fermant.
        self.call_window();
        self.stop_presenting(ctx);
        ctx.send_viewport_cmd(ViewportCommand::CancelClose);
        true
    }

    /// Ferme ces onglets. Ceux dont un texte a été refusé demandent d'abord.
    pub(super) fn close_tabs(&mut self, works: Vec<Work>, now: Duration, ctx: &Context) {
        let all = &self.refused_texts.all;
        let asks = |work: &Work| all.iter().any(|one| one.home.0 == Some(*work));
        let (asks, free): (Vec<_>, Vec<_>) = works.into_iter().partition(asks);
        for work in free {
            self.open.tabs.close(work, now);
        }
        if !asks.is_empty() {
            self.ask_about_texts(Closing::Tabs(asks), ctx);
        }
    }

    fn ask_about_texts(&mut self, closing: Closing, ctx: &Context) {
        (self.refused_texts.closing, self.refused_texts.is_stuck) = (Some(closing), false);
        self.expect_answer();
        ctx.request_repaint();
    }

    /// Fait ce que dit ce bouton.
    pub(super) fn answer_text(&mut self, button: Button, now: Duration, ctx: &Context) {
        if let Button::CopyText(_) = button
            && !self.files.dialogs.copy(ctx, &joined(self.refused_texts.lost()))
        {
            self.refused_texts.is_stuck = true;
            self.expect_answer();
            return;
        }
        let Some(closing) = self.refused_texts.closing.take() else {
            return;
        };
        if !matches!(button, Button::CopyText(_) | Button::LoseText(_)) {
            self.return_to_text(&closing, now, ctx);
            return;
        }
        self.refused_texts.all.retain(|one| !closing.takes(one));
        self.tell_refused();
        match closing {
            Closing::All => self.begin_leaving(ctx, now),
            Closing::Tabs(works) => self.close_tabs(works, now, ctx),
        }
    }

    /// Rouvre le champ, là où il était, avec le texte refusé. Sa note a pu partir : terminer en posera une autre.
    fn return_to_text(&mut self, closing: &Closing, now: Duration, ctx: &Context) {
        let all = &mut self.refused_texts.all;
        let Some(rank) = all.iter().rposition(|one| closing.takes(one)) else {
            return;
        };
        let Some(work) = all[rank]
            .home
            .0
            .filter(|work| self.open.tabs.get(*work).is_some())
        else {
            // Son onglet n'est plus là : il reste à le copier, depuis son message.
            return;
        };
        let Refused {
            text, mut pen, home, ..
        } = all.remove(rank);
        self.tell_refused();
        self.home.close();
        self.drop_settings();
        if self.open.shown() != Some(work) {
            self.leave_plan(ctx);
            self.open.tabs.show(work, now);
        }
        let session = self.open.session_mut();
        let pages = session.document().pages();
        if let Some(page) = pages.iter().position(|page| home.1.as_ref() == Some(&page.id)) {
            session.go_to_page(page);
        }
        pen.note.take_if(|note| session.note(note).is_none());
        // Entrée a répondu : elle ne va pas à la ligne dans le champ.
        input::spend_enter(ctx);
        self.begin_note(ctx, pen, text);
        // La question est encore à l'écran : egui refuse le clavier à ce qui est derrière jusqu'à l'image suivante.
        self.give_back_keyboard(writing::id(), false);
    }
}
