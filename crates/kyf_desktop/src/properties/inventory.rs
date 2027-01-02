//! Ce que l'on note d'un équipement (planche 2N) : sa description, son statut et sa criticité dans « Général », puis l'onglet
//! « Inventaire ». Plusieurs équipements choisis se règlent ensemble, d'un seul pas.

use super::addresses::title;
use super::panel::{BODY_PAD, ROWS, Row, See, UNDER_LABEL};
use super::pieces::{Note, Tone, label};
use super::{Ask, Enter, Entry, Properties, Typed, entry_id};
use crate::bar::{drop_down, menu_frame};
use crate::canvas::signs;
use crate::theme::{SMALL, TEXT, regular};
use crate::widgets::{
    Button, Field, Glyph, Line, Look, SMALL_HEIGHT, announce, bound, clip_node, enter_field, focus_ring,
};
use eframe::egui::{
    self, Id, Key, Modifiers, Order, Rect, Response, Sense, Stroke, Ui, UiBuilder, Vec2, WidgetInfo,
    accesskit::Role, pos2, vec2,
};
use kyf_app::Command;
use kyf_app::details::{self, Detail, DeviceText, Known, Together};
use kyf_app::files::Work;
use kyf_app::model::{ObjectId, Status};
use kyf_app::plan::Version;
use std::collections::HashMap;
use std::sync::Arc;

/// Entre deux champs côte à côte, et la part du premier pour le statut et la criticité.
const BETWEEN: f32 = 8.0;
const STATUS_SHARE: f32 = 1.25 / 2.25;
/// De part et d'autre du filet entre deux groupes.
const AROUND_RULE: f32 = 11.0;
/// La description, au moins et au plus. Plus longue, elle défile dans son champ : le statut reste sous la main.
const DESCRIPTION: std::ops::RangeInclusive<f32> = 64.0..=166.0;
/// Un signe dans une liste ou un champ : où est son milieu, et où commence le nom.
const SIGN: (f32, f32) = (19.0, 34.0);
/// La largeur des listes, puis ce que la coche y prend avant le signe.
const STATUS_MENU: f32 = 230.0;
const CRITICALITY_MENU: f32 = 190.0;
const TICK: f32 = 24.0;
/// Les valeurs proposées : leur largeur au moins, une ligne, et entre leur liste et le champ.
const LIST_NAME: &str = "Valeurs déjà écrites";
const LIST: f32 = 194.0;
const LINE: f32 = 30.0;
const LIST_GAP: f32 = 3.0;
/// Le cadre de cette liste, des deux côtés, et ce qu'elle laisse au bord de la fenêtre.
const LIST_FRAME: f32 = 10.0;
const LIST_EDGE: f32 = 4.0;

/// Ce que l'onglet garde d'une image à l'autre.
#[derive(Default)]
pub(super) struct Inventory {
    /// Les phrases posées à l'image d'avant.
    pub(super) notes: HashMap<Entry, Vec<Note>>,
    /// L'équipement dont elles parlent.
    noted: Option<(Work, ObjectId)>,
    numbers: Option<Numbers>,
    shared: Option<(Work, Arc<[ObjectId]>, Version, Together)>,
    pub(super) list: Option<Proposals>,
    /// La place du bouton qui vide le champ qui a le clavier.
    empty: Option<Rect>,
    /// Échap vient de refermer la liste de ce champ : il garde le clavier, et ce qui y est tapé.
    back: Option<Entry>,
}

/// Les numéros que d'autres ont aussi, relus quand le schéma change.
struct Numbers {
    key: (Work, ObjectId, Version),
    all: HashMap<DeviceText, Note>,
}

/// Les valeurs proposées sous le champ qui a le clavier. Celle que l'on y choisit s'écrit aussitôt dans le champ : ce qui se garde est
/// toujours ce qui s'y lit.
pub(super) struct Proposals {
    field: Entry,
    known: Vec<Known>,
    /// Ce qui est tapé.
    typed: String,
    chosen: Option<usize>,
    /// Sa place, une fois posée.
    rect: Option<Rect>,
}

/// Un champ, et l'équipement dont il montre la valeur.
struct Spot<'a> {
    device: &'a ObjectId,
    /// Ceux qu'il règle, s'ils sont plusieurs.
    devices: Option<&'a Arc<[ObjectId]>>,
    text: DeviceText,
    value: &'a str,
    hint: &'a str,
}

/// Un choix : son nom, ce qui est retenu, et sa liste.
struct Pick<'a> {
    name: &'a str,
    /// Ce qui se lit, et son signe.
    shown: &'a str,
    sign: Option<Status>,
    /// Ceux que l'on règle diffèrent.
    differs: bool,
    menu: f32,
    lines: Vec<(&'a str, Option<Status>, bool)>,
}

impl Inventory {
    /// Referme la liste. Faux si elle ne se voyait pas.
    pub(super) fn close(&mut self) -> bool {
        let list = self.list.take().filter(|list| list.rect.is_some());
        self.back = list.map(|list| list.field);
        self.back.is_some()
    }

    /// Vrai si Échap vient de refermer la liste de ce champ.
    pub(super) fn takes_back(&mut self, field: &Entry) -> bool {
        self.back.take_if(|back| back == field).is_some()
    }

    /// Ce champ n'a plus le clavier : sa liste se ferme.
    pub(super) fn leaves(&mut self, field: &Entry) {
        self.list.take_if(|list| list.field == *field);
    }

    /// Où sont la liste du champ qui a le clavier, et son « Vider pour les 3 ».
    pub(super) fn places(&self) -> [Option<Rect>; 2] {
        [self.list.as_ref().and_then(|list| list.rect), self.empty]
    }

    /// Le champ est quitté : ni l'un ni l'autre n'est plus à lui.
    pub(super) fn forget_places(&mut self) {
        (self.list, self.empty) = (None, None);
    }

    /// Vrai si le pointeur est sur l'un des deux.
    pub(super) fn is_under(&self, ui: &Ui) -> bool {
        let Some(at) = ui.input(|input| input.pointer.latest_pos()) else {
            return false;
        };
        self.places().iter().flatten().any(|place| place.contains(at))
    }
}

impl Proposals {
    fn found(&self) -> Vec<&Known> {
        if self.field.is_voice() {
            return details::proposed_voices(&self.known, &self.typed);
        }
        details::proposed(&self.known, &self.typed)
    }

    /// Ce qu'en dit le lecteur d'écran.
    fn said(&self, found: usize, chosen: Option<&Known>) -> String {
        if self.field.is_voice() {
            details::voices_said(found, chosen)
        } else {
            details::proposals_said(found, chosen)
        }
    }
}

/// Un morceau de la ligne, au même nom quoi qu'il y ait avant.
fn part(ui: &mut Ui, place: Rect, name: impl std::hash::Hash + std::fmt::Debug) -> Ui {
    let mut part = ui.new_child(UiBuilder::new().max_rect(place).scope_id(Id::unique(name)));
    part.spacing_mut().item_spacing = Vec2::ZERO;
    part
}

/// Deux places côte à côte sous ce qui est déjà posé. `share` : ce que prend la première.
fn halves(ui: &Ui, share: f32) -> [Rect; 2] {
    let whole = ui.available_rect_before_wrap();
    let middle = (whole.left() + (whole.width() - BETWEEN) * share).round();
    [whole.with_max_x(middle), whole.with_min_x(middle + BETWEEN)]
}

/// Un filet entre deux groupes, sur toute la largeur du tiroir.
fn divide(ui: &mut Ui, see: &See<'_>) {
    ui.add_space(AROUND_RULE);
    let (rule, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    let across = rule.expand2(vec2(BODY_PAD.x, 0.0));
    let line = Stroke::new(1.0, see.palette.rule);
    ui.painter().hline(across.x_range(), rule.center().y, line);
    ui.add_space(AROUND_RULE);
}

impl Properties {
    /// Dans « Général » : la description, le statut et la criticité.
    pub(super) fn noted(&mut self, ui: &mut Ui, see: &See<'_>, device: &ObjectId, asks: &mut Vec<Ask>) {
        let Some(own) = see.session.document().device(device) else {
            return;
        };
        let value = details::text_of(own, DeviceText::Description);
        self.text(ui, see, device, (DeviceText::Description, &value), asks);
        ui.add_space(ROWS);
        let status = Some(details::status_of(own));
        let criticality = Some(details::criticality_of(own));
        let only = std::slice::from_ref(device);
        self.state(ui, see, only, (status, criticality), asks);
    }

    /// L'onglet « Inventaire ».
    pub(super) fn inventory(&mut self, ui: &mut Ui, see: &See<'_>, device: &ObjectId, asks: &mut Vec<Ask>) {
        use DeviceText::{AssetTag, Model, Rack, RackUnit, Room, Serial, Site, Vendor, Warranty};
        let Some(own) = see.session.document().device(device) else {
            return;
        };
        self.number(see, device);
        let value = |text| (text, details::text_of(own, text));
        for (rank, row) in [[Vendor, Model], [Site, Room], [Rack, RackUnit]]
            .into_iter()
            .enumerate()
        {
            if rank == 1 {
                for text in [Serial, AssetTag] {
                    ui.add_space(ROWS);
                    let (text, value) = value(text);
                    self.text(ui, see, device, (text, &value), asks);
                }
                divide(ui, see);
                title(ui, see.palette, details::PLACE);
            }
            if rank > 0 {
                ui.add_space(ROWS);
            }
            let (name, places) = (row[0], halves(ui, 0.5));
            self.beside(
                ui,
                (&format!("{name:?}"), places),
                row.map(value),
                |this, ui, (text, value)| {
                    this.text(ui, see, device, (text, &value), asks);
                },
            );
        }
        divide(ui, see);
        let (text, value) = value(Warranty);
        self.text(ui, see, device, (text, &value), asks);
    }

    /// Plusieurs équipements : ce qu'ils peuvent avoir en commun.
    pub(super) fn together(&mut self, ui: &mut Ui, see: &See<'_>, devices: &[ObjectId], asks: &mut Vec<Ask>) {
        let Some(first) = devices.first() else { return };
        let version = see.session.version();
        let is_known = self
            .inventory
            .shared
            .as_ref()
            .is_some_and(|(work, own, seen, _)| *work == see.work && **own == *devices && *seen == version);
        if !is_known {
            let found = details::together(see.session.document(), devices);
            self.inventory.shared = Some((see.work, devices.into(), version, found));
        }
        let Some((_, all, _, found)) = self.inventory.shared.clone() else {
            return;
        };
        if see.session.changes() {
            Note::new(Tone::Plain, details::for_all(devices.len())).show(ui, see.palette);
            ui.add_space(ROWS);
        }
        self.state(ui, see, devices, (found.status, found.criticality), asks);
        ui.add_space(ROWS);
        let [vendor, site, room, rack] = &found.texts;
        let changes = see.session.changes();
        let mut show =
            |this: &mut Self, ui: &mut Ui, (text, (common, _)): (DeviceText, &(Option<String>, _))| {
                let spot = Spot {
                    device: first,
                    devices: Some(&all),
                    text,
                    value: common.as_deref().unwrap_or_default(),
                    hint: match common {
                        None => details::DIFFERENT,
                        Some(_) => details::hint(text, changes),
                    },
                };
                this.field(ui, see, spot, Vec::new(), asks);
            };
        let notes = |ui: &mut Ui, notes: [&Option<String>; 2]| {
            for note in notes.into_iter().flatten() {
                ui.add_space(ROWS - 2.0);
                Note::new(Tone::Plain, note.clone()).show(ui, see.palette);
            }
        };
        show(self, ui, (DeviceText::Vendor, vendor));
        notes(ui, [&vendor.1, &None]);
        divide(ui, see);
        title(ui, see.palette, details::PLACE);
        ui.add_space(ROWS);
        let row = [(DeviceText::Site, site), (DeviceText::Room, room)];
        let places = halves(ui, 0.5);
        self.beside(ui, (details::PLACE, places), row, &mut show);
        notes(ui, [&site.1, &room.1]);
        ui.add_space(ROWS);
        let [left, _] = halves(ui, 0.5);
        let mut half = part(ui, left, "Baie de plusieurs équipements");
        show(self, &mut half, (DeviceText::Rack, rack));
        ui.advance_cursor_after_rect(half.min_rect());
        notes(ui, [&rack.1, &None]);
        divide(ui, see);
        Note::new(Tone::Plain, details::ONE_BY_ONE.to_owned()).show(ui, see.palette);
    }

    /// Deux champs côte à côte. Le suivant se pose sous le plus haut.
    fn beside<T>(
        &mut self,
        ui: &mut Ui,
        (name, places): (&str, [Rect; 2]),
        own: [T; 2],
        mut show: impl FnMut(&mut Self, &mut Ui, T),
    ) {
        let mut used: Option<Rect> = None;
        for (rank, (place, own)) in places.into_iter().zip(own).enumerate() {
            let mut half = part(ui, place, ("Deux champs", name, rank));
            show(self, &mut half, own);
            let own = half.min_rect();
            used = Some(used.map_or(own, |used| used.union(own)));
        }
        if let Some(used) = used {
            ui.advance_cursor_after_rect(used);
        }
    }

    /// Le statut et la criticité. `None` : ceux que l'on règle diffèrent.
    fn state(
        &mut self,
        ui: &mut Ui,
        see: &See<'_>,
        devices: &[ObjectId],
        (status, criticality): (Option<Status>, Option<Option<kyf_app::model::Criticality>>),
        asks: &mut Vec<Ask>,
    ) {
        let statuses = details::STATUSES.iter();
        let criticalities = details::CRITICALITIES.iter();
        let picks = [
            Pick {
                name: details::STATUS,
                shown: status.map_or(details::DIFFERENT, details::status_name),
                sign: status,
                differs: status.is_none(),
                menu: STATUS_MENU,
                lines: statuses
                    .map(|(own, name)| (*name, Some(*own), status == Some(*own)))
                    .collect(),
            },
            Pick {
                name: details::CRITICALITY,
                shown: criticality.map_or(details::DIFFERENT, details::criticality_name),
                sign: None,
                differs: criticality.is_none(),
                menu: CRITICALITY_MENU,
                lines: criticalities
                    .map(|(own, name)| (*name, None, criticality == Some(*own)))
                    .collect(),
            },
        ];
        let mut asked = None;
        let places = halves(ui, STATUS_SHARE);
        self.beside(ui, (details::STATUS, places), picks, |this, ui, pick| {
            let name = pick.name;
            if let Some(rank) = this.pick(ui, see, &pick) {
                asked = if name == details::STATUS {
                    details::STATUSES.get(rank).map(|(own, _)| Detail::Status(*own))
                } else {
                    let own = details::CRITICALITIES.get(rank);
                    own.map(|(own, _)| Detail::Criticality(*own))
                };
            }
        });
        asks.extend(asked.map(|detail| {
            let objects = devices.to_vec();
            Ask::Play(Command::SetDetail { objects, detail })
        }));
    }

    /// L'état d'une relation. Rend celui que l'on vient d'y prendre.
    pub(super) fn status(&mut self, ui: &mut Ui, see: &See<'_>, own: Status) -> Option<Status> {
        let all = details::STATUSES.iter();
        let pick = Pick {
            name: details::STATUS,
            shown: details::status_name(own),
            sign: Some(own),
            differs: false,
            menu: STATUS_MENU,
            lines: all.map(|(one, name)| (*name, Some(*one), own == *one)).collect(),
        };
        let rank = self.pick(ui, see, &pick)?;
        details::STATUSES.get(rank).map(|(one, _)| *one)
    }

    /// Un choix, sous son libellé. Rend le rang de ce que l'on vient d'y prendre. En lecture seule, c'est un champ : il se copie.
    fn pick(&mut self, ui: &mut Ui, see: &See<'_>, pick: &Pick<'_>) -> Option<usize> {
        let palette = see.palette;
        label(ui, palette, pick.name);
        ui.add_space(UNDER_LABEL);
        let (_, rect) = ui.allocate_space(vec2(ui.available_width(), SMALL_HEIGHT));
        let sign = |ui: &Ui, rect: Rect| {
            if let Some(sign) = pick.sign {
                let at = pos2(rect.left() + SIGN.0, rect.center().y);
                signs::paint(ui.painter(), palette, palette.ink, at, sign);
            }
        };
        let indent = pick.sign.map_or(0.0, |_| SIGN.1 - 10.0);
        if !see.session.changes() {
            let id = Id::unique(("Choix en lecture seule", see.work, pick.name));
            self.own.push(id);
            let field = Field::new(id, pick.name).room(indent + 8.0, 8.0);
            let response = field.read(ui, palette, rect, pick.shown);
            clip_node(ui, &response);
            sign(ui, rect);
            return None;
        }
        let name = format!("{} : {}", pick.name, pick.shown);
        let mut child = part(ui, rect, ("Choix d'un équipement", see.work, pick.name));
        let button = Button::text(&name, Look::Framed)
            .shows(pick.shown)
            .soft(pick.differs)
            .indent(indent)
            .opens_list()
            .small()
            .width(rect.width());
        let button = button.show(&mut child, palette);
        clip_node(ui, &button);
        sign(ui, rect);
        self.own.push(button.id);
        if self.enters == Some(Enter::First) && !ui.is_sizing_pass() {
            self.enters = None;
            button.request_focus();
        }
        if button.gained_focus() {
            button.scroll_to_me(None);
        }
        let mut picked = None;
        drop_down(&button, palette, pick.name, |ui| {
            for (rank, (text, status, is_on)) in pick.lines.iter().enumerate() {
                let width = pick.menu.max(rect.width() - LIST_FRAME);
                let indent = TICK + status.map_or(0.0, |_| SIGN.1 - 10.0);
                let line = Line::new(Role::MenuItemRadio, text, width).indent(indent);
                let line = line.on(*is_on).show(ui, palette);
                let middle = line.rect.center().y;
                if *is_on {
                    let at = pos2(line.rect.left() + 18.0, middle);
                    Glyph::Check.paint_in(ui.painter(), at, 14.0, palette.on_active);
                }
                if let Some(status) = status {
                    let at = pos2(line.rect.left() + TICK + SIGN.0, middle);
                    let ink = if *is_on { palette.on_active } else { palette.ink };
                    signs::paint(ui.painter(), palette, ink, at, *status);
                }
                if line.clicked() && !is_on {
                    picked = Some(rank);
                }
            }
        });
        picked
    }

    /// Un texte d'un seul équipement, avec ce qui étonne.
    fn text(
        &mut self,
        ui: &mut Ui,
        see: &See<'_>,
        device: &ObjectId,
        (text, value): (DeviceText, &str),
        asks: &mut Vec<Ask>,
    ) {
        let mut notes = Vec::new();
        if let Some(numbers) = &self.inventory.numbers {
            notes.extend(numbers.all.get(&text).cloned());
        }
        if text == DeviceText::Warranty
            && let Some(said) = crate::open::today().and_then(|today| details::ended(value, today))
        {
            notes.push(Note::new(Tone::Warning, said));
        }
        let spot = Spot {
            device,
            devices: None,
            text,
            value,
            hint: details::hint(text, see.session.changes()),
        };
        self.field(ui, see, spot, notes, asks);
    }

    /// Relit qui d'autre a les mêmes numéros, si le schéma a changé. Les phrases d'un autre équipement s'oublient.
    fn number(&mut self, see: &See<'_>, device: &ObjectId) {
        let key = (see.work, device.clone(), see.session.version());
        if self.inventory.numbers.as_ref().is_some_and(|own| own.key == key) {
            return;
        }
        let noted = Some((see.work, device.clone()));
        if self.inventory.noted != noted {
            self.inventory.noted = noted;
            self.inventory.notes.clear();
        }
        let all = [DeviceText::Serial, DeviceText::AssetTag]
            .into_iter()
            .filter_map(|text| {
                let (first, parts) = details::also_numbered(see.session.document(), device, text)?;
                let note = Note {
                    tone: Tone::Warning,
                    parts,
                    to: Some(first),
                };
                Some((text, note))
            });
        self.inventory.numbers = Some(Numbers {
            key,
            all: all.collect(),
        });
    }

    /// Un champ, son libellé, ses phrases, et ce qu'il propose.
    fn field(&mut self, ui: &mut Ui, see: &See<'_>, spot: Spot<'_>, notes: Vec<Note>, asks: &mut Vec<Ask>) {
        let text = spot.text;
        let (field, devices) = match spot.devices {
            None => (Entry::Detail(text), std::slice::from_ref(spot.device)),
            Some(all) => (Entry::Details(text, Arc::clone(all)), &**all),
        };
        let id = entry_id(see.work, spot.device, &field);
        if self.inventory.takes_back(&field) {
            // egui le lui a retiré avec Échap.
            let typed = self.typed_in(&field).unwrap_or(spot.value).to_owned();
            enter_field(ui, id, &typed, false);
        }
        let has_keyboard = ui.memory(|memory| memory.has_focus(id));
        let proposes = details::proposes(text) && see.session.changes();
        if proposes && has_keyboard {
            self.walk(ui, see, id, &field, devices);
        }
        let typed = self.typed_in(&field).map(str::to_owned);
        let from = ui.cursor().top();
        label(ui, see.palette, field.label());
        // Un champ qui dit « Différents » a de quoi se vider aussi.
        let is_filled = !spot.value.is_empty() || spot.hint == details::DIFFERENT;
        let empty = (spot.devices.is_some() && is_filled && see.session.changes())
            .then(|| self.empties(ui, see, &field, (from, devices), asks))
            .flatten();
        if has_keyboard {
            self.inventory.empty = empty;
        }
        ui.add_space(UNDER_LABEL);
        let height = if text.is_long() {
            let shown = typed.as_deref().unwrap_or(spot.value);
            Field::height(ui, shown, ui.available_width(), DESCRIPTION)
        } else {
            SMALL_HEIGHT
        };
        let (_, rect) = ui.allocate_space(vec2(ui.available_width(), height));
        let row = Row {
            device: spot.device,
            name: field.label(),
            value: spot.value,
            hint: spot.hint,
            font: regular(TEXT),
            field: field.clone(),
        };
        let arrives = matches!(&self.enters, Some(Enter::Own(own)) if *own == field);
        let (response, notes) = self.input(ui, see, &row, rect, notes, asks);
        let is_refused = notes.iter().any(|note| note.tone == Tone::Alert);
        self.explain(ui, see.palette, &response, notes, asks);
        if arrives || is_refused && response.gained_focus() || response.changed() {
            // Le champ et ce qui lui est reproché se voient ensemble.
            let whole = rect
                .with_min_y(from)
                .with_max_y(ui.min_rect().bottom().max(rect.bottom()));
            ui.scroll_to_rect(whole, None);
        }
        if !proposes {
            return;
        }
        if response.changed() {
            self.propose(see, &field, devices);
        }
        if response.has_focus() {
            self.proposals(ui, see, spot.device, &field, (&response, rect), asks);
        } else {
            self.inventory.leaves(&field);
        }
    }

    /// « Vider pour les 3 », au bout du libellé qui commence à cette hauteur : laisser le champ vide n'efface rien. Le clavier va au champ.
    fn empties(
        &mut self,
        ui: &Ui,
        see: &See<'_>,
        field: &Entry,
        (top, devices): (f32, &[ObjectId]),
        asks: &mut Vec<Ask>,
    ) -> Option<Rect> {
        let Entry::Details(text, _) = field else {
            return None;
        };
        let (name, ink) = (details::empty_all(devices.len()), see.palette.ink);
        let galley = ui.painter().layout_no_wrap(name.clone(), regular(SMALL), ink);
        let right = ui.max_rect().right();
        let place = Rect::from_min_size(pos2(right - galley.size().x.ceil(), top), galley.size());
        let id = Id::unique(("Vider pour tous", see.work, *text));
        // Une cible assez haute pour le doigt, sans prendre sur le champ.
        let response = ui.interact(place.expand2(vec2(3.0, UNDER_LABEL + 1.0)), id, Sense::click());
        let spoken = format!("{name} : {}", field.label());
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &spoken));
        clip_node(ui, &response);
        self.own.push(id);
        ui.painter().galley(place.min, galley, ink);
        let line = Stroke::new(1.0, ink);
        ui.painter().hline(place.x_range(), place.bottom() - 1.0, line);
        focus_ring(ui, &response, place.expand2(vec2(3.0, 0.0)), see.palette);
        let target = response.interact_rect;
        if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            // Ce que l'on tapait s'efface avec le reste, sans s'écrire d'abord : un seul pas.
            self.active.take_if(|active| active.typed.field == *field);
            self.enters = Some(Enter::Own(field.clone()));
            asks.push(Ask::Play(Command::SetDetail {
                objects: devices.to_vec(),
                detail: Detail::Text(*text, String::new()),
            }));
        }
        Some(target)
    }

    /// Ce qui est tapé dans ce champ, s'il a le clavier.
    fn typed_in(&self, field: &Entry) -> Option<&str> {
        let active = self.active.as_ref().filter(|active| active.typed.field == *field);
        active.map(|active| &*active.typed.text)
    }

    /// Ouvre la liste sous ce champ, pour ce qui y est tapé.
    pub(super) fn propose(&mut self, see: &See<'_>, field: &Entry, devices: &[ObjectId]) {
        let all = || match field {
            Entry::Detail(text) | Entry::Details(text, _) => {
                details::known(see.session.document(), *text, devices)
            }
            _ => details::voices(see.session.document()),
        };
        let typed = self.typed_in(field).unwrap_or_default().to_owned();
        let before = self.inventory.list.take_if(|list| list.field == *field);
        let known = before.map_or_else(all, |list| list.known);
        self.inventory.list = Some(Proposals {
            field: field.clone(),
            known,
            typed,
            chosen: None,
            rect: None,
        });
    }

    /// Les flèches du haut et du bas : la valeur suivante s'écrit dans le champ. Au bout, ce qui était tapé revient.
    pub(super) fn walk(&mut self, ui: &Ui, see: &See<'_>, id: Id, field: &Entry, devices: &[ObjectId]) {
        let (down, up) = ui.input_mut(|input| {
            (
                input.consume_key(Modifiers::NONE, Key::ArrowDown),
                input.consume_key(Modifiers::NONE, Key::ArrowUp),
            )
        });
        if down == up {
            return;
        }
        if self
            .inventory
            .list
            .as_ref()
            .is_none_or(|list| list.field != *field)
        {
            self.propose(see, field, devices);
            let is_intact = self.active.as_ref().is_some_and(|active| active.is_intact());
            if let Some(list) = self.inventory.list.as_mut().filter(|_| is_intact) {
                // Rien n'est tapé : tout se propose, et pas seulement ce qui ressemble à la valeur d'avant.
                list.typed.clear();
            }
        }
        let value = self.active.as_ref().map(|active| active.value.clone());
        let Some(list) = self.inventory.list.as_mut() else {
            return;
        };
        let found = list.found();
        let last = found.len().checked_sub(1);
        let chosen = match (list.chosen, down) {
            (None, true) => last.map(|_| 0),
            (None, false) => last,
            (Some(rank), true) => Some(rank + 1).filter(|rank| last.is_some_and(|last| *rank <= last)),
            (Some(rank), false) => rank.checked_sub(1),
        };
        let text = match chosen.and_then(|rank| found.get(rank)) {
            Some(known) => known.value.clone(),
            None if list.typed.is_empty() => value.unwrap_or_default(),
            None => list.typed.clone(),
        };
        list.chosen = chosen;
        if let Some(active) = &mut self.active {
            active.typed.text.clone_from(&text);
            active.refusal = None;
        }
        enter_field(ui, id, &text, false);
    }

    /// La liste, sous le champ ou au-dessus. Un clic prend la valeur, et l'écrit.
    pub(super) fn proposals(
        &mut self,
        ui: &Ui,
        see: &See<'_>,
        device: &ObjectId,
        field: &Entry,
        (response, rect): (&Response, Rect),
        asks: &mut Vec<Ask>,
    ) {
        let Some(mut list) = self.inventory.list.take_if(|list| list.field == *field) else {
            return;
        };
        let found = list.found();
        let chosen = list.chosen.and_then(|rank| found.get(rank)).copied();
        let said = list.said(found.len(), chosen);
        announce(ui, "valeurs proposées", rect.min, &said);
        if found.is_empty() {
            list.rect = None;
            self.inventory.list = Some(list);
            return;
        }
        let window = ui.ctx().content_rect().shrink(LIST_EDGE);
        let size = vec2(rect.width().max(LIST), LINE * found.len() as f32 + LIST_FRAME);
        let left = rect.left().min(rect.right().max(window.right()) - size.x);
        let left = left.min(window.right() - size.x).max(window.left());
        let below = rect.bottom() + LIST_GAP;
        let top = if below + size.y <= window.bottom() {
            below
        } else {
            (rect.top() - LIST_GAP - size.y).max(window.top())
        };
        let mut taken = None;
        let area = egui::Area::new(Id::unique(LIST_NAME))
            .accessible_name(LIST_NAME)
            .role(Role::ListBox)
            .order(Order::Foreground)
            .fixed_pos(pos2(left, top))
            .constrain(false)
            .fade_in(false)
            .show(ui.ctx(), |ui| {
                menu_frame(see.palette).show(ui, |ui| {
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    for (rank, known) in found.iter().enumerate() {
                        let is_on = list.chosen == Some(rank);
                        let line = Line::new(Role::ListBoxOption, &known.name, size.x - LIST_FRAME);
                        let line = line.note(&known.times).on(is_on).show(ui, see.palette);
                        if is_on {
                            ui.ctx().accesskit_node_builder(response.id, |node| {
                                node.set_active_descendant(line.id.accesskit_id());
                            });
                        }
                        if line.clicked() {
                            taken = Some(known.value.clone());
                        }
                    }
                    bound(ui);
                });
            });
        let place = area.response.rect;
        if list.rect.is_none() {
            ui.ctx().request_repaint();
        }
        if let Some(text) = taken {
            if field.is_shared() {
                // Il attend « Régler », comme ce qui se tape.
                if let Some(active) = &mut self.active {
                    (active.typed.text, active.refusal) = (text, None);
                }
                self.enters = Some(Enter::Own(field.clone()));
                ui.ctx().request_repaint();
                return;
            }
            // Le clavier reste dans le champ : on peut continuer avec Tab.
            self.active = None;
            self.enters = Some(Enter::Own(field.clone()));
            asks.push(Ask::Write(Typed {
                work: see.work,
                device: device.clone(),
                field: field.clone(),
                text,
            }));
            return;
        }
        list.rect = Some(place);
        self.inventory.list = Some(list);
    }
}
