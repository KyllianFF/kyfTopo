//! Réunir en agrégat (planche 2M, figures 9, 11, 12 et 16) : le bouton et ses raisons, puis les noms et la négociation. Le même formulaire sert aux
//! câbles choisis sur le plan et aux ports choisis dans la liste.
//!
//! Rien ne se crée tant que l'on n'appuie pas sur « Réunir » : aller ailleurs abandonne la question, et le schéma n'a pas bougé.

use super::cable::{Deed, Links};
use super::panel::{ROWS, See, UNDER_LABEL, forget, is_step};
use super::pieces::{Note, Tone, choice, cut_label};
use super::ports::{BETWEEN, Bulk, check, part};
use super::{Ask, Enter, Properties};
use crate::catalog::is_repeated;
use crate::theme::{Palette, RADIUS_TOUCH, SMALL, regular};
use crate::widgets::{
    Button, Field, Glyph, Look, SMALL_HEIGHT, bound_to, clip_node, enter_field, focus_ring, written,
};
use eframe::egui::{
    self, Context, Id, Key, Modifiers, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui, UiBuilder,
    WidgetInfo, accesskit::Role, pos2, vec2,
};
use kyf_app::details::{self, Cables, Union, United};
use kyf_app::files::Work;
use kyf_app::model::{Lacp, MAX_SHORT_TEXT, ObjectId};
use kyf_app::plan::Version;
use std::sync::Arc;

/// Ce que le cadre laisse autour de ses champs.
const PAD: f32 = 9.0;
/// Ce que prennent les trois négociations à côté d'un nom, et ce que le nom garde alors, au moins.
const CHOICES: f32 = 240.0;
const NAME_LEAST: f32 = 96.0;
/// Ce qu'une case à cocher prend avant son texte.
const BOX: f32 = 24.0;

/// Ce que l'on réunit.
#[derive(Clone, PartialEq)]
pub(super) enum Of {
    Cables(Vec<ObjectId>),
    Ports(ObjectId, Vec<ObjectId>),
}

/// Ce que l'on en sait, relu quand le schéma ou le choix change.
pub(super) struct Seen {
    key: (Work, Version, Of),
    /// La liste des câbles. Vide pour des ports.
    pub(super) cables: Cables,
    /// Ce qui les réunirait, ou pourquoi cela ne se peut pas.
    union: Result<Union, String>,
    /// Les agrégats qui les réunissent déjà.
    already: Vec<United>,
}

/// La question ouverte : un nom par bout, ou un seul pour les deux.
pub(super) struct Form {
    work: Work,
    of: Of,
    names: Vec<String>,
    proposed: Vec<String>,
    /// Le rang de sa négociation dans [`details::NEW_NEGOTIATIONS`].
    negotiation: usize,
    /// La case de l'autre bout.
    both: bool,
    /// Le clavier y était à l'image d'avant.
    had_keyboard: bool,
}

impl Form {
    fn is_named(&self) -> bool {
        self.names != self.proposed
    }
}

fn name_id(rank: usize) -> Id {
    Id::unique(("Nom d'un agrégat à créer", rank))
}

impl Links {
    /// Vrai si l'on a changé un nom proposé.
    pub(super) fn is_naming(&self) -> bool {
        self.form.as_ref().is_some_and(Form::is_named)
    }

    /// Vrai si le clavier est dans un nom où rien n'est tapé : Ctrl+Z est alors pour le schéma.
    pub(super) fn rests(&self, ctx: &Context) -> bool {
        let form = self.form.as_ref().filter(|form| !form.is_named());
        form.is_some_and(|form| {
            (0..form.names.len()).any(|rank| ctx.memory(|memory| memory.has_focus(name_id(rank))))
        })
    }

    /// Abandonne les noms tapés. Faux s'il n'y en a pas.
    pub(super) fn give_up(&mut self) -> bool {
        self.form.take_if(|form| form.is_named()).is_some()
    }
}

impl Properties {
    /// Ouvre la question pour les câbles choisis, dès que le tiroir les montre.
    pub fn unite(&mut self) {
        self.links.wants = true;
    }

    /// C'est fait : la question se referme, et l'onglet Ports montre l'agrégat.
    pub fn united(&mut self, device: &ObjectId, bundle: Option<ObjectId>) {
        self.links.form = None;
        let is_on_ports = self.target.as_ref().and_then(super::Target::only) == Some(device);
        self.enters = Some(Enter::First);
        if !is_on_ports {
            return;
        }
        self.ports.uncheck();
        if let Some(bundle) = bundle {
            self.show_bundle(bundle);
        }
    }

    /// Échap : la question se referme si le clavier y est. Le clavier revient au bouton qui l'ouvre.
    pub(super) fn fold_union(&mut self) -> bool {
        if self.links.form.take_if(|form| form.had_keyboard).is_none() {
            return false;
        }
        self.ports.bulk.take_if(|bulk| *bulk == Bulk::Unite);
        self.enters = Some(Enter::Press(details::UNITE));
        true
    }

    /// Ce que l'on sait de ces câbles ou de ces ports.
    pub(super) fn seen(&mut self, see: &See<'_>, of: Of) -> Arc<Seen> {
        let key = (see.work, see.session.version(), of);
        if let Some(seen) = self.links.seen.as_ref().filter(|seen| seen.key == key) {
            return seen.clone();
        }
        let document = see.session.document();
        let (cables, union, already) = match &key.2 {
            Of::Cables(links) => (
                details::cables(document, links),
                details::unite_cables(document, links),
                details::already(document, links),
            ),
            Of::Ports(device, ports) => (
                Cables::default(),
                details::unite_ports(document, device, ports),
                Vec::new(),
            ),
        };
        let seen = Arc::new(Seen {
            key,
            cables,
            union,
            already,
        });
        self.links.seen = Some(seen.clone());
        seen
    }

    /// Le bouton des câbles choisis, et le formulaire dessous. Déjà réunis, ils mènent à leur agrégat.
    pub(super) fn unite_cables(&mut self, ui: &mut Ui, see: &See<'_>, seen: &Seen, asks: &mut Vec<Ask>) {
        let wants = std::mem::take(&mut self.links.wants);
        for (rank, one) in seen.already.iter().enumerate() {
            if rank > 0 {
                ui.add_space(5.0);
            }
            let note = Note {
                tone: Tone::Plain,
                parts: ["Réunis dans ".to_owned(), one.text.clone(), ".".to_owned()],
                to: Some(one.device.clone()),
            };
            let response = note.show(ui, see.palette);
            self.own.push(response.id);
            if response.clicked() {
                asks.push(Ask::Deed(Deed::Settle {
                    device: one.device.clone(),
                    bundle: one.bundle.clone(),
                }));
            }
        }
        if seen.already.len() > 1 {
            self.links.form = None;
            return;
        }
        if !seen.already.is_empty() {
            ui.add_space(ROWS);
        }
        let is_open = self.opens(see, seen);
        let why = self.why_not(see, seen);
        let mut button = Button::text(details::UNITE, Look::Framed)
            .with(Glyph::Group)
            .small()
            .open(is_open)
            .expands(is_open);
        if let Some(why) = &why {
            button = button.because(ui, why);
        }
        let place = Rect::from_min_size(ui.cursor().min, vec2(button.needs(ui), SMALL_HEIGHT));
        let response = self.button(ui, see.palette, (details::UNITE, button), place);
        ui.advance_cursor_after_rect(place);
        describe(ui, &response, why.as_deref());
        if let Some(why) = why {
            self.links.form = None;
            // En lecture seule, le tiroir le dit déjà en haut.
            if see.session.changes() {
                ui.add_space(5.0);
                Note::new(Tone::Plain, why).show(ui, see.palette);
            }
            return;
        }
        let Ok(union) = &seen.union else { return };
        if response.clicked() && is_open {
            self.links.form = None;
            return;
        }
        if wants || response.clicked() {
            self.ask_names(ui, seen, union, 2);
        }
        if self.opens(see, seen) {
            ui.add_space(ROWS - 1.0);
            self.form(ui, see, union, asks);
        } else {
            self.links.form = None;
        }
    }

    /// Le bouton des ports choisis, dans sa rangée de la bande, et la raison à côté.
    pub(super) fn unite_button(
        &mut self,
        ui: &mut Ui,
        see: &See<'_>,
        key: &(Work, ObjectId),
        (ports, line): (Vec<ObjectId>, Rect),
        asks: &mut Vec<Ask>,
    ) {
        let seen = self.seen(see, Of::Ports(key.1.clone(), ports));
        let why = self.why_not(see, &seen);
        let is_open = self.ports.bulk == Some(Bulk::Unite) && why.is_none();
        let mut button = Button::text(details::UNITE, Look::Framed)
            .small()
            .tight(true)
            .open(is_open)
            .expands(is_open);
        if let Some(why) = &why {
            button = button.because(ui, why);
        }
        let place = line.with_max_x(line.left() + button.needs(ui));
        let response = self.button(ui, see.palette, (details::UNITE, button), place);
        describe(ui, &response, why.as_deref());
        if let Some(why) = &why {
            let at = pos2(place.right() + BETWEEN, line.top());
            let room = vec2(line.right() - at.x, line.height());
            let ink = see.palette.on_active;
            written(ui, why, regular(SMALL), ink, at, room);
            let node = ui.interact(
                Rect::from_min_size(at, room),
                ui.scope_id().with("raison"),
                Sense::hover(),
            );
            node.on_hover_text(why);
        }
        if response.clicked() {
            asks.extend(self.leave(ui.ctx(), 0).map(Ask::Write));
            (self.ports.draft, self.ports.voice, self.ports.form) = (None, None, None);
            self.ports.bulk = (!is_open).then_some(Bulk::Unite);
            self.links.form = None;
            if let (false, Ok(union)) = (is_open, &seen.union) {
                self.ask_names(ui, &seen, union, 1);
            }
        }
    }

    /// Le formulaire des ports choisis, sous la bande.
    pub(super) fn unite_ports(
        &mut self,
        ui: &mut Ui,
        see: &See<'_>,
        key: &(Work, ObjectId),
        asks: &mut Vec<Ask>,
    ) {
        let seen = self.seen(see, Of::Ports(key.1.clone(), self.ports.chosen()));
        let Ok(union) = &seen.union else { return };
        let is_other = self.links.form.as_ref().is_none_or(|form| form.work != see.work);
        if is_other {
            self.ask_names(ui, &seen, union, 1);
        }
        if let Some(form) = self.links.form.as_mut().filter(|form| form.of != seen.key.2) {
            // Un port de plus ou de moins : ce qui est tapé reste.
            let is_named = form.is_named();
            form.of = seen.key.2.clone();
            form.proposed = proposals(union, 1);
            if !is_named {
                form.names.clone_from(&form.proposed);
            }
        }
        self.form(ui, see, union, asks);
    }

    /// Pourquoi le bouton est grisé.
    fn why_not(&self, see: &See<'_>, seen: &Seen) -> Option<String> {
        if see.session.changes() {
            seen.union.as_ref().err().cloned()
        } else {
            Some(details::READ_ONLY.to_owned())
        }
    }

    /// Vrai si la question ouverte est pour ces câbles.
    fn opens(&self, see: &See<'_>, seen: &Seen) -> bool {
        let form = self.links.form.as_ref();
        form.is_some_and(|form| form.work == see.work && form.of == seen.key.2)
    }

    /// Ouvre la question, avec les noms proposés. `fields` : combien s'écrivent.
    fn ask_names(&mut self, ui: &Ui, seen: &Seen, union: &Union, fields: usize) {
        let proposed = proposals(union, fields);
        for rank in 0..proposed.len() {
            forget(ui, name_id(rank));
        }
        self.links.form = Some(Form {
            work: seen.key.0,
            of: seen.key.2.clone(),
            names: proposed.clone(),
            proposed,
            // « Non précisé » : ce que personne n'a choisi ne s'affirme pas.
            negotiation: details::NEW_NEGOTIATIONS.len() - 1,
            both: true,
            had_keyboard: false,
        });
        self.enters = Some(Enter::Union);
        ui.ctx().request_repaint();
    }

    fn form(&mut self, ui: &mut Ui, see: &See<'_>, union: &Union, asks: &mut Vec<Ask>) {
        let Some(mut form) = self.links.form.take() else {
            return;
        };
        let palette = see.palette;
        let document = see.session.document();
        // Les noms des deux bouts s'écrivent, ou celui d'un seul.
        let is_alone = form.names.len() == 1;
        let under = ui.painter().add(Shape::Noop);
        let whole = ui.available_rect_before_wrap();
        let inside = if is_alone { whole } else { whole.shrink(PAD) };
        let builder = UiBuilder::new()
            .max_rect(inside)
            .scope_id(Id::unique("Réunir en agrégat"))
            .accessibility_role(Role::Group)
            .accessibility_label(details::UNITE);
        let mut child = ui.new_child(builder);
        let inner = &mut child;

        let names = form.every_name(union, document);
        let refusal = union.refusal(document, &names);
        let far = union.ends.get(1).filter(|_| is_alone);
        let arrives = self.enters == Some(Enter::Union) && !ui.is_sizing_pass();
        if arrives {
            self.enters = None;
        }
        let place = inner.available_rect_before_wrap();
        // Un nom seul a la négociation à côté de lui, s'il en reste la place ; sinon dessous, comme deux noms.
        let beside = (place.width() - BETWEEN - CHOICES).floor();
        let is_beside = is_alone && beside >= NAME_LEAST;
        let width = match (is_alone, is_beside) {
            (true, true) => beside,
            (true, false) => place.width(),
            (false, _) => ((place.width() - BETWEEN) / 2.0).floor(),
        };
        let is_held = is_repeated(ui);
        let (mut goes, mut has_keyboard, mut bottom) = (false, false, place.top());
        let is_named = form.is_named();
        for (rank, name) in form.names.iter_mut().enumerate() {
            let left = place.left() + rank as f32 * (width + BETWEEN);
            let own = Rect::from_min_max(pos2(left, place.top()), pos2(left + width, place.bottom()));
            let text = match union.ends.get(rank) {
                Some(end) if !is_alone => end.label(),
                _ => details::BUNDLE_NAME.to_owned(),
            };
            let mut column = part(inner, own, ("Nom d'un bout", rank));
            cut_label(&mut column, palette, &text);
            column.add_space(UNDER_LABEL);
            let (_, rect) = column.allocate_space(vec2(column.available_width(), SMALL_HEIGHT));
            bottom = bottom.max(rect.bottom());
            let id = name_id(rank);
            let enters = arrives && rank == 0;
            if enters {
                enter_field(&column, id, name, true);
            }
            self.own.push(id);
            let has = column.memory(|memory| memory.has_focus(id));
            if has && !is_named {
                // Rien n'est tapé : Ctrl+Z est pour le schéma.
                column.input_mut(|input| input.events.retain(|event| !is_step(event)));
            }
            let is_asked = has && column.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Enter));
            // L'appui qui ouvre la question, gardé enfoncé, n'y répond pas.
            goes |= is_asked && !enters && !is_held;
            let is_wrong = refusal.as_ref().is_some_and(|(wrong, _)| *wrong == rank);
            let field = Field::new(id, &text).most(MAX_SHORT_TEXT).arrives(enters);
            let response = field.show(&mut column, palette, rect, name);
            clip_node(&column, &response);
            if is_wrong {
                let edge = Stroke::new(2.0, palette.alert);
                column.painter().rect_stroke(rect, 2, edge, StrokeKind::Inside);
            }
            describe(
                &column,
                &response,
                refusal.as_ref().filter(|_| is_wrong).map(|(_, why)| &**why),
            );
            has_keyboard |= response.has_focus();
        }
        if is_beside {
            let own = place.with_min_x(place.left() + width + BETWEEN);
            let mut column = part(inner, own, "Négociation à côté du nom");
            has_keyboard |= self.negotiation(&mut column, palette, &mut form);
            bottom = bottom.max(column.min_rect().bottom());
        }
        inner.advance_cursor_after_rect(Rect::from_min_max(place.min, pos2(place.right(), bottom)));

        let alert = refusal
            .as_ref()
            .map(|(_, why)| Note::new(Tone::Alert, why.clone()));
        // Un avis ne parle pas de l'autre bout si sa case est décochée.
        let notes = union
            .notes(!is_alone || form.both)
            .iter()
            .map(|text| Note::new(Tone::Warning, text.clone()));
        if let Some(alert) = alert {
            inner.add_space(5.0);
            alert.show(inner, palette);
        }
        if !is_beside {
            inner.add_space(ROWS);
            has_keyboard |= self.negotiation(inner, palette, &mut form);
        }
        for note in notes {
            inner.add_space(5.0);
            note.show(inner, palette);
        }
        inner.add_space(ROWS);
        let (_, line) = inner.allocate_space(vec2(inner.available_width(), SMALL_HEIGHT));
        let mut go = Button::text(details::UNITE_NOW, Look::Primary).small();
        if let Some((_, why)) = &refusal {
            go = go.because(inner, why);
        }
        let place = line.with_min_x(line.right() - go.needs(inner));
        let response = self.button(inner, palette, (details::UNITE_NOW, go), place);
        has_keyboard |= response.has_focus();
        goes |= response.clicked();
        let mut is_left = false;
        if let Some(far) = far {
            let text = far.offer(document, &form.names[0]);
            let room = line.with_max_x(place.left() - BETWEEN);
            let own = tick(inner, see, room, (&text, &mut form.both));
            self.own.push(own.id);
            has_keyboard |= own.has_focus();
        } else if !is_alone {
            let not = Button::text(details::NOT_NOW, Look::Framed).small();
            let right = place.left() - BETWEEN;
            let place = Rect::from_x_y_ranges(right - not.needs(inner)..=right, line.y_range());
            let response = self.button(inner, palette, (details::NOT_NOW, not), place);
            has_keyboard |= response.has_focus();
            is_left = response.clicked();
        }

        let mut all = child.min_rect();
        if !is_alone {
            all = Rect::from_min_max(whole.min, pos2(whole.right(), all.bottom() + PAD));
            let edge = Stroke::new(1.0, palette.border);
            let frame = Shape::rect_stroke(all, RADIUS_TOUCH, edge, StrokeKind::Inside);
            ui.painter().set(under, frame);
        }
        bound_to(&child, all.intersect(ui.clip_rect()));
        ui.advance_cursor_after_rect(all);
        if arrives {
            ui.scroll_to_rect(all.expand2(vec2(0.0, 8.0)), None);
        }
        form.had_keyboard = has_keyboard;
        if is_left {
            self.enters = Some(Enter::Press(details::UNITE));
            return;
        }
        if goes {
            // Ce qui vient d'être tapé compte aussi.
            let names = form.every_name(union, document);
            if union.refusal(document, &names).is_none() {
                asks.push(Ask::Deed(Deed::Unite(union.command(&names, form.lacp()))));
            } else {
                self.enters = Some(Enter::At(name_id(0)));
            }
        }
        self.links.form = Some(form);
    }

    /// Le choix de la négociation, le même à tous les bouts. Vrai si le clavier y est.
    fn negotiation(&mut self, ui: &mut Ui, palette: &Palette, form: &mut Form) -> bool {
        cut_label(ui, palette, details::NEGOTIATION);
        ui.add_space(UNDER_LABEL);
        let parts = details::NEW_NEGOTIATIONS.map(|(_, name)| name);
        let what = (
            details::NEGOTIATION,
            Id::unique("Négociation d'un agrégat à créer"),
        );
        let first = self.own.len();
        // Dans la bande, `palette` est inversée : ses parts gardent l'encre du thème, et leur tour celle de la bande.
        let mut own = Palette::now(ui.ctx());
        if own.ink != palette.ink {
            own.border = palette.ink;
        }
        let asked = choice(
            ui,
            &own,
            what,
            &parts,
            Some(form.negotiation),
            true,
            &mut self.own,
        );
        form.negotiation = asked.unwrap_or(form.negotiation);
        let own = self.own.get(first..).unwrap_or_default();
        own.iter().any(|id| ui.memory(|memory| memory.has_focus(*id)))
    }
}

impl Form {
    fn lacp(&self) -> Option<Lacp> {
        let own = details::NEW_NEGOTIATIONS.get(self.negotiation);
        own.and_then(|(lacp, _)| *lacp)
    }

    /// Un nom par bout à réunir. Écrit une fois, il sert aux deux s'il est libre en face.
    fn every_name(&self, union: &Union, document: &kyf_app::model::Document) -> Vec<String> {
        let mut names = self.names.clone();
        if let (1, true, Some(far)) = (names.len(), self.both, union.ends.get(1)) {
            names.push(far.named(document, &self.names[0]));
        }
        names
    }
}

/// Les noms proposés, un par champ.
fn proposals(union: &Union, fields: usize) -> Vec<String> {
    let names = union.ends.iter().take(fields);
    names.map(|end| end.end.name.clone()).collect()
}

/// Ce que dit le lecteur d'écran après le nom.
fn describe(ui: &Ui, response: &Response, text: Option<&str>) {
    if let Some(text) = text {
        ui.ctx()
            .accesskit_node_builder(response.id, |node| node.set_description(text.to_owned()));
    }
}

/// Une case à cocher et son texte, sur deux lignes au plus.
fn tick(ui: &mut Ui, see: &See<'_>, room: Rect, (text, is_on): (&str, &mut bool)) -> Response {
    let palette = see.palette;
    let response = ui.interact(room, Id::unique("Aussi de l'autre côté"), Sense::click());
    if response.clicked() {
        *is_on = !*is_on;
    }
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, *is_on, text));
    clip_node(ui, &response);
    let square = check(
        ui,
        palette,
        room,
        (*is_on, *is_on),
        (response.hovered(), palette.ink),
    );
    let mut job =
        egui::text::LayoutJob::simple(text.to_owned(), regular(SMALL), palette.ink, room.width() - BOX);
    job.wrap.max_rows = 2;
    let galley = ui.painter().layout_job(job);
    let is_cut = galley.elided;
    let at = pos2(room.left() + BOX, room.center().y - galley.size().y / 2.0);
    ui.painter().galley(at, galley, palette.ink);
    focus_ring(ui, &response, square, palette);
    if is_cut {
        response.on_hover_text(text)
    } else {
        response
    }
}
