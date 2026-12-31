//! Les barres de la planche 1A, posées sur le plan : le fichier en haut à gauche, les commandes en haut à droite, les outils en
//! bas. Ce qui n'existe pas encore est à sa place, inactif.
//!
//! Les modèles et la recherche n'y sont pas : provisoires, ils se glissent entre les deux îlots du haut, ou dessous
//! quand la place manque.

use crate::app::Sample;
use crate::cables;
use crate::search::Search;
use crate::strip::HEIGHT as TABS;
use crate::theme::Palette;
use crate::widgets::{
    Button, Glyph, HEIGHT, ISLAND_PAD, Line, Look, island, menu_rule, menu_title, panel_frame, rule, strip,
    strip_width,
};
use eframe::egui::{self, Align2, Popup, Response, Stroke, Theme, Ui, accesskit::Role, vec2};
use kyf_app::file_texts;
use kyf_app::home_texts;
use kyf_app::model::{Medium, ObjectId};
use kyf_app::session::{Insets, Session};
use kyf_app::shortcuts::{self, Action};
use kyf_app::tools::Tool;

/// Ouvre la fenêtre de l'export.
const EXPORT: &str = "Exporter…";
/// Écart entre un îlot et le bord de la fenêtre.
pub const EDGE: f32 = 12.0;
/// Écart entre deux îlots.
pub const BETWEEN: f32 = 8.0;
/// Hauteur d'un îlot.
pub const ISLAND: f32 = HEIGHT + 2.0 * ISLAND_PAD;
/// En dessous, « Présenter » et « Exporter » passent sous « ··· ».
const LARGE: f32 = 980.0;
/// En dessous, il ne reste que l'essentiel.
const MEDIUM: f32 = 620.0;
/// Largeur du champ de recherche : au moins, au plus.
const FIELD: (f32, f32) = (150.0, 260.0);
/// Largeur du bouton des modèles, puis de leur liste.
const SAMPLES: (f32, f32) = (104.0, 190.0);
/// Largeur d'un menu.
const MENU: f32 = 230.0;

/// Ce que montrent les barres, selon la place.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Tier {
    /// L'essentiel.
    Narrow,
    /// Sans « Présenter », « Exporter » ni les boutons de zoom.
    Medium,
    /// Tout.
    Large,
}

/// Ce qu'une barre demande à la fenêtre.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    /// Faire une action de la table des raccourcis.
    Do(Action),
    /// Ouvrir ce modèle ou cet exemple dans un onglet.
    Open(Sample),
    /// Aller à l'accueil.
    Home,
    /// Regarder les versions précédentes.
    Versions,
    /// Importer un dessin d'un autre programme.
    Import,
    /// Exporter le schéma.
    Export,
    /// Changer de thème.
    Dress(Theme),
    /// Prendre un câble en main ; sans support, les ports décideront.
    Cable(Option<Medium>),
    /// Choisir un équipement et l'amener au centre.
    Reveal(ObjectId),
}

/// Ce que fait un bouton.
#[derive(Clone, Copy)]
enum Does {
    /// Rien pour l'instant.
    Nothing,
    Do(Action),
    Export,
    /// Aller à l'accueil.
    Home,
    /// Prendre un câble, dans le menu des câbles.
    Cables,
    /// Les autres commandes, en haut puis en bas.
    TopMenu,
    BottomMenu,
}

/// Un bouton, ou un filet.
type Slot<'a> = Option<(Button<'a>, Does)>;

/// L'état que montrent les boutons.
pub struct State<'a> {
    /// Le schéma ouvert.
    pub session: &'a Session,
    /// L'état de son fichier, en toutes lettres.
    pub file: &'a str,
    /// Ses deux lignes qui enregistrent.
    pub saves: [&'a str; 2],
    /// Il a des versions à montrer.
    pub has_versions: bool,
    /// On le regarde seulement.
    pub is_locked: bool,
    /// L'outil en main.
    pub tool: Tool,
    /// Le catalogue est ouvert, ou une tuile est en main.
    pub adds: bool,
    /// Un câble est en main.
    pub links: bool,
}

/// La disposition des barres dans cette fenêtre.
#[derive(Clone, Copy, Debug)]
pub struct Bars {
    top: Tier,
    bottom: Tier,
    /// Les modèles et la recherche sont sur une seconde rangée.
    two_rows: bool,
    /// Hauteur du bandeau, s'il y en a un.
    banner: Option<f32>,
    /// Largeur de l'îlot du fichier, puis de celui des commandes.
    sides: [f32; 2],
    /// Largeur du champ de recherche.
    field: f32,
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

fn soon(button: Button<'_>) -> Slot<'_> {
    Some((button.soon(), Does::Nothing))
}

fn soon_list(name: &str) -> Button<'_> {
    Button::text(name, Look::Bare).opens_list()
}

fn width(ui: &Ui, slots: &[Slot<'_>]) -> f32 {
    strip_width(
        ui,
        slots.iter().map(|slot| slot.as_ref().map(|(button, _)| button)),
    )
}

/// L'îlot du haut, à gauche.
fn file(can_undo: bool, can_redo: bool) -> Vec<Slot<'static>> {
    let step = |action, glyph, on| Some((tool(action, glyph).enabled(on), Does::Do(action)));
    vec![
        Some((
            Button::glyph("Accueil", Glyph::Back).tip(home_texts::BACK),
            Does::Home,
        )),
        None,
        step(Action::Undo, Glyph::Undo, can_undo),
        step(Action::Redo, Glyph::Redo, can_redo),
        None,
        soon(soon_list("Page 1 sur 1").shows("Page 1  1/1")),
    ]
}

/// L'îlot du haut, à droite.
fn commands(tier: Tier) -> Vec<Slot<'static>> {
    let mut slots = Vec::new();
    if tier > Tier::Narrow {
        let width = if tier == Tier::Large { 172.0 } else { 120.0 };
        slots.extend([
            soon(soon_list("Vue : Physique").shows("Physique").width(width)),
            soon(Button::text("Revue", Look::Bare)),
        ]);
    }
    if tier == Tier::Large {
        slots.extend([
            soon(Button::text("Présenter", Look::Bare)),
            Some((Button::text(EXPORT, Look::Bare), Does::Export)),
        ]);
    }
    slots.push(Some((
        Button::glyph("Autres commandes", Glyph::More),
        Does::TopMenu,
    )));
    slots
}

/// L'îlot du bas.
fn tools<'a>(tier: Tier, (held, adds, links): (Tool, bool, bool), zoom: (&'a str, &'a str)) -> Vec<Slot<'a>> {
    let pick = |action, glyph, own| {
        let is_held = held == own && !adds && !links;
        Some((tool(action, glyph).held(is_held), Does::Do(action)))
    };
    let select = pick(Action::PickSelect, Glyph::Select, Tool::Select);
    let hand = pick(Action::PickHand, Glyph::Hand, Tool::Hand);
    let (name, tip) = shortcuts::of(Action::Add).map_or(("", ""), |line| (line.name, line.tip));
    let add = Button::text(name, Look::Primary).with(Glyph::Plus).tip(tip);
    // Un seul bouton plein : celui de l'outil en main. Avec la sélection, c'est lui.
    let add = add.held(adds).rests(!adds && (links || held != Tool::Select));
    let add = Some((add, Does::Do(Action::Add)));
    let (name, tip) = shortcuts::of(Action::Connect).map_or(("", ""), |line| (line.name, line.tip));
    let connect = Button::text(name, Look::Bare).opens_list().tip(tip).held(links);
    let connect = Some((connect, Does::Cables));
    let list = |name| soon(soon_list(name));
    let arrange = soon(Button::glyph("Réorganiser", Glyph::Arrange).opens_list());
    let view = soon(Button::glyph("Affichage", Glyph::Eye).opens_list());
    let (name, percent) = zoom;
    let percent = Button::text(name, Look::Bare)
        .shows(percent)
        .tip("Revenir à 100 % (Ctrl+0)")
        .width(54.0);
    let percent = Some((percent, Does::Do(Action::ZoomReset)));
    let fit = act(Action::Fit, Glyph::Fit);
    match tier {
        Tier::Narrow => {
            let more = Button::glyph("Autres commandes du plan", Glyph::More);
            let slots = [
                select,
                add,
                connect,
                list("Zone"),
                list("Texte"),
                fit,
                Some((more, Does::BottomMenu)),
            ];
            let tight = |(button, does): (Button<'a>, Does)| (button.tight(true), does);
            slots.map(|slot| slot.map(tight)).into()
        }
        Tier::Medium => vec![
            select,
            hand,
            add,
            connect,
            list("Relation"),
            list("Zone"),
            list("Texte"),
            None,
            arrange,
            percent,
            fit,
            None,
            view,
        ],
        Tier::Large => {
            let line = shortcuts::of(Action::PickSelect);
            let named = select.map(|(button, does)| (button.shows(line.map_or("", |line| line.name)), does));
            vec![
                named,
                hand,
                add,
                connect,
                list("Relation"),
                list("Zone"),
                list("Texte"),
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
    }
}

impl Bars {
    /// Choisit la disposition pour cette largeur.
    pub fn new(ui: &Ui) -> Self {
        let whole = ui.max_rect().width();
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
        let left = width(ui, &file(true, true));
        let samples = SAMPLES.0 + 2.0 * ISLAND_PAD;
        // Ce qui reste au champ de recherche sur la première rangée.
        let free = |tier: Tier| {
            let right = width(ui, &commands(tier));
            room - left - samples - right - 3.0 * BETWEEN - 2.0 * ISLAND_PAD
        };
        let one = tiers()
            .filter(|tier| *tier > Tier::Narrow)
            .find(|tier| free(*tier) >= FIELD.0);
        let top = one.unwrap_or(widest.min(Tier::Medium));
        let field = match one {
            Some(tier) => free(tier),
            None => room - samples - BETWEEN - 2.0 * ISLAND_PAD,
        };
        // Le pourcentage ne change pas la largeur : la sienne est fixe.
        let fits = |tier: &Tier| width(ui, &tools(*tier, (Tool::Select, false, false), ("", ""))) <= room;
        Self {
            top,
            bottom: tiers().find(fits).unwrap_or(Tier::Narrow),
            two_rows: one.is_none(),
            banner: None,
            sides: [left, width(ui, &commands(top))],
            field: field.clamp(FIELD.0, FIELD.1),
        }
    }

    /// Laisse la place d'un bandeau de cette hauteur sous les barres du haut.
    pub fn with_banner(mut self, height: Option<f32>) -> Self {
        self.banner = height;
        self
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
        let second = if self.two_rows { ISLAND + BETWEEN } else { 0.0 };
        TABS + EDGE + ISLAND + second
    }

    /// Ce que prend la barre du bas, avec ses marges.
    pub fn bottom(&self) -> f32 {
        ISLAND + 2.0 * EDGE
    }

    /// La place que prennent les barres.
    pub fn insets(&self) -> Insets {
        Insets {
            side: f64::from(EDGE) * 2.0,
            top: f64::from(self.top()),
            bottom: f64::from(self.bottom()),
        }
    }

    /// Pose toutes les barres.
    pub fn show(&self, ui: &Ui, palette: &Palette, state: &State<'_>, search: &mut Search) -> Vec<Ask> {
        let mut asks = Vec::new();
        let session = state.session;
        let left = file(session.can_undo(), session.can_redo());
        let anchor = Align2::LEFT_TOP;
        self.island(ui, palette, "Fichier", anchor, EDGE, left, (state, &mut asks));

        let [left, right] = self.sides;
        let (x, y) = if self.two_rows {
            (EDGE, TABS + EDGE + ISLAND + BETWEEN)
        } else {
            (EDGE + left + BETWEEN, TABS + EDGE)
        };
        let anchor = Align2::LEFT_TOP;
        island(ui, palette, "Modèles", anchor, vec2(x, y), |ui| {
            samples(ui, palette, &mut asks);
        });
        let x = if self.two_rows {
            EDGE
        } else {
            EDGE + right + BETWEEN
        };
        let anchor = Align2::RIGHT_TOP;
        island(ui, palette, "Recherche", anchor, vec2(-x, y), |ui| {
            let found = search.show(ui, palette, self.field, session);
            asks.extend(found.map(Ask::Reveal));
        });

        let right = commands(self.top);
        self.island(
            ui,
            palette,
            "Commandes",
            Align2::RIGHT_TOP,
            -EDGE,
            right,
            (state, &mut asks),
        );
        let percent = format!("{:.0} %", session.view().zoom * 100.0);
        let name = format!("Zoom : {percent}. Revenir à 100 %");
        let bottom = tools(
            self.bottom,
            (state.tool, state.adds, state.links),
            (&name, &percent),
        );
        let anchor = Align2::CENTER_BOTTOM;
        self.island(ui, palette, "Outils", anchor, 0.0, bottom, (state, &mut asks));
        asks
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
        (state, asks): (&State<'_>, &mut Vec<Ask>),
    ) {
        let y = if anchor == Align2::CENTER_BOTTOM {
            -EDGE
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
                    let response = button.show(ui, palette);
                    match does {
                        Does::Nothing => {}
                        Does::Home => {
                            if response.clicked() {
                                asks.push(Ask::Home);
                            }
                        }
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
                        Does::Cables => asks.extend(cables::menu(&response, palette).map(Ask::Cable)),
                        Does::TopMenu => {
                            let menu = |ui: &mut Ui| self.top_menu(ui, palette, state, asks);
                            drop_down(&response, palette, "Autres commandes", menu);
                        }
                        Does::BottomMenu => {
                            let menu = |ui: &mut Ui| bottom_menu(ui, palette, asks);
                            drop_down(&response, palette, "Autres commandes du plan", menu);
                        }
                    }
                }
            });
        });
    }

    fn top_menu(&self, ui: &mut Ui, palette: &Palette, state: &State<'_>, asks: &mut Vec<Ask>) {
        files(ui, palette, state, asks);
        menu_rule(ui, palette, MENU);
        let mut away = Vec::new();
        if self.top == Tier::Narrow {
            away.extend(["Vue physique", "Revue"]);
        }
        if self.top < Tier::Large {
            away.push("Présenter");
        }
        for name in &away {
            Line::new(Role::MenuItem, name, MENU).soon().show(ui, palette);
        }
        if self.top < Tier::Large {
            let export = Line::new(Role::MenuItem, EXPORT, MENU);
            if export.show(ui, palette).clicked() {
                asks.push(Ask::Export);
            }
        }
        if !away.is_empty() {
            menu_rule(ui, palette, MENU);
        }
        // En contraste élevé, les couleurs viennent du réglage de Windows.
        let dress = match palette.scene {
            kyf_scene::theme::Theme::Light => Some(("Passer au thème foncé", Theme::Dark)),
            kyf_scene::theme::Theme::Dark => Some(("Passer au thème clair", Theme::Light)),
            kyf_scene::theme::Theme::Contrast => None,
        };
        if let Some((name, theme)) = dress
            && Line::new(Role::MenuItem, name, MENU).show(ui, palette).clicked()
        {
            asks.push(Ask::Dress(theme));
        }
        entry(ui, palette, Action::Measures, asks);
    }
}

/// Le groupe « Fichier » (planche 1F) : où en est le fichier, puis ce qu'on peut en faire.
fn files(ui: &mut Ui, palette: &Palette, state: &State<'_>, asks: &mut Vec<Ask>) {
    menu_title(ui, palette, state.file, MENU);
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

/// Ce que la barre du bas n'a pas la place de montrer.
fn bottom_menu(ui: &mut Ui, palette: &Palette, asks: &mut Vec<Ask>) {
    entry(ui, palette, Action::PickHand, asks);
    for name in ["Relation", "Réorganiser", "Affichage"] {
        Line::new(Role::MenuItem, name, MENU).soon().show(ui, palette);
    }
    menu_rule(ui, palette, MENU);
    for action in [Action::ZoomIn, Action::ZoomOut, Action::ZoomReset] {
        entry(ui, palette, action, asks);
    }
}

pub fn drop_down(button: &Response, palette: &Palette, name: &str, content: impl FnOnce(&mut Ui)) {
    Popup::menu(button)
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

fn samples(ui: &mut Ui, palette: &Palette, asks: &mut Vec<Ask>) {
    let button = Button::text("Modèles", Look::Bare).tip("Partir d'un modèle, dans un nouvel onglet");
    let button = button.opens_list().width(SAMPLES.0).show(ui, palette);
    drop_down(&button, palette, "Partir d'un modèle", |ui| {
        for sample in Sample::MODELS {
            let line = Line::new(Role::MenuItem, sample.name(), SAMPLES.1);
            if line.show(ui, palette).clicked() {
                asks.push(Ask::Open(sample));
            }
        }
    });
}
