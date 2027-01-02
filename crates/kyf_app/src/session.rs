//! Le schéma ouvert et sa vue.
//!
//! Le document change tout de suite, le plan un peu plus tard : entre les deux, ce qui est à l'écran est encore l'ancien. Tous les
//! rangs employés ici sont ceux du plan ; ce qui sort de la session vient du document, retrouvé par son identifiant.

mod areas;
mod beside;
mod change;
mod clear;
mod exits;
mod follow;
mod keyboard;
mod neighbours;
mod notes;
mod onlooker;
mod pages;
mod relating;
pub mod relations;
mod selection;

pub(crate) use areas::rect as rect_of;
pub use areas::{FoundArea, Handle};
pub use beside::Beside;
pub use change::{Live, Refused};
pub use exits::Way;
pub use keyboard::{Spot, Spots};
pub use notes::{FoundNote, Pen};
pub(crate) use pages::Memory;

use crate::files::{Others, Saving};
use crate::focus::{Chosen, Focus, Target};
use crate::following::Passing;
use crate::plan::{Plan, Version};
use change::{Aside, Drag};
use kyf_edit::{History, Ids};
use kyf_format::{Access, Kept, Routes};
use kyf_layout::{Hints, STRAND_STEP, Shortcuts, Texts, Wanted};
use kyf_model::{Device, Document, Link, ObjectId, fold};
use kyf_scene::label::{Label, Owner, Side};
use kyf_scene::{Item, MAX_ZOOM, MIN_STROKE, MIN_ZOOM, Point, Rect, Scene, Shape, View};
use pages::Pages;
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, OnceLock};

/// Zooms où s'arrêtent les boutons et les touches.
const ZOOM_STEPS: [f64; 16] = [
    0.01, 0.02, 0.03, 0.05, 0.1, 0.15, 0.25, 0.35, 0.5, 0.75, 1.0, 1.25, 1.5, 2.0, 3.0, 4.0,
];
/// Côté minimal de la zone cliquable d'un équipement, en pixels d'écran.
const MIN_TARGET: f64 = 16.0;
/// Entre l'icône d'un équipement et la poignée d'un bout de câble, en pixels d'écran.
const OUT: f64 = 9.0;
/// En dessous de cette taille à l'écran, un équipement n'a pas de poignée : elle serait plus visible que lui.
pub(crate) const SEEN: f64 = 22.0;
/// Entre les deux poignées d'un câble, au moins, en pixels d'écran.
const APART: f64 = 24.0;
/// Un câble se survole jusqu'à cette distance de chacun de ses bords, en pixels d'écran.
const GRAB: f64 = 6.0;
/// Essais pour cadrer tout le plan, dans chaque sens, au plus.
const FIT_STEPS: usize = 12;
/// Le plus près où va « Tout voir » : au-delà, trois équipements empliraient l'écran.
const FIT_MOST: f64 = 2.0;
/// La taille d'une zone de dessin qui n'en a pas encore.
const NO_SIZE: Point = Point { x: 1.0, y: 1.0 };

/// Place réservée aux barres quand on cadre le plan, en pixels d'écran.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Insets {
    /// À gauche.
    pub left: f64,
    /// À droite.
    pub right: f64,
    /// En haut.
    pub top: f64,
    /// En bas.
    pub bottom: f64,
}

/// Un élément à dessiner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shown<'a> {
    /// L'élément.
    pub item: &'a Item,
    /// Ce qu'il représente.
    pub target: Option<Target>,
    /// Vrai si une étiquette révélée le cache : il s'efface tant que dure le survol.
    pub covered: bool,
}

/// Un équipement trouvé.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Found<'a> {
    /// L'équipement.
    pub device: &'a Device,
    /// Son adresse qui contient le texte cherché, si ce n'est pas son nom.
    pub address: Option<&'a str>,
    /// La première page où il est, s'il n'est pas sur celle que l'on regarde.
    pub page: Option<usize>,
}

/// Ce que le survol ou le choix ajoute au plan.
#[derive(Default)]
struct Revealed {
    /// Les étiquettes qui attendaient.
    items: Vec<(Item, Target)>,
    /// Les rangs, dans la scène, des étiquettes qu'elles couvrent.
    covered: HashSet<usize>,
    /// Les étiquettes de ce qui est survolé dont le texte est coupé.
    cut: Vec<Label>,
}

/// Un schéma ouvert : le document, son plan, ses annulations, la vue, ce qui est survolé et ce qui est choisi.
///
/// Toutes les mesures d'écran sont en pixels logiques, depuis le coin en haut à gauche de la zone de dessin.
pub struct Session {
    /// Le schéma entier, toutes pages comprises.
    document: Arc<Document>,
    /// Ce que montre la page que l'on regarde : voir [`Session::sheet`].
    sheet: Arc<Document>,
    pages: Pages,
    /// Vrai si cette page attend son tout premier plan.
    is_undrawn: bool,
    /// Le dernier enregistré ; à défaut, celui qui a été ouvert. `None` pour un travail repris, que son fichier n'a pas encore.
    kept_as: Option<Arc<Document>>,
    /// L'état du document.
    version: Version,
    /// L'état de ce que montre la page. Le plan le montre si le sien est le même.
    seen: Version,
    plan: Arc<Plan>,
    /// Ce que le dessin de ce document doit garder. Vaut celui du plan, une fois qu'il le montre.
    memory: Arc<Hints>,
    /// Ce que son fichier dit et que cette version ne connaît pas.
    kept: Arc<Kept>,
    /// Les octets de son fichier, s'il ne peut que se copier.
    original: Option<Arc<[u8]>>,
    access: Access,
    /// Vrai si rien ne peut l'enregistrer : on regarde seulement.
    frozen: bool,
    history: History<Aside>,
    ids: Ids,
    /// Le déplacement en cours.
    drag: Option<Drag>,
    /// Ce qu'a laissé le dernier déplacement, en attendant le plan qui le montre.
    dropped: Option<Live>,
    /// Ce qui n'est plus là où le plan le montre : parti, ou dessiné par-dessus lui. Ne se vise pas.
    aside: Arc<HashSet<Target>>,
    revealed: Revealed,
    view: View,
    size: Point,
    /// Ce qui couvre les bords du plan.
    room: Insets,
    hovered: Option<Target>,
    /// Équipements et câbles, sans doublon.
    selection: Vec<ObjectId>,
    /// Les mêmes, par leurs rangs dans le plan.
    chosen: Chosen,
    /// L'équipement que l'on vient de poser déjà relié, puis celui d'où part son câble. Oublié dès que l'on choisit : voir
    /// [`Session::start`].
    chained: Option<(ObjectId, ObjectId)>,
    focus: Arc<Focus>,
    /// L'objet qui a le clavier.
    current: Option<ObjectId>,
    /// Ce que le plan ne montre pas encore des zones, ou plus à leur place.
    late: areas::Late,
    /// Le câble dont un bout est en main.
    apart: Option<ObjectId>,
    /// Les équipements où va le câble en main. `None` : il n'y en a pas.
    plugged: Option<Vec<ObjectId>>,
    /// Les équipements dont le nom s'écrit toujours : voir [`Self::always_name`].
    named: Vec<ObjectId>,
    /// D'où part la vue quand la fenêtre change de taille. `None` : rien ne l'a encore cadrée.
    frame: Option<Frame>,
    /// Le VLAN que l'on suit, et par où il passe : voir [`Self::follow`]. Il ne s'enregistre pas.
    following: Option<Arc<Passing>>,
    /// Ce que l'on voit des relations.
    related: relations::Shown,
    /// Le voisinage que l'on regarde : voir [`Self::turn_near`]. Il ne s'enregistre pas.
    near: Option<neighbours::Near>,
}

/// Ce que l'utilisateur a choisi de voir. La vue à une autre taille se calcule toujours de là, jamais d'une image à l'autre : revenir à
/// la première taille rend la première vue.
#[derive(Clone, Copy, Debug)]
struct Frame {
    /// Sa vue, et la taille de la zone de dessin à ce moment-là.
    view: View,
    size: Point,
    /// Ce que « Tout voir » a cadré, si cette vue est la sienne.
    whole: Option<Version>,
    /// La place laissée en bas par ce cadrage, en plus des barres : celle du message de l'ouverture.
    spare: f64,
    /// La vue à la taille de maintenant, sans bandeau.
    base: View,
    /// De combien un bandeau fait descendre le plan, en pixels d'écran. `None` : il n'a rien fait depuis cette vue.
    lowered: Option<f64>,
}

impl Frame {
    /// La vue à l'écran, si personne n'y a touché depuis.
    fn shown(&self) -> View {
        lowered(self.base, self.lowered.unwrap_or(0.0))
    }
}

/// La vue, plan descendu de `by` pixels d'écran.
fn lowered(view: View, by: f64) -> View {
    let origin = Point::new(view.origin.x, view.origin.y - by / view.zoom);
    View { origin, ..view }
}

/// La vue qui garde, d'une taille à l'autre, le même point au centre et le même zoom.
fn centered(view: View, from: Point, to: Point) -> View {
    let half = 2.0 * view.zoom;
    let origin = Point::new(
        view.origin.x + (from.x - to.x) / half,
        view.origin.y + (from.y - to.y) / half,
    );
    View { origin, ..view }
}

impl Session {
    /// Ouvre un document à 100 %, coin du plan en haut à gauche.
    pub fn new(document: Document) -> Self {
        let texts = Texts::of(&document);
        Self::with_texts(document, &texts)
    }

    /// Comme [`Session::new`], avec des textes que le document ne donne pas tels quels. Ils ne valent que pour ce
    /// premier plan.
    pub fn with_texts(document: Document, texts: &Texts) -> Self {
        let document = Arc::new(document);
        let plan = Plan::new(Version::next(), document.on_page(0), texts, None);
        let pages = Pages::new(&document, None);
        Self::showing(document, plan, pages)
    }

    /// Un schéma enregistré : `memory` a ses routes, `kept` ce que son fichier dit et qui ne se connaît pas.
    #[cfg(test)]
    pub(crate) fn reopened(document: Document, memory: &Hints, kept: Kept, access: Access) -> Self {
        Self::read(document, |_| memory.clone(), None, (kept, access), None)
    }

    /// Une copie de ce qui s'enregistre, à une seule page et sans son fichier : ses relations se montrent et se disent comme là-bas.
    pub(crate) fn copied(document: Document, memory: &Hints, saving: &crate::files::Saving) -> Self {
        let newer = relations::newer(&saving.kept, &document);
        let apart = (Kept::default(), Access::Write);
        let mut own = Self::read(document, |_| memory.clone(), None, apart, Some(newer));
        own.relate_like(saving);
        own
    }

    /// La même chose, pour un fichier : `routes` a celles de toutes ses pages.
    pub(crate) fn from_file(document: Document, routes: Routes, kept: Kept, access: Access) -> Self {
        let first =
            |sheet: &Document| Hints::from_routes(sheet, |id| routes.get(0, id).map(crate::files::drawn));
        Self::read(document, first, Some(&routes), (kept, access), None)
    }

    fn read(
        document: Document,
        memory: impl FnOnce(&Document) -> Hints,
        routes: Option<&Routes>,
        (kept, access): (Kept, Access),
        newer: Option<Arc<HashSet<ObjectId>>>,
    ) -> Self {
        // Tel que nous l'écrirons : une de ses versions, relue, est alors la même.
        let said = match document.explicit() {
            Cow::Owned(said) => Some(said),
            Cow::Borrowed(_) => None,
        };
        let document = Arc::new(said.unwrap_or(document));
        let sheet = document.on_page(0);
        let memory = memory(&sheet);
        let texts = Texts {
            newer: newer.unwrap_or_else(|| relations::newer(&kept, &sheet)),
            ..Texts::of(&sheet)
        };
        let plan = Plan::new(Version::next(), sheet, &texts, Some(&memory));
        let pages = Pages::new(&document, routes);
        Self {
            kept: Arc::new(kept),
            access,
            ..Self::showing(document, plan, pages)
        }
    }

    /// Une session qui commence par ce plan, celui de la page que l'on regarde.
    fn showing(document: Arc<Document>, plan: Plan, pages: Pages) -> Self {
        Self::with_plan(document, Arc::new(plan), pages)
    }

    /// La même, avec un plan qu'une autre montre peut-être aussi.
    fn with_plan(document: Arc<Document>, plan: Arc<Plan>, pages: Pages) -> Self {
        let version = plan.version();
        let following = plan.following().cloned();
        Self {
            kept_as: Some(Arc::clone(&document)),
            document,
            sheet: Arc::clone(plan.document()),
            pages,
            is_undrawn: false,
            version,
            seen: version,
            memory: Arc::clone(&plan.memory),
            plan,
            kept: Arc::default(),
            original: None,
            access: Access::Write,
            frozen: false,
            history: History::default(),
            ids: Ids::random(),
            drag: None,
            dropped: None,
            aside: Arc::default(),
            revealed: Revealed::default(),
            view: View::default(),
            size: NO_SIZE,
            room: Insets::default(),
            hovered: None,
            selection: Vec::new(),
            chosen: Chosen::default(),
            chained: None,
            focus: Arc::default(),
            current: None,
            late: areas::Late::default(),
            apart: None,
            plugged: None,
            named: Vec::new(),
            frame: None,
            following,
            related: relations::Shown::default(),
            near: None,
        }
    }

    /// Ce que le tracé a dû simplifier : rien, pour un vrai schéma.
    pub fn shortcuts(&self) -> Shortcuts {
        self.plan.shortcuts()
    }

    /// Le document ouvert, avec tout ce qui vient d'y changer.
    pub fn document(&self) -> &Document {
        &self.document
    }

    /// Le même, à garder tant qu'il ne change pas.
    pub fn shared(&self) -> &Arc<Document> {
        &self.document
    }

    /// Si le schéma peut changer, et sinon pourquoi.
    pub fn access(&self) -> &Access {
        &self.access
    }

    /// Il ne pourra que se copier : garde les octets de son fichier.
    pub(crate) fn keep_original(&mut self, bytes: &[u8]) {
        self.original = Some(bytes.into());
    }

    /// Ce qu'il faut pour l'enregistrer tel qu'il est maintenant. Pendant un déplacement : comme avant lui.
    pub fn saving(&self) -> Saving {
        let is_drawn = self.plan.version() == self.seen;
        let routes = is_drawn.then(|| Arc::clone(&self.memory));
        Saving {
            routes: Arc::new(routes.map_or_else(OnceLock::new, OnceLock::from)),
            version: self.version,
            document: Arc::clone(&self.document),
            sheet: Arc::clone(&self.sheet),
            page: self.page(),
            others: Arc::new(Others::new(self.others())),
            kept: Arc::clone(&self.kept),
            original: self.original.clone(),
            relations: self.asked_relations(),
            memory: Arc::clone(&self.memory),
        }
    }

    /// L'état de ce document : un autre à chaque changement, annulations comprises.
    pub fn version(&self) -> Version {
        self.version
    }

    /// Vrai si le document n'est plus le dernier enregistré ; jamais enregistré, celui qui a été ouvert. Défaire à la main ce qu'on a
    /// fait le rend égal, comme l'annuler.
    pub fn is_changed(&self) -> bool {
        let is_same = |kept: &Arc<Document>| Arc::ptr_eq(&self.document, kept) || self.document == *kept;
        !self.kept_as.as_ref().is_some_and(is_same)
    }

    /// Vrai si son fichier dit de cet agrégat une négociation que cette version ne connaît pas. Le document, lui, la dit non précisée.
    pub fn has_newer_negotiation(&self, bundle: &ObjectId) -> bool {
        !self.kept.unknown_negotiation(bundle).is_empty()
    }

    /// Vrai si son fichier dit de cette relation une sorte que cette version ne connaît pas. Le document, lui, la lit comme une dépendance.
    pub fn has_newer_kind(&self, relation: &ObjectId) -> bool {
        !self.kept.unknown_relation(relation).is_empty()
    }

    /// Les sortes inconnues des relations de cette copie, prise de ce schéma.
    pub(crate) fn kinds_of(&self, clip: &kyf_edit::Clip) -> kyf_format::Kinds {
        self.kept.kinds(clip.relations())
    }

    /// Vrai si son fichier a des réglages que cette version ne montre pas. Ses zones, ses notes, ses images et ses relations n'en sont pas.
    pub fn has_unshown(&self) -> bool {
        self.kept.has_unknown()
    }

    /// Son fichier contient maintenant ce document-là, qui n'est peut-être déjà plus le sien. `None` : il ne contient pas ce travail.
    pub fn set_kept(&mut self, document: Option<Arc<Document>>) {
        self.kept_as = document;
    }

    /// Interdit ou permet de le modifier. Ce que son format interdit, voir [`Session::access`], reste interdit.
    pub fn freeze(&mut self, frozen: bool) {
        self.frozen = frozen;
    }

    /// Reprend la vue d'un autre : le même schéma, relu, à la même page.
    pub fn look_like(&mut self, other: &Self) {
        (self.size, self.room) = (other.size, other.room);
        self.turn_like(other);
        self.set_view(other.view);
        // « Tout voir » le reste : c'est le même schéma.
        let is_same = |version: &Version| *version == other.seen;
        self.frame = other.frame.map(|frame| Frame {
            whole: frame.whole.filter(is_same).map(|_| self.seen),
            ..frame
        });
        self.follow(other.followed());
        self.show_relations_like(other.asked_relations());
        self.near_like(other);
    }

    /// Ce qui est à l'écran. Il peut avoir un peu de retard sur le document : voir [`Session::draft`].
    pub fn plan(&self) -> &Arc<Plan> {
        &self.plan
    }

    /// La scène du plan.
    pub fn scene(&self) -> &Scene {
        self.plan.scene()
    }

    /// La vue.
    pub fn view(&self) -> View {
        self.view
    }

    /// Change la vue. Un zoom hors bornes est ramené à la borne.
    pub fn set_view(&mut self, view: View) {
        self.change_zoom(view.zoom);
        self.view.origin = view.origin;
    }

    /// Change le zoom seul. Ce qui est révélé ne vaut que pour un zoom : il se recalcule.
    fn change_zoom(&mut self, zoom: f64) {
        let zoom = clamp_zoom(zoom);
        if std::mem::replace(&mut self.view.zoom, zoom) != zoom {
            self.reveal_labels();
        }
    }

    /// Donne la taille de la zone de dessin, sans toucher à la vue. Rend vrai si elle a changé.
    pub fn resize(&mut self, width: f64, height: f64) -> bool {
        let size = Point::new(width.max(1.0), height.max(1.0));
        std::mem::replace(&mut self.size, size) != size
    }

    /// La fenêtre a cette taille : la vue la suit. `insets` : les barres. Elle recadre tout si l'on voyait encore ce que montre « Tout
    /// voir », et si plus aucun équipement ne se verrait. Sinon, le point au centre y reste, au même zoom. `is_held` : un geste est en
    /// cours, et seul le centre compte.
    pub fn reframe(&mut self, width: f64, height: f64, insets: Insets, is_held: bool) {
        // Réduite dans la barre des tâches, une fenêtre n'a plus de taille : rien ne change.
        if width <= 1.0 || height <= 1.0 {
            return;
        }
        let before = self.size;
        let is_whole = self
            .frame
            .is_some_and(|frame| frame.whole.is_some() && frame.shown() == self.view);
        let shows_all = is_whole && before != Point::new(width, height) && self.shows_all(insets);
        // La toute première taille ne vient d'aucune autre.
        if !self.resize(width, height) || before == NO_SIZE {
            return;
        }
        let mut frame = self.framed(before);
        let is_held = is_held || self.drag.is_some();
        if is_held {
            frame.base = centered(frame.base, before, self.size);
        } else if frame.whole == Some(self.seen) {
            self.fit_above(insets, frame.spare);
            return;
        } else {
            frame.base = centered(frame.view, frame.size, self.size);
        }
        self.set_view(frame.shown());
        if !is_held && shows_all && !self.shows_all(insets) {
            // Le schéma a changé depuis « Tout voir », et l'on voyait encore tout : rien n'en sort.
            self.fit_above(insets, frame.spare);
            return;
        }
        if !is_held && self.size != frame.size && !self.shows_device(insets) {
            // Son choix reste celui d'avant : une fenêtre plus grande le lui rendra.
            self.show_all(insets);
            (frame.base, frame.lowered) = (self.view, None);
        }
        self.frame = Some(frame);
    }

    /// Fait descendre le plan de `by` pixels en tout, pour un bandeau. Ce n'est pas un choix de l'utilisateur.
    pub fn lower(&mut self, by: f64) {
        let mut frame = self.framed(self.size);
        frame.lowered = Some(by);
        self.set_view(frame.shown());
        self.frame = Some(frame);
    }

    /// De combien [`Session::lower`] l'a fait descendre. `None` si la vue a été choisie ou cadrée depuis.
    pub fn lowered(&self) -> Option<f64> {
        let frame = self.frame.filter(|frame| frame.shown() == self.view)?;
        frame.lowered
    }

    /// D'où part la vue de maintenant. Si l'utilisateur l'a changée, à la taille `size`, c'est d'elle.
    fn framed(&self, size: Point) -> Frame {
        let known = self.frame.filter(|frame| frame.shown() == self.view);
        known.unwrap_or(Frame {
            view: self.view,
            size,
            whole: None,
            spare: 0.0,
            base: self.view,
            lowered: None,
        })
    }

    /// Vrai si tous les équipements se voient en entier entre les barres, et s'il y en a.
    fn shows_all(&self, insets: Insets) -> bool {
        let area = self.between(insets);
        let devices = self.sheet.devices().iter();
        let devices = devices.filter(|device| !self.hides(device.id.as_str()));
        let places = devices.map(|device| self.place_of_device(device));
        // Un voisinage ne cadre pas ses zones : voir [`Session::whole_place`].
        let areas = self.sheet.areas().iter().filter(|_| self.near.is_none());
        let areas = areas.map(|area| self.place_of_area(area));
        let notes = self.sheet.notes().iter();
        let notes = notes.filter(|note| !self.hides(note.id.as_str()));
        let notes = notes.filter_map(|note| self.place_of_note(note));
        let mut places = places.chain(areas).chain(notes).peekable();
        places.peek().is_some() && places.all(|place| area.contains(place.min) && area.contains(place.max))
    }

    /// Ce que les barres laissent du plan, à l'écran.
    fn between(&self, insets: Insets) -> Rect {
        Rect {
            min: Point::new(insets.left, insets.top),
            max: Point::new(self.size.x - insets.right, self.size.y - insets.bottom),
        }
    }

    /// Vrai si un équipement au moins se voit entre les barres, ou s'il n'y en a aucun.
    fn shows_device(&self, insets: Insets) -> bool {
        let area = self.between(insets);
        let devices = self.sheet.devices();
        devices.is_empty()
            || devices
                .iter()
                .filter(|device| !self.hides(device.id.as_str()))
                .any(|device| self.place_of_device(device).intersects(&area))
    }

    /// La taille de la zone de dessin.
    pub fn size(&self) -> Point {
        self.size
    }

    /// Déplace le plan de `dx`, `dy` pixels d'écran.
    pub fn pan_by(&mut self, dx: f64, dy: f64) {
        self.view.origin.x -= dx / self.view.zoom;
        self.view.origin.y -= dy / self.view.zoom;
    }

    /// Change le zoom sans que le point du plan placé sous `anchor` bouge.
    pub fn zoom_to(&mut self, zoom: f64, anchor: Point) {
        let fixed = self.view.to_plan(anchor);
        self.change_zoom(zoom);
        self.view.origin = Point::new(
            fixed.x - anchor.x / self.view.zoom,
            fixed.y - anchor.y / self.view.zoom,
        );
    }

    /// Multiplie le zoom par `factor` autour de `anchor`.
    pub fn zoom_by(&mut self, factor: f64, anchor: Point) {
        self.zoom_to(self.view.zoom * factor, anchor);
    }

    /// Passe au cran suivant ou précédent, autour du centre de l'écran.
    pub fn zoom_step(&mut self, closer: bool) {
        let zoom = self.view.zoom;
        // Un écart infime ne compte pas : sinon le bouton semblerait sans effet.
        let next = if closer {
            ZOOM_STEPS.iter().find(|step| **step > zoom * 1.001)
        } else {
            ZOOM_STEPS.iter().rev().find(|step| **step < zoom * 0.999)
        };
        if let Some(next) = next {
            self.zoom_to(*next, self.middle());
        }
    }

    /// Revient à 100 % autour du centre de l'écran.
    pub fn zoom_reset(&mut self) {
        self.zoom_to(1.0, self.middle());
    }

    /// « Tout voir » : montre tout le plan entre les barres, étiquettes comprises, sans dépasser 200 %. D'un voisinage, ce que l'on en
    /// voit, sans dépasser 150 %. Tant que ni la vue ni le document
    /// ne changent, [`Session::reframe`] le recadre avec la fenêtre. Après un changement du document, il ne le fait plus que si un
    /// équipement sortait de l'écran alors que tous s'y voyaient.
    pub fn fit(&mut self, insets: Insets) {
        self.fit_above(insets, 0.0);
    }

    /// [`Session::fit`], en laissant `spare` pixels de plus en bas. La fenêtre peut changer de taille : cette place reste.
    pub fn fit_above(&mut self, mut insets: Insets, spare: f64) {
        insets.bottom += spare;
        if self.show_all(insets) {
            self.frame = Some(Frame {
                view: self.view,
                size: self.size,
                whole: Some(self.seen),
                spare,
                base: self.view,
                lowered: None,
            });
        }
    }

    /// Vrai si l'on voit encore ce que vient de montrer [`Session::fit`].
    pub fn shows_whole(&self) -> bool {
        let frame = self.frame.as_ref();
        frame.is_some_and(|frame| frame.whole == Some(self.seen) && frame.shown() == self.view)
    }

    /// Cadre tout le plan. Faux s'il est vide.
    fn show_all(&mut self, insets: Insets) -> bool {
        let width = (self.size.x - (insets.left + insets.right)).max(1.0);
        let height = (self.size.y - insets.top - insets.bottom).max(1.0);
        // La part de la place que prendrait tout le plan à ce zoom : 1 ou plus, il tient.
        let share = |zoom: f64| {
            let view = View {
                zoom,
                origin: Point::default(),
            };
            let place = self.whole_place(&view)?;
            Some((width / place.width()).min(height / place.height()))
        };
        // Les textes ont une taille minimale, et certains apparaissent en s'approchant : on recule jusqu'à ce que tout
        // tienne, puis on revient aussi près que possible.
        let (mut fits, mut over) = (1.0, 1.0);
        for _ in 0..FIT_STEPS {
            let Some(share) = share(fits) else {
                return false;
            };
            if share >= 0.9999 || fits <= MIN_ZOOM {
                break;
            }
            over = fits;
            fits = clamp_zoom(fits * share);
        }
        if over == fits {
            // Il tient à 100 % : on s'approche.
            over = match self.near {
                Some(_) => neighbours::MOST,
                None => FIT_MOST,
            };
            if share(over).is_some_and(|share| share >= 1.0) {
                fits = over;
            }
        }
        for _ in 0..FIT_STEPS {
            if over - fits < 1e-3 * fits {
                break;
            }
            let middle = f64::midpoint(fits, over);
            if share(middle).is_some_and(|share| share >= 1.0) {
                fits = middle;
            } else {
                over = middle;
            }
        }
        self.change_zoom(fits);
        // Depuis l'origine, et non depuis la vue d'avant : deux fois de suite donnent exactement la même vue.
        let view = View {
            zoom: self.view.zoom,
            origin: Point::default(),
        };
        if let Some(place) = self.whole_place(&view) {
            self.look_at(
                view.to_plan(place.center()),
                Point::new(self.across(insets), insets.top + height / 2.0),
            );
        }
        true
    }

    /// Les éléments du plan qui touchent l'écran, du fond vers l'avant, sans ce que le survol ajoute ni ce qui n'est plus à sa place. `margin` élargit la zone, en
    /// pixels d'écran.
    pub fn visible(&self, margin: f64) -> impl Iterator<Item = &Item> {
        self.shown(margin, margin, |_| false).map(|shown| shown.item)
    }

    /// Comme [`Session::visible`], avec ce que chaque élément représente. Ce que `raised` désigne a une marge plus large,
    /// `reach`.
    pub fn shown(
        &self,
        margin: f64,
        reach: f64,
        raised: impl Fn(Option<Target>) -> bool,
    ) -> impl Iterator<Item = Shown<'_>> {
        let view = self.view;
        let screen = Rect::from_points(Point::default(), self.size);
        let (near, far) = (screen.expand(margin), screen.expand(reach));
        let area = Rect::from_points(view.to_plan(far.min), view.to_plan(far.max));
        let plan = &self.plan;
        plan.index
            // Le signe d'un équipement dépasse de sa place.
            .candidates(&area.expand(MIN_STROKE.max(kyf_scene::sign::REACH) / view.zoom))
            .filter_map(|rank| {
                Some(Shown {
                    item: plan.scene().items.get(rank)?,
                    target: plan.ties.owner(rank),
                    covered: self.revealed.covered.contains(&rank),
                })
            })
            .filter(|shown| !shown.target.is_some_and(|target| self.aside.contains(&target)))
            .filter(move |shown| {
                shown.item.painted(&view).is_some_and(|place| {
                    place.intersects(&near) || (place.intersects(&far) && raised(shown.target))
                })
            })
    }

    /// Les étiquettes que le survol ou le choix révèle, au zoom de la vue. Elles se dessinent par-dessus tout.
    pub fn revealed(&self) -> impl Iterator<Item = (&Item, Target)> {
        self.revealed.items.iter().map(|(item, target)| (item, *target))
    }

    /// Le texte entier d'une étiquette coupée de ce qui est survolé, et la place de celle-ci. Celle qui est sous `point`
    /// d'abord.
    pub fn entire(&self, point: Option<Point>) -> Option<(Rect, &str)> {
        let mut cut = self.revealed.cut.iter().filter_map(|label| {
            let place = self.view.label(label)?.place;
            Some((place, label.full.as_deref()?))
        });
        let under = |(place, _): &(Rect, &str)| point.is_some_and(|point| place.contains(point));
        let found = cut.clone().find(under).or_else(|| cut.next());
        found.or_else(|| self.entire_title(point?))
    }

    /// Ce que représente un élément du plan, s'il est encore là où on le voit.
    fn owner(&self, item: usize) -> Option<Target> {
        let owner = self.plan.ties.owner(item);
        owner.filter(|target| !self.aside.contains(target))
    }

    /// Pendant un déplacement, et jusqu'au plan qui le montre : les noms et les renvois des équipements déplacés, à dessiner décalés de
    /// ce vecteur du plan.
    pub fn carried(&self) -> impl Iterator<Item = (&Item, Target, Point)> {
        let shown = self.plan.document();
        let by = self.dragged().unwrap_or_default();
        self.live().into_iter().flat_map(move |live| {
            let all = self.scene().items.iter().enumerate().rev();
            let labels = all.take_while(|(_, item)| matches!(item.shape, Shape::Label(_) | Shape::Exit(_)));
            let labels = labels.filter(|(rank, _)| !self.revealed.covered.contains(rank));
            labels.filter_map(move |(rank, item)| {
                let target = self.plan.ties.owner(rank).filter(|own| !self.is_beyond(*own))?;
                let device = match target {
                    Target::Device(device) => device,
                    Target::Exit(exit) => self.plan.ties.exit(exit)?.1,
                    Target::Cable(_)
                    | Target::Cables(_)
                    | Target::Relation(_)
                    | Target::Area(_)
                    | Target::Note(_) => return None,
                };
                let from = shown.devices().get(device)?;
                let to = self.sheet.device(&from.id).filter(|to| live.touches(&to.id))?;
                let (from, to) = (from.position, to.position);
                Some((
                    item,
                    target,
                    Point::new(to.x + by.x - from.x, to.y + by.y - from.y),
                ))
            })
        })
    }

    /// L'étiquette sous un point de l'écran : ce dont elle parle.
    ///
    /// La réponse ne dépend pas de ce que le survol vient de changer, sinon un pointeur immobile passerait sans fin
    /// d'une chose à l'autre. Une étiquette révélée ne compte donc que si elle nomme ce qui est survolé ou choisi, et une
    /// étiquette écrite compte même effacée.
    fn label_at(&self, point: Point) -> Option<Target> {
        let holds = |item: &Item| match &item.shape {
            Shape::Label(label) => {
                let placed = self.view.label(label);
                placed.is_some_and(|placed| placed.place.contains(point))
            }
            _ => false,
        };
        let revealed = |wanted: Option<Target>| {
            wanted.filter(|wanted| {
                let mut own = self.revealed().filter(|(_, target)| target == wanted);
                !self.aside.contains(wanted) && own.any(|(item, _)| holds(item))
            })
        };
        let place = self.view.to_plan(point);
        let mut written = self
            .plan
            .index
            .candidates(&Rect::from_points(place, place))
            .filter(|rank| self.scene().items.get(*rank).is_some_and(holds))
            .filter_map(|rank| self.owner(rank));
        revealed(self.hovered)
            .or_else(|| revealed(self.chosen.device().map(Target::Device)))
            .or_else(|| written.next())
    }

    /// L'équipement placé sous un point de l'écran : celui dont le dessin ou le nom contient le point, le plus en
    /// avant d'abord, sinon celui dont le centre est le plus proche, dans une cible de 16 pixels.
    pub fn device_at(&self, point: Point) -> Option<&Device> {
        let rank = match self.target_of_device(point) {
            Some(Target::Device(rank)) => rank,
            _ => return None,
        };
        self.sheet.device(&self.plan.document().devices().get(rank)?.id)
    }

    /// L'équipement sous un point, l'étiquette d'un câble ou le cadre d'un renvoi : ce qui passe avant un trait.
    fn target_of_device(&self, point: Point) -> Option<Target> {
        let over = self
            .label_at(point)
            .or_else(|| self.exit_at(point).map(Target::Exit));
        over.or_else(|| self.device_rank_at(point).map(Target::Device))
    }

    fn device_rank_at(&self, point: Point) -> Option<usize> {
        // Ce qui vient d'être déplacé est par-dessus.
        let live = self.live().and_then(|live| {
            let moving = live.moving().items.iter();
            let id = self.icon_at(point, moving.map(|item| (&item.object, item)))?;
            let id = ObjectId::new(&**id);
            self.sheet.device(&id).and(self.plan.document().rank(&id))
        });
        live.or_else(|| {
            let area = Rect::square(self.view.to_plan(point), MIN_TARGET / self.view.zoom);
            let near = self.plan.index.candidates(&area).filter_map(|rank| {
                let item = self.scene().items.get(rank)?;
                match item.shape {
                    Shape::Icon { .. } => Some((self.owner(rank)?, item)),
                    _ => None,
                }
            });
            match self.icon_at(point, near)? {
                Target::Device(rank) => Some(rank),
                Target::Cable(_)
                | Target::Cables(_)
                | Target::Exit(_)
                | Target::Relation(_)
                | Target::Area(_)
                | Target::Note(_) => None,
            }
        })
    }

    /// L'équipement dont le dessin contient ce point, le dernier d'abord, sinon celui dont le centre est le plus proche.
    fn icon_at<'a, T: Copy>(&self, point: Point, items: impl Iterator<Item = (T, &'a Item)>) -> Option<T> {
        let mut inside = None;
        let mut nearest: Option<(f64, T)> = None;
        for (rank, item) in items {
            let Some(place) = item.on_screen(&self.view) else {
                continue;
            };
            match &item.shape {
                Shape::Path { .. }
                | Shape::Ring { .. }
                | Shape::Exit(_)
                | Shape::Area(_)
                | Shape::Title(_)
                | Shape::Note(_) => {}
                Shape::Icon { .. } if place.contains(point) => inside = Some(rank),
                Shape::Icon { .. } if Rect::square(place.center(), MIN_TARGET).contains(point) => {
                    let center = place.center();
                    let gap = (center.x - point.x).hypot(center.y - point.y);
                    if nearest.is_none_or(|(best, _)| gap < best) {
                        nearest = Some((gap, rank));
                    }
                }
                Shape::Icon { .. } | Shape::Label { .. } => {}
            }
        }
        inside.or(nearest.map(|(_, rank)| rank))
    }

    /// Le câble placé sous un point de l'écran : le plus proche, à six pixels au plus d'un bord de son trait. Un
    /// agrégat se prend aussi entre ses traits et dans son ellipse.
    fn cable_at(&self, point: Point) -> Option<Target> {
        let view = &self.view;
        // Entre deux traits voisins, les deux écarts font leur distance. Un peu plus autour d'un coin.
        let between = 1.25 * STRAND_STEP * view.zoom;
        let reach = GRAB.max(between);
        let area = Rect::square(view.to_plan(point), 2.0 * (reach + MIN_STROKE) / view.zoom);
        let mut nearest: Option<(f64, Target)> = None;
        // Le dernier trait proche mais hors de prise de chaque câble.
        let mut around: HashMap<Target, f64> = HashMap::new();
        for rank in self.plan.index.candidates(&area) {
            let (Some(item), Some(target)) = (self.scene().items.get(rank), self.owner(rank)) else {
                continue;
            };
            let place = item.on_screen(view).map(|place| place.expand(reach));
            if !place.is_some_and(|place| place.contains(point)) {
                continue;
            }
            // L'écart au milieu du trait, et sa demi-épaisseur.
            let (gap, half) = match &item.shape {
                Shape::Icon { .. }
                | Shape::Label { .. }
                | Shape::Area(_)
                | Shape::Title(_)
                | Shape::Note(_) => continue,
                Shape::Path { path, stroke } => {
                    let pen = view.pen(stroke.width);
                    (path.distance(&pen, point), pen.width / 2.0)
                }
                Shape::Exit(exit) => {
                    let pen = view.pen(exit.stroke.width);
                    (view.exit(exit, true).path.distance(&pen, point), pen.width / 2.0)
                }
                Shape::Ring { ellipse, stroke } => {
                    let pen = view.pen(stroke.width);
                    let ellipse = ellipse.on_pixels(pen.scale, pen.offset);
                    let gap = ellipse.distance(point);
                    // Un trait plus proche passe devant le dedans d'une ellipse.
                    let gap = if ellipse.contains(point) {
                        gap.min(GRAB)
                    } else {
                        gap
                    };
                    (gap, pen.width / 2.0)
                }
            };
            let held = gap <= GRAB + half || {
                let other = around.insert(target, gap);
                other.is_some_and(|other| gap + other <= between)
            };
            if held && nearest.is_none_or(|(best, _)| gap <= best) {
                nearest = Some((gap, target));
            }
        }
        nearest.map(|(_, target)| target)
    }

    /// Ce qui se survole en un point de l'écran. Une étiquette passe avant un équipement, et lui avant un câble : aucune
    /// n'est sur un équipement, sauf le nom de ce qui est choisi, faute de place. Une note se prend partout, avant un câble ; une zone, par
    /// son titre, avant un câble, ou par son bord, après lui. Le mot d'une relation passe avant un câble, son arc après.
    pub fn target_at(&self, point: Point) -> Option<Target> {
        let device = self.target_of_device(point);
        let note = device.or_else(|| self.note_at(point));
        let text = note
            .or_else(|| self.title_at(point))
            .or_else(|| self.word_at(point));
        let cable = text.or_else(|| self.cable_at(point));
        cable
            .or_else(|| self.arc_at(point))
            .or_else(|| self.edge_at(point))
    }

    /// Survole ce qui est sous un point de l'écran, ou rien.
    pub fn hover_at(&mut self, point: Option<Point>) {
        let hovered = point.and_then(|point| self.target_at(point));
        if self.hovered != hovered {
            self.hovered = hovered;
            self.refocus();
        }
    }

    /// Un câble du document, avec le tracé qu'il a sur cette page, s'il y est.
    pub fn link(&self, id: &ObjectId) -> Option<&Link> {
        let find = |document: &'_ Arc<Document>| document.links().iter().position(|link| link.id == *id);
        match find(&self.sheet) {
            Some(rank) => self.sheet.links().get(rank),
            None => self.document.links().get(find(&self.document)?),
        }
    }

    /// Les deux bouts d'un câble là où il se voit, en pixels d'écran, dans son ordre. `None` pendant qu'il change de place, ou s'il
    /// n'est pas encore dessiné.
    pub fn ends(&self, id: &ObjectId) -> Option<[Point; 2]> {
        if self.live().is_some_and(|live| live.touches(id)) {
            return None;
        }
        let path = self.trace_of(id)?;
        let shown = self.plan.document();
        let link = shown.links().iter().find(|link| link.id == *id)?;
        let ends = [path.start(), path.points().last()?];
        // Le tracé peut aller de l'un à l'autre dans les deux sens.
        let from = shown.device(&link.a.device)?.position;
        let away = |end: &Point| (end.x - from.x).hypot(end.y - from.y);
        let [first, last] = ends;
        let ends = if away(&first) <= away(&last) {
            [first, last]
        } else {
            [last, first]
        };
        Some(ends.map(|end| self.view.to_screen(end)))
    }

    /// Là où se prennent les deux bouts d'un câble : sur son trait, juste hors de l'icône de ses équipements, à qui restent les clics.
    /// `None` si le câble ou l'un d'eux est trop petit à l'écran, ou s'il n'est pas dessiné.
    pub fn holds(&self, id: &ObjectId) -> Option<[Point; 2]> {
        let ends = self.ends(id)?;
        let link = self.link(id)?;
        let mut path: Vec<Point> = self.trace_of(id)?.points().collect();
        for point in &mut path {
            *point = self.view.to_screen(*point);
        }
        if path.first() != Some(&ends[0]) {
            path.reverse();
        }
        let places = [&link.a.device, &link.b.device].map(|device| self.place(device));
        let [Some(source), Some(destination)] = places else {
            return None;
        };
        if source.width().min(destination.width()) < SEEN {
            return None;
        }
        let from = leaves(path.iter().copied(), &source.expand(OUT))?;
        let to = leaves(path.iter().rev().copied(), &destination.expand(OUT))?;
        let whole: f64 = path.windows(2).map(|ends| gap(ends[0], ends[1])).sum();
        (whole - from.1 - to.1 >= APART).then_some([from.0, to.0])
    }

    /// Le tracé d'un câble dans le plan.
    fn trace_of(&self, id: &ObjectId) -> Option<&kyf_scene::path::Path> {
        let mut items = self.scene().items.iter();
        items.find_map(|item| match &item.shape {
            Shape::Path { path, .. } if *item.object == *id.as_str() => Some(path),
            _ => None,
        })
    }

    /// Vrai si l'icône d'un équipement est sous ce point : le clic est à elle.
    pub(crate) fn is_on_icon(&self, point: Point) -> bool {
        self.device_rank_at(point).is_some()
    }

    /// Met un câble de côté : un de ses bouts est en main, et le plan ne le montre plus. `None` : aucun.
    pub(crate) fn set_apart(&mut self, id: Option<&ObjectId>) {
        if self.apart.as_ref() != id {
            self.apart = id.cloned();
            self.look_again();
        }
    }

    /// Un câble est en main, et va à ces équipements : ils ressortent, et rien ne pâlit. `None` : il n'y en a pas. Vrai si cela change.
    pub(crate) fn set_plugged(&mut self, ends: Option<Vec<ObjectId>>) -> bool {
        let is_new = self.plugged != ends;
        if is_new {
            self.plugged = ends;
            self.refocus();
        }
        is_new
    }

    /// Ce qui est survolé.
    pub fn hovered(&self) -> Option<Target> {
        self.hovered
    }

    /// Ce qui ressort du plan. Reste la même valeur partagée tant que ni le survol ni le choix ne changent.
    pub fn focus(&self) -> &Arc<Focus> {
        &self.focus
    }

    fn refocus(&mut self) {
        self.chosen = self.chosen();
        let ties = &self.plan.ties;
        self.focus = Arc::new(match &self.plugged {
            Some(ends) => {
                let shown = self.plan.document();
                let ends: Vec<usize> = ends.iter().filter_map(|id| shown.rank(id)).collect();
                ties.plugging(&ends, &self.chosen)
            }
            None if self.drag.is_some() && !self.chosen.areas.is_empty() => {
                let shown = self.plan.document();
                let moved = self.live().into_iter().flat_map(Live::moved);
                ties.carrying(moved.filter_map(|id| shown.rank(id)), &self.chosen)
            }
            None => ties.focus(self.hovered, &self.chosen),
        });
        self.reveal_labels();
    }

    /// Révèle les étiquettes qui attendent, pour ce survol, ce choix et ce zoom.
    fn reveal_labels(&mut self) {
        self.reveal_texts();
        self.relate();
    }

    fn reveal_texts(&mut self) {
        let plan = Arc::clone(&self.plan);
        let before = std::mem::take(&mut self.revealed);
        let is_calm = self.hovered.is_none() && self.chosen.is_empty() && self.plugged.is_none();
        if is_calm && self.named.is_empty() {
            return;
        }
        let zoom = self.view.zoom;
        // Le nom de ce qui est choisi garde sa place d'un zoom à l'autre.
        // Il garde aussi sa place d'un plan à l'autre : son rang change, pas son identifiant.
        let held = self.alone().and_then(|id| {
            let own = |(item, target): &&(Item, Target)| {
                matches!(target, Target::Device(_)) && *item.object == *id.as_str()
            };
            match &before.items.iter().find(own)?.0.shape {
                Shape::Label(label) => Some((label.side, label.shift)),
                _ => None,
            }
        });
        let wanted = Wanted {
            held,
            ..plan.ties.wanted(&self.focus, self.hovered, &self.chosen)
        };
        let wanted = self.with_named(wanted);
        let mut labels = plan.labels();
        let mut found = labels.reveal(&wanted, zoom);
        // Un équipement qui bouge n'est plus là où le plan écrirait son nom.
        found.retain(|(_, speaker)| !self.aside.contains(&Target::from(*speaker)));
        for (label, speaker) in found {
            let zone = label.area(zoom);
            for rank in plan.index.candidates(&zone) {
                if let Some(Shape::Label(other)) = plan.scene().items.get(rank).map(|item| &item.shape)
                    && other.shows(zoom)
                    && other.area(zoom).intersects(&zone)
                {
                    self.revealed.covered.insert(rank);
                }
            }
            if let Some(object) = labels.object(speaker, plan.document()) {
                let item = Item::label(Arc::from(object), label);
                self.revealed.items.push((item, speaker.into()));
            }
        }
        let Some(hovered) = self.hovered else { return };
        let written = plan.scene().items.iter().enumerate().rev();
        let written = written
            .take_while(|(_, item)| matches!(item.shape, Shape::Label(_)))
            .filter(|(rank, _)| plan.ties.owner(*rank) == Some(hovered))
            .filter(|(rank, _)| !self.revealed.covered.contains(rank))
            .map(|(_, item)| item);
        let revealed = self.revealed.items.iter();
        let revealed = revealed
            .filter(|(_, target)| *target == hovered)
            .map(|(item, _)| item);
        let cut = revealed.chain(written).filter_map(|item| match &item.shape {
            Shape::Label(label) if label.full.is_some() && label.shows(zoom) => Some(label.clone()),
            _ => None,
        });
        self.revealed.cut = cut.collect();
    }

    /// Le côté et la place à l'écran du nom de cet équipement, s'il s'écrit à ce zoom. Tant que le plan n'est pas à jour, il suit
    /// l'équipement, déplacé ou changé de taille.
    pub fn name_place(&self, id: &ObjectId) -> Option<(Side, Rect)> {
        let shown = self.plan.document();
        let rank = shown.rank(id)?;
        let (from, to) = (shown.devices().get(rank)?, self.sheet.device(id)?);
        let own = Target::Device(rank);
        if self.aside.contains(&own) {
            return None;
        }
        let revealed = self.revealed.items.iter().filter(|(_, target)| *target == own);
        // Ses éléments à lui, et non toute la scène : des centaines d'équipements choisis le demandent à chaque image.
        let written = self.plan.ties.written(rank).iter();
        let written = written.filter_map(|item| self.scene().items.get(*item));
        let labels = revealed.map(|(item, _)| item).chain(written);
        labels
            .filter_map(|item| match &item.shape {
                Shape::Label(label) => Some(label),
                _ => None,
            })
            .find_map(|label| {
                let place = self.view.label(label)?.place;
                // Plus grand, son dessin s'éloigne d'autant de son milieu, et le nom avec lui.
                let wider = kyf_layout::side(to.size) / kyf_layout::side(from.size) - 1.0;
                let (right, down) = match label.side {
                    Side::Right | Side::Left => (label.anchor.x - from.position.x, 0.0),
                    Side::Below | Side::Above => (0.0, label.anchor.y - from.position.y),
                    Side::Center => (0.0, 0.0),
                };
                let x = (to.position.x - from.position.x + right * wider) * self.view.zoom;
                let y = (to.position.y - from.position.y + down * wider) * self.view.zoom;
                let moved = |point: Point| Point::new(point.x + x, point.y + y);
                Some((label.side, Rect::from_points(moved(place.min), moved(place.max))))
            })
    }

    /// De quel côté d'un équipement s'écrit son nom, s'il s'écrit à ce zoom.
    pub(crate) fn name_side(&self, id: &ObjectId) -> Option<Side> {
        let mut labels = self.labels_of(id);
        labels.find_map(|label| self.view.label(label).map(|_| label.side))
    }

    /// Les câbles choisis, s'il n'y a rien d'autre et qu'un seul clic les a pris : un câble, ou tous ceux d'un agrégat.
    pub fn chosen_cables(&self) -> Option<Vec<&Link>> {
        let first = self.selection.first()?;
        if self.selection.len() > 1 {
            // Tout le reste se compte d'abord : des milliers d'objets choisis ne coûtent rien.
            let target = self.plan.target(first.as_str())?;
            let is_bundle =
                !matches!(target, Target::Device(_)) && self.objects(target).len() == self.selection.len();
            let mut chosen = self.selection.iter();
            if !is_bundle || !chosen.all(|id| self.plan.target(id.as_str()) == Some(target)) {
                return None;
            }
        }
        let links = self.sheet.links().iter();
        let mut links: Vec<&Link> = links.filter(|link| self.selection.contains(&link.id)).collect();
        if links.is_empty() {
            // Un câble qui mène à une autre page.
            links.extend(self.link(first));
        }
        (links.len() == self.selection.len()).then_some(links)
    }

    /// Choisit un équipement et l'amène au centre, en allant à sa page s'il n'est pas sur celle-ci. Un zoom où son nom ne se lit pas
    /// remonte à 100 %, ou plus près s'il le faut.
    pub fn reveal(&mut self, id: &ObjectId) {
        if let Some(page) = self.page_with(id).filter(|_| self.sheet.device(id).is_none()) {
            self.go_to_page(page);
        }
        let Some(position) = self.sheet.device(id).map(|device| device.position) else {
            return;
        };
        self.uncover([id]);
        let from = self.labels_of(id).map(|label| label.from).reduce(f64::min);
        let from = from.unwrap_or(kyf_scene::NAMES_FROM);
        if self.view.zoom < from {
            self.change_zoom(from.max(1.0));
        }
        self.look_at(Point::new(position.x, position.y), self.middle());
        self.select(Some(id.clone()));
    }

    /// Les étiquettes d'un équipement, à tous les zooms.
    fn labels_of(&self, id: &ObjectId) -> impl Iterator<Item = &Label> {
        self.scene()
            .items
            .iter()
            .filter_map(move |item| match &item.shape {
                Shape::Label(label) if label.owner == Owner::Device && *item.object == *id.as_str() => {
                    Some(label)
                }
                _ => None,
            })
    }

    /// Cherche des équipements par leur nom ou par l'une de leurs adresses, sur toutes les pages, sans tenir compte de la casse ni des
    /// accents.
    /// Les noms qui commencent par le texte passent devant, puis ceux qui le contiennent, puis les adresses.
    pub fn search(&self, text: &str, limit: usize) -> Vec<Found<'_>> {
        let wanted = fold(text.trim());
        if wanted.is_empty() {
            return Vec::new();
        }
        // Le plan sait déjà les noms de sa page.
        let known = self.plan.document();
        let names: Vec<(Cow<'_, str>, &Device)> = if self.document.page_count() > 1 {
            let devices = self.document.devices().iter();
            let name = |device: &Device| match known
                .rank(&device.id)
                .filter(|_| self.plan.version() == self.seen)
            {
                Some(rank) => self
                    .plan
                    .names
                    .get(rank)
                    .map_or(Cow::default(), |name| name.as_str().into()),
                None => fold(&device.name).into(),
            };
            devices.map(|device| (name(device), device)).collect()
        } else {
            let shown = self.plan.names.iter().zip(known.devices());
            let shown = shown.filter_map(|(name, device)| Some((name, self.document.device(&device.id)?)));
            shown
                .map(|(name, device)| (name.as_str().into(), device))
                .collect()
        };
        let all = || names.iter().map(|(name, device)| (&**name, *device));
        let page = |device: &Device| match self.sheet.rank(&device.id) {
            Some(_) => None,
            None => self.page_with(&device.id),
        };
        let named = |start: bool| {
            let wanted = &wanted;
            all()
                .filter(move |(name, _)| {
                    name.starts_with(wanted.as_str()) == start && name.contains(wanted.as_str())
                })
                .map(|(_, device)| Found {
                    device,
                    address: None,
                    page: page(device),
                })
        };
        let mut addressed: Vec<(bool, Found)> = all()
            .filter(|(name, _)| !name.contains(wanted.as_str()))
            .filter_map(|(_, device)| {
                let ports = device
                    .interfaces
                    .iter()
                    .filter_map(|port| port.address.as_deref());
                let mut found = device
                    .address
                    .as_deref()
                    .into_iter()
                    .chain(ports)
                    .filter_map(|address| {
                        let place = fold(address).find(wanted.as_str())?;
                        Some((place > 0, address))
                    });
                // La première qui commence par le texte, sinon la première qui le contient.
                let first = found.next()?;
                let best = found.find(|(later, _)| first.0 && !later).unwrap_or(first);
                let address = Some(best.1);
                let page = page(device);
                Some((
                    best.0,
                    Found {
                        device,
                        address,
                        page,
                    },
                ))
            })
            .collect();
        addressed.sort_by_key(|(later, _)| *later);
        let addressed = addressed.into_iter().map(|(_, found)| found);
        named(true)
            .chain(named(false))
            .chain(addressed)
            .take(limit)
            .collect()
    }

    /// Le milieu, en largeur, de ce que laissent ces bords. Jamais hors de l'écran, même s'ils ne laissent rien.
    fn across(&self, insets: Insets) -> f64 {
        ((self.size.x + (insets.left - insets.right)) / 2.0).clamp(0.0, self.size.x.max(0.0))
    }

    /// Où l'on regarde : le milieu de l'écran, sans ce qui couvre l'un de ses côtés.
    fn middle(&self) -> Point {
        Point::new(self.across(self.room), self.size.y / 2.0)
    }

    /// Ce que montre le plan au milieu de l'écran, sans ce qui couvre l'un de ses côtés.
    pub fn center(&self) -> Point {
        self.view.to_plan(self.middle())
    }

    /// Ce qui couvre les bords du plan à cette image : ce qui se pose sans pointeur va dans ce qui reste.
    pub fn set_room(&mut self, room: Insets) {
        self.room = room;
    }

    /// Ce qui se voit du plan, dans son unité. Tout l'écran si les bords ne laissent rien.
    pub(crate) fn free_area(&self) -> Rect {
        let room = self.room;
        let (min, max) = (
            Point::new(room.left, room.top),
            Point::new(self.size.x - room.right, self.size.y - room.bottom),
        );
        let screen = if min.x < max.x && min.y < max.y {
            Rect { min, max }
        } else {
            Rect::from_points(Point::default(), self.size)
        };
        Rect {
            min: self.view.to_plan(screen.min),
            max: self.view.to_plan(screen.max),
        }
    }

    /// La même chose, à l'écran.
    pub fn free_place(&self) -> Rect {
        self.view.rect_to_screen(&self.free_area())
    }

    /// Ce qu'un panneau posé là cacherait, en pixels : des équipements, puis des étiquettes.
    pub fn hidden_by(&self, panel: &Rect) -> (f64, f64) {
        let area = |place: Rect| areas::common(&place, panel);
        let written = self.shown(0.0, 0.0, |_| false).filter(|shown| !shown.covered);
        let written = written.map(|shown| shown.item);
        let all = written.chain(self.revealed().map(|(item, _)| item));
        let related = self.related_places().into_iter().map(area).sum::<f64>();
        let (mut devices, mut labels) = (0.0, related);
        for item in all {
            let sum = match &item.shape {
                Shape::Icon { .. } => &mut devices,
                Shape::Label(_) => &mut labels,
                Shape::Exit(exit) => {
                    let frame = self.view.exit(exit, true).frame;
                    labels += frame.map_or(0.0, area);
                    continue;
                }
                Shape::Title(_) | Shape::Note(_) => &mut labels,
                Shape::Path { .. } | Shape::Ring { .. } | Shape::Area(_) => continue,
            };
            *sum += item.on_screen(&self.view).map_or(0.0, area);
        }
        (devices, labels)
    }

    /// Place un point du plan sous un point de l'écran.
    fn look_at(&mut self, plan: Point, screen: Point) {
        self.view.origin = Point::new(
            plan.x - screen.x / self.view.zoom,
            plan.y - screen.y / self.view.zoom,
        );
    }
}

fn clamp_zoom(zoom: f64) -> f64 {
    if zoom.is_finite() {
        zoom.clamp(MIN_ZOOM, MAX_ZOOM)
    } else {
        1.0
    }
}

fn gap(from: Point, to: Point) -> f64 {
    (to.x - from.x).hypot(to.y - from.y)
}

/// Où un trait sort de cette place, et le chemin fait jusque-là. `None` s'il n'en sort pas.
fn leaves(mut path: impl Iterator<Item = Point>, place: &Rect) -> Option<(Point, f64)> {
    let mut from = path.next()?;
    let mut before = 0.0;
    if !place.contains(from) {
        return Some((from, before));
    }
    for to in path {
        if !place.contains(to) {
            // La part du segment jusqu'au bord, sur chaque axe.
            let share = |from: f64, to: f64, low: f64, high: f64| {
                let edge = if to > from { high } else { low };
                if to == from {
                    1.0
                } else {
                    ((edge - from) / (to - from)).clamp(0.0, 1.0)
                }
            };
            let across = share(from.x, to.x, place.min.x, place.max.x);
            let share = across.min(share(from.y, to.y, place.min.y, place.max.y));
            let at = Point::new(from.x + (to.x - from.x) * share, from.y + (to.y - from.y) * share);
            return Some((at, before + gap(from, at)));
        }
        before += gap(from, to);
        from = to;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use kyf_model::{DeviceDetails, Medium, Position, Status, noted};
    use kyf_scene::path::{Leg, Path};

    fn device(id: &str, name: &str, x: f64, y: f64) -> Device {
        Device::new(ObjectId::new(id), "switch", name, Position { x, y })
    }

    fn session() -> Session {
        let devices = vec![
            device("a", "Borne-Étage1", 0.0, 0.0),
            device("b", "SW-Etage1", 1000.0, 0.0),
            device("c", "Étage 2", 1000.0, 1000.0),
        ];
        let [id, a, c] = ["ac", "a", "c"].map(ObjectId::new);
        let links = vec![Link::new(id, a, c, Medium::SingleModeFiber)];
        let mut session = Session::new(Document::new("Essai", devices, links).unwrap());
        session.resize(800.0, 600.0);
        session
    }

    /// Le signe d'un statut dépasse de l'équipement : il se dessine tant qu'il se voit, même quand l'icône vient de sortir de l'écran.
    #[test]
    fn un_signe_se_dessine_tant_qu_il_se_voit() {
        let screen = Rect::from_points(Point::default(), Point::new(800.0, 600.0));
        for status in [Status::Planned, Status::Maintenance, Status::Down] {
            let mut device = device("a", "Borne", 0.0, 0.0);
            device.details = noted(DeviceDetails {
                status,
                ..DeviceDetails::default()
            });
            let mut session = Session::new(Document::new("Essai", vec![device], Vec::new()).unwrap());
            session.resize(screen.max.x, screen.max.y);
            let mut alone = 0;
            for zoom in [0.3, 1.0, 2.0, 5.0] {
                let icon = |session: &Session| {
                    let items = &session.plan().scene().items;
                    let own = items.iter().find(|item| matches!(item.shape, Shape::Icon { .. }));
                    own.cloned().unwrap()
                };
                let own = icon(&session);
                // L'icône passe chaque bord, pixel après pixel.
                for (dx, dy) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
                    for out in -2..40 {
                        let place = own
                            .on_screen(&View {
                                zoom,
                                origin: Point::default(),
                            })
                            .unwrap();
                        let out = f64::from(out);
                        // Le bord de l'écran vient à `out` pixels de l'icône.
                        let start = |way: f64, low: f64, high: f64, size: f64| match way {
                            1.0 => low - size - out,
                            -1.0 => high + out,
                            _ => low - 100.0,
                        };
                        let x = start(dx, place.min.x, place.max.x, screen.max.x);
                        let y = start(dy, place.min.y, place.max.y, screen.max.y);
                        session.set_view(View {
                            zoom,
                            origin: Point::new(x / zoom, y / zoom),
                        });
                        let view = session.view();
                        let (near, whole) = (own.on_screen(&view).unwrap(), own.painted(&view).unwrap());
                        let is_drawn = session
                            .visible(0.0)
                            .any(|item| matches!(item.shape, Shape::Icon { .. }));
                        assert_eq!(
                            is_drawn,
                            whole.intersects(&screen),
                            "{status:?} {zoom} {dx} {dy} {out}"
                        );
                        alone += usize::from(is_drawn && !near.intersects(&screen));
                        // La place que le plan relit autour de l'écran suffit à tous les signes.
                        let most = kyf_scene::sign::REACH;
                        assert!(
                            near.expand(most).union(&whole) == near.expand(most),
                            "{status:?} {zoom}"
                        );
                    }
                }
            }
            assert!(alone > 0, "{status:?} : aucun signe seul à l'écran");
        }
    }

    /// La vue d'un point de la revue : celle de maintenant si tout s'y voit, sinon juste ce qu'il faut. La demander ne bouge rien.
    #[test]
    fn la_vue_de_quelques_objets_les_montre_tous() {
        let insets = Insets {
            left: 12.0,
            right: 352.0,
            top: 60.0,
            bottom: 80.0,
        };
        let ids = ["a", "b", "c", "ac"].map(ObjectId::new);
        let area = Rect::from_points(Point::new(12.0, 60.0), Point::new(448.0, 520.0)).expand(0.1);
        for chosen in [&ids[..1], &ids[1..2], &ids[2..], &ids] {
            for (zoom, x, y) in [(1.0, 0.0, 0.0), (3.0, 9_000.0, -9_000.0), (0.2, -500.0, -500.0)] {
                let mut session = session();
                let origin = Point::new(x, y);
                session.set_view(View { origin, zoom });
                let before = session.view();
                let found = session.view_of(chosen, insets);
                assert_eq!(session.view(), before);
                assert!(found.zoom <= before.zoom);
                session.set_view(found);
                for id in chosen {
                    let place = session.surrounds(id).unwrap();
                    let is_seen = area.contains(place.min) && area.contains(place.max);
                    assert!(is_seen, "{id:?} {place:?} {zoom}");
                }
                assert_eq!(session.view_of(chosen, insets), found, "{zoom}");
            }
        }
        let mut session = session();
        let before = session.view();
        assert_eq!(session.view_of(&[ObjectId::new("parti")], insets), before);
    }

    /// Le dessin dépend de ceux d'avant : revenir à une version, annuler, rétablir, rendent chacun les mêmes octets, quel que soit le
    /// chemin pris entre-temps.
    #[test]
    fn revenir_annuler_et_retablir_rendent_les_memes_octets() {
        let bytes = |session: &Session| session.saving().bytes(None).unwrap();
        let settle = |session: &mut Session| {
            if let Some(draft) = session.draft() {
                assert!(session.receive(draft.compute()));
            }
        };
        for turn in 0..12_usize {
            let mut session = Session::new(crate::samples::siege().unwrap());
            let count = session.document().devices().len();
            let walk = |session: &mut Session, start: usize| {
                for step in start..start + 6 {
                    let objects = vec![
                        session.document().devices()[(step * 7 + turn * 3) % count]
                            .id
                            .clone(),
                    ];
                    let (x, y) = [(260.0, 0.0), (0.0, 180.0), (-340.0, 60.0)][(step + turn) % 3];
                    let command = kyf_edit::Command::Move {
                        objects,
                        by: Position { x, y },
                    };
                    session.play(&command).unwrap();
                    settle(session);
                }
            };
            walk(&mut session, 0);
            let old = bytes(&session);
            walk(&mut session, 6);
            let before = bytes(&session);
            let past = crate::files::open(&old).unwrap().session;
            assert!(session.go_back_to(&past).unwrap());
            assert!(session.draft().is_none(), "son plan est déjà fait");
            assert!(bytes(&session) == old, "revenir {turn}");
            assert!(
                session.undo().unwrap() && bytes(&session) == before,
                "annuler {turn}"
            );
            settle(&mut session);
            assert!(bytes(&session) == before, "annuler, une fois dessiné {turn}");
            assert!(
                session.redo().unwrap() && bytes(&session) == old,
                "rétablir {turn}"
            );
            settle(&mut session);
            assert!(bytes(&session) == old, "rétablir, une fois dessiné {turn}");
            // Y revenir encore ne fait pas un pas de plus.
            assert!(
                !session
                    .go_back_to(&crate::files::open(&old).unwrap().session)
                    .unwrap()
            );
        }
    }

    /// Vrai si le segment `a`-`b` touche le rectangle.
    fn crosses(a: Point, b: Point, area: &Rect) -> bool {
        let (mut enter, mut leave) = (0.0_f64, 1.0_f64);
        for (start, step, low, high) in [
            (a.x, b.x - a.x, area.min.x, area.max.x),
            (a.y, b.y - a.y, area.min.y, area.max.y),
        ] {
            if step == 0.0 {
                if start < low || start > high {
                    return false;
                }
            } else {
                let (t1, t2) = ((low - start) / step, (high - start) / step);
                enter = enter.max(t1.min(t2));
                leave = leave.min(t1.max(t2));
            }
        }
        enter <= leave
    }

    fn close(a: Point, b: Point) -> bool {
        (a.x - b.x).abs() < 1e-6 && (a.y - b.y).abs() < 1e-6
    }

    #[test]
    fn le_point_sous_le_pointeur_ne_bouge_pas_au_zoom() {
        let mut session = session();
        session.pan_by(-37.0, 12.0);
        let pointer = Point::new(610.0, 95.0);
        let before = session.view().to_plan(pointer);
        for factor in [1.3, 0.2, 100.0, 0.001] {
            session.zoom_by(factor, pointer);
            assert!(close(session.view().to_plan(pointer), before));
        }
        assert_eq!(session.view().zoom, MIN_ZOOM);
        session.zoom_by(f64::NAN, pointer);
        assert_eq!(session.view().zoom, 1.0);
    }

    #[test]
    fn les_crans_de_zoom_s_arretent_aux_bornes() {
        let mut session = session();
        session.zoom_step(true);
        assert_eq!(session.view().zoom, 1.25);
        for _ in 0..20 {
            session.zoom_step(true);
        }
        assert_eq!(session.view().zoom, MAX_ZOOM);
        for _ in 0..20 {
            session.zoom_step(false);
        }
        assert_eq!(session.view().zoom, MIN_ZOOM);
    }

    #[test]
    fn tout_cadrer_montre_tout_entre_les_barres() {
        let mut session = session();
        let insets = Insets {
            left: 20.0,
            right: 20.0,
            top: 60.0,
            bottom: 70.0,
        };
        session.fit(insets);
        let bounds = session.scene().bounds().unwrap();
        let (min, max) = (
            session.view().to_screen(bounds.min),
            session.view().to_screen(bounds.max),
        );
        assert!(min.x >= 19.9 && min.y >= 59.9 && max.x <= 780.1 && max.y <= 530.1);
    }

    /// Au-dessous de 100 %, « Tout voir » n'a pas changé ; au-dessus, il va jusqu'à 200 %.
    #[test]
    fn tout_cadrer_ne_change_pas_pour_un_grand_plan() {
        for (count, width, height, zoom) in [
            (50, 470.0, 540.0, 0.096_114_373_264_168_15),
            (50, 2560.0, 1440.0, 0.546_126_433_118_711_7),
            (500, 1280.0, 800.0, 0.087_614_982_913_585_94),
            (2000, 2560.0, 1440.0, 0.084_455_552_606_058_2),
        ] {
            let mut session = Session::new(crate::samples::generated(count).unwrap());
            session.resize(width, height);
            session.fit(Insets {
                left: 20.0,
                right: 20.0,
                top: 60.0,
                bottom: 70.0,
            });
            assert_eq!(session.view().zoom, zoom);
        }
        let alone = vec![device("a", "Seul", 340.0, -80.0)];
        let mut session = Session::new(Document::new("Un seul", alone, vec![]).unwrap());
        session.resize(2560.0, 1440.0);
        session.fit(Insets::default());
        assert_eq!(session.view().zoom, FIT_MOST);
    }

    /// Un panneau à droite : tout se cadre, se pose et se vise dans ce qu'il laisse.
    #[test]
    fn un_seul_cote_couvert_deplace_le_milieu() {
        let insets = Insets {
            left: 24.0,
            right: 376.0,
            top: 60.0,
            bottom: 70.0,
        };
        let mut session = session();
        session.fit(insets);
        let place = session.scene().on_screen(&session.view()).unwrap();
        assert!(place.min.x >= 23.9 && place.max.x <= 424.1, "{place:?}");
        assert!((place.center().x - 224.0).abs() < 1e-6, "{place:?}");
        session.set_room(insets);
        let view = session.view();
        assert_eq!(view.to_screen(session.center()), Point::new(224.0, 300.0));
        let area = session.free_area();
        assert!((view.to_screen(area.min).x - 24.0).abs() < 1e-9);
        assert!((view.to_screen(area.max).x - 424.0).abs() < 1e-9);
        // Un équipement couvert ne compte pas : la fenêtre qui change de taille recadre.
        let alone = vec![device("a", "Seul", 0.0, 0.0)];
        let mut session = Session::new(Document::new("Un seul", alone, vec![]).unwrap());
        session.resize(800.0, 600.0);
        session.set_view(View {
            zoom: 1.0,
            origin: Point::new(-600.0, -300.0),
        });
        session.reframe(801.0, 600.0, insets, false);
        assert_eq!(session.view().zoom, FIT_MOST);
        // Le clavier l'amène au bord de ce qui reste, et pas plus loin.
        session.set_view(View {
            zoom: 1.0,
            origin: Point::new(-600.0, -300.0),
        });
        let id = ObjectId::new("a");
        assert!(session.sees(&id, Insets::default()) && !session.sees(&id, insets));
        session.go_to(Some(&id), insets);
        assert!((session.place(&id).unwrap().max.x - 425.0).abs() < 1e-9);
    }

    /// Un câble de plus ne change pas ce que l'on voyait : tout. La fenêtre réduite recadre donc encore, et la première taille rend la vue.
    #[test]
    fn tout_reste_cadre_apres_un_changement() {
        let insets = Insets::default();
        let change = |session: &mut Session| {
            let id = session.document().devices()[0].id.clone();
            let name = "Autre nom".to_owned();
            let rename = kyf_edit::Command::Rename { device: id, name };
            session.play(&rename).unwrap();
        };
        let mut session = session();
        session.fit(insets);
        change(&mut session);
        let mut other = Session::new(session.document().clone());
        for (width, height) in [(720.0, 560.0), (800.0, 600.0), (1200.0, 560.0)] {
            session.reframe(width, height, insets, false);
            other.resize(width, height);
            other.fit(insets);
            let (own, wanted) = (session.view(), other.view());
            assert!(
                (own.zoom - wanted.zoom).abs() < 1e-9,
                "{width} {own:?} {wanted:?}"
            );
        }
        // Un équipement déjà hors de vue : c'est le centre qui compte.
        session.fit(insets);
        let id = session.document().devices()[0].id.clone();
        session
            .play(&kyf_edit::Command::Move {
                objects: vec![id],
                by: Position { x: 9000.0, y: 9000.0 },
            })
            .unwrap();
        let view = session.view();
        session.reframe(1150.0, 540.0, insets, false);
        assert_eq!(session.view().zoom, view.zoom);
    }

    /// Zoomée ou déplacée après « Tout voir », la vue est celle de l'utilisateur, même si tout s'y voit encore : réduire la fenêtre d'un
    /// coup puis revenir la rend telle quelle.
    #[test]
    fn une_vue_choisie_apres_tout_voir_revient() {
        let insets = Insets::default();
        for by_zoom in [true, false] {
            let mut session = session();
            session.fit(insets);
            if by_zoom {
                session.zoom_by(0.7, session.middle());
            } else {
                session.pan_by(3.0, 0.0);
            }
            let own = session.view();
            assert!(session.shows_all(insets), "{by_zoom}");
            for (width, height) in [(260.0, 200.0), (470.0, 340.0)] {
                session.reframe(width, height, insets, false);
                assert!(!by_zoom || session.view() != own, "{width}");
                session.reframe(800.0, 600.0, insets, false);
                assert_eq!(session.view(), own, "{by_zoom} {width}");
            }
        }
    }

    #[test]
    fn un_document_vide_se_cadre_sans_erreur() {
        let mut session = Session::new(Document::default());
        session.fit(Insets::default());
        assert_eq!(session.view(), View::default());
        // Il n'entre pas dans « Tout voir » : c'est son centre qui reste.
        session.resize(800.0, 600.0);
        session.fit(Insets::default());
        session.reframe(600.0, 400.0, Insets::default(), false);
        assert_eq!(session.view().origin, Point::new(100.0, 100.0));
        assert_eq!(session.visible(0.0).count(), 0);
        assert!(session.device_at(Point::default()).is_none());
    }

    #[test]
    fn la_recherche_ignore_la_casse_et_les_accents() {
        let session = session();
        let names = |text: &str| {
            session
                .search(text, 8)
                .iter()
                .map(|found| found.device.name.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(names("etage"), ["Étage 2", "Borne-Étage1", "SW-Etage1"]);
        assert_eq!(names("ÉTAGE1"), ["Borne-Étage1", "SW-Etage1"]);
        assert_eq!(names("e\u{301}tage 2"), ["Étage 2"]);
        assert!(names("  ").is_empty());
        assert_eq!(session.search("etage", 1).len(), 1);
        assert_eq!(fold("Œuvre Ça ÿ"), "oeuvre ca y");
    }

    #[test]
    fn un_clic_choisit_puis_deselectionne() {
        let mut session = session();
        let click = |session: &mut Session, x: f64, y: f64| {
            let id = session
                .device_at(Point::new(x, y))
                .map(|device| device.id.clone());
            session.select(id);
        };
        click(&mut session, 5.0, 5.0);
        assert_eq!(session.selected().unwrap().id, ObjectId::new("a"));
        click(&mut session, 400.0, 300.0);
        assert!(session.selected().is_none());
        // De très loin, la cible garde 16 pixels.
        session.zoom_to(MIN_ZOOM, Point::default());
        assert!(session.device_at(Point::new(6.0, 6.0)).is_some());
    }

    #[test]
    fn montrer_un_equipement_le_centre_et_le_choisit() {
        let mut session = session();
        session.zoom_to(0.1, Point::default());
        session.reveal(&ObjectId::new("c"));
        assert_eq!(session.view().zoom, 1.0);
        assert!(close(
            session.view().to_screen(Point::new(1000.0, 1000.0)),
            Point::new(400.0, 300.0)
        ));
        assert_eq!(session.selected().unwrap().name, "Étage 2");
    }

    #[test]
    fn l_index_rend_les_memes_elements_qu_un_parcours_complet() {
        let mut session = Session::new(crate::samples::generated(500).unwrap());
        session.resize(900.0, 700.0);
        for (zoom, x, y) in [
            (0.05, 0.0, 0.0),
            (0.37, 900.0, 500.0),
            (0.7, 450.0, 200.0),
            (4.0, 2500.0, 1500.0),
        ] {
            let view = View {
                zoom,
                origin: Point::new(x, y),
            };
            session.set_view(view);
            let area = view.visible(900.0, 700.0);
            let screen = Rect::from_points(Point::default(), Point::new(900.0, 700.0));
            // Un câble dont seul le rectangle touche l'écran peut être rendu ou non : il ne se voit pas.
            let shown = |item: &&Item| match &item.shape {
                Shape::Path { path, .. } => path.segments().any(|(a, b)| crosses(a, b, &area)),
                _ => item
                    .on_screen(&view)
                    .is_some_and(|place| place.intersects(&screen)),
            };
            let expected: Vec<&Item> = session.scene().items.iter().filter(shown).collect();
            let found: Vec<&Item> = session.visible(0.0).filter(shown).collect();
            assert!(!expected.is_empty());
            assert!(
                found == expected,
                "à {zoom} : {} au lieu de {}",
                found.len(),
                expected.len()
            );
        }
    }

    /// Des points serrés sur le tracé tel qu'il se dessine : ses courbes, ses coins et ses ponts, pas leurs cordes.
    fn along(path: &Path) -> Vec<Point> {
        let mut points = vec![path.start()];
        let mut from = path.start();
        for leg in path.legs() {
            let (pull, end) = match *leg {
                Leg::Line(end) => ([from, end], end),
                Leg::Corner { start, corner, end } => {
                    points.push(start);
                    from = start;
                    // Une courbe tirée par un point, écrite avec deux.
                    let third =
                        |a: Point| Point::new((a.x + 2.0 * corner.x) / 3.0, (a.y + 2.0 * corner.y) / 3.0);
                    ([third(start), third(end)], end)
                }
                Leg::Bridge { center, radius } => {
                    points.push(Point::new(center.x, center.y - radius));
                    continue;
                }
                Leg::Curve { from, to, end } => ([from, to], end),
            };
            for step in 1..=40 {
                let t = f64::from(step) / 40.0;
                let u = 1.0 - t;
                let shares = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
                let all = [from, pull[0], pull[1], end];
                let sum = |read: fn(&Point) -> f64| {
                    all.iter()
                        .zip(shares)
                        .map(|(point, share)| read(point) * share)
                        .sum()
                };
                points.push(Point::new(sum(|point| point.x), sum(|point| point.y)));
            }
            from = end;
        }
        points
    }

    #[test]
    fn un_cable_courbe_est_rendu_partout_ou_il_passe() {
        let devices = vec![
            device("a", "", 0.0, 0.0),
            device("b", "", 9_000.0, 2_000.0),
            device("c", "", 300.0, 9_000.0),
        ];
        let link = |id: &str, from: &str, to: &str| {
            let [id, from, to] = [id, from, to].map(ObjectId::new);
            Link::new(id, from, to, Medium::Copper)
        };
        let mut links = vec![link("0", "a", "b"), link("1", "a", "c"), link("2", "b", "c")];
        links[0].bend = Some(2_000.0);
        links[1].bend = Some(-2_000.0);
        // De longs intervalles, donc de grandes courbes entre deux points du tracé.
        links[2].waypoints = [(-8_000.0, 7_000.0), (8_000.0, 8_000.0), (-6_000.0, -3_000.0)]
            .map(|(x, y)| Position { x, y })
            .to_vec();
        let document = Document::new("Courbes", devices, links).unwrap();
        for shape in [kyf_model::CableShape::Curved, kyf_model::CableShape::Angled] {
            let cabling = kyf_model::Cabling { shape, combed: false };
            let mut session = Session::new(document.clone().with_cabling(cabling));
            session.resize(12.0, 8.0);
            let items = session.scene().items.clone();
            let mut missing = 0;
            let mut tried = 0;
            for item in &items {
                let Shape::Path { path, .. } = &item.shape else {
                    continue;
                };
                for point in along(path) {
                    // Une très petite fenêtre, posée sur le trait.
                    session.set_view(View {
                        zoom: 4.0,
                        origin: Point::new(point.x - 1.5, point.y - 1.0),
                    });
                    tried += 1;
                    missing += usize::from(!session.visible(0.0).any(|found| found == item));
                }
            }
            assert!(tried > 500, "{shape:?} : {tried}");
            assert_eq!(missing, 0, "{shape:?} : {missing} manques sur {tried}");
        }
    }

    const BARS: Insets = Insets {
        left: 24.0,
        right: 24.0,
        top: 64.0,
        bottom: 64.0,
    };

    #[test]
    fn tout_voir_tient_entre_les_barres_meme_dans_la_plus_petite_fenetre() {
        for document in [
            crate::samples::siege().unwrap(),
            crate::samples::generated(50).unwrap(),
            crate::samples::generated(2000).unwrap(),
        ] {
            for (width, height) in [(470.0, 540.0), (1280.0, 800.0)] {
                let mut session = Session::new(document.clone());
                session.resize(width, height);
                session.fit(BARS);
                let inside = Rect::from_points(
                    Point::new(BARS.left - 0.1, BARS.top - 0.1),
                    Point::new(width - BARS.right + 0.1, height - BARS.bottom + 0.1),
                );
                let view = session.view();
                let out = session
                    .document()
                    .devices()
                    .iter()
                    .map(|device| {
                        Rect::square(
                            Point::new(device.position.x, device.position.y),
                            kyf_layout::DEVICE_SIZE,
                        )
                    })
                    .filter(|place| {
                        !inside.contains(view.to_screen(place.min))
                            || !inside.contains(view.to_screen(place.max))
                    })
                    .count();
                assert_eq!(out, 0, "{} à {width} x {height}", session.document().title());
            }
        }
    }

    #[test]
    fn de_loin_un_clic_choisit_l_equipement_vise() {
        let mut session = Session::new(crate::samples::generated(2000).unwrap());
        session.resize(1280.0, 800.0);
        for zoom in [0.05, 0.02] {
            session.zoom_to(zoom, Point::default());
            // Le milieu du dessin et ses quatre coins.
            for (dx, dy) in [
                (0.0, 0.0),
                (-27.0, -27.0),
                (27.0, -27.0),
                (-27.0, 27.0),
                (27.0, 27.0),
            ] {
                let wrong = session
                    .document()
                    .devices()
                    .iter()
                    .filter(|device| {
                        let aimed = Point::new(device.position.x + dx, device.position.y + dy);
                        session
                            .device_at(session.view().to_screen(aimed))
                            .is_none_or(|found| found.id != device.id)
                    })
                    .count();
                assert_eq!(wrong, 0, "à {zoom}, décalé de {dx} et {dy}");
            }
        }
        // Entre deux équipements, le plus proche l'emporte, dans la limite de la cible.
        let devices = vec![device("a", "", 0.0, 0.0), device("b", "", 200.0, 0.0)];
        let mut session = Session::new(Document::new("Deux", devices, Vec::new()).unwrap());
        session.zoom_to(0.05, Point::default());
        let at = |x: f64| {
            session
                .device_at(Point::new(x, 0.0))
                .map(|device| device.id.clone())
        };
        assert_eq!(at(4.0), Some(ObjectId::new("a")));
        assert_eq!(at(6.0), Some(ObjectId::new("b")));
        assert_eq!(at(19.0), None);
    }

    #[test]
    fn chercher_un_equipement_montre_toujours_son_nom() {
        let mut session = Session::new(crate::samples::generated(500).unwrap());
        session.resize(900.0, 700.0);
        let ids: Vec<ObjectId> = session
            .document()
            .devices()
            .iter()
            .map(|device| device.id.clone())
            .collect();
        for zoom in [0.1, 0.34, 0.4] {
            for id in &ids {
                session.zoom_to(zoom, Point::default());
                session.reveal(id);
                let (_, place) = session.name_place(id).unwrap();
                let screen = Rect::from_points(Point::default(), Point::new(900.0, 700.0));
                assert!(place.intersects(&screen), "{id:?} à {zoom}");
            }
        }
    }

    #[test]
    fn un_nom_se_clique_et_se_garde_sur_toute_sa_place_a_l_ecran() {
        let devices = vec![device("a", "Commutateur-du-batiment-principal-1", 0.0, 0.0)];
        let mut session = Session::new(Document::new("Essai", devices, Vec::new()).unwrap());
        session.resize(800.0, 600.0);
        session.zoom_to(0.4, Point::default());
        let place = |session: &Session| {
            let mut places = session.scene().items.iter().filter_map(|item| match item.shape {
                Shape::Label(_) => item.on_screen(&session.view()),
                _ => None,
            });
            places.next().unwrap()
        };
        let Rect { min, max } = place(&session);
        // Il est à côté du dessin, bien plus large que lui.
        assert!(min.x > 28.0 * 0.4 && max.x - min.x > 100.0);
        for corner in [min, max] {
            assert!(session.device_at(corner).is_some());
        }
        assert!(session.device_at(Point::new(max.x + 9.0, max.y)).is_none());
        // Le dessin est à gauche de l'écran, la fin du nom y est encore.
        session.pan_by(-60.0, 100.0);
        assert!(session.device_at(place(&session).max).is_some());
        assert_eq!(session.visible(0.0).count(), 1);
    }

    #[test]
    fn vingt_mille_cables_en_travers_s_ouvrent_vite() {
        let devices = (0..400)
            .map(|rank| {
                let (x, y) = if rank < 200 {
                    (0.0, f64::from(rank) * 200.0)
                } else {
                    (40_000.0, f64::from(399 - rank) * 200.0)
                };
                device(&format!("d{rank}"), "PC", x, y)
            })
            .collect();
        let links = (0..20_000)
            .map(|rank| {
                let id = ObjectId::new(format!("l{rank}"));
                let a = ObjectId::new(format!("d{}", rank % 200));
                let b = ObjectId::new(format!("d{}", 200 + (rank * 7 + rank / 200) % 200));
                Link::new(id, a, b, Medium::Copper)
            })
            .collect();
        let document = Document::new("Travers", devices, links).unwrap();
        let open = || {
            let document = document.clone();
            let start = std::time::Instant::now();
            let session = Session::new(document);
            let spent = start.elapsed();
            println!("ouverture : {spent:.1?}");
            assert_eq!(session.scene().items.len(), 20_800);
            assert!(session.shortcuts().is_none());
            spent
        };
        // Large : même sans optimisation, sur une machine lente. La meilleure de trois, car les autres essais tournent en même temps.
        let is_fast = (0..3).any(|_| open().as_secs_f64() < 3.0);
        assert!(is_fast, "plus de 3 s, trois fois de suite");
    }
}
