//! Les VLAN d'un port ou d'un câble en accès (planche 2S) : le sien, et celui du téléphone branché devant le poste. Le second propose
//! ceux qui servent déjà à la voix.

use super::cable::chips;
use super::panel::{ROWS, Row, See, UNDER_LABEL};
use super::pieces::{Note, Tone, label};
use super::ports::{BETWEEN, Holder, part};
use super::{Active, Ask, Enter, Entry, Properties, Typed, entry_id};
use crate::theme::{TEXT, regular};
use crate::widgets::{Button, Look, SMALL_HEIGHT, enter_field};
use eframe::egui::{Rect, Response, Ui, pos2, vec2};
use kyf_app::details::{self, CableVoice, NamedVlan, PortDetails};
use kyf_app::model::{ObjectId, one_line};
use std::sync::Arc;

/// Le libellé du VLAN d'un port d'accès : il n'en a qu'un pour le poste. Le lecteur d'écran entend « VLAN non tagué ».
pub(super) const VLAN: &str = "VLAN";

impl Properties {
    /// Un champ de VLAN voix, avec sa liste. Tant que le clavier y est, il dit à quoi il sert.
    pub(super) fn voiced(
        &mut self,
        ui: &mut Ui,
        see: &See<'_>,
        row: &Row<'_>,
        rect: Rect,
        mut notes: Vec<Note>,
        asks: &mut Vec<Ask>,
    ) -> (Response, Vec<Note>) {
        let id = entry_id(see.work, row.device, &row.field);
        let changes = see.session.changes();
        if self.inventory.takes_back(&row.field) {
            // egui le lui a retiré avec Échap.
            let active = self
                .active
                .as_ref()
                .filter(|active| active.typed.field == row.field);
            let typed = active.map_or(row.value, |active| &active.typed.text).to_owned();
            enter_field(ui, id, &typed, false);
        }
        let has_keyboard = ui.memory(|memory| memory.has_focus(id));
        if has_keyboard && changes {
            self.walk(ui, see, id, &row.field, &[]);
        }
        let active = self
            .active
            .as_ref()
            .filter(|active| active.typed.field == row.field);
        if active.is_some_and(|active| active.refusal.is_some()) {
            notes.insert(0, Note::new(Tone::Plain, details::UNCHANGED.to_owned()));
        } else if has_keyboard && changes {
            notes.push(Note::new(Tone::Plain, details::FOR_A_PHONE.to_owned()));
        }
        let (response, notes) = self.plain_input(ui, see, row, rect, notes, asks);
        if response.changed() && changes {
            self.propose(see, &row.field, &[]);
        }
        if response.has_focus() {
            self.proposals(ui, see, row.device, &row.field, (&response, rect), asks);
        } else {
            self.inventory.leaves(&row.field);
        }
        (response, notes)
    }

    /// « VLAN » et « VLAN voix » d'un port déplié en accès, puis les noms de ceux que le schéma déclare.
    pub(super) fn access_pair(
        &mut self,
        ui: &mut Ui,
        see: &See<'_>,
        (device, port): (&ObjectId, &ObjectId),
        (now, said): (&PortDetails, &PortDetails),
        asks: &mut Vec<Ask>,
    ) {
        let row = |field, name, value| Row {
            device,
            field,
            name,
            value,
            hint: details::NONE,
            font: regular(TEXT),
        };
        let rows = [
            row(Entry::PortUntagged(port.clone()), VLAN, &now.untagged),
            row(Entry::PortVoice(port.clone()), details::VOICE, &now.voice),
        ];
        let doubt = said.voice_doubt.clone();
        let doubt = doubt.map(|text| Note::new(Tone::Warning, text));
        self.pair(ui, see, rows, [Vec::new(), doubt.into_iter().collect()], asks);
        names(ui, see, &said.names);
    }

    /// Les mêmes champs, pour un câble dont un bout est un switch en accès. Le VLAN se règle aux deux bouts ; la voix, côté switch.
    /// `notes` : ce qui se dit des deux bouts.
    pub(super) fn cable_pair(
        &mut self,
        ui: &mut Ui,
        see: &See<'_>,
        (link, untagged, own): (&ObjectId, &str, &CableVoice),
        notes: Vec<Note>,
        asks: &mut Vec<Ask>,
    ) {
        let value = own.value.text();
        let row = |field, name, value| Row {
            device: link,
            field,
            name,
            value,
            hint: details::NONE,
            font: regular(TEXT),
        };
        let rows = [
            row(Entry::Untagged, VLAN, untagged),
            row(Entry::Voice(Arc::clone(&own.ends)), details::VOICE, &value),
        ];
        let doubt = own.doubt.clone();
        let doubt = doubt.map(|text| Note::new(Tone::Warning, text));
        self.pair(ui, see, rows, [Vec::new(), doubt.into_iter().collect()], asks);
        names(ui, see, &own.names);
        let side = own.side.iter().map(|text| Note::new(Tone::Plain, text.clone()));
        for note in side.chain(notes) {
            ui.add_space(5.0);
            note.show(ui, see.palette);
        }
    }

    /// « Accès VLAN… » pour les ports choisis : les deux champs et « Régler », d'un seul pas.
    pub(super) fn bulk_access(
        &mut self,
        ui: &mut Ui,
        see: &See<'_>,
        device: &ObjectId,
        notes: Vec<Note>,
        asks: &mut Vec<Ask>,
    ) {
        let fields = [Entry::PortsAccess([].into()), Entry::PortsVoice([].into())];
        let arrives = matches!(&self.enters, Some(Enter::Own(own)) if fields.contains(own));
        let set = Button::text(details::SET, Look::Primary).small();
        let whole = ui.available_rect_before_wrap();
        let wide = set.needs(ui);
        let width = ((whole.width() - wide - 2.0 * BETWEEN) / 2.0).floor();
        let mut has_keyboard = false;
        let mut bottom = whole.top();
        let mut said = Vec::new();
        for (rank, field) in fields.iter().enumerate() {
            let left = whole.left() + rank as f32 * (width + BETWEEN);
            let place = Rect::from_min_max(pos2(left, whole.top()), pos2(left + width, whole.bottom()));
            let mut child = part(ui, place, ("Champ des ports choisis", rank));
            let name = if rank == 0 { VLAN } else { details::VOICE };
            label(&mut child, see.palette, name);
            child.add_space(UNDER_LABEL);
            let (_, rect) = child.allocate_space(vec2(child.available_width(), SMALL_HEIGHT));
            let row = Row {
                device,
                name: if rank == 0 { field.label() } else { name },
                value: "",
                hint: if rank == 0 {
                    details::ACCESS_EXAMPLE
                } else {
                    details::VOICE_EXAMPLE
                },
                font: regular(TEXT),
                field: field.clone(),
            };
            let (response, notes) = self.waiting(&mut child, see, &row, rect, asks);
            has_keyboard |= response.has_focus();
            bottom = bottom.max(rect.bottom());
            said.push((response, notes));
        }
        // À quels agrégats il vaut se dit avec le premier.
        if let Some((_, first)) = said.first_mut() {
            first.extend(notes);
        }
        let place = Rect::from_min_max(
            pos2(whole.right() - wide, bottom - SMALL_HEIGHT),
            pos2(whole.right(), bottom),
        );
        let active = self.active.as_ref();
        let active = active.filter(|active| fields.contains(&active.typed.field));
        let waits = [active, self.ports.draft.as_ref(), self.ports.voice.as_ref()];
        let is_ready = waits.into_iter().flatten().any(Active::is_told);
        let button = self.button(ui, see.palette, (details::SET, set.enabled(is_ready)), place);
        ui.advance_cursor_after_rect(Rect::from_min_max(whole.min, pos2(whole.right(), bottom)));
        for (response, notes) in said {
            self.explain(ui, see.palette, &response, notes, asks);
        }
        ui.add_space(5.0);
        Note::new(Tone::Plain, details::EMPTY_KEEPS.to_owned()).show(ui, see.palette);
        if button.clicked() && is_ready {
            let active = self.active.take_if(|active| fields.contains(&active.typed.field));
            let active = active
                .or_else(|| self.ports.draft.take())
                .or_else(|| self.ports.voice.take());
            asks.extend(active.map(|active| Ask::Write(self.ports.for_chosen(active.typed))));
        }
        if arrives {
            ui.scroll_to_rect(ui.min_rect().expand2(vec2(0.0, 8.0)), None);
        }
        if has_keyboard || button.has_focus() {
            self.ports.holder = Holder::Bulk;
        }
    }

    /// Un champ dont la saisie attend « Régler » : elle vit à part tant que le clavier est ailleurs.
    pub(super) fn waiting(
        &mut self,
        ui: &mut Ui,
        see: &See<'_>,
        row: &Row<'_>,
        rect: Rect,
        asks: &mut Vec<Ask>,
    ) -> (Response, Vec<Note>) {
        let arrives = matches!(&self.enters, Some(Enter::Own(own)) if *own == row.field);
        // Une autre saisie peut être en cours pendant que celle-ci attend.
        let other = self.active.take_if(|active| active.typed.field != row.field);
        if self.active.is_none() {
            self.active = self.ports.draft_of(&row.field).take();
        }
        let (response, notes) = self.input(ui, see, row, rect, Vec::new(), asks);
        if !response.has_focus() && !arrives {
            let own = self.active.take_if(|active| active.typed.field == row.field);
            if let Some(own) = own {
                self.ports.put_aside(own);
            }
        }
        if let Some(other) = other {
            // Le clavier vient d'arriver ici : ce qui s'écrivait ailleurs est fini.
            let own = self.active.replace(other);
            if own.is_some() {
                asks.extend(self.leave(ui.ctx(), 0).map(Ask::Write));
                self.active = own;
            }
        }
        (response, notes)
    }
}

impl super::ports::Ports {
    /// Où attend la saisie de ce champ des ports choisis.
    pub(super) fn draft_of(&mut self, field: &Entry) -> &mut Option<Active> {
        match field {
            Entry::PortsVoice(_) => &mut self.voice,
            _ => &mut self.draft,
        }
    }

    /// Cette saisie attend dans son champ.
    pub(super) fn put_aside(&mut self, active: Active) {
        let field = active.typed.field.clone();
        *self.draft_of(&field) = Some(active);
    }

    /// Cette saisie, pour les ports choisis maintenant si elle en règle plusieurs. Les deux VLAN d'un port d'accès partent ensemble :
    /// celui qui attendait dans l'autre champ vient avec elle.
    pub(super) fn for_chosen(&mut self, mut typed: Typed) -> Typed {
        let text = |own: Option<Active>| own.map(|active| active.typed.text).unwrap_or_default();
        match typed.field {
            Entry::PortsAccess(_) => typed.field = typed.field.with_voice(&text(self.voice.take())),
            Entry::PortsVoice(ports) => {
                typed.field = Entry::PortsAccess(ports).with_voice(&typed.text);
                typed.text = text(self.draft.take());
            }
            _ => {}
        }
        if typed.field.is_shared() {
            typed.field = typed.field.with_ports(&self.chosen());
        }
        typed
    }

    /// Vrai si l'autre champ des ports choisis a de quoi écrire.
    pub(super) fn has_other(&self, field: &Entry) -> bool {
        let other = match field {
            Entry::PortsAccess(_) => &self.voice,
            Entry::PortsVoice(_) => &self.draft,
            _ => return false,
        };
        other.as_ref().is_some_and(Active::is_told)
    }
}

impl Active {
    /// Vrai si quelque chose y est tapé.
    fn is_told(&self) -> bool {
        !one_line(&self.typed.text).is_empty()
    }

    /// Une saisie refusée, et ce qui attendait à côté d'elle. Le refus est celui du champ qui ne se lit pas.
    pub(super) fn parted(self) -> (Self, Option<Self>) {
        let Entry::PortsBoth(ports, voice) = &self.typed.field else {
            return (self, None);
        };
        let own = |field: Entry, text: &str| Self {
            typed: Typed {
                work: self.typed.work,
                device: self.typed.device.clone(),
                field,
                text: text.to_owned(),
            },
            value: String::new(),
            refusal: None,
            is_cut: false,
            rect: Rect::NOTHING,
            is_shown: true,
        };
        let access = own(Entry::PortsAccess(Arc::clone(ports)), &self.typed.text);
        let voice = own(Entry::PortsVoice(Arc::clone(ports)), voice);
        let is_read = access
            .typed
            .field
            .command(&self.typed.device, &self.typed.text)
            .is_ok();
        let (mut wrong, other) = if is_read { (voice, access) } else { (access, voice) };
        wrong.refusal = self.refusal;
        (wrong, Some(other).filter(Self::is_told))
    }
}

/// « 10 Bureaux », « 30 Téléphonie, voix ».
fn names(ui: &mut Ui, see: &See<'_>, names: &[NamedVlan]) {
    if !names.is_empty() {
        ui.add_space(ROWS - 3.0);
        chips(ui, see.palette, names, 0);
    }
}
