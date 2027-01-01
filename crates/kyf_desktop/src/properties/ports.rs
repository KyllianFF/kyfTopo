//! L'onglet Ports (planche 2C, repère 3) : le compte, la façade, les ports choisis et la liste, où un port se déplie pour se régler.
//!
//! Deux choses à ne pas confondre : les ports choisis, que l'on règle ensemble, et le port déplié, dont on lit et change tout. La liste
//! ne dessine que les lignes qui se voient : un équipement peut avoir 4 096 ports.

use super::addresses::shortened;
use super::panel::{BODY_PAD, See};
use super::pieces::{Note, Tone};
use super::port_fields::Form;
use super::{Active, Ask, Enter, Entry, Properties, Typed};
use crate::theme::{Palette, RADIUS_TOUCH, SMALL, regular, strong};
use crate::widgets::{
    Button, Field, Glyph, Look, MOST_SEARCHED, SMALL_HEIGHT, announce, bound_to, clip_node, focus_ring,
    written,
};
use eframe::egui::{
    Color32, CursorIcon, EventFilter, FontId, Id, Key, Modifiers, Rect, Response, Sense, Shape, Stroke,
    StrokeKind, Ui, UiBuilder, Vec2, WidgetInfo,
    accesskit::{Role, Toggled},
    pos2, vec2,
};
use kyf_app::details::{self, PortDetails, PortLine, PortList, Towards};
use kyf_app::files::Work;
use kyf_app::model::{MAX_INTERFACES, ObjectId};
use kyf_app::plan::Version;
use kyf_app::{Command, PortSetting};
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::Arc;

/// Entre deux morceaux de l'onglet.
pub(super) const ROWS: f32 = 9.0;
/// Une case de la façade : sa hauteur, l'écart avec la suivante, et ce qu'elle laisse autour de son nom.
const CELL: (f32, f32, f32) = (22.0, 3.0, 6.0);
/// Combien de cases par rangée, au plus et au moins.
const ACROSS: (usize, usize) = (14, 3);
/// Au-delà, la façade serait plus longue que la liste : elle ne se montre pas.
const MOST_CELLS: usize = 56;
/// Le filtre vient avec plus de ports que cela : en dessous, tous se voient.
const FEW_PORTS: usize = 12;
/// La place de la loupe dans son champ, et son milieu.
const LOUPE: (f32, f32) = (32.0, 18.0);
/// Une ligne de la liste.
const ROW: f32 = 27.0;
/// Le côté d'une case à cocher, et la colonne qu'elle prend.
const BOX: f32 = 16.0;
const CHECK: f32 = 25.0;
/// Le rond d'un port, sa colonne, puis le chevron au bout de la ligne.
const DOT: (f32, f32) = (4.0, 15.0);
const CHEVRON: f32 = 16.0;
/// Entre deux colonnes.
pub(super) const BETWEEN: f32 = 8.0;
/// Le titre d'une colonne, au plus : « Débit », écrit petit.
const TITLE: f32 = 34.0;
/// De chaque côté d'un mode, dans son cadre.
const TAG: f32 = 5.0;
/// La colonne des noms, au moins et au plus, puis celle des liens, au moins.
const NAME: (f32, f32) = (26.0, 130.0);
const LINK: f32 = 96.0;
/// Sous cette largeur, le débit ne se lit que dans le port déplié.
const WIDE: f32 = 400.0;
/// Ce que la bande des ports choisis laisse autour d'elle.
const BAND: Vec2 = vec2(8.0, 5.0);
/// La part du tiroir que la bande peut couvrir en restant en haut.
const MOST_PINNED: f32 = 0.55;

/// Ce que l'onglet garde d'une image à l'autre, pour un équipement.
#[derive(Default)]
pub(super) struct Ports {
    key: Option<(Work, ObjectId)>,
    seen: Option<Arc<Seen>>,
    filter: String,
    checked: HashSet<ObjectId>,
    /// Le port déplié, et s'il vient de l'être : il se montre alors en entier.
    pub(super) open: Option<ObjectId>,
    reveals: bool,
    /// La ligne, puis la case, où s'arrête le clavier.
    row: Option<ObjectId>,
    cell: Option<ObjectId>,
    /// La hauteur de leur bande, si elle reste en haut du tiroir, et si la liste a de quoi défiler pour elle.
    band: f32,
    is_pinned: bool,
    slack: bool,
    /// De combien le tiroir défile à l'image suivante.
    pub(super) shift: f32,
    /// Le champ ouvert sous les ports choisis.
    pub(super) bulk: Option<Bulk>,
    /// Ce qui y est tapé, quand le clavier est ailleurs : cela vaudra pour les ports choisis au moment de valider.
    pub(super) draft: Option<Active>,
    /// Ce que disait ce champ de ces ports, tant que ni eux ni le schéma ne changent.
    pub(super) shared: Option<(Version, HashSet<ObjectId>, Vec<String>)>,
    /// Ce champ a servi : il se ferme.
    pub(super) is_done: bool,
    /// Les derniers VLAN écrits l'ont été pour les ports choisis : ce qui n'est pas déclaré se dit chez eux.
    pub(super) offers: bool,
    /// La déclaration d'un VLAN.
    pub(super) form: Option<Form>,
    /// L'état du schéma juste après les derniers VLAN écrits : une déclaration s'y joint.
    pub(super) since: Option<Version>,
    /// Ce que disait le port déplié à l'image d'avant.
    pub(super) before: Option<(ObjectId, PortDetails)>,
    pub(super) notes: HashMap<Entry, Vec<Note>>,
    /// Où était le clavier à l'image d'avant : Échap n'y fait pas la même chose.
    pub(super) holder: Holder,
}

/// Ce qui a le clavier, et qu'Échap referme avant le tiroir.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Holder {
    #[default]
    None,
    Filter,
    Form,
    Bulk,
}

/// Le réglage à donner aux ports choisis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Bulk {
    Access,
    Trunk,
}

/// La liste, relue quand le schéma change.
struct Seen {
    version: Version,
    list: PortList,
    /// Les plus larges : un nom, puis des VLAN, puis un débit.
    widest: [f32; 4],
    /// Le filtre qui a donné `found`, et le port déplié alors : il se montre toujours.
    text: String,
    open: Option<ObjectId>,
    found: Vec<usize>,
}

impl Seen {
    fn lines(&self) -> impl Iterator<Item = &PortLine> {
        self.found.iter().filter_map(|rank| self.list.lines.get(*rank))
    }

    fn line(&self, rank: usize) -> Option<&PortLine> {
        self.list.lines.get(*self.found.get(rank)?)
    }
}

/// La bande des ports choisis : son texte, s'il tient à côté des boutons, et sa hauteur.
struct Measure {
    text: String,
    fits: bool,
    height: f32,
}

/// Où commence chaque colonne, et sa largeur.
struct Columns {
    check: f32,
    name: f32,
    mode: f32,
    vlans: f32,
    speed: f32,
    link: f32,
}

/// Une place à part, au même nom quoi qu'il y ait avant elle.
pub(super) fn part(ui: &mut Ui, place: Rect, name: impl std::hash::Hash + std::fmt::Debug) -> Ui {
    ui.new_child(UiBuilder::new().max_rect(place).scope_id(Id::unique(name)))
}

fn breadth(ui: &Ui, text: &str, font: FontId) -> f32 {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font, Color32::PLACEHOLDER);
    galley.size().x.ceil()
}

fn row_id(key: &(Work, ObjectId), port: &ObjectId) -> Id {
    Id::unique(("Port", key.0, &key.1, port))
}

fn cell_id(key: &(Work, ObjectId), port: &ObjectId) -> Id {
    Id::unique(("Case d'un port", key.0, &key.1, port))
}

fn filter_id(key: &(Work, ObjectId)) -> Id {
    Id::unique(("Filtre des ports", key.0, &key.1))
}

impl Ports {
    /// Déplie ce port, et l'amène sous les yeux.
    pub(super) fn unfold(&mut self, port: ObjectId) {
        self.row = Some(port.clone());
        (self.open, self.reveals) = (Some(port), true);
    }

    /// Les ports choisis, dans l'ordre de la liste.
    pub(super) fn chosen(&self) -> Vec<ObjectId> {
        let lines = self.seen.iter().flat_map(|seen| &seen.list.lines);
        let own = lines.filter(|line| self.checked.contains(&line.id));
        own.map(|line| line.id.clone()).collect()
    }

    pub(super) fn is_chosen(&self, port: &ObjectId) -> bool {
        self.checked.contains(port)
    }

    /// Le premier d'entre eux.
    pub(super) fn first_chosen(&self) -> Option<&ObjectId> {
        let mut lines = self.seen.iter().flat_map(|seen| &seen.list.lines);
        let own = lines.find(|line| self.checked.contains(&line.id));
        own.map(|line| &line.id)
    }

    /// Cette saisie, pour les ports choisis maintenant si elle en règle plusieurs.
    pub(super) fn for_chosen(&self, mut typed: Typed) -> Typed {
        if typed.field.is_shared() {
            typed.field = typed.field.with_ports(&self.chosen());
        }
        typed
    }

    /// Ce que dit le champ des ports choisis : à quels agrégats il vaut. Avec des milliers de ports, ce n'est pas à refaire à chaque image.
    pub(super) fn shared_notes(&mut self, see: &See<'_>, device: &ObjectId) -> Vec<String> {
        let version = see.session.version();
        let known = self.shared.as_ref();
        if let Some((.., notes)) = known.filter(|(own, ports, _)| *own == version && *ports == self.checked) {
            return notes.clone();
        }
        let notes = details::port_notes(see.session.document(), device, &self.chosen());
        self.shared = Some((version, self.checked.clone(), notes.clone()));
        notes
    }

    /// Les autres bouts des câbles de ce port.
    pub(super) fn towards(&self, port: &ObjectId) -> Vec<Towards> {
        let lines = self.seen.iter().flat_map(|seen| &seen.list.lines);
        let mut lines = lines.filter(|line| line.id == *port);
        lines.next().map(|line| line.towards.clone()).unwrap_or_default()
    }

    /// Vide le filtre. `None` s'il l'était déjà.
    pub(super) fn empty_filter(&mut self) -> Option<Enter> {
        let key = self.key.as_ref().filter(|_| !self.filter.is_empty())?;
        let id = filter_id(key);
        self.filter.clear();
        Some(Enter::At(id))
    }

    fn lines_chosen<'a>(&self, seen: &'a Seen) -> Vec<&'a PortLine> {
        let lines = seen.list.lines.iter();
        lines.filter(|line| self.checked.contains(&line.id)).collect()
    }

    fn turn(&mut self, port: &ObjectId) {
        if !self.checked.remove(port) {
            self.checked.insert(port.clone());
        }
    }

    /// Relit la liste si le schéma ou le filtre a changé. Jamais tant qu'un bouton est enfoncé : un nom que l'on quitte changerait
    /// l'ordre, et la ligne visée partirait de sous le pointeur.
    fn read(&mut self, ui: &Ui, see: &See<'_>, device: &ObjectId) {
        let version = see.session.version();
        let is_held = ui.input(|input| input.pointer.any_down());
        if self.seen.is_some() && is_held {
            return;
        }
        if self.seen.as_deref().is_none_or(|seen| seen.version != version) {
            let list = details::port_list(see.session.document(), device);
            let known: HashSet<&ObjectId> = list.lines.iter().map(|line| &line.id).collect();
            self.checked.retain(|port| known.contains(port));
            for place in [&mut self.open, &mut self.row, &mut self.cell] {
                place.take_if(|port| !known.contains(port));
            }
            let widest = |text: &dyn Fn(&PortLine) -> &str| {
                // Le plus long en signes est presque toujours le plus large : les autres ne se mesurent pas.
                let longest = list.lines.iter().map(|line| text(line).chars().count()).max();
                let longest = longest.unwrap_or_default();
                let long = list.lines.iter().map(text);
                let long = long.filter(|text| text.chars().count() + 1 >= longest && !text.is_empty());
                let widths = long.take(64).map(|text| breadth(ui, text, strong(SMALL)));
                widths.fold(0.0, f32::max)
            };
            // Renommé, le port déplié change de place dans la liste : on le suit.
            let rank = |list: &PortList| {
                let open = self.open.as_ref()?;
                list.lines.iter().position(|line| line.id == *open)
            };
            let before = self.seen.as_ref().and_then(|seen| rank(&seen.list));
            self.reveals |= before.is_some() && before != rank(&list);
            self.seen = Some(Arc::new(Seen {
                widest: [
                    widest(&|line| &line.name),
                    widest(&|line| line.mode_name()) + 2.0 * TAG,
                    widest(&|line| &line.vlans),
                    widest(&|line| &line.speed),
                ],
                version,
                text: String::new(),
                open: None,
                found: Vec::new(),
                list,
            }));
        }
        let Some(seen) = self.seen.as_mut().and_then(Arc::get_mut) else {
            return;
        };
        let is_new = seen.found.is_empty() || seen.text != self.filter || seen.open != self.open;
        if is_new {
            let lines = seen.list.lines.iter().enumerate();
            let found =
                lines.filter(|(_, line)| Some(&line.id) == self.open.as_ref() || line.matches(&self.filter));
            seen.found = found.map(|(rank, _)| rank).collect();
            (seen.text, seen.open) = (self.filter.clone(), self.open.clone());
        }
    }
}

impl Properties {
    pub(super) fn ports(&mut self, ui: &mut Ui, see: &See<'_>, device: &ObjectId, asks: &mut Vec<Ask>) {
        let key = (see.work, device.clone());
        if self.ports.key.as_ref() != Some(&key) {
            self.ports = Ports {
                key: Some(key.clone()),
                ..Ports::default()
            };
        }
        let changes = see.session.changes();
        if !changes {
            self.ports.checked.clear();
            (self.ports.bulk, self.ports.draft, self.ports.form) = (None, None, None);
        }
        self.ports.read(ui, see, device);
        self.first(&key);
        let waited = self.enters.clone();
        let Some(seen) = self.ports.seen.clone() else {
            return;
        };
        self.ports.holder = Holder::None;
        let count = seen.list.lines.len();
        self.summary(ui, see, &key, &seen.list, asks);
        if count == 0 {
            Note::new(Tone::Plain, details::NO_PORTS.to_owned()).show(ui, see.palette);
        } else {
            if count <= MOST_CELLS {
                ui.add_space(ROWS);
                self.front(ui, see, &key, &seen.list.lines);
            }
            if count > FEW_PORTS {
                ui.add_space(ROWS);
                self.filter(ui, see.palette, &key);
            }
            let slot = self.slot(ui, &seen);
            ui.add_space(ROWS - 3.0);
            let had = slot.is_some();
            self.table(ui, see, &key, &seen, asks);
            self.hold(ui, &seen, had);
            if let Some(slot) = slot {
                // Après la liste : elle passe dessous.
                self.pin(ui, see, &key, (&seen, slot), asks);
            }
        }
        self.first(&key);
        if let Some(Enter::At(id)) = self.enters {
            ui.memory_mut(|memory| memory.request_focus(id));
            self.enters = None;
        } else if self.enters == waited {
            // Ce qui était attendu n'est pas venu : il ne prendra pas le clavier plus tard.
            self.enters = None;
        }
    }

    /// La place de la bande des ports choisis, entre le filtre et la liste.
    fn slot(&mut self, ui: &mut Ui, seen: &Seen) -> Option<Rect> {
        if self.ports.checked.is_empty() {
            (self.ports.band, self.ports.is_pinned) = (0.0, false);
            return None;
        }
        if self.ports.band <= 0.0 {
            self.ports.band = self.measure(ui, seen).height;
        }
        ui.add_space(ROWS);
        let size = vec2(ui.available_width(), self.ports.band);
        Some(ui.allocate_space(size).1)
    }

    /// La bande vient d'apparaître ou de s'en aller au-dessus de la liste, qui l'a demandé : tout défile d'autant, et la case
    /// suivante reste sous le pointeur.
    fn hold(&mut self, ui: &mut Ui, seen: &Seen, had: bool) {
        let has = !self.ports.checked.is_empty();
        if has != had {
            let height = if has {
                self.measure(ui, seen).height
            } else {
                self.ports.band
            };
            // Dans l'image même où la bande change : défiler d'egui viendrait une image plus tard, et la liste sauterait.
            self.ports.shift = (height + ROWS) * if has { 1.0 } else { -1.0 };
            self.ports.slack = true;
            ui.ctx().request_repaint();
        }
        if self.ports.slack {
            // Une liste courte n'aurait pas de quoi défiler.
            let room = ui.clip_rect().bottom() - BODY_PAD.y - ui.cursor().top();
            ui.add_space(room.max(0.0));
        }
    }

    /// Montre la bande à sa place, ou en haut du tiroir quand sa place a défilé. Trop haute, elle cacherait la liste : elle reste chez elle.
    fn pin(
        &mut self,
        ui: &mut Ui,
        see: &See<'_>,
        key: &(Work, ObjectId),
        (seen, slot): (&Seen, Rect),
        asks: &mut Vec<Ask>,
    ) {
        let view = ui.clip_rect();
        let was_pinned = self.ports.is_pinned;
        let is_away = slot.top() < view.top();
        self.ports.is_pinned = is_away && slot.height() <= view.height() * MOST_PINNED;
        let top = if self.ports.is_pinned {
            view.top()
        } else {
            slot.top()
        };
        let place = Rect::from_min_size(pos2(slot.left(), top), vec2(slot.width(), f32::INFINITY));
        let mut child = part(ui, place, "Ports choisis");
        // Un clic entre deux boutons n'est pas pour la ligne dessous.
        child.interact(
            place.with_max_y(top + slot.height()),
            child.scope_id().with("fond"),
            Sense::CLICK,
        );
        self.band(&mut child, see, key, seen, asks);
        let height = child.min_rect().height();
        if (height - slot.height()).abs() > 0.5 && !self.ports.checked.is_empty() {
            self.ports.band = height;
            ui.ctx()
                .request_discard("la bande des ports choisis change de hauteur");
        }
        if was_pinned && is_away && !self.ports.is_pinned {
            // Elle vient de s'ouvrir sous le clavier : on va la voir chez elle.
            let whole = slot.with_max_y(slot.bottom().min(slot.top() + view.height()));
            ui.scroll_to_rect(whole, None);
        }
    }

    /// Ce que la bande couvre en haut de la liste, pour une ligne que l'on amène sous les yeux.
    pub(super) fn covered(&self) -> f32 {
        if self.ports.checked.is_empty() {
            0.0
        } else {
            self.ports.band
        }
    }

    /// Le premier arrêt du clavier est la liste ; sans port, le bouton qui en ajoute un.
    fn first(&mut self, key: &(Work, ObjectId)) {
        if self.enters != Some(Enter::First) {
            return;
        }
        let seen = self.ports.seen.as_deref();
        // Le filtre peut cacher la ligne où il était : ce sera la première que l'on voit.
        let row = seen.and_then(|seen| {
            let own = self.ports.row.as_ref();
            let own = own.and_then(|port| seen.lines().find(|line| line.id == *port));
            own.or_else(|| seen.line(0))
        });
        self.enters = Some(match row {
            Some(line) => Enter::At(row_id(key, &line.id)),
            None if !self.ports.filter.is_empty() => Enter::At(filter_id(key)),
            None => Enter::Press(details::ADD_PORT),
        });
    }

    /// « 23 libres · 5 trunks », et le bouton qui ajoute un port.
    fn summary(
        &mut self,
        ui: &mut Ui,
        see: &See<'_>,
        key: &(Work, ObjectId),
        list: &PortList,
        asks: &mut Vec<Ask>,
    ) {
        let changes = see.session.changes();
        let height = if changes { SMALL_HEIGHT } else { 18.0 };
        let (_, rect) = ui.allocate_space(vec2(ui.available_width(), height));
        let mut room = rect.width();
        if changes {
            let mut button = Button::text(details::ADD_PORT, Look::Framed)
                .with(Glyph::Plus)
                .small();
            if list.lines.len() >= MAX_INTERFACES {
                button = button.because(ui, details::TOO_MANY_PORTS);
            }
            let width = button.needs(ui);
            let place = rect.with_min_x(rect.right() - width);
            let response = self.button(ui, see.palette, (details::ADD_PORT, button), place);
            if response.clicked() {
                let device = key.1.clone();
                asks.push(Ask::Play(Command::AddPort { device }));
            }
            room -= width + BETWEEN;
        }
        if list.lines.is_empty() {
            return;
        }
        let place = Rect::from_min_size(rect.min, vec2(room, height));
        let node = ui.interact(place, ui.scope_id().with("compte"), Sense::hover());
        node.widget_info(|| WidgetInfo::labeled(Role::Label, true, &list.summary));
        clip_node(ui, &node);
        let (font, color) = (regular(SMALL), see.palette.second);
        written(ui, &list.summary, font, color, place.min, place.size());
    }

    /// Un bouton à cette place, sous un nom qui ne change pas.
    pub(super) fn button(
        &mut self,
        ui: &mut Ui,
        palette: &Palette,
        (name, button): (&'static str, Button<'_>),
        place: Rect,
    ) -> Response {
        let response = button.show(&mut part(ui, place, ("Bouton des ports", name)), palette);
        clip_node(ui, &response);
        self.own.push(response.id);
        if self.enters == Some(Enter::Press(name)) {
            self.enters = None;
            response.request_focus();
        }
        response
    }

    /// La façade : une case par port. Pleine, il est relié ; en pointillés, il est coupé.
    fn front(&mut self, ui: &mut Ui, see: &See<'_>, key: &(Work, ObjectId), lines: &[PortLine]) {
        let (height, gap, pad) = CELL;
        let width = ui.available_width();
        let widest = lines.iter().map(|line| breadth(ui, line.short(), strong(SMALL)));
        let need = widest.fold(0.0, f32::max) + pad;
        let fits = ((width + gap) / (need + gap)) as usize;
        let across = fits.clamp(ACROSS.1, ACROSS.0);
        let side = (width - gap * (across - 1) as f32) / across as f32;
        let down = lines.len().div_ceil(across);
        let (_, whole) = ui.allocate_space(vec2(width, down as f32 * (height + gap) - gap));
        let builder = UiBuilder::new()
            .max_rect(whole)
            .scope_id(Id::unique("Façade des ports"))
            .accessibility_role(Role::ListBox)
            .accessibility_label(details::FRONT);
        let ui = &mut ui.new_child(builder);
        bound_to(ui, whole.intersect(ui.clip_rect()));
        ui.ctx()
            .accesskit_node_builder(ui.unique_id(), |node| node.set_multiselectable());
        let changes = see.session.changes();
        let stop = self.ports.cell.clone();
        let stop = stop.or_else(|| lines.first().map(|line| line.id.clone()));
        let mut goes = None;
        for (rank, line) in lines.iter().enumerate() {
            let corner = vec2(
                (rank % across) as f32 * (side + gap),
                (rank / across) as f32 * (height + gap),
            );
            let cell = Rect::from_min_size(whole.min + corner, vec2(side, height));
            let id = cell_id(key, &line.id);
            let moved = arrows(ui, id, across, true);
            let is_on = self.ports.checked.contains(&line.id);
            let response = option(ui, cell, id, stop.as_ref() == Some(&line.id));
            self.own.push(id);
            named(ui, &response, line, is_on, (rank, lines.len()));
            if response.clicked() {
                self.ports.cell = Some(line.id.clone());
                ui.memory_mut(|memory| memory.request_focus(id));
                if changes {
                    self.ports.turn(&line.id);
                } else {
                    self.ports.unfold(line.id.clone());
                }
            }
            if let Some(step) = moved {
                goes = lines.get(step.from(rank, lines.len()));
            }
            self.cell(ui, see.palette, cell, (line, is_on), &response);
            if response.hovered() {
                response.on_hover_text(line.spoken());
            }
        }
        if let Some(line) = goes {
            self.ports.cell = Some(line.id.clone());
            ui.memory_mut(|memory| memory.request_focus(cell_id(key, &line.id)));
        }
    }

    fn cell(
        &self,
        ui: &Ui,
        palette: &Palette,
        rect: Rect,
        (line, is_on): (&PortLine, bool),
        response: &Response,
    ) {
        let painter = ui.painter();
        // Choisi, il a un second trait autour de lui : jamais le magenta, qui est pour le plan et le clavier.
        let inner = if is_on { rect.shrink(3.0) } else { rect };
        let (fill, ink) = match (line.is_wired, response.hovered()) {
            (true, _) => (palette.ink, palette.on_ink),
            (false, true) => (palette.active, palette.on_active),
            (false, false) => (palette.field, palette.ink),
        };
        painter.rect_filled(inner, RADIUS_TOUCH, fill);
        if line.is_disabled {
            // Coupé et relié : le fond plein reste, et les pointillés passent autour.
            let edge = if line.is_wired { rect } else { inner }.shrink(0.5);
            let corners = [
                edge.left_top(),
                edge.right_top(),
                edge.right_bottom(),
                edge.left_bottom(),
                edge.left_top(),
            ];
            let color = if line.is_wired {
                palette.surface
            } else {
                palette.border
            };
            painter.extend(Shape::dashed_line(&corners, Stroke::new(1.0, color), 3.0, 3.0));
        } else if !line.is_wired {
            let edge = Stroke::new(1.0, palette.border);
            painter.rect_stroke(inner, RADIUS_TOUCH, edge, StrokeKind::Inside);
        }
        if is_on {
            let edge = Stroke::new(2.0, palette.ink);
            painter.rect_stroke(rect, RADIUS_TOUCH, edge, StrokeKind::Inside);
        }
        let font = if is_on { strong(SMALL) } else { regular(SMALL) };
        let galley = painter.layout_no_wrap(line.short().to_owned(), font.clone(), ink);
        if galley.size().x <= inner.width() {
            painter.galley(rect.center() - galley.size() / 2.0, galley, ink);
        } else {
            let at = inner.min + vec2(2.0, 0.0);
            written(ui, line.short(), font, ink, at, inner.size() - vec2(3.0, 0.0));
        }
        focus_ring(ui, response, rect, palette);
    }

    fn filter(&mut self, ui: &mut Ui, palette: &Palette, key: &(Work, ObjectId)) {
        let (_, rect) = ui.allocate_space(vec2(ui.available_width(), SMALL_HEIGHT));
        let id = filter_id(key);
        let arrives = self.enters == Some(Enter::At(id));
        let field = Field::new(id, details::FILTER_PORTS)
            .hint(details::FILTER_PORTS)
            .room(LOUPE.0, 8.0)
            .most(MOST_SEARCHED)
            .arrives(arrives);
        let response = field.show(ui, palette, rect, &mut self.ports.filter);
        clip_node(ui, &response);
        self.own.push(id);
        let loupe = rect.left_center() + vec2(LOUPE.1, 0.0);
        Glyph::Search.paint(ui.painter(), loupe, palette.second);
        if response.has_focus() {
            self.ports.holder = Holder::Filter;
            // Bas mène à la liste, comme dans les autres recherches.
            if ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::ArrowDown)) {
                self.ports.row = None;
                self.enters = Some(Enter::First);
            }
        }
    }

    /// Ce que dit la bande, et sa hauteur tant qu'aucun champ n'y est ouvert.
    fn measure(&self, ui: &Ui, seen: &Seen) -> Measure {
        let is_on = |line: &&PortLine| self.ports.checked.contains(&line.id);
        let all = self.ports.checked.len();
        let text = details::checked(all, all.saturating_sub(seen.lines().filter(is_on).count()));
        // Le plus long des deux : couper le dernier port ne change pas la hauteur.
        let names = [details::ACCESS_FOR, details::TRUNK_FOR, details::DISABLE];
        let needs = names.map(|name| Button::text(name, Look::Framed).small().tight(true).needs(ui));
        let words = breadth(ui, &text, strong(SMALL));
        let needs = words + needs.iter().sum::<f32>() + 4.0 * BETWEEN + SMALL_HEIGHT + 2.0 * BAND.x;
        let fits = needs <= ui.available_width();
        let lines = if fits { 1.0 } else { 2.0 };
        let height = lines * SMALL_HEIGHT + (lines - 1.0) * BETWEEN + 2.0 * BAND.y;
        Measure { text, fits, height }
    }

    /// Les ports choisis, et ce que l'on peut leur faire.
    fn band(&mut self, ui: &mut Ui, see: &See<'_>, key: &(Work, ObjectId), seen: &Seen, asks: &mut Vec<Ask>) {
        let palette = see.palette;
        let chosen = self.ports.lines_chosen(seen);
        let Measure { text, fits, height } = self.measure(ui, seen);
        announce(ui, "ports choisis", ui.cursor().min, &text);

        let all_off = chosen.iter().all(|line| line.is_disabled);
        let turn = if all_off {
            details::ENABLE
        } else {
            details::DISABLE
        };
        let bulk = self.ports.bulk;
        let opens = |name, own| {
            let is_open = bulk == Some(own);
            let button = Button::text(name, Look::Framed).small().tight(true);
            (name, button.open(is_open).expands(is_open))
        };
        let buttons = [
            opens(details::ACCESS_FOR, Bulk::Access),
            opens(details::TRUNK_FOR, Bulk::Trunk),
            (turn, Button::text(turn, Look::Framed).small().tight(true)),
        ];
        let widths = [0, 1, 2].map(|rank: usize| buttons[rank].1.needs(ui));
        let whole: f32 = widths.iter().sum::<f32>() + 2.0 * BETWEEN;
        let width = ui.available_width() - 2.0 * BAND.x;

        // Le fond se peint une fois sa hauteur connue : un champ peut s'ouvrir dessous.
        let under = ui.painter().add(Shape::Noop);
        let (_, head) = ui.allocate_space(vec2(ui.available_width(), height));
        let inner = head.shrink2(BAND);
        let (font, color) = (strong(SMALL), palette.on_active);
        let first = Rect::from_min_size(inner.min, vec2(width, SMALL_HEIGHT));
        written(
            ui,
            &text,
            font,
            color,
            first.min,
            vec2(width - SMALL_HEIGHT - BETWEEN, SMALL_HEIGHT),
        );
        let cross = first.with_min_x(first.right() - SMALL_HEIGHT);
        let button = Button::glyph(details::UNCHECK, Glyph::Close)
            .height(SMALL_HEIGHT)
            .width(SMALL_HEIGHT)
            .framed();
        let response = self.button(ui, palette, (details::UNCHECK, button), cross);
        if response.clicked() {
            asks.extend(self.leave(ui.ctx(), 0).map(Ask::Write));
            self.ports.checked.clear();
            (self.ports.bulk, self.ports.draft, self.ports.offers) = (None, None, false);
            self.enters = Some(Enter::First);
        }
        let mut left = if fits {
            cross.left() - BETWEEN - whole
        } else {
            inner.left()
        };
        let top = if fits {
            inner.top()
        } else {
            inner.bottom() - SMALL_HEIGHT
        };
        for (rank, ((name, button), width)) in buttons.into_iter().zip(widths).enumerate() {
            let place = Rect::from_min_size(pos2(left, top), vec2(width, SMALL_HEIGHT));
            left += width + BETWEEN;
            let response = self.button(ui, palette, (name, button), place);
            if !response.clicked() {
                continue;
            }
            let own = [Some(Bulk::Access), Some(Bulk::Trunk), None][rank];
            if own.is_some() {
                asks.extend(self.leave(ui.ctx(), 0).map(Ask::Write));
                self.ports.bulk = own.filter(|own| bulk != Some(*own));
                (self.ports.draft, self.ports.form) = (None, None);
                if let Some(field) = self.bulk_field() {
                    self.enters = Some(Enter::Own(field));
                }
            } else {
                asks.push(Ask::Play(Command::SetPorts {
                    device: key.1.clone(),
                    ports: chosen.iter().map(|line| line.id.clone()).collect(),
                    setting: PortSetting::Disabled(!all_off),
                }));
            }
        }
        let more = Rect::from_min_size(
            pos2(inner.left(), head.bottom()),
            vec2(inner.width(), f32::INFINITY),
        );
        let mut child = part(ui, more, "Sous les ports choisis");
        self.bulk(&mut child, see, key, asks);
        let mut all = head;
        if child.min_rect().height() > 0.0 {
            all.max.y = child.min_rect().bottom() + BAND.y + 2.0;
            ui.advance_cursor_after_rect(all);
        }
        let fill = Shape::rect_filled(all, RADIUS_TOUCH, palette.active);
        ui.painter().set(under, fill);
    }

    /// Le champ des ports choisis, s'il est ouvert. Il reste le même quand le choix change.
    pub(super) fn bulk_field(&self) -> Option<Entry> {
        Some(match self.ports.bulk? {
            Bulk::Access => Entry::PortsAccess([].into()),
            Bulk::Trunk => Entry::PortsTrunk([].into()),
        })
    }

    fn table(
        &mut self,
        ui: &mut Ui,
        see: &See<'_>,
        key: &(Work, ObjectId),
        seen: &Seen,
        asks: &mut Vec<Ask>,
    ) {
        let columns = columns(ui.available_width(), seen.widest, see.session.changes());
        self.head_row(ui, see, seen, &columns);
        if seen.found.is_empty() {
            ui.add_space(6.0);
            Note::new(Tone::Plain, details::NO_PORT_FOUND.to_owned()).show(ui, see.palette);
            return;
        }
        let builder = UiBuilder::new()
            .scope_id(Id::unique("Liste des ports"))
            .accessibility_role(Role::ListBox)
            .accessibility_label("Ports");
        ui.scope_builder(builder, |ui| {
            let open = self.ports.open.clone();
            let open = open.and_then(|port| {
                let rank = seen.lines().position(|line| line.id == port)?;
                Some((rank, port))
            });
            let count = seen.found.len();
            let end = open.as_ref().map_or(count, |(rank, _)| rank + 1);
            let top = ui.cursor().top();
            self.lines(ui, see, key, (seen, &columns), 0..end, asks);
            if let Some((_, port)) = open {
                self.unfolded(ui, see, key, &port, asks);
                if std::mem::take(&mut self.ports.reveals) {
                    let head = top + (end - 1) as f32 * ROW;
                    let head = head - self.covered();
                    let whole = Rect::from_x_y_ranges(ui.max_rect().x_range(), head..=ui.cursor().top());
                    // Plus haut que le tiroir, c'est son début qui compte.
                    let room = ui.clip_rect().height();
                    ui.scroll_to_rect(whole.with_max_y(whole.bottom().min(whole.top() + room)), None);
                }
                self.lines(ui, see, key, (seen, &columns), end..count, asks);
            }
            bound_to(ui, ui.min_rect().intersect(ui.clip_rect()));
            ui.ctx()
                .accesskit_node_builder(ui.unique_id(), |node| node.set_multiselectable());
        });
    }

    /// Les titres, et la case qui choisit tout ce que le filtre montre.
    fn head_row(&mut self, ui: &mut Ui, see: &See<'_>, seen: &Seen, columns: &Columns) {
        let palette = see.palette;
        let (_, rect) = ui.allocate_space(vec2(ui.available_width(), ROW));
        let on = seen.lines().filter(|line| self.ports.checked.contains(&line.id));
        let on = on.count();
        if columns.check > 0.0 && !seen.found.is_empty() {
            let place = rect.with_max_x(rect.left() + columns.check);
            let response = ui.interact(place, Id::unique(details::ALL_PORTS), Sense::click());
            self.own.push(response.id);
            let is_all = on == seen.found.len();
            response.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, is_all, details::ALL_PORTS));
            if on > 0 && !is_all {
                ui.ctx().accesskit_node_builder(response.id, |node| {
                    node.set_toggled(Toggled::Mixed);
                });
            }
            clip_node(ui, &response);
            let square = check(
                ui,
                palette,
                place,
                (is_all, on > 0),
                (response.hovered(), palette.ink),
            );
            focus_ring(ui, &response, square, palette);
            if response.clicked() {
                for line in seen.lines() {
                    if is_all {
                        self.ports.checked.remove(&line.id);
                    } else {
                        self.ports.checked.insert(line.id.clone());
                    }
                }
            }
            response.on_hover_text(details::ALL_PORTS);
        }
        for (rank, (left, width)) in columns.places(rect).into_iter().enumerate() {
            let at = pos2(left, rect.top());
            if width > 0.0 {
                let text = details::COLUMNS[rank];
                written(ui, text, regular(SMALL), palette.second, at, vec2(width, ROW));
            }
        }
        let line = Stroke::new(1.0, palette.border);
        ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, line);
    }

    /// Des lignes qui se suivent. Seules celles que l'on voit se dessinent, et celle qui a le clavier.
    fn lines(
        &mut self,
        ui: &mut Ui,
        see: &See<'_>,
        key: &(Work, ObjectId),
        (seen, columns): (&Seen, &Columns),
        range: Range<usize>,
        asks: &mut Vec<Ask>,
    ) {
        if range.is_empty() {
            return;
        }
        let (_, whole) = ui.allocate_space(vec2(ui.available_width(), ROW * range.len() as f32));
        let clip = ui.clip_rect();
        let at = |y: f32| ((y - whole.top()) / ROW).floor().max(0.0) as usize + range.start;
        let shown = at(clip.top())..(at(clip.bottom()) + 1).min(range.end);
        let stop = self.ports.row.as_ref();
        let stop = stop.and_then(|port| seen.lines().position(|line| line.id == *port));
        let stop = stop.unwrap_or(0);
        let apart = Some(stop).filter(|stop| range.contains(stop) && !shown.contains(stop));
        let mut goes = None;
        for rank in shown.chain(apart) {
            let Some(line) = seen.line(rank).filter(|_| range.contains(&rank)) else {
                continue;
            };
            let top = whole.top() + (rank - range.start) as f32 * ROW;
            let rect = Rect::from_min_size(pos2(whole.left(), top), vec2(whole.width(), ROW));
            let id = row_id(key, &line.id);
            let moved = arrows(ui, id, 1, false);
            if let Some(step) = moved {
                goes = Some(step.from(rank, seen.found.len()));
            }
            self.line(
                ui,
                see,
                (rect, id),
                (line, columns),
                (rank, seen.found.len(), stop),
                asks,
            );
        }
        if let Some(line) = goes.and_then(|rank| seen.line(rank)) {
            self.ports.row = Some(line.id.clone());
            self.enters = Some(Enter::At(row_id(key, &line.id)));
            // Elle n'est peut-être pas encore dessinée.
            let rank = goes.unwrap_or_default();
            let top = whole.top() + (rank as f32 - range.start as f32) * ROW;
            let place = Rect::from_min_size(pos2(whole.left(), top), vec2(whole.width(), ROW));
            let place = place.expand2(vec2(0.0, 4.0));
            ui.scroll_to_rect(place.with_min_y(place.top() - self.covered()), None);
            ui.ctx().request_repaint();
        }
    }

    fn line(
        &mut self,
        ui: &mut Ui,
        see: &See<'_>,
        (rect, id): (Rect, Id),
        (line, columns): (&PortLine, &Columns),
        (rank, count, stop): (usize, usize, usize),
        asks: &mut Vec<Ask>,
    ) {
        let palette = see.palette;
        let is_on = self.ports.checked.contains(&line.id);
        let is_open = self.ports.open.as_ref() == Some(&line.id);
        let takes = see.session.changes();
        let checks = ui.memory(|memory| memory.has_focus(id))
            && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Space));
        let response = option(ui, rect, id, rank == stop);
        self.own.push(id);
        named(ui, &response, line, is_on, (rank, count));
        ui.ctx()
            .accesskit_node_builder(id, |node| node.set_expanded(is_open));
        let (ink, second) = if is_on {
            ui.painter().rect_filled(rect, 0, palette.active);
            (palette.on_active, palette.on_active)
        } else {
            if response.hovered() {
                palette.hover(ui.painter(), rect);
            }
            (palette.ink, palette.second)
        };
        if checks && takes {
            self.ports.turn(&line.id);
        } else if checks || response.clicked() {
            self.ports.row = Some(line.id.clone());
            ui.memory_mut(|memory| memory.request_focus(id));
            if is_open {
                self.ports.open = None;
            } else {
                self.ports.unfold(line.id.clone());
            }
            ui.ctx().request_repaint();
        }
        if columns.check > 0.0 {
            let place = rect.with_max_x(rect.left() + columns.check);
            let own = ui.interact(place, id.with("case"), Sense::CLICK);
            let name = format!("Choisir le port {}", line.name);
            own.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, is_on, &name));
            clip_node(ui, &own);
            check(ui, palette, place, (is_on, is_on), (own.hovered(), ink));
            if own.clicked() {
                self.ports.row = Some(line.id.clone());
                self.ports.turn(&line.id);
            }
        }
        let places = columns.places(rect);
        let center = pos2(places[0].0 - DOT.1 + DOT.0 + 1.0, rect.center().y);
        if line.is_disabled {
            Glyph::Close.paint_in(ui.painter(), center, 11.0, second);
        } else if line.is_wired {
            ui.painter().circle_filled(center, DOT.0, ink);
        } else {
            let edge = Stroke::new(1.2, second);
            ui.painter().circle_stroke(center, DOT.0 - 0.6, edge);
        }
        let (link, more) = line.link();
        let more = if more > 0 {
            format!(" et {more}")
        } else {
            String::new()
        };
        let link = match link {
            details::ABSENT if line.is_disabled => details::DISABLED,
            link => link,
        };
        let or_absent = |text| {
            if str::is_empty(text) {
                details::ABSENT
            } else {
                text
            }
        };
        let texts = [
            &*line.name,
            or_absent(line.mode_name()),
            or_absent(&line.vlans),
            or_absent(&line.speed),
            &format!("{link}{more}"),
        ];
        let is_far = !line.towards.is_empty();
        let mut is_cut = false;
        for (rank, ((left, width), text)) in places.into_iter().zip(texts).enumerate() {
            if width <= 0.0 {
                continue;
            }
            let font = if rank == 0 && is_open {
                strong(SMALL)
            } else {
                regular(SMALL)
            };
            let color = if text == details::ABSENT { second } else { ink };
            let needs = breadth(ui, text, font.clone());
            let at = pos2(left, rect.top());
            if rank == 1 && !matches!(line.mode, None | Some(kyf_app::model::PortMode::Access)) {
                // Ce qui porte plusieurs VLAN se repère sans lire.
                let size = vec2(breadth(ui, text, strong(SMALL)) + 2.0 * TAG, 19.0);
                let place = Rect::from_min_size(pos2(left, rect.center().y - size.y / 2.0), size);
                let edge = Stroke::new(1.0, color);
                ui.painter()
                    .rect_stroke(place, RADIUS_TOUCH, edge, StrokeKind::Inside);
                written(ui, text, strong(SMALL), color, place.min + vec2(TAG, 0.0), size);
                continue;
            }
            is_cut |= needs > width;
            // La fin du nom dit quel port c'est : c'est le milieu qui s'en va.
            let short = (rank == 0).then(|| shortened(ui, text, width, &font)).flatten();
            let shown = short.as_deref().unwrap_or(text);
            written(ui, shown, font, color, at, vec2(width, ROW));
            if rank == 4 && is_far {
                let shown = needs.min(width);
                let under = rect.center().y + 7.5;
                ui.painter()
                    .hline(left..=left + shown, under, Stroke::new(1.0, color));
                let place = Rect::from_min_size(at, vec2(shown, ROW));
                let own = ui.interact(place, id.with("lien"), Sense::CLICK);
                own.widget_info(|| WidgetInfo::labeled(Role::Link, true, format!("Aller à {text}")));
                clip_node(ui, &own);
                let own = own.on_hover_cursor(CursorIcon::PointingHand);
                if own.clicked() {
                    let to = line.towards.first().map(|end| end.device.clone());
                    asks.extend(to.map(Ask::Go));
                }
            }
        }
        let at = pos2(rect.right() - CHEVRON / 2.0, rect.center().y);
        // Pas la flèche de la police : à côté du lien, elle dirait que la ligne mène à l'autre bout.
        let (long, wide) = (4.0, 2.0);
        let points = if is_open {
            [vec2(-long, -wide), vec2(0.0, wide), vec2(long, -wide)]
        } else {
            [vec2(-wide, -long), vec2(wide, 0.0), vec2(-wide, long)]
        };
        let points = points.map(|by| at + by).to_vec();
        ui.painter().add(Shape::line(points, Stroke::new(1.5, second)));
        if !is_open {
            let edge = Stroke::new(1.0, palette.rule);
            ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, edge);
        }
        focus_ring(ui, &response, rect.shrink(2.0), palette);
        if is_cut {
            response.on_hover_text(line.spoken());
        }
    }
}

/// Une ligne ou une case qui se touche. Un seul arrêt du clavier pour toute la liste ; un clic n'en fait pas un de plus.
fn option(ui: &Ui, rect: Rect, id: Id, is_stop: bool) -> Response {
    let is_stop = is_stop || ui.memory(|memory| memory.has_focus(id));
    let sense = if is_stop { Sense::click() } else { Sense::CLICK };
    ui.interact(rect, id, sense)
}

/// Ce qu'en dit le lecteur d'écran.
fn named(ui: &Ui, response: &Response, line: &PortLine, is_on: bool, (rank, count): (usize, usize)) {
    let spoken = line.spoken();
    response.widget_info(|| WidgetInfo::selected(Role::ListBoxOption, true, is_on, &spoken));
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.clear_toggled();
        node.set_selected(is_on);
        node.set_position_in_set(rank + 1);
        node.set_size_of_set(count);
    });
    clip_node(ui, response);
}

/// Où mène une touche, depuis une ligne.
enum Step {
    By(isize),
    First,
    Last,
}

impl Step {
    fn from(&self, rank: usize, count: usize) -> usize {
        let last = count.saturating_sub(1);
        match self {
            Self::By(by) => rank.saturating_add_signed(*by).min(last),
            Self::First => 0,
            Self::Last => last,
        }
    }
}

/// Les flèches, Début et Fin, prises à l'objet qui a le clavier. `across` : combien en saute une flèche verticale.
fn arrows(ui: &Ui, id: Id, across: usize, is_grid: bool) -> Option<Step> {
    if !ui.memory(|memory| memory.has_focus(id)) {
        return None;
    }
    let filter = EventFilter {
        horizontal_arrows: is_grid,
        vertical_arrows: true,
        ..EventFilter::default()
    };
    ui.memory_mut(|memory| memory.set_focus_lock_filter(id, filter));
    let across = across as isize;
    let keys = [
        (Key::ArrowDown, Step::By(across)),
        (Key::ArrowUp, Step::By(-across)),
        (Key::PageDown, Step::By(10 * across)),
        (Key::PageUp, Step::By(-10 * across)),
        (Key::Home, Step::First),
        (Key::End, Step::Last),
        (Key::ArrowRight, Step::By(1)),
        (Key::ArrowLeft, Step::By(-1)),
    ];
    let count = if is_grid { keys.len() } else { keys.len() - 2 };
    let mut keys = keys.into_iter().take(count);
    ui.input_mut(|input| keys.find(|(key, _)| input.consume_key(Modifiers::NONE, *key)))
        .map(|(_, step)| step)
}

/// Une case à cocher au milieu de cette place : cochée, ou un trait si seule une partie l'est. Rend son carré.
fn check(
    ui: &Ui,
    palette: &Palette,
    place: Rect,
    (is_on, is_some): (bool, bool),
    (is_hovered, ink): (bool, Color32),
) -> Rect {
    let center = pos2(place.left() + BOX / 2.0 + 1.0, place.center().y);
    let square = Rect::from_center_size(center, Vec2::splat(BOX));
    let fill = if is_on { palette.ink } else { palette.field };
    let edge = Stroke::new(
        if is_hovered { 2.0 } else { 1.0 },
        if is_on { ink } else { palette.border },
    );
    ui.painter()
        .rect(square, RADIUS_TOUCH, fill, edge, StrokeKind::Inside);
    if is_on {
        Glyph::Check.paint_in(ui.painter(), center, BOX - 2.0, palette.on_ink);
    } else if is_some {
        let line = Stroke::new(2.0, palette.ink);
        ui.painter()
            .hline(center.x - 4.0..=center.x + 4.0, center.y, line);
    }
    square
}

/// Partage la largeur : le nom et les VLAN ont ce qu'il leur faut tant que le lien se lit.
fn columns(width: f32, [name, mode, vlans, speed]: [f32; 4], changes: bool) -> Columns {
    let check = if changes { CHECK } else { 0.0 };
    let mode = mode.max(TITLE);
    let speed = if width >= WIDE && speed > 0.0 {
        speed.max(TITLE)
    } else {
        0.0
    };
    // Un nom et des VLAN entiers valent mieux que le débit, qui se lit dans le port déplié.
    let fixed = check + DOT.1 + mode + 4.0 * BETWEEN + CHEVRON + LINK;
    let needs = fixed + name.min(NAME.1) + vlans.min(LINK) + speed;
    let speed = if needs > width { 0.0 } else { speed };
    let gaps = if speed > 0.0 { 4.0 } else { 3.0 } * BETWEEN;
    let rest = width - check - DOT.1 - mode - speed - gaps - CHEVRON - LINK;
    let name = name.clamp(NAME.0, NAME.1).min((rest - TITLE).max(NAME.0));
    let vlans = vlans.max(TITLE).min((rest - name).max(TITLE));
    Columns {
        check,
        name,
        mode,
        vlans,
        speed,
        link: LINK + (rest - name - vlans),
    }
}

impl Columns {
    /// Le bord gauche et la largeur de chaque colonne d'une ligne. Une largeur nulle : elle ne se montre pas.
    fn places(&self, row: Rect) -> [(f32, f32); 5] {
        let mut left = row.left() + self.check + DOT.1;
        [self.name, self.mode, self.vlans, self.speed, self.link].map(|width| {
            let place = (left, width);
            if width > 0.0 {
                left += width + BETWEEN;
            }
            place
        })
    }
}
