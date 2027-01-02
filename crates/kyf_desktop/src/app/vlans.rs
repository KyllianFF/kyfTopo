//! « VLAN du schéma » dans la fenêtre : l'ouvrir, le fermer, et faire ce qu'il demande.

use super::App;
use crate::properties::panel::See;
use crate::properties::vlans::Ask;
use crate::theme::Palette;
use eframe::egui::{Context, Ui};
use kyf_app::details;
use kyf_app::model::VlanId;
use kyf_app::texts;
use kyf_app::{Command, VlanChange};

impl App {
    /// « VLAN du schéma… », d'un câble, d'un port ou du menu des vues. Le tiroir garde son état : il revient avec sa place.
    pub(super) fn open_vlans(&mut self, ui: &Ui) {
        self.keep_typing(ui.ctx());
        self.catalog.close();
        self.insert.close();
        // Dans une petite fenêtre, une tuile ou un câble en main lui prendrait sa place.
        self.tools.disarm(self.open.session_mut());
        self.review.close();
        self.addressing.close();
        self.all_relations.close();
        self.vlans.open();
        ui.ctx().request_repaint();
    }

    /// « VLAN du schéma… », de l'adressage : il s'ouvre là où une plage s'écrit.
    pub(super) fn open_vlans_to_note(&mut self, ui: &Ui) {
        self.open_vlans(ui);
        self.vlans.open_to_note(self.open.shown(), self.open.session());
    }

    /// Le ferme. `by_key` : le clavier revient au lien qui l'a ouvert, ou au plan s'il n'est plus là.
    pub(super) fn close_vlans(&mut self, ui: &Ui, by_key: bool) {
        self.leave_vlans(ui.ctx());
        if by_key && !self.properties.back_to_vlans() {
            self.leave_properties(ui, true);
        }
        ui.ctx().request_repaint();
    }

    /// Le ferme pour laisser sa place, avec ce qui y est tapé.
    pub(super) fn leave_vlans(&mut self, ctx: &Context) {
        self.keep_vlans(ctx, true);
        self.vlans.close();
    }

    /// Garde ce qui s'y tape, et la déclaration nommée si elle est possible. `closes` : le panneau s'en va.
    pub(super) fn keep_vlans(&mut self, ctx: &Context, closes: bool) {
        self.keep_vlan_card(ctx);
        let ask = self.vlans.leave_form(ctx, self.open.session().document(), closes);
        let Some(ask) = ask else { return };
        let number = match &ask {
            Ask::Declare { number, .. } => Some(*number),
            _ => None,
        };
        let before = self.session().version();
        self.do_vlans(ask, ctx);
        let now = self.session().version();
        // Il part aussitôt : sans cela, rien ne dirait ce qui vient d'être écrit.
        if let Some(number) = number.filter(|_| now != before) {
            self.say(details::vlan_declared(number, now));
        }
    }

    /// Garde le nom et les sous-réseaux qui s'y tapent.
    pub(super) fn keep_vlan_card(&mut self, ctx: &Context) {
        for ask in self.vlans.leave(ctx) {
            self.do_vlans(ask, ctx);
        }
    }

    /// Le pose, et fait ce qu'il demande.
    pub(super) fn show_vlans(&mut self, ui: &Ui, palette: &Palette) {
        let Some(work) = self.open.shown() else {
            return;
        };
        let rises = match self.vlans.room() {
            Some(room) if room.is_below => self.drawer.rises(ui),
            _ => 0.0,
        };
        let see = See {
            palette,
            work,
            session: self.open.session(),
        };
        for ask in self.vlans.show(ui, &see, rises) {
            ui.ctx().request_repaint();
            match ask {
                Ask::Close { by_key } => self.close_vlans(ui, by_key),
                Ask::Follow(vlan) => {
                    // Le nom qui se tapait s'écrit d'abord : le bandeau le dit.
                    self.close_vlans(ui, true);
                    self.session_mut().follow(Some(vlan));
                }
                ask => self.do_vlans(ask, ui.ctx()),
            }
        }
    }

    /// Fait ce que demande le panneau : un pas à annuler au plus.
    pub(super) fn do_vlans(&mut self, ask: Ask, ctx: &Context) {
        ctx.request_repaint();
        let document = self.session().document();
        let text = match &ask {
            Ask::Name { work, name, .. }
            | Ask::Declare { work, name, .. }
            | Ask::Subnets { work, text: name, .. } => {
                if self.open.shown() != Some(*work) {
                    return self.lose_text(details::not_kept(name), name.clone());
                }
                if !self.session().changes() {
                    return self.lose_text(details::not_kept_read_only(name), name.clone());
                }
                name.clone()
            }
            _ => String::new(),
        };
        let command = match &ask {
            Ask::Close { .. } | Ask::Follow(_) => return,
            Ask::Lose(text) => return self.lose_text(details::not_kept(text), text.clone()),
            Ask::Name { number, name, .. } => Command::SetVlan {
                number: *number,
                change: VlanChange::Name(name.clone()),
            },
            Ask::Subnets { number, text, .. } => Command::SetVlan {
                number: *number,
                change: details::subnets_change(text),
            },
            Ask::Color(number, color) => Command::SetVlan {
                number: *number,
                change: VlanChange::Color(Some(*color)),
            },
            Ask::Declare {
                number, name, color, ..
            } => Command::DeclareVlan {
                number: *number,
                name: name.clone(),
                color: Some(*color),
            },
            Ask::Adopt(number) => Command::DeclareVlan {
                number: *number,
                name: String::new(),
                color: details::COLORS
                    .get(details::next_color(document))
                    .map(|(color, _)| *color),
            },
            Ask::AdoptAll => details::declare_all(&details::vlans(document)),
            Ask::Remove(line) => Command::RemoveVlan { number: line.number },
        };
        match self.session_mut().play(&command) {
            Ok(Some(_)) => self.after_vlan(&ask, &command),
            Ok(None) => {}
            Err(refused) if let Ask::Subnets { number, stays, .. } = &ask => {
                if *stays {
                    let value = details::subnets(self.session().document(), *number).text;
                    self.vlans
                        .refuse(text, value, texts::refused(&refused).to_string());
                } else {
                    self.lose_text(details::not_kept(&text), text);
                }
            }
            Err(refused) => {
                self.refuse(&refused, ctx);
                if !text.is_empty() {
                    self.lose_text(details::not_kept(&text), text);
                }
            }
        }
    }

    fn after_vlan(&mut self, ask: &Ask, command: &Command) {
        match ask {
            Ask::Declare { number, .. } => self.vlans.welcome(*number, false),
            Ask::Adopt(number) => self.vlans.welcome(*number, true),
            Ask::AdoptAll => {
                let Command::DeclareVlans { vlans } = command else {
                    return;
                };
                let numbers: Vec<VlanId> = vlans.iter().map(|(number, _)| *number).collect();
                if let Some(first) = numbers.first() {
                    self.vlans
                        .welcome_all(*first, details::vlans_declared(numbers.len()));
                }
            }
            Ask::Remove(line) => {
                self.vlans.gone(line.number);
                let session = self.session();
                let notice = details::vlan_removed(session.document(), line, session.version());
                self.say(notice);
            }
            Ask::Close { .. }
            | Ask::Follow(_)
            | Ask::Name { .. }
            | Ask::Subnets { .. }
            | Ask::Color(..)
            | Ask::Lose(_) => {}
        }
    }
}
