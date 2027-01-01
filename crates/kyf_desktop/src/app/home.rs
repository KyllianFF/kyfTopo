//! L'accueil dans la fenêtre : quand il se montre, et ce qu'il fait faire.

use super::App;
use crate::banner;
use crate::bar::EDGE;
use crate::home::{self, Act, Ask, Key, Message, See};
use crate::notice::Pressed;
use crate::strip;
use crate::theme::Palette;
use eframe::egui::{Context, Ui};
use kyf_app::files::{RecentId, shown_path};
use kyf_app::home_texts;
use kyf_app::shortcuts::Action;
use kyf_app::tabs::{KeptWork, Tab, Which};
use kyf_app::texts::Notice;

impl App {
    /// Vrai si l'accueil se voit.
    pub fn is_home(&self) -> bool {
        self.home.is_open()
    }

    /// Mène à l'accueil. Les schémas restent ouverts, chacun au même endroit de son plan.
    pub fn go_home(&mut self, ctx: &Context) {
        self.drop_settings();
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
        let (open, home) = (&self.open, &mut self.home);
        let models = &mut self.start.models;
        let gone: Vec<Key> = self.gone.iter().map(|(key, _)| *key).collect();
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
                hidden: &gone,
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
            let (pressed, _) = self.notices.show(ui, palette, None, None, room);
            self.answer_message(pressed, ui.ctx());
        }
        let mut chosen = Vec::new();
        let mut menu = |ui: &mut Ui| home::more(ui, palette, &mut chosen);
        self.show_title(ui, palette, false, Some(&mut menu));
        for ask in asks.into_iter().chain(chosen) {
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
            Ask::Settings => self.turn_settings(ctx),
            Ask::Model(sample) => {
                self.start_from(sample, ctx);
                self.home.close();
            }
            Ask::Peek(id) => self.open.tabs.seek_preview(id),
            // Le menu a pu rester ouvert plus longtemps que cet onglet, ou que ce travail gardé.
            Ask::Do(Act::Show(work), key) if self.open.tabs.get(work).is_none() => {
                self.act_at_home(Ask::Do(Act::Open, key), ctx);
            }
            Ask::Do(Act::Show(work), _) => self.act_on_tabs(vec![strip::Ask::Show(work)], ctx),
            Ask::Do(Act::Resume(key), _) => self.act_at_home(Ask::Do(Act::Open, key), ctx),
            Ask::Do(act, key @ Key::Draft(id)) => self.act_on_kept(act, key, KeptWork::Left(id), ctx),
            Ask::Do(act, key @ Key::Closed(work)) => self.act_on_kept(act, key, KeptWork::Closed(work), ctx),
            Ask::Do(act, Key::File(id)) => self.act_on_recent(act, id, ctx),
        }
    }

    fn act_on_kept(&mut self, act: Act, key: Key, kept: KeptWork, ctx: &Context) {
        match act {
            Act::Open if self.kept_name(kept).is_some() => {
                let now = self.open.now(ctx);
                self.leave_plan(ctx);
                self.open.tabs.reopen_kept(kept, now);
                self.home.close();
            }
            Act::Forget => {
                if let Some(name) = self.kept_name(kept) {
                    self.remove(key, name);
                }
            }
            _ => {}
        }
    }

    /// Le nom de sa ligne.
    fn kept_name(&self, kept: KeptWork) -> Option<String> {
        let tabs = &self.open.tabs;
        if let Some(own) = tabs.unsaved().into_iter().find(|own| own.kept == kept) {
            return Some(own.name);
        }
        match kept {
            KeptWork::Closed(work) => tabs.closed_drafts().find(|tab| tab.work() == work).map(Tab::name),
            KeptWork::Left(id) => {
                let left = tabs.leftovers().iter().find(|left| left.id == id);
                left.map(|left| left.note.name.clone())
            }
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
                self.remove(Key::File(id), name);
            }
            Act::Recycle => self.open.tabs.recycle(Which::Recent(id), now),
            Act::Erase => self.open.tabs.ask_erase(Which::Recent(id), now),
            Act::Show(_) | Act::Resume(_) => {}
        }
    }

    /// Retire une ligne, sans rien effacer encore : « Annuler » la rend, avec toutes celles retirées depuis que son message est là.
    fn remove(&mut self, key: Key, name: String) {
        if !self.notices.puts_back() {
            self.let_gone_go();
        }
        if self.gone.iter().any(|(gone, _)| *gone == key) {
            return;
        }
        if let Key::File(id) = key {
            self.open.tabs.hide_recent(id);
        }
        self.gone.push((key, name));
        if let Some(notice) = self.gone_notice() {
            // Un travail écarté n'a pas d'autre endroit où se revoir.
            let has_draft = self.gone.iter().any(|(key, _)| !matches!(key, Key::File(_)));
            self.notices.removed(notice, has_draft);
        }
    }

    /// Ce qui se dit des lignes retirées. `None` : il n'y en a pas.
    fn gone_notice(&self) -> Option<Notice> {
        let is_file = |key: &Key| matches!(key, Key::File(_));
        let (name, text) = match self.gone.as_slice() {
            [] => return None,
            [(key, name)] => {
                let text = if is_file(key) {
                    home_texts::FORGOTTEN
                } else {
                    home_texts::PUT_ASIDE
                };
                (Some(home_texts::quoted(name)), text.to_owned())
            }
            all => {
                let are_files = all.iter().all(|(key, _)| is_file(key));
                (None, home_texts::many_removed(all.len(), are_files))
            }
        };
        Some(Notice {
            before: "",
            name,
            text,
            undoes: None,
            removes: false,
        })
    }

    /// Fait ce que demande le bouton du message, où que l'on soit. Le message parti, ce qui était retiré l'est pour de bon.
    pub(super) fn answer_message(&mut self, pressed: Option<Pressed>, ctx: &Context) {
        match pressed {
            Some(Pressed::File(button, work)) => self.press(button, work, ctx),
            Some(Pressed::PutBack) => self.put_back(ctx),
            Some(Pressed::Reveal) => self.reveal_export(),
            Some(Pressed::CopyLost) => ctx.copy_text(std::mem::take(&mut self.lost)),
            Some(Pressed::CopyUnkept) => ctx.copy_text(std::mem::take(&mut self.unkept).join("\n\n")),
            Some(Pressed::Undo) | None => {}
        }
        if !self.notices.copies_lost() {
            self.lost.clear();
        }
        if !self.notices.puts_back() {
            self.let_gone_go();
        }
    }

    /// Rend toutes les lignes retirées. Le clavier va à la dernière.
    fn put_back(&mut self, ctx: &Context) {
        for (key, _) in std::mem::take(&mut self.gone) {
            if let Key::File(id) = key {
                self.open.tabs.unhide_recent(id);
            }
            self.home.go_to(key);
        }
        ctx.request_repaint();
    }

    /// Une ligne retirée a pu revenir par un autre chemin, rouverte par Ctrl+Maj+T par exemple : elle n'est plus à écarter, et le
    /// message ne parle que des autres.
    pub(super) fn keep_returned(&mut self) {
        let tabs = &self.open.tabs;
        let before = self.gone.len();
        self.gone.retain(|(key, _)| match *key {
            Key::File(id) => tabs.recents().is_hidden(id),
            Key::Draft(id) => tabs.leftovers().iter().any(|left| left.id == id),
            Key::Closed(work) => {
                let mut closed = tabs.closed_drafts().chain(tabs.closed_unsaved());
                closed.any(|tab| tab.work() == work)
            }
        });
        if self.gone.len() == before {
            return;
        }
        match self.gone_notice() {
            Some(notice) => self.notices.reword(notice),
            None => self.notices.no_longer_puts_back(),
        }
    }

    /// Ce qui était retiré l'est pour de bon.
    pub(super) fn let_gone_go(&mut self) {
        self.keep_returned();
        for (key, _) in std::mem::take(&mut self.gone) {
            match key {
                Key::File(id) => self.open.tabs.forget_recent(id),
                Key::Draft(id) => self.open.tabs.set_aside(id),
                Key::Closed(work) => self.open.tabs.set_draft_aside(work),
            }
        }
    }
}
