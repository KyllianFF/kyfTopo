//! « VLAN de ses ports », dans l'onglet Réseau (planche 2T) : ceux que disent ses ports, et de quoi en donner un à plusieurs.

use super::cable::section;
use super::panel::{ROWS, See, UNDER_LABEL};
use super::pieces::{Note, Tone, choice, label, steps};
use super::ports::option;
use super::related::nothing;
use super::{Ask, Enter, Properties, Tab};
use crate::catalog::is_repeated;
use crate::theme::{self, Palette, RADIUS_TOUCH, SMALL, TEXT, regular, written as letters};
use crate::widgets::{
    Button, Field, Line, Look, SMALL_HEIGHT, announce, bound_to, clip_node, focus_ring, scroll_aside,
};
use eframe::egui::{
    self, Color32, Context, CursorIcon, Id, Rect, ScrollArea, Shape, Stroke, StrokeKind, Ui, UiBuilder,
    WidgetInfo, accesskit::Role, pos2, text::LayoutJob, text::TextWrapping, vec2,
};
use kyf_app::details::{self, Grant, PortVlan, PortsError, PortsVlans};
use kyf_app::files::Work;
use kyf_app::model::{Device, ObjectId, VlanId, one_line};
use kyf_app::plan::Version;
use kyf_scene::font::Face;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

/// Un VLAN : sa hauteur, autour de son numéro, puis entre lui et le bord, et entre deux.
pub(super) const CHIP: f32 = 26.0;
const NUMBER_PAD: f32 = 4.0;
const PAD: f32 = 4.0;
const AFTER: f32 = 7.0;
const GAP: f32 = 6.0;
/// Le cadre du formulaire, et entre ses deux boutons.
const FORM: f32 = 9.0;
const BETWEEN: f32 = 8.0;
/// Une ligne de la liste des VLAN, et combien s'en voient.
const LINE: f32 = 30.0;
const SEEN: usize = 9;
const MENU: f32 = 220.0;
const CANCEL: &str = "Annuler";
/// Le bouton du formulaire, pour le lecteur d'écran.
const GRANT_NOW: &str = "Ajouter ce VLAN";

/// Un VLAN que l'on donne à des ports.
pub(super) struct Form {
    work: Work,
    device: ObjectId,
    vlan: Option<VlanId>,
    ports: String,
    is_tagged: bool,
    /// Ce qui s'y lisait à l'image d'avant.
    told: String,
}

impl Form {
    fn id(&self, field: &str) -> Id {
        Id::unique(("VLAN à donner", self.work, &self.device, field))
    }

    fn is_for(&self, work: Work, device: &ObjectId) -> bool {
        self.work == work && self.device == *device
    }

    fn is_empty(&self) -> bool {
        self.ports.trim().is_empty() && self.vlan.is_none()
    }
}

/// Ce que l'onglet garde des VLAN, d'une image à l'autre.
#[derive(Default)]
pub(super) struct Granted {
    pub(super) form: Option<Form>,
    /// Ce que l'on donnait ailleurs quand on a choisi autre chose : chacun revient avec son équipement.
    aside: HashMap<(Work, ObjectId), Form>,
    /// Relus quand le schéma change.
    seen: Option<(Work, ObjectId, Version)>,
    list: Arc<PortsVlans>,
    /// Où s'arrête le clavier.
    at: usize,
    /// L'équipement dont tous les VLAN se montrent.
    whole: Option<(Work, ObjectId)>,
}

impl Granted {
    /// Vrai si quelque chose est noté dans le formulaire.
    pub(super) fn is_typing(&self) -> bool {
        self.form.as_ref().is_some_and(|form| !form.is_empty())
    }

    /// On regarde maintenant cet équipement, ou aucun : le formulaire d'un autre l'attend, et le sien revient.
    pub(super) fn follows(&mut self, now: Option<(Work, &ObjectId)>) {
        let is_other = |form: &mut Form| !now.is_some_and(|(work, device)| form.is_for(work, device));
        if let Some(form) = self.form.take_if(is_other).filter(|form| !form.is_empty()) {
            self.aside.insert((form.work, form.device.clone()), form);
        }
        if self.form.is_none()
            && !self.aside.is_empty()
            && let Some((work, device)) = now
        {
            self.form = self.aside.remove(&(work, device.clone()));
        }
    }

    /// Vrai si le clavier est dans le champ des ports et que rien n'y est tapé : Ctrl+Z est alors pour le schéma.
    pub(super) fn rests(&self, ctx: &Context) -> bool {
        let form = self.form.as_ref().filter(|form| form.ports.is_empty());
        form.is_some_and(|form| ctx.memory(|memory| memory.has_focus(form.id(details::GRANT_PORTS))))
    }
}

fn chip_id(vlan: VlanId) -> Id {
    Id::unique(("VLAN des ports", vlan))
}

impl Properties {
    /// Vrai si un VLAN se donnait, et que quelque chose y est noté. L'abandonne alors.
    pub(super) fn give_up_grant(&mut self) -> bool {
        self.granted.form.take_if(|form| !form.is_empty()).is_some()
    }

    /// Échap, ou c'est fait : le formulaire se referme, et le clavier revient au bouton. Faux s'il ne se voyait pas.
    pub fn fold_grant(&mut self) -> bool {
        let is_seen = self.tab == Tab::Network;
        let had = self.granted.form.take_if(|_| is_seen).is_some();
        if had {
            self.enters = Some(Enter::Press(details::GRANT));
        }
        had
    }

    /// La rubrique, sous les serveurs DNS.
    pub(super) fn vlans_of_ports(
        &mut self,
        ui: &mut Ui,
        see: &See<'_>,
        device: &Device,
        asks: &mut Vec<Ask>,
    ) {
        let (palette, changes) = (see.palette, see.session.changes());
        let now = (see.work, device.id.clone(), see.session.version());
        if self.granted.seen.as_ref() != Some(&now) {
            self.granted.list = Arc::new(details::port_vlans(see.session.document(), &device.id));
            self.granted.seen = Some(now);
        }
        let list = Arc::clone(&self.granted.list);
        let is_other = |form: &mut Form| form.work != see.work || form.device != device.id || !changes;
        self.granted.form.take_if(is_other);
        section(ui, palette);
        // Sans port, il n'y a rien à régler.
        let add = Button::text(details::GRANT, Look::Framed).expands(self.granted.form.is_some());
        let add = (changes && !device.interfaces.is_empty()).then_some((details::GRANT, add));
        if self.counted(ui, palette, (details::PORT_VLANS, list.all.len()), add) {
            self.turn_grant(see, device);
        }
        if let Some(form) = self.granted.form.take() {
            ui.add_space(4.0);
            self.grants(ui, see, (device, &list), form, asks);
            ui.add_space(ROWS);
        }
        if list.is_empty() {
            return nothing(ui, palette, details::NO_PORT_VLAN);
        }
        self.chips(ui, see, (&device.id, &list.all), asks);
        if let Some(text) = list.open_note() {
            ui.add_space(5.0);
            Note::new(Tone::Plain, text).show(ui, palette);
        }
    }

    fn turn_grant(&mut self, see: &See<'_>, device: &Device) {
        if self.granted.form.take_if(|form| form.is_empty()).is_some() {
            return;
        }
        self.granted.form.get_or_insert_with(|| Form {
            work: see.work,
            device: device.id.clone(),
            vlan: None,
            ports: String::new(),
            is_tagged: false,
            told: String::new(),
        });
        self.enters = Some(Enter::Press(details::GRANT_VLAN));
    }

    /// Chaque VLAN, l'un après l'autre : son numéro à sa couleur, son nom. Un clic montre ses ports. Un seul arrêt du clavier.
    fn chips(
        &mut self,
        ui: &mut Ui,
        see: &See<'_>,
        (device, all): (&ObjectId, &[PortVlan]),
        asks: &mut Vec<Ask>,
    ) {
        let own = (see.work, device.clone());
        let is_whole = self.granted.whole.as_ref() == Some(&own);
        let most = if is_whole {
            all.len()
        } else {
            all.len().min(details::MOST_PORT_VLANS)
        };
        let shown = all.get(..most).unwrap_or_default();
        self.granted.at = self.granted.at.min(most.saturating_sub(1));
        let builder = UiBuilder::new()
            .scope_id(Id::unique("VLAN des ports d'un équipement"))
            .accessibility_role(Role::List)
            .accessibility_label(details::PORT_VLANS);
        ui.scope_builder(builder, |ui| {
            let whole = ui.available_rect_before_wrap();
            let (mut at, stop) = (whole.min, self.granted.at);
            let mut goes = None;
            for (rank, one) in shown.iter().enumerate() {
                let chip = Chip::new(ui, see.palette, one, whole.width());
                if at.x > whole.left() && at.x + chip.width > whole.right() {
                    at = pos2(whole.left(), at.y + CHIP + GAP);
                }
                let rect = Rect::from_min_size(at, vec2(chip.width, CHIP));
                at.x = rect.right() + GAP;
                let response = option(ui, rect, chip_id(one.number), rank == stop);
                self.own.push(response.id);
                response.widget_info(|| WidgetInfo::labeled(Role::Button, true, one.spoken()));
                clip_node(ui, &response);
                chip.paint(ui, see.palette, rect, one, response.hovered());
                focus_ring(ui, &response, rect, see.palette);
                if let Some(forward) = steps(ui, &response) {
                    goes = if forward {
                        Some(rank + 1).filter(|next| *next < most)
                    } else {
                        rank.checked_sub(1)
                    };
                }
                if response.clicked() {
                    self.granted.at = rank;
                    self.goes_to(ui, Tab::Ports, asks);
                    self.ports.only((see.work, device.clone()), one.number);
                }
                response
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text(one.spoken());
            }
            if let Some((rank, next)) = goes.and_then(|rank| Some((rank, shown.get(rank)?))) {
                self.granted.at = rank;
                ui.memory_mut(|memory| memory.request_focus(chip_id(next.number)));
            }
            let all = Rect::from_min_max(whole.min, pos2(whole.right(), at.y + CHIP));
            ui.advance_cursor_after_rect(all);
            bound_to(ui, all.intersect(ui.clip_rect()));
        });
        let more = all.len() - most;
        if more == 0 {
            return;
        }
        ui.add_space(6.0);
        let (_, rect) = ui.allocate_space(vec2(ui.available_width(), SMALL_HEIGHT));
        let text = details::more_vlans(more);
        let spoken = format!("Montrer les {} VLAN", kyf_app::texts::count(all.len()));
        let id = Id::unique("Les autres VLAN des ports");
        let response = super::cable::link(ui, see.palette, rect, (id, &text, &spoken));
        self.own.push(id);
        if response.clicked() {
            self.granted.whole = Some(own);
            ui.ctx().request_repaint();
        }
    }

    /// Le formulaire : le VLAN, les ports, comment il y passe, et ce que cela change.
    fn grants(
        &mut self,
        ui: &mut Ui,
        see: &See<'_>,
        (device, list): (&Device, &PortsVlans),
        mut form: Form,
        asks: &mut Vec<Ask>,
    ) {
        let palette = see.palette;
        let under = ui.painter().add(Shape::Noop);
        let whole = ui.available_rect_before_wrap();
        let builder = UiBuilder::new()
            .max_rect(whole.shrink(FORM))
            .scope_id(Id::unique("Donner un VLAN à des ports"))
            .accessibility_role(Role::Group)
            .accessibility_label(details::GRANT);
        let mut child = ui.new_child(builder);
        let inner = &mut child;
        let before = self.enters.clone();
        label(inner, palette, details::GRANT_VLAN);
        inner.add_space(UNDER_LABEL);
        if self.picks(inner, see, list, &mut form) {
            asks.push(Ask::Vlans);
        }
        inner.add_space(ROWS);
        let ports_top = inner.cursor().top();
        label(inner, palette, details::GRANT_PORTS);
        inner.add_space(UNDER_LABEL);
        let id = form.id(details::GRANT_PORTS);
        let field = Field::new(id, details::GRANT_PORTS)
            .hint(details::GRANT_EXAMPLE)
            .font(letters(Face::Mono, TEXT))
            .most(details::GRANT_MOST);
        let mut text = std::mem::take(&mut form.ports);
        let goes = self.types(inner, palette, field, id, &mut text);
        form.ports = text;
        inner.add_space(ROWS);
        let what = (details::GRANT_HOW, form.id(details::GRANT_HOW));
        let chosen = Some(usize::from(form.is_tagged));
        let own = &mut self.own;
        if let Some(rank) = choice(inner, palette, what, &details::GRANT_WAYS, chosen, true, own) {
            form.is_tagged = rank == 1;
            inner.ctx().request_repaint();
        }

        let (grant, lacks) = weigh(see, device, &form);
        let is_wrong = grant.is_none() && lacks.1;
        let said = match &grant {
            Some(grant) => grant.effects.join(" "),
            None if is_wrong => lacks.0.clone(),
            None => String::new(),
        };
        if !said.is_empty() {
            inner.add_space(5.0);
            let tone = if is_wrong { Tone::Warning } else { Tone::Plain };
            Note::new(tone, said.clone()).show(inner, palette);
            inner
                .ctx()
                .accesskit_node_builder(id, |node| node.set_description(said.clone()));
        }
        announce(inner, "VLAN à donner", whole.min, &said);
        inner.add_space(ROWS);
        let (_, line) = inner.allocate_space(vec2(inner.available_width(), SMALL_HEIGHT));
        let add = Button::text(GRANT_NOW, Look::Primary).shows("Ajouter").small();
        let place = line.with_min_x(line.right() - add.needs(inner));
        let command = grant.as_ref().and_then(|grant| grant.command.clone());
        let why = if grant.is_some() { &said } else { &lacks.0 };
        let add = if command.is_some() {
            add
        } else {
            add.because(inner, why)
        };
        let cancel = Button::text(CANCEL, Look::Framed).small();
        let right = place.left() - BETWEEN;
        let left = Rect::from_x_y_ranges(right - cancel.needs(inner)..=right, line.y_range());
        let is_left = self.button(inner, palette, (CANCEL, cancel), left).clicked();
        let add = self.button(inner, palette, (GRANT_NOW, add), place);
        let goes = goes || add.clicked() && !is_repeated(inner);
        let end = child.min_rect().bottom() + FORM;
        let all = Rect::from_min_max(whole.min, pos2(whole.right(), end));
        let edge = Stroke::new(1.0, palette.border);
        ui.painter().set(
            under,
            Shape::rect_stroke(all, RADIUS_TOUCH, edge, StrokeKind::Inside),
        );
        bound_to(&child, all.intersect(ui.clip_rect()));
        ui.advance_cursor_after_rect(all);
        if before == Some(Enter::Press(details::GRANT_VLAN)) {
            // Tout le formulaire se voit dès qu'il s'ouvre.
            ui.scroll_to_rect(all.expand2(vec2(0.0, 6.0)), None);
        }
        // Tapés et validés dans la même image, les ports ne diraient leurs effets qu'une fois écrits : il faut les valider encore.
        let was_told = form.told == said;
        if !was_told {
            // Ce que cela change se voit avant de s'écrire : Entrée, dans le champ, suffit à le faire.
            if !said.is_empty() {
                ui.scroll_to_rect(all.with_min_y(ports_top).expand2(vec2(0.0, 6.0)), None);
            }
            form.told = said;
        }
        self.granted.form = Some(form);
        if is_left {
            self.fold_grant();
        } else if let (true, Some(command), Some(grant)) = (goes && was_told, command, grant) {
            asks.push(Ask::Grant(command, grant.done));
        }
    }

    /// Le choix du VLAN : ceux du schéma, puis ceux que disent ses ports sans qu'il les déclare. Vrai si l'on va aux VLAN du schéma.
    fn picks(&mut self, ui: &mut Ui, see: &See<'_>, list: &PortsVlans, form: &mut Form) -> bool {
        let palette = see.palette;
        let mut all: BTreeMap<VlanId, String> = BTreeMap::new();
        for vlan in see.session.document().vlans() {
            all.entry(vlan.number).or_insert_with(|| {
                let name = one_line(&vlan.name);
                format!("{} {name}", vlan.number).trim_end().to_owned()
            });
        }
        for one in &list.all {
            all.entry(one.number)
                .or_insert_with(|| format!("{} (pas déclaré)", one.number));
        }
        // Retiré du schéma entre-temps.
        form.vlan.take_if(|vlan| !all.contains_key(vlan));
        let shown = form.vlan.and_then(|vlan| all.get(&vlan));
        let shown = shown.map_or("Choisir…", |text| &**text);
        let name = format!("{} : {shown}", details::GRANT_VLAN);
        let (_, rect) = ui.allocate_space(vec2(ui.available_width(), SMALL_HEIGHT));
        let button = Button::text(&name, Look::Framed)
            .shows(shown)
            .soft(form.vlan.is_none())
            .opens_list()
            .small()
            .width(rect.width());
        let button = self.button(ui, palette, (details::GRANT_VLAN, button), rect);
        let all: Vec<(VlanId, String)> = all.into_iter().collect();
        let wide = MENU.max(rect.width() - 8.0);
        let (mut picked, mut goes) = (None, false);
        crate::bar::drop_down(&button, palette, details::GRANT_VLAN, |ui| {
            scroll_aside(ui, palette);
            let most = LINE * all.len().min(SEEN) as f32;
            ScrollArea::vertical()
                .max_height(most)
                .min_scrolled_height(most)
                .show_rows(ui, LINE, all.len(), |ui, range| {
                    for (vlan, text) in all.get(range).into_iter().flatten() {
                        let is_on = form.vlan == Some(*vlan);
                        let line = Line::new(Role::MenuItemRadio, text, wide).on(is_on).aside();
                        if line.show(ui, palette).clicked() {
                            picked = Some(*vlan);
                        }
                    }
                });
            // Le VLAN voulu n'est peut-être pas encore déclaré.
            goes = Line::new(Role::MenuItem, details::OPEN_VLANS, wide)
                .show(ui, palette)
                .clicked();
        });
        if let Some(vlan) = picked {
            form.vlan = Some(vlan);
            self.enters = Some(Enter::At(form.id(details::GRANT_PORTS)));
            ui.ctx().request_repaint();
        }
        goes
    }
}

/// Ce que ferait le formulaire, ou ce qui lui manque, et si cela se dit en toutes lettres.
fn weigh(see: &See<'_>, device: &Device, form: &Form) -> (Option<Grant>, (String, bool)) {
    let ports = match details::read_ports(device, &form.ports) {
        Ok(ports) => ports,
        Err(why) => {
            let is_said = why != PortsError::Empty;
            let no_vlan = !is_said && form.vlan.is_none();
            let why = if no_vlan {
                details::GRANT_NO_VLAN.to_owned()
            } else {
                why.to_string()
            };
            return (None, (why, is_said));
        }
    };
    let Some(vlan) = form.vlan else {
        return (None, (details::GRANT_NO_VLAN.to_owned(), false));
    };
    let document = see.session.document();
    let grant = details::grant(document, device, &ports, vlan, form.is_tagged);
    (Some(grant), (String::new(), false))
}

/// Un VLAN, mis en page.
pub(super) struct Chip {
    number: Arc<egui::Galley>,
    name: Arc<egui::Galley>,
    /// Jusqu'où va ce qui est écrit, et toute la pastille.
    pub(super) written: f32,
    width: f32,
}

impl Chip {
    pub(super) fn new(ui: &Ui, palette: &Palette, one: &PortVlan, most: f32) -> Self {
        let number = one.number.to_string();
        let font = letters(Face::Mono, SMALL);
        let number = ui.painter().layout_no_wrap(number, font, palette.ink);
        let before = PAD + number.size().x + 2.0 * NUMBER_PAD;
        let mut job = LayoutJob::simple_singleline(one.shown_name().to_owned(), regular(SMALL), palette.ink);
        job.wrap = TextWrapping::truncate_at_width(most - before - 2.0 * AFTER);
        let name = ui.painter().layout_job(job);
        let has_name = !one.shown_name().is_empty();
        let (after, end) = if has_name {
            (AFTER + name.size().x, AFTER)
        } else {
            (0.0, PAD)
        };
        Self {
            written: before + after,
            width: (before + after + end).ceil(),
            number,
            name,
        }
    }

    /// Vrai si le nom n'a pas sa place.
    pub(super) fn is_cut(&self) -> bool {
        self.name.elided
    }

    pub(super) fn paint(self, ui: &Ui, palette: &Palette, rect: Rect, one: &PortVlan, is_lit: bool) {
        if is_lit {
            palette.hover(ui.painter(), rect);
        }
        let edge = Stroke::new(1.0, palette.border);
        if one.name.is_some() {
            ui.painter()
                .rect_stroke(rect, RADIUS_TOUCH, edge, StrokeKind::Inside);
        } else {
            // Pas déclaré : en tirets.
            let own = rect.shrink(0.5);
            let round = [
                own.left_top(),
                own.right_top(),
                own.right_bottom(),
                own.left_bottom(),
                own.left_top(),
            ];
            ui.painter().extend(Shape::dashed_line(&round, edge, 4.0, 3.0));
        }
        let size = vec2(self.number.size().x + 2.0 * NUMBER_PAD, 18.0);
        let corner = pos2(rect.left() + PAD, rect.center().y - size.y / 2.0);
        let mark = Rect::from_min_size(corner, size);
        let (fill, line) = match one.shade {
            Some(shade) => (
                theme::tint(palette.scene, shade),
                theme::color(palette.scene, shade),
            ),
            None => (Color32::TRANSPARENT, palette.second),
        };
        ui.painter()
            .rect(mark, 1, fill, Stroke::new(1.0, line), StrokeKind::Inside);
        let at = mark.center() - self.number.size() / 2.0;
        ui.painter().galley(at, self.number, palette.ink);
        let at = pos2(mark.right() + AFTER, rect.center().y - self.name.size().y / 2.0);
        ui.painter().galley(at, self.name, palette.ink);
    }
}
