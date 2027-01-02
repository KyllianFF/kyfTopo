//! Ce qui se tape dans l'onglet Ports : le port déplié, le champ des ports choisis, et la déclaration d'un VLAN.

use super::panel::{Row, See, UNDER_LABEL, is_step};
use super::pieces::{Note, Tone, choice, label};
use super::port_row::mono;
use super::ports::{BETWEEN, Bulk, Holder, Ports, ROWS, part, row_id};
use super::{Ask, Enter, Entry, Properties, Typed, entry_id};
use crate::theme::{self, Palette, RADIUS_TOUCH, TEXT, regular};
use crate::widgets::{
    Button, Field, Glyph, Look, SMALL_HEIGHT, bound_to, catch_up, clip_node, enter_field, focus_ring,
};
use eframe::egui::{
    Context, Id, Key, Modifiers, Rect, Response, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2, WidgetInfo,
    accesskit::Role, pos2, vec2,
};
use kyf_app::details::{self, UnknownVlans};
use kyf_app::files::Work;
use kyf_app::model::{ObjectId, PortMode, VlanId, one_line};
use kyf_app::{Command, PortSetting, VlanSetting};

/// Le côté d'une couleur à choisir.
const SHADE: f32 = 22.0;
/// Ce que le cadre de la déclaration laisse autour de ses champs.
const PAD: f32 = 9.0;
/// Combien d'autres bouts se lisent, pour un port qui a plusieurs câbles.
const MOST_ENDS: usize = 4;

/// Un VLAN à déclarer, et où.
struct Offer {
    unknown: Option<UnknownVlans>,
    /// Le port déplié qui le porte. `None` : les ports choisis.
    port: Option<ObjectId>,
}

/// La déclaration d'un VLAN : son nom se tape ici, et part avec le bouton, Entrée, ou en allant ailleurs.
pub(super) struct Form {
    key: (Work, ObjectId),
    number: VlanId,
    name: String,
    /// Le rang de sa couleur.
    color: usize,
    /// Le clavier y était à l'image d'avant.
    had_keyboard: bool,
    /// Le port déplié où elle s'est ouverte. `None` : sous les ports choisis.
    port: Option<ObjectId>,
    /// Le bouton qui l'a ouverte.
    button: Id,
}

impl Form {
    /// Vrai si un nom y est tapé : il ne se perd pas.
    pub(super) fn is_named(&self) -> bool {
        !one_line(&self.name).is_empty()
    }

    fn id(&self) -> Id {
        entry_id(self.key.0, &self.key.1, &self.field(None))
    }

    fn field(&self, color: Option<kyf_app::model::Color>) -> Entry {
        Entry::NewVlan(self.number, color)
    }

    fn typed(self) -> Typed {
        let color = details::COLORS.get(self.color).map(|(color, _)| *color);
        Typed {
            field: self.field(color),
            work: self.key.0,
            device: self.key.1,
            text: self.name,
        }
    }
}

impl Ports {
    /// Vrai si le clavier est dans une déclaration où rien n'est tapé, ou dans le filtre tel qu'on l'a trouvé : Ctrl+Z est alors pour le schéma.
    pub(super) fn rests(&self, ctx: &Context) -> bool {
        let form = self.form.as_ref().filter(|form| form.name.is_empty());
        form.is_some_and(|form| ctx.memory(|memory| memory.has_focus(form.id()))) || self.seeks_nothing(ctx)
    }

    /// Vrai si l'on a tapé le nom d'un VLAN à déclarer.
    pub(super) fn is_naming(&self) -> bool {
        self.form.as_ref().is_some_and(Form::is_named)
    }

    /// Le schéma et l'équipement d'où vient cette déclaration, si un nom y est tapé.
    pub(super) fn naming(&self) -> Option<&(Work, ObjectId)> {
        let form = self.form.as_ref().filter(|form| form.is_named());
        form.map(|form| &form.key)
    }

    /// Ferme la déclaration, avec ce qui est tapé dans les `count` premiers événements de cette image. Rend ce qu'il faut écrire si un nom y
    /// est tapé : il est gardé, comme le reste.
    pub(super) fn named(&mut self, ctx: &Context, count: usize) -> Option<Typed> {
        let form = self.form.as_mut()?;
        let id = form.id();
        if count > 0 && ctx.memory(|memory| memory.has_focus(id)) {
            let events = ctx.input(|input| input.events.clone());
            let most = form.field(None).most();
            let count = count.min(events.len());
            catch_up(ctx, id, &mut form.name, None, most, &events[..count]);
        }
        self.form.take_if(|form| form.is_named()).map(Form::typed)
    }

    /// Ferme une déclaration dont le port vient de se replier ou de partir. Rend ce qu'il faut écrire si un nom y est tapé.
    pub(super) fn orphan(&mut self) -> Option<Typed> {
        let form = self
            .form
            .take_if(|form| form.port.as_ref().is_some_and(|port| !self.open.has(port)))?;
        form.is_named().then(|| form.typed())
    }

    /// Échap : ce qui se referme sous le clavier, et où il va ensuite.
    pub(super) fn escape(&mut self) -> Option<Enter> {
        match self.holder {
            Holder::Form => self.form.take().map(|form| Enter::At(form.button)),
            Holder::Bulk => {
                (self.draft, self.voice) = (None, None);
                let name = match self.bulk.take()? {
                    Bulk::Access => details::ACCESS_FOR,
                    Bulk::Trunk => details::TRUNK_FOR,
                    Bulk::Unite => details::UNITE,
                };
                Some(Enter::Press(name))
            }
            Holder::Filter => self.empty_filter().or_else(|| self.every_vlan()),
            Holder::Vlan => self.every_vlan(),
            Holder::None => None,
        }
    }
}

impl Properties {
    /// Un port déplié : ses liens s'il en a plusieurs, son nom, son débit, ce que l'on en note, son mode, ses VLAN, son adresse, et ce qu'on peut
    /// en faire.
    pub(super) fn unfolded(
        &mut self,
        ui: &mut Ui,
        see: &See<'_>,
        key: &(Work, ObjectId),
        port: &ObjectId,
        asks: &mut Vec<Ask>,
    ) {
        let (palette, device) = (see.palette, &key.1);
        let now = self.ports.known.remove(port);
        let now = now.or_else(|| details::port_details(see.session.document(), device, port));
        let Some(now) = now else { return };
        self.ports.known.insert(port.clone(), now.clone());
        // Les phrases ne bougent pas tant qu'un bouton est enfoncé : ce que l'on vise resterait sous le pointeur.
        let is_held = ui.input(|input| input.pointer.any_down());
        let before = self.ports.before.remove(port).filter(|_| is_held);
        let said = before.unwrap_or_else(|| now.clone());
        self.ports.before.insert(port.clone(), said.clone());
        let changes = see.session.changes();

        let (_, top) = ui.allocate_space(vec2(ui.available_width(), 6.0));
        let whole = ui.available_rect_before_wrap();
        let place = whole
            .with_min_x(whole.left() + 2.0)
            .with_max_x(whole.right() - 2.0);
        let builder = UiBuilder::new()
            .max_rect(place)
            .scope_id(Id::unique(("Port déplié", key.0, device, port)))
            .accessibility_role(Role::Group)
            .accessibility_label(format!("Port {}", details::whole_port_name(&now.name)));
        let mut child = ui.new_child(builder);
        let inner = &mut child;
        self.ends(inner, see, port, asks);
        let font = || regular(TEXT);
        let row = |field: Entry, value, hint| Row {
            device,
            name: match field {
                Entry::PortName(_) => Entry::PortName(port.clone()).label(),
                Entry::PortSpeed(_) => Entry::PortSpeed(port.clone()).label(),
                Entry::PortDescription(_) => Entry::PortDescription(port.clone()).label(),
                Entry::PortUntagged(_) => Entry::PortUntagged(port.clone()).label(),
                _ => Entry::PortTagged(port.clone()).label(),
            },
            field,
            value,
            hint,
            font: font(),
        };
        let note = |text: &Option<String>| {
            let note = text.clone().map(|text| Note::new(Tone::Warning, text));
            note.into_iter().collect::<Vec<_>>()
        };
        let name = row(Entry::PortName(port.clone()), &now.name, "");
        let speed = row(Entry::PortSpeed(port.clone()), &now.speed, "Non précisé");
        let notes = [note(&said.name_note), Vec::new()];
        self.pair(inner, see, [name, speed], notes, asks);

        inner.add_space(ROWS);
        let hint = if changes { "" } else { details::NO_NOTE };
        let noted = row(Entry::PortDescription(port.clone()), &now.description, hint);
        self.entry(inner, see, noted, Vec::new(), asks);

        inner.add_space(ROWS);
        let line = inner.cursor().top();
        label(inner, palette, details::MODE);
        self.vlans_link(inner, palette, line, Some(port), asks);
        inner.add_space(UNDER_LABEL);
        let chosen = details::MODES.iter().position(|(mode, _)| *mode == now.mode);
        let parts = details::MODES.map(|(_, name)| name);
        let what = (details::MODE, Id::unique(("Mode d'un port", key.0, device, port)));
        let asked = choice(inner, palette, what, &parts, chosen, changes, &mut self.own);
        if let Some((mode, _)) = asked.and_then(|rank| details::MODES.get(rank)) {
            asks.push(Ask::Play(Command::SetPorts {
                device: device.clone(),
                ports: vec![port.clone()],
                setting: PortSetting::Vlans(mode.map_or(VlanSetting::Unset, VlanSetting::Mode)),
            }));
        }

        inner.add_space(ROWS);
        let untagged = row(Entry::PortUntagged(port.clone()), &now.untagged, details::NONE);
        let tagged = row(Entry::PortTagged(port.clone()), &now.tagged, details::NONE);
        let fields = [&untagged, &tagged].map(|row| entry_id(see.work, device, &row.field));
        if now.mode == Some(PortMode::Access) {
            self.access_pair(inner, see, (device, port), (&now, &said), asks);
        } else {
            self.pair(inner, see, [untagged, tagged], [Vec::new(), Vec::new()], asks);
        }
        let plain = said.bundle_notes.iter();
        let plain = plain.map(|text| Note::new(Tone::Plain, text.clone()));
        let kept = said.voice_kept.iter();
        let kept = kept.map(|text| Note::new(Tone::Plain, text.clone()));
        let notes: Vec<Note> = note(&said.tagged_note)
            .into_iter()
            .chain(kept)
            .chain(plain)
            .collect();
        let text: Vec<String> = notes.iter().map(Note::text).collect();
        // En accès, le champ des VLAN tagués n'est pas là.
        let fields = fields.into_iter().filter(|id| self.own.contains(id));
        let fields: Vec<Id> = fields.filter(|_| !text.is_empty()).collect();
        for id in fields {
            // Un refus, déjà dit sous le champ, passe avant.
            let is_refused = self
                .active
                .as_ref()
                .is_some_and(|active| active.id() == id && active.refusal.is_some());
            if !is_refused {
                inner
                    .ctx()
                    .accesskit_node_builder(id, |node| node.set_description(text.join(" ")));
            }
        }
        for note in notes {
            inner.add_space(5.0);
            note.show(inner, palette);
        }
        let band = self.band_unknown(see, key).map(|unknown| unknown.first);
        match &said.unknown {
            // Les ports choisis viennent de l'écrire : c'est chez eux qu'il se déclare.
            Some(own) if band == Some(own.first) => {
                if !self.ports.is_chosen(port) {
                    inner.add_space(5.0);
                    Note::new(Tone::Warning, own.note()).show(inner, palette);
                }
            }
            own => {
                let first = own.as_ref().map(|own| own.first);
                let form = self.ports.form.as_mut();
                if let Some(form) = form.filter(|form| form.port.is_none() && band.is_none()) {
                    // Les ports choisis ne le proposent plus : ce qui y est tapé continue ici.
                    form.port = (first == Some(form.number)).then(|| port.clone());
                }
                let offer = Offer {
                    unknown: said.unknown,
                    port: Some(port.clone()),
                };
                self.offer(inner, see, key, offer, asks);
            }
        }

        self.address(inner, see, key, port, asks);

        if changes {
            inner.add_space(ROWS + 2.0);
            self.acts(inner, see, key, (port, &said), now.is_disabled, asks);
            if let Some(why) = &said.stays {
                inner.add_space(5.0);
                Note::new(Tone::Plain, why.clone()).show(inner, palette);
            }
        } else if now.is_disabled {
            inner.add_space(ROWS);
            Note::new(Tone::Plain, "Port désactivé.".to_owned()).show(inner, palette);
        }
        inner.add_space(ROWS + 2.0);
        let end = child.min_rect().bottom();
        bound_to(&child, child.min_rect().intersect(ui.clip_rect()));
        let all = Rect::from_min_max(top.min, pos2(whole.right(), end));
        ui.advance_cursor_after_rect(all);
        let edge = Stroke::new(1.0, palette.rule);
        ui.painter().hline(whole.x_range(), end - 0.5, edge);
    }

    /// Son adresse, s'il en a une, avec ce qu'elle a d'étonnant. Elle se donne dans l'onglet « Réseau ».
    fn address(
        &mut self,
        ui: &mut Ui,
        see: &See<'_>,
        key: &(Work, ObjectId),
        port: &ObjectId,
        asks: &mut Vec<Ask>,
    ) {
        let (device, field) = (&key.1, Entry::PortAddress(port.clone()));
        let Some(own) = details::device(see.session.document(), device) else {
            return;
        };
        let address = own.port_addresses.iter().find(|one| one.port == port);
        let Some(address) = address.map(|one| one_line(one.address)) else {
            if matches!(&self.enters, Some(Enter::Own(own)) if *own == field) {
                // Effacée d'ici : le clavier revient à la ligne du port.
                self.enters = Some(Enter::At(row_id(key, port)));
            }
            return;
        };
        self.doubt(see, device, &own);
        let notes = self.doubts_of(&field);
        ui.add_space(ROWS);
        let row = Row {
            device,
            name: field.label(),
            field,
            value: &address,
            hint: "",
            font: mono(TEXT),
        };
        self.entry(ui, see, row, notes, asks);
    }

    /// « Relié à FW-1 · x1 » : un clic y va. Un seul bout se lit déjà dans la ligne.
    fn ends(&mut self, ui: &mut Ui, see: &See<'_>, port: &ObjectId, asks: &mut Vec<Ask>) {
        let mut towards = self.ports.towards(port);
        if towards.len() < 2 {
            towards.clear();
        }
        let more = towards.len().saturating_sub(MOST_ENDS);
        for end in towards.into_iter().take(MOST_ENDS) {
            let note = Note {
                tone: Tone::Plain,
                parts: ["Relié à ".to_owned(), end.text, String::new()],
                to: Some(end.device.clone()),
            };
            let response = note.show(ui, see.palette);
            self.own.push(response.id);
            if response.clicked() {
                asks.push(Ask::Go(end.device));
            }
            ui.add_space(7.0);
        }
        if more > 0 {
            Note::new(Tone::Plain, format!("Et à {more} autres.")).show(ui, see.palette);
            ui.add_space(5.0);
        }
    }

    /// Deux champs côte à côte. Les phrases de chacun sont sous lui.
    pub(super) fn pair(
        &mut self,
        ui: &mut Ui,
        see: &See<'_>,
        rows: [Row<'_>; 2],
        notes: [Vec<Note>; 2],
        asks: &mut Vec<Ask>,
    ) {
        let whole = ui.available_rect_before_wrap();
        let width = ((whole.width() - BETWEEN) / 2.0).floor();
        let mut all = Rect::from_min_size(whole.min, vec2(whole.width(), 0.0));
        for (rank, (row, notes)) in rows.into_iter().zip(notes).enumerate() {
            let left = whole.left() + rank as f32 * (width + BETWEEN);
            let place = Rect::from_min_max(pos2(left, whole.top()), pos2(left + width, whole.bottom()));
            let id = entry_id(see.work, row.device, &row.field);
            if matches!(&self.enters, Some(Enter::Own(own)) if *own == row.field) {
                let field = place.with_max_y(place.top() + 2.0 * SMALL_HEIGHT);
                let field = field.with_min_y(field.top() - self.covered());
                ui.scroll_to_rect(field, None);
            }
            let mut child = part(ui, place, (id, "place"));
            self.entry(&mut child, see, row, notes, asks);
            all.max.y = all.max.y.max(child.min_rect().bottom());
        }
        ui.advance_cursor_after_rect(all);
    }

    /// Couper le port, ou le retirer.
    fn acts(
        &mut self,
        ui: &mut Ui,
        see: &See<'_>,
        key: &(Work, ObjectId),
        (port, said): (&ObjectId, &details::PortDetails),
        is_disabled: bool,
        asks: &mut Vec<Ask>,
    ) {
        let (_, whole) = ui.allocate_space(vec2(ui.available_width(), SMALL_HEIGHT));
        let name = if is_disabled {
            details::ENABLE
        } else {
            details::DISABLE
        };
        let turn = Button::text(name, Look::Framed).small();
        let first = Rect::from_min_size(whole.min, vec2(turn.needs(ui), SMALL_HEIGHT));
        let response = self.button_of(ui, see.palette, (("Couper le port", port), turn), first);
        if response.clicked() {
            asks.push(Ask::Play(Command::SetPorts {
                device: key.1.clone(),
                ports: vec![port.clone()],
                setting: PortSetting::Disabled(!is_disabled),
            }));
        }
        let mut remove = Button::text(details::REMOVE_PORT, Look::Danger).small();
        if let Some(why) = &said.stays {
            remove = Button::text(details::REMOVE_PORT, Look::Framed)
                .small()
                .because(ui, why);
        }
        let place = Rect::from_min_size(
            pos2(first.right() + BETWEEN, whole.top()),
            vec2(remove.needs(ui), SMALL_HEIGHT),
        );
        let response = self.button_of(ui, see.palette, ((details::REMOVE_PORT, port), remove), place);
        if let Some(why) = &said.stays {
            ui.ctx()
                .accesskit_node_builder(response.id, |node| node.set_description(why.clone()));
        } else if response.clicked() {
            asks.push(Ask::Play(Command::RemovePort {
                device: key.1.clone(),
                port: port.clone(),
            }));
        }
    }

    /// Le champ des ports choisis, puis la déclaration du VLAN qu'il vient d'écrire.
    pub(super) fn bulk(&mut self, ui: &mut Ui, see: &See<'_>, key: &(Work, ObjectId), asks: &mut Vec<Ask>) {
        let is_held = ui.input(|input| input.pointer.any_down());
        if !is_held {
            // Fermer ce champ, ou proposer une déclaration, bougerait ce que l'on vise.
            self.ports
                .bulk
                .take_if(|_| std::mem::take(&mut self.ports.is_done));
            let since = self.ports.since;
            self.ports.offers &= since == Some(see.session.version());
        }
        let mut lit = *see.palette;
        // Ses libellés et ses phrases sont sur le fond de la bande.
        (lit.second, lit.surface, lit.ink) = (lit.on_active, lit.active, lit.on_active);
        (lit.warning, lit.on_ink) = (lit.on_active, lit.active);
        let see = See {
            palette: &lit,
            work: see.work,
            session: see.session,
        };
        let unknown = self.band_unknown(&see, key);
        self.ports.is_offering = unknown.is_some();
        if let Some(unknown) = unknown {
            let form = self.ports.form.as_mut();
            if let Some(form) = form.filter(|form| form.number == unknown.first) {
                // Il ne se déclare plus que chez eux.
                form.port = None;
            }
            let offer = Offer {
                unknown: Some(unknown),
                port: None,
            };
            self.offer(ui, &see, key, offer, asks);
        }
        if self.ports.bulk == Some(Bulk::Unite) {
            self.unite_ports(ui, &see, key, asks);
            return;
        }
        let Some(field) = self.bulk_field() else { return };
        let row = Row {
            device: &key.1,
            name: field.label(),
            value: "",
            hint: details::TAGGED_EXAMPLE,
            font: regular(TEXT),
            field: field.clone(),
        };
        let notes = self.ports.shared_notes(&see, &key.1).into_iter();
        let notes: Vec<Note> = notes.map(|text| Note::new(Tone::Plain, text)).collect();
        let arrives = matches!(&self.enters, Some(Enter::Own(own)) if *own == field);

        if matches!(field, Entry::PortsAccess(_)) {
            self.bulk_access(ui, &see, &key.1, notes, asks);
            return;
        }
        label(ui, &lit, row.name);
        ui.add_space(UNDER_LABEL);
        let (_, line) = ui.allocate_space(vec2(ui.available_width(), SMALL_HEIGHT));
        let apply = Button::text(details::APPLY, Look::Primary).small();
        let place = line.with_min_x(line.right() - apply.needs(ui));
        let rect = line.with_max_x(place.left() - BETWEEN);
        let (response, mut said) = self.waiting(ui, &see, &row, rect, asks);
        said.extend(notes);
        let has_keyboard = response.has_focus();
        let active = self.active.as_ref().filter(|active| active.typed.field == field);
        let typed = active.or(self.ports.draft.as_ref()).map(|active| &active.typed);
        let is_ready = typed.is_some_and(|typed| !field.erases(&typed.text));
        let apply = self.button(ui, &lit, (details::APPLY, apply.enabled(is_ready)), place);
        self.explain(ui, &lit, &response, said, asks);
        if apply.clicked() && is_ready {
            let active = self.active.take_if(|active| active.typed.field == field);
            let active = active.or_else(|| self.ports.draft.take());
            asks.extend(active.map(|active| Ask::Write(self.ports.for_chosen(active.typed))));
        }

        if arrives {
            ui.scroll_to_rect(ui.min_rect().expand2(vec2(0.0, 8.0)), None);
        }
        if has_keyboard || apply.has_focus() {
            self.ports.holder = Holder::Bulk;
        }
    }

    /// Le VLAN pas encore déclaré que les ports choisis viennent de recevoir : il se déclare chez eux.
    fn band_unknown(&self, see: &See<'_>, key: &(Work, ObjectId)) -> Option<UnknownVlans> {
        let first = self.ports.first_chosen().filter(|_| self.ports.offers)?;
        details::port_details(see.session.document(), &key.1, first)?.unknown
    }

    /// Un VLAN que le schéma ne déclare pas : une phrase, et le bouton qui ouvre sa déclaration.
    fn offer(
        &mut self,
        ui: &mut Ui,
        see: &See<'_>,
        key: &(Work, ObjectId),
        offer: Offer,
        asks: &mut Vec<Ask>,
    ) {
        let is_own = |form: &mut Form| form.port == offer.port;
        let Some(unknown) = offer.unknown else {
            // Annulé, ou déclaré ailleurs : il n'y a plus rien à nommer.
            self.ports.form.take_if(is_own);
            return;
        };
        ui.add_space(5.0);
        Note::new(Tone::Warning, unknown.note()).show(ui, see.palette);
        if !see.session.changes() {
            return;
        }
        ui.add_space(5.0);
        if let Some(form) = self
            .ports
            .form
            .take_if(|form| is_own(form) && form.number == unknown.first)
        {
            self.declare(ui, see, form, asks);
            return;
        }
        self.ports.form.take_if(is_own);
        let text = unknown.offer();
        let button = Button::text(&text, Look::Framed).small();
        let place = Rect::from_min_size(ui.cursor().min, vec2(button.needs(ui), SMALL_HEIGHT));
        let response = self.button_of(
            ui,
            see.palette,
            (("Déclarer un VLAN", &offer.port), button),
            place,
        );
        ui.advance_cursor_after_rect(place);
        if response.clicked() {
            let before = self.ports.form.take().filter(Form::is_named);
            asks.extend(before.map(|form| Ask::Write(form.typed())));
            self.ports.form = Some(Form {
                key: key.clone(),
                number: unknown.first,
                name: String::new(),
                color: details::next_color(see.session.document()),
                had_keyboard: false,
                port: offer.port,
                button: response.id,
            });
            self.enters = Some(Enter::Own(Entry::NewVlan(unknown.first, None)));
            ui.ctx().request_repaint();
        }
    }

    /// Le nom et la couleur du VLAN, et le bouton qui le déclare.
    fn declare(&mut self, ui: &mut Ui, see: &See<'_>, mut form: Form, asks: &mut Vec<Ask>) {
        let palette = see.palette;
        let id = form.id();
        let under = ui.painter().add(eframe::egui::Shape::Noop);
        let whole = ui.available_rect_before_wrap();
        let builder = UiBuilder::new()
            .max_rect(whole.shrink(PAD))
            .scope_id(Id::unique("Déclarer un VLAN"))
            .accessibility_role(Role::Group)
            .accessibility_label(format!("Déclarer le VLAN {}", form.number));
        let mut child = ui.new_child(builder);
        let inner = &mut child;
        let field = form.field(None);
        let name = format!("{} {}", field.label(), form.number);
        label(inner, palette, &name);
        inner.add_space(UNDER_LABEL);
        let (_, rect) = inner.allocate_space(vec2(inner.available_width(), SMALL_HEIGHT));
        let enters = matches!(&self.enters, Some(Enter::Own(own)) if *own == field);
        if enters {
            self.enters = None;
            enter_field(inner, id, &form.name, true);
        }
        self.own.push(id);
        let has = inner.memory(|memory| memory.has_focus(id));
        // Vide, Ctrl+Z est pour le schéma.
        if has && form.name.is_empty() {
            inner.input_mut(|input| input.events.retain(|event| !is_step(event)));
        }
        let goes = has && inner.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Enter));
        let typed = Field::new(id, &name).most(field.most()).arrives(enters);
        let typed = typed.show(inner, palette, rect, &mut form.name);
        clip_node(inner, &typed);

        inner.add_space(ROWS);
        label(inner, palette, details::COLOR);
        inner.add_space(UNDER_LABEL);
        let button = Button::text(details::DECLARE, Look::Primary).small();
        let wide = button.needs(inner);
        let (_, line) = inner.allocate_space(vec2(inner.available_width(), SMALL_HEIGHT));
        let mut chosen = Some(form.color);
        let has_shade = shades(
            inner,
            palette,
            line,
            "Couleur d'un VLAN",
            &mut chosen,
            &mut self.own,
        );
        form.color = chosen.unwrap_or(form.color);
        let place = line.with_min_x(line.right() - wide);
        let button = self.button(inner, palette, ("Déclarer ce VLAN", button), place);

        let all = Rect::from_min_max(whole.min, pos2(whole.right(), child.min_rect().bottom() + PAD));
        let frame = eframe::egui::Shape::rect_stroke(
            all,
            RADIUS_TOUCH,
            Stroke::new(1.0, palette.border),
            StrokeKind::Inside,
        );
        ui.painter().set(under, frame);
        bound_to(&child, all.intersect(ui.clip_rect()));
        ui.advance_cursor_after_rect(all);
        if enters {
            ui.scroll_to_rect(all, None);
        }

        let has = typed.has_focus() || has_shade || button.has_focus();
        let is_left = form.had_keyboard && !has && !ui.input(|input| input.pointer.any_down());
        form.had_keyboard = has || form.had_keyboard && !is_left;
        if has {
            self.ports.holder = Holder::Form;
        }
        if goes || button.clicked() || is_left && form.is_named() {
            let by_key = !is_left;
            asks.push(Ask::Write(form.typed()));
            if by_key {
                // Le formulaire s'en va : le clavier revient à la liste, sur le port.
                self.enters = Some(Enter::First);
            }
            return;
        }
        self.ports.form = Some(form);
    }
}

/// Les couleurs, en rangée : un seul arrêt du clavier. Vrai si l'une d'elles l'a. `name` : son nom pour egui. `own` reçoit ce qui se
/// touche.
pub(super) fn shades(
    ui: &mut Ui,
    palette: &Palette,
    line: Rect,
    name: &str,
    chosen: &mut Option<usize>,
    own: &mut Vec<Id>,
) -> bool {
    let count = details::COLORS.len();
    let width = count as f32 * (SHADE + 4.0) - 4.0;
    let whole = Rect::from_min_size(line.min, vec2(width, line.height()));
    let builder = UiBuilder::new()
        .max_rect(whole)
        .scope_id(Id::unique(name))
        .accessibility_role(Role::RadioGroup)
        .accessibility_label(details::COLOR);
    let ui = &mut ui.new_child(builder);
    bound_to(ui, whole.intersect(ui.clip_rect()));
    let id = |rank: usize| Id::unique((name, rank));
    let mut has_keyboard = false;
    let before = *chosen;
    let mut rings: Option<(Response, Rect)> = None;
    for (rank, (color, name)) in details::COLORS.iter().enumerate() {
        let left = whole.left() + rank as f32 * (SHADE + 4.0);
        let center = pos2(left + SHADE / 2.0, whole.center().y);
        let rect = Rect::from_center_size(center, Vec2::splat(SHADE));
        let is_on = before == Some(rank);
        // Rien de choisi : le clavier s'arrête sur la première.
        let is_stop =
            is_on || before.is_none() && rank == 0 || ui.memory(|memory| memory.has_focus(id(rank)));
        let sense = if is_stop { Sense::click() } else { Sense::CLICK };
        let response = ui.interact(rect, id(rank), sense);
        own.push(response.id);
        response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, is_on, *name));
        clip_node(ui, &response);
        if response.clicked() {
            *chosen = Some(rank);
            ui.memory_mut(|memory| memory.request_focus(id(rank)));
        }
        if let Some(forward) = super::pieces::steps(ui, &response) {
            let next = if forward { rank + 1 } else { rank + count - 1 } % count;
            *chosen = Some(next);
            ui.memory_mut(|memory| memory.request_focus(id(next)));
        }
        has_keyboard |= ui.memory(|memory| memory.has_focus(id(rank)));
        let shade = details::shade(*color);
        // La même teinte que l'étiquette du plan.
        let (fill, edge) = (
            theme::tint(palette.scene, shade),
            theme::color(palette.scene, shade),
        );
        let mark = rect.shrink(if is_on { 4.0 } else { 2.0 });
        let line = Stroke::new(2.0, edge);
        ui.painter()
            .rect(mark, RADIUS_TOUCH, fill, line, StrokeKind::Inside);
        if is_on {
            let edge = Stroke::new(2.0, palette.ink);
            ui.painter()
                .rect_stroke(rect, RADIUS_TOUCH, edge, StrokeKind::Inside);
            Glyph::Check.paint_in(ui.painter(), rect.center(), 12.0, palette.ink);
        }
        if response.has_focus() {
            rings = Some((response.clone(), rect));
        }
        response.on_hover_text(*name);
    }
    if let Some((response, rect)) = rings {
        focus_ring(ui, &response, rect, palette);
    }
    has_keyboard
}
