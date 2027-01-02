//! « Adressage » dans la fenêtre : l'ouvrir, aller à une adresse, la copier, en donner une, le fermer.

use super::App;
use crate::addressing::{Ask, Compute, Panel};
use crate::bar::Bars;
use crate::review::Travel;
use crate::theme::Palette;
use eframe::egui::{Context, Id, Ui};
use kyf_app::Command;
use kyf_app::addresses::read;
use kyf_app::addressing::{Addressing, Offer, Standing, texts};
use kyf_app::model::{ObjectId, one_line};
use std::sync::Arc;

impl App {
    /// Le panneau, en lecture.
    pub fn addressing(&self) -> &Panel {
        &self.addressing
    }

    /// Calcule l'adressage autrement, pour les essais.
    pub fn set_addressing(&mut self, compute: Compute) {
        self.addressing.set_compute(compute);
    }

    /// « Adresses », dans l'en-tête : l'ouvre, ou le ferme.
    pub(super) fn turn_addressing(&mut self, ui: &Ui) {
        if self.addressing.is_open() {
            self.close_addressing(ui, false);
        } else {
            self.open_addressing(ui);
        }
    }

    /// « Adresses » de l'en-tête, et « Adressage… » de l'onglet « Réseau ». Le tiroir garde son état : il revient avec sa place.
    pub(super) fn open_addressing(&mut self, ui: &Ui) {
        self.keep_typing(ui.ctx());
        self.catalog.close();
        self.insert.close();
        // Dans une petite fenêtre, une tuile ou un câble en main lui prendrait sa place.
        self.tools.disarm(self.open.session_mut());
        self.review.close();
        self.leave_vlans(ui.ctx());
        self.all_relations.close();
        let by_mouse = ui.input(|input| input.pointer.any_released());
        self.addressing.open(!by_mouse);
        ui.ctx().request_repaint();
    }

    /// « Adressage… », de l'onglet « Réseau » : sur la plage de l'adresse de gestion, sa ligne choisie. Sans adresse lisible, sur la première.
    pub(super) fn open_addressing_here(&mut self, ui: &Ui) {
        self.open_addressing(ui);
        let found = self.session().selected().and_then(|own| {
            let written = read(&one_line(own.address.as_deref()?)).ok()?;
            Some((own.id.clone(), written.address))
        });
        if let Some((device, address)) = found {
            self.addressing.seek(device, address);
        }
    }

    /// Le ferme. `by_key` : le clavier va au plan.
    fn close_addressing(&mut self, ui: &Ui, by_key: bool) {
        self.addressing.close();
        if by_key && !self.properties.back_to_addressing() {
            self.leave_properties(ui, true);
        }
        ui.ctx().request_repaint();
    }

    /// Échap pour lui : le plus proche d'abord, puis il se ferme.
    pub(super) fn escape_addressing(&mut self, ui: &Ui, focused: Option<Id>) {
        if self.addressing.escape(focused) {
            self.close_addressing(ui, true);
        }
        ui.ctx().request_repaint();
    }

    /// Ses touches, avant que le plan ne les voie.
    pub(super) fn addressing_keys(&mut self, ui: &Ui, bars: &Bars) {
        if let Some(ask) = self.addressing.listen(ui.ctx()) {
            self.do_addressing(ui, ask, bars);
        }
    }

    /// Le pose, et fait ce qu'il demande.
    pub(super) fn show_addressing(&mut self, ui: &Ui, palette: &Palette, bars: &Bars) {
        let rises = match self.addressing.room() {
            Some(_) => self.drawer.rises(ui),
            None => 0.0,
        };
        for ask in self.addressing.show(ui, palette, rises) {
            self.do_addressing(ui, ask, bars);
        }
    }

    fn do_addressing(&mut self, ui: &Ui, ask: Ask, bars: &Bars) {
        ui.ctx().request_repaint();
        match ask {
            Ask::Close { by_key } => self.close_addressing(ui, by_key),
            Ask::Choose(device) => self.go_to_holder(ui, device, bars),
            Ask::Copy(address) => {
                ui.ctx().copy_text(address.to_string());
                self.say(texts::copied(address));
            }
            Ask::CopyTable => {
                if let Some(own) = self.addressing.known(self.open.session()).cloned() {
                    ui.ctx().copy_text(own.table());
                    self.say(texts::copied_table(&own));
                }
            }
            Ask::Vlans => self.open_vlans_to_note(ui),
        }
    }

    /// Choisit l'équipement qui a cette adresse, et y va, page comprise. Le panneau reste ouvert.
    fn go_to_holder(&mut self, ui: &Ui, device: ObjectId, bars: &Bars) {
        self.addressing.went();
        if self.session().document().device(&device).is_none() {
            // Retiré depuis le dernier calcul.
            return;
        }
        self.keep_typing(ui.ctx());
        let all = [device];
        if let Some(page) = self.session().best_page(&all) {
            self.turn_page(page, ui.ctx());
        }
        let session = self.open.session_mut();
        session.uncover(&all);
        session.select_only(all.iter().cloned());
        self.pointed = session.selection().to_vec();
        let to = session.view_of(&all, bars.insets());
        let from = session.view();
        self.travel = self.open.shown().and_then(|work| Travel::new(work, from, to));
    }

    /// « La donner à… » : l'adresse libre remplace celle de l'équipement, ou de ce port. Un seul pas, que « Annuler » défait. Ce qui se tapait
    /// s'écrit d'abord, puis la proposition se refait : si elle ne tient plus, rien ne change, et cela se dit.
    pub(super) fn give_address(
        &mut self,
        device: &ObjectId,
        port: Option<ObjectId>,
        offer: &Offer,
        ctx: &Context,
    ) {
        let address = offer.address;
        self.keep_typing(ctx);
        let Some(device) = self.session().document().device(device) else {
            return self.say(texts::no_longer_offered(address, None));
        };
        let (id, name) = (device.id.clone(), device.name.clone());
        let before = match &port {
            Some(port) => {
                let mut all = device.interfaces.iter();
                all.find(|own| own.id == *port)
                    .and_then(|own| own.address.clone())
            }
            None => device.address.clone(),
        };
        let session = self.open.session();
        let known = self.addressing.known(session).cloned();
        let known = known.unwrap_or_else(|| Arc::new(Addressing::new(session.shared())));
        match known.standing(offer, &id, port.as_ref()) {
            Standing::Holds => {}
            Standing::Taken => return self.say(texts::no_longer_free(address)),
            Standing::Here => return self.say(texts::already_there(address, &name)),
            Standing::Gone => return self.say(texts::no_longer_offered(address, Some(&name))),
        }
        let command = Command::SetAddress {
            device: id,
            port,
            address: texts::written(address, Some(offer.subnet.prefix()), before.as_deref()),
        };
        match self.session_mut().play(&command) {
            Ok(Some(_)) => {
                let now = self.session().version();
                self.say(texts::given(address, &name, before.as_deref(), now));
            }
            Ok(None) => self.say(texts::already_there(address, &name)),
            Err(refused) => self.refuse(&refused, ctx),
        }
    }
}
