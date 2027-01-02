//! La revue dans la fenêtre : l'ouvrir, aller à un point, l'ignorer, la fermer.

use super::App;
use crate::bar::Bars;
use crate::review::{Ask, Review, Travel};
use crate::theme::Palette;
use eframe::egui::{Rect, Ui, vec2};
use kyf_app::model::Document;
use kyf_app::review::ignored;
use std::sync::Arc;

impl App {
    /// Remplace le calcul de la revue, pour les essais.
    pub fn review_with(&mut self, compute: fn(&Arc<Document>) -> kyf_app::review::Review) {
        self.review = Review::with(compute);
    }

    /// La revue, en lecture.
    pub fn review(&self) -> &Review {
        &self.review
    }

    /// Le bouton « Revue » : l'ouvre, ou la ferme. Les propriétés gardent leur état : elles reviennent avec leur place.
    pub(super) fn turn_review(&mut self, ui: &Ui) {
        if self.review.is_open() {
            self.review.close();
            return;
        }
        self.keep_typing(ui.ctx());
        self.leave_vlans(ui.ctx());
        self.catalog.close();
        self.insert.close();
        // Dans une petite fenêtre, une tuile ou un câble en main lui prendrait sa place.
        self.tools.disarm(self.open.session_mut());
        let by_mouse = ui.input(|input| input.pointer.any_released());
        self.review.open(!by_mouse);
    }

    /// La ferme. `by_key` : le clavier revient au bouton qui l'ouvre, ou à « ··· » s'il n'a pas la place.
    pub(super) fn close_review(&mut self, ui: &Ui, by_key: bool, bars: &Bars) {
        self.review.close();
        if by_key && bars.is_tight() {
            self.files.title_bar.enters_more = true;
        } else {
            self.leaves_review = by_key;
        }
        ui.ctx().request_repaint();
    }

    /// Les touches de la revue, avant que le plan ne les voie.
    pub(super) fn review_keys(&mut self, ui: &Ui, bars: &Bars) {
        if let Some(ask) = self.review.listen(ui.ctx()) {
            self.do_review(ui, ask, bars);
        }
    }

    /// Ses numéros, sur le plan et sous les barres. Un clic sur l'un d'eux choisit son point, comme dans la liste.
    pub(super) fn mark_review(&mut self, ui: &Ui, palette: &Palette, bars: &Bars) {
        let (all, insets) = (ui.max_rect(), bars.insets());
        let [left, right, top, bottom] =
            [insets.left, insets.right, insets.top, insets.bottom].map(|inset| inset as f32);
        let free = Rect::from_min_max(all.min + vec2(left, top), all.max - vec2(right, bottom));
        let pans = self.tools.is_panning();
        let is_busy = self.tools.is_busy() && !pans
            || self.tools.placing().is_some()
            || self.tools.cable().is_some()
            || self.tools.tracing().is_some()
            || self.tools.writing().is_some()
            || self.writing.is_open();
        let session = self.open.session();
        let asked = self.review.mark(ui, palette, session, (free, is_busy, pans));
        if self.canvas.repeats_number {
            // Le premier clic a choisi, et peut-être déplacé les numéros : le deuxième n'en choisit pas un autre, et la liste garde le
            // clavier.
            self.review.hold_keyboard();
        }
        if let Some(ask) = asked.filter(|_| !self.canvas.is_again) {
            self.review.hold_keyboard();
            self.do_review(ui, ask, bars);
        }
    }

    /// La pose, et fait ce qu'elle demande.
    pub(super) fn show_review(&mut self, ui: &Ui, palette: &Palette, bars: &Bars) {
        let rises = match self.review.room() {
            Some(room) if room.is_below => self.drawer.rises(ui),
            _ => 0.0,
        };
        if let Some(ask) = self.review.show(ui, palette, rises, self.open.session()) {
            self.do_review(ui, ask, bars);
        }
    }

    /// Ignore le point de ce rang, ou le reprend s'il l'est déjà : un pas que « Annuler » défait.
    fn ignore_point(&mut self, ui: &Ui, (rank, is_ignored): (usize, bool)) {
        self.keep_typing(ui.ctx());
        let Some(finding) = self.review.finding(rank, is_ignored) else {
            return;
        };
        let document = self.session().document();
        let command = if is_ignored {
            ignored::resume(document, &finding)
        } else {
            ignored::ignore(document, &finding)
        };
        match self.session_mut().play(&command) {
            Ok(Some(_)) => {
                self.review.moved(is_ignored.then_some(&finding));
                if !is_ignored {
                    self.say(ignored::done(self.session().version()));
                }
            }
            Ok(None) => {}
            Err(refused) => self.refuse(&refused, ui.ctx()),
        }
    }

    /// Ouvre l'onglet Ports à cet agrégat, le clavier sur « Négociation ». « Revue » en revient.
    fn settle_bundle(&mut self, ui: &Ui, rank: usize, which: usize) {
        self.keep_typing(ui.ctx());
        let finding = self.review.finding(rank, false);
        let Some((device, bundle)) = finding.and_then(|own| own.bundles.get(which).cloned()) else {
            return;
        };
        self.page_of(&device, ui.ctx());
        self.session_mut().reveal(&device);
        self.review.leave();
        self.properties.open(false);
        let all = self.session().document().aggregates().iter();
        let lacp = all.clone().find(|own| own.id == bundle).and_then(|own| own.lacp);
        self.properties.show_negotiation(bundle, lacp);
        self.properties.comes_from_review();
    }

    /// « Revue », en tête des propriétés : elle revient au point que l'on avait quitté.
    pub(super) fn back_to_review(&mut self, ui: &Ui, by_key: bool) {
        self.keep_typing(ui.ctx());
        self.properties.give_back();
        self.review.reopen(by_key);
        ui.ctx().request_repaint();
    }

    fn do_review(&mut self, ui: &Ui, ask: Ask, bars: &Bars) {
        ui.ctx().request_repaint();
        let rank = match ask {
            Ask::Close { by_key } => return self.close_review(ui, by_key, bars),
            Ask::Properties if self.open.session().selection().is_empty() => return,
            Ask::Properties => {
                self.review.leave();
                self.open_properties(ui, bars);
                return self.properties.comes_from_review();
            }
            Ask::Ignore(rank) => return self.ignore_point(ui, (rank, false)),
            Ask::Resume(rank) => return self.ignore_point(ui, (rank, true)),
            Ask::Bundle(rank, which) => return self.settle_bundle(ui, rank, which),
            Ask::Choose(rank) => rank,
        };
        self.keep_typing(ui.ctx());
        self.review.take_keyboard(ui.ctx());
        let [links, devices] = self.review.choose(rank, self.open.session().document());
        let page = self.session().best_page(&[&*links, &*devices].concat());
        if let Some(page) = page {
            self.turn_page(page, ui.ctx());
        }
        let session = self.open.session_mut();
        // Les bouts d'un câble se montrent avec lui, sans être choisis : Suppr les supprimerait aussi.
        let chosen = if links.is_empty() { &devices } else { &links };
        session.select_only(chosen.iter().cloned());
        self.pointed = session.selection().to_vec();
        let all = [links, devices].concat();
        let to = session.view_of(&all, bars.insets());
        let from = session.view();
        self.travel = self.open.shown().and_then(|work| Travel::new(work, from, to));
    }
}
