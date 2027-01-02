//! La page « Paramètres » dans la fenêtre : quand elle se montre, et ce qu'un réglage change tout de suite.

use super::App;
use crate::banner;
use crate::bar::EDGE;
use crate::preferences::{Ask, See};
use crate::theme::Palette;
use eframe::egui::{Context, Id, Popup, Ui};
use kyf_app::file_texts::Button;
use kyf_app::settings::{Change, page};
use kyf_app::texts::Notice;
use kyf_scene::theme::Theme as Scene;

/// Où le clavier revient quand la page se ferme.
#[derive(Clone, Copy)]
pub(super) struct Return {
    /// Là où il était.
    to: Id,
    /// La page s'est ouverte au clavier : si ce n'est plus là, comme une ligne de menu, il va au menu de kyfTopo.
    is_keyed: bool,
}

/// Une phrase sans bouton.
fn plain(text: String) -> Notice {
    Notice {
        before: "",
        name: None,
        text,
        undoes: None,
        removes: false,
    }
}

impl App {
    /// Vrai si la page « Paramètres » se voit.
    pub fn is_in_settings(&self) -> bool {
        self.preferences.is_open()
    }

    /// Les réglages, en lecture.
    pub fn settings(&self) -> &kyf_app::settings::Settings {
        self.settings.now()
    }

    /// Ouvre la page, ou la ferme si elle se voit déjà. Le plan, l'accueil ou les versions attendent derrière, au même endroit.
    pub(super) fn turn_settings(&mut self, ctx: &Context) {
        if self.preferences.is_open() {
            self.leave_settings(ctx);
            return;
        }
        let is_keyed = !ctx.input(|input| input.pointer.any_click());
        let focused = ctx.memory(|memory| memory.focused());
        self.returns = focused.map(|to| Return { to, is_keyed });
        // L'écran des versions n'a rien en main, et se fermerait.
        if !self.home.is_open() && self.open.tabs.history().is_none() {
            self.leave_plan(ctx);
        }
        Popup::close_all(ctx);
        self.search.close();
        self.open.tabs.weigh_versions();
        self.preferences.open(is_keyed);
        ctx.request_repaint();
    }

    /// Ferme la page, et rend le clavier à ce qui l'avait.
    pub(super) fn leave_settings(&mut self, ctx: &Context) {
        self.preferences.close();
        if let Some(Return { to, is_keyed }) = self.returns.take() {
            self.give_back_keyboard(to, is_keyed);
        }
        ctx.request_repaint();
    }

    /// Ferme la page parce que l'on va ailleurs : le clavier n'a plus à revenir.
    pub(super) fn drop_settings(&mut self) {
        self.preferences.close();
        self.returns = None;
    }

    /// Donne les réglages à ceux qui s'en servent.
    pub(super) fn give_settings(&mut self) {
        let now = self.settings.now();
        self.tools.set_snap(now.snaps);
        self.open.tabs.set_look(now.look);
        self.open.tabs.set_kept_versions(now.kept_versions);
        self.files.dialogs.set_usual(now.folder.clone());
        self.asking.export.hide_by_default(now.hidden);
        self.asking.export.print_by_default(&now.sheets);
    }

    /// Ce qui se masque d'office a été perdu : l'utilisateur doit le savoir avant d'exporter.
    pub(super) fn say_lost_settings(&mut self) {
        let now = self.settings.now();
        if now.is_hidden_lost {
            self.notices
                .insist(plain(page::lost_notice(now.is_all_lost).text));
        }
    }

    /// Le disque refuse un réglage : le dire une fois, puis dire quand tout est écrit. À chaque image, page ouverte ou non.
    pub(super) fn tell_unsaved(&mut self) {
        let is_unsaved = !self.settings.unsaved().is_empty();
        if std::mem::replace(&mut self.is_unsaved, is_unsaved) != is_unsaved {
            let text = if is_unsaved {
                page::UNSAVED_NOTICE
            } else {
                page::SAVED_NOTICE
            };
            self.notices.insist(plain(text.to_owned()));
        }
    }

    /// Change un réglage.
    pub(super) fn change(&mut self, change: Change, ctx: &Context) {
        self.settings.change(change, ctx);
        self.give_settings();
    }

    /// Ce que répond la question d'un réglage.
    pub(super) fn answer_setting(&mut self, button: Button, ctx: &Context) {
        match button {
            Button::EraseVersions => self.open.tabs.thin_versions(),
            Button::KeepFewer(count) => self.change(Change::KeptVersions(count), ctx),
            _ => {}
        }
    }

    /// Dessine la page à la place du plan ou de l'accueil.
    pub(super) fn show_settings(&mut self, ui: &mut Ui, palette: &Palette) {
        // Un plan en cours de calcul finit derrière.
        self.compute(ui.ctx());
        banner::say(ui, None);
        let is_asking = self.asks();
        let unsaved = self.settings.unsaved();
        let unsaved: Vec<page::Row> = unsaved.iter().filter_map(page::row_of).collect();
        let see = See {
            settings: self.settings.now(),
            fitting: self.settings.fitting(ui.ctx()),
            unsaved: &unsaved,
            weight: self.open.tabs.weight(),
            has_contrast: palette.scene == Scene::Contrast,
            is_asking,
        };
        let asks = self.preferences.show(ui, palette, &see);
        if is_asking {
            self.notices.wait(ui);
        } else {
            let room = ui.max_rect();
            let room = room.with_max_y(room.bottom() - EDGE);
            let (pressed, _) = self.notices.show(ui, palette, None, None, room);
            self.answer_message(pressed, ui.ctx());
        }
        self.show_title(ui, palette, false, None);
        let mut leaves = false;
        for ask in asks {
            ui.ctx().request_repaint();
            match ask {
                Ask::Close => leaves = true,
                Ask::Set(Change::KeptVersions(count)) if page::is_fewer(self.settings.now(), count) => {
                    self.asking.confirm(page::fewer(count));
                }
                Ask::Set(change) => self.change(change, ui.ctx()),
                Ask::Folder => self.choose_folder(ui.ctx()),
                Ask::Erase(weight) => self.asking.confirm(page::erase(weight)),
                Ask::Copy => {
                    ui.ctx().copy_text(page::copied_version());
                    self.say(plain(page::COPIED.to_owned()));
                }
            }
        }
        self.show_asking(ui, palette);
        if leaves {
            // Après la question : elle rend le clavier à l'image même où on le lui confie.
            self.leave_settings(ui.ctx());
        }
        let focused = ui.memory(|memory| memory.focused());
        self.keyboard = focused.map(|id| (id, ui.ctx().text_edit_focused()));
        self.compute(ui.ctx());
        self.turn_again(ui.ctx());
    }
}
