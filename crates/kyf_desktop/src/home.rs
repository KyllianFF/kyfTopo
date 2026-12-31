//! L'accueil (planches 3A et 3H) : de quoi commencer, les schémas récents, et l'aperçu de celui sur lequel on s'arrête.
//!
//! Rien n'est lu au survol, ni le fichier ni le réseau : l'aperçu montre le dernier dessin gardé sur ce poste.

mod order;
mod peek;

use crate::app::Sample;
use crate::bar::{drop_down, key, menu_frame};
use crate::canvas::miniature::Miniatures;
use crate::start::{self, Models};
use crate::strip;
use crate::theme::{self, Palette, RADIUS_PANEL, RADIUS_TOUCH, SMALL, TEXT, regular, shadow, strong};
use crate::widgets::{
    Button, Field, Glyph, HEIGHT, Line, Look, SMALL_HEIGHT, announce, bound, clip_node, focus_ring,
    menu_rule, menu_title, scroll_edge, scroll_style,
};
use eframe::egui::{
    self, Align, Align2, Color32, Context, Event, EventFilter, FontId, Id, Order, Popup, PopupKind, Pos2,
    Rect, RectAlign, Response, ScrollArea, Sense, SetOpenCommand, Stroke, StrokeKind, Ui, UiBuilder,
    WidgetInfo,
    accesskit::Role,
    pos2,
    text::{LayoutJob, TextWrapping},
    vec2,
};
use kyf_app::file_texts::{self, Clock};
use kyf_app::files::{LeftoverId, Recent, RecentId, Whereabouts, Work, shown_path};
use kyf_app::home_texts::{self as texts, menu};
use kyf_app::model::fold;
use kyf_app::session::Session;
use kyf_app::shortcuts::Action;
use kyf_app::tabs::{KeptWork, Preview, Tab, Tabs, Unsaved};
use order::{One, Order as Places, Slot};
use peek::Peek;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::time::Duration;

/// En dessous de cette largeur, la liste est seule.
const NARROW: f32 = 620.0;
/// À partir de celle-ci, le volet de gauche a trois modèles de front, et la liste ses colonnes.
const LARGE: f32 = 880.0;
/// Le volet de gauche, étroit puis large.
const PANE: (f32, f32) = (268.0, 384.0);
/// Autour de ce que contient un volet.
const PAD: egui::Vec2 = vec2(16.0, 18.0);
/// La même marge en fenêtre étroite.
const TIGHT: egui::Vec2 = vec2(12.0, 14.0);
/// Entre deux boutons, et entre deux modèles.
const GAP: f32 = 8.0;
/// Hauteur de la vignette d'un modèle.
const PICTURE: f32 = 72.0;
/// Hauteur de l'en-tête de la liste, puis d'une ligne.
const HEAD: f32 = 30.0;
const ROW: f32 = 48.0;
/// Largeur des colonnes : les équipements, la date, le bouton.
const COUNT: f32 = 66.0;
const DATE: f32 = 88.0;
const DOTS: f32 = 44.0;
/// La place de la barre de défilement.
const BAR: f32 = 14.0;
/// Avant le nom : la place du dessin.
const ICON: f32 = 40.0;
/// Largeur de la liste quand l'aperçu a sa place à côté : au moins, au plus. Puis celle de l'aperçu.
const LIST: (f32, f32) = (524.0, 760.0);
const BESIDE: (f32, f32) = (400.0, 1000.0);
/// Largeur du premier lancement.
const FIRST: f32 = 412.0;
/// Largeur d'un menu.
const MENU: f32 = 252.0;
/// Combien de schémas sans fichier se montrent d'abord.
const DRAFTS: usize = 3;
/// Le temps au bout duquel un fichier qui s'ouvre encore le dit, en secondes.
const SLOW: f64 = 0.5;
/// Au lancement, le temps laissé aux récents et aux travaux gardés pour se montrer ensemble, en secondes.
const PATIENCE: f64 = 0.15;
/// Après un clic sur un menu, une question, un message ou l'aperçu : le temps et la distance où un second clic est encore le même geste.
const DOUBLE: f64 = 0.5;
const NEAR: f32 = 8.0;
/// Taille d'un grand titre.
const TITLE: f32 = 22.0;

/// Désigne une ligne, d'une image à l'autre.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    /// Un fichier.
    File(RecentId),
    /// Un schéma sans fichier, resté d'un lancement d'avant.
    Draft(LeftoverId),
    /// Un schéma sans fichier, fermé depuis ce lancement.
    Closed(Work),
}

impl From<KeptWork> for Key {
    fn from(kept: KeptWork) -> Self {
        match kept {
            KeptWork::Closed(work) => Self::Closed(work),
            KeptWork::Left(id) => Self::Draft(id),
        }
    }
}

/// Ce que l'accueil demande.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    /// Un schéma vide.
    New,
    /// Choisir un fichier à ouvrir.
    Open,
    /// Importer un dessin d'un autre programme.
    Import,
    /// Partir de ce modèle.
    Model(Sample),
    /// Lire l'aperçu gardé sur ce poste.
    Peek(RecentId),
    /// Faire cela d'une ligne.
    Do(Act, Key),
}

/// Ce qui se fait d'une ligne.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    /// L'ouvrir dans un onglet.
    Open,
    /// Reprendre ce travail gardé, que son fichier n'a pas.
    Resume(Key),
    /// Aller à l'onglet qu'elle a déjà.
    Show(Work),
    /// Chercher son fichier.
    Find,
    /// La garder en haut, ou plus.
    Pin(bool),
    /// Copier son chemin.
    CopyPath,
    /// Ouvrir son dossier.
    Reveal,
    /// La retirer de la liste, ou l'écarter si elle n'a pas de fichier.
    Forget,
    /// Mettre son fichier à la Corbeille.
    Recycle,
    /// Demander à l'effacer.
    Erase,
}

/// Ce que l'accueil regarde.
pub struct See<'a> {
    /// Les récents, les onglets, et les travaux restés sans fichier.
    pub tabs: &'a Tabs,
    /// Les modèles.
    pub models: &'a mut Models,
    /// L'heure.
    pub clock: Clock<'a>,
    /// Les lignes que l'on vient de retirer : elles ne se voient plus, mais « Annuler » peut encore les rendre.
    pub hidden: &'a [Key],
    /// Une question est posée par-dessus.
    pub is_asking: bool,
    /// Le message en bas de la fenêtre.
    pub message: Message,
}

/// Le message en bas de la fenêtre : la liste défile au-dessus, et l'aperçu s'y pose.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Message {
    /// Il n'y en a pas.
    None,
    /// Il arrive : on ne sait pas encore où il sera.
    Coming,
    /// Le voici.
    At(Rect),
}

impl Message {
    /// Son bord du haut, s'il commence avant ce bord droit.
    fn top(self, right: f32) -> Option<f32> {
        match self {
            Self::At(place) if place.left() < right => Some(place.top()),
            _ => None,
        }
    }
}

/// Où va le clavier à l'arrivée.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Arrival {
    /// Au premier bouton.
    Start,
    /// À la ligne d'où l'on vient.
    Row,
    /// Dans la recherche.
    Search,
}

/// L'accueil, d'une image à l'autre.
#[derive(Default)]
pub struct Home {
    is_open: bool,
    arrives: Option<Arrival>,
    text: String,
    /// La ligne où s'arrête Tab.
    current: Option<Key>,
    /// Tous les schémas sans fichier, et non les premiers.
    shows_all: bool,
    /// Le menu d'une ligne.
    menu: Option<Menu>,
    opens: bool,
    /// Il vient de s'ouvrir au clavier, qui n'y est pas encore.
    enters: bool,
    /// Une de ses lignes a le clavier.
    is_in_menu: bool,
    /// Une question était posée à l'image d'avant.
    was_asking: bool,
    peek: Peek,
    pictures: Miniatures,
    /// Les lignes de la dernière image, dans l'ordre.
    keys: Vec<Key>,
    /// La place de chacune, et ce que l'on cherchait alors.
    places: Places,
    sorted_for: String,
    /// Le cadre de la liste à l'image d'avant, s'il y avait des lignes.
    frame: Option<Rect>,
    /// L'ordre vient de changer : la ligne qui a le clavier reste en vue.
    has_moved: bool,
    /// Les places de la dernière image : les lignes, et celles qui sont parties.
    spots: Vec<Key>,
    /// La souris a servi en dernier, et non le clavier. Où elle était.
    is_mouse: bool,
    pointer: Option<Pos2>,
    /// Ce qui est sous la souris garde sa place : dans la liste ou l'aperçu, puis dans la page entière.
    holds: Holds,
    /// Le volet de gauche et le haut de la page : on y vise des boutons.
    zones: Vec<Rect>,
    /// La hauteur laissée aux onglets.
    top: f32,
    /// Un clic vient de tomber sur ce qui couvrait l'accueil : là, et jusqu'à cette heure, le suivant ne compte pas.
    veil: Option<(Pos2, f64)>,
    /// L'aperçu, tel qu'il s'est dessiné.
    drawn: Option<Drawn>,
    /// Depuis quand on attend de savoir quelles lignes montrer.
    waits: Option<f64>,
    /// La ligne d'où l'on vient : la liste qui la porte peut arriver après, tant que l'on n'a rien fait.
    awaited: Option<Key>,
    /// Quand chaque schéma sans fichier de ce lancement s'est fermé.
    closed: HashMap<Work, Duration>,
    /// L'aperçu déjà demandé.
    sought: Option<RecentId>,
    /// Les boutons sous l'aperçu.
    foot: Vec<Id>,
    /// L'aperçu a sa place à côté de la liste : il montre toujours une ligne.
    is_wide: bool,
    /// La dernière ligne qu'il a montrée depuis que l'on est ici.
    kept: Option<Key>,
    /// De combien il s'arrête au-dessus du bas de la fenêtre, décidé quand il s'ouvre sur cette ligne : le message peut partir, il ne
    /// bouge pas.
    rise: Option<(Key, f32)>,
    /// Les fichiers que l'on ouvre, et depuis quand.
    opening: HashMap<RecentId, f64>,
    /// Ce que le message couvrait de la liste à l'image d'avant.
    covered: f32,
}

/// Ce que la souris retient.
#[derive(Clone, Copy, Default)]
struct Holds {
    /// Les lignes ne changent pas de place.
    rows: bool,
    /// La page ne monte pas quand le dernier onglet part.
    page: bool,
    /// La souris mène, sur la liste : elle ne défile pas vers le clavier.
    scroll: bool,
}

/// L'aperçu d'une ligne : ce qu'il en reste si elle part.
struct Drawn {
    key: Key,
    name: String,
    place: Rect,
    head: f32,
    foot: f32,
}

/// Le menu d'une ligne, tel qu'il s'est ouvert : ses choix ne changent plus sous la souris, et valent pour cette ligne.
struct Menu {
    key: Key,
    /// D'où il s'ouvre.
    at: Rect,
    align: RectAlign,
    name: String,
    lines: Vec<Choice>,
}

/// Une ligne du menu.
struct Choice {
    text: &'static str,
    key: Option<&'static str>,
    act: Act,
    why: Option<&'static str>,
    /// Un trait la sépare de celle d'avant.
    is_apart: bool,
}

/// Une ligne.
struct Row<'a> {
    key: Key,
    name: String,
    /// Sous le nom.
    under: String,
    glyph: Glyph,
    is_pinned: bool,
    /// Ce que l'on sait de son endroit.
    place: Whereabouts,
    /// Son fichier n'existe sûrement plus.
    is_gone: bool,
    devices: Option<usize>,
    time: Option<Duration>,
    picture: Picture<'a>,
    path: Option<&'a Path>,
    /// L'onglet où elle est déjà.
    tab: Option<Work>,
    /// Le travail gardé que son fichier n'a pas : c'est lui qui s'ouvre.
    draft: Option<Key>,
}

/// Son dernier dessin connu.
#[derive(Clone, Copy)]
enum Picture<'a> {
    /// Le voici, et sa date.
    Known(&'a Session, Duration),
    /// Il se lit.
    Waiting,
    /// Il n'y en a pas.
    Absent,
    /// Il n'y en aura pas.
    Protected,
}

impl<'a> Row<'a> {
    /// `tab` : l'onglet où il est. `draft` : son travail gardé.
    fn file(
        recent: &'a Recent,
        tabs: &'a Tabs,
        tab: Option<Work>,
        draft: Option<(Unsaved<'a>, Duration)>,
    ) -> Self {
        let (glyph, under) = match recent.whereabouts {
            Whereabouts::Here => (Glyph::Diagram, texts::folder(&recent.folder())),
            Whereabouts::Shared => (Glyph::Network, texts::SHARED.to_owned()),
            Whereabouts::Online => (Glyph::Network, texts::ONLINE.to_owned()),
            Whereabouts::Missing(_) => (Glyph::Warning, texts::MISSING.to_owned()),
            Whereabouts::Silent => (Glyph::Warning, texts::SILENT.to_owned()),
        };
        let mut row = Self {
            key: Key::File(recent.id()),
            name: recent.name(),
            under,
            glyph,
            is_pinned: recent.is_pinned,
            place: recent.whereabouts,
            is_gone: tabs.recents().is_surely_missing(recent.id()),
            devices: recent.devices,
            time: recent.modified,
            picture: match tabs.recents().preview(recent.id()) {
                Preview::Known(drawing) => Picture::Known(&drawing.session, drawing.taken),
                Preview::Waiting => Picture::Waiting,
                Preview::Absent if recent.is_protected => Picture::Protected,
                Preview::Absent => Picture::Absent,
            },
            path: Some(&recent.path),
            tab,
            draft: None,
        };
        if let Some((draft, time)) = draft {
            let is_missing = row.is_missing();
            row.under = if is_missing {
                texts::MISSING_DRAFT
            } else {
                texts::UNSAVED
            }
            .to_owned();
            row.devices = Some(draft.session.document().devices().len());
            row.time = Some(time);
            row.picture = Picture::Known(draft.session, time);
            row.draft = Some(draft.kept.into());
        }
        row
    }

    /// Les schémas sans fichier, et les travaux dont le fichier n'a pas de ligne, le plus récent d'abord.
    fn drafts(
        tabs: &'a Tabs,
        closed: &HashMap<Work, Duration>,
        lone: Vec<(Unsaved<'a>, Duration)>,
    ) -> Vec<Self> {
        let row = |key, name: String, under: &str, session: &'a Session, time: Duration| Self {
            key,
            name,
            under: under.to_owned(),
            glyph: Glyph::File,
            is_pinned: false,
            place: Whereabouts::Here,
            is_gone: false,
            devices: Some(session.document().devices().len()),
            time: Some(time),
            picture: Picture::Known(session, time),
            path: None,
            tab: None,
            draft: None,
        };
        let draft = |key, name, session, time| row(key, name, texts::NO_FILE, session, time);
        let own = tabs.closed_drafts().map(|tab| {
            let time = closed.get(&tab.work()).copied().unwrap_or_default();
            draft(Key::Closed(tab.work()), tab.name(), tab.session(), time)
        });
        let left = tabs.leftovers().iter();
        let left = left.filter(|left| left.note.closed && left.note.path.is_none());
        let left = left.map(|left| {
            let time = Duration::from_secs(left.note.written);
            draft(Key::Draft(left.id), left.note.name.clone(), &left.session, time)
        });
        let lone = lone.into_iter();
        let lone = lone.map(|(own, time)| row(own.kept.into(), own.name, texts::UNSAVED, own.session, time));
        let mut all: Vec<Self> = own.chain(left).chain(lone).collect();
        all.sort_by_key(|row| std::cmp::Reverse(row.time));
        all
    }

    /// Vrai si l'on montre un travail que nul fichier n'a en entier.
    fn is_draft(&self) -> bool {
        self.draft.is_some() || !matches!(self.key, Key::File(_))
    }

    /// Vrai si cette clé la désigne, ou désigne le travail gardé qu'elle porte.
    fn is(&self, key: Key) -> bool {
        self.key == key || self.draft == Some(key)
    }

    fn is_missing(&self) -> bool {
        matches!(self.place, Whereabouts::Missing(_))
    }

    /// Vrai s'il faut le voir : on ne sait pas l'ouvrir d'ici.
    fn is_alert(&self) -> bool {
        self.is_missing() || self.place == Whereabouts::Silent
    }

    /// Vrai si son fichier a pu changer ailleurs, sans qu'on aille le voir.
    fn is_far(&self) -> bool {
        matches!(
            self.place,
            Whereabouts::Shared | Whereabouts::Online | Whereabouts::Silent
        )
    }

    /// Ce que fait un clic, ou Entrée.
    fn act(&self) -> Act {
        match self.tab {
            Some(work) => Act::Show(work),
            None => match self.draft {
                Some(draft) => Act::Resume(draft),
                None if self.is_missing() => Act::Find,
                None => Act::Open,
            },
        }
    }

    /// La seconde ligne de l'aperçu.
    fn counts(&self, clock: Clock<'_>) -> String {
        let why = match (self.picture, self.place) {
            (Picture::Absent, Whereabouts::Online) => Some(texts::ONLINE),
            (Picture::Absent, Whereabouts::Silent) => Some(texts::SILENT),
            _ => None,
        };
        if let Some(why) = why {
            return texts::unseen(why, self.time, clock);
        }
        match self.key {
            _ if self.is_draft() => texts::draft(
                self.devices.unwrap_or_default(),
                self.time.unwrap_or_default(),
                clock,
            ),
            _ if self.is_missing() => texts::seen(self.devices, self.time, clock),
            _ if matches!(self.place, Whereabouts::Shared | Whereabouts::Silent) => {
                texts::shared(self.devices)
            }
            _ => texts::changed(self.devices, self.time, clock),
        }
    }

    /// Ce que dit un lecteur d'écran.
    fn spoken(&self, clock: Clock<'_>) -> String {
        let pinned = if self.is_pinned { ", épinglé" } else { "" };
        let open = if self.tab.is_some() { ", ouvert" } else { "" };
        format!(
            "{}{pinned}{open}, {}, {}",
            self.name,
            self.under,
            self.counts(clock)
        )
    }

    fn matches(&self, wanted: &str) -> bool {
        let folder = self.path.and_then(Path::parent);
        // Sans le nom de la personne : il répondrait à tout.
        let folder = folder.map(|folder| texts::folder(&shown_path(folder).to_string_lossy()));
        fold(&self.name).contains(wanted) || folder.is_some_and(|folder| fold(&folder).contains(wanted))
    }
}

/// Ce que montre la liste.
#[derive(Default)]
struct Rows<'a> {
    /// Dans l'ordre où elles se montrent.
    all: Vec<Row<'a>>,
    /// Les mêmes, par leur rang, et ce qu'il y a entre elles.
    slots: Vec<Slot>,
    /// La liste est vide, recherche mise à part.
    is_empty: bool,
}

impl Rows<'_> {
    /// Les places, dans l'ordre : les lignes, et celles qui sont parties.
    fn spots(&self) -> Vec<Key> {
        let spot = |slot: &Slot| match slot {
            Slot::Row(at) => self.all.get(*at).map(|row| row.key),
            Slot::Gone(key, _) => Some(*key),
            Slot::More(_) => None,
        };
        self.slots.iter().filter_map(spot).collect()
    }
}

/// Le nom d'une ligne pour egui.
fn id(key: Key) -> Id {
    Id::unique(("Récent", key))
}

fn dots_id(key: Key) -> Id {
    Id::unique(("Autres actions", key))
}

fn search_id() -> Id {
    Id::unique("Chercher un schéma")
}

fn menu_id() -> Id {
    Id::unique("Menu d'un récent")
}

fn veil_id() -> Id {
    Id::unique("Après un clic")
}

fn peek_id() -> Id {
    Id::unique("Aperçu d'un récent")
}

impl Home {
    /// Vrai si l'accueil se voit.
    pub fn is_open(&self) -> bool {
        self.is_open
    }

    /// Le montre. `returns` : on vient d'un schéma.
    pub fn open(&mut self, returns: bool) {
        if !std::mem::replace(&mut self.is_open, true) {
            let has_row = returns && self.current.is_some();
            self.arrives = Some(if has_row { Arrival::Row } else { Arrival::Start });
            self.awaited = self.current.filter(|_| returns);
            self.kept = None;
            self.peek.arrive();
        }
    }

    /// Le quitte. Ce qui était cherché reste.
    pub fn close(&mut self) {
        self.is_open = false;
        self.menu = None;
        self.frame = None;
        self.veil = None;
        self.drawn = None;
        self.zones.clear();
        self.top = 0.0;
        self.peek.reset();
    }

    /// La ligne qui a le clavier, ou à qui un menu ou une question le rendra. Aucune si l'on a demandé qu'elle s'en aille.
    fn keyed(&self, ctx: &Context, see: &See<'_>) -> Option<Key> {
        let current = self.current?;
        if matches!(current, Key::File(id) if see.tabs.recents().is_dismissed(id)) {
            return None;
        }
        let waits =
            self.arrives == Some(Arrival::Row) || self.menu.is_some() || see.is_asking || self.was_asking;
        (waits || self.has_keyboard(ctx, current)).then_some(current)
    }

    /// Vrai si le clavier est sur cette ligne, sur son bouton, ou sous son aperçu.
    fn has_keyboard(&self, ctx: &Context, key: Key) -> bool {
        let focused = ctx.memory(|memory| memory.focused());
        focused.is_some_and(|focused| {
            focused == id(key) || focused == dots_id(key) || self.foot.contains(&focused)
        })
    }

    /// Une ligne partie d'elle-même garde le clavier : rien ne se fait avant une flèche ou un clic. Sinon, elle le laisse à la suivante, ou
    /// à la précédente si c'était la dernière.
    fn keep_place(&mut self, ctx: &Context, rows: &Rows<'_>, keyed: Option<Key>) {
        let keys: Vec<Key> = rows.all.iter().map(|row| row.key).collect();
        let spots = rows.spots();
        let acts = |event: &Event| matches!(event, Event::Key { .. } | Event::PointerButton { .. });
        if let Some(key) = self.awaited.filter(|key| keys.contains(key)) {
            (self.current, self.arrives, self.awaited) = (Some(key), Some(Arrival::Row), None);
        } else if ctx.input(|input| input.events.iter().any(acts)) {
            self.awaited = None;
        }
        let gone = self.current.filter(|current| !keys.contains(current));
        if let Some(gone) = gone {
            let had = self.has_keyboard(ctx, gone);
            if keyed == Some(gone) && spots.contains(&gone) {
                if had && ctx.memory(|memory| memory.focused()) != Some(id(gone)) {
                    self.arrives = Some(Arrival::Row);
                }
            } else {
                let rank = self.spots.iter().position(|key| *key == gone).unwrap_or_default();
                let (before, after) = self.spots.split_at(rank.min(self.spots.len()));
                let is_left = |key: &&Key| keys.contains(key);
                let next = after.iter().find(is_left);
                let next = next.or_else(|| before.iter().rev().find(is_left)).copied();
                // Son travail est maintenant sur la ligne de son fichier.
                let same = rows.all.iter().find(|row| row.is(gone)).map(|row| row.key);
                self.current = same.or(next);
                if had {
                    self.arrives = Some(Arrival::Row);
                }
            }
        }
        if self.current.is_none() {
            self.current = keys.first().copied();
        }
        if self.current.is_none() && self.arrives == Some(Arrival::Row) {
            self.arrives = Some(Arrival::Start);
        }
        self.has_moved = self.spots != spots;
        (self.keys, self.spots) = (keys, spots);
    }

    /// Retient la ligne du schéma que l'on regarde : c'est là que l'accueil rendra le clavier.
    pub fn come_from(&mut self, tab: &Tab) {
        let key = |path: &Path| Key::File(RecentId::of(path));
        self.current = Some(tab.keeping().path().map_or(Key::Closed(tab.work()), key));
    }

    /// Retient quand chaque schéma sans fichier s'est fermé. À appeler même quand l'accueil ne se voit pas.
    pub fn date_drafts(&mut self, tabs: &Tabs, now: impl Fn() -> Duration) {
        self.closed.retain(|work, _| {
            let mut all = tabs.closed_drafts().chain(tabs.closed_unsaved());
            // Le disque peut encore refuser d'écarter celui-là : il reviendrait avec sa date.
            tabs.is_going_aside(*work) || all.any(|tab| tab.work() == *work)
        });
        for tab in tabs.closed_drafts().chain(tabs.closed_unsaved()) {
            self.closed.entry(tab.work()).or_insert_with(&now);
        }
    }

    /// Met le clavier sur cette ligne : elle vient de revenir.
    pub fn go_to(&mut self, key: Key) {
        self.current = Some(key);
        self.arrives = Some(Arrival::Row);
    }

    /// La ligne que l'aperçu montre. À côté de la liste, il en montre toujours une : la dernière, ou celle où va le clavier.
    fn lit(&self, rows: &Rows<'_>) -> Option<Key> {
        let spots = rows.spots();
        let is_there = |key: &Key| spots.contains(key);
        let shown = self.peek.shown();
        // Sous la souris, il ne change pas de schéma.
        let drawn = self.drawn.as_ref().filter(|_| self.is_mouse && self.is_on_peek());
        if let Some(drawn) = drawn.map(|drawn| drawn.key).filter(is_there)
            && (self.is_wide || shown.is_some())
        {
            return Some(drawn);
        }

        if !self.is_wide {
            return shown;
        }
        let kept = shown.or(self.kept).filter(is_there);
        kept.or(self.current).filter(is_there)
    }

    /// Vrai si la souris est sur l'aperçu.
    fn is_on_peek(&self) -> bool {
        let place = self.peek.place.map(|(place, _)| place);
        place
            .zip(self.pointer)
            .is_some_and(|(place, at)| place.contains(at))
    }

    /// Lit les gestes, avant tout le reste. Ce qui est sous la souris garde sa place jusqu'à ce qu'elle s'en aille, et ce que le clavier
    /// tient, jusqu'à une touche.
    fn feel(&mut self, ui: &Ui, now: f64) {
        let ctx = ui.ctx();
        let own = [ui.layer_id().id, veil_id(), strip::layer_id()];
        let events = ctx.input(|input| input.events.clone());
        for event in events {
            match event {
                Event::Key { pressed: true, .. } => self.is_mouse = false,
                Event::PointerMoved(at) => self.is_mouse |= self.pointer != Some(at),
                Event::MouseWheel { .. } => self.is_mouse = true,
                Event::PointerButton { pos, button, .. } => {
                    self.is_mouse = true;
                    let layer = ctx.layer_id_at(pos).filter(|layer| !own.contains(&layer.id));
                    if layer.is_some() && button == egui::PointerButton::Primary {
                        self.veil = Some((pos, now + DOUBLE));
                    }
                }
                _ => {}
            }
        }
        self.pointer = ctx.input(|input| input.pointer.hover_pos());
        let pointer = self.pointer;
        self.veil.take_if(|(at, until)| {
            now >= *until || pointer.is_some_and(|pointer| pointer.distance(*at) > NEAR)
        });
        let is_pressed = ctx.input(|input| {
            let pointer = &input.pointer;
            pointer.any_down() || pointer.any_pressed() || pointer.any_released()
        });
        let is_busy = is_pressed || self.menu.is_some();
        let is_on = |place: Rect| pointer.is_some_and(|at| place.contains(at));
        // L'aperçu et le menu d'une ligne se comptent à part ; l'image d'après, ils semblent encore là.
        let below = [own[0], veil_id(), peek_id(), menu_id()];
        let layer = pointer.and_then(|at| ctx.layer_id_at(at));
        let is_free = layer.is_some_and(|layer| below.contains(&layer.id));
        let is_on_list = is_free && self.frame.is_some_and(is_on);
        let rows = is_busy || is_on_list || self.is_on_peek();
        self.holds = Holds {
            rows,
            page: rows || is_free && self.zones.iter().any(|zone| is_on(*zone)),
            scroll: is_on_list && self.is_mouse,
        };
    }

    /// Couvre un instant l'endroit d'un clic tombé sur un menu, une question, un message ou l'aperçu : le second clic d'un double clic ne va
    /// pas à ce qu'il y avait dessous.
    fn cover(&self, ctx: &Context, now: f64) {
        let Some((at, until)) = self.veil else {
            return;
        };
        let size = vec2(2.0 * NEAR, 2.0 * NEAR);
        let area = egui::Area::new(veil_id())
            .order(Order::Middle)
            .fixed_pos(at - size / 2.0)
            .constrain(false)
            .fade_in(false)
            .show(ctx, |ui| _ = ui.allocate_exact_size(size, Sense::CLICK));
        ctx.move_to_top(area.response.layer_id);
        ctx.request_repaint_after_secs((until - now) as f32);
    }

    /// Vrai au lancement, tant que les récents ou les travaux gardés manquent : montrés l'un après l'autre, ils se pousseraient. Pas plus de
    /// [`PATIENCE`].
    fn is_waiting(&mut self, ctx: &Context, tabs: &Tabs, now: f64) -> bool {
        if tabs.recents().is_known() && tabs.knows_leftovers() {
            self.waits = None;
            return false;
        }
        let left = *self.waits.get_or_insert(now) + PATIENCE - now;
        if left > 0.0 {
            ctx.request_repaint_after_secs(left as f32);
        }
        left > 0.0
    }

    fn rows<'a>(&mut self, see: &See<'a>, now: f64, keyed: Option<Key>) -> Rows<'a> {
        let tabs = see.tabs;
        let recents = tabs.recents().all();
        let (mut works, mut lone) = (HashMap::new(), Vec::new());
        // Une empreinte par onglet et par image, et non par ligne.
        let own = |tab: &Tab| Some((RecentId::of(tab.keeping().path()?), tab.work()));
        let open: HashMap<RecentId, Work> = tabs.all().iter().filter_map(own).collect();
        let known: HashSet<RecentId> = recents.iter().map(Recent::id).collect();
        for draft in tabs.unsaved() {
            let time = match draft.kept {
                KeptWork::Closed(work) => self.closed.get(&work).copied(),
                KeptWork::Left(_) => draft.written,
            };
            let time = time.unwrap_or_default();
            // Un seul travail va sur la ligne de son fichier, et aucun si ce fichier est ouvert : elle mène alors à son onglet.
            if !draft.goes_beside && known.contains(&draft.file) {
                works.insert(draft.file, (draft, time));
            } else {
                lone.push((draft, time));
            }
        }
        let drafts = Row::drafts(tabs, &self.closed, lone);
        let files = recents.iter().map(|recent| {
            let id = recent.id();
            let mut row = Row::file(recent, tabs, open.get(&id).copied(), works.remove(&id));
            if self.opening.get(&id).is_some_and(|since| now - since >= SLOW) {
                texts::OPENING.clone_into(&mut row.under);
            }
            row
        });
        let wanted = fold(self.text.trim());
        let alone = drafts.len();
        let all: Vec<Row<'a>> = drafts.into_iter().chain(files).collect();
        let ones: Vec<One<'_>> = (all.iter().enumerate())
            .map(|(rank, row)| One {
                key: row.key,
                name: &row.name,
                draft: row.draft,
                is_alone: rank < alone,
                is_seen: !see.hidden.contains(&row.key) && row.matches(&wanted),
            })
            .collect();
        let most = (!self.shows_all && wanted.is_empty()).then_some(DRAFTS);
        let is_same = self.sorted_for == wanted;
        let (is_held, keyed) = (self.holds.rows && is_same, keyed.filter(|_| is_same));
        let mut slots = self.places.turn(&ones, is_held, keyed, most, see.hidden);
        let is_empty = tabs.recents().is_known() && slots.is_empty() && wanted.is_empty();
        self.sorted_for = wanted;
        let mut all: Vec<Option<Row<'a>>> = all.into_iter().map(Some).collect();
        let mut shown = Vec::with_capacity(all.len());
        for slot in &mut slots {
            if let Slot::Row(at) = slot {
                shown.extend(all.get_mut(*at).and_then(Option::take));
                *at = shown.len().saturating_sub(1);
            }
        }
        Rows {
            all: shown,
            slots,
            is_empty,
        }
    }

    /// Pose l'accueil dans toute la fenêtre, sous les onglets.
    pub fn show(&mut self, ui: &mut Ui, palette: &Palette, see: &mut See<'_>) -> Vec<Ask> {
        let now = ui.input(|input| input.time);
        self.feel(ui, now);
        let asks = self.draw(ui, palette, see, now);
        self.cover(ui.ctx(), now);
        asks
    }

    fn draw(&mut self, ui: &mut Ui, palette: &Palette, see: &mut See<'_>, now: f64) -> Vec<Ask> {
        let mut asks = Vec::new();
        let tabs = see.tabs;
        self.opening.retain(|id, _| tabs.is_opening_recent(*id));
        for since in self.opening.values() {
            // Un fichier lent le dit sur sa ligne.
            if now - since < SLOW {
                ui.ctx().request_repaint_after_secs((since + SLOW - now) as f32);
            }
        }
        let is_waiting = self.is_waiting(ui.ctx(), tabs, now);
        if is_waiting && tabs.all().is_empty() {
            // Rien encore : ce qui se montrerait changerait peut-être tout de suite pour le premier lancement.
            ui.painter().rect_filled(ui.max_rect(), 0, ground(ui));
            return asks;
        }
        let keyed = self.keyed(ui.ctx(), see);
        let rows = if is_waiting {
            Rows::default()
        } else {
            self.rows(see, now, keyed)
        };
        self.keep_place(ui.ctx(), &rows, keyed);
        // Une question avait le clavier. Sa réponse donnée, il revient d'où il venait.
        if std::mem::replace(&mut self.was_asking, see.is_asking) && !see.is_asking {
            let arrival = if self.current.is_some() {
                Arrival::Row
            } else {
                Arrival::Start
            };
            self.arrives = self.arrives.or(Some(arrival));
        }
        let is_blocked = see.is_asking || Popup::is_any_open(ui.ctx());
        let mut is_keyed = false;
        if !is_blocked {
            is_keyed = self.listen(ui.ctx(), &rows, &mut asks);
        }
        see.models.begin(ui.ctx());
        let top = if see.tabs.all().is_empty() {
            0.0
        } else {
            strip::HEIGHT
        };
        // Le dernier onglet parti, sa rangée garde sa hauteur tant que l'on vise quelque chose.
        self.top = if self.holds.page { self.top.max(top) } else { top };
        let all = ui.max_rect();
        ui.painter().rect_filled(all, 0, ground(ui));
        let all = all.with_min_y(all.top() + self.top);
        let whole = all.width();

        // Un schéma sans fichier dans un onglet n'est pas un premier lancement.
        if rows.is_empty && self.text.is_empty() && self.top == 0.0 {
            self.peek.reset();
            self.first(ui, palette, see, all, &mut asks);
            return asks;
        }
        self.zones.clear();
        let mut page = all;
        let mut pane = None;
        if whole >= NARROW {
            let width = if whole >= LARGE { PANE.1 } else { PANE.0 };
            let place = all.with_max_x(all.left() + width);
            self.zones.push(place);
            pane = Some((place, self.pane(ui, palette, see, place, &mut asks)));
            page = all.with_min_x(place.right());
        }
        let list = self.page(ui, palette, see, page, &rows, &mut asks);
        self.frame = (!list.rows.is_empty()).then_some(list.place);

        // L'aperçu, une fois tout le reste en place.
        let over = list.over;
        let focused = ui.memory(|memory| memory.focused());
        let on = focused.and_then(|focused| self.spots.iter().find(|key| id(**key) == focused));
        let (pointer, on_it) = (self.pointer, self.is_on_peek());
        let looks = peek::Now {
            time: now,
            pointer,
            over: over.filter(|_| !on_it),
            is_on_it: on_it,
            focused: on.copied().or(list.dots),
            // Pendant que Tab passe de l'un à l'autre, personne n'a le clavier : l'aperçu attend de savoir qui le prend.
            is_in_it: focused.map_or(is_keyed, |focused| self.foot.contains(&focused)),
            is_keyed,
            is_blocked: is_blocked || self.menu.is_some(),
        };
        if let Some(left) = self.peek.turn(&looks) {
            ui.ctx().request_repaint_after_secs(left as f32);
        }
        self.kept = self.peek.shown().or(self.kept);
        let shown = self.lit(&rows);
        if shown != list.lit {
            ui.ctx().request_repaint();
        }
        // Le message vient d'arriver : l'aperçu attend de savoir où il est.
        let shown = shown.filter(|_| self.is_wide || on_it || see.message != Message::Coming);
        self.rise.take_if(|(key, _)| shown != Some(*key));
        if let Some(row) = shown.and_then(|key| rows.all.iter().find(|row| row.key == key)) {
            // Il est lu sur ce poste, jamais dans le fichier.
            if let (Key::File(id), Picture::Waiting) = (row.key, row.picture) {
                asks.push(Ask::Peek(id));
                if self.sought.replace(id) != Some(id) {
                    ui.ctx().request_repaint();
                }
            } else {
                self.sought = None;
            }
            let place = list.rows.iter().find(|(key, _)| *key == row.key);
            let mut bottom = all.bottom() - if pane.is_some() { GAP } else { TIGHT.x };
            if !list.is_wide {
                let (_, rise) = *self.rise.get_or_insert_with(|| {
                    let right = pane.as_ref().map_or(all.right(), |pane| pane.0.right() + GAP);
                    let free = see.message.top(right).map(|top| top - GAP);
                    (row.key, all.bottom() - free.unwrap_or(bottom).min(bottom))
                });
                bottom = all.bottom() - rise;
            }
            let place = place.map(|(_, place)| *place);
            let spot = Spot::of(all.with_max_y(bottom), pane.as_ref(), &list, place);
            if let Some(act) = self.picture(ui, palette, row, &spot, see.clock) {
                asks.push(Ask::Do(act, row.key));
            }
        } else if let Some(drawn) = self.drawn.take_if(|drawn| shown == Some(drawn.key)) {
            self.fade(ui, palette, drawn);
        } else {
            (self.drawn, self.peek.place) = (None, None);
        }
        self.show_menu(ui, palette, &rows, &mut asks);
        let said = if rows.all.is_empty() && !self.text.is_empty() {
            texts::NOTHING
        } else {
            ""
        };
        announce(ui, "schémas trouvés", all.min, said);
        for ask in &asks {
            if let Ask::Do(Act::Open, Key::File(id)) = ask {
                self.opening.entry(*id).or_insert(now);
            }
        }
        asks
    }

    /// Les touches de la liste, avant que chacun ne prenne les siennes. Vrai si l'une d'elles vient de mener.
    fn listen(&mut self, ctx: &Context, rows: &Rows<'_>, asks: &mut Vec<Ask>) -> bool {
        let focused = ctx.memory(|memory| memory.focused());
        let own = self.keys.iter().position(|key| Some(id(*key)) == focused);
        // Sur la place d'une ligne partie : combien de lignes la précèdent.
        let left = self.spots.iter().position(|key| Some(id(*key)) == focused);
        let left = left.filter(|_| own.is_none()).map(|rank| {
            let before = self.spots.iter().take(rank);
            before.filter(|key| self.keys.contains(key)).count()
        });
        let is_searching = focused == Some(search_id());
        let (mut goes, mut is_keyed) = (None, false);
        let (mut escapes, mut finds, mut opens, mut removes) = (false, false, false, false);
        let last = self.keys.len().saturating_sub(1);
        let page = 8;
        ctx.input_mut(|input| {
            input.events.retain(|event| {
                let Event::Key {
                    key,
                    pressed: true,
                    repeat,
                    modifiers,
                    ..
                } = event
                else {
                    return true;
                };
                if modifiers.command && *key == egui::Key::F {
                    finds = true;
                    return false;
                }
                if *key == egui::Key::Tab {
                    is_keyed = true;
                    return true;
                }
                if *key == egui::Key::F10 && modifiers.shift_only() && own.is_some() {
                    opens = true;
                    return false;
                }
                if !modifiers.is_none() {
                    return true;
                }
                // Celle d'avant, et celle d'après.
                let at = goes.or(own).map(|at| (at.saturating_sub(1), at + 1));
                let at = at.or(left.map(|before| (before.saturating_sub(1), before)));
                let step = match (key, at) {
                    (egui::Key::Escape, _) => {
                        escapes = true;
                        return false;
                    }
                    // Personne n'a le clavier : la première flèche le donne à la liste.
                    (egui::Key::ArrowDown, None) if is_searching || focused.is_none() => 0,
                    (egui::Key::ArrowDown, Some((_, after))) => after,
                    (egui::Key::ArrowUp, Some((before, _))) => before,
                    (egui::Key::PageDown, Some((_, after))) => after + page - 1,
                    (egui::Key::PageUp, Some((before, _))) => (before + 1).saturating_sub(page),
                    (egui::Key::Home, Some(_)) => 0,
                    (egui::Key::End, Some(_)) => last,
                    (egui::Key::Menu, Some(_)) => {
                        opens = true;
                        return false;
                    }
                    (egui::Key::Delete, Some(_)) => {
                        // Restée enfoncée, elle viderait la liste.
                        removes |= !repeat;
                        return false;
                    }
                    _ => return true,
                };
                goes = Some(step.min(last));
                is_keyed = true;
                false
            });
        });
        // À côté de la liste, l'aperçu ne couvre rien : il reste.
        if escapes && (self.is_wide || !self.peek.dismiss()) && !self.text.is_empty() {
            self.text.clear();
        }
        if finds {
            self.arrives = Some(Arrival::Search);
        }
        if let Some(key) = goes.and_then(|rank| self.keys.get(rank)) {
            self.current = Some(*key);
            ctx.memory_mut(|memory| memory.request_focus(id(*key)));
        }
        let row = own.and_then(|rank| rows.all.get(rank));
        if removes && let Some(row) = row {
            asks.push(Ask::Do(Act::Forget, row.key));
        }
        if opens && let Some(row) = row {
            let place = ctx.read_response(id(row.key)).map(|response| response.rect);
            let at = place.map_or(Pos2::ZERO, |place| place.left_bottom() + vec2(ICON, 0.0));
            self.open_menu(row, Rect::from_pos(at), RectAlign::BOTTOM_START);
            self.enters = true;
        }
        is_keyed
    }

    fn open_menu(&mut self, row: &Row<'_>, at: Rect, align: RectAlign) {
        self.menu = Some(Menu {
            key: row.key,
            at,
            align,
            name: texts::actions(&row.name),
            lines: choices(row),
        });
        (self.opens, self.enters) = (true, false);
        self.current = Some(row.key);
        self.peek.reset();
    }

    /// Donne le clavier à ce bouton, si l'on arrive.
    fn welcome(&mut self, response: &Response, to: Arrival) {
        if self.arrives == Some(to) {
            self.arrives = None;
            response.request_focus();
        }
    }

    /// Le premier lancement.
    fn first(&mut self, ui: &mut Ui, palette: &Palette, see: &mut See<'_>, all: Rect, asks: &mut Vec<Ask>) {
        let width = FIRST.min(all.width() - 2.0 * 28.0);
        // Ce que prennent les textes et les boutons : le dessin a le reste.
        const REST: f32 = 356.0;
        let picture = (all.height() - REST).clamp(0.0, 176.0);
        let picture = if picture < 88.0 { 0.0 } else { picture };
        let needs = REST - 40.0 + picture;
        let left = (all.center().x - width / 2.0).round();
        let top = all.top() + ((all.height() - needs) / 2.0).max(16.0).round();
        let place = Rect::from_min_max(pos2(left, top), pos2(left + width + 12.0, all.bottom()));
        let mut child = ui.new_child(
            UiBuilder::new()
                .max_rect(place)
                .scope_id(Id::unique("Premier lancement")),
        );
        scroll_style(&mut child, palette, 6.0);
        ScrollArea::vertical()
            .auto_shrink([false, true])
            .show(&mut child, |ui| {
                ui.set_max_width(width);
                ui.spacing_mut().item_spacing.y = 12.0;
                if picture > 0.0 {
                    self.pictures.begin(ui.ctx());
                    let (rect, _) = ui.allocate_exact_size(vec2(width, picture), Sense::hover());
                    if let Some(session) = see.models.first() {
                        self.pictures.paint(ui.painter(), rect, session);
                    }
                    let line = Stroke::new(1.0, palette.border);
                    ui.painter()
                        .rect_stroke(rect, RADIUS_TOUCH, line, StrokeKind::Inside);
                    ui.add_space(4.0);
                }
                say(ui, texts::NONE_YET, strong(TITLE), palette.ink, Role::Heading);
                say(ui, texts::NONE_TEXT, regular(TEXT), palette.second, Role::Label);
                let new = whole(
                    Button::text(texts::NEW, Look::Primary).with(Glyph::Plus),
                    ui,
                    palette,
                );
                self.welcome(&new, Arrival::Start);
                if new.clicked() {
                    asks.push(Ask::New);
                }
                let model = whole(
                    Button::text(texts::FROM_MODEL, Look::Framed).with(Glyph::Grid),
                    ui,
                    palette,
                );
                drop_down(&model, palette, texts::MODELS, |ui| {
                    models_menu(ui, palette, asks)
                });
                let import = Button::text(texts::IMPORT, Look::Framed).with(Glyph::Take);
                if whole(import, ui, palette).clicked() {
                    asks.push(Ask::Import);
                }
                let open = Button::text(texts::OPEN, Look::Framed).with(Glyph::Folder);
                if whole(open, ui, palette).clicked() {
                    asks.push(Ask::Open);
                }
                let galley = lay(
                    ui,
                    texts::DROP,
                    regular(SMALL),
                    palette.second,
                    width,
                    Align::Center,
                );
                let (rect, node) = ui.allocate_exact_size(vec2(width, galley.size().y), Sense::hover());
                node.widget_info(|| WidgetInfo::labeled(Role::Label, true, texts::DROP));
                ui.painter().galley(rect.center_top(), galley, palette.second);
            });
        // Rien d'autre ne prend le clavier ici.
        self.arrives = None;
    }

    /// Le volet de gauche : commencer, puis les modèles. Rend le bas des trois boutons, puis de chaque rang de modèles : l'aperçu
    /// se pose sous les uns, et ne coupe pas les autres.
    fn pane(
        &mut self,
        ui: &mut Ui,
        palette: &Palette,
        see: &mut See<'_>,
        rect: Rect,
        asks: &mut Vec<Ask>,
    ) -> Vec<f32> {
        ui.painter().rect_filled(rect, 0, palette.surface);
        ui.painter().vline(
            rect.right() - 0.5,
            rect.y_range(),
            Stroke::new(1.0, palette.outline),
        );
        let width = rect.width() - 2.0 * PAD.x;
        let columns = if rect.width() >= PANE.1 { 3 } else { 2 };
        let place = Rect::from_min_max(rect.min + PAD, pos2(rect.right() - 2.0, rect.bottom()));
        let builder = UiBuilder::new()
            .max_rect(place)
            .scope_id(Id::unique("Volet de l'accueil"))
            .accessibility_role(Role::Group)
            .accessibility_label(texts::START);
        let mut child = ui.new_child(builder);
        scroll_style(&mut child, palette, 6.0);
        let mut feet = Vec::new();
        ScrollArea::vertical()
            .auto_shrink([false, true])
            .show(&mut child, |ui| {
                ui.set_max_width(width);
                ui.spacing_mut().item_spacing = vec2(GAP, GAP);
                say(ui, texts::START, strong(14.0), palette.ink, Role::Heading);
                let new = whole(
                    Button::text(texts::NEW, Look::Primary).with(Glyph::Plus),
                    ui,
                    palette,
                );
                self.welcome(&new, Arrival::Start);
                if new.clicked() {
                    asks.push(Ask::New);
                }
                let open = Button::text(texts::OPEN, Look::Framed).with(Glyph::Folder);
                if whole(open, ui, palette).clicked() {
                    asks.push(Ask::Open);
                }
                let import = Button::text(texts::IMPORT, Look::Framed).with(Glyph::Take);
                let import = whole(import, ui, palette);
                feet.push(import.rect.bottom());
                if import.clicked() {
                    asks.push(Ask::Import);
                }
                ui.add_space(12.0);
                say(ui, texts::MODELS, strong(14.0), palette.ink, Role::Heading);
                let card = ((width - (columns - 1) as f32 * GAP) / columns as f32).floor();
                for (rank, line) in Sample::MODELS.chunks(columns).enumerate() {
                    let height = PICTURE + start::NAME;
                    let (row, _) = ui.allocate_exact_size(vec2(width, height), Sense::empty());
                    feet.push(row.bottom());
                    for (at, sample) in line.iter().enumerate() {
                        let left = row.left() + at as f32 * (card + GAP);
                        let place = Rect::from_min_size(pos2(left, row.top()), vec2(card, height));
                        let response = see.models.card(ui, palette, rank * columns + at, place);
                        into_view(&response);
                        if response.clicked() {
                            asks.push(Ask::Model(*sample));
                        }
                    }
                }
                ui.add_space(PAD.y - GAP);
            });
        feet
    }

    /// Le titre, la recherche et la liste.
    fn page(
        &mut self,
        ui: &mut Ui,
        palette: &Palette,
        see: &See<'_>,
        rect: Rect,
        rows: &Rows<'_>,
        asks: &mut Vec<Ask>,
    ) -> List {
        let whole = ui.max_rect().width();
        let is_narrow = whole < NARROW;
        let is_wide = rect.width() - 2.0 * 20.0 >= LIST.0 + 16.0 + BESIDE.0;
        let pad = match (is_narrow, is_wide) {
            (true, _) => TIGHT,
            (_, true) => vec2(20.0, PAD.y),
            _ => PAD,
        };
        let mut inner = rect.shrink2(pad);
        let mut beside = None;
        if is_wide {
            let list = (inner.width() * 0.516).round().clamp(LIST.0, LIST.1);
            let width = (inner.width() - list - 16.0).min(BESIDE.1);
            inner.max.x = inner.left() + list + 16.0 + width;
            beside = Some(list);
        }
        // Le titre, et ce qui est à sa droite.
        let head = inner.with_max_y(inner.top() + HEIGHT);
        let title = lay(
            ui,
            texts::RECENT,
            strong(TITLE),
            palette.ink,
            f32::INFINITY,
            Align::LEFT,
        );
        let place = Align2::LEFT_CENTER.anchor_size(head.left_center(), title.size());
        let node = ui.interact(place, ui.scope_id().with("récents"), Sense::hover());
        node.widget_info(|| WidgetInfo::labeled(Role::Heading, true, texts::RECENT));
        ui.painter().galley(place.min, title, palette.ink);
        let mut below = head.bottom() + 14.0;
        if is_narrow {
            let more = Button::glyph(texts::MORE, Glyph::More).framed();
            let new = Button::text(texts::NEW, Look::Primary)
                .shows(texts::NEW_SHORT)
                .with(Glyph::Plus);
            let place = Rect::from_min_max(pos2(head.right() - HEIGHT, head.top()), head.max);
            let width = new.needs(ui);
            let at = pos2(place.left() - GAP - width, head.top());
            let mut child =
                ui.new_child(UiBuilder::new().max_rect(Rect::from_min_size(at, vec2(width, HEIGHT))));
            let new = new.show(&mut child, palette);
            self.welcome(&new, Arrival::Start);
            if new.clicked() {
                asks.push(Ask::New);
            }
            let mut child = ui.new_child(UiBuilder::new().max_rect(place));
            let more = more.show(&mut child, palette);
            drop_down(&more, palette, texts::MORE, |ui| {
                let keys = key(Action::Open);
                let open = Line::new(Role::MenuItem, texts::OPEN, MENU).key(&keys);
                if open.show(ui, palette).clicked() {
                    asks.push(Ask::Open);
                }
                let import = Line::new(Role::MenuItem, texts::IMPORT, MENU);
                if import.show(ui, palette).clicked() {
                    asks.push(Ask::Import);
                }
                menu_rule(ui, palette, MENU);
                menu_title(ui, palette, texts::MODELS, MENU);
                models_menu(ui, palette, asks);
            });
            let field = Rect::from_min_size(
                pos2(inner.left(), head.bottom() + 12.0),
                vec2(inner.width(), HEIGHT),
            );
            self.search(ui, palette, field);
            below = field.bottom() + 12.0;
        } else {
            let width = if whole >= LARGE { 260.0 } else { 180.0 };
            let field = head.with_min_x(head.right() - width);
            self.search(ui, palette, field);
        }
        let mut area = inner.with_min_y(below);
        if let Some(width) = beside {
            area.max.x = area.left() + width;
        }
        self.is_wide = is_wide;
        self.zones.push(rect.with_max_y(area.top()));
        let mut list = self.list(ui, palette, see, area, rows, whole >= LARGE, asks);
        list.edge = inner.right();
        list
    }

    fn search(&mut self, ui: &mut Ui, palette: &Palette, rect: Rect) {
        let has_text = !self.text.is_empty();
        let field = Field::new(search_id(), texts::SEARCH_NAME)
            .hint(texts::SEARCH)
            .room(36.0, if has_text { HEIGHT } else { 8.0 });
        let was = ui.memory(|memory| memory.has_focus(search_id()));
        let escapes = ui.input(|input| input.key_pressed(egui::Key::Escape));
        let response = field.show(ui, palette, rect, &mut self.text);
        Glyph::Search.paint(
            ui.painter(),
            pos2(rect.left() + 18.0, rect.center().y),
            palette.ink,
        );
        // Échap vide la recherche, et le clavier y reste.
        if was && escapes {
            response.request_focus();
        }
        self.welcome(&response, Arrival::Search);
        if response.changed() {
            self.peek.reset();
        }
        if has_text {
            let place = Rect::from_min_max(pos2(rect.right() - HEIGHT, rect.top()), rect.max);
            let mut child = ui.new_child(UiBuilder::new().max_rect(place.shrink(3.0)));
            let clear = Button::glyph(texts::CLEAR, Glyph::Close).small();
            if clear.show(&mut child, palette).clicked() {
                self.clear();
            }
        }
    }

    fn clear(&mut self) {
        self.text.clear();
        self.arrives = Some(Arrival::Search);
    }

    /// La liste, dans un cadre qui s'arrête à la dernière ligne.
    #[allow(clippy::too_many_arguments)]
    fn list(
        &mut self,
        ui: &mut Ui,
        palette: &Palette,
        see: &See<'_>,
        area: Rect,
        rows: &Rows<'_>,
        has_columns: bool,
        asks: &mut Vec<Ask>,
    ) -> List {
        let mut list = List {
            place: area,
            over: None,
            dots: None,
            lit: self.lit(rows),
            rows: Vec::new(),
            is_wide: self.is_wide,
            edge: area.right(),
            covered: 0.0,
            rises: false,
        };
        if rows.slots.is_empty() && self.text.is_empty() {
            // Rien tant qu'elle se lit.
            if rows.is_empty {
                self.nothing(ui, palette, area, texts::NONE_RECENT);
            }
            return list;
        }
        if rows.slots.is_empty() {
            self.nothing(ui, palette, area, texts::NOTHING);
            return list;
        }
        let head = if has_columns { HEAD } else { 0.0 };
        let needs = head + rows.slots.len() as f32 * ROW + 2.0;
        let frame = area.with_max_y((area.top() + needs).min(area.bottom()));
        list.place = frame;
        let line = Stroke::new(1.0, palette.outline);
        ui.painter()
            .rect(frame, RADIUS_PANEL, palette.field, line, StrokeKind::Inside);
        let inside = frame.shrink(1.0);
        // La dernière ligne peut monter au-dessus du message.
        let covered = see.message.top(frame.right());
        list.covered = covered.map_or(0.0, |top| (frame.bottom() + GAP - top).max(0.0));
        if self.holds.rows && see.message == Message::None {
            // Le message parti, le bas de la liste redescendrait sous la souris.
            list.covered = self.covered;
        }
        let was = std::mem::replace(&mut self.covered, list.covered);
        list.rises = self.covered > was;
        // La barre de défilement a toujours sa place à droite des colonnes et des boutons : la liste peut devenir longue sous la souris. Sans
        // elle, les lignes vont jusqu'au bord.
        let edge = inside.width() - BAR;
        let width = if needs > area.height() + 0.5 {
            edge
        } else {
            inside.width()
        };
        if has_columns {
            columns(
                ui,
                palette,
                Rect::from_min_size(inside.min, vec2(edge, HEAD)),
                inside.right(),
            );
        }
        let place = inside.with_min_y(inside.top() + head);
        let builder = UiBuilder::new()
            .max_rect(place)
            .scope_id(Id::unique("Liste des récents"))
            .accessibility_role(Role::ListBox)
            .accessibility_label(texts::RECENT);
        let mut child = ui.new_child(builder);
        scroll_style(&mut child, palette, 6.0);
        child.spacing_mut().item_spacing.y = 0.0;
        let scroll = ScrollArea::vertical().auto_shrink([false, false]);
        let shown = scroll.show(&mut child, |ui| {
            ui.set_max_width(width);
            for (rank, slot) in rows.slots.iter().enumerate() {
                let is_first = rank == 0;
                match slot {
                    Slot::More(count) => self.more(ui, palette, width, *count),
                    Slot::Gone(key, name) => {
                        self.gone(ui, palette, (*key, name), &list, (width, is_first));
                    }
                    Slot::Row(at) => {
                        if let Some(row) = rows.all.get(*at) {
                            let shape = (width, edge, is_first, has_columns);
                            self.row(ui, palette, row, shape, see, &mut list, asks);
                        }
                    }
                }
            }
            ui.add_space(list.covered);
        });
        scroll_edge(&child, palette, &shown);
        // Une ligne à moitié cachée n'est pas sous la souris.
        if ui
            .input(|input| input.pointer.hover_pos())
            .is_some_and(|at| !place.contains(at))
        {
            list.over = None;
        }
        self.arrives.take_if(|to| *to == Arrival::Row);
        list
    }

    /// Une ligne, puis son bouton.
    #[allow(clippy::too_many_arguments)]
    fn row(
        &mut self,
        ui: &mut Ui,
        palette: &Palette,
        row: &Row<'_>,
        (width, edge, is_first, has_columns): (f32, f32, bool, bool),
        see: &See<'_>,
        list: &mut List,
        asks: &mut Vec<Ask>,
    ) {
        let (_, rect) = ui.allocate_space(vec2(width, ROW));
        let edge = rect.left() + edge;
        // Un seul arrêt de Tab pour toute la liste, puis un pour le bouton de cette ligne.
        let is_stop = self.current == Some(row.key);
        let stop = if is_stop { Sense::FOCUSABLE } else { Sense::empty() };
        let response = ui.interact(rect, id(row.key), Sense::CLICK | stop);
        let clock = see.clock;
        let spoken = row.spoken(clock);
        response.widget_info(|| WidgetInfo::selected(Role::ListBoxOption, true, is_stop, &spoken));
        ui.ctx().accesskit_node_builder(response.id, |node| {
            node.clear_toggled();
            node.set_selected(is_stop);
        });
        clip_node(ui, &response);
        self.follow(ui, &response, is_stop, list);
        let place = Rect::from_center_size(pos2(edge - DOTS / 2.0, rect.center().y), vec2(28.0, 28.0));
        let dots = ui.interact(place, dots_id(row.key), Sense::CLICK | stop);
        let name = texts::actions(&row.name);
        dots.widget_info(|| WidgetInfo::labeled(Role::Button, true, &name));
        clip_node(ui, &dots);
        if dots.has_focus() {
            list.dots = Some(row.key);
        }
        if response.contains_pointer() {
            list.over = Some(row.key);
        }
        let has_menu = self.menu.as_ref().is_some_and(|menu| row.is(menu.key));
        // La liste a pu défiler entre l'appui et le relâcher : c'est alors une autre ligne qui est sous la souris.
        let released = ui.input(|input| input.pointer.any_released().then(|| input.pointer.interact_pos()));
        let is_on = |place: Rect| released.flatten().is_none_or(|at| place.contains(at));
        if response.clicked() && is_on(rect) {
            self.current = Some(row.key);
            asks.push(Ask::Do(row.act(), row.key));
        }
        if dots.clicked() && is_on(place) {
            // Leurs bords droits s'alignent.
            self.open_menu(row, place.expand2(vec2(0.0, 1.0)), RectAlign::BOTTOM_END);
            self.enters = !dots.clicked_by(egui::PointerButton::Primary);
        }
        if response.secondary_clicked() && is_on(rect) {
            let at = response.interact_pointer_pos().unwrap_or(rect.left_bottom());
            self.open_menu(row, Rect::from_pos(at), RectAlign::BOTTOM_START);
        }
        list.rows.push((row.key, rect));
        if !ui.is_rect_visible(rect) {
            return;
        }
        let painter = ui.painter().clone();
        // À côté de la liste, l'aperçu reste : la ligne qu'il montre se distingue de celle que la souris traverse.
        let is_under = response.hovered() || dots.hovered();
        let lit = is_under && !list.is_wide || response.has_focus() || has_menu || list.lit == Some(row.key);
        let (ink, second) = if lit {
            painter.rect_filled(rect, 0, palette.active);
            (palette.on_active, palette.on_active)
        } else {
            if is_under {
                palette.hover(&painter, rect);
            }
            (palette.ink, palette.second)
        };
        if !is_first {
            painter.hline(rect.x_range(), rect.top() + 0.5, Stroke::new(1.0, palette.rule));
        }
        // En contraste élevé, le fond du survol est blanc : l'ambre n'y tranche plus.
        let is_contrast = palette.scene == kyf_scene::theme::Theme::Contrast;
        let amber = if lit && is_contrast { ink } else { palette.warning };
        let middle = rect.center().y;
        let tint = if row.is_alert() { amber } else { ink };
        row.glyph
            .paint_in(&painter, pos2(rect.left() + 21.0, middle), 17.0, tint);
        let mut right = edge - DOTS;
        let day = row.time.map_or_else(|| "–".to_owned(), |time| clock.day(time));
        let at = pos2(right - DATE + 12.0, middle);
        painter.text(at, Align2::LEFT_CENTER, &day, regular(TEXT), ink);
        right -= DATE;
        if has_columns {
            let count = row.devices.filter(|_| !row.is_missing());
            let count = count.map_or_else(|| "–".to_owned(), |count| count.to_string());
            painter.text(
                pos2(right, middle),
                Align2::RIGHT_CENTER,
                &count,
                regular(TEXT),
                ink,
            );
            right -= COUNT;
        }
        let left = rect.left() + ICON;
        let room = right - left - 8.0;
        let pin = if row.is_pinned { 18.0 } else { 0.0 };
        let name = cut(ui, &row.name, strong(TEXT), ink, room - pin);
        let tint = if row.is_alert() { amber } else { second };
        let under = cut(ui, &row.under, regular(12.0), tint, room);
        let top = middle - (name.size().y + under.size().y + 1.0) / 2.0;
        let (width, below) = (name.size().x, name.size().y + 1.0);
        painter.galley(pos2(left, top), name, ink);
        painter.galley(pos2(left, top + below), under, tint);
        if row.is_pinned {
            let at = pos2(left + width + 12.0, top + below / 2.0);
            Glyph::Pin.paint_in(&painter, at, 13.0, ink);
        }
        if dots.hovered() || has_menu {
            let line = Stroke::new(1.0, palette.border);
            painter.rect(place, RADIUS_TOUCH, palette.field, line, StrokeKind::Inside);
            Glyph::More.paint(&painter, place.center(), palette.ink);
        } else {
            Glyph::More.paint(&painter, place.center(), ink);
        }
        focus_ring(ui, &response, rect.shrink(3.0), palette);
        focus_ring(ui, &dots, place, palette);
        if self.menu.is_none() {
            dots.on_hover_text(name_of_dots());
        }
    }

    /// Le clavier sur une ligne : il y arrive, y garde les flèches, et elle reste en vue. Tant que la souris vise, la liste ne défile pas
    /// pour lui ; une touche, elle, la fait défiler.
    fn follow(&mut self, ui: &Ui, response: &Response, is_stop: bool, list: &List) {
        let mut comes = response.gained_focus();
        if self.arrives == Some(Arrival::Row) && is_stop {
            self.arrives = None;
            response.request_focus();
            comes = true;
        }
        if response.has_focus() {
            let filter = EventFilter {
                vertical_arrows: true,
                horizontal_arrows: true,
                escape: true,
                ..EventFilter::default()
            };
            ui.memory_mut(|memory| memory.set_focus_lock_filter(response.id, filter));
        }
        let moves = (list.rises || self.has_moved) && response.has_focus();
        if (comes || moves) && !self.holds.scroll {
            let rect = response.rect;
            ui.scroll_to_rect(rect.with_max_y(rect.bottom() + list.covered), None);
        }
    }

    /// La place d'une ligne partie : elle la garde, et ne fait rien. Le clavier y reste s'il y était.
    fn gone(
        &mut self,
        ui: &mut Ui,
        palette: &Palette,
        (key, name): (Key, &str),
        list: &List,
        (width, is_first): (f32, bool),
    ) {
        let (_, rect) = ui.allocate_space(vec2(width, ROW));
        let is_stop = self.current == Some(key);
        let sense = if is_stop {
            Sense::focusable_noninteractive()
        } else {
            Sense::hover()
        };
        let response = ui.interact(rect, id(key), sense);
        let said = format!("{name}, {}", texts::LEFT);
        response.widget_info(|| WidgetInfo::labeled(Role::Label, true, &said));
        ui.ctx()
            .accesskit_node_builder(response.id, |node| node.set_label(said));
        clip_node(ui, &response);
        self.follow(ui, &response, is_stop, list);
        let painter = ui.painter();
        if !is_first {
            painter.hline(rect.x_range(), rect.top() + 0.5, Stroke::new(1.0, palette.rule));
        }
        let room = width - ICON - 12.0;
        let name = cut(ui, name, regular(TEXT), palette.second, room);
        let under = cut(ui, texts::LEFT, regular(12.0), palette.second, room);
        let top = rect.center().y - (name.size().y + under.size().y + 1.0) / 2.0;
        let below = name.size().y + 1.0;
        painter.galley(pos2(rect.left() + ICON, top), name, palette.second);
        painter.galley(pos2(rect.left() + ICON, top + below), under, palette.second);
        focus_ring(ui, &response, rect.shrink(3.0), palette);
    }

    /// La ligne qui montre les autres schémas sans fichier.
    fn more(&mut self, ui: &mut Ui, palette: &Palette, width: f32, count: usize) {
        let text = texts::more_drafts(count);
        let (rect, response) = ui.allocate_exact_size(vec2(width, ROW), Sense::click());
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &text));
        clip_node(ui, &response);
        into_view(&response);
        let painter = ui.painter();
        let ink = if response.hovered() {
            painter.rect_filled(rect, 0, palette.active);
            palette.on_active
        } else {
            palette.ink
        };
        painter.hline(rect.x_range(), rect.top() + 0.5, Stroke::new(1.0, palette.rule));
        let place = pos2(rect.left() + 21.0, rect.center().y);
        Glyph::Down.paint(painter, place, ink);
        let at = pos2(rect.left() + ICON, rect.center().y);
        painter.text(at, Align2::LEFT_CENTER, &text, regular(TEXT), ink);
        focus_ring(ui, &response, rect.shrink(3.0), palette);
        if response.clicked() {
            self.shows_all = true;
            self.current = self.keys.get(DRAFTS - 1).copied();
            self.arrives = Some(Arrival::Row);
        }
    }

    /// Pourquoi la liste est vide. Une recherche s'efface.
    fn nothing(&mut self, ui: &mut Ui, palette: &Palette, area: Rect, said: &str) {
        let height = 132.0;
        let frame = area.with_max_y((area.top() + height).min(area.bottom()));
        let line = Stroke::new(1.0, palette.outline);
        ui.painter()
            .rect(frame, RADIUS_PANEL, palette.field, line, StrokeKind::Inside);
        let text = lay(
            ui,
            said,
            regular(TEXT),
            palette.ink,
            frame.width() - 24.0,
            Align::Center,
        );
        let button = Button::text(texts::CLEAR, Look::Framed);
        let width = button.needs(ui);
        let is_searched = !self.text.is_empty();
        let all = text.size().y + if is_searched { 14.0 + HEIGHT } else { 0.0 };
        let top = frame.center().y - all / 2.0;
        let place = Rect::from_min_size(pos2(frame.center().x - text.size().x / 2.0, top), text.size());
        let node = ui.interact(place, ui.scope_id().with("rien"), Sense::hover());
        node.widget_info(|| WidgetInfo::labeled(Role::Label, true, said));
        let below = top + text.size().y + 14.0;
        ui.painter()
            .galley(pos2(frame.center().x, top), text, palette.ink);
        if !is_searched {
            return;
        }
        let place = Rect::from_min_size(pos2(frame.center().x - width / 2.0, below), vec2(width, HEIGHT));
        let mut child = ui.new_child(UiBuilder::new().max_rect(place));
        if button.show(&mut child, palette).clicked() {
            self.clear();
        }
    }

    /// Le menu d'une ligne, s'il est ouvert. Il reste celui de cette ligne, où qu'elle soit. Partie, plus rien ne s'y choisit : le fermer
    /// ferait tomber le clic sur ce qu'il cachait.
    fn show_menu(&mut self, ui: &Ui, palette: &Palette, rows: &Rows<'_>, asks: &mut Vec<Ask>) {
        let Some(menu) = &self.menu else {
            return;
        };
        let opens = std::mem::take(&mut self.opens);
        let is_there = rows.all.iter().any(|row| row.is(menu.key));
        let key = menu.key;
        let popup = Popup::new(menu_id(), ui.ctx().clone(), menu.at, ui.layer_id())
            .kind(PopupKind::Menu)
            .open_memory(opens.then_some(SetOpenCommand::Bool(true)))
            .accessible_name(menu.name.as_str())
            .gap(0.0)
            .align(menu.align)
            .align_alternatives(&[
                RectAlign::BOTTOM_START,
                RectAlign::BOTTOM_END,
                RectAlign::TOP_START,
                RectAlign::TOP_END,
            ])
            .frame(menu_frame(palette));
        let shown = popup.show(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let mut all = Vec::new();
            let asked = lines(ui, palette, &menu.lines, is_there, &mut all);
            rove(ui, &all, self.enters);
            self.is_in_menu = all.iter().any(Response::has_focus);
            self.enters &= ui.is_sizing_pass() || !self.is_in_menu;
            asked
        });
        match shown {
            None => {
                self.menu = None;
                // Le clavier revient à la ligne, s'il n'est pas parti ailleurs.
                if std::mem::take(&mut self.is_in_menu) || ui.memory(|memory| memory.focused()).is_none() {
                    self.arrives = self.arrives.or(Some(Arrival::Row));
                }
                ui.ctx().request_repaint();
            }
            Some(shown) => {
                if let Some(act) = shown.inner {
                    asks.push(Ask::Do(act, key));
                }
            }
        }
    }

    /// L'aperçu d'une ligne. Rend ce que l'on y demande.
    fn picture(
        &mut self,
        ui: &Ui,
        palette: &Palette,
        row: &Row<'_>,
        spot: &Spot,
        clock: Clock<'_>,
    ) -> Option<Act> {
        let width = spot.room.width();
        let inside = width - 2.0 * SIDE;
        let title = cut(ui, &row.name, strong(15.0), palette.ink, inside);
        let counts = row.counts(clock);
        let sub = lay(ui, &counts, regular(13.0), palette.second, inside, Align::LEFT);
        let note = match row.picture {
            Picture::Known(..) if row.draft.is_some() => {
                let text = if row.is_missing() {
                    texts::DRAFT_ALONE
                } else {
                    texts::DRAFT_KEPT
                };
                Some((Glyph::Warning, palette.warning, text.to_owned()))
            }
            Picture::Known(..) if row.is_missing() => {
                Some((Glyph::Warning, palette.warning, texts::LAST_KNOWN.to_owned()))
            }
            Picture::Known(_, taken) if row.is_far() => {
                Some((Glyph::Drive, palette.second, texts::aged(taken, clock)))
            }
            _ => None,
        };
        let note = note.map(|(glyph, tint, text)| {
            let galley = lay(ui, &text, regular(13.0), tint, inside - 24.0, Align::LEFT);
            (glyph, tint, text, galley)
        });
        let mut head = 10.0 + title.size().y + 3.0 + sub.size().y + 9.0;
        head += note.as_ref().map_or(0.0, |(.., galley)| galley.size().y + 8.0);
        // Trop étroit pour deux boutons côte à côte : l'un sous l'autre.
        let buttons = FOOT.map(|name| Button::text(name, Look::Framed).small().needs(ui));
        let stacks = buttons.iter().sum::<f32>() + GAP > inside;
        let foot = match (row.is_missing(), stacks) {
            (false, _) => 0.0,
            (true, false) => SMALL_HEIGHT + 18.0,
            (true, true) => 2.0 * SMALL_HEIGHT + GAP + 18.0,
        };
        let (place, image) = spot.fit(head.round(), foot);
        let is_wide = spot.is_wide;
        let (mut asked, mut ids) = (None, Vec::new());
        // Sous un menu ou une question, au-dessus du reste.
        let area = egui::Area::new(peek_id())
            .accessible_name(texts::picture(&row.name))
            .role(Role::Group)
            .order(Order::Middle)
            .fixed_pos(place.min)
            .constrain(false)
            .fade_in(true)
            .show(ui.ctx(), |ui| {
                let (rect, _) = ui.allocate_exact_size(place.size(), Sense::empty());
                // Un appui commencé sur l'aperçu d'une autre ligne n'y fait rien.
                let whole = ui.interact(rect, Id::unique(("Aperçu", row.key)), Sense::CLICK);
                let painter = ui.painter().clone();
                if !is_wide {
                    painter.add(shadow(palette).as_shape(rect, RADIUS_PANEL));
                }
                painter.rect_filled(rect, RADIUS_PANEL, palette.surface);
                let at = rect.min + vec2(SIDE, 10.0);
                let below = title.size().y + 3.0;
                painter.galley(at, title, palette.ink);
                let after = at.y + below + sub.size().y + 8.0;
                painter.galley(at + vec2(0.0, below), sub, palette.second);
                let mut spoken = format!("{}, {counts}", row.name);
                if let Some((glyph, tint, text, galley)) = note {
                    let line = galley.rows.first().map_or(0.0, |row| row.height());
                    glyph.paint(&painter, pos2(at.x + 8.0, after + line / 2.0), tint);
                    painter.galley(pos2(at.x + 24.0, after), galley, tint);
                    spoken = format!("{spoken}. {text}");
                }
                let image = Rect::from_min_size(rect.min + vec2(0.0, head.round()), vec2(width, image));
                let image = image.shrink2(vec2(1.0, 0.0));
                painter.hline(image.x_range(), image.top(), Stroke::new(1.0, palette.rule));
                let image = image.with_min_y(image.top() + 1.0);
                match row.picture {
                    Picture::Known(session, _) => self.pictures.paint_named(&painter, image, session),
                    Picture::Waiting => _ = painter.rect_filled(image, 0, palette.field),
                    Picture::Absent => {
                        spoken = format!("{spoken}. {}. {}", texts::NO_PICTURE[0], texts::NO_PICTURE[1]);
                        blank(ui, palette, image, texts::NO_PICTURE);
                    }
                    Picture::Protected => {
                        spoken = format!("{spoken}. {}", texts::PROTECTED);
                        blank(ui, palette, image, [texts::PROTECTED, ""]);
                    }
                }
                whole.widget_info(|| WidgetInfo::labeled(Role::Image, true, &spoken));
                let line = Stroke::new(1.0, if is_wide { palette.outline } else { palette.border });
                if foot > 0.0 {
                    let top = image.bottom();
                    painter.hline(image.x_range(), top, Stroke::new(1.0, palette.rule));
                    (asked, ids) = feet(ui, palette, row.key, pos2(rect.left(), top), width, true);
                }
                painter.rect_stroke(rect, RADIUS_PANEL, line, StrokeKind::Inside);

                if whole.clicked() {
                    asked = Some(row.act());
                }
                bound(ui);
            });
        self.foot = ids;
        self.peek.place = Some((area.response.rect, spot.is_beside));
        self.drawn = Some(Drawn {
            key: row.key,
            name: row.name.clone(),
            place,
            head: head.round(),
            foot,
        });
        asked
    }

    /// L'aperçu d'une ligne partie : au même endroit, sous le même nom, et rien n'y répond.
    fn fade(&mut self, ui: &Ui, palette: &Palette, drawn: Drawn) {
        let place = drawn.place;
        egui::Area::new(peek_id())
            .accessible_name(texts::picture(&drawn.name))
            .role(Role::Group)
            .order(Order::Middle)
            .fixed_pos(place.min)
            .constrain(false)
            .show(ui.ctx(), |ui| {
                let (rect, whole) = ui.allocate_exact_size(place.size(), Sense::hover());
                let painter = ui.painter().clone();
                if !self.is_wide {
                    painter.add(shadow(palette).as_shape(rect, RADIUS_PANEL));
                }
                painter.rect_filled(rect, RADIUS_PANEL, palette.surface);
                let title = cut(
                    ui,
                    &drawn.name,
                    strong(15.0),
                    palette.second,
                    rect.width() - 2.0 * SIDE,
                );
                painter.galley(rect.min + vec2(SIDE, 10.0), title, palette.second);
                let image = rect.shrink2(vec2(1.0, 0.0)).with_min_y(rect.top() + drawn.head);
                let image = image.with_max_y(rect.bottom() - drawn.foot.max(1.0));
                painter.hline(image.x_range(), image.top(), Stroke::new(1.0, palette.rule));
                blank(
                    ui,
                    palette,
                    image.with_min_y(image.top() + 1.0),
                    [texts::LEFT, ""],
                );
                let spoken = format!("{}. {}", drawn.name, texts::LEFT);
                whole.widget_info(|| WidgetInfo::labeled(Role::Image, true, &spoken));
                if drawn.foot > 0.0 {
                    painter.hline(image.x_range(), image.bottom(), Stroke::new(1.0, palette.rule));
                    let at = pos2(rect.left(), image.bottom());
                    feet(ui, palette, drawn.key, at, rect.width(), false);
                }
                let line = Stroke::new(
                    1.0,
                    if self.is_wide {
                        palette.outline
                    } else {
                        palette.border
                    },
                );
                painter.rect_stroke(rect, RADIUS_PANEL, line, StrokeKind::Inside);
                bound(ui);
            });
        self.foot.clear();
        self.drawn = Some(drawn);
    }
}

/// Les boutons sous l'aperçu d'un fichier parti.
const FOOT: [&str; 2] = [menu::FIND, menu::FORGET];
/// La marge de l'aperçu.
const SIDE: f32 = 14.0;

/// Pose ces boutons sous `corner`. Ils sont ceux de cette ligne : appuyer sur celui de l'une et relâcher sur celui d'une autre ne fait rien.
/// Rend ce que l'on demande, et les boutons.
fn feet(
    ui: &mut Ui,
    palette: &Palette,
    key: Key,
    corner: Pos2,
    width: f32,
    is_there: bool,
) -> (Option<Act>, Vec<Id>) {
    let inside = width - 2.0 * SIDE;
    let buttons = FOOT.map(|name| Button::text(name, Look::Framed).small().enabled(is_there));
    let sizes = buttons.each_ref().map(|button| button.needs(ui));
    let stacks = sizes.iter().sum::<f32>() + GAP > inside;
    let mut at = corner + vec2(SIDE, 9.0);
    let (mut asked, mut ids) = (None, Vec::new());
    for ((button, size), act) in buttons.into_iter().zip(sizes).zip([Act::Find, Act::Forget]) {
        let place = Rect::from_min_size(at, vec2(size.min(inside), SMALL_HEIGHT));
        at += if stacks {
            vec2(0.0, SMALL_HEIGHT + GAP)
        } else {
            vec2(place.width() + GAP, 0.0)
        };
        let own = Id::unique(("Bouton de l'aperçu", key, ids.len()));
        let mut child = ui.new_child(UiBuilder::new().max_rect(place).scope_id(own));
        let button = button.show(&mut child, palette);
        ids.push(button.id);
        if button.clicked() {
            asked = Some(act);
        }
    }
    (asked, ids)
}

/// La bulle du bouton d'une ligne.
fn name_of_dots() -> &'static str {
    "Autres actions"
}

/// Ce que la liste dit d'elle.
struct List {
    /// Son cadre.
    place: Rect,
    /// La ligne sous la souris.
    over: Option<Key>,
    /// Celle dont le bouton a le clavier.
    dots: Option<Key>,
    /// Celle que l'aperçu montrait en la dessinant.
    lit: Option<Key>,
    /// Où est chaque ligne.
    rows: Vec<(Key, Rect)>,
    /// L'aperçu a sa place à côté.
    is_wide: bool,
    /// Le bord droit de la page.
    edge: f32,
    /// Ce que le message en couvre, en bas. Vrai s'il vient d'en couvrir plus.
    covered: f32,
    rises: bool,
}

/// La place de l'aperçu.
struct Spot {
    room: Rect,
    /// La hauteur du dessin pour sa largeur, au plus.
    share: f32,
    /// Il se cale en bas de sa place, et non en haut.
    is_low: bool,
    /// Il ne couvre rien.
    is_wide: bool,
    /// On y va de côté.
    is_beside: bool,
    /// Où son bord libre peut s'arrêter sans couper un nom en deux.
    edges: Vec<f32>,
}

impl Spot {
    /// `row` : la ligne dont il parle. Il ne la couvre jamais.
    fn of(all: Rect, pane: Option<&(Rect, Vec<f32>)>, list: &List, row: Option<Rect>) -> Self {
        let area = list.place;
        if list.is_wide {
            let left = area.right() + 16.0;
            return Self {
                room: Rect::from_min_max(pos2(left, area.top()), pos2(list.edge, all.bottom() - PAD.y)),
                share: 0.82,
                is_low: false,
                is_wide: true,
                is_beside: true,
                edges: Vec::new(),
            };
        }
        if let Some((pane, feet)) = pane {
            // Sur les modèles : ni sur la liste, ni sur les trois boutons.
            let foot = feet.first().copied().unwrap_or_else(|| pane.top());
            let cards = feet.iter().skip(1);
            let corner = pos2(pane.left() + GAP, foot + 16.0);
            return Self {
                room: Rect::from_min_max(corner, pos2(pane.right() + GAP, all.bottom())),
                share: 0.75,
                is_low: false,
                is_wide: false,
                is_beside: true,
                edges: cards.map(|card| card + GAP / 2.0).collect(),
            };
        }
        let (left, right) = (all.left() + TIGHT.x, all.right() - TIGHT.x);
        let mut room = Rect::from_min_max(pos2(left, area.top()), pos2(right, all.bottom()));
        // En bas, sous la ligne ; au-dessus d'elle si elle est trop bas. La recherche ne se couvre jamais.
        const ENOUGH: f32 = 220.0;
        let row = row.unwrap_or(area);
        let below = room.bottom() - row.bottom();
        if below >= ENOUGH.min(row.top() - room.top()) {
            room.min.y = row.bottom();
        } else {
            room.max.y = row.top();
        }
        // Les lignes se suivent sans espace : toutes leurs limites se comptent depuis celle-ci.
        let count = ((room.bottom() - room.top()) / ROW) as usize;
        let first = room.top() + (row.top() - room.top()).rem_euclid(ROW);
        Self {
            room,
            share: 0.57,
            is_low: true,
            is_wide: false,
            is_beside: false,
            edges: (0..=count).map(|rank| first + rank as f32 * ROW).collect(),
        }
    }

    /// Sa place, et la hauteur de son dessin.
    fn fit(&self, head: f32, foot: f32) -> (Rect, f32) {
        /// Un dessin plus bas ne montre plus rien.
        const LEAST: f32 = 80.0;
        let room = self.room;
        let rest = head + foot;
        let image = (room.width() * self.share)
            .min(room.height() - rest)
            .max(96.0)
            .floor();
        let (free, way) = if self.is_low {
            (room.bottom() - rest - image, -1.0)
        } else {
            (room.top() + rest + image, 1.0)
        };
        // Passé le dernier nom, plus rien ne se coupe.
        let is_past = !self.is_low && self.edges.last().is_none_or(|last| free >= *last);
        let from = if self.is_low { room.bottom() } else { room.top() };
        let edges = self.edges.iter().filter(|edge| {
            let image = (**edge - from) * way - rest;
            image >= LEAST && (room.top() - 0.5..=room.bottom() + 0.5).contains(*edge)
        });
        let near = edges.min_by(|one, other| (*one - free).abs().total_cmp(&(*other - free).abs()));
        let edge = near.copied().filter(|_| !is_past).unwrap_or(free);
        let (top, bottom) = if self.is_low { (edge, from) } else { (from, edge) };
        let place = Rect::from_min_max(pos2(room.left(), top), pos2(room.right(), bottom));
        (place, place.height() - rest)
    }
}

/// Le fond de la page : celui des champs, pour que la liste s'y pose.
fn ground(ui: &Ui) -> Color32 {
    theme::background(ui.ctx())
}

/// Haut, bas, Début et Fin vont d'une ligne du menu à l'autre. `enters` : le clavier l'a ouvert, et y entre.
fn rove(ui: &Ui, lines: &[Response], enters: bool) {
    let Some(end) = lines.len().checked_sub(1) else {
        return;
    };
    let keys = [
        egui::Key::ArrowUp,
        egui::Key::ArrowDown,
        egui::Key::Home,
        egui::Key::End,
    ];
    let count = |key| ui.input_mut(|input| input.count_and_consume_key(egui::Modifiers::NONE, key));
    let [up, down, first, last] = keys.map(count);
    let at = lines.iter().position(Response::has_focus);
    let to = match at {
        _ if first > 0 => Some(0),
        _ if last > 0 => Some(end),
        Some(at) => Some((at + down).min(end).saturating_sub(up)),
        None if enters || down > 0 => Some(down.saturating_sub(1).min(end)),
        None if up > 0 => Some(end),
        None => None,
    };
    if let Some(to) = to.filter(|to| at != Some(*to)) {
        lines[to].request_focus();
    }
    if let Some(at) = to {
        let filter = EventFilter {
            vertical_arrows: true,
            ..EventFilter::default()
        };
        ui.memory_mut(|memory| memory.set_focus_lock_filter(lines[at].id, filter));
    }
}

/// Ce que propose le menu de cette ligne.
fn choices(row: &Row<'_>) -> Vec<Choice> {
    let choice = |text, act| Choice {
        text,
        key: None,
        act,
        why: None,
        is_apart: false,
    };
    let keyed = |text, act, key| Choice {
        key: Some(key),
        ..choice(text, act)
    };
    let first = match row.act() {
        Act::Show(_) => menu::SHOW,
        Act::Resume(_) => menu::DRAFT,
        Act::Find => menu::FIND,
        _ => menu::OPEN,
    };
    let mut all = vec![keyed(first, row.act(), "Entrée")];
    if row.draft.is_some() && row.is_missing() && row.tab.is_none() {
        all.push(choice(menu::FIND, Act::Find));
    }
    if row.path.is_none() {
        all.push(keyed(menu::SET_ASIDE, Act::Forget, "Suppr"));
        return all;
    }
    let pin = if row.is_pinned { menu::UNPIN } else { menu::PIN };
    all.push(choice(pin, Act::Pin(!row.is_pinned)));
    let apart = |choice| Choice {
        is_apart: true,
        ..choice
    };
    all.push(apart(choice(file_texts::COPY_PATH, Act::CopyPath)));
    all.push(Choice {
        why: (row.place == Whereabouts::Missing(true)).then_some(menu::NO_FOLDER),
        ..choice(file_texts::REVEAL, Act::Reveal)
    });
    all.push(apart(keyed(menu::FORGET, Act::Forget, "Suppr")));
    if !row.is_missing() {
        all.push(choice(menu::TRASH, Act::Recycle));
        all.push(apart(choice(menu::DESTROY, Act::Erase)));
    } else if row.is_gone {
        all.push(apart(choice(menu::CLEAR, Act::Erase)));
    }
    all
}

/// Les lignes du menu d'un schéma. Rend ce que l'on choisit. `is_there` : sa ligne est encore dans la liste.
fn lines(
    ui: &mut Ui,
    palette: &Palette,
    choices: &[Choice],
    is_there: bool,
    all: &mut Vec<Response>,
) -> Option<Act> {
    let mut asked = None;
    for choice in choices {
        if choice.is_apart {
            menu_rule(ui, palette, MENU);
        }
        let mut line = Line::new(Role::MenuItem, choice.text, MENU);
        if let Some(key) = choice.key {
            line = line.key(key);
        }
        let why = if is_there { choice.why } else { Some(menu::GONE) };
        if let Some(why) = why {
            line = line.because(why);
        }
        let line = line.show(ui, palette);
        if line.clicked() {
            asked = Some(choice.act);
        }
        all.push(line);
    }
    asked
}

/// Les six modèles, dans un menu.
fn models_menu(ui: &mut Ui, palette: &Palette, asks: &mut Vec<Ask>) {
    for sample in Sample::MODELS {
        let line = Line::new(Role::MenuItem, sample.name(), MENU);
        if line.show(ui, palette).clicked() {
            asks.push(Ask::Model(sample));
        }
    }
}

/// L'en-tête de la liste.
fn columns(ui: &mut Ui, palette: &Palette, rect: Rect, right: f32) {
    let painter = ui.painter().clone();
    let middle = rect.center().y;
    let end = rect.right() - DOTS - DATE;
    let places = [
        (rect.left() + 13.0, Align2::LEFT_CENTER),
        (end, Align2::RIGHT_CENTER),
        (end + 12.0, Align2::LEFT_CENTER),
    ];
    for (name, (x, align)) in texts::COLUMNS.into_iter().zip(places) {
        painter.text(pos2(x, middle), align, name, strong(12.0), palette.second);
    }
    painter.hline(
        rect.left()..=right,
        rect.bottom() - 0.5,
        Stroke::new(1.0, palette.rule),
    );
}

/// À la place du dessin, quand il n'y en a pas : un titre, et une phrase ou rien.
fn blank(ui: &Ui, palette: &Palette, rect: Rect, [title, text]: [&str; 2]) {
    ui.painter().rect_filled(rect, 0, palette.field);
    let width = (rect.width() - 48.0).min(340.0);
    let title = lay(ui, title, strong(TEXT), palette.ink, width, Align::Center);
    let text = lay(ui, text, regular(13.0), palette.second, width, Align::Center);
    let below = if text.is_empty() { 0.0 } else { 8.0 + text.size().y };
    let all = 28.0 + 16.0 + title.size().y + below;
    let mut at = pos2(rect.center().x, rect.center().y - all / 2.0);
    Glyph::EyeOff.paint_in(ui.painter(), at + vec2(0.0, 14.0), 26.0, palette.second);
    at.y += 44.0;
    let below = title.size().y + 8.0;
    ui.painter().galley(at, title, palette.ink);
    ui.painter().galley(at + vec2(0.0, below), text, palette.second);
}

/// Un bouton sur toute la largeur.
fn whole(button: Button<'_>, ui: &mut Ui, palette: &Palette) -> Response {
    let response = button.width(ui.available_width()).show(ui, palette);
    into_view(&response);
    response
}

/// Au clavier, ce qui a défilé revient à l'écran.
pub(crate) fn into_view(response: &Response) {
    if response.gained_focus() {
        response.scroll_to_me(None);
    }
}

pub(crate) fn say(ui: &mut Ui, text: &str, font: FontId, color: Color32, role: Role) {
    let galley = lay(ui, text, font, color, ui.available_width(), Align::LEFT);
    let (rect, node) = ui.allocate_exact_size(galley.size(), Sense::hover());
    node.widget_info(|| WidgetInfo::labeled(role, true, text));
    clip_node(ui, &node);
    ui.painter().galley(rect.min, galley, color);
}

pub(crate) fn lay(
    ui: &Ui,
    text: &str,
    font: FontId,
    color: Color32,
    width: f32,
    align: Align,
) -> std::sync::Arc<egui::Galley> {
    let mut job = LayoutJob::simple(text.to_owned(), font, color, width);
    job.halign = align;
    ui.painter().layout_job(job)
}

/// Sur une ligne, coupé par des points s'il est trop long.
pub(crate) fn cut(
    ui: &Ui,
    text: &str,
    font: FontId,
    color: Color32,
    width: f32,
) -> std::sync::Arc<egui::Galley> {
    let mut job = LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = TextWrapping::truncate_at_width(width.max(0.0));
    ui.painter().layout_job(job)
}
