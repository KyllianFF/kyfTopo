//! « Redresser… » et « Ranger par rôle… » dans la fenêtre : lancer le calcul, montrer l'aperçu, et faire ce que l'on y répond.

use super::App;
use crate::banner;
use crate::bar::{BETWEEN, Bars, EDGE, State};
use crate::theme::Palette;
use crate::tidying::{Answer, End};
use eframe::egui::{Context, Popup, Ui};
use kyf_app::tidy::{self, Order, Tidy};

impl App {
    /// Demande de remettre en ordre ce qui est choisi, ou toute la page.
    pub(super) fn tidy(&mut self, how: Tidy, ctx: &Context) {
        // Une saisie en cours change le schéma : elle s'écrit d'abord.
        self.keep_typing(ctx);
        self.notices.clear();
        match Order::new(self.session(), how) {
            Ok(order) => {
                if !self.tidying.start(ctx, order) {
                    self.say(tidy::failed());
                }
            }
            Err(refused) => self.refuse(&refused, ctx),
        }
        ctx.request_repaint();
    }

    /// Prend le résultat du calcul, s'il vient d'arriver.
    fn take_tidied(&mut self, ctx: &Context) {
        // Un geste ou une question passe d'abord : l'aperçu l'interromprait.
        if self.asks() || self.tools.is_busy() {
            return;
        }
        // Le schéma a changé pendant le calcul : il reprend sur ce qu'il est devenu.
        match self.tidying.follow(ctx, self.open.session()) {
            Ok(true) => {}
            Ok(false) => self.say(tidy::failed()),
            Err(refused) => self.refuse(&refused, ctx),
        }
        match self.tidying.poll() {
            None => {}
            Some(End::Failed) => self.say(tidy::failed()),
            Some(End::Refused(refused)) => self.refuse(&refused, ctx),
            Some(End::Ready(preview)) => {
                if let Some(notice) = preview.nothing() {
                    self.say(notice);
                    return;
                }
                let before = ctx.memory(|memory| memory.focused());
                Popup::close_all(ctx);
                self.leave_plan(ctx);
                if preview.holds(self.session()) {
                    self.tidying.open(*preview, before);
                    return;
                }
                // Ce qui s'écrivait encore vient de changer le schéma.
                match Order::again(self.session(), preview.wish()) {
                    Ok(order) => {
                        if !order.is_some_and(|order| self.tidying.start(ctx, order)) {
                            self.say(tidy::failed());
                        }
                    }
                    Err(refused) => self.refuse(&refused, ctx),
                }
            }
        }
    }

    /// Dessine l'aperçu à la place du plan et de ses barres. Faux s'il n'y en a pas : le plan se dessine comme d'habitude.
    pub(super) fn show_tidied(&mut self, ui: &mut Ui, palette: &Palette) -> bool {
        self.take_tidied(ui.ctx());
        let Some(holds) = self.tidying.holds(self.session()) else {
            self.tidying.give_keyboard_back(ui.ctx());
            return false;
        };
        // Un autre schéma ou une autre page se voit, celui-ci a changé, ou il ne se modifie plus.
        if !holds || !self.session().changes() {
            self.tidying.close();
            self.tidying.give_keyboard_back(ui.ctx());
            return false;
        }
        self.compute(ui.ctx());
        banner::say(ui, None);
        let is_asking = self.asks();
        let bars = Bars::new(ui, self.open.session());
        let answer = self.tidying.show(ui, palette, &bars, is_asking);
        let state = State {
            session: self.open.session(),
            tool: self.tools.tool(),
            adds: false,
            links: false,
            relates: false,
            word: self.tools.word(),
            traces: false,
            pattern: self.tools.pattern(),
            writes: false,
            note: self.tools.note_kind(),
            reviews: false,
            leaves_review: false,
            types: false,
            legend: false,
            pages: false,
            leaves_pages: false,
        };
        bars.show_still(ui, palette, &state);
        if is_asking {
            self.notices.wait(ui);
        } else {
            let room = ui
                .max_rect()
                .with_max_y(self.tidying.top(ui) - BETWEEN)
                .shrink2([EDGE, 0.0].into());
            let (pressed, _) = self.notices.show(ui, palette, None, None, room);
            self.answer_message(pressed, ui.ctx());
        }
        self.show_title(ui, palette, false, None);
        match answer {
            Some(Answer::Keep) => {
                match self.tidying.keep(self.open.session_mut()) {
                    Ok(notice) => _ = notice.map(|notice| self.say(notice)),
                    Err(refused) => self.refuse(&refused, ui.ctx()),
                }
                self.tidying.close();
                ui.ctx().request_repaint();
            }
            Some(Answer::Refuse) => {
                self.tidying.close();
                ui.ctx().request_repaint();
            }
            Some(Answer::Angled) => {
                self.tidying.show_angled();
                ui.ctx().request_repaint();
            }
            None => {}
        }
        self.show_asking(ui, palette);
        let focused = ui.memory(|memory| memory.focused());
        self.keyboard = focused.map(|id| (id, ui.ctx().text_edit_focused()));
        self.compute(ui.ctx());
        self.turn_again(ui.ctx());
        true
    }

    /// Dit qu'un rangement se calcule encore, au-dessus d'un message s'il y en a un.
    pub(super) fn wait_for_tidying(&mut self, ui: &Ui, palette: &Palette, bars: &Bars) {
        let all = ui.max_rect();
        let bottom = all.bottom() - self.message_bottom(bars, true);
        let said = self.notices.place().map(|place| place.top() - BETWEEN);
        let center = all.center().x - bars.right() / 2.0;
        self.tidying
            .wait(ui, palette, center, said.map_or(bottom, |said| said.min(bottom)));
    }
}
