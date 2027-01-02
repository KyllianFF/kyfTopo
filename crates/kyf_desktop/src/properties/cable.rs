//! Un câble dans le tiroir, ou plusieurs (planche 2M, figures 1 à 4, 9, 14 et 16).
//!
//! Un seul : ses deux bouts, ses VLAN, son support, son débit et son tracé. Plusieurs : leur liste, et de quoi les réunir en agrégat.
//! À venir, après le tracé : « Repérage », quand le fichier en aura les champs.

use super::addresses::shortened;
use super::panel::{PICTURE, ROWS, Row, See, UNDER_LABEL, body_pad};
use super::pieces::{Note, Tone, choice, label};
use super::ports::{BETWEEN, arrows, option, part};
use super::relation::Shown;
use super::union::{Form, Of, Seen};
use super::{Ask, Enter, Entry, Properties, entry_id};
use crate::cables::{self, SAMPLE, sample};
use crate::drawings::Drawings;
use crate::theme::{self, Palette, SMALL, TEXT, regular, strong};
use crate::widgets::{Button, Look, SMALL_HEIGHT, bound_to, clip_node, focus_ring, written};
use eframe::egui::{
    self, Color32, CursorIcon, Id, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2,
    WidgetInfo, accesskit::Role, pos2, vec2,
};
use kyf_app::details::{self, CableDetails, CableVlans, NamedVlan};
use kyf_app::model::ObjectId;
use kyf_app::{Command, LinkSetting, Side, VlanSetting, texts};
use std::sync::Arc;

/// Le côté de l'icône d'un bout, et la largeur du bouton de son port, au moins.
const ICON: f32 = 24.0;
const PORT: f32 = 72.0;
/// Une ligne de la liste des câbles.
const LINE: f32 = 32.0;
/// Le carré de couleur devant le nom d'un VLAN, et l'écart entre deux noms.
const CHIP: f32 = 10.0;
const CHIPS: Vec2 = vec2(10.0, 4.0);
/// De part et d'autre du filet entre deux rubriques.
const SECTION: f32 = 11.0;

/// Ce que demandent un câble ou un agrégat.
pub enum Deed {
    /// Montrer les ports de ce bout, ou les cacher.
    Swap(ObjectId, Side),
    /// Ne choisir que ce câble.
    Only(ObjectId),
    /// Réunir : la commande le dit.
    Unite(Command),
    /// Changer les ports d'un agrégat.
    Members(Command),
    /// Défaire cet agrégat.
    Unbundle(ObjectId),
    /// Aller à cet agrégat de cet équipement.
    Settle { device: ObjectId, bundle: ObjectId },
}

/// Ce que le tiroir garde des câbles et des agrégats, d'une image à l'autre.
#[derive(Default)]
pub(super) struct Links {
    icons: Option<([String; 2], Drawings)>,
    /// Le bout dont les ports se montrent sur le plan.
    swap: Option<(ObjectId, Side)>,
    /// Le même, s'il a été demandé ici et non dans la petite barre du câble.
    from: Option<(ObjectId, Side)>,
    /// Les noms des VLAN à l'image d'avant : ils ne bougent pas tant qu'un bouton est enfoncé.
    named: Option<(ObjectId, (Vec<NamedVlan>, usize))>,
    /// Où s'arrête le clavier dans la liste.
    row: usize,
    pub(super) seen: Option<Arc<Seen>>,
    pub(super) form: Option<Form>,
    /// Le formulaire s'ouvre dès que la réunion est possible.
    pub(super) wants: bool,
    pub(super) bundles: super::bundles::Bundles,
}

impl Links {
    pub(super) fn close(&mut self) {
        (self.form, self.wants) = (None, false);
    }
}

/// Le ou les câbles que montre le tiroir.
pub(super) enum Chosen<'a> {
    One(ObjectId, Box<CableDetails<'a>>),
    Several(Arc<Seen>),
    /// Une relation, ou plusieurs.
    Relation(Shown),
}

impl Chosen<'_> {
    pub(super) fn title(&self) -> String {
        match self {
            Self::One(..) => details::CABLE.to_owned(),
            Self::Several(seen) => details::several(0, seen.cables.lines.len()),
            Self::Relation(own) => own.title(),
        }
    }

    pub(super) fn under(&self) -> String {
        match self {
            Self::One(_, own) => texts::medium_name(own.medium).to_owned(),
            Self::Several(seen) => seen.cables.between.clone(),
            Self::Relation(own) => own.under(),
        }
    }

    /// Le trait dans l'en-tête : deux s'il y a plusieurs câbles.
    /// Ce que dit « ··· ». `None` : il n'y en a pas.
    pub(super) fn actions(&self) -> Option<&'static str> {
        match self {
            Self::One(..) => Some(details::CABLE_ACTIONS),
            Self::Relation(Shown::One { .. }) => Some(super::relation::ACTIONS),
            Self::Several(_) | Self::Relation(Shown::Several(_)) => None,
        }
    }

    pub(super) fn trace(&self, ui: &Ui, palette: &Palette, at: Pos2) {
        let (medium, rows): (_, &[f32]) = match self {
            Self::One(_, own) => (Some(own.medium), &[0.0]),
            Self::Several(seen) => {
                let lines = &seen.cables.lines;
                let first = lines.first().map(|line| line.medium);
                let first = first.filter(|own| lines.iter().all(|line| line.medium == *own));
                (first, &[-5.0, 5.0])
            }
            Self::Relation(own) => return own.trace(ui, palette, at),
        };
        let left = at.x + (PICTURE - SAMPLE.1) / 2.0;
        for down in rows {
            sample(ui.painter(), palette, medium, pos2(left, at.y + down), false);
        }
    }
}

fn vlans_id(port: Option<&ObjectId>) -> Id {
    Id::unique(("Aller aux VLAN du schéma", port))
}

/// Un filet sur toute la largeur du tiroir, entre deux rubriques.
pub(super) fn section(ui: &mut Ui, palette: &Palette) {
    let (_, rect) = ui.allocate_space(vec2(ui.available_width(), 2.0 * SECTION - 1.0));
    let line = Stroke::new(1.0, palette.rule);
    let across = rect.x_range().expand(body_pad(ui).x);
    ui.painter().hline(across, rect.center().y.round() + 0.5, line);
}

/// Le titre d'une rubrique.
pub(super) fn heading(ui: &mut Ui, palette: &Palette, text: &str) {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), strong(SMALL), palette.ink);
    let size = vec2(ui.available_width(), galley.size().y);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, text));
    clip_node(ui, &response);
    ui.painter().galley(rect.min, galley, palette.ink);
}

/// Un nom souligné, qui mène ailleurs. Trop long, il se coupe.
pub(super) fn link(ui: &Ui, palette: &Palette, rect: Rect, (id, text, spoken): (Id, &str, &str)) -> Response {
    let font = strong(TEXT);
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font.clone(), palette.ink);
    let width = galley.size().x.min(rect.width());
    let is_cut = galley.size().x > rect.width();
    let place = Rect::from_min_size(rect.min, vec2(width, rect.height()));
    let response = ui.interact(place, id, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Link, true, spoken));
    clip_node(ui, &response);
    written(ui, text, font, palette.ink, rect.min, rect.size());
    let under = place.center().y + 8.0;
    ui.painter()
        .hline(place.x_range(), under, Stroke::new(1.0, palette.ink));
    focus_ring(ui, &response, place.expand2(vec2(3.0, 0.0)), palette);
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    if is_cut {
        response.on_hover_text(text)
    } else {
        response
    }
}

impl Properties {
    /// Le bout dont les ports se montrent sur le plan.
    pub fn set_swap(&mut self, swap: Option<(ObjectId, Side)>) {
        self.links.from.take_if(|from| swap.as_ref() != Some(from));
        self.links.swap = swap;
    }

    /// Le clavier revient au bouton de ce port, s'il est dans le tiroir. Faux sinon.
    pub fn back_to_port(&mut self, link: &ObjectId, side: Side) -> bool {
        let is_ours = self.links.from.take() == Some((link.clone(), side));
        let shown = self.target.as_ref().filter(|_| is_ours && self.room.is_some());
        if shown.and_then(super::Target::only) != Some(link) {
            return false;
        }
        self.enters = Some(Enter::At(port_id(link, side)));
        true
    }

    /// « VLAN du schéma… », au bout de la ligne qui commence à cette hauteur.
    /// `port` : celui dont il est dans les réglages, s'il y en a plusieurs de dépliés.
    pub(super) fn vlans_link(
        &mut self,
        ui: &Ui,
        palette: &Palette,
        top: f32,
        port: Option<&ObjectId>,
        asks: &mut Vec<Ask>,
    ) {
        let galley = ui
            .painter()
            .layout_no_wrap(details::OPEN_VLANS.to_owned(), strong(TEXT), palette.ink);
        let right = ui.max_rect().right();
        let corner = pos2(right - galley.size().x.ceil(), top - 2.0);
        let rect = Rect::from_min_size(corner, vec2(right - corner.x, 20.0));
        let name = details::OPEN_VLANS;
        let response = link(ui, palette, rect, (vlans_id(port), name, name));
        self.own.push(response.id);
        if self.enters == Some(Enter::At(response.id)) && !ui.is_sizing_pass() {
            self.enters = None;
            response.request_focus();
            ui.scroll_to_rect(rect, None);
        }
        if response.clicked() {
            self.ports.opener = port.cloned();
            asks.push(Ask::Vlans);
        }
    }

    /// Le clavier revient à « VLAN du schéma… », si le tiroir qui revient le montre. Faux sinon.
    pub fn back_to_vlans(&mut self) -> bool {
        let only = self.target.as_ref().filter(|_| self.is_open);
        let shown = only.and_then(|target| match &*target.links {
            [_] => target.devices.is_empty().then(|| vlans_id(None)),
            _ => {
                let port = self.ports.came_from();
                let port = port.filter(|_| self.tab == super::Tab::Ports && target.only().is_some());
                port.map(|port| vlans_id(Some(port)))
            }
        });
        let Some(link) = shown else { return false };
        self.enters = Some(Enter::At(link));
        true
    }

    /// Le ou les câbles à montrer. `None` s'il y a autre chose.
    pub(super) fn chosen<'a>(&mut self, see: &See<'a>, links: &[ObjectId]) -> Option<Chosen<'a>> {
        match links {
            [] => None,
            [only] => {
                self.links.close();
                let own = details::cable(see.session.document(), only)?;
                Some(Chosen::One(only.clone(), Box::new(own)))
            }
            all => Some(Chosen::Several(self.seen(see, Of::Cables(all.to_vec())))),
        }
    }

    /// Un seul câble.
    pub(super) fn cable(
        &mut self,
        ui: &mut Ui,
        see: &See<'_>,
        (id, own): (&ObjectId, &CableDetails<'_>),
        asks: &mut Vec<Ask>,
    ) {
        let palette = see.palette;
        let changes = see.session.changes();
        if self.enters == Some(Enter::First) {
            self.enters = Some(Enter::At(end_id(id, Side::Source)));
        }
        self.both_ends(ui, see, (id, own), asks);

        section(ui, palette);
        let line = ui.cursor().top();
        heading(ui, palette, details::VLANS);
        self.vlans_link(ui, palette, line, None, asks);
        ui.add_space(6.0);
        match &own.vlans {
            None => _ = Note::new(Tone::Plain, details::NO_PORT.to_owned()).show(ui, palette),
            Some(vlans) => self.vlans(ui, see, (id, vlans, own.voice.as_ref()), asks),
        }

        section(ui, palette);
        label(ui, palette, details::MEDIUM);
        ui.add_space(UNDER_LABEL);
        let name = texts::medium_name(own.medium);
        let spoken = format!("{} : {name}", details::MEDIUM);
        let mut button = Button::text(&spoken, Look::Framed)
            .shows(name)
            .small()
            .opens_list()
            .indent(SAMPLE.1 + 10.0)
            .width(ui.available_width());
        if !changes {
            button = button.because(ui, details::READ_ONLY).width(ui.available_width());
        }
        let place = Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), SMALL_HEIGHT));
        let response = self.button(ui, palette, (details::MEDIUM, button), place);
        ui.advance_cursor_after_rect(place);
        let from = pos2(place.left() + 10.0, place.center().y);
        let is_lit = changes && response.hovered();
        sample(ui.painter(), palette, Some(own.medium), from, is_lit);
        let mut set = |setting| {
            asks.push(Ask::Play(Command::SetLink {
                objects: vec![id.clone()],
                setting,
            }));
        };
        if changes && let Some(medium) = cables::media(&response, palette, details::MEDIUM, Some(own.medium))
        {
            set(LinkSetting::Medium(medium));
        }

        ui.add_space(ROWS);
        let value = own.speed.map(|speed| speed.mbits().to_string());
        let hint = own.speed_hint();
        let row = Row {
            device: id,
            field: Entry::Speed,
            name: Entry::Speed.label(),
            value: value.as_deref().unwrap_or_default(),
            hint: &hint,
            font: regular(TEXT),
        };
        self.entry(ui, see, row, Vec::new(), asks);

        ui.add_space(ROWS);
        label(ui, palette, details::SHAPE);
        ui.add_space(UNDER_LABEL);
        let chosen = details::SHAPES.iter().position(|(shape, _)| *shape == own.shape);
        let parts = details::SHAPES.map(|(_, name)| name);
        let what = (details::SHAPE, Id::unique("Tracé d'un câble"));
        let asked = choice(ui, palette, what, &parts, chosen, changes, &mut self.own);
        if let Some((shape, _)) = asked.and_then(|rank| details::SHAPES.get(rank)) {
            asks.push(Ask::Play(Command::SetLink {
                objects: vec![id.clone()],
                setting: LinkSetting::OwnShape(*shape),
            }));
        }
        self.arrive(ui);
    }

    /// Donne le clavier à l'objet attendu, une fois dessiné. Ce qui n'est pas venu ne le prendra pas plus tard.
    pub(super) fn arrive(&mut self, ui: &Ui) {
        if let Some(Enter::At(id)) = self.enters
            && !ui.is_sizing_pass()
        {
            self.enters = None;
            if ui.ctx().read_response(id).is_some() {
                ui.memory_mut(|memory| memory.request_focus(id));
            }
        }
    }

    /// Les deux bouts : l'équipement, où mène son nom, et le bouton qui change de port.
    fn both_ends(
        &mut self,
        ui: &mut Ui,
        see: &See<'_>,
        (id, own): (&ObjectId, &CableDetails<'_>),
        asks: &mut Vec<Ask>,
    ) {
        let palette = see.palette;
        let document = see.session.document();
        let kind = |end: usize| {
            let device = document.device(own.ends[end].device);
            device.map_or("", |device| &*device.kind)
        };
        let kinds = [kind(0), kind(1)];
        if self.links.icons.as_ref().is_none_or(|(known, _)| *known != kinds) {
            self.links.icons = Some((kinds.map(str::to_owned), Drawings::new(kinds)));
        }
        if let Some((_, drawings)) = &mut self.links.icons {
            drawings.begin([f64::from(ICON * ui.ctx().pixels_per_point()); 3], false);
        }
        for (rank, side) in [(0, Side::Source), (1, Side::Destination)] {
            if rank > 0 {
                ui.add_space(6.0);
            }
            let end = &own.ends[rank];
            let (_, row) = ui.allocate_space(vec2(ui.available_width(), SMALL_HEIGHT));
            if let Some((_, drawings)) = &mut self.links.icons {
                let center = pos2(row.left() + ICON / 2.0, row.center().y);
                drawings.paint(ui.painter(), kinds[rank], center, ICON);
            }
            let port = end
                .port
                .map_or(details::CHOOSE_PORT, |port| texts::port_name(Some(port)));
            let most = (row.width() / 2.0).floor() - 36.0;
            let short = shortened(ui, port, most, &regular(TEXT));
            let spoken = texts::port_of(&end.name, end.port);
            let is_open = self.links.swap.as_ref() == Some(&(id.clone(), side));
            let button = Button::text(&spoken, Look::Framed)
                .shows(short.as_deref().unwrap_or(port))
                .small()
                .opens_list()
                .open(is_open)
                .expands(is_open);
            let width = button.needs(ui).max(PORT);
            let mut button = button.width(width);
            if short.is_some() {
                button = button.tip(&spoken);
            }
            if !see.session.changes() {
                button = button.because(ui, details::READ_ONLY);
            }
            let place = row.with_min_x(row.right() - width);
            let name = Rect::from_min_max(
                pos2(row.left() + ICON + 8.0, row.top()),
                pos2(place.left() - BETWEEN, row.bottom()),
            );
            let spoken = format!("Aller à {}", end.name);
            let response = link(ui, palette, name, (end_id(id, side), &end.name, &spoken));
            self.own.push(response.id);
            if response.clicked() {
                asks.push(Ask::Go(end.device.clone()));
            }
            let mut child = part(ui, place, ("Port d'un câble", id, rank));
            let id_of_button = port_id(id, side);
            let response = child
                .scope_builder(UiBuilder::new().max_rect(place).scope_id(id_of_button), |ui| {
                    button.show(ui, palette)
                })
                .inner;
            clip_node(ui, &response);
            self.own.push(response.id);
            if self.enters == Some(Enter::At(id_of_button)) && !ui.is_sizing_pass() {
                self.enters = None;
                response.request_focus();
            }
            if response.clicked() {
                self.links.from = Some((id.clone(), side));
                asks.push(Ask::Deed(Deed::Swap(id.clone(), side)));
            }
        }
        if let Some((_, drawings)) = &self.links.icons
            && drawings.late()
        {
            ui.ctx().request_repaint();
        }
    }

    /// Le mode et les VLAN. Une seule saisie règle les deux bouts.
    fn vlans(
        &mut self,
        ui: &mut Ui,
        see: &See<'_>,
        (id, own, voice): (&ObjectId, &CableVlans<'_>, Option<&details::CableVoice>),
        asks: &mut Vec<Ask>,
    ) {
        let palette = see.palette;
        label(ui, palette, details::MODE);
        ui.add_space(UNDER_LABEL);
        let chosen = match own.modes {
            details::Shared::Same(mode) => details::MODES.iter().position(|(known, _)| *known == mode),
            details::Shared::Different(..) => None,
        };
        let parts = details::MODES.map(|(_, name)| name);
        let what = (details::MODE, Id::unique("Mode d'un câble"));
        let changes = see.session.changes();
        let asked = choice(ui, palette, what, &parts, chosen, changes, &mut self.own);
        if let Some((mode, _)) = asked.and_then(|rank| details::MODES.get(rank)) {
            asks.push(Ask::Play(Command::SetLinkVlans {
                objects: vec![id.clone()],
                setting: mode.map_or(VlanSetting::Unset, VlanSetting::Mode),
            }));
        }
        ui.add_space(ROWS);

        let is_typing = self.active.as_ref().is_some_and(|active| {
            matches!(
                active.typed.field,
                Entry::Untagged | Entry::Tagged | Entry::Voice(_)
            ) && !active.is_intact()
        });
        let warn = |text: &String| Note::new(Tone::Warning, text.clone());
        let plain = |text: &String| Note::new(Tone::Plain, text.clone());
        let (doubts, others) = own.notes.split_at(own.doubts.min(own.notes.len()));
        let mut notes: Vec<Note> = own.differences().iter().chain(doubts).map(warn).collect();
        // Un avis parle de ce qui est écrit, pas de ce qui se tape.
        notes.retain(|_| !is_typing);
        if own.differs() && changes {
            notes.push(Note::new(Tone::Plain, details::WRITES_BOTH.to_owned()));
        }
        notes.extend(others.iter().map(plain));

        if let Some(voice) = voice {
            return self.cable_pair(ui, see, (id, &own.untagged.text(), voice), notes, asks);
        }
        let values = [own.untagged.text(), own.tagged.text()];
        let fields = [Entry::Untagged, Entry::Tagged];
        let whole = ui.available_rect_before_wrap();
        let width = ((whole.width() - BETWEEN) / 2.0).floor();
        let mut bottom = whole.top();
        let mut said = Vec::new();
        let mut responses = Vec::new();
        for (rank, (field, value)) in fields.iter().zip(&values).enumerate() {
            let left = whole.left() + rank as f32 * (width + BETWEEN);
            let place = Rect::from_min_max(pos2(left, whole.top()), pos2(left + width, whole.bottom()));
            let mut child = part(ui, place, ("VLAN d'un câble", id, rank));
            label(&mut child, palette, field.label());
            child.add_space(UNDER_LABEL);
            let (_, rect) = child.allocate_space(vec2(child.available_width(), SMALL_HEIGHT));
            let row = Row {
                device: id,
                field: field.clone(),
                name: field.label(),
                value,
                hint: details::NONE,
                font: regular(TEXT),
            };
            let own = if rank == 0 { Vec::new() } else { notes.clone() };
            let (response, own) = self.input(&mut child, see, &row, rect, own, asks);
            clip_node(&child, &response);
            bottom = bottom.max(rect.bottom());
            said.push(own);
            responses.push(response);
        }
        ui.advance_cursor_after_rect(Rect::from_min_max(whole.min, pos2(whole.right(), bottom)));
        // Les phrases valent pour les deux champs ; un refus est le premier à se dire.
        let text = |rank: usize| {
            let own = said.get(rank).into_iter().flatten();
            let rest = said.iter().enumerate().filter(|(other, _)| *other != rank);
            let all = own.chain(rest.flat_map(|(_, notes)| notes));
            all.map(Note::text).collect::<Vec<_>>().join(" ")
        };
        for (rank, field) in fields.iter().enumerate() {
            let text = text(rank);
            if !text.is_empty() {
                ui.ctx()
                    .accesskit_node_builder(entry_id(see.work, id, field), |node| node.set_description(text));
            }
        }

        let is_held = ui.input(|input| input.pointer.any_down());
        let kept = self
            .links
            .named
            .take()
            .filter(|(known, _)| is_held && known == id);
        let (names, more) = kept.map_or_else(|| own.names(see.session.document()), |(_, kept)| kept);
        if !is_typing && !names.is_empty() {
            ui.add_space(6.0);
            chips(ui, palette, &names, more);
        }
        self.links.named = Some((id.clone(), (names, more)));
        for (own, response) in said.iter().zip(&responses) {
            for note in own {
                ui.add_space(5.0);
                let place = note.show(ui, palette).rect;
                if note.tone == Tone::Alert {
                    self.bring(ui, response, place);
                }
            }
        }
    }

    /// Plusieurs câbles : leur liste, puis ce qui les réunit.
    pub(super) fn several(&mut self, ui: &mut Ui, see: &See<'_>, seen: &Arc<Seen>, asks: &mut Vec<Ask>) {
        self.list(ui, see, seen, asks);
        ui.add_space(ROWS);
        self.unite_cables(ui, see, seen, asks);
        self.arrive(ui);
    }

    /// Un câble par ligne. Un clic ne garde que lui. Seules celles que l'on voit se dessinent.
    fn list(&mut self, ui: &mut Ui, see: &See<'_>, seen: &Seen, asks: &mut Vec<Ask>) {
        let (palette, lines) = (see.palette, &seen.cables.lines);
        let count = lines.len();
        self.links.row = self.links.row.min(count.saturating_sub(1));
        let (_, whole) = ui.allocate_space(vec2(ui.available_width(), LINE * count as f32));
        let builder = UiBuilder::new()
            .max_rect(whole)
            .scope_id(Id::unique("Câbles choisis"))
            .accessibility_role(Role::ListBox)
            .accessibility_label("Câbles choisis");
        let ui = &mut ui.new_child(builder);
        bound_to(ui, whole.intersect(ui.clip_rect()));
        let id = |rank: usize| Id::unique(("Câble choisi", rank));
        if self.enters == Some(Enter::First) {
            self.enters = Some(Enter::At(id(self.links.row)));
        }
        let clip = ui.clip_rect();
        let at = |y: f32| ((y - whole.top()) / LINE).floor().max(0.0) as usize;
        let shown = at(clip.top())..(at(clip.bottom()) + 1).min(count);
        let stop = Some(self.links.row).filter(|row| !shown.contains(row));
        let mut goes = None;
        for rank in shown.chain(stop) {
            let Some(line) = lines.get(rank) else { continue };
            let corner = whole.min + vec2(0.0, LINE * rank as f32);
            let rect = Rect::from_min_size(corner, vec2(whole.width(), LINE));
            if let Some(step) = arrows(ui, id(rank)) {
                goes = Some(step.from(rank, count));
            }
            let response = option(ui, rect, id(rank), rank == self.links.row);
            self.own.push(response.id);
            let spoken = format!("Câble {}", line.ports);
            let spoken = if line.vlans.is_empty() {
                spoken
            } else {
                format!("{spoken}, {}", line.vlans)
            };
            response.widget_info(|| WidgetInfo::labeled(Role::ListBoxOption, true, &spoken));
            ui.ctx().accesskit_node_builder(response.id, |node| {
                node.set_position_in_set(rank + 1);
                node.set_size_of_set(count);
            });
            clip_node(ui, &response);
            if response.hovered() {
                palette.hover(ui.painter(), rect);
            }
            let middle = rect.center().y;
            sample(
                ui.painter(),
                palette,
                Some(line.medium),
                pos2(rect.left(), middle),
                false,
            );
            let lay = |text: &str, color| {
                ui.painter()
                    .layout_no_wrap(text.to_owned(), regular(SMALL), color)
            };
            let left = rect.left() + SAMPLE.1 + 10.0;
            let vlans = lay(&line.vlans, palette.second);
            // Les ports passent avant : ce sont eux qui disent quel câble c'est.
            let needs = lay(&line.ports, palette.ink).size().x;
            let room = rect.right() - left;
            let after = (room - needs.min(room) - BETWEEN).max(0.0).min(vlans.size().x);
            let (at, size) = (pos2(left, rect.top()), vec2(room - after, LINE));
            written(ui, &line.ports, regular(SMALL), palette.ink, at, size);
            if after > 16.0 {
                let at = pos2(rect.right() - after, rect.top());
                let size = vec2(after + 1.0, LINE);
                written(ui, &line.vlans, regular(SMALL), palette.second, at, size);
            }
            let edge = Stroke::new(1.0, palette.rule);
            ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, edge);
            focus_ring(ui, &response, rect.expand2(vec2(5.0, -2.0)), palette);
            if response.clicked() {
                asks.push(Ask::Deed(Deed::Only(line.id.clone())));
            }
            if needs > room - after || after < vlans.size().x {
                response.on_hover_text(spoken);
            }
        }
        if let Some(rank) = goes {
            self.links.row = rank;
            ui.memory_mut(|memory| memory.request_focus(id(rank)));
            let corner = whole.min + vec2(0.0, LINE * rank as f32);
            ui.scroll_to_rect(Rect::from_min_size(corner, vec2(whole.width(), LINE)), None);
            ui.ctx().request_repaint();
        }
    }
}

/// Le bouton du port de ce bout, et le nom de son équipement, pour egui.
fn port_id(link: &ObjectId, side: Side) -> Id {
    Id::unique(("Bouton du port", link, side == Side::Destination))
}

fn end_id(link: &ObjectId, side: Side) -> Id {
    Id::unique(("Bout d'un câble", link, side == Side::Destination))
}

/// « 10 Bureaux », avec le carré de sa couleur. Ceux qui ne tiennent pas vont à la ligne.
pub(super) fn chips(ui: &mut Ui, palette: &Palette, names: &[NamedVlan], more: usize) {
    let whole = ui.available_rect_before_wrap();
    let mut at = whole.min;
    let mut height = 0.0_f32;
    let rest = (more > 0).then(|| NamedVlan {
        text: details::more_vlans(more),
        color: None,
    });
    let count = names.len();
    for (rank, one) in names.iter().chain(&rest).enumerate() {
        let is_named = rank < count;
        let before = if is_named { CHIP + 5.0 } else { 0.0 };
        let room = whole.width() - before;
        let mut job = egui::text::LayoutJob::simple_singleline(one.text.clone(), regular(SMALL), palette.ink);
        job.wrap = egui::text::TextWrapping::truncate_at_width(room);
        let galley = ui.painter().layout_job(job);
        let size = vec2(before + galley.size().x, galley.size().y.max(16.0));
        if at.x > whole.left() && at.x + size.x > whole.right() {
            at = pos2(whole.left(), at.y + height + CHIPS.y);
            height = 0.0;
        }
        let rect = Rect::from_min_size(at, size);
        if is_named {
            let center = pos2(rect.left() + CHIP / 2.0, rect.center().y);
            let mark = Rect::from_center_size(center, Vec2::splat(CHIP));
            let (fill, edge) = match one.color.map(details::shade) {
                Some(shade) => (
                    theme::tint(palette.scene, shade),
                    theme::color(palette.scene, shade),
                ),
                None => (Color32::TRANSPARENT, palette.second),
            };
            ui.painter()
                .rect(mark, 1, fill, Stroke::new(1.5, edge), StrokeKind::Inside);
        }
        let node = ui.interact(rect, ui.scope_id().with(("VLAN nommé", rank)), Sense::hover());
        node.widget_info(|| WidgetInfo::labeled(Role::Label, true, &one.text));
        clip_node(ui, &node);
        let text = pos2(rect.left() + before, rect.center().y - galley.size().y / 2.0);
        ui.painter().galley(text, galley, palette.ink);
        at.x = rect.right() + CHIPS.x;
        height = height.max(size.y);
    }
    ui.advance_cursor_after_rect(Rect::from_min_max(whole.min, pos2(whole.right(), at.y + height)));
}
