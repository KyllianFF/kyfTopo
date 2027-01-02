//! Les relations dans la fenêtre : en prendre une en main, la régler, aller à elle, et la liste de toutes celles du schéma.

use super::{App, between};
use crate::bar::Bars;
use crate::properties::Typed;
use crate::properties::all::Ask;
use crate::properties::panel::See;
use crate::relations::{Pick, small::Change};
use crate::theme::Palette;
use eframe::egui::{Context, Ui};
use kyf_app::details::{self, Field};
use kyf_app::model::ObjectId;
use kyf_app::shortcuts::Action;
use kyf_app::{Command, relations, texts};

impl App {
    /// Ce que l'on vient de prendre dans le menu « Relation ».
    pub(super) fn take_relation(&mut self, ui: &Ui, pick: Pick, bars: &Bars) {
        let Pick::Take {
            word,
            is_turned,
            by_key,
        } = pick
        else {
            return self.open_relations(ui);
        };
        self.keep_typing(ui.ctx());
        self.put_away();
        self.notices.clear();
        let effect = self.tools.take_relation(word, is_turned, self.open.session_mut());
        self.obey(effect, bars, false, ui);
        if !by_key {
            return;
        }
        let stop = self.session().stops(self.has_line()).current;
        if let Some(stop) = stop {
            self.give_keyboard(ui, &stop.id, bars);
        }
    }

    /// Vrai si l'on tient une tuile, un câble, une relation, une zone ou un texte à poser.
    pub(super) fn has_hands(&self) -> bool {
        let tools = &self.tools;
        let marks = tools.tracing().is_some() || tools.writing().is_some();
        tools.placing().is_some() || self.has_line() || marks
    }

    /// Vrai si un câble ou une relation est en main.
    pub(super) fn has_line(&self) -> bool {
        self.tools.cable().is_some() || self.tools.relating().is_some()
    }

    /// La petite barre de celle qui est choisie, ou la liste de celles d'un même arc. `is_free` : rien d'autre n'a sa place.
    pub(super) fn show_relation_bar(&mut self, ui: &Ui, palette: &Palette, bars: &Bars, is_free: bool) {
        let all = ui.max_rect();
        let Some(work) = self.open.shown().filter(|_| is_free) else {
            let left = self.relation_bar.hide();
            left.into_iter()
                .for_each(|change| self.change_relation(ui, change, bars));
            return;
        };
        let seen = (work, self.open.session());
        let changes = self
            .relation_bar
            .show(ui, palette, seen, (all.min, between(all, bars)));
        for change in changes {
            self.change_relation(ui, change, bars);
        }
    }

    fn change_relation(&mut self, ui: &Ui, change: Change, bars: &Bars) {
        let ctx = ui.ctx();
        ctx.request_repaint();
        match change {
            Change::Set(relation, setting) => {
                self.keep_relation_name(ctx);
                let command = Command::SetRelation { relation, setting };
                if let Err(refused) = self.session_mut().play(&command) {
                    self.refuse(&refused, ctx);
                }
            }
            Change::Name { work, relation, text } => {
                let is_known =
                    self.open.shown() == Some(work) && self.session().relation(&relation).is_some();
                let command = Field::RelationName.command(&relation, &text).ok();
                let command = command.filter(|_| is_known);
                let played = command.map(|command| self.session_mut().play(&command));
                match played {
                    Some(Ok(_)) => {}
                    Some(Err(refused)) => self.lose_text(texts::refused(&refused).to_string(), text),
                    None => self.lose_text(details::not_kept(&text), text),
                }
            }
            Change::Only(relation, by_key) => {
                self.session_mut().select(Some(relation.clone()));
                if by_key {
                    self.give_keyboard(ui, &relation, bars);
                }
            }
            Change::Remove => {
                _ = self.relation_bar.leave();
                self.act(Action::Delete, bars, ui);
            }
        }
    }

    /// Garde le nom qui s'écrit dans la petite barre.
    pub(super) fn keep_relation_name(&mut self, ctx: &Context) {
        if let Some(Change::Name { work, relation, text }) = self.relation_bar.leave() {
            let typed = Typed {
                work,
                device: relation,
                field: Field::RelationName,
                text,
            };
            self.write(typed, false, ctx);
        }
    }

    /// Choisit cette relation depuis le tiroir, qui la montre, et va à elle.
    pub(super) fn choose_relation(&mut self, ui: &Ui, relation: ObjectId, by_key: bool, bars: &Bars) {
        self.keep_field(ui.ctx());
        self.page_of(&relation, ui.ctx());
        self.session_mut().arrive_at_relation(&relation, bars.insets());
        if by_key {
            self.properties.goes_to_list();
        } else {
            self.canvas.take_keyboard(ui, &relation);
        }
    }

    /// Choisit ce câble depuis le tiroir d'un de ses équipements, et va à lui.
    pub(super) fn choose_cable(&mut self, ui: &Ui, cable: ObjectId, by_key: bool, bars: &Bars) {
        self.keep_field(ui.ctx());
        self.page_of(&cable, ui.ctx());
        self.session_mut().arrive_at_cable(&cable, bars.insets());
        if by_key {
            self.properties.goes_to_list();
        } else {
            self.canvas.take_keyboard(ui, &cable);
        }
    }

    /// Note une relation ajoutée depuis un équipement, qui reste choisi : sa liste la montre.
    pub(super) fn relate(&mut self, command: &Command, ctx: &Context) {
        let before = self.session().selection().to_vec();
        match self.session_mut().play(command) {
            Ok(report) => {
                let said = report.and_then(|report| report.related);
                let said = said.map(|own| relations::noted(&own).to_string());
                let first = before.first().cloned();
                self.session_mut().select_only(before);
                if let Some(first) = first {
                    self.session_mut().hold(&first);
                }
                self.properties.related();
                if let Some((work, said)) = self.open.shown().zip(said) {
                    self.properties.tell(work, said);
                }
            }
            Err(refused) => self.refuse(&refused, ctx),
        }
    }

    /// « Relations du schéma… ».
    pub(super) fn open_relations(&mut self, ui: &Ui) {
        self.keep_typing(ui.ctx());
        self.catalog.close();
        self.insert.close();
        // Dans une petite fenêtre, ce qui est en main lui prendrait sa place.
        self.tools.disarm(self.open.session_mut());
        self.review.close();
        self.leave_vlans(ui.ctx());
        self.addressing.close();
        self.all_relations.open();
        ui.ctx().request_repaint();
    }

    /// Le ferme. `by_key` : le clavier revient au plan.
    pub(super) fn close_relations(&mut self, ui: &Ui, by_key: bool) {
        self.all_relations.close();
        if by_key {
            self.leave_properties(ui, true);
        }
        ui.ctx().request_repaint();
    }

    /// Pose la liste, et fait ce qu'elle demande.
    pub(super) fn show_all_relations(&mut self, ui: &Ui, palette: &Palette, bars: &Bars) {
        let Some(work) = self.open.shown() else { return };
        let rises = match self.all_relations.room() {
            Some(room) if room.is_below => self.drawer.rises(ui),
            _ => 0.0,
        };
        let see = See {
            palette,
            work,
            session: self.open.session(),
        };
        let Some(ask) = self.all_relations.show(ui, &see, rises) else {
            return;
        };
        ui.ctx().request_repaint();
        match ask {
            Ask::Close { by_key } => self.close_relations(ui, by_key),
            Ask::Add { by_key } => {
                let word = self.tools.word();
                self.session_mut().select(None);
                let pick = Pick::Take {
                    word,
                    is_turned: false,
                    by_key,
                };
                self.take_relation(ui, pick, bars);
            }
            Ask::Go(relation) => {
                self.page_of(&relation, ui.ctx());
                self.session_mut().arrive_at_relation(&relation, bars.insets());
            }
        }
    }

    /// Trop de relations pour les montrer toutes : le dit la première fois que l'on voit cette page.
    pub(super) fn tell_many(&mut self) {
        let Some(work) = self.open.shown() else { return };
        let page = (work, self.session().page_mark());
        if self.told_many.contains(&page) {
            return;
        }
        if let Some(notice) = relations::many(self.session()) {
            self.told_many.push(page);
            self.say(notice);
        }
    }
}
