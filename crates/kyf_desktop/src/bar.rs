//! Les barres posées sur le plan (planches 1A et 1H) : ce qui défait et la page en haut à gauche, les commandes en haut à droite, les
//! outils en bas. Le reste est dans la barre de titre.

use crate::areas;
use crate::arrange;
use crate::band;
use crate::cables;
use crate::display;
use crate::notes;
use crate::pages::{self, Tag};
use crate::relations;
use crate::strip::HEIGHT as TABS;
use crate::theme::Palette;
use crate::views;
use crate::widgets::{
    Button, Glyph, HEIGHT, ISLAND_PAD, Line, Look, island, menu_rule, menu_state, panel_frame, rule, strip,
    strip_width,
};
use eframe::egui::{
    self, Align2, PointerButton, Popup, PopupCloseBehavior, Response, Stroke, Theme, ThemePreference, Ui,
    accesskit::Role, vec2,
};
use kyf_app::arrange::NAME as ARRANGE;
use kyf_app::details::READ_ONLY;
use kyf_app::display::NAME as DISPLAY;
use kyf_app::file_texts;
use kyf_app::following::texts as view_texts;
use kyf_app::home_texts;
use kyf_app::model::{Medium, NoteKind, VlanId};
use kyf_app::relations::Word;
use kyf_app::review::texts::{CLOSE as CLOSE_REVIEW, NAME as REVIEW, TIP as REVIEW_TIP};
use kyf_app::session::relations::Relations;
use kyf_app::session::{Insets, Session};
use kyf_app::shortcuts::{self, Action};
use kyf_app::tidy::{self, Tidy};
use kyf_app::tools::{Pattern, Tool};
use kyf_app::{Arrange, ViewSetting};

/// Ouvre la fenêtre de l'export.
const EXPORT: &str = "Exporter…";
/// Revient au thème de Windows.
const FOLLOW: &str = "Suivre le thème de Windows";
/// Écart entre un îlot et le bord de la fenêtre.
pub const EDGE: f32 = 12.0;
/// Écart entre deux îlots.
pub const BETWEEN: f32 = 8.0;
/// Hauteur d'un îlot.
pub const ISLAND: f32 = HEIGHT + 2.0 * ISLAND_PAD;
/// En dessous, les barres se serrent.
const LARGE: f32 = 980.0;
/// En dessous, il ne reste que l'essentiel.
pub const MEDIUM: f32 = 620.0;
/// Largeur de la liste des vues : serrée, puis à l'aise.
const VIEW: (f32, f32) = (120.0, 172.0);
/// Largeur d'un menu.
const MENU: f32 = 230.0;

/// Ce que montre la barre du bas, selon la place.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Tier {
    /// L'essentiel.
    Narrow,
    /// Sans les boutons de zoom.
    Medium,
    /// Tout.
    Large,
}

impl Tier {
    /// La largeur de cette barre.
    fn needs(self, ui: &Ui, relates: Option<bool>) -> f32 {
        // Le pourcentage ne la change pas : la sienne est fixe.
        width(ui, &tools(self, (Tool::Select, false, false), ("", ""), relates))
    }
}

/// Ce qu'une barre demande à la fenêtre.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    /// Faire une action de la table des raccourcis.
    Do(Action),
    /// Regarder les versions précédentes.
    Versions,
    /// Importer un dessin d'un autre programme.
    Import,
    /// Exporter le schéma.
    Export,
    /// Prendre un câble en main ; sans support, les ports décideront.
    Cable(Option<Medium>),
    /// Prendre une relation, ou ouvrir la liste de toutes.
    Relation(relations::Pick),
    /// Montrer les relations de la page, celles du choisi, ou aucune.
    Relations(Relations),
    /// Tracer une zone, ou entourer ce qui est choisi.
    Area(areas::Pick),
    /// Écrire un texte ou une note.
    Note(notes::Pick),
    /// La liste des câbles s'ouvre : le menu des ports d'un câble branché lui laisse la place.
    Cables,
    /// Ouvrir la liste des pages, ou la fermer.
    Pages,
    /// Régler ce que montre le plan.
    View(ViewSetting),
    /// Ouvrir la revue, ou la fermer.
    Review,
    /// Ranger les équipements choisis.
    Arrange(Arrange),
    /// Remettre le schéma en ordre, avec un aperçu.
    Tidy(Tidy),
    /// Montrer la légende, ou la retirer.
    Legend(bool),
    /// Suivre ce VLAN, ou revenir à la vue physique.
    Follow(Option<VlanId>),
    /// Ouvrir la liste des VLAN du schéma.
    Vlans,
    /// Ouvrir l'adressage.
    Addressing,
    /// Ouvrir le menu des vues, dont le bouton n'a pas la place ; vrai si c'est au clavier.
    Views(bool),
}

/// Ce que fait un bouton.
#[derive(Clone, Copy)]
enum Does {
    /// Rien : un aperçu attend sa réponse.
    Nothing,
    Do(Action),
    Export,
    Review,
    /// Choisir ce que l'on suit.
    Views,
    /// Prendre un câble, dans le menu des câbles.
    Cables,
    /// Prendre une relation, dans son menu.
    Relations,
    /// Tracer une zone, dans le sien.
    Areas,
    /// Écrire, dans celui de « Texte ».
    Texts,
    /// Les pages.
    Pages,
    /// Ce que montre le plan.
    View,
    /// Ranger les équipements choisis.
    Arrange,
    /// Les autres commandes.
    BottomMenu,
}

/// Un bouton, ou un filet.
type Slot<'a> = Option<(Button<'a>, Does)>;

/// Où en est le fichier du schéma ouvert, pour « ··· ».
#[derive(Default)]
pub struct FileState {
    /// En toutes lettres.
    pub file: String,
    /// Les deux lignes qui enregistrent.
    pub saves: [&'static str; 2],
    /// Il a des versions à montrer.
    pub has_versions: bool,
    /// On le regarde seulement.
    pub is_locked: bool,
}

/// L'état que montrent les boutons.
pub struct State<'a> {
    /// Le schéma ouvert.
    pub session: &'a Session,
    /// L'outil en main.
    pub tool: Tool,
    /// Le catalogue est ouvert, ou une tuile est en main.
    pub adds: bool,
    /// Un câble est en main.
    pub links: bool,
    /// Une relation est en main.
    pub relates: bool,
    /// La sorte que reprend sa touche.
    pub word: &'static Word,
    /// On trace une zone.
    pub traces: bool,
    /// Ce que trace « Zone ».
    pub pattern: Pattern,
    /// L'outil « Texte » est en main.
    pub writes: bool,
    /// Ce qu'il écrit.
    pub note: NoteKind,
    /// La revue est ouverte.
    pub reviews: bool,
    /// Elle vient de se fermer : le clavier revient à son bouton.
    pub leaves_review: bool,
    /// Une saisie n'est pas encore écrite : le clic sur « Annuler » la garde, puis la défait.
    pub types: bool,
    /// La légende se montre.
    pub legend: bool,
    /// La liste des pages est ouverte.
    pub pages: bool,
    /// Elle vient de se fermer au clavier : il revient à son bouton.
    pub leaves_pages: bool,
}

/// La disposition des barres dans cette fenêtre.
#[derive(Clone, Copy, Debug)]
pub struct Bars {
    /// Largeur de la liste des vues. `None` : les commandes n'ont pas la place, et passent sous « ··· ».
    view: Option<f32>,
    /// Largeur du nom de la page, au plus.
    page: f32,
    /// La largeur de l'îlot du haut, à gauche.
    steps: f32,
    bottom: Tier,
    /// Faux quand le schéma se regarde seulement : « Relation » n'y est pas.
    changes: bool,
    /// Hauteur du bandeau, s'il y en a un.
    banner: Option<f32>,
    /// Ce que la légende prend à gauche, avec sa marge. Zéro : elle est fermée, ou pliée.
    left: f32,
    /// Ce que le tiroir prend à droite, avec sa marge. Zéro : il est fermé.
    right: f32,
    /// De combien la barre du bas va à gauche, pour être au milieu de ce qu'il laisse.
    aside: f32,
    /// Ce que le tiroir prend en bas, sur toute la largeur. La barre du bas est dessous : elle ne se pose pas.
    below: f32,
    /// De combien un panneau posé dessous pousse la barre du bas, et vrai s'il couvre le plan.
    panel: (f32, bool),
    /// Ce que le bandeau du VLAN suivi prend sous les barres du haut. Zéro : il n'y en a pas, ou il est entre elles.
    band: f32,
}

fn tool(action: Action, glyph: Glyph) -> Button<'static> {
    // Chaque action a sa ligne dans la table : un essai le vérifie.
    let line = shortcuts::of(action);
    let (name, tip) = line.map_or(("", ""), |line| (line.name, line.tip));
    Button::glyph(name, glyph).tip(tip)
}

pub fn key(action: Action) -> String {
    shortcuts::of(action).map_or_else(String::new, |line| line.key())
}

fn act(action: Action, glyph: Glyph) -> Slot<'static> {
    Some((tool(action, glyph), Does::Do(action)))
}

fn list(name: &str) -> Button<'_> {
    Button::text(name, Look::Bare).opens_list()
}

fn width(ui: &Ui, slots: &[Slot<'_>]) -> f32 {
    strip_width(
        ui,
        slots.iter().map(|slot| slot.as_ref().map(|(button, _)| button)),
    )
}

/// L'îlot du haut, à gauche.
fn steps(can_undo: bool, can_redo: bool, page: &Tag) -> Vec<Slot<'_>> {
    let step = |action, glyph, on| Some((tool(action, glyph).enabled(on), Does::Do(action)));
    vec![
        step(Action::Undo, Glyph::Undo, can_undo),
        step(Action::Redo, Glyph::Redo, can_redo),
        None,
        Some((page.button(), Does::Pages)),
    ]
}

/// L'îlot du haut, à droite. `view` : la largeur de la liste des vues.
fn commands<'a>(view: f32, reviews: bool, (name, shown): (&'a str, &'a str)) -> Vec<Slot<'a>> {
    let review = Button::text(REVIEW, Look::Bare).tip(REVIEW_TIP).held(reviews);
    vec![
        Some((list(name).shows(shown).width(view), Does::Views)),
        Some((review, Does::Review)),
        Some((
            Button::text("Présenter", Look::Bare).tip("Présenter (P)"),
            Does::Do(Action::Present),
        )),
        Some((Button::text(EXPORT, Look::Bare), Does::Export)),
    ]
}

/// L'îlot du bas. `relates` : vrai si une relation est en main, et `None` si l'on ne peut pas en ajouter.
fn tools<'a>(
    tier: Tier,
    (held, adds, links): (Tool, bool, bool),
    zoom: (&'a str, &'a str),
    relates: Option<bool>,
) -> Vec<Slot<'a>> {
    let has_line = links || relates == Some(true);
    let pick = |action, glyph, own| {
        let is_held = held == own && !adds && !has_line;
        Some((tool(action, glyph).held(is_held), Does::Do(action)))
    };
    let select = pick(Action::PickSelect, Glyph::Select, Tool::Select);
    let hand = pick(Action::PickHand, Glyph::Hand, Tool::Hand);
    let (name, tip) = shortcuts::of(Action::Add).map_or(("", ""), |line| (line.name, line.tip));
    let add = Button::text(name, Look::Primary).with(Glyph::Plus).tip(tip);
    // Un seul bouton plein : celui de l'outil en main. Avec la sélection, c'est lui.
    let add = add.held(adds).rests(!adds && (has_line || held != Tool::Select));
    let add = Some((add, Does::Do(Action::Add)));
    let (name, tip) = shortcuts::of(Action::Connect).map_or(("", ""), |line| (line.name, line.tip));
    let connect = Button::text(name, Look::Bare).opens_list().tip(tip).held(links);
    let connect = Some((connect, Does::Cables));
    let relate = relates.map(|held| {
        let tip = shortcuts::of(Action::Relate).map_or("", |line| line.tip);
        let button = list(relations::NAME).tip(tip).held(held);
        (button, Does::Relations)
    });
    let (name, tip) = shortcuts::of(Action::Area).map_or(("", ""), |line| (line.name, line.tip));
    let area = Button::text(name, Look::Bare).opens_list().tip(tip);
    let area = Some((area, Does::Areas));
    let (name, tip) = shortcuts::of(Action::Text).map_or(("", ""), |line| (line.name, line.tip));
    let write = Button::text(name, Look::Bare).opens_list().tip(tip);
    let write = Some((write, Does::Texts));
    let arrange = Some((Button::glyph(ARRANGE, Glyph::Arrange).opens_list(), Does::Arrange));
    let view = Some((Button::glyph(DISPLAY, Glyph::Eye).opens_list(), Does::View));
    let (name, percent) = zoom;
    let percent = Button::text(name, Look::Bare)
        .shows(percent)
        .tip("Revenir à 100 % (Ctrl+0)")
        .width(54.0);
    let percent = Some((percent, Does::Do(Action::ZoomReset)));
    let fit = act(Action::Fit, Glyph::Fit);
    let mut slots: Vec<Slot<'a>> = match tier {
        Tier::Narrow => {
            let more = Button::glyph("Autres commandes du plan", Glyph::More);
            let slots = [
                select,
                add,
                connect,
                area,
                write,
                fit,
                Some((more, Does::BottomMenu)),
            ];
            let tight = |(button, does): (Button<'a>, Does)| (button.tight(true), does);
            slots.map(|slot| slot.map(tight)).into()
        }
        Tier::Medium => vec![
            select, hand, add, connect, area, write, None, arrange, percent, fit, None, view,
        ],
        Tier::Large => {
            let line = shortcuts::of(Action::PickSelect);
            let named = select.map(|(button, does)| (button.shows(line.map_or("", |line| line.name)), does));
            vec![
                named,
                hand,
                add,
                connect,
                area,
                write,
                None,
                arrange,
                None,
                act(Action::ZoomOut, Glyph::ZoomOut),
                percent,
                act(Action::ZoomIn, Glyph::ZoomIn),
                fit,
                None,
                view,
            ]
        }
    };
    // « Relation » suit « Connecter ». Dans la barre étroite, elle est sous « ··· ».
    let after = slots
        .iter()
        .position(|slot| matches!(slot, Some((_, Does::Cables))));
    if let (Some(relate), Some(after), false) = (relate, after, tier == Tier::Narrow) {
        slots.insert(after + 1, Some(relate));
    }
    slots
}

impl Bars {
    /// Choisit la disposition pour cette largeur. Trop étroite, elle raccourcit d'abord le nom de la page ; les commandes du haut ne passent
    /// sous « ··· » qu'ensuite.
    pub fn new(ui: &Ui, session: &Session) -> Self {
        let (whole, changes) = (ui.max_rect().width(), session.changes());
        let room = whole - 2.0 * EDGE;
        let widest = match whole {
            LARGE.. => Tier::Large,
            MEDIUM.. => Tier::Medium,
            _ => Tier::Narrow,
        };
        let tiers = || {
            let all = [Tier::Large, Tier::Medium, Tier::Narrow];
            all.into_iter().filter(move |tier| *tier <= widest)
        };
        let name = pages::natural(ui, session);
        let left = width(ui, &steps(true, true, &Tag::new(ui, session, name)));
        let over = |view: f32| left + BETWEEN + width(ui, &commands(view, false, ("", ""))) - room;
        let views = [(VIEW.1, Tier::Large), (VIEW.0, Tier::Narrow)];
        let views = views.into_iter().filter(|(_, least)| widest >= *least);
        let view = views.map(|(view, _)| view).find(|view| over(*view) <= 0.0);
        let short = (name - over(VIEW.0).max(0.0)).floor();
        let view = view.or_else(|| (short >= pages::NAME.1).then_some(VIEW.0));
        let page = if view.is_some() {
            short
        } else {
            (name - (left - room).max(0.0)).floor()
        };
        Self {
            view,
            page,
            steps: width(ui, &steps(true, true, &Tag::new(ui, session, page))),
            bottom: tiers()
                .find(|tier| tier.needs(ui, changes.then_some(false)) <= room)
                .unwrap_or(Tier::Narrow),
            changes,
            banner: None,
            left: 0.0,
            right: 0.0,
            aside: 0.0,
            below: 0.0,
            panel: (0.0, false),
            band: 0.0,
        }
    }

    /// Laisse la place d'un bandeau de cette hauteur sous les barres du haut.
    pub fn with_banner(mut self, height: Option<f32>) -> Self {
        self.banner = height;
        self
    }

    /// Laisse à gauche la place de la légende. Les barres ne bougent pas : elle ne couvre que le plan.
    pub fn with_legend(mut self, width: f32) -> Self {
        self.left = width;
        self
    }

    /// Laisse à droite la place d'un tiroir de cette largeur ; zéro : il est fermé. Les barres du haut restent où elles sont. Celle du bas
    /// va au milieu de ce qu'il laisse, plus courte s'il le faut. Si même la plus courte n'y tient pas, elle ne bouge pas : c'est au tiroir
    /// de s'arrêter au-dessus d'elle.
    pub fn with_drawer(mut self, ui: &Ui, width: f32) -> Self {
        if width <= 0.0 {
            return self;
        }
        self.right = width + EDGE;
        let room = ui.max_rect().width() - self.right - 2.0 * EDGE;
        let tiers = [Tier::Large, Tier::Medium, Tier::Narrow].into_iter();
        let mut tiers = tiers.filter(|tier| *tier <= self.bottom);
        if let Some(tier) = tiers.find(|tier| tier.needs(ui, self.changes.then_some(false)) <= room) {
            (self.bottom, self.aside) = (tier, self.right / 2.0);
        }
        self
    }

    /// La même chose, pour un tiroir de cette hauteur posé en bas.
    pub fn with_drawer_below(mut self, height: f32) -> Self {
        self.below = height;
        self
    }

    /// Laisse en bas la place d'un panneau de cette hauteur, marge comprise : la barre du bas se pose au-dessus de lui. `covers` : il couvre
    /// le plan, et ce qui est dessous ne se pose pas. Le plan, lui, ne bouge pas : il revient tel quel.
    pub fn with_panel(mut self, height: f32, covers: bool) -> Self {
        self.panel = (height, covers);
        self
    }

    /// Laisse la place du bandeau du VLAN suivi, s'il est sous les barres. Le plan ne bouge pas pour lui : seuls la légende et ce que
    /// l'on cadre ensuite en tiennent compte.
    pub fn with_band(mut self, is_under: bool) -> Self {
        self.band = if is_under { band::UNDER } else { 0.0 };
        self
    }

    /// Ce que le bandeau du VLAN suivi prend sous les barres du haut.
    pub fn band(&self) -> f32 {
        self.band
    }

    /// Sous les barres et le bandeau du fichier : où se posent le bandeau du VLAN suivi, puis la légende.
    pub fn under_all(&self) -> f32 {
        self.top() - EDGE + BETWEEN
    }

    /// Le bord droit de l'îlot de gauche et le bord gauche de celui de droite. `None` : il n'y a rien à droite.
    pub fn between(&self, ui: &Ui) -> Option<(f32, f32)> {
        let right = width(ui, &commands(self.view?, false, ("", "")));
        Some((EDGE + self.steps, ui.max_rect().width() - EDGE - right))
    }

    /// Vrai si la barre du bas a la place d'aller à côté du tiroir.
    pub fn gives_way(&self) -> bool {
        self.aside > 0.0
    }

    /// Ce que la légende prend à gauche, avec sa marge.
    pub fn left(&self) -> f32 {
        self.left
    }

    /// Ce que le tiroir prend à droite, avec sa marge.
    pub fn right(&self) -> f32 {
        self.right
    }

    /// Où commence le plan sous les onglets, les barres du haut et le bandeau.
    pub fn top(&self) -> f32 {
        let banner = self.banner.map_or(0.0, |height| height + BETWEEN);
        self.under() + banner + EDGE
    }

    /// Où se pose le bandeau.
    pub fn banner_top(&self) -> f32 {
        self.under() + BETWEEN
    }

    /// Le bas des barres du haut.
    fn under(&self) -> f32 {
        TABS + EDGE + ISLAND
    }

    /// Ce que prend la barre du bas, avec ses marges ; ou le tiroir qui la couvre.
    pub fn bottom(&self) -> f32 {
        if self.below > 0.0 {
            return self.below + EDGE;
        }
        ISLAND + 2.0 * EDGE + self.panel.0
    }

    /// Vrai si les commandes du haut n'ont pas la place : elles sont alors sous « ··· ».
    pub fn is_tight(&self) -> bool {
        self.view.is_none()
    }

    /// La place que prennent les barres.
    pub fn insets(&self) -> Insets {
        Insets {
            left: f64::from(EDGE) * 2.0 + f64::from(self.left),
            right: f64::from(EDGE) * 2.0 + f64::from(self.right),
            top: f64::from(self.top() + self.band),
            bottom: f64::from(self.bottom()),
        }
    }

    /// Pose toutes les barres.
    pub fn show(&self, ui: &Ui, palette: &Palette, state: &State<'_>) -> Vec<Ask> {
        let mut asks = Vec::new();
        if self.panel.1 && self.below > 0.0 {
            return asks;
        }
        let session = state.session;
        let page = Tag::new(ui, session, self.page);
        let left = steps(session.can_undo() || state.types, session.can_redo(), &page);
        let anchor = Align2::LEFT_TOP;
        self.island(
            ui,
            palette,
            "Étapes et page",
            anchor,
            EDGE,
            left,
            state,
            &mut asks,
        );
        if let Some(view) = self.view {
            let (name, shown) = view_texts::button(session.followed());
            let right = commands(view, state.reviews, (&name, &shown));
            let anchor = Align2::RIGHT_TOP;
            self.island(ui, palette, "Commandes", anchor, -EDGE, right, state, &mut asks);
        }
        if self.below > 0.0 || self.panel.1 {
            return asks;
        }
        let percent = format!("{:.0} %", session.view().zoom * 100.0);
        let name = format!("Zoom : {percent}. Revenir à 100 %");
        let bottom = tools(
            self.bottom,
            (state.tool, state.adds, state.links),
            (&name, &percent),
            self.changes.then_some(state.relates),
        );
        // Posée d'après sa largeur, et non d'après celle qu'elle avait : elle est au milieu dès l'image où elle change.
        let wide = self.bottom.needs(ui, self.changes.then_some(false));
        let left = (ui.max_rect().width() - wide) / 2.0 - self.aside;
        let anchor = Align2::LEFT_BOTTOM;
        self.island(ui, palette, "Outils", anchor, left, bottom, state, &mut asks);
        asks
    }

    /// Pose les barres du haut, toutes grisées : un aperçu attend sa réponse.
    pub fn show_still(&self, ui: &Ui, palette: &Palette, state: &State<'_>) {
        fn still<'a>(ui: &Ui, slots: Vec<Slot<'a>>) -> Vec<Slot<'a>> {
            let quiet = |(button, _): (Button<'a>, Does)| (button.because(ui, tidy::BUSY), Does::Nothing);
            slots.into_iter().map(|slot| slot.map(quiet)).collect()
        }
        let mut none = Vec::new();
        let page = Tag::new(ui, state.session, self.page);
        let (left, anchor) = (still(ui, steps(false, false, &page)), Align2::LEFT_TOP);
        self.island(
            ui,
            palette,
            "Étapes et page",
            anchor,
            EDGE,
            left,
            state,
            &mut none,
        );
        if let Some(view) = self.view {
            let (name, shown) = view_texts::button(state.session.followed());
            let right = still(ui, commands(view, false, (&name, &shown)));
            let anchor = Align2::RIGHT_TOP;
            self.island(ui, palette, "Commandes", anchor, -EDGE, right, state, &mut none);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn island(
        &self,
        ui: &Ui,
        palette: &Palette,
        name: &'static str,
        anchor: Align2,
        x: f32,
        slots: Vec<Slot<'_>>,
        state: &State<'_>,
        asks: &mut Vec<Ask>,
    ) {
        let y = if anchor == Align2::LEFT_BOTTOM {
            -EDGE - self.panel.0
        } else {
            TABS + EDGE
        };
        island(ui, palette, name, anchor, vec2(x, y), |ui| {
            strip(ui, |ui| {
                for slot in slots {
                    let Some((button, does)) = slot else {
                        rule(ui, palette);
                        continue;
                    };
                    let is_open = match does {
                        Does::View => Some(display::is_open(ui.ctx())),
                        Does::Views => Some(views::is_open(ui.ctx())),
                        Does::Arrange => Some(arrange::is_open(ui.ctx())),
                        Does::Relations => Some(relations::is_open(ui.ctx())),
                        _ => None,
                    };
                    let button = match does {
                        Does::Pages => button.held(state.pages).expands(state.pages),
                        _ => button,
                    };
                    let button = match is_open {
                        Some(true) => button.open(true).expands(true).framed(),
                        Some(false) => button.open(false).expands(false),
                        None => match does {
                            Does::Do(action) if !state.session.allows(action) => {
                                button.because(ui, READ_ONLY)
                            }
                            Does::Cables if !state.session.allows(Action::Connect) => {
                                button.because(ui, READ_ONLY)
                            }
                            Does::Areas if !state.session.allows(Action::Area) => {
                                button.because(ui, READ_ONLY)
                            }
                            Does::Areas => button.held(state.traces),
                            Does::Texts if !state.session.allows(Action::Text) => {
                                button.because(ui, READ_ONLY)
                            }
                            Does::Texts => button.held(state.writes),
                            _ => button,
                        },
                    };
                    let response = button.show(ui, palette);
                    match does {
                        Does::Nothing => {}
                        Does::Do(action) => {
                            if response.clicked() {
                                asks.push(Ask::Do(action));
                            }
                        }
                        Does::Export => {
                            if response.clicked() {
                                asks.push(Ask::Export);
                            }
                        }
                        Does::Review => {
                            if response.clicked() {
                                asks.push(Ask::Review);
                            }
                            if state.leaves_review {
                                response.request_focus();
                            }
                        }
                        Does::Pages => {
                            if response.clicked() {
                                asks.push(Ask::Pages);
                            }
                            if state.leaves_pages {
                                response.request_focus();
                            }
                        }
                        Does::Cables => {
                            if response.clicked() {
                                asks.push(Ask::Cables);
                            }
                            asks.extend(cables::menu(&response, palette).map(Ask::Cable));
                        }
                        Does::Relations => {
                            let picked = relations::menu(&response, palette, state.session, state.word);
                            asks.extend(picked.map(Ask::Relation));
                        }
                        Does::Areas => {
                            let (session, pattern) = (state.session, state.pattern);
                            asks.extend(areas::menu(&response, palette, session, pattern).map(Ask::Area));
                        }
                        Does::Texts => {
                            asks.extend(notes::menu(&response, palette, state.note).map(Ask::Note));
                        }
                        Does::View => {
                            asks.extend(display::menu(&response, palette, state));
                        }
                        Does::Views => {
                            asks.extend(views::menu(&response, palette, state.session));
                        }
                        Does::Arrange => {
                            asks.extend(arrange::menu(&response, palette, state.session));
                        }
                        Does::BottomMenu => {
                            let mut opens = None;
                            let menu = |ui: &mut Ui| opens = bottom_menu(ui, palette, self.changes, asks);
                            drop_down(&response, palette, "Autres commandes du plan", menu);
                            // Un des deux, ou aucun : celui que l'on vient de demander, et si c'est au clavier.
                            let asked = |low| opens.filter(|(own, _)| *own == low).map(|(_, by_key)| by_key);
                            let picked =
                                arrange::low(ui, &response, palette, state.session, asked(Low::Arrange));
                            asks.extend(picked);
                            asks.extend(display::low(ui, &response, palette, state, asked(Low::View)));
                            let seen = (state.session, state.word);
                            let picked = relations::low(ui, &response, palette, seen, asked(Low::Relation));
                            asks.extend(picked.map(Ask::Relation));
                        }
                    }
                }
            });
        });
    }
}

/// Les lignes de « ··· » dans la barre de titre, quand un schéma se voit. `is_tight` : les commandes du haut y sont aussi. `reviews` : la
/// revue est ouverte. `followed` : le VLAN suivi.
pub fn top_menu(
    ui: &mut Ui,
    palette: &Palette,
    state: &FileState,
    (is_tight, reviews, followed): (bool, bool, Option<VlanId>),
    asks: &mut Vec<Ask>,
) {
    files(ui, palette, state, asks);
    if is_tight {
        menu_rule(ui, palette, MENU);
        let view = Line::new(Role::MenuItem, &view_texts::line(followed), MENU).show(ui, palette);
        if view.clicked() {
            asks.push(Ask::Views(!view.clicked_by(PointerButton::Primary)));
        }
        let name = if reviews { CLOSE_REVIEW } else { REVIEW };
        if Line::new(Role::MenuItem, name, MENU).show(ui, palette).clicked() {
            asks.push(Ask::Review);
        }
        entry(ui, palette, Action::Present, asks);
        let export = Line::new(Role::MenuItem, EXPORT, MENU);
        if export.show(ui, palette).clicked() {
            asks.push(Ask::Export);
        }
    }
    menu_rule(ui, palette, MENU);
    entry(ui, palette, Action::Settings, asks);
    dress(ui, palette, MENU);
}

/// Ce qui change de thème, sous son trait : l'autre thème, et Windows s'il n'est pas déjà suivi. En contraste élevé,
/// ni l'un ni l'autre : les couleurs viennent du réglage de Windows.
pub fn dress(ui: &mut Ui, palette: &Palette, width: f32) {
    let (name, theme) = match palette.scene {
        kyf_scene::theme::Theme::Light => ("Passer au thème foncé", Theme::Dark),
        kyf_scene::theme::Theme::Dark => ("Passer au thème clair", Theme::Light),
        kyf_scene::theme::Theme::Contrast => return,
    };
    menu_rule(ui, palette, width);
    let is_chosen = ui.ctx().options(|options| options.theme_preference) != ThemePreference::System;
    let back = is_chosen.then_some((FOLLOW, ThemePreference::System));
    for (name, theme) in [(name, theme.into())].into_iter().chain(back) {
        if Line::new(Role::MenuItem, name, width).show(ui, palette).clicked() {
            ui.ctx().set_theme(theme);
            ui.ctx().request_repaint();
        }
    }
}

/// Le groupe « Fichier » (planche 1F) : où en est le fichier, puis ce qu'on peut en faire.
fn files(ui: &mut Ui, palette: &Palette, state: &FileState, asks: &mut Vec<Ask>) {
    menu_state(ui, palette, &state.file, MENU);
    entry(ui, palette, Action::Open, asks);
    let import = Line::new(Role::MenuItem, home_texts::IMPORT, MENU);
    if import.show(ui, palette).clicked() {
        asks.push(Ask::Import);
    }
    let mut line = |ui: &mut Ui, action, name: &str, enabled: bool| {
        let key = key(action);
        let line = Line::new(Role::MenuItem, name, MENU).key(&key).enabled(enabled);
        if line.show(ui, palette).clicked() && enabled {
            asks.push(Ask::Do(action));
        }
    };
    line(ui, Action::Save, state.saves[0], !state.is_locked);
    line(ui, Action::SaveAs, state.saves[1], true);
    let versions = Line::new(Role::MenuItem, file_texts::VERSIONS, MENU);
    if state.has_versions {
        if versions.show(ui, palette).clicked() {
            asks.push(Ask::Versions);
        }
    } else {
        versions.because(home_texts::NO_FILE).show(ui, palette);
    }
}

/// Une ligne qui fait une action de la table, avec sa touche.
fn entry(ui: &mut Ui, palette: &Palette, action: Action, asks: &mut Vec<Ask>) {
    let name = shortcuts::of(action).map_or("", |line| line.name);
    let line = Line::new(Role::MenuItem, name, MENU);
    if line.key(&key(action)).show(ui, palette).clicked() {
        asks.push(Ask::Do(action));
    }
}

/// Un menu de la barre du bas qui s'ouvre par « ··· ».
#[derive(Clone, Copy, PartialEq, Eq)]
enum Low {
    Relation,
    Arrange,
    View,
}

/// Ce que la barre du bas n'a pas la place de montrer. `changes` : faux, « Relation » n'y est pas. Rend le menu demandé, et si c'est au clavier.
fn bottom_menu(ui: &mut Ui, palette: &Palette, changes: bool, asks: &mut Vec<Ask>) -> Option<(Low, bool)> {
    entry(ui, palette, Action::PickHand, asks);
    let lows = [
        (Low::Relation, relations::NAME),
        (Low::Arrange, ARRANGE),
        (Low::View, DISPLAY),
    ];
    let lows = lows
        .into_iter()
        .filter(|(low, _)| changes || *low != Low::Relation);
    let lows = lows.map(|(low, name)| (low, Line::new(Role::MenuItem, name, MENU).show(ui, palette)));
    let lows: Vec<_> = lows.collect();
    menu_rule(ui, palette, MENU);
    for action in [Action::ZoomIn, Action::ZoomOut, Action::ZoomReset] {
        entry(ui, palette, action, asks);
    }
    let asked = lows.iter().find(|(_, line)| line.clicked());
    asked.map(|(low, line)| (*low, !line.clicked_by(PointerButton::Primary)))
}

pub fn drop_down(button: &Response, palette: &Palette, name: &str, content: impl FnOnce(&mut Ui)) {
    drop_down_until(button, palette, name, PopupCloseBehavior::CloseOnClick, content);
}

/// La même chose, en disant quel clic le ferme.
pub fn drop_down_until(
    button: &Response,
    palette: &Palette,
    name: &str,
    closes: PopupCloseBehavior,
    content: impl FnOnce(&mut Ui),
) {
    Popup::menu(button)
        .close_behavior(closes)
        .anchor(button.rect.expand(ISLAND_PAD))
        .accessible_name(name)
        .gap(3.0)
        .frame(menu_frame(palette))
        .show(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            content(ui);
        });
}

/// Le cadre d'un menu.
pub fn menu_frame(palette: &Palette) -> egui::Frame {
    panel_frame(palette)
        .stroke(Stroke::new(1.0, palette.border))
        .shadow(crate::theme::shadow(palette))
}
