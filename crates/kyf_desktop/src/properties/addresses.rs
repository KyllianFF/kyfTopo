//! L'onglet Réseau (planche 2G) : l'adresse de gestion, puis celles des ports, et la liste qui en ajoute une.
//!
//! Seuls les ports qui ont une adresse ont une rangée. Celle d'un port qui n'en a pas ne dure que tant qu'elle a le clavier : quittée
//! vide, elle s'en va sans laisser de pas à annuler.

use super::panel::{ROWS, Row, See};
use super::pieces::{Note, Tone};
use super::{Ask, Enter, Entry, Properties, entry_id};
use crate::bar::menu_frame;
use crate::theme::{Palette, TEXT, regular, strong, written as letters};
use crate::widgets::{
    Button, Field, Glyph, Line, Look, MOST_SEARCHED, SMALL_HEIGHT, announce, bound_to, clip_node,
    enter_field, scroll_aside, scroll_edge, written,
};
use eframe::egui::{
    Color32, FontId, Id, Key, Modifiers, Popup, PopupCloseBehavior, Rect, ScrollArea, Sense, Ui, UiBuilder,
    Vec2, WidgetInfo, accesskit::Role, pos2, vec2,
};
use kyf_app::addresses::AddressBook;
use kyf_app::addressing::Addressing;
use kyf_app::details::{self, BarePort, DeviceDetails};
use kyf_app::files::Work;
use kyf_app::model::{Document, ObjectId, one_line};
use kyf_app::plan::Version;
use kyf_scene::font::Face;
use std::collections::HashMap;
use std::sync::Arc;

/// Dans une rangée : le nom du port, au moins, puis entre lui et son champ, et le côté de la croix.
const NAME: f32 = 96.0;
const AFTER_NAME: f32 = 8.0;
/// Le champ d'une adresse, au moins : la colonne des noms ne s'élargit qu'avec ce qu'il laisse.
const ADDRESS: f32 = 178.0;
const CROSS: f32 = 28.0;
/// Sous le titre du groupe, puis entre deux rangées.
const UNDER_TITLE: f32 = 7.0;
const BETWEEN: f32 = 6.0;
/// Une ligne de la liste, et combien s'en voient au plus.
const LINE: f32 = 30.0;
const MOST_LINES: f32 = 12.0;
/// La liste s'ouvre vers le bas dès que tant de lignes y tiennent.
const FEW_LINES: f32 = 4.0;
/// Entre le bouton et la liste, entre elle et le bord de la fenêtre, puis la bordure et la marge de son cadre, des deux côtés.
const LIST_GAP: f32 = 3.0;
const LIST_EDGE: f32 = 4.0;
const LIST_FRAME: f32 = 10.0;
/// La hauteur de la liste sans ses lignes.
const HEAD: f32 = LIST_FRAME + SMALL_HEIGHT + UNDER_FILTER;
/// Sous le champ de la liste. La place et le milieu de sa loupe, comme dans le catalogue.
const UNDER_FILTER: f32 = 4.0;
const LOUPE: (f32, f32) = (32.0, 18.0);

/// Ce qui reste de la fin d'un nom de port trop long.
const MOST_END: usize = 7;

/// Ce que l'onglet garde d'une image à l'autre.
#[derive(Default)]
pub(super) struct Network {
    laid: Option<Laid>,
    doubts: Option<Doubts>,
    list: Option<List>,
    /// Ce qui se lit sous l'adresse de gestion, et pour quel texte.
    mask: Option<((Work, ObjectId, String), Option<Note>)>,
    /// Le dernier adressage lu de ce schéma.
    last: Option<(Work, Arc<Addressing>)>,
}

impl Network {
    /// Vrai si la liste des ports est ouverte.
    pub(super) fn has_list(&self) -> bool {
        self.list.is_some()
    }
}

/// Ce qui était posé à l'image d'avant.
///
/// Rien n'y change tant qu'un bouton est enfoncé. Un appui ailleurs garde ce qui est tapé, et cela ajoute ou retire une phrase, parfois une
/// rangée : ce que l'on visait partirait de sous le pointeur avant le relâchement.
struct Laid {
    key: (Work, ObjectId),
    ports: Vec<ObjectId>,
    /// La croix de chaque rangée.
    crosses: Vec<(ObjectId, Id)>,
    notes: HashMap<Entry, Vec<Note>>,
    /// Sous les rangées.
    under: Option<&'static str>,
}

/// Ce qui étonne dans les adresses de l'équipement, relu quand le schéma change.
struct Doubts {
    key: (Work, ObjectId, Version),
    all: HashMap<Entry, Vec<Note>>,
}

/// La liste ouverte.
struct List {
    ports: Vec<BarePort>,
    text: String,
    chosen: usize,
}

/// Une place à part, au même nom quoi qu'il y ait avant elle.
pub(super) fn part(ui: &mut Ui, place: Rect, name: impl std::hash::Hash + std::fmt::Debug) -> Ui {
    ui.new_child(UiBuilder::new().max_rect(place).scope_id(Id::unique(name)))
}

impl Properties {
    pub(super) fn network(
        &mut self,
        ui: &mut Ui,
        see: &See<'_>,
        (device, own): (&ObjectId, &DeviceDetails<'_>),
        asks: &mut Vec<Ask>,
    ) {
        self.doubt(see, device, own);
        self.number(see, device);
        // Comme les noms : un signe caché du fichier y retournerait le texte.
        let address = one_line(own.address.unwrap_or_default());
        let (ports, under) = self.lay(ui, see, (device, own));
        let mut notes = self.doubts_of(&Entry::Address);
        notes.splice(0..0, self.mask(see, device, &address));
        notes.extend(own.address_note.clone().map(|note| Note::new(Tone::Plain, note)));
        let row = Row {
            device,
            field: Entry::Address,
            name: Entry::Address.label(),
            value: &address,
            hint: if see.session.changes() {
                details::ADDRESS_EXAMPLE
            } else {
                details::NO_ADDRESS
            },
            font: letters(Face::Mono, TEXT),
        };
        let top = ui.cursor().top();
        self.entry(ui, see, row, notes, asks);
        // Un signe vient de s'y taper : le masque le suit à l'image d'après, sans attendre un geste.
        let now = self.typed_in(&Entry::Address).unwrap_or(&address);
        if self
            .network
            .mask
            .as_ref()
            .is_some_and(|((.., typed), _)| typed != now)
        {
            ui.ctx().request_repaint();
        }
        self.addressing_link(ui, see.palette, top, asks);
        self.spare(ui, see, (device, None), asks);
        ui.add_space(ROWS);
        self.reach(ui, see, device, asks);
        if let Some(own) = see.session.document().device(device) {
            self.vlans_of_ports(ui, see, own, asks);
        }

        super::cable::section(ui, see.palette);
        title(ui, see.palette, details::PORT_ADDRESSES);
        ui.add_space(UNDER_TITLE);

        let document = see.session.document();
        let ports_of = document
            .device(device)
            .map_or(&[][..], |device| &device.interfaces);
        let names = ports_of.iter().filter(|known| ports.contains(&known.id));
        let names = names.map(|known| details::whole_port_name(&known.name));
        let widest = names.map(|name| breadth(ui, &name).ceil()).fold(NAME, f32::max);
        let spare = ui.available_width() - AFTER_NAME - ADDRESS - BETWEEN - CROSS;
        let column = widest.min(spare.max(NAME));
        for port in &ports {
            let Some(known) = ports_of.iter().find(|known| known.id == *port) else {
                continue;
            };
            let address = own.port_addresses.iter().find(|one| one.port == port);
            let address = address.map(|one| one_line(one.address)).unwrap_or_default();
            self.port(ui, see, (device, port), (&known.name, &address, column), asks);
            if !address.is_empty() {
                self.spare(ui, see, (device, Some(port)), asks);
            }
            ui.add_space(BETWEEN);
        }
        let empty = match (ports_of.is_empty(), ports.is_empty()) {
            (true, _) => Some(details::NO_PORTS),
            (false, true) => Some(details::NO_PORT_ADDRESS),
            (false, false) => under,
        };
        if let Some(text) = empty {
            Note::new(Tone::Plain, text.to_owned()).show(ui, see.palette);
            ui.add_space(BETWEEN + 2.0);
        }
        if see.session.changes() && !ports_of.is_empty() {
            let bare = ports_of.len().saturating_sub(own.port_addresses.len());
            self.add(ui, see, device, bare);
        } else {
            self.network.list = None;
        }
    }

    /// Le masque de l'adresse de gestion et sa plage, tels qu'on les tape. La plage reste celle d'avant tant que l'adressage se relit : un
    /// équipement déplacé garde son adresse, et un autre a la sienne depuis longtemps.
    fn mask(&mut self, see: &See<'_>, device: &ObjectId, address: &str) -> Option<Note> {
        let typed = self.typed_in(&Entry::Address).unwrap_or(address).to_owned();
        let key = (see.work, device.clone(), typed);
        self.network.last.take_if(|(work, _)| *work != see.work);
        if let Some(known) = self.spares.addressing() {
            self.network.last = Some((see.work, Arc::clone(known)));
        }
        let last = self.network.last.as_ref().map(|(_, known)| &**known);
        let known = last.filter(|known| {
            let (before, now) = (known.document(), see.session.document());
            let address = |document: &Document| Some(document.device(device)?.address.clone());
            !self.spares.is_late() || address(before) == address(now) && before.vlans() == now.vlans()
        });
        if known.is_none()
            && let Some((_, note)) = self.network.mask.as_ref().filter(|(own, _)| *own == key)
        {
            return note.clone();
        }
        let note = details::mask_note(&key.2, known).map(|parts| Note {
            tone: Tone::Digits,
            parts,
            to: None,
        });
        self.network.mask = Some((key, note.clone()));
        note
    }

    /// Les rangées à poser, et la phrase sous elles.
    fn lay(
        &mut self,
        ui: &Ui,
        see: &See<'_>,
        (device, own): (&ObjectId, &DeviceDetails<'_>),
    ) -> (Vec<ObjectId>, Option<&'static str>) {
        let key = (see.work, device.clone());
        let before = self.network.laid.take_if(|laid| laid.key == key);
        if let Some(laid) = before {
            if ui.input(|input| input.pointer.any_down()) {
                let same = (laid.ports.clone(), laid.under);
                self.network.laid = Some(laid);
                return same;
            }
            self.network.laid = Some(laid);
        }
        let focused = ui.memory(|memory| memory.focused());
        let crosses = self.network.laid.as_ref().map(|laid| &laid.crosses);
        let cross = crosses.and_then(|all| all.iter().find(|(_, id)| Some(*id) == focused));
        let has_keyboard = |port: &ObjectId| {
            let field = Entry::PortAddress(port.clone());
            let comes = matches!(&self.enters, Some(Enter::Own(own)) if *own == field);
            comes
                || focused == Some(entry_id(see.work, device, &field))
                || cross.is_some_and(|(own, _)| own == port)
        };
        let has_address = |port: &ObjectId| own.port_addresses.iter().any(|one| one.port == port);
        let all = see.session.document().device(device);
        let all = all.map_or(&[][..], |device| &device.interfaces);
        let shown = all.iter().map(|port| &port.id);
        let shown = shown.filter(|port| has_address(port) || see.session.changes() && has_keyboard(port));
        let ports: Vec<ObjectId> = shown.cloned().collect();
        let (crosses, notes) = self
            .network
            .laid
            .take()
            .map(|laid| (laid.crosses, laid.notes))
            .unwrap_or_default();
        self.network.laid = Some(Laid {
            key,
            ports: ports.clone(),
            crosses,
            notes,
            under: own.ports_note,
        });
        (ports, own.ports_note)
    }

    /// Les phrases à montrer sous ce champ : celles de l'image d'avant tant qu'un bouton est enfoncé.
    pub(super) fn steady(&mut self, ui: &Ui, field: &Entry, notes: Vec<Note>) -> Vec<Note> {
        let kept = match field {
            Entry::Name | Entry::Title => None,
            Entry::Detail(_) | Entry::Details(..) => Some(&mut self.inventory.notes),
            Entry::Address | Entry::PortAddress(_) => {
                let laid = self.network.laid.as_mut();
                laid.map(|laid| &mut laid.notes)
            }
            _ => Some(&mut self.ports.notes),
        };
        let Some(kept) = kept else { return notes };
        if ui.input(|input| input.pointer.any_down())
            && let Some(before) = kept.get(field)
        {
            return before.clone();
        }
        kept.insert(field.clone(), notes.clone());
        notes
    }

    /// Relit ce qui étonne dans chaque adresse, si le schéma a changé.
    pub(super) fn doubt(&mut self, see: &See<'_>, device: &ObjectId, own: &DeviceDetails<'_>) {
        let key = (see.work, device.clone(), see.session.version());
        if self
            .network
            .doubts
            .as_ref()
            .is_some_and(|doubts| doubts.key == key)
        {
            return;
        }
        let document = see.session.shared();
        let book = AddressBook::new(document);
        let warn = |text| Note::new(Tone::Warning, text);
        let gather = |port: Option<&ObjectId>, address: &str| {
            let mut notes: Vec<Note> = details::address_doubt(address).map(warn).into_iter().collect();
            let others = book.others(device, port, address);
            if let Some((first, known)) = others.first().and_then(|id| Some((id, document.device(id)?))) {
                notes.push(Note {
                    tone: Tone::Warning,
                    parts: details::also_on(&known.name, others.len() - 1),
                    to: Some(first.clone()),
                });
            }
            let other = port.and_then(|port| book.other_port(device, port, address));
            let other = other.and_then(|id| {
                let mut all = document.device(device)?.interfaces.iter();
                all.find(|port| port.id == id)
            });
            notes.extend(other.map(|port| warn(details::also_on_port(&port.name))));
            notes
        };
        let mut all = HashMap::new();
        if let Some(address) = own.address {
            all.insert(Entry::Address, gather(None, address));
        }
        for one in &own.port_addresses {
            let field = Entry::PortAddress(one.port.clone());
            all.insert(field, gather(Some(one.port), one.address));
        }
        self.network.doubts = Some(Doubts { key, all });
    }

    pub(super) fn doubts_of(&self, field: &Entry) -> Vec<Note> {
        let all = self.network.doubts.as_ref();
        all.and_then(|doubts| doubts.all.get(field).cloned())
            .unwrap_or_default()
    }

    /// La rangée d'un port : son nom, dans une colonne de cette largeur, son adresse, et la croix qui la retire.
    fn port(
        &mut self,
        ui: &mut Ui,
        see: &See<'_>,
        (device, port): (&ObjectId, &ObjectId),
        (name, address, column): (&str, &str, f32),
        asks: &mut Vec<Ask>,
    ) {
        let palette = see.palette;
        let (_, whole) = ui.allocate_space(vec2(ui.available_width(), SMALL_HEIGHT));
        let left = whole.left() + column + AFTER_NAME;
        let place = whole.with_min_x(left).with_max_x(whole.right() - CROSS - BETWEEN);
        let named = details::whole_port_name(name);
        let room = Rect::from_min_size(whole.min, vec2(column, whole.height()));
        let short = shortened(ui, &named, column, &regular(TEXT));
        let (font, color) = (regular(TEXT), palette.ink);
        written(
            ui,
            short.as_ref().unwrap_or(&named),
            font,
            color,
            room.min,
            room.size(),
        );
        if short.is_some() {
            let node = ui.interact(
                room,
                Id::unique(("Nom du port", see.work, device, port)),
                Sense::hover(),
            );
            node.on_hover_text(&named);
        }
        let field = Entry::PortAddress(port.clone());
        let notes = self.doubts_of(&field);
        if matches!(&self.enters, Some(Enter::Own(own)) if *own == field) {
            ui.scroll_to_rect(whole.expand2(vec2(0.0, BETWEEN)), None);
        }
        let row = Row {
            device,
            name: &details::address_of_port(name),
            value: address,
            hint: "",
            font: letters(Face::Mono, TEXT),
            field,
        };
        let (response, notes) = self.input(ui, see, &row, place, notes, asks);
        if see.session.changes() {
            let side = Vec2::splat(CROSS);
            let place = Rect::from_center_size(pos2(whole.right() - CROSS / 2.0, whole.center().y), side);
            let mut child = part(ui, place, ("Retirer l'adresse d'un port", see.work, device, port));
            let text = details::remove_address(name);
            let button = Button::glyph(&text, Glyph::Close).height(CROSS).width(CROSS);
            let button = button.show(&mut child, palette);
            clip_node(ui, &button);
            self.own.push(button.id);
            if let Some(laid) = &mut self.network.laid {
                laid.crosses.retain(|(own, _)| own != port);
                laid.crosses.push((port.clone(), button.id));
            }
            if button.clicked() {
                if !ui.input(|input| input.pointer.any_released()) {
                    // La rangée s'en va : le clavier va au bouton qui la rendrait.
                    self.enters = Some(Enter::Add);
                }
                asks.push(Ask::Clear(port.clone()));
            }
        }
        // Les phrases sont sous le champ, pas sous le nom.
        let under = Rect::from_min_size(pos2(left, whole.bottom()), vec2(whole.right() - left, 1.0));
        let mut child = part(ui, under, ("Sous l'adresse d'un port", see.work, device, port));
        let is_bare = notes.is_empty();
        self.explain(&mut child, palette, &response, notes, asks);
        if !is_bare {
            ui.advance_cursor_after_rect(child.min_rect());
        }
    }

    /// Le bouton qui donne une adresse à un port, et sa liste. `bare` : combien de ports n'en ont pas.
    fn add(&mut self, ui: &mut Ui, see: &See<'_>, device: &ObjectId, bare: usize) {
        let is_full = bare == 0;
        let (_, place) = ui.allocate_space(vec2(ui.available_width(), SMALL_HEIGHT));
        let mut child = part(ui, place, ("Donner une adresse à un port", see.work, device));
        let is_open = self.network.list.is_some();
        let mut button = Button::text(details::ADD_PORT_ADDRESS, Look::Framed)
            .small()
            .width(place.width())
            .open(is_open)
            .expands(is_open)
            .enabled(!is_full);
        if is_full {
            button = button.tip(details::ALL_ADDRESSED);
        }
        let button = button.show(&mut child, see.palette);
        clip_node(ui, &button);
        self.own.push(button.id);
        if self.enters == Some(Enter::Add) && !ui.is_sizing_pass() {
            self.enters = None;
            button.request_focus();
            button.scroll_to_me(None);
        }
        if is_full {
            self.network.list = None;
            return;
        }
        if button.clicked() {
            // Un lecteur d'écran l'ouvre sans l'avoir sous les yeux : la liste s'ouvre contre lui.
            button.scroll_to_me(None);
        }
        let side = lies(ui.ctx().content_rect(), place, bare);
        // Le filtre est contre le bouton et ne bouge pas : seul le bord d'en face suit ce que l'on trouve.
        let top = if side.is_above {
            let lines = self.network.list.as_ref().map_or(bare, List::lines);
            place.top() - LIST_GAP - HEAD - side.height(lines)
        } else {
            place.bottom() + LIST_GAP
        };
        let corner = Rect::from_min_size(pos2(place.left(), top), Vec2::ZERO);
        // Une liste, pas un menu : les flèches y sont pour le filtre.
        let shown = Popup::from_toggle_button_response(&button)
            .accessible_name(details::ADD_PORT_ADDRESS)
            .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
            .anchor(corner)
            .align_alternatives(&[])
            .frame(menu_frame(see.palette))
            .show(|ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                ui.set_width(place.width() - LIST_FRAME);
                let is_new = self.network.list.is_none();
                let list = self.network.list.get_or_insert_with(|| List {
                    ports: details::bare_ports(see.session.document(), device),
                    text: String::new(),
                    chosen: 0,
                });
                // Le champ demande que son curseur se voie : sans cette zone, le tiroir défilerait pour lui, et la liste avec.
                let zone = ScrollArea::neither().id_salt("Liste des ports");
                zone.show(ui, |ui| list.show(ui, see.palette, is_new, &side))
                    .inner
            });
        let Some(shown) = shown else {
            self.network.list = None;
            return;
        };
        if let Some(port) = shown.inner {
            self.enters = Some(Enter::Own(Entry::PortAddress(port)));
            Popup::close_id(ui.ctx(), Popup::default_response_id(&button));
            self.network.list = None;
            ui.ctx().request_repaint();
        } else if ui.input(|input| input.key_pressed(Key::Escape)) {
            self.enters = Some(Enter::Add);
            self.network.list = None;
            ui.ctx().request_repaint();
        }
    }
}

impl List {
    /// Combien de lignes il faut pour ce qui répond au filtre. Dire que rien n'y répond en prend une.
    fn lines(&self) -> usize {
        let found = self.ports.iter().filter(|port| port.matches(&self.text));
        found.count().max(1)
    }

    /// Le champ, et de l'autre côté du bouton les ports qui lui répondent. Rend celui que l'on prend.
    fn show(&mut self, ui: &mut Ui, palette: &Palette, is_new: bool, side: &Place) -> Option<ObjectId> {
        let id = Id::unique("Filtrer les ports sans adresse");
        let arrives = is_new || !ui.memory(|memory| memory.has_focus(id));
        if arrives {
            // Tout ce qui se tape dans la liste est pour le filtre.
            enter_field(ui, id, &self.text, false);
        }
        let (down, up, enter) = ui.input_mut(|input| {
            (
                input.consume_key(Modifiers::NONE, Key::ArrowDown),
                input.consume_key(Modifiers::NONE, Key::ArrowUp),
                // Celle qui ouvre la liste n'y choisit rien.
                input.consume_key(Modifiers::NONE, Key::Enter) && !is_new,
            )
        });
        let (width, lines) = (ui.available_width(), self.lines());
        // Au-dessus du bouton, le champ est en bas. Il vient quand même en premier pour le lecteur d'écran.
        let before = if side.is_above {
            side.height(lines) + UNDER_FILTER
        } else {
            0.0
        };
        let corner = ui.cursor().min + vec2(0.0, before);
        let place = Rect::from_min_size(corner, vec2(width, SMALL_HEIGHT));
        let field = Field::new(id, details::FILTER_PORTS)
            .hint(details::FILTER_PORTS)
            .room(LOUPE.0, 8.0)
            .most(MOST_SEARCHED)
            .keeps_tab()
            .arrives(arrives);
        let response = field.show(
            &mut part(ui, place, "Filtre des ports"),
            palette,
            place,
            &mut self.text,
        );
        let loupe = place.left_center() + vec2(LOUPE.1, 0.0);
        Glyph::Search.paint(ui.painter(), loupe, palette.second);
        if response.changed() {
            self.chosen = 0;
        }

        let found: Vec<&BarePort> = self
            .ports
            .iter()
            .filter(|port| port.matches(&self.text))
            .collect();
        let count = found.len().max(1);
        if down {
            self.chosen = (self.chosen + 1) % count;
        }
        if up {
            self.chosen = (self.chosen + count - 1) % count;
        }
        self.chosen = self.chosen.min(count - 1);
        let first = found.get(self.chosen).copied();
        announce(
            ui,
            "ports trouvés",
            place.min,
            &details::ports_found(found.len(), first),
        );
        let mut taken = first.filter(|_| enter).map(|port| port.id.clone());
        if side.is_above && count != lines {
            // Le champ s'est posé sous l'ancienne hauteur : on recommence avant que cela ne se voie.
            ui.ctx().request_discard("la liste des ports change de hauteur");
        }
        let height = side.height(count);
        let (_, all) = ui.allocate_space(vec2(width, height + UNDER_FILTER + SMALL_HEIGHT));
        let whole = if side.is_above {
            all.with_max_y(all.top() + height)
        } else {
            all.with_min_y(all.bottom() - height)
        };
        let builder = UiBuilder::new()
            .max_rect(whole)
            .accessibility_role(Role::ListBox)
            .accessibility_label(details::PORT_ADDRESSES);
        let mut child = ui.new_child(builder);
        bound_to(&child, whole);
        scroll_aside(&mut child, palette);
        if found.is_empty() {
            let at = whole.min + vec2(10.0, 0.0);
            let color = palette.second;
            written(
                ui,
                details::NO_PORT_FOUND,
                regular(TEXT),
                color,
                at,
                vec2(width - 20.0, LINE),
            );
        }
        let scroll = ScrollArea::vertical().auto_shrink([false, false]);
        let out = scroll.show(&mut child, |ui| {
            for (rank, port) in found.iter().enumerate() {
                let is_on = rank == self.chosen;
                let line = Line::new(Role::ListBoxOption, &port.name, ui.available_width());
                let line = line.note(&port.state).on(is_on).aside().show(ui, palette);
                if is_on {
                    // Le clavier reste dans le champ : c'est lui qui désigne la ligne retenue.
                    ui.ctx().accesskit_node_builder(id, |node| {
                        node.set_active_descendant(line.id.accesskit_id());
                    });
                    if down || up || response.changed() {
                        line.scroll_to_me(None);
                    }
                }
                if line.clicked() {
                    taken = Some(port.id.clone());
                }
            }
        });
        scroll_edge(&child, palette, &out);
        taken
    }
}

/// De quel côté du bouton s'ouvre la liste, et combien de lignes s'y voient au plus.
struct Place {
    is_above: bool,
    most: f32,
}

impl Place {
    /// La hauteur de tant de lignes, sans le filtre.
    fn height(&self, lines: usize) -> f32 {
        LINE * (lines as f32).min(self.most)
    }
}

/// Où s'ouvre la liste de tant de ports : sous le bouton dès que quelques-uns y tiennent, sinon au-dessus.
fn lies(all: Rect, button: Rect, ports: usize) -> Place {
    let whole = (ports as f32).min(MOST_LINES);
    let fits = |room: f32| {
        let lines = ((room - LIST_GAP - LIST_EDGE - HEAD) / LINE).max(1.0);
        if lines >= whole {
            return whole;
        }
        // Coupée au milieu d'une ligne, elle dit qu'il y a une suite.
        let half = (lines - 0.5).floor() + 0.5;
        if half < FEW_LINES { lines.floor() } else { half }
    };
    let (below, above) = (
        fits(all.bottom() - button.bottom()),
        fits(button.top() - all.top()),
    );
    let is_above = below < whole.min(FEW_LINES) && below < above;
    let most = if is_above { above } else { below };
    Place { is_above, most }
}

/// La largeur de ce nom de port.
fn breadth(ui: &Ui, name: &str) -> f32 {
    let (name, font) = (name.to_owned(), regular(TEXT));
    let galley = ui.painter().layout_no_wrap(name, font, Color32::PLACEHOLDER);
    galley.size().x
}

/// Ce nom de port sans son milieu, s'il est trop long : « GigabitEthernet1/0/24 » et le suivant ne diffèrent que par la fin.
pub(super) fn shortened(ui: &Ui, name: &str, width: f32, font: &FontId) -> Option<String> {
    let fits = |text: &str| {
        let text = text.to_owned();
        let galley = ui
            .painter()
            .layout_no_wrap(text, font.clone(), Color32::PLACEHOLDER);
        galley.size().x <= width
    };
    if fits(name) {
        return None;
    }
    let signs: Vec<char> = name.chars().collect();
    let end: String = signs[signs.len().saturating_sub(MOST_END)..].iter().collect();
    let starts = (1..signs.len().saturating_sub(MOST_END)).rev();
    let mut starts = starts.map(|count| signs[..count].iter().collect::<String>());
    let short = starts.find_map(|start| Some(format!("{start}…{end}")).filter(|text| fits(text)));
    // Sans la place d'un début, la fin seule, aussi longue que possible.
    let short = short.or_else(|| {
        let mut ends = (3..=MOST_END).rev().filter(|count| *count < signs.len());
        ends.find_map(|count| {
            let end: String = signs[signs.len() - count..].iter().collect();
            Some(format!("…{end}")).filter(|text| fits(text))
        })
    });
    // Rien ne va : la fin de la ligne se coupe comme ailleurs.
    Some(short.unwrap_or_else(|| name.to_owned()))
}

/// Le titre d'un groupe de champs.
pub(super) fn title(ui: &mut Ui, palette: &Palette, text: &str) {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), strong(TEXT), palette.ink);
    let (rect, response) = ui.allocate_exact_size(galley.size(), Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(Role::Heading, true, text));
    clip_node(ui, &response);
    ui.painter().galley(rect.min, galley, palette.ink);
}
