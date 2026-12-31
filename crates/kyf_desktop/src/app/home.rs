//! L'accueil dans la fenêtre : quand il se montre, et ce qu'il fait faire.

use super::App;
use crate::banner;
use crate::bar::EDGE;
use crate::home::{Act, Ask, Key, Message, See};
use crate::notice::Pressed;
use crate::strip;
use crate::theme::Palette;
use eframe::egui::{Context, Ui};
use kyf_app::files::{Leftover, RecentId, shown_path};
use kyf_app::home_texts;
use kyf_app::shortcuts::Action;
use kyf_app::tabs::Which;
use kyf_app::texts::Notice;

impl App {
    /// Vrai si l'accueil se voit.
    pub fn is_home(&self) -> bool {
        self.home.is_open()
    }

    /// Mène à l'accueil. Les schémas restent ouverts, chacun au même endroit de son plan.
    pub fn go_home(&mut self, ctx: &Context) {
        self.leave_plan(ctx);
        eframe::egui::Popup::close_all(ctx);
        self.arrive_home(true);
        ctx.request_repaint();
    }

    /// Montre l'accueil, sa liste relue. `returns` : on vient d'un schéma.
    pub(super) fn arrive_home(&mut self, returns: bool) {
        if !self.home.is_open() {
            self.open.tabs.seek_recents();
            self.home.open(returns);
        }
    }

    /// Dessine l'accueil à la place du plan.
    pub(super) fn show_home(&mut self, ui: &mut Ui, palette: &Palette) {
        // Un plan en cours de calcul finit derrière.
        self.compute(ui.ctx());
        banner::say(ui, None);
        let is_asking = self.asks();
        let version = self.session().version();
        let (open, home) = (&self.open, &mut self.home);
        let (models, gone) = (&mut self.start.models, &self.gone);
        let message = match (self.notices.is_shown(), self.notices.place()) {
            (true, Some(place)) => Message::At(place),
            (true, None) => Message::Coming,
            (false, _) => Message::None,
        };
        let asks = open.dated(|clock| {
            let mut see = See {
                tabs: &open.tabs,
                models,
                clock,
                hidden: gone,
                is_asking,
                message,
            };
            home.show(ui, palette, &mut see)
        });
        if is_asking {
            self.notices.wait(ui);
        } else {
            let room = ui.max_rect();
            let room = room.with_max_y(room.bottom() - EDGE);
            let (pressed, _) = self.notices.show(ui, palette, version, None, room);
            self.answer_message(pressed, ui.ctx());
        }
        self.show_tabs(ui, palette);
        for ask in asks {
            if !matches!(ask, Ask::Peek(_)) {
                ui.ctx().request_repaint();
            }
            self.act_at_home(ask, ui.ctx());
        }
        self.show_asking(ui, palette);
        let focused = ui.memory(|memory| memory.focused());
        self.keyboard = focused.map(|id| (id, ui.ctx().text_edit_focused()));
        self.compute(ui.ctx());
        self.turn_again(ui.ctx());
    }

    fn act_at_home(&mut self, ask: Ask, ctx: &Context) {
        match ask {
            Ask::New => self.act_on_files(Action::New, ctx),
            Ask::Open => self.act_on_files(Action::Open, ctx),
            Ask::Import => self.import(ctx),
            Ask::Model(sample) => {
                self.start_from(sample, ctx);
                self.home.close();
            }
            Ask::Peek(id) => self.open.tabs.seek_preview(id),
            Ask::Do(Act::Show(work), _) => self.act_on_tabs(vec![strip::Ask::Show(work)], ctx),
            Ask::Do(Act::Resume(key), _) => self.act_at_home(Ask::Do(Act::Open, key), ctx),
            Ask::Do(act, Key::Draft(id)) => match act {
                Act::Open => {
                    let now = self.open.now(ctx);
                    self.leave_plan(ctx);
                    let tabs = &mut self.open.tabs;
                    let left = tabs.leftovers().iter().find(|left| left.id == id);
                    let path = left.and_then(|left| left.note.path.as_ref());
                    // Son fichier a déjà un onglet : le travail va à côté.
                    let is_beside = path.is_some_and(|path| {
                        let own = RecentId::of(path);
                        let mut all = tabs.all().iter().filter_map(|tab| tab.keeping().path());
                        all.any(|path| RecentId::of(path) == own)
                    });
                    let _ = tabs.take(id, is_beside, now);
                }
                Act::Forget => {
                    let is_own = |left: &&Leftover| left.id == id;
                    let left = self.open.tabs.leftovers().iter().find(is_own);
                    let Some(name) = left.map(|left| left.note.name.clone()) else {
                        return;
                    };
                    self.remove(Key::Draft(id), &name, home_texts::PUT_ASIDE, ctx);
                }
                _ => {}
            },
            Ask::Do(act, Key::Closed(work)) => match act {
                Act::Open => {
                    let now = self.open.now(ctx);
                    self.leave_plan(ctx);
                    self.open.tabs.reopen_draft(work, now);
                    self.home.close();
                }
                Act::Forget => {
                    let own = self.open.tabs.closed_drafts();
                    let own = own.chain(self.open.tabs.closed_unsaved());
                    let own = own.into_iter().find(|tab| tab.work() == work);
                    if let Some(name) = own.map(kyf_app::tabs::Tab::name) {
                        self.remove(Key::Closed(work), &name, home_texts::PUT_ASIDE, ctx);
                    }
                }
                _ => {}
            },
            Ask::Do(act, Key::File(id)) => self.act_on_recent(act, id, ctx),
        }
    }

    fn act_on_recent(&mut self, act: Act, id: RecentId, ctx: &Context) {
        let now = self.open.now(ctx);
        self.expect_answer();
        let Some(recent) = self.open.tabs.recents().get(id) else {
            return;
        };
        let path = recent.path.clone();
        match act {
            Act::Open => self.open.tabs.open_recent(id),
            Act::Find => self.find_recent(id, ctx),
            Act::Pin(is_pinned) => self.open.tabs.pin_recent(id, is_pinned),
            Act::CopyPath => self.copy_path(&path, ctx),
            Act::Reveal => self.files.dialogs.reveal(&shown_path(&path)),
            Act::Forget => {
                let name = recent.name();
                self.remove(Key::File(id), &name, home_texts::FORGOTTEN, ctx);
            }
            Act::Recycle => self.open.tabs.recycle(Which::Recent(id), now),
            Act::Erase => self.open.tabs.ask_erase(Which::Recent(id), now),
            Act::Show(_) | Act::Resume(_) => {}
        }
    }

    /// Retire une ligne, sans rien effacer encore : « Annuler » la rend, avec toutes celles retirées depuis que son message est là.
    fn remove(&mut self, key: Key, name: &str, text: &str, ctx: &Context) {
        if !self.notices.puts_back() {
            self.let_gone_go(ctx);
        }
        if self.gone.contains(&key) {
            return;
        }
        if let Key::File(id) = key {
            self.open.tabs.hide_recent(id);
        }
        self.gone.push(key);
        let has_draft = self.gone.iter().any(|key| !matches!(key, Key::File(_)));
        let count = self.gone.len();
        let (name, text) = if count == 1 {
            (Some(home_texts::quoted(name)), text.to_owned())
        } else {
            (None, home_texts::many_removed(count, !has_draft))
        };
        let notice = Notice {
            name,
            text,
            undoes: None,
        };
        // Un travail écarté n'a pas d'autre endroit où se revoir.
        self.notices.removed(notice, has_draft);
    }

    /// Fait ce que demande le bouton du message, où que l'on soit. Le message parti, ce qui était retiré l'est pour de bon.
    pub(super) fn answer_message(&mut self, pressed: Option<Pressed>, ctx: &Context) {
        match pressed {
            Some(Pressed::File(button, work)) => self.press(button, work, ctx),
            Some(Pressed::PutBack) => self.put_back(ctx),
            Some(Pressed::Undo) | None => {}
        }
        if !self.notices.puts_back() {
            self.let_gone_go(ctx);
        }
    }

    /// Rend toutes les lignes retirées. Le clavier va à la dernière.
    fn put_back(&mut self, ctx: &Context) {
        for key in std::mem::take(&mut self.gone) {
            if let Key::File(id) = key {
                self.open.tabs.unhide_recent(id);
            }
            self.home.go_to(key);
        }
        ctx.request_repaint();
    }

    /// Une ligne retirée a pu revenir par un autre chemin, rouverte par Ctrl+Maj+T par exemple : elle n'est plus à écarter.
    pub(super) fn keep_returned(&mut self) {
        let tabs = &self.open.tabs;
        let had = !self.gone.is_empty();
        self.gone.retain(|key| match *key {
            Key::File(id) => tabs.recents().is_hidden(id),
            Key::Draft(id) => tabs.leftovers().iter().any(|left| left.id == id),
            Key::Closed(work) => {
                let mut closed = tabs.closed_drafts().chain(tabs.closed_unsaved());
                closed.any(|tab| tab.work() == work)
            }
        });
        if had && self.gone.is_empty() {
            self.notices.no_longer_puts_back();
        }
    }

    /// Ce qui était retiré l'est pour de bon.
    pub(super) fn let_gone_go(&mut self, ctx: &Context) {
        self.keep_returned();
        for key in std::mem::take(&mut self.gone) {
            match key {
                Key::File(id) => self.open.tabs.forget_recent(id),
                Key::Draft(id) => self.open.tabs.set_aside(id),
                Key::Closed(work) => {
                    let now = self.open.now(ctx);
                    self.open.tabs.set_draft_aside(work, now);
                }
            }
        }
    }
}
