//! Le tiroir dans la fenêtre : qui a sa place, et ce qui se tape dans les propriétés. La revue est dans [`super::review`].

use super::{App, Legend, between};
use crate::bar::Bars;
use crate::drawer::Room;
use crate::properties::panel::See;
use crate::properties::{self, Ask, Click, Hands, Then, Typed};
use crate::rename::{Named, place_on};
use crate::review::Travel;
use crate::theme::Palette;
use eframe::egui::{Context, Event, Key, Order, Ui};
use kyf_app::details;
use kyf_app::model::{ObjectId, one_line};
use kyf_app::plan::Version;
use kyf_app::session::Refused;
use kyf_app::texts;
use kyf_app::tools::Tool;
use kyf_app::{Command, DeviceSetting, PortSetting};

impl App {
    /// Décide qui occupe la place du tiroir, la revue ou les propriétés, et le lui fait. Passer de l'un à l'autre ne bouge pas le plan.
    /// Rend la saisie dont le champ s'en va. `whole` : les barres sans lui.
    pub(super) fn place_drawer(&mut self, ui: &Ui, whole: &Bars) -> Option<Typed> {
        let hands = Hands {
            is_busy: self.tools.is_busy(),
            carries: self.has_hands() || self.catalog.is_open(),
        };
        let before = self.side_room();
        let (work, session) = (self.open.shown(), self.open.session());
        let seen = work.map(|work| (work, session));
        self.review
            .settle(ui.ctx(), properties::room(ui, whole), seen, hands.carries);
        let lost = self
            .vlans
            .settle(ui.ctx(), properties::room(ui, whole), seen, hands.carries);
        self.addressing.settle(
            ui,
            whole,
            seen,
            (hands.carries, self.properties.reads_addresses()),
        );
        self.all_relations
            .settle(properties::room(ui, whole), seen, hands.carries);
        self.properties.step_aside(self.has_panel());
        let typed = self.properties.settle(ui, whole, (work, session), hands);
        let changes = session.changes();
        // En fermant kyfTopo, plus rien ne se dit : la sortie n'attend pas. Et un schéma qui vient de changer efface les messages à l'image
        // suivante : celui-ci l'attend.
        if !self.leaves()
            && self.is_same_plan()
            && let Some((ports, typed)) = self.properties.lose_shared(changes)
        {
            let is_read_only = work == Some(typed.work) && !changes;
            self.lose(details::not_applied(ports, is_read_only), typed);
        }
        let now = self.side_room();
        if before != now {
            self.drawer.fill(now);
        }
        let free = between(ui.max_rect(), &self.with_drawer(ui, whole));
        // Le menu des ports a aussi pu le faire glisser, et le rendra.
        let ports = self.ports.slid(self.open.shown(), self.open.session().view());
        let left = self.drawer.slid().1 - ports.0;
        if let Some(by) = self.properties.slides(ui, self.open.session(), left, free) {
            self.drawer.slide(by + self.drawer.slid().1, false);
        }
        for lost in lost {
            self.do_vlans(lost, ui.ctx());
        }
        typed
    }

    /// Vrai si un panneau a pris la place des propriétés. Il n'y en a jamais qu'un : chacun ferme les autres en s'ouvrant.
    fn has_panel(&self) -> bool {
        self.review.is_open()
            || self.vlans.is_open()
            || self.addressing.is_open()
            || self.all_relations.is_open()
    }

    /// La place de ce qui est ouvert à côté du plan : la revue, les VLAN, l'adressage ou les relations du schéma, ou les propriétés.
    pub(super) fn side_room(&self) -> Option<Room> {
        let own = self.review.room().or(self.vlans.room());
        let own = own.or(self.addressing.room()).or(self.all_relations.room());
        own.or(self.properties.room())
    }

    /// Un clic dans le tiroir y garde le clavier, même là où rien ne le prend : un fond, un onglet, un titre. Il revient au plan d'un clic sur
    /// lui, ou quand une touche ou un lien l'y mène.
    pub(super) fn stay_beside(&mut self, ui: &Ui) {
        let Some(room) = self.side_room() else {
            self.is_beside = false;
            return;
        };
        let pressed = ui.input(|input| {
            let mut events = input.events.iter().rev();
            events.find_map(|event| match event {
                Event::PointerButton {
                    pos, pressed: true, ..
                } => Some(*pos),
                _ => None,
            })
        });
        // Un menu ouvert par-dessus n'est pas à lui.
        let is_in = |at| {
            room.rect.contains(at)
                && ui
                    .ctx()
                    .layer_id_at(at)
                    .is_some_and(|own| own.order <= Order::Middle)
        };
        if pressed.is_some_and(is_in) {
            self.is_beside = true;
            self.canvas.leave_keyboard(ui);
        } else if self.canvas.has_keyboard(ui) {
            self.is_beside = false;
        }
    }

    /// Les touches et le clic qui quittent un champ du tiroir, avant que le plan ne les voie.
    pub(super) fn type_on(&mut self, ui: &Ui) {
        let (is_pressed, is_held) = ui.input(|input| {
            let pointer = &input.pointer;
            (
                pointer.any_pressed(),
                pointer.any_down() || pointer.any_released(),
            )
        });
        self.gives_up &= is_held;
        self.properties.take_all(ui.ctx(), self.is_beside);
        let before = self.session().version();
        let Some((typed, field, then)) = self.properties.listen(ui.ctx()) else {
            return;
        };
        ui.ctx().request_repaint();
        let is_kept = typed.is_none_or(|typed| self.write(typed, then == Then::Stay, ui.ctx()));
        if is_pressed && then == Then::Leave {
            self.gives_up = self.properties.had_typed() && self.session().version() == before;
        }
        match then {
            Then::Stay if is_kept => {
                if let Some(field) = field {
                    self.properties.stay(field);
                }
            }
            Then::Plan => self.leave_properties(ui, true),
            Then::Stay | Then::Leave => {}
        }
    }

    /// Vrai si « Annuler » n'a qu'à abandonner la saisie en cours, qui n'écrit rien. Un lecteur d'écran appuie sans quitter le champ.
    pub(super) fn gives_up(&mut self, ctx: &Context) -> bool {
        if self.properties.give_up_form()
            || self.properties.give_up_shared(self.gives_up)
            || self.vlans.give_up()
            || self.relation_bar.give_up()
        {
            return true;
        }
        let is_typing = self.properties.is_typing() || self.rename.is_typing() || self.writing.is_typing();
        let before = self.session().version();
        self.keep_typing(ctx);
        std::mem::take(&mut self.gives_up) || is_typing && self.session().version() == before
    }

    /// Un clic sur un équipement ouvre le tiroir, sauf si la revue a sa place.
    pub(super) fn follow(&mut self, ui: &Ui, whole: &Bars, before: Version) {
        if self.has_panel() {
            return;
        }
        let is_writing =
            self.rename.is_open() || self.writing.is_open() || self.insert.is_open() || self.meter.running();
        let click = Click {
            pressed: self.canvas.pressed,
            holds: self.tools.tool() != Tool::Select || self.has_hands() || is_writing,
            moves: self.session().dragged().is_some() || self.tools.frame().is_some(),
            is_busy: self.tools.is_busy(),
            before,
            room: crate::properties::room(ui, whole),
        };
        self.properties.follow(ui, self.open.session(), &click);
    }

    /// Alt+Entrée, « Propriétés » d'un menu ou de la petite barre.
    pub(super) fn open_properties(&mut self, ui: &Ui, bars: &Bars) {
        if self.session().selection().is_empty() && self.canvas.has_keyboard(ui) {
            // Rien n'est choisi, mais le clavier est sur un équipement.
            let current = self.session().stops(true).current.map(|spot| spot.id);
            self.session_mut().select(current);
        }
        if let Some(id) = self.session().selected().map(|device| device.id.clone()) {
            self.bring_back(ui, bars, &id);
        } else if let Some(id) = self.session().only_cables().first().cloned() {
            // Perdu de vue, le câble revient aussi. En voir une partie suffit.
            self.session_mut().go_to(Some(&id), bars.insets());
        } else if let Some(id) = self.session().only_relations().first().cloned() {
            self.session_mut().go_to(Some(&id), bars.insets());
        }
        self.catalog.close();
        self.insert.close();
        let by_mouse = ui.input(|input| input.pointer.any_released());
        // Entrée ferait aussitôt quitter le champ où l'on arrive.
        ui.input_mut(|input| {
            input
                .events
                .retain(|event| !matches!(event, Event::Key { key: Key::Enter, .. }));
        });
        self.review.close();
        self.leave_vlans(ui.ctx());
        self.addressing.close();
        self.all_relations.close();
        self.properties.open(!by_mouse);
        ui.ctx().request_repaint();
    }

    /// Perdu de vue, l'équipement dont le tiroir s'ouvre revient pour de bon. S'il se voit, rien ne bouge ici : ce que le tiroir couvrira
    /// ne glisse que le temps qu'il est ouvert.
    fn bring_back(&mut self, ui: &Ui, bars: &Bars, id: &ObjectId) {
        if self.travel.is_some() && self.is_pointed() {
            // La revue l'y amène déjà.
            return;
        }
        let (all, room) = (ui.max_rect(), crate::properties::room(ui, bars));
        let right = if room.is_below {
            0.0
        } else {
            all.right() - room.rect.left()
        };
        // La légende peut se plier pour le tiroir : ce qu'elle couvre alors n'est pas perdu.
        let taken = self.legend.takes(all.width(), right);
        let legend = Legend::place(ui).filter(|_| taken > 0.0);
        let place = self.session().place(id).map(|place| place_on(all.min, &place));
        let is_under = place
            .zip(legend)
            .is_some_and(|(place, legend)| legend.intersects(place));
        if is_under || !self.session().sees(id, bars.with_legend(0.0).insets()) {
            self.session_mut()
                .go_to(Some(id), bars.with_legend(taken).insets());
        }
    }

    /// « Centrer sur la vue » : l'équipement va au milieu de ce que laissent les barres et le tiroir. Rien d'autre ne change.
    fn center_on(&mut self, device: &ObjectId, bars: &Bars) {
        let session = self.open.session();
        let (from, to) = (session.view(), session.view_around(device, bars.insets()));
        let pair = self.open.shown().zip(to);
        self.travel = pair.and_then(|(work, to)| Travel::new(work, from, to));
    }

    /// Ferme le tiroir et rend le clavier à l'équipement. `rings` : son cadre se montre.
    pub(super) fn close_properties(&mut self, ui: &Ui, rings: bool) {
        self.keep_field(ui.ctx());
        self.properties.close();
        self.leave_properties(ui, rings);
    }

    /// Le clavier va du tiroir au plan.
    pub(super) fn leave_properties(&mut self, ui: &Ui, rings: bool) {
        let session = self.open.session_mut();
        let first = session.selection().first().cloned();
        if let Some(id) = first {
            session.hold(&id);
            self.canvas.take_keyboard(ui, &id);
            self.canvas.comes_back(rings);
        }
    }

    /// Le pose, et fait ce qu'il demande.
    pub(super) fn show_properties(&mut self, ui: &Ui, palette: &Palette, bars: &Bars) {
        let Some(work) = self.open.shown() else {
            return;
        };
        let see = See {
            palette,
            work,
            session: self.open.session(),
        };
        self.properties
            .set_swap(self.tools.swaps().map(|(link, side)| (link.clone(), side)));
        let known = self.addressing.known(self.open.session()).cloned();
        let is_late = self.addressing.is_late(self.open.session());
        self.properties.set_addressing(known, is_late);
        let asks = self.properties.show(ui, &see);
        for ask in asks {
            ui.ctx().request_repaint();
            match ask {
                Ask::Close { by_key } => self.close_properties(ui, by_key),
                Ask::Do(action) => self.act(action, bars, ui),
                Ask::Center(device) => self.center_on(&device, bars),
                Ask::Lock(locked) => self.set(DeviceSetting::Locked(locked), ui.ctx()),
                Ask::Size(size) => self.set(DeviceSetting::Size(size), ui.ctx()),
                // Les ports choisis : on vient de le demander, comme avec Entrée.
                Ask::Write(typed) if typed.field.is_shared() => {
                    let field = typed.field.clone();
                    if self.write(typed, true, ui.ctx()) {
                        self.properties.stay(field);
                    }
                }
                Ask::Write(typed) => _ = self.write(typed, false, ui.ctx()),
                Ask::Clear(port) => self.clear_address(port, ui.ctx()),
                Ask::Play(command) => self.play_ports(&command, ui.ctx()),
                Ask::Also(on) => self.show_also(on, ui.ctx()),
                Ask::Erase => self.erase(ui.ctx()),
                Ask::Deed(deed) => self.do_deed(ui, deed, bars),
                Ask::Vlans => self.open_vlans(ui),
                Ask::Addressing => self.open_addressing_here(ui),
                Ask::Give(device, port, offer) => self.give_address(&device, port, &offer, ui.ctx()),
                Ask::Relate(command) => self.relate(&command, ui.ctx()),
                Ask::Grant(command, said) => self.grant_vlan(&command, said, ui.ctx()),
                Ask::Choose { relation, by_key } => self.choose_relation(ui, relation, by_key, bars),
                Ask::Cable { cable, by_key } => self.choose_cable(ui, cable, by_key, bars),
                Ask::Review { by_key } => self.back_to_review(ui, by_key),
                Ask::Go(id) => {
                    self.keep_field(ui.ctx());
                    self.page_of(&id, ui.ctx());
                    self.session_mut().reveal(&id);
                    self.give_keyboard(ui, &id, bars);
                }
            }
        }
    }

    /// Règle l'équipement choisi.
    fn set(&mut self, setting: DeviceSetting, ctx: &Context) {
        self.keep_field(ctx);
        let objects = self.session().selection().to_vec();
        let command = Command::SetDevice { objects, setting };
        if let Err(refused) = self.session_mut().play(&command) {
            self.refuse(&refused, ctx);
        }
    }

    /// Règle, ajoute ou retire des ports. Un port ajouté se déplie.
    fn play_ports(&mut self, command: &Command, ctx: &Context) {
        self.keep_field(ctx);
        let Some(work) = self.open.shown() else { return };
        let name = |session: &kyf_app::session::Session, device: &ObjectId, port: &ObjectId| {
            let mut ports = session.document().device(device)?.interfaces.iter();
            ports.find(|own| own.id == *port).map(|port| port.name.clone())
        };
        let gone = match command {
            Command::RemovePort { device, port } => name(self.session(), device, port),
            _ => None,
        };
        let report = match self.session_mut().play(command) {
            Ok(Some(report)) => report,
            Ok(None) => return,
            Err(refused) => return self.refuse(&refused, ctx),
        };
        let setting = match command {
            Command::SetPorts { setting, .. } => Some(setting),
            _ => None,
        };
        if let Some(PortSetting::Vlans(_)) = setting {
            let version = self.session().version();
            self.properties.wrote(version, None);
        }
        if let Some(name) = gone {
            self.properties.goes_to_list();
            self.properties.tell(work, details::port_removed(&name));
        }
        if let (Some(port), Command::AddPort { device }) = (report.port, command) {
            let name = name(self.session(), device, &port).unwrap_or_default();
            self.properties.tell(work, details::port_added(&name));
            self.properties.welcome(port);
        }
    }

    /// Donne un VLAN à des ports depuis l'onglet Réseau. Refusé, le formulaire garde ce qui y est écrit.
    fn grant_vlan(&mut self, command: &Command, said: String, ctx: &Context) {
        self.keep_field(ctx);
        let Some(work) = self.open.shown() else { return };
        match self.session_mut().play(command) {
            Ok(report) => {
                self.properties.fold_grant();
                if report.is_some() {
                    self.properties.tell(work, said);
                }
            }
            Err(refused) => self.refuse(&refused, ctx),
        }
    }

    /// Retire l'adresse de ce port de l'équipement choisi. Un port sans adresse n'y perd rien : sa rangée s'en va.
    fn clear_address(&mut self, port: ObjectId, ctx: &Context) {
        self.keep_field(ctx);
        let Some((work, device)) = self.open.shown().zip(self.session().selected()) else {
            return;
        };
        let known = device.interfaces.iter().find(|known| known.id == port);
        let name = known.map(|known| known.name.clone()).unwrap_or_default();
        let command = Command::SetAddress {
            device: device.id.clone(),
            port: Some(port),
            address: String::new(),
        };
        match self.session_mut().play(&command) {
            Ok(Some(_)) => self.properties.tell(work, details::address_removed(&name)),
            Ok(None) => {}
            Err(refused) => self.refuse(&refused, ctx),
        }
    }

    /// Garde tout ce qui s'écrit, comme un clic ailleurs : le nom sur le plan, puis le champ du tiroir. À appeler avant tout ce qui
    /// change de schéma, l'enregistre ou le ferme. Un nom refusé laisse l'ancien.
    pub(super) fn keep_typing(&mut self, ctx: &Context) {
        if let Some(Named { device, name, .. }) = self.rename.leave(ctx, usize::MAX) {
            let command = self.naming_of(&device, name);
            let _ = self.session_mut().play(&command);
        }
        self.keep_note(ctx);
        self.keep_page_name(ctx);
        self.keep_relation_name(ctx);
        self.keep_field(ctx);
        self.keep_vlans(ctx, false);
    }

    /// Garde le champ du tiroir, et le nom d'un VLAN que l'on y déclare.
    pub(super) fn keep_field(&mut self, ctx: &Context) {
        while let Some(typed) = self.properties.leave(ctx, usize::MAX) {
            self.write(typed, false, ctx);
        }
        self.keep_vlan_card(ctx);
    }

    /// Écrit une saisie là où elle a commencé, ou nulle part. `stays` : refusée, elle reste dans son champ. Vrai si elle est écrite.
    pub(super) fn write(&mut self, typed: Typed, stays: bool, ctx: &Context) -> bool {
        ctx.request_repaint();
        let session = self.session();
        let is_known = session.document().device(&typed.device).is_some()
            || session.link(&typed.device).is_some()
            || session.relation(&typed.device).is_some();
        let is_there = self.open.shown() == Some(typed.work) && is_known;
        if !is_there {
            self.lose(details::not_kept(&typed.text), typed);
            return false;
        }
        if !self.session().changes() {
            self.lose(details::not_kept_read_only(&typed.text), typed);
            return false;
        }
        let command = match typed.field.command(&typed.device, &typed.text) {
            Ok(command) => command,
            Err(why) => return self.hand_back(typed, why.to_string(), stays),
        };
        let before = self.port_of(&typed);
        let turns = self.turns_to_trunk(&typed);
        let since = self.properties.since();
        // Un VLAN déclaré part et revient avec ce qui l'a fait déclarer.
        let played = match since.filter(|_| matches!(typed.field, details::Field::NewVlan(..))) {
            Some(since) => self.session_mut().play_with(&command, since),
            None => self.session_mut().play(&command),
        };
        match played {
            Ok(report) => {
                if report.is_some() {
                    self.after_vlans(&typed, before);
                    if let Some(text) = turns {
                        self.properties.tell(typed.work, text.to_owned());
                    }
                }
                let device = self.session().document().device(&typed.device);
                let renamed = device.filter(|_| {
                    report.is_some() && matches!(typed.field, details::Field::Name | details::Field::Title)
                });
                if let Some(device) = renamed {
                    let notice = texts::renamed(&device.name);
                    self.properties.tell(typed.work, notice.text);
                }
                true
            }
            Err(Refused::ReadOnly) => {
                self.lose(details::not_kept_read_only(&typed.text), typed);
                false
            }
            Err(refused) => self.hand_back(typed, texts::refused(&refused).to_string(), stays),
        }
    }

    /// Ce qu'il faut dire d'un câble dont on écrit les VLAN tagués : ses ports en accès passent en trunk.
    fn turns_to_trunk(&self, typed: &Typed) -> Option<&'static str> {
        if typed.field != details::Field::Tagged || one_line(&typed.text).is_empty() {
            return None;
        }
        let own = details::cable(self.session().document(), &typed.device)?;
        own.vlans?.trunk_notice()
    }

    /// Le port dont ce champ écrit une valeur.
    fn port_of(&self, typed: &Typed) -> Option<details::PortDetails> {
        use details::Field::{PortDescription, PortName, PortSpeed, PortTagged, PortUntagged, PortVoice};
        let (PortName(port)
        | PortSpeed(port)
        | PortDescription(port)
        | PortUntagged(port)
        | PortTagged(port)
        | PortVoice(port)) = &typed.field
        else {
            return None;
        };
        details::port_details(self.session().document(), &typed.device, port)
    }

    /// Des VLAN viennent de s'écrire : ce qui se déclare ensuite s'y joint, et un changement de mode se dit.
    fn after_vlans(&mut self, typed: &Typed, before: Option<details::PortDetails>) {
        use details::Field::{
            NewVlan, PortTagged, PortUntagged, PortVoice, PortsAccess, PortsBoth, PortsTrunk,
        };
        let after = match &typed.field {
            PortsAccess(_) | PortsBoth(..) => None,
            PortsTrunk(ports) => {
                let notice = details::untagged_notice(self.session().document(), &typed.device, ports);
                if let Some(notice) = notice {
                    self.say(notice);
                }
                None
            }
            PortTagged(_) | PortUntagged(_) | PortVoice(_) => {
                let pair = before.zip(self.port_of(typed));
                pair.and_then(|(before, after)| details::mode_notice(&before, &after))
            }
            NewVlan(number, _) => Some(details::declared(*number)),
            _ => return,
        };
        let version = self.session().version();
        self.properties.wrote(version, Some(&typed.field));
        if let Some(text) = after {
            self.properties.tell(typed.work, text);
        }
    }

    /// La saisie est refusée : son champ la reprend et dit pourquoi, ou un message la cite s'il s'en va.
    fn hand_back(&mut self, typed: Typed, why: String, stays: bool) -> bool {
        if stays {
            let document = self.session().document();
            let own = || details::device(document, &typed.device);
            let value = match &typed.field {
                details::Field::Name | details::Field::Title => {
                    document.device(&typed.device).map(|device| device.name.clone())
                }
                details::Field::PortAddress(port) => own().and_then(|own| {
                    let one = own.port_addresses.iter().find(|one| one.port == port)?;
                    Some(one_line(one.address))
                }),
                details::Field::Address => own().and_then(|own| own.address.map(one_line)),
                details::Field::Detail(text) => document
                    .device(&typed.device)
                    .map(|device| details::text_of(device, *text)),
                details::Field::Details(text, devices) => details::common(document, devices, *text),
                details::Field::RelationName => self
                    .session()
                    .relation(&typed.device)
                    .map(|own| one_line(&own.name)),
                details::Field::PortName(_) => self.port_of(&typed).map(|port| port.name),
                details::Field::PortSpeed(_) => self.port_of(&typed).map(|port| port.speed),
                details::Field::PortDescription(_) => self.port_of(&typed).map(|port| port.description),
                details::Field::PortUntagged(_) => self.port_of(&typed).map(|port| port.untagged),
                details::Field::PortVoice(_) => self.port_of(&typed).map(|port| port.voice),
                details::Field::PortTagged(_) => self.port_of(&typed).map(|port| port.tagged),
                details::Field::Voice(_) => {
                    let own = details::cable(document, &typed.device);
                    own.and_then(|own| own.voice).map(|voice| voice.value.text())
                }
                details::Field::BundleName(bundle) => {
                    let mut all = document.aggregates().iter();
                    all.find(|one| one.id == *bundle).map(|one| one_line(&one.name))
                }
                details::Field::Speed | details::Field::Untagged | details::Field::Tagged => {
                    details::cable(document, &typed.device).and_then(|own| match typed.field {
                        details::Field::Speed => own.speed.map(|speed| speed.mbits().to_string()),
                        details::Field::Untagged => own.vlans.map(|vlans| vlans.untagged.text()),
                        _ => own.vlans.map(|vlans| vlans.tagged.text()),
                    })
                }
                _ => None,
            };
            self.properties.refuse(typed, value.unwrap_or_default(), why);
        } else {
            self.lose(details::not_kept(&typed.text), typed);
        }
        false
    }

    /// Dit qu'une saisie n'est pas gardée, et propose de la copier.
    fn lose(&mut self, text: String, typed: Typed) {
        self.lose_text(text, typed.text);
    }

    /// Dit que cette saisie n'a pas été gardée, et la laisse à copier.
    pub(super) fn lose_text(&mut self, text: String, lost: String) {
        self.lost = lost;
        self.notices.lost(text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Sample;
    use kyf_app::files::Work;

    /// Le schéma montré n'est plus celui de la saisie, ou son équipement n'est plus là : rien ne s'écrit, et la saisie se copie encore.
    #[test]
    fn une_saisie_ne_s_ecrit_que_la_ou_elle_a_commence() {
        let ctx = Context::default();
        for (is_there, is_shown) in [(true, false), (false, true), (true, true)] {
            let mut app = App::with(Sample::Siege, String::new());
            let before = app.session().document().clone();
            let writes = is_there && is_shown;
            let known = before.devices()[0].id.clone();
            let device = if is_there { known } else { ObjectId::new("parti") };
            let work = if is_shown {
                app.open.shown().unwrap()
            } else {
                Work::start()
            };
            let typed = Typed {
                work,
                device,
                field: details::Field::Name,
                text: "Ailleurs".to_owned(),
            };
            assert_eq!(app.write(typed, true, &ctx), writes);
            assert_eq!(*app.session().document() != before, writes);
            assert_eq!(app.lost == "Ailleurs", !writes);
            assert_eq!(app.notices.is_shown(), !writes);
            app.answer_message(None, &ctx);
            assert_eq!(app.lost == "Ailleurs", !writes, "le message est encore là");
            // Un autre message prend sa place : la saisie s'en va avec lui.
            app.say(texts::renamed("PC-101"));
            app.answer_message(None, &ctx);
            assert!(app.lost.is_empty());
        }
    }
}
