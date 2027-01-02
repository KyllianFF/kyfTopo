//! L'onglet Ports (planche 2T) : le compte, la façade, les ports choisis et la liste, où un port se déplie pour se régler.
//!
//! Deux choses à ne pas confondre : les ports choisis, que l'on règle ensemble, et le port déplié, dont on lit et change tout. La liste
//! ne dessine que les lignes qui se voient : un équipement peut avoir 4 096 ports.

use super::addresses::shortened;
use super::cable::section;
use super::panel::{See, body_pad, can_redo, forget, is_redo, is_step};
use super::pieces::{Note, Tone, choice};
use super::port_fields::Form;
use super::port_row::{self, PAD, RANK, Room, mono};
use super::{Active, Ask, Enter, Entry, Properties};
use crate::theme::{Palette, RADIUS_TOUCH, SMALL, TEXT, regular, strong};
use crate::widgets::{
    Button, Field, Glyph, Look, MOST_SEARCHED, SMALL_HEIGHT, announce, bound_to, clip_node, focus_ring,
    written,
};
use eframe::egui::{
    Color32, Context, CursorIcon, Event, EventFilter, FontId, Id, Key, Modifiers, Popup, Pos2, Rect,
    Response, Sense, Shape, Stroke, StrokeKind, Ui, UiBuilder, Vec2, WidgetInfo,
    accesskit::{Role, Toggled},
    pos2, vec2,
};
use kyf_app::details::{self, Front, PortDetails, PortLine, PortList, Shown, Towards};
use kyf_app::files::Work;
use kyf_app::model::{MAX_INTERFACES, ObjectId, VlanId};
use kyf_app::plan::Version;
use kyf_app::shortcuts::Action;
use kyf_app::{Command, PortSetting};
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::Arc;

/// Entre deux morceaux de l'onglet.
pub(super) const ROWS: f32 = 9.0;
/// Deux switchs empilés, de 48 ports et quatre montants chacun. Au-delà, la façade remplirait plusieurs fois le tiroir avant la liste : elle
/// ne se montre pas.
const MOST_CELLS: usize = 104;
/// Le filtre vient avec plus de ports que cela : en dessous, tous se voient.
const FEW_PORTS: usize = 12;
/// La place de la loupe dans son champ, et son milieu.
const LOUPE: (f32, f32) = (32.0, 18.0);
/// Le premier rang d'une ligne : sa case, son nom et sa flèche y sont.
const FIRST: f32 = RANK + 2.0 * PAD;
/// Le fond d'une ligne, et celui de la bande, débordent des textes.
const OVER: Vec2 = vec2(8.0, 0.0);
/// Le côté d'une case à cocher, et la colonne qu'elle prend.
const BOX: f32 = 16.0;
const CHECK: f32 = 24.0;
/// La flèche au bout de la ligne.
const CHEVRON: f32 = 16.0;
/// De chaque côté d'un mot, dans le choix des ports montrés.
const PART: f32 = 8.0;
/// Entre deux morceaux d'une ligne.
pub(super) const BETWEEN: f32 = 8.0;
/// La colonne des noms, au moins et au plus. Quand la place ne manque pas, elle grandit tant qu'il reste `LEAST` à ce qui la suit. Un nom plus
/// long a son propre rang.
const NAME: (f32, f32) = (32.0, 106.0);
const LEAST: f32 = 171.0;
/// Ce que la bande des ports choisis laisse autour d'elle, la hauteur de ses boutons, et l'écart entre ses deux rangs.
const BAND: Vec2 = vec2(8.0, 7.5);
pub(super) const BAND_BUTTON: f32 = 26.0;
const BAND_GAP: f32 = 7.0;
/// La part du tiroir que la bande peut couvrir en restant en haut : dans la plus petite fenêtre, son champ et une ligne de la liste s'y voient.
const MOST_PINNED: f32 = 0.68;
/// Ce que prend sous elle le champ « En accès » ou « En trunk », ou un VLAN à déclarer.
const BULK_FIELD: f32 = 61.0;

/// Ce que l'onglet garde d'une image à l'autre, pour un équipement.
#[derive(Default)]
pub(super) struct Ports {
    pub(super) key: Option<(Work, ObjectId)>,
    seen: Option<Arc<Seen>>,
    pub(super) filter: String,
    pub(super) shown: Shown,
    /// Le seul VLAN dont les ports se montrent.
    pub(super) vlan: Option<VlanId>,
    /// Il vient d'être enlevé : le clavier va à la liste dès qu'elle est relue.
    pub(super) returns: bool,
    pub(super) checked: HashSet<ObjectId>,
    /// Le port déplié, et s'il vient de l'être : il se montre alors en entier.
    pub(super) open: Option<ObjectId>,
    reveals: bool,
    /// Il vient de l'être depuis la façade : le clavier va à sa ligne dès qu'elle est dans la liste.
    pub(super) lands: bool,
    /// La ligne, puis la case, où s'arrête le clavier.
    pub(super) row: Option<ObjectId>,
    pub(super) cell: Option<ObjectId>,
    /// Ce qui s'arrête au clavier dans les réglages du port déplié.
    within: Vec<Id>,
    /// Le port qui avait le clavier vient de quitter le schéma : où il va.
    left: Option<Enter>,
    /// Ce que disait le filtre quand le clavier y est venu. `None` : il n'y est pas.
    pub(super) sought: Option<String>,
    /// Ce que l'onglet a posé, dans ce que le tiroir a posé, et si Ctrl+A vient d'y choisir tous les ports.
    pub(super) zone: Range<usize>,
    pub(super) takes_all: bool,
    /// Le clavier y est venu d'un clic : son cadre attend une touche.
    pub(super) is_quiet: bool,
    /// La hauteur de leur bande, si elle reste en haut du tiroir, et si la liste a de quoi défiler pour elle.
    band: f32,
    is_pinned: bool,
    /// Les rangs de ses boutons et de ses champs dans ce que le tiroir a posé.
    pub(super) banded: std::ops::Range<usize>,
    slack: bool,
    /// Où est le haut de la ligne que l'on vient de choisir ou de laisser.
    turned: Option<f32>,
    /// De combien le tiroir défile à l'image suivante.
    pub(super) shift: f32,
    /// Ce que prennent le compte, les agrégats et la façade, avec leurs marges. `None` : pas encore mesuré.
    pub(super) tall: Option<f32>,
    /// Ils restent en haut, et la liste défile dessous.
    pub(super) stays: bool,
    /// Cette image se refait : ce qui devait venir à la vue y revient.
    pub(super) again: bool,
    /// La hauteur de ce qui défile.
    pub(super) page: f32,
    /// Ce qui a commencé avec le haut de l'onglet, et finit avec la liste.
    begun: Begun,
    /// Le champ ouvert sous les ports choisis.
    pub(super) bulk: Option<Bulk>,
    /// Ce qui y est tapé, quand le clavier est ailleurs : cela vaudra pour les ports choisis au moment de valider.
    pub(super) draft: Option<Active>,
    /// Le VLAN voix, de même.
    pub(super) voice: Option<Active>,
    /// Ce que disait ce champ de ces ports, tant que ni eux ni le schéma ne changent.
    pub(super) shared: Option<(Version, HashSet<ObjectId>, Vec<String>)>,
    /// Ce champ a servi : il se ferme.
    pub(super) is_done: bool,
    /// Les derniers VLAN écrits l'ont été pour les ports choisis : ce qui n'est pas déclaré se dit chez eux.
    pub(super) offers: bool,
    /// Cette proposition se voit sous la bande.
    pub(super) is_offering: bool,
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

/// Où en étaient les choses avant que l'onglet ne se pose : ce que le clavier attendait, combien de demandes et d'objets il y avait, et la
/// place du haut.
struct Begun {
    waited: Option<Enter>,
    asked: usize,
    from: usize,
    top: Rect,
}

impl Default for Begun {
    fn default() -> Self {
        Self {
            waited: None,
            asked: 0,
            from: 0,
            top: Rect::NOTHING,
        }
    }
}

/// Ce qui a le clavier, et qu'Échap referme avant le tiroir.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Holder {
    #[default]
    None,
    Filter,
    Vlan,
    Form,
    Bulk,
}

/// Le réglage à donner aux ports choisis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Bulk {
    Access,
    Trunk,
    /// Les réunir en agrégat : ses champs à lui.
    Unite,
}

/// La liste, relue quand le schéma change.
struct Seen {
    version: Version,
    list: PortList,
    /// `None` : trop de ports.
    front: Option<Front>,
    /// La largeur de chaque nom de `list`.
    names: Vec<f32>,
    /// Le filtre qui a donné `found`, et le port déplié alors : il se montre toujours.
    text: String,
    shown: Shown,
    vlan: Option<VlanId>,
    open: Option<ObjectId>,
    found: Vec<usize>,
    /// Le rang, dans `found`, du port qui ne se montre que parce qu'il est déplié.
    extra: Option<usize>,
    /// La hauteur de chaque ligne de `list`, et pour quelle largeur de texte, à quelle échelle.
    heights: Vec<f32>,
    fits: (f32, f32),
    /// Où commence chaque ligne de `found`, et où finit la dernière.
    tops: Vec<f32>,
}

impl Seen {
    fn lines(&self) -> impl Iterator<Item = &PortLine> {
        self.found.iter().filter_map(|rank| self.list.lines.get(*rank))
    }

    /// Celles que le filtre laisse passer.
    fn passing(&self) -> impl Iterator<Item = &PortLine> {
        let lines = self.lines().enumerate();
        lines
            .filter(|(rank, _)| Some(*rank) != self.extra)
            .map(|(_, line)| line)
    }

    fn line(&self, rank: usize) -> Option<&PortLine> {
        self.list.lines.get(*self.found.get(rank)?)
    }

    /// La largeur du nom du port de ce rang.
    fn name(&self, rank: usize) -> f32 {
        let own = self.found.get(rank).and_then(|rank| self.names.get(*rank));
        own.copied().unwrap_or_default()
    }

    /// Où commence la ligne de ce rang, depuis le haut de la liste. Après la dernière : la hauteur de toutes.
    fn top(&self, rank: usize) -> f32 {
        let end = self.tops.last();
        self.tops.get(rank).or(end).copied().unwrap_or_default()
    }

    /// Mesure les lignes pour cette largeur, puis les range l'une sous l'autre.
    fn stack(&mut self, ui: &Ui, columns: Columns) {
        let fits = (columns.rest, ui.ctx().pixels_per_point());
        if self.fits != fits {
            let rooms = self.names.iter().map(|name| columns.room(*name));
            self.heights = port_row::heights(ui, &self.list, rooms);
            self.fits = fits;
        } else if !self.tops.is_empty() {
            return;
        }
        let mut next = 0.0;
        let tops = self.found.iter().map(|rank| {
            let top = next;
            next += self.heights.get(*rank).copied().unwrap_or(FIRST);
            top
        });
        self.tops = tops.collect();
        self.tops.push(next);
    }
}

/// La bande des ports choisis : combien ils sont, combien le filtre en cache, et sa hauteur.
struct Measure {
    chosen: usize,
    hidden: usize,
    /// Vrai si « Réunir en agrégat… » a sa place, au premier de deux rangs.
    unites: bool,
    height: f32,
}

/// Un port qui avait le clavier et n'est plus dans le schéma.
struct Gone {
    /// Le clavier était sur sa case de la façade.
    is_cell: bool,
    /// Ceux qui le suivaient, puis ceux d'avant, du plus proche au plus loin.
    near: Vec<ObjectId>,
}

/// Les colonnes d'une ligne : la case, le nom du port, puis le reste jusqu'à la flèche.
#[derive(Clone, Copy)]
struct Columns {
    check: f32,
    name: f32,
    rest: f32,
}

impl Columns {
    fn of(width: f32, names: &[f32], changes: bool) -> Self {
        let check = if changes { CHECK } else { 0.0 };
        let free = width - check - BETWEEN - CHEVRON - 4.0;
        let most = (free - LEAST).max(NAME.1);
        // Un nom trop long pour elle n'élargit pas la colonne des autres.
        let fits = names.iter().copied().filter(|name| *name <= most);
        let name = fits.fold(NAME.0, f32::max);
        Self {
            check,
            name,
            rest: free - name,
        }
    }

    /// La place de ce qui suit un nom de cette largeur : la colonne d'à côté, ou toute la ligne si le nom a son propre rang.
    fn room(self, name: f32) -> Room {
        if name <= self.name {
            Room {
                width: self.rest,
                after: None,
            }
        } else {
            Room {
                width: self.name + BETWEEN + self.rest,
                after: Some(name + BETWEEN),
            }
        }
    }
}

/// Une place à part, au même nom quoi qu'il y ait avant elle.
pub(super) fn part(ui: &mut Ui, place: Rect, name: impl std::hash::Hash + std::fmt::Debug) -> Ui {
    ui.new_child(UiBuilder::new().max_rect(place).scope_id(Id::unique(name)))
}

pub(super) fn breadth(ui: &Ui, text: &str, font: FontId) -> f32 {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font, Color32::PLACEHOLDER);
    galley.size().x.ceil()
}

pub(super) fn row_id(key: &(Work, ObjectId), port: &ObjectId) -> Id {
    Id::unique(("Port", key.0, &key.1, port))
}

pub(super) fn cell_id(key: &(Work, ObjectId), port: &ObjectId) -> Id {
    Id::unique(("Case d'un port", key.0, &key.1, port))
}

/// Le lien de cette ligne vers l'équipement d'en face.
fn link_id(row: Id) -> Id {
    row.with("lien")
}

pub(super) fn filter_id(key: &(Work, ObjectId)) -> Id {
    Id::unique(("Filtre des ports", key.0, &key.1))
}

/// Vrai si ce qui vient d'être pressé l'a été à la souris, ou par un lecteur d'écran alors que le clavier n'est nulle part.
pub(super) fn is_pointed(ui: &Ui) -> bool {
    ui.input(|input| input.pointer.any_released()) || ui.memory(|memory| memory.focused().is_none())
}

/// Vrai si ce port est de ceux que l'on montre, a ce que l'on cherche et porte ce VLAN.
fn passes(line: &PortLine, shown: Shown, text: &str, vlan: Option<VlanId>) -> bool {
    shown.takes(line) && vlan.is_none_or(|vlan| line.carries(vlan)) && line.matches(text)
}

impl Ports {
    /// Un clic mène le clavier à la liste, à l'image suivante, quand elle est relue : sur la ligne où il était si elle se montre encore,
    /// sinon sur la première.
    fn comes_back(&mut self, ui: &Ui) {
        (self.returns, self.is_quiet) = (true, true);
        ui.ctx().request_repaint();
    }

    /// Déplie ce port, et l'amène sous les yeux.
    pub(super) fn unfold(&mut self, port: ObjectId) {
        self.row = Some(port.clone());
        (self.open, self.reveals) = (Some(port), true);
    }

    /// Vrai si un port est déplié.
    pub(super) fn is_unfolded(&self) -> bool {
        self.open.is_some()
    }

    /// Plus aucun port n'est choisi, et la bande se ferme.
    pub(super) fn uncheck(&mut self) {
        self.checked.clear();
        (self.bulk, self.offers) = (None, false);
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

    /// Vrai si le filtre laisse passer ce port : un choix de plusieurs à la fois ne prend que ceux-là.
    pub(super) fn passes(&self, line: &PortLine) -> bool {
        passes(line, self.shown, &self.filter, self.vlan)
    }

    /// Le clavier est sur une ligne que le filtre vient de cacher, d'un VLAN ôté par exemple : il passe à la suivante, sinon à celle d'avant,
    /// sinon à ce qui enlève le filtre.
    fn stranded(&mut self, ui: &Ui, key: &(Work, ObjectId)) -> Option<Enter> {
        if let Some(enters) = self.left.take() {
            return Some(enters);
        }
        let port = self.row.as_ref()?;
        if !ui.memory(|memory| memory.has_focus(row_id(key, port))) {
            return None;
        }
        let seen = self.seen.as_deref()?;
        let own = seen.list.lines.iter().position(|line| line.id == *port)?;
        let next = seen.found.binary_search(&own).err()?;
        let line = seen.line(next).or_else(|| seen.line(next.checked_sub(1)?));
        let Some(line) = line else {
            return Some(Enter::First);
        };
        let id = row_id(key, &line.id);
        self.row = Some(line.id.clone());
        Some(Enter::At(id))
    }

    /// Le port qui a le clavier, sur sa ligne, dans ses réglages ou sur la façade, s'il n'est plus de ceux que l'on connaît : annuler
    /// vient de l'enlever, par exemple.
    fn gone(&self, ui: &Ui, known: &HashSet<&ObjectId>) -> Option<Gone> {
        let focused = ui.memory(|memory| memory.focused())?;
        let (key, seen) = (self.key.as_ref()?, self.seen.as_deref()?);
        let left = |port: &&ObjectId| !known.contains(*port);
        let row = self.row.as_ref().filter(left);
        let row = row.filter(|port| row_id(key, port) == focused);
        let open = self.open.as_ref().filter(left);
        let open =
            open.filter(|port| self.within.contains(&focused) || link_id(row_id(key, port)) == focused);
        let (own, lines): (_, Vec<&PortLine>) = match row.or(open) {
            Some(port) => (port, seen.lines().collect()),
            None => {
                let cells: Vec<&PortLine> = seen.list.lines.iter().filter(|line| line.is_socket).collect();
                let mut gone = cells.iter().map(|line| &line.id).filter(left);
                (gone.find(|port| cell_id(key, port) == focused)?, cells)
            }
        };
        let rank = lines.iter().position(|line| line.id == *own)?;
        let (before, after) = lines.split_at(rank);
        let near = after.iter().chain(before.iter().rev());
        let near = near.filter(|line| known.contains(&line.id));
        Some(Gone {
            is_cell: row.or(open).is_none(),
            near: near.map(|line| line.id.clone()).collect(),
        })
    }

    /// Le clavier va à la ligne voisine de ce port, sinon à ce qui enlève le filtre.
    fn leave(&mut self, gone: Gone) -> Option<Enter> {
        let (key, seen) = (self.key.as_ref()?, self.seen.as_deref()?);
        let shown: HashSet<&ObjectId> = if gone.is_cell {
            let lines = seen
                .list
                .lines
                .iter()
                .filter(|line| line.is_socket && seen.front.is_some());
            lines.map(|line| &line.id).collect()
        } else {
            seen.lines().map(|line| &line.id).collect()
        };
        let Some(next) = gone.near.into_iter().find(|port| shown.contains(port)) else {
            return Some(Enter::First);
        };
        let (id, place) = if gone.is_cell {
            (cell_id(key, &next), &mut self.cell)
        } else {
            (row_id(key, &next), &mut self.row)
        };
        *place = Some(next);
        Some(Enter::At(id))
    }

    /// Choisit tous les ports que le filtre laisse passer.
    fn check_all(&mut self, seen: &Seen) {
        let lines = seen.passing().map(|line| line.id.clone());
        self.checked.extend(lines);
    }

    /// Vrai si le clavier est dans le filtre, et que rien n'y est tapé depuis : Ctrl+Z est alors pour le schéma.
    pub(super) fn seeks_nothing(&self, ctx: &Context) -> bool {
        let is_same = self.sought.as_ref().is_none_or(|text| *text == self.filter);
        self.has_filter(ctx).is_some() && (is_same || self.filter.is_empty())
    }

    /// Vrai si le filtre peut remettre ce que Ctrl+Z vient d'y défaire.
    pub(super) fn redoes(&self, ctx: &Context) -> bool {
        let id = self.has_filter(ctx);
        id.is_some_and(|id| can_redo(ctx, id, &self.filter))
    }

    /// Le filtre, s'il a le clavier.
    fn has_filter(&self, ctx: &Context) -> Option<Id> {
        let id = filter_id(self.key.as_ref()?);
        ctx.memory(|memory| memory.has_focus(id)).then_some(id)
    }

    pub(super) fn turn(&mut self, port: &ObjectId) {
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
        let mut gone = None;
        if self.seen.as_deref().is_none_or(|seen| seen.version != version) {
            let list = details::port_list(see.session.document(), device);
            let known: HashSet<&ObjectId> = list.lines.iter().map(|line| &line.id).collect();
            gone = self.gone(ui, &known);
            self.checked.retain(|port| known.contains(port));
            for place in [&mut self.open, &mut self.row, &mut self.cell] {
                place.take_if(|port| !known.contains(port));
            }
            // Renommé, le port déplié change de place dans la liste : on le suit.
            let rank = |list: &PortList| {
                let open = self.open.as_ref()?;
                list.lines.iter().position(|line| line.id == *open)
            };
            let before = self.seen.as_ref().and_then(|seen| rank(&seen.list));
            self.reveals |= before.is_some() && before != rank(&list);
            self.seen = Some(Arc::new(Seen {
                names: port_row::names(ui, &list),
                version,
                // Sans aucune prise, la liste vient seule.
                front: (1..=MOST_CELLS)
                    .contains(&list.lines.iter().filter(|line| line.is_socket).count())
                    .then(|| details::front(&list.lines)),
                text: String::new(),
                shown: Shown::All,
                vlan: None,
                open: None,
                found: Vec::new(),
                extra: None,
                heights: Vec::new(),
                fits: (0.0, 0.0),
                tops: Vec::new(),
                list,
            }));
        }
        let Some(seen) = self.seen.as_mut().and_then(Arc::get_mut) else {
            return;
        };
        if seen.list.lines.len() <= FEW_PORTS {
            // Le champ du filtre ne se montre plus : il ne cache plus rien.
            self.filter.clear();
            self.shown = Shown::All;
        }
        let is_same = seen.text == self.filter
            && (seen.shown, seen.vlan) == (self.shown, self.vlan)
            && seen.open == self.open;
        if seen.found.is_empty() || !is_same {
            let (mut found, mut extra) = (Vec::new(), None);
            for (rank, line) in seen.list.lines.iter().enumerate() {
                let takes = passes(line, self.shown, &self.filter, self.vlan);
                if !takes && Some(&line.id) == self.open.as_ref() {
                    extra = Some(found.len());
                }
                if takes || extra == Some(found.len()) {
                    found.push(rank);
                }
            }
            (seen.found, seen.extra) = (found, extra);
            (seen.text, seen.shown, seen.open) = (self.filter.clone(), self.shown, self.open.clone());
            seen.vlan = self.vlan;
            seen.tops.clear();
        }
        self.left = gone.and_then(|gone| self.leave(gone));
    }

    /// Mesure les lignes si leur largeur a changé, même bouton enfoncé : la fenêtre s'élargit peut-être.
    fn stack(&mut self, ui: &Ui, changes: bool) {
        if let Some(seen) = self.seen.as_mut().and_then(Arc::get_mut) {
            let columns = Columns::of(ui.available_width(), &seen.names, changes);
            seen.stack(ui, columns);
        }
    }
}

impl Properties {
    /// Le haut de l'onglet : le compte, les agrégats et la façade. Il relit la liste pour ce qui suit.
    pub(super) fn over_ports(&mut self, ui: &mut Ui, see: &See<'_>, device: &ObjectId, asks: &mut Vec<Ask>) {
        let key = (see.work, device.clone());
        if self.ports.key.as_ref() != Some(&key) {
            self.ports = Ports {
                key: Some(key.clone()),
                ..Ports::default()
            };
        }
        let changes = see.session.changes();
        if !changes && (self.ports.draft.is_some() || self.ports.voice.is_some()) {
            // À l'image suivante, la fenêtre dira que cette saisie est perdue.
            ui.ctx().request_repaint();
        } else if !changes {
            self.ports.checked.clear();
            (self.ports.bulk, self.ports.form) = (None, None);
        }
        if ui.input(|input| {
            let mut events = input.events.iter();
            events.any(|event| matches!(event, Event::Key { pressed: true, .. }))
        }) {
            self.ports.is_quiet = false;
        }
        self.ports.read(ui, see, device);
        if std::mem::take(&mut self.ports.returns) {
            self.enters.get_or_insert(Enter::First);
        } else if let Some(enters) = self.ports.stranded(ui, &key) {
            self.enters.get_or_insert(enters);
        }
        self.ports.stack(ui, changes);
        if std::mem::take(&mut self.ports.lands)
            && let Some(port) = &self.ports.open
        {
            let id = row_id(&key, port);
            // La liste la montre déjà avec ses réglages : il n'y a pas à l'amener une seconde fois.
            (self.enters, self.focused) = (Some(Enter::At(id)), Some(id));
        }
        self.first(&key);
        if self.ports.is_quiet
            && let Some(Enter::At(id)) = self.enters
        {
            // À la souris, rien ne défile.
            self.focused = Some(id);
        }
        self.ports.begun = Begun {
            waited: self.enters.clone(),
            asked: asks.len(),
            from: self.own.len(),
            top: Rect::NOTHING,
        };
        let Some(seen) = self.ports.seen.clone() else {
            return;
        };
        self.ports.holder = Holder::None;
        self.summary(ui, see, &key, &seen.list, asks);
        self.bundles(ui, see, &key, asks);
        if seen.list.lines.is_empty() {
            Note::new(Tone::Plain, details::NO_PORTS.to_owned()).show(ui, see.palette);
        } else if let Some(front) = &seen.front {
            self.front(ui, see, &key, (front, &seen.list.lines));
        } else if seen.list.lines.iter().any(|line| line.is_socket) {
            Note::new(Tone::Plain, details::NO_FRONT.to_owned()).show(ui, see.palette);
        }
        self.ports.begun.top = ui.min_rect().expand2(body_pad(ui));
    }

    /// Le reste : le filtre, les ports choisis et la liste.
    pub(super) fn ports(&mut self, ui: &mut Ui, see: &See<'_>, device: &ObjectId, asks: &mut Vec<Ask>) {
        let key = (see.work, device.clone());
        let Some(seen) = self.ports.seen.clone() else {
            return;
        };
        let Begun {
            waited,
            asked,
            from,
            top,
        } = std::mem::take(&mut self.ports.begun);
        let changes = see.session.changes();
        let count = seen.list.lines.len();
        if count > 0 {
            let sorts = changes || count > FEW_PORTS;
            if (sorts || self.ports.vlan.is_some()) && !self.ports.stays {
                section(ui, see.palette);
            }
            if sorts {
                self.sorts(ui, see, &key, &seen);
            }
            if let Some(vlan) = self.ports.vlan {
                if sorts {
                    ui.add_space(ROWS);
                }
                self.only_vlan(ui, see.palette, &key, (&seen.list, vlan, seen.passing().count()));
                let notes = [seen.list.open_note(vlan), seen.list.silent_note(vlan)];
                for note in notes.into_iter().flatten() {
                    ui.add_space(ROWS);
                    Note::new(Tone::Plain, note).show(ui, see.palette);
                }
            }
            let slot = self.slot(ui, &seen);
            ui.add_space(4.0);
            let had = slot.is_some();
            if std::mem::take(&mut self.ports.takes_all) && changes {
                self.ports.check_all(&seen);
            }
            self.table(ui, see, &key, &seen, asks);
            self.hold(ui, &seen, had);
            if let Some(slot) = slot {
                // Après la liste : elle passe dessous.
                self.pin(ui, see, &key, (&seen, slot), asks);
            }
        }
        self.ports.zone = from..self.own.len();
        self.ports.takes_all = false;
        self.first(&key);
        if let Some(Enter::At(id)) = self.enters {
            ui.memory_mut(|memory| memory.request_focus(id));
            self.enters = None;
        } else if self.enters == waited {
            // Ce qui était attendu n'est pas venu : il ne prendra pas le clavier plus tard.
            self.enters = None;
        }
        // Ce qui va ailleurs, un lien ou un port retiré, mène le clavier lui-même.
        let stays = |ask: &Ask| matches!(ask, Ask::Play(Command::SetPorts { .. } | Command::SetLacp { .. }));
        if self.enters.is_none() && asks.iter().skip(asked).all(stays) && self.is_lost(ui, top) {
            self.ports.comes_back(ui);
        }
    }

    /// Vrai si l'on vient de cliquer dans cet onglet sans que rien n'y prenne le clavier : une case, « Reliés », le vide entre deux lignes.
    /// `top` : la place du haut de l'onglet, qui n'a pas défilé avec la liste.
    fn is_lost(&self, ui: &Ui, top: Rect) -> bool {
        let at = ui.input(|input| {
            let pointer = &input.pointer;
            pointer.interact_pos().filter(|_| pointer.any_click())
        });
        let is_here = |at| ui.clip_rect().contains(at) || self.ports.stays && top.contains(at);
        at.is_some_and(|at| is_here(at) && ui.ctx().layer_id_at(at) == Some(ui.layer_id()))
            && ui.memory(|memory| memory.focused().is_none())
            && !self.ports.lands
            && !Popup::is_any_open(ui.ctx())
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
    /// suivante reste sous le pointeur. Une des premières lignes serait alors sous la bande : elle descend juste assez.
    fn hold(&mut self, ui: &mut Ui, seen: &Seen, had: bool) {
        let has = !self.ports.checked.is_empty();
        if has != had {
            let height = if has {
                self.measure(ui, seen).height
            } else {
                self.ports.band
            };
            // Dans l'image même où la bande change : défiler d'egui viendrait une image plus tard, et la liste sauterait.
            let view = ui.clip_rect();
            let whole = height + ROWS;
            let over = self.ports.turned.map(|top| (top - view.top() + ROWS).max(0.0));
            let over = over.filter(|_| height <= view.height() * MOST_PINNED);
            self.ports.shift = if has {
                over.map_or(whole, |over| over.min(whole))
            } else {
                -whole
            };
            self.ports.slack = true;
            ui.ctx().request_repaint();
        }
        self.ports.turned = None;
        if self.ports.slack {
            // Une liste courte n'aurait pas de quoi défiler.
            let room = ui.clip_rect().bottom() - (body_pad(ui).y - 1.0) - ui.cursor().top();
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
        let place =
            Rect::from_min_size(pos2(slot.left(), top), vec2(slot.width(), f32::INFINITY)).expand2(OVER);
        let mut child = part(ui, place, "Ports choisis");
        // Un clic entre deux boutons n'est pas pour la ligne dessous.
        child.interact(
            place.with_max_y(top + slot.height()),
            child.scope_id().with("fond"),
            Sense::CLICK,
        );
        let first = self.own.len();
        self.band(&mut child, see, key, seen, asks);
        self.ports.banded = first..self.own.len();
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

    /// Ce qu'elle couvre au-dessus de cet objet, de ce rang dans ce que le tiroir a posé. `None` : il est dans la bande, en haut, et se voit
    /// toujours.
    pub(super) fn covered_over(&self, rank: usize) -> Option<f32> {
        match (self.ports.banded.contains(&rank), self.ports.is_pinned) {
            (true, true) => None,
            (true, false) => Some(0.0),
            // Un autre onglet ne la montre pas, même si des ports restent choisis.
            (false, _) if self.ports.banded.is_empty() => Some(0.0),
            (false, _) => Some(self.covered()),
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
        self.enters = Some(match (row, self.ports.way_out(key)) {
            (Some(line), _) => Enter::At(row_id(key, &line.id)),
            (None, Some(id)) => Enter::At(id),
            (None, None) => Enter::Press(details::ADD_PORT),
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

    /// La case qui choisit tout ce que le filtre laisse passer, ce que l'on y cherche, et quels ports.
    fn sorts(&mut self, ui: &mut Ui, see: &See<'_>, key: &(Work, ObjectId), seen: &Seen) {
        let palette = see.palette;
        let (_, mut rect) = ui.allocate_space(vec2(ui.available_width(), SMALL_HEIGHT));
        let is_few = seen.list.lines.len() <= FEW_PORTS;
        if see.session.changes() {
            self.all_ports(ui, palette, rect, seen);
            rect.min.x += CHECK;
        }
        if is_few {
            // Tous se voient : la case dit seulement ce qu'elle choisit.
            let (font, color) = (regular(SMALL), palette.second);
            written(ui, details::ALL_PORTS, font, color, rect.min, rect.size());
            return;
        }
        let names = Shown::ALL.map(|(_, name)| name);
        let needs = names.map(|name| breadth(ui, name, strong(TEXT)) + 2.0 * PART);
        let parts = rect.with_min_x(rect.right() - needs.iter().sum::<f32>().ceil());
        self.filter(ui, palette, key, rect.with_max_x(parts.left() - BETWEEN));
        let chosen = Shown::ALL.iter().position(|(own, _)| *own == self.ports.shown);
        let what = (details::SHOWN_PORTS, Id::unique("Ports montrés"));
        let mut child = part(ui, parts, "Choix des ports montrés");
        let asked = choice(&mut child, palette, what, &names, chosen, true, &mut self.own);
        if let Some((own, _)) = asked.and_then(|rank| Shown::ALL.get(rank)) {
            self.ports.shown = *own;
            ui.ctx().request_repaint();
        }
    }

    /// La case devant le filtre. Un trait : une partie seulement est choisie.
    fn all_ports(&mut self, ui: &Ui, palette: &Palette, rect: Rect, seen: &Seen) {
        let (mut count, mut on) = (0, 0);
        for line in seen.passing() {
            count += 1;
            on += usize::from(self.ports.checked.contains(&line.id));
        }
        let place = rect.with_max_x(rect.left() + CHECK);
        let response = ui.interact(place, Id::unique(details::ALL_PORTS), Sense::click());
        self.own.push(response.id);
        let is_all = on > 0 && on == count;
        response.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, is_all, details::ALL_PORTS));
        if on > 0 && !is_all {
            ui.ctx().accesskit_node_builder(response.id, |node| {
                node.set_toggled(Toggled::Mixed);
            });
        }
        clip_node(ui, &response);
        let looks = (response.hovered(), palette.ink);
        let square = check(ui, palette, place, (is_all, on > 0), looks);
        focus_ring(ui, &response, square, palette);
        if response.clicked() {
            if is_all {
                for line in seen.passing() {
                    self.ports.checked.remove(&line.id);
                }
            } else {
                self.ports.check_all(seen);
            }
        }
        response.on_hover_text(details::ALL_PORTS);
    }

    fn filter(&mut self, ui: &mut Ui, palette: &Palette, key: &(Work, ObjectId), rect: Rect) {
        let id = filter_id(key);
        let arrives = self.enters == Some(Enter::At(id));
        if self.ports.has_filter(ui.ctx()).is_none() {
            self.ports.sought = None;
        } else if self.ports.sought.is_none() {
            forget(ui, id);
            self.ports.sought = Some(self.ports.filter.clone());
        }
        if self.ports.seeks_nothing(ui.ctx()) {
            // Ctrl+Z et Ctrl+Y ont déjà changé le schéma, sauf si le filtre a de quoi rétablir.
            let redoes = self.ports.redoes(ui.ctx());
            ui.input_mut(|input| {
                input
                    .events
                    .retain(|event| !is_step(event) || redoes && is_redo(event));
            });
        }
        let field = Field::new(id, details::FILTER_PORTS)
            .hint(details::FILTER_HINT)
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
                // Tout de suite : le premier champ d'un port déplié le prendrait.
                self.first(key);
            }
        }
    }

    /// Ce que dit la bande, et sa hauteur tant qu'aucun champ n'y est ouvert.
    fn measure(&self, ui: &Ui, seen: &Seen) -> Measure {
        let is_on = |line: &&PortLine| self.ports.checked.contains(&line.id);
        let chosen = self.ports.checked.len();
        let tall = |ranks: f32| ranks * (BAND_BUTTON + BAND_GAP) - BAND_GAP + 2.0 * BAND.y;
        // Dans un tiroir bas, ce qui s'ouvre dessous prend la place d'un rang : sinon la bande ne resterait plus sous les yeux.
        let is_low = tall(2.0) + BULK_FIELD > ui.clip_rect().height() * MOST_PINNED;
        let has_more = self.ports.is_offering || matches!(self.ports.bulk, Some(Bulk::Access | Bulk::Trunk));
        let unites = !(is_low && has_more);
        Measure {
            chosen,
            hidden: chosen.saturating_sub(seen.passing().filter(is_on).count()),
            unites,
            height: tall(if unites { 2.0 } else { 1.0 }),
        }
    }

    /// Les ports choisis, et ce que l'on peut leur faire.
    fn band(&mut self, ui: &mut Ui, see: &See<'_>, key: &(Work, ObjectId), seen: &Seen, asks: &mut Vec<Ask>) {
        let palette = see.palette;
        let chosen = self.ports.lines_chosen(seen);
        let Measure {
            chosen: count,
            hidden,
            unites,
            height,
        } = self.measure(ui, seen);
        let wired = chosen.iter().filter(|line| line.is_wired).count();
        let text = details::checked(count, wired, hidden);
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
            let button = Button::text(name, Look::Framed).height(BAND_BUTTON).tight(true);
            (name, button.open(is_open).expands(is_open))
        };
        let buttons = [
            opens(details::ACCESS_FOR, Bulk::Access),
            opens(details::TRUNK_FOR, Bulk::Trunk),
            (
                // Son texte change quand on s'en sert : sous un autre nom, il perdrait le clavier.
                "Couper les ports choisis",
                Button::text(turn, Look::Framed).height(BAND_BUTTON).tight(true),
            ),
        ];
        let widths = [0, 1, 2].map(|rank: usize| buttons[rank].1.needs(ui));
        let whole: f32 = widths.iter().sum::<f32>() + 2.0 * BETWEEN;
        let width = ui.available_width() - 2.0 * BAND.x;

        // Le fond se peint une fois sa hauteur connue : un champ peut s'ouvrir dessous.
        let under = ui.painter().add(Shape::Noop);
        let (_, head) = ui.allocate_space(vec2(ui.available_width(), height));
        let inner = head.shrink2(BAND);
        let first = Rect::from_min_size(inner.min, vec2(width, BAND_BUTTON));
        let cross = first.with_min_x(first.right() - BAND_BUTTON);
        let button = Button::glyph(details::UNCHECK, Glyph::Close)
            .height(BAND_BUTTON)
            .width(BAND_BUTTON)
            .framed();
        let response = self.button(ui, palette, (details::UNCHECK, button), cross);
        if response.clicked() {
            asks.extend(self.leave(ui.ctx(), 0).map(Ask::Write));
            self.ports.checked.clear();
            (self.ports.bulk, self.ports.offers) = (None, false);
            (self.ports.draft, self.ports.voice) = (None, None);
            self.ports.is_quiet = is_pointed(ui);
            self.enters = Some(Enter::First);
        }
        // Deux rangs : le second est à ces boutons. Un seul : ils sont devant la croix.
        let (mut left, top) = if unites {
            (inner.left(), inner.top() + BAND_BUTTON + BAND_GAP)
        } else {
            (cross.left() - BETWEEN - whole, inner.top())
        };
        let end = if unites {
            let ports: Vec<ObjectId> = chosen.iter().map(|line| line.id.clone()).collect();
            self.unite_button(ui, see, key, (ports, cross), asks)
        } else {
            left
        };
        let room = vec2((end - BETWEEN - inner.left()).max(0.0), BAND_BUTTON);
        let (font, color) = (strong(SMALL), palette.on_active);
        if breadth(ui, &text, font.clone()) <= room.x {
            written(ui, &text, font, color, inner.min, room);
        } else {
            let short = details::checked_short(count, wired, hidden);
            let fits = |text: &&String| breadth(ui, text, font.clone()) <= room.x;
            let short = short.iter().find(fits).or(short.last()).unwrap_or(&text);
            written(ui, short, font, color, inner.min, room);
            let place = Rect::from_min_size(inner.min, room);
            let node = ui.interact(place, ui.scope_id().with("combien"), Sense::hover());
            node.on_hover_text(&text);
        }
        for (rank, ((name, button), width)) in buttons.into_iter().zip(widths).enumerate() {
            let place = Rect::from_min_size(pos2(left, top), vec2(width, BAND_BUTTON));
            left += width + BETWEEN;
            let response = self.button(ui, palette, (name, button), place);
            if !response.clicked() {
                continue;
            }
            let own = [Some(Bulk::Access), Some(Bulk::Trunk), None][rank];
            if own.is_some() {
                asks.extend(self.leave(ui.ctx(), 0).map(Ask::Write));
                self.ports.bulk = own.filter(|own| bulk != Some(*own));
                (self.ports.draft, self.ports.voice, self.ports.form) = (None, None, None);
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
            Bulk::Unite => return None,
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
        if seen.found.is_empty() {
            self.nothing(ui, see, asks);
            return;
        }
        let columns = Columns::of(ui.available_width(), &seen.names, see.session.changes());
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
            let mut goes = self.lines(ui, see, key, (seen, columns), 0..end, asks);
            // Ce que prennent les réglages du port déplié, entre sa ligne et la suivante.
            let mut apart = 0.0;
            if let Some((rank, port)) = open {
                let first = self.own.len();
                self.unfolded(ui, see, key, &port, asks);
                self.ports.within = self.own.get(first..).unwrap_or_default().to_vec();
                apart = ui.cursor().top() - top - seen.top(end);
                // Dans une image qui va se refaire, sa place n'est pas encore la bonne.
                let again = self.ports.again && self.ports.reveals;
                if std::mem::replace(&mut self.ports.reveals, again) {
                    let head = top + seen.top(end - 1);
                    let head = head - self.covered();
                    let whole = Rect::from_x_y_ranges(ui.max_rect().x_range(), head..=ui.cursor().top());
                    // Plus haut que le tiroir, c'est son début qui compte.
                    let room = ui.clip_rect().height();
                    ui.scroll_to_rect(whole.with_max_y(whole.bottom().min(whole.top() + room)), None);
                }
                goes = goes.or(self.lines(ui, see, key, (seen, columns), end..count, asks));
                if self.ports.open.is_none() && seen.extra == Some(rank) {
                    // Repliée, cette ligne s'en va : le clavier passe à la suivante, qui prend sa place, sinon à celle d'avant.
                    apart = seen.top(rank) - seen.top(end);
                    goes = (rank + 1 < count).then_some(rank + 1).or(rank.checked_sub(1));
                    if goes.is_none() {
                        let out = self.ports.way_out(key);
                        self.enters = Some(Enter::At(out.unwrap_or_else(|| filter_id(key))));
                    }
                }
            }
            if let Some((rank, line)) = goes.and_then(|rank| Some((rank, seen.line(rank)?))) {
                self.ports.row = Some(line.id.clone());
                self.enters = Some(Enter::At(row_id(key, &line.id)));
                // Elle n'est peut-être pas encore dessinée.
                let from = top + if rank < end { 0.0 } else { apart };
                let rows = from + seen.top(rank)..=from + seen.top(rank + 1);
                let place = Rect::from_x_y_ranges(ui.max_rect().x_range(), rows).expand2(vec2(0.0, 4.0));
                ui.scroll_to_rect(place.with_min_y(place.top() - self.covered()), None);
                ui.ctx().request_repaint();
            }
            bound_to(ui, ui.min_rect().intersect(ui.clip_rect()));
            ui.ctx()
                .accesskit_node_builder(ui.unique_id(), |node| node.set_multiselectable());
        });
    }

    /// Aucun port à montrer : ce qui manque, et de quoi y remédier.
    fn nothing(&mut self, ui: &mut Ui, see: &See<'_>, asks: &mut Vec<Ask>) {
        let (palette, shown) = (see.palette, self.ports.shown);
        let is_filtered = self.ports.vlan.is_some() || !self.ports.filter.trim().is_empty();
        let text = shown.nothing(is_filtered);
        ui.add_space(6.0);
        let (_, rect) = ui.allocate_space(vec2(ui.available_width(), RANK));
        let node = ui.interact(rect, ui.scope_id().with("aucun port"), Sense::hover());
        node.widget_info(|| WidgetInfo::labeled(Role::Label, true, text));
        clip_node(ui, &node);
        let painter = ui.painter();
        let galley = painter.layout_no_wrap(text.to_owned(), regular(SMALL), palette.second);
        painter.galley(rect.center() - galley.size() / 2.0, galley, palette.second);
        if shown != Shown::Wired || is_filtered || !see.session.changes() {
            return;
        }
        ui.add_space(ROWS);
        let button = Button::text(details::ADD_CABLE, Look::Framed);
        let button = button.with(Glyph::Plus).small();
        let size = vec2(button.needs(ui), SMALL_HEIGHT);
        let (_, line) = ui.allocate_space(vec2(ui.available_width(), SMALL_HEIGHT));
        let place = Rect::from_center_size(line.center(), size);
        let response = self.button(ui, palette, (details::ADD_CABLE, button), place);
        if response.clicked() {
            // L'équipement est choisi : l'outil part de lui.
            asks.push(Ask::Do(Action::Connect));
        }
    }

    /// Des lignes qui se suivent. Seules celles que l'on voit se dessinent, et celle qui a le clavier. Rend le rang où une touche l'envoie.
    fn lines(
        &mut self,
        ui: &mut Ui,
        see: &See<'_>,
        key: &(Work, ObjectId),
        (seen, columns): (&Seen, Columns),
        range: Range<usize>,
        asks: &mut Vec<Ask>,
    ) -> Option<usize> {
        if range.is_empty() {
            return None;
        }
        let tall = seen.top(range.end) - seen.top(range.start);
        let (_, whole) = ui.allocate_space(vec2(ui.available_width(), tall));
        let clip = ui.clip_rect();
        let start = whole.top() - seen.top(range.start);
        let place = |rank: usize| {
            let rows = start + seen.top(rank)..=start + seen.top(rank + 1);
            Rect::from_x_y_ranges(whole.x_range(), rows)
        };
        // La dernière qui commence avant cette hauteur.
        let at = |y: f32| {
            seen.tops
                .partition_point(|top| start + top <= y)
                .saturating_sub(1)
        };
        let shown = at(clip.top()).max(range.start)..(at(clip.bottom()) + 1).min(range.end);
        let stop = self.ports.row.as_ref();
        let stop = stop.and_then(|port| seen.lines().position(|line| line.id == *port));
        let stop = stop.unwrap_or(0);
        let apart = Some(stop).filter(|stop| range.contains(stop) && !shown.contains(stop));
        let mut goes = None;
        for rank in shown.chain(apart) {
            let Some(line) = seen.line(rank).filter(|_| range.contains(&rank)) else {
                continue;
            };
            let rect = place(rank);
            let id = row_id(key, &line.id);
            let moved = arrows(ui, id);
            if let Some(step) = moved {
                goes = Some(step.from(rank, seen.found.len()));
            }
            self.line(
                ui,
                see,
                (rect, id),
                (line, seen.name(rank), &seen.list, columns),
                (rank, seen.found.len(), stop),
                asks,
            );
        }
        goes
    }

    fn line(
        &mut self,
        ui: &mut Ui,
        see: &See<'_>,
        (rect, id): (Rect, Id),
        (line, name, list, columns): (&PortLine, f32, &PortList, Columns),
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
        if response.has_focus() && self.ports.row.as_ref() != Some(&line.id) {
            // Tab, ou une première entrée, l'y a mené.
            self.ports.row = Some(line.id.clone());
        }
        ui.ctx()
            .accesskit_node_builder(id, |node| node.set_expanded(is_open));
        let (ink, second) = if is_on {
            ui.painter().rect_filled(rect.expand2(OVER), 0, palette.active);
            (palette.on_active, palette.on_active)
        } else {
            if response.hovered() || is_open {
                palette.hover(ui.painter(), rect.expand2(OVER));
            }
            (palette.ink, palette.second)
        };
        let first = Rect::from_min_size(rect.min, vec2(rect.width(), FIRST));
        if checks && takes {
            self.ports.turn(&line.id);
            self.ports.turned = Some(rect.top());
        } else if checks || response.clicked() {
            self.ports.is_quiet = is_pointed(ui);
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
            let square = place.with_max_y(first.bottom());
            check(ui, palette, square, (is_on, is_on), (own.hovered(), ink));
            if own.clicked() {
                self.ports.row = Some(line.id.clone());
                self.ports.turn(&line.id);
                self.ports.turned = Some(rect.top());
            }
        }
        let room = columns.room(name);
        let (beside, most) = match room.after {
            None => (columns.name + BETWEEN, columns.name + 1.0),
            Some(_) => (0.0, room.width),
        };
        // Plus long que toute la ligne, il perd son milieu : sa fin dit quel port c'est.
        let short = shortened(ui, &line.name, most, &mono(TEXT));
        let text = short.as_deref().unwrap_or(&line.name);
        let at = pos2(rect.left() + columns.check, rect.top());
        written(ui, text, mono(TEXT), ink, at, vec2(most, FIRST));

        let corner = vec2(at.x + beside, at.y);
        let laid = port_row::lay(ui, line, list, room);
        laid.paint(ui.painter(), palette, corner, [ink, second]);
        if let Some((link, end)) = laid.link.zip(line.towards.first()) {
            let place = link.translate(corner);
            // Déplié, le clavier s'y arrête ; replié, la liste reste un seul arrêt.
            let sense = if is_open { Sense::click() } else { Sense::CLICK };
            let own = ui.interact(place, link_id(id), sense);
            self.own.push(own.id);
            own.widget_info(|| WidgetInfo::labeled(Role::Link, true, format!("Aller à {}", end.text)));
            clip_node(ui, &own);
            focus_ring(ui, &own, place, palette);
            let own = own.on_hover_cursor(CursorIcon::PointingHand);
            if own.clicked() {
                asks.push(Ask::Go(end.device.clone()));
            }
        }
        let at = pos2(rect.right() - CHEVRON / 2.0, first.center().y);
        chevron(ui, second, at, is_open);
        if !is_open {
            let edge = Stroke::new(1.0, palette.rule);
            ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, edge);
        }
        if !self.ports.is_quiet {
            focus_ring(ui, &response, rect.shrink(2.0), palette);
        }
        if short.is_some() || laid.is_cut {
            response.on_hover_text(line.spoken());
        }
    }
}

/// La flèche au bout de ce qui se déplie. Pas celle de la police : à côté d'un lien, elle dirait que la ligne mène à l'autre bout.
pub(super) fn chevron(ui: &Ui, color: Color32, at: Pos2, is_open: bool) {
    let (long, wide) = (4.0, 2.0);
    let points = if is_open {
        [vec2(-long, -wide), vec2(0.0, wide), vec2(long, -wide)]
    } else {
        [vec2(-wide, -long), vec2(wide, 0.0), vec2(-wide, long)]
    };
    let points = points.map(|by| at + by).to_vec();
    ui.painter().add(Shape::line(points, Stroke::new(1.5, color)));
}

/// Une ligne ou une case qui se touche. Un seul arrêt du clavier pour toute la liste ; un clic n'en fait pas un de plus.
pub(super) fn option(ui: &Ui, rect: Rect, id: Id, is_stop: bool) -> Response {
    let is_stop = is_stop || ui.memory(|memory| memory.has_focus(id));
    let sense = if is_stop { Sense::click() } else { Sense::CLICK };
    ui.interact(rect, id, sense)
}

/// Ce qu'en dit le lecteur d'écran.
pub(super) fn named(
    ui: &Ui,
    response: &Response,
    line: &PortLine,
    is_on: bool,
    (rank, count): (usize, usize),
) {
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
pub(super) enum Step {
    By(isize),
    First,
    Last,
}

impl Step {
    pub(super) fn from(&self, rank: usize, count: usize) -> usize {
        let last = count.saturating_sub(1);
        match self {
            Self::By(by) => rank.saturating_add_signed(*by).min(last),
            Self::First => 0,
            Self::Last => last,
        }
    }
}

/// Les flèches, Début et Fin, prises à la ligne qui a le clavier.
pub(super) fn arrows(ui: &Ui, id: Id) -> Option<Step> {
    if !ui.memory(|memory| memory.has_focus(id)) {
        return None;
    }
    let filter = EventFilter {
        vertical_arrows: true,
        ..EventFilter::default()
    };
    ui.memory_mut(|memory| memory.set_focus_lock_filter(id, filter));
    let keys = [
        (Key::ArrowDown, Step::By(1)),
        (Key::ArrowUp, Step::By(-1)),
        (Key::PageDown, Step::By(10)),
        (Key::PageUp, Step::By(-10)),
        (Key::Home, Step::First),
        (Key::End, Step::Last),
    ];
    let mut keys = keys.into_iter();
    ui.input_mut(|input| keys.find(|(key, _)| input.consume_key(Modifiers::NONE, *key)))
        .map(|(_, step)| step)
}

/// Une case à cocher au milieu de cette place : cochée, ou un trait si seule une partie l'est. Rend son carré.
pub(super) fn check(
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
