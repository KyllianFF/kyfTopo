//! Le tiroir dans la fenêtre : qui a sa place, et ce qui se tape dans les propriétés. La revue est dans [`super::review`].

use super::{App, Legend, between};
use crate::bar::Bars;
use crate::properties::panel::See;
use crate::properties::{self, Ask, Click, Hands, Then, Typed};
use crate::rename::{Named, place_on};
use crate::theme::Palette;
use eframe::egui::{Context, Event, Key, Ui};
use kyf_app::details;
use kyf_app::model::{ObjectId, one_line};
use kyf_app::plan::Version;
use kyf_app::session::Refused;
use kyf_app::texts;
use kyf_app::tools::Tool;
use kyf_app::{Command, DeviceSetting};

impl App {
    /// Décide qui occupe la place du tiroir, la revue ou les propriétés, et le lui fait. Passer de l'un à l'autre ne bouge pas le plan.
    /// Rend la saisie dont le champ s'en va. `whole` : les barres sans lui.
    pub(super) fn place_drawer(&mut self, ui: &Ui, whole: &Bars) -> Option<Typed> {
        let hands = Hands {
            is_busy: self.tools.is_busy(),
            carries: self.tools.placing().is_some() || self.tools.cable().is_some() || self.catalog.is_open(),
        };
        let before = self.review.room().or(self.properties.room());
        let (work, session) = (self.open.shown(), self.open.session());
        let seen = work.map(|work| (work, session));
        self.review
            .settle(ui.ctx(), properties::room(ui, whole), seen, hands.carries);
        self.properties.step_aside(self.review.is_open());
        let typed = self.properties.settle(ui, whole, (work, session), hands);
        let now = self.review.room().or(self.properties.room());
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
        typed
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
        let is_typing = self.properties.is_typing() || self.rename.is_typing();
        let before = self.session().version();
        self.keep_typing(ctx);
        std::mem::take(&mut self.gives_up) || is_typing && self.session().version() == before
    }

    /// Un clic sur un équipement ouvre le tiroir, sauf si la revue a sa place.
    pub(super) fn follow(&mut self, ui: &Ui, whole: &Bars, before: Version) {
        if self.review.is_open() {
            return;
        }
        let is_writing = self.rename.is_open() || self.insert.is_open() || self.meter.running();
        let click = Click {
            pressed: self.canvas.pressed,
            holds: self.tools.tool() != Tool::Select
                || self.tools.placing().is_some()
                || self.tools.cable().is_some()
                || is_writing,
            moves: self.session().dragged().is_some() || self.tools.frame().is_some(),
            is_busy: self.tools.is_busy(),
            before,
            room: properties::room(ui, whole),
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
        let (all, room) = (ui.max_rect(), properties::room(ui, bars));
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

    /// Ferme le tiroir et rend le clavier à l'équipement. `rings` : son cadre se montre.
    pub(super) fn close_properties(&mut self, ui: &Ui, rings: bool) {
        self.keep_field(ui.ctx());
        self.properties.close();
        self.leave_properties(ui, rings);
    }

    /// Le clavier va du tiroir au plan.
    fn leave_properties(&mut self, ui: &Ui, rings: bool) {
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
        let asks = self.properties.show(ui, &see);
        for ask in asks {
            ui.ctx().request_repaint();
            match ask {
                Ask::Close { by_key } => self.close_properties(ui, by_key),
                Ask::Do(action) => self.act(action, bars, ui),
                Ask::Lock(locked) => self.set(DeviceSetting::Locked(locked), ui.ctx()),
                Ask::Size(size) => self.set(DeviceSetting::Size(size), ui.ctx()),
                Ask::Write(typed) => _ = self.write(typed, false, ui.ctx()),
                Ask::Clear(port) => self.clear_address(port, ui.ctx()),
                Ask::Go(id) => {
                    self.keep_field(ui.ctx());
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
            let _ = self.session_mut().play(&Command::Rename { device, name });
        }
        self.keep_field(ctx);
    }

    /// Garde le champ du tiroir.
    pub(super) fn keep_field(&mut self, ctx: &Context) {
        if let Some(typed) = self.properties.leave(ctx, usize::MAX) {
            self.write(typed, false, ctx);
        }
    }

    /// Écrit une saisie là où elle a commencé, ou nulle part. `stays` : refusée, elle reste dans son champ. Vrai si elle est écrite.
    pub(super) fn write(&mut self, typed: Typed, stays: bool, ctx: &Context) -> bool {
        ctx.request_repaint();
        let is_there = self.open.shown() == Some(typed.work)
            && self.session().document().device(&typed.device).is_some();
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
        match self.session_mut().play(&command) {
            Ok(report) => {
                let device = self.session().document().device(&typed.device);
                let renamed = device.filter(|_| report.is_some() && typed.field == details::Field::Name);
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

    /// La saisie est refusée : son champ la reprend et dit pourquoi, ou un message la cite s'il s'en va.
    fn hand_back(&mut self, typed: Typed, why: String, stays: bool) -> bool {
        if stays {
            let document = self.session().document();
            let own = || details::device(document, &typed.device);
            let value = match &typed.field {
                details::Field::Name => document.device(&typed.device).map(|device| device.name.clone()),
                details::Field::PortAddress(port) => own().and_then(|own| {
                    let one = own.port_addresses.iter().find(|one| one.port == port)?;
                    Some(one_line(one.address))
                }),
                _ => own().and_then(|own| own.address.map(one_line)),
            };
            self.properties.refuse(typed, value.unwrap_or_default(), why);
        } else {
            self.lose(details::not_kept(&typed.text), typed);
        }
        false
    }

    /// Dit qu'une saisie n'est pas gardée, et propose de la copier.
    fn lose(&mut self, text: String, typed: Typed) {
        self.lost = typed.text;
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
