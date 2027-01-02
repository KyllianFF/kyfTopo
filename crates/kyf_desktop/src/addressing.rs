//! « Adressage » (planche 2R) : en bas de la fenêtre, le plan au-dessus. Les plages du schéma, qui a quelle adresse, et la prochaine libre.
//!
//! Il lit, et n'écrit rien lui-même : choisir une adresse ne change que ce qui est choisi sur le plan, la page et la vue. Le calcul est à
//! [`kyf_app::addressing`], sur un autre fil.

mod detail;
mod panel;
mod reader;
mod rows;
mod table;

use crate::bar::{Bars, EDGE, FOOTER, MEDIUM};
use crate::drawer::{Room, low};
use crate::review::edits;
use crate::strip::HEIGHT as TABS;
use eframe::egui::{Context, Event, Id, Key, Modifiers, Rect, Ui, pos2, vec2};
use kyf_app::addressing::{Addressing, Line, Opened, Subnet, texts};
use kyf_app::files::Work;
use kyf_app::model::{ObjectId, VlanId};
use kyf_app::session::Session;
pub use reader::Compute;
use reader::Reader;
use rows::Rows;
use std::net::IpAddr;
use std::sync::Arc;

/// Sa largeur, au plus : une ligne plus longue se suit mal des yeux.
const WIDEST: f32 = 1600.0;
/// Sa hauteur sous la barre des outils : la part de la fenêtre, puis au moins et au plus.
const HIGH: (f32, f32, f32) = (0.44, 240.0, 460.0);
/// De quoi montrer sept lignes du tableau.
const SEVEN: f32 = 326.0;
/// Moins haute, la fenêtre n'a pas la place du plan, de la barre des outils et de lui : il la couvre.
const SHORT: f32 = 520.0;
/// À partir de cette largeur, la plage ouverte est à côté du tableau.
const BESIDE: f32 = 1160.0;

/// Où il se pose dans cette fenêtre.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    rect: Rect,
    /// Ce qu'il prend en bas quand il n'a pas toute la hauteur, sa marge comprise.
    reserve: f32,
    /// Sur toute la largeur, à la place de la barre des outils.
    is_below: bool,
    /// Deux lignes par plage.
    is_narrow: bool,
    /// La plage ouverte est à côté du tableau.
    has_side: bool,
}

impl Place {
    fn new(all: Rect, bars: &Bars, is_full: bool) -> Self {
        let is_narrow = all.width() < MEDIUM;
        if is_narrow || all.height() < SHORT {
            let half = low(all);
            return Self {
                rect: if is_full {
                    half.with_min_y(all.top() + TABS)
                } else {
                    half
                },
                reserve: half.height(),
                is_below: true,
                is_narrow,
                has_side: false,
            };
        }
        let width = (all.width() - 2.0 * EDGE).min(WIDEST).round();
        let (share, least, most) = HIGH;
        // Sept lignes, si le plan garde plus de la moitié de la fenêtre.
        let seven = SEVEN.min(0.47 * all.height());
        let height = (share * all.height()).max(seven).round().clamp(least, most);
        let bottom = all.bottom() - FOOTER - EDGE;
        let top = if is_full {
            all.top() + bars.top()
        } else {
            bottom - height
        };
        let left = (all.center().x - width / 2.0).round();
        Self {
            rect: Rect::from_min_max(pos2(left, top), pos2(left + width, bottom)),
            reserve: height + EDGE,
            is_below: false,
            is_narrow,
            has_side: width >= BESIDE,
        }
    }
}

/// Ce qu'il demande.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    /// Le fermer.
    Close {
        /// Au clavier : il revient au plan.
        by_key: bool,
    },
    /// Choisir cet équipement, et y aller.
    Choose(ObjectId),
    /// Copier cette adresse.
    Copy(IpAddr),
    /// Copier toutes les plages.
    CopyTable,
    /// Ouvrir « VLAN du schéma ».
    Vlans,
}

/// Où va le clavier.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Enter {
    Table,
    Detail,
    Search,
}

/// Ce que montrent les lignes du détail.
#[derive(Clone, Debug, PartialEq, Eq)]
enum What {
    Opened(Opened),
    Found(String),
}

/// Les lignes du détail. Elles ne se refont que si ce qu'elles montrent change.
struct Lines {
    of: Arc<Addressing>,
    what: What,
    all: Vec<Line>,
    /// Le nombre de signes de la plus longue adresse, en IPv6.
    longest: usize,
    /// Change avec elles.
    stamp: u64,
}

/// La ligne choisie, pour la retrouver quand son rang change.
#[derive(Clone, PartialEq, Eq)]
struct Mark {
    address: Option<IpAddr>,
    device: Option<ObjectId>,
    port: Option<ObjectId>,
}

/// Le panneau, d'une image à l'autre. Rien n'en est gardé d'un lancement à l'autre.
#[derive(Default)]
pub struct Panel {
    is_open: bool,
    /// Toute la hauteur.
    is_full: bool,
    /// Sa place, quand il se voit.
    place: Option<Place>,
    /// Ce qu'il prenait en bas à l'image d'avant.
    reserve: f32,
    reader: Reader,
    /// Ce qu'il montre.
    shown: Option<Arc<Addressing>>,
    /// Le tableau : où il en est, et la ligne où l'on est. Celle d'après la dernière plage est « Hors de leur plage ».
    table: Rows,
    row: usize,
    /// De quoi retrouver cette plage.
    range: Option<(Subnet, Option<VlanId>)>,
    columns: table::Kept,
    /// La plage ouverte a pris la place du tableau. À côté de lui, elle se voit toujours.
    is_inside: bool,
    detail: Rows,
    lines: Option<Lines>,
    line: Option<usize>,
    mark: Option<Mark>,
    stamps: u64,
    /// Ce que l'on cherche.
    text: String,
    /// En fenêtre étroite, le champ a pris la place du titre.
    searches: bool,
    enters: Option<Enter>,
    /// Le cadre du clavier se montre.
    rings: bool,
    /// Ce que dit le lecteur d'écran.
    said: String,
    /// Ses boutons et son champ, à la dernière image.
    own: Vec<Id>,
    /// Le dernier appui de la souris était sur lui.
    is_pressed: bool,
    /// Une adresse vient d'être choisie : le clavier lui reste.
    returns: bool,
    /// Il s'ouvre sur cette adresse de cet équipement, dès que le calcul la connaît.
    sought: Option<(ObjectId, IpAddr)>,
}

/// Le nom du tableau pour egui, puis celui du détail et du champ.
fn table_id() -> Id {
    Id::unique("Plages de l'adressage")
}

fn detail_id() -> Id {
    Id::unique("Adresses d'une plage")
}

fn search_id() -> Id {
    Id::unique("Chercher une adresse")
}

impl Panel {
    /// Vrai s'il est ouvert, même si une tuile ou un câble en main prend sa place un instant.
    pub fn is_open(&self) -> bool {
        self.is_open
    }

    /// Vrai s'il se voit.
    pub fn is_shown(&self) -> bool {
        self.place.is_some()
    }

    /// Sa place dans une fenêtre étroite, comme celle du tiroir. `None` s'il est sous la barre des outils, ou fermé.
    pub fn room(&self) -> Option<Room> {
        let place = self.place.filter(|place| place.is_below)?;
        Some(Room {
            rect: place.rect.with_min_y(place.rect.bottom() - place.reserve),
            is_below: true,
            opens_alone: false,
        })
    }

    /// De combien il pousse la barre des outils.
    pub fn raises(&self) -> f32 {
        let place = self.place.filter(|place| !place.is_below);
        place.map_or(0.0, |place| place.reserve)
    }

    /// Vrai s'il couvre le plan.
    pub fn covers(&self) -> bool {
        self.is_full && self.place.is_some()
    }

    /// Vrai si sa hauteur vient de changer : tout le plan, s'il se voyait, se cadre de nouveau.
    pub fn moves(&mut self) -> bool {
        let now = self.place.map_or(0.0, |place| place.reserve);
        std::mem::replace(&mut self.reserve, now) != now
    }

    /// Vrai si cet objet d'egui est à lui.
    pub fn holds(&self, id: Id) -> bool {
        id == table_id() || id == detail_id() || self.own.contains(&id)
    }

    /// Vrai si ce qu'il montre, ou ce que l'onglet « Réseau » en montre, est bien ce schéma. Vrai aussi si personne ne regarde. Pour les
    /// essais.
    pub fn is_settled(&self, session: &Session) -> bool {
        !self.is_open && !self.reader.is_wanted() || !self.is_late(session)
    }

    /// Vrai si le calcul de ce schéma n'est pas encore là. Faux s'il a échoué : il ne viendra pas.
    pub fn is_late(&self, session: &Session) -> bool {
        !self.reader.is_settled(session.version())
    }

    /// Calcule autrement, pour les essais.
    pub fn set_compute(&mut self, compute: Compute) {
        self.reader.compute = compute;
    }

    /// Combien de calculs ont été lancés. Pour les essais.
    pub fn runs(&self) -> usize {
        self.reader.runs
    }

    /// Ce qu'il sait de ce schéma, s'il est à jour.
    pub fn known(&self, session: &Session) -> Option<&Arc<Addressing>> {
        self.reader.fresh(session.version())
    }

    /// L'ouvre. `rings` : on est venu au clavier, et son cadre se montre.
    pub fn open(&mut self, rings: bool) {
        if !self.is_open {
            self.forget();
        }
        (self.is_open, self.enters, self.rings) = (true, Some(Enter::Table), rings);
    }

    /// Va à l'adresse de cet équipement : sa plage s'ouvre, et sa ligne est choisie. Le plan ne bouge pas.
    pub fn seek(&mut self, device: ObjectId, address: IpAddr) {
        self.sought = Some((device, address));
    }

    /// La cherche dans ce qui se montre. `is_last` : rien de plus récent ne viendra.
    fn find(&mut self, is_last: bool) {
        let Some(((device, address), own)) = self.sought.clone().zip(self.shown.clone()) else {
            return;
        };
        let outside = own.ranges.len();
        // Sinon dans ce qui n'est dans aucune plage.
        let rows = own.range_of(address).into_iter();
        let rows = rows.chain((rows_of(&own) > outside).then_some(outside));
        let mut found = rows.filter_map(|row| {
            let opened = if row < outside {
                Opened::Range(row)
            } else {
                Opened::Outside
            };
            let rank = own.lines(opened).into_iter().position(|line| {
                let spot = own.spot(line);
                line.is_stop() && spot.address == Some(address) && spot.device == Some(&device)
            });
            Some((row, rank?))
        });
        let found = found.next().filter(|_| self.text.trim().is_empty());
        if found.is_some() || is_last {
            self.sought = None;
        }
        let Some((row, rank)) = found else { return };
        self.stand(row);
        self.refresh();
        // Il est déjà choisi sur le plan.
        let _ = self.choose(rank);
        self.table.reveal(row);
        if !self.views().1 {
            self.enters = Some(Enter::Detail);
        }
    }

    /// Le ferme.
    pub fn close(&mut self) {
        (self.is_open, self.is_full, self.enters) = (false, false, None);
    }

    /// Un clic ailleurs : le clavier y reste.
    pub fn stay_out(&mut self) {
        (self.enters, self.sought) = (None, None);
    }

    fn forget(&mut self) {
        (self.row, self.range, self.is_inside, self.line, self.mark) = (0, None, false, None, None);
        (self.shown, self.lines, self.enters) = (None, None, None);
        self.sought = None;
        (self.is_full, self.searches) = (false, false);
        self.table.reset();
        self.detail.reset();
        self.text.clear();
        self.said.clear();
        self.own.clear();
    }

    /// Au début d'une image : décide s'il se voit et où, et fait avancer le calcul. `carries` : une tuile ou un câble est en main ; sans la
    /// place des deux, il s'efface. `is_read` : l'onglet « Réseau » se sert aussi du calcul.
    pub fn settle(
        &mut self,
        ui: &Ui,
        bars: &Bars,
        seen: Option<(Work, &Session)>,
        (carries, is_read): (bool, bool),
    ) {
        if !self.is_open {
            self.forget();
        }
        let place = Place::new(ui.max_rect(), bars, self.is_full);
        let has_room = !(place.is_below && carries);
        self.place = (self.is_open && has_room && seen.is_some()).then_some(place);
        let Some((work, session)) = seen else { return };
        self.reader.turn(ui.ctx(), work, session, self.is_open || is_read);
        if !self.is_open {
            return;
        }
        let found = self.reader.found();
        let is_same = match (found, &self.shown) {
            (Some(found), Some(shown)) => Arc::ptr_eq(found, shown),
            (None, None) => true,
            _ => false,
        };
        if !is_same {
            self.shown = found.cloned();
            self.arrive();
        } else if self.reader.has_failed() {
            self.said = texts::FAILED.to_owned();
        }
        self.refresh();
        self.find(!self.is_late(session));
    }

    /// Un résultat vient d'arriver, ou de partir avec son schéma : retrouve la plage où l'on en était.
    fn arrive(&mut self) {
        let Some(own) = self.shown.clone() else {
            (self.row, self.range, self.is_inside) = (0, None, false);
            (self.line, self.mark) = (None, None);
            return;
        };
        let (subnet, number) = self.range.unzip();
        let same = own.ranges.iter().position(|range| {
            Some(range.subnet) == subnet && Some(range.vlan.as_ref().map(|vlan| vlan.number)) == number
        });
        let last = rows_of(&own).saturating_sub(1);
        self.stand(same.unwrap_or(self.row.min(last)));
    }

    /// On en est à cette ligne du tableau.
    fn stand(&mut self, row: usize) {
        let Some(own) = &self.shown else { return };
        self.row = row;
        let range = own.ranges.get(row);
        self.range = range.map(|range| (range.subnet, range.vlan.as_ref().map(|vlan| vlan.number)));
    }

    /// Ce que montre le détail.
    fn wants(&self) -> Option<What> {
        let own = self.shown.as_ref()?;
        let text = self.text.trim();
        if !text.is_empty() {
            return Some(What::Found(text.to_owned()));
        }
        if self.row >= rows_of(own) {
            return None;
        }
        Some(What::Opened(if self.row < own.ranges.len() {
            Opened::Range(self.row)
        } else {
            Opened::Outside
        }))
    }

    /// Refait les lignes du détail si ce qu'elles montrent a changé.
    fn refresh(&mut self) {
        let Some((own, what)) = self.shown.clone().zip(self.wants()) else {
            self.lines = None;
            return;
        };
        let before = self.lines.as_ref();
        let is_same_what = before.is_some_and(|lines| lines.what == what);
        if is_same_what && before.is_some_and(|lines| Arc::ptr_eq(&lines.of, &own)) {
            return;
        }
        let all = match &what {
            What::Opened(opened) => own.lines(*opened),
            What::Found(text) => own.search(text),
        };
        if !is_same_what {
            (self.line, self.mark) = (None, None);
            self.detail.reset();
        }
        // Le même contenu après un changement du schéma : la ligne choisie se retrouve, où qu'elle soit.
        let same = self.mark.as_ref().and_then(|mark| {
            all.iter().position(|line| {
                let spot = own.spot(*line);
                line.is_stop()
                    && spot.address == mark.address
                    && spot.device == mark.device.as_ref()
                    && spot.port == mark.port.as_ref()
            })
        });
        self.line = same;
        if same.is_none() {
            self.mark = None;
        }
        self.said = match &what {
            What::Found(text) => {
                let first = all.first().and_then(|line| own.tell(*line, text));
                first.map_or_else(String::new, |told| told.spoken())
            }
            What::Opened(_) => String::new(),
        };
        self.stamps += 1;
        self.lines = Some(Lines {
            longest: detail::longest(&own, &all),
            of: own,
            what,
            all,
            stamp: self.stamps,
        });
    }

    /// Vrai si le détail se voit, et vrai si le tableau se voit.
    fn views(&self) -> (bool, bool) {
        let finds = !self.text.trim().is_empty();
        let has_side = self.place.is_some_and(|place| place.has_side);
        (
            finds || has_side || self.is_inside,
            !finds && (has_side || !self.is_inside),
        )
    }

    /// Ouvre cette ligne du tableau : le clavier va à ses adresses.
    fn enter(&mut self, row: usize) {
        self.stand(row);
        self.is_inside = true;
        self.refresh();
        self.enters = Some(Enter::Detail);
    }

    /// Revient au tableau.
    fn back(&mut self) {
        self.is_inside = false;
        (self.line, self.mark) = (None, None);
        self.detail.reset();
        self.table.reveal(self.row);
        self.enters = Some(Enter::Table);
    }

    /// Ne cherche plus rien.
    fn stop_searching(&mut self) {
        self.text.clear();
        self.searches = false;
        self.refresh();
        self.enters = Some(if self.views().1 {
            Enter::Table
        } else {
            Enter::Detail
        });
    }

    /// Cette ligne du détail est choisie. Rend l'équipement où elle mène.
    fn choose(&mut self, rank: usize) -> Option<Ask> {
        let lines = self.lines.as_ref()?;
        let spot = lines.of.spot(*lines.all.get(rank)?);
        self.mark = Some(Mark {
            address: spot.address,
            device: spot.device.cloned(),
            port: spot.port.cloned(),
        });
        let device = spot.device.cloned();
        (self.line, self.is_inside) = (Some(rank), self.text.trim().is_empty());
        self.detail.reveal(rank);
        device.map(Ask::Choose)
    }

    /// Une adresse vient d'être choisie : le plan se voit, et le clavier reste à la liste.
    pub fn went(&mut self) {
        (self.is_full, self.returns) = (false, true);
    }

    /// Échap, le clavier dedans ou nulle part : le plus proche d'abord. Vrai s'il n'a plus qu'à se fermer.
    pub fn escape(&mut self, focused: Option<Id>) -> bool {
        let is_narrow = self.place.is_some_and(|place| place.is_narrow);
        if !self.text.is_empty() || self.searches && is_narrow {
            self.stop_searching();
        } else if self.is_inside && !self.views().1 || focused == Some(detail_id()) {
            self.back();
        } else if self.is_full {
            self.is_full = false;
            self.enters = Some(Enter::Table);
        } else {
            return true;
        }
        false
    }

    /// Les touches pour ses listes, avant que le plan ne les voie. Celles qui changeraient le schéma n'y font rien : voir
    /// [`crate::review::Review::listen`].
    pub fn listen(&mut self, ctx: &Context) -> Option<Ask> {
        self.place?;
        let focused = ctx.memory(|memory| memory.focused())?;
        let (in_table, in_detail) = (focused == table_id(), focused == detail_id());
        if focused == search_id() {
            let goes = |event: &Event| {
                matches!(
                    event,
                    Event::Key {
                        key: Key::ArrowDown | Key::Enter,
                        pressed: true,
                        modifiers: Modifiers::NONE,
                        ..
                    }
                )
            };
            let has = ctx.input_mut(|input| {
                let before = input.events.len();
                input.events.retain(|event| !goes(event));
                input.events.len() < before
            });
            if has && !self.text.trim().is_empty() {
                self.enters = Some(Enter::Detail);
                self.rings = true;
                return self.step(None, 0);
            }
            return None;
        }
        if !self.holds(focused) {
            return None;
        }
        let (mut wanted, mut copies) = (None, false);
        let is_list = in_table || in_detail;
        ctx.input_mut(|input| {
            input.events.retain(|event| match event {
                Event::Copy => {
                    copies = is_list;
                    false
                }
                Event::Text(_) | Event::Cut | Event::Paste(_) | Event::PasteImage(_) => false,
                Event::Key {
                    key,
                    physical_key,
                    pressed: true,
                    modifiers,
                    ..
                } if edits(*key, *physical_key, *modifiers) => false,
                Event::Key {
                    key: Key::Delete | Key::Backspace | Key::V,
                    ..
                } => false,
                Event::Key {
                    key:
                        key @ (Key::ArrowUp
                        | Key::ArrowDown
                        | Key::ArrowLeft
                        | Key::ArrowRight
                        | Key::PageUp
                        | Key::PageDown
                        | Key::Home
                        | Key::End
                        | Key::Enter
                        | Key::Space),
                    pressed: true,
                    modifiers: Modifiers::NONE,
                    ..
                } if is_list => {
                    wanted = Some(*key);
                    false
                }
                _ => true,
            });
        });
        if copies {
            return self.address().map(Ask::Copy);
        }
        let key = wanted?;
        self.rings = true;
        ctx.request_repaint();
        if in_table {
            self.move_row(key)
        } else {
            self.move_line(key)
        }
    }

    /// L'adresse où l'on en est : celle de la ligne choisie, ou la prochaine libre de la plage.
    fn address(&self) -> Option<IpAddr> {
        let (detail, _) = self.views();
        let lines = self.lines.as_ref().filter(|_| detail);
        let line = lines.zip(self.line);
        let own = line.and_then(|(lines, rank)| lines.of.spot(*lines.all.get(rank)?).address);
        own.or_else(|| self.shown.as_ref()?.ranges.get(self.row)?.content.next())
    }

    fn move_row(&mut self, key: Key) -> Option<Ask> {
        let last = self.shown.as_ref().map_or(0, |own| rows_of(own)).checked_sub(1)?;
        let page = self.table.page(self.place?.rect.height() - 120.0);
        let to = match key {
            Key::ArrowUp => self.row.saturating_sub(1),
            Key::ArrowDown => (self.row + 1).min(last),
            Key::PageUp => self.row.saturating_sub(page),
            Key::PageDown => (self.row + page).min(last),
            Key::Home => 0,
            Key::End => last,
            Key::Enter | Key::Space | Key::ArrowRight => {
                // La première adresse a le clavier, et le plan ne bouge pas encore : Entrée y va.
                self.enter(self.row);
                self.step(None, 0);
                return None;
            }
            _ => return None,
        };
        self.stand(to);
        self.table.reveal(to);
        self.refresh();
        None
    }

    fn move_line(&mut self, key: Key) -> Option<Ask> {
        let page = self.detail.page(self.place?.rect.height() - 120.0) as isize;
        match key {
            Key::ArrowUp => self.step(self.line, -1),
            Key::ArrowDown => self.step(self.line, 1),
            Key::PageUp => self.step(self.line, -page),
            Key::PageDown => self.step(self.line, page),
            Key::Home => self.step(None, 0),
            Key::End => self.step(self.lines.as_ref().map(|lines| lines.all.len()), -1),
            Key::ArrowLeft if self.text.trim().is_empty() => {
                self.back();
                None
            }
            // Il y est déjà : il y revient, si le plan a bougé entre-temps.
            Key::Enter | Key::Space => self.step(self.line, 0),
            _ => None,
        }
    }

    /// Avance de tant de lignes où l'on peut s'arrêter, depuis celle-ci ; ou va à la première.
    fn step(&mut self, from: Option<usize>, by: isize) -> Option<Ask> {
        let all = &self.lines.as_ref()?.all;
        let is_stop = |rank: &usize| all.get(*rank).is_some_and(|line| line.is_stop());
        let to = match (from, by) {
            (None, _) => (0..all.len()).find(is_stop),
            (from, 0) => from,
            (Some(from), by) if by > 0 => {
                let after = (from + 1..all.len()).filter(is_stop);
                after.take(by.unsigned_abs()).last().or(Some(from))
            }
            (Some(from), by) => {
                let before = (0..from.min(all.len())).rev().filter(is_stop);
                before.take(by.unsigned_abs()).last().or(Some(from))
            }
        };
        self.choose(to.filter(is_stop)?)
    }

    /// Un clic sur lui, même à côté d'une ligne, lui garde le clavier : au plan, Suppr retirerait ce qu'une adresse vient de choisir.
    fn keep_keyboard(&mut self, ui: &Ui, rect: Rect, is_closing: bool) {
        let (is_down, is_up, at) = ui.input(|input| {
            let pointer = &input.pointer;
            (
                pointer.any_pressed(),
                pointer.any_released(),
                pointer.latest_pos(),
            )
        });
        if is_down {
            let is_here = |at| rect.contains(at) && ui.ctx().layer_id_at(at) == Some(ui.layer_id());
            self.is_pressed = at.is_some_and(is_here);
        }
        let returns = std::mem::take(&mut self.returns);
        let takes = (self.is_pressed && is_up || returns) && !is_closing;
        let focused = ui.memory(|memory| memory.focused());
        if !takes || self.enters.is_some() || focused.is_some_and(|id| self.holds(id)) {
            return;
        }
        let (detail, table) = self.views();
        self.enters = Some(match (detail && self.line.is_some(), table) {
            (true, _) => Enter::Detail,
            (false, true) => Enter::Table,
            (false, false) => Enter::Detail,
        });
        ui.ctx().request_repaint();
    }
}

/// Combien de lignes a le tableau : ses plages, puis ce qui n'est dans aucune.
fn rows_of(own: &Addressing) -> usize {
    own.ranges.len() + usize::from(texts::outside(own).is_some())
}

/// Une place à part, au même nom quoi qu'il y ait avant elle.
fn part(ui: &mut Ui, place: Rect, name: impl std::hash::Hash + std::fmt::Debug) -> Ui {
    ui.new_child(
        eframe::egui::UiBuilder::new()
            .max_rect(place)
            .scope_id(Id::unique(name)),
    )
}

/// Un texte posé d'un bord, au milieu de cette hauteur. Rend sa largeur.
fn beside(
    ui: &Ui,
    text: &str,
    font: eframe::egui::FontId,
    color: eframe::egui::Color32,
    right: eframe::egui::Pos2,
) -> f32 {
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font, color);
    let size = galley.size();
    ui.painter()
        .galley(right - vec2(size.x, size.y / 2.0), galley, color);
    size.x
}
