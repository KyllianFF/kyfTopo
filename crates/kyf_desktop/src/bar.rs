//! Les sept outils posés en bas du plan, la place que tout prend autour de lui, et les lignes du menu de kyfTopo (planche 2U). Le haut est dans
//! [`crate::title`], le bas dans [`crate::foot`].

use crate::areas;
use crate::cables;
use crate::notes;
use crate::relations;
use crate::strip::HEIGHT as HEADER;
use crate::theme::Palette;
use crate::title::Fold;
use crate::widgets::{
    Button, Glyph, HEIGHT, ISLAND_PAD, Line, Look, island, menu_rule, menu_state, panel_frame, strip,
    strip_width,
};
use eframe::egui::{
    self, Align2, Event, Id, Key, Popup, PopupCloseBehavior, Rect, RectAlign, Response, Stroke, Theme,
    ThemePreference, Ui, accesskit::Role, vec2,
};
use kyf_app::bar_texts as texts;
use kyf_app::details::READ_ONLY;
use kyf_app::file_texts;
use kyf_app::home_texts;
use kyf_app::model::{Medium, NoteKind, VlanId};
use kyf_app::relations::Word;
use kyf_app::review::texts::NAME as REVIEW;
use kyf_app::session::relations::Relations;
use kyf_app::session::{Insets, Session};
use kyf_app::shortcuts::{self, Action};
use kyf_app::tidy::Tidy;
use kyf_app::tools::{Pattern, Tool};
use kyf_app::{Arrange, ViewSetting};

/// Revient au thème de Windows.
const FOLLOW: &str = "Suivre le thème de Windows";
/// Hauteur du pied de page.
pub const FOOTER: f32 = 32.0;
/// Écart entre ce qui est posé sur le plan et ses bords.
pub const EDGE: f32 = 12.0;
/// Écart entre deux îlots.
pub const BETWEEN: f32 = 8.0;
/// Hauteur d'un îlot.
pub const ISLAND: f32 = HEIGHT + 2.0 * ISLAND_PAD;
/// En dessous, le tiroir se pose en bas.
pub const MEDIUM: f32 = 620.0;
/// Entre un menu et le bord de la fenêtre.
const MARGIN: f32 = 5.0;
/// Largeur d'un menu.
const MENU: f32 = 230.0;

/// Ce que montrent les outils, selon la place. Ils sont toujours sept.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Tier {
    /// « Relation », « Zone » et « Texte » n'ont que leur dessin.
    Glyphs,
    /// « Sélection » n'a que le sien.
    Short,
    /// Tout.
    Whole,
}

impl Tier {
    const ALL: [Self; 3] = [Self::Whole, Self::Short, Self::Glyphs];

    /// La largeur de cette barre.
    fn needs(self, ui: &Ui) -> f32 {
        let tools = tools(self, (Tool::Select, false, false, false));
        strip_width(ui, tools.iter().map(|(button, _)| Some(button)))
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
    /// Regarder cette page.
    Page(usize),
    /// Ouvrir les actions de cette page.
    PageMenu(usize),
    /// Écrire le nom de cette page.
    PageName(usize),
    /// Une page de plus, après celle que l'on regarde.
    NewPage,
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
    /// Ouvrir l'adressage, ou le fermer.
    Addressing,
    /// Aller à la liste des schémas.
    Home,
    /// Voir le voisinage de l'équipement choisi, ou tout le plan.
    Near,
}

/// Ce que fait un outil.
#[derive(Clone, Copy)]
enum Does {
    Do(Action),
    /// Prendre un câble, dans le menu des câbles.
    Cables,
    /// Prendre une relation, dans son menu.
    Relations,
    /// Tracer une zone, dans le sien.
    Areas,
    /// Écrire, dans celui de « Texte ».
    Texts,
}

/// Où en est le fichier du schéma ouvert, pour le menu de kyfTopo.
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

/// L'état que montrent les outils.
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
}

/// La place que prend, autour du plan, ce qui est posé dessus.
#[derive(Clone, Copy, Debug)]
pub struct Bars {
    bottom: Tier,
    /// Hauteur du bandeau, s'il y en a un.
    banner: Option<f32>,
    /// Ce que la légende prend à gauche, avec sa marge. Zéro : elle est fermée, ou pliée.
    left: f32,
    /// Ce que le tiroir prend à droite, avec sa marge. Zéro : il est fermé.
    right: f32,
    /// De combien les outils vont à gauche, pour être au milieu de ce qu'il laisse.
    aside: f32,
    /// Ce que le tiroir prend au-dessus du pied, sur toute la largeur. Les outils sont dessous : ils ne se posent pas.
    below: f32,
    /// De combien un panneau posé dessous pousse les outils, et vrai s'il couvre le plan.
    panel: (f32, bool),
}

/// Le bouton d'une action de la table, sans texte.
pub fn tool(action: Action, glyph: Glyph) -> Button<'static> {
    // Chaque action a sa ligne dans la table : un essai le vérifie.
    let line = shortcuts::of(action);
    let (name, tip) = line.map_or(("", ""), |line| (line.name, line.tip));
    Button::glyph(name, glyph).tip(tip)
}

/// La touche d'une action, en toutes lettres.
pub fn key(action: Action) -> String {
    shortcuts::of(action).map_or_else(String::new, |line| line.key())
}

/// Les outils, de gauche à droite. Le dernier de `held` : une relation est en main.
fn tools(tier: Tier, (own, adds, links, relates): (Tool, bool, bool, bool)) -> [(Button<'static>, Does); 7] {
    let has_line = links || relates;
    let line = |action| shortcuts::of(action).map_or(("", ""), |line| (line.name, line.tip));
    let pick = |action, glyph, tool_| {
        let is_held = own == tool_ && !adds && !has_line;
        (tool(action, glyph).held(is_held), Does::Do(action))
    };
    let (select, does) = pick(Action::PickSelect, Glyph::Select, Tool::Select);
    let select = if tier == Tier::Whole {
        select.shows(line(Action::PickSelect).0)
    } else {
        select
    };
    let (name, tip) = line(Action::Add);
    let add = Button::text(name, Look::Primary).with(Glyph::Plus).tip(tip);
    // Un seul bouton plein : celui de l'outil en main. Avec la sélection, c'est lui.
    let add = add.held(adds).rests(!adds && (has_line || own != Tool::Select));
    let (name, tip) = line(Action::Connect);
    let connect = Button::text(name, Look::Bare).opens_list().tip(tip).held(links);
    let list = |action, name: Option<&'static str>, glyph| {
        let (own, tip) = line(action);
        let name = name.unwrap_or(own);
        let button = if tier == Tier::Glyphs {
            Button::glyph(name, glyph).tight(true)
        } else {
            Button::text(name, Look::Bare)
        };
        button.opens_list().tip(tip)
    };
    let relate = list(Action::Relate, Some(relations::NAME), Glyph::Curve);
    [
        (select, does),
        pick(Action::PickHand, Glyph::Hand, Tool::Hand),
        (add, Does::Do(Action::Add)),
        (connect, Does::Cables),
        (relate.held(relates), Does::Relations),
        (list(Action::Area, None, Glyph::Frame), Does::Areas),
        (list(Action::Text, None, Glyph::Letter), Does::Texts),
    ]
}

impl Bars {
    /// Choisit la disposition pour cette largeur.
    pub fn new(ui: &Ui) -> Self {
        let room = ui.max_rect().width() - 2.0 * EDGE;
        let bottom = Tier::ALL.into_iter().find(|tier| tier.needs(ui) <= room);
        Self {
            bottom: bottom.unwrap_or(Tier::Glyphs),
            banner: None,
            left: 0.0,
            right: 0.0,
            aside: 0.0,
            below: 0.0,
            panel: (0.0, false),
        }
    }

    /// Laisse la place d'un bandeau de cette hauteur sous l'en-tête.
    pub fn with_banner(mut self, height: Option<f32>) -> Self {
        self.banner = height;
        self
    }

    /// Laisse à gauche la place de la légende. Les barres ne bougent pas : elle ne couvre que le plan.
    pub fn with_legend(mut self, width: f32) -> Self {
        self.left = width;
        self
    }

    /// Laisse à droite la place d'un tiroir de cette largeur ; zéro : il est fermé. Les outils vont au
    /// milieu de ce qu'il laisse, plus serrés s'il le faut. S'ils n'y tiennent pas, ils ne bougent pas : c'est au tiroir de s'arrêter
    /// au-dessus d'eux.
    pub fn with_drawer(mut self, ui: &Ui, width: f32) -> Self {
        if width <= 0.0 {
            return self;
        }
        self.right = width + EDGE;
        let room = ui.max_rect().width() - self.right - 2.0 * EDGE;
        let mut tiers = Tier::ALL.into_iter().filter(|tier| *tier <= self.bottom);
        if let Some(tier) = tiers.find(|tier| tier.needs(ui) <= room) {
            (self.bottom, self.aside) = (tier, self.right / 2.0);
        }
        self
    }

    /// La même chose, pour un tiroir de cette hauteur posé en bas.
    pub fn with_drawer_below(mut self, height: f32) -> Self {
        self.below = height;
        self
    }

    /// Laisse en bas la place d'un panneau de cette hauteur, marge comprise : la barre des outils se pose au-dessus de lui. `covers` : il couvre
    /// le plan, et ce qui est dessous ne se pose pas. Le plan, lui, ne bouge pas : il revient tel quel.
    pub fn with_panel(mut self, height: f32, covers: bool) -> Self {
        self.panel = (height, covers);
        self
    }

    /// Vrai si la barre des outils a la place d'aller à côté du tiroir.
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

    /// Où commence le plan sous l'en-tête et le bandeau.
    pub fn top(&self) -> f32 {
        let banner = self.banner.map_or(0.0, |height| height + BETWEEN);
        HEADER + banner + EDGE
    }

    /// Où se pose le bandeau.
    pub fn banner_top(&self) -> f32 {
        HEADER + BETWEEN
    }

    /// Ce que prennent le pied et les outils, avec leurs marges ; ou le pied et le tiroir qui les couvre.
    pub fn bottom(&self) -> f32 {
        if self.below > 0.0 {
            return FOOTER + self.below + EDGE;
        }
        FOOTER + ISLAND + 2.0 * EDGE + self.panel.0
    }

    /// La place que prennent les barres.
    pub fn insets(&self) -> Insets {
        Insets {
            left: f64::from(EDGE) * 2.0 + f64::from(self.left),
            right: f64::from(EDGE) * 2.0 + f64::from(self.right),
            top: f64::from(self.top()),
            bottom: f64::from(self.bottom()),
        }
    }

    /// Pose les outils. Rien s'ils sont couverts.
    pub fn show(&self, ui: &Ui, palette: &Palette, state: &State<'_>) -> Vec<Ask> {
        let mut asks = Vec::new();
        if self.below > 0.0 || self.panel.1 {
            return asks;
        }
        let slots = tools(self.bottom, (state.tool, state.adds, state.links, state.relates));
        // Posés d'après leur largeur, et non d'après celle qu'ils avaient : ils sont au milieu dès l'image où elle change.
        let left = (ui.max_rect().width() - self.bottom.needs(ui)) / 2.0 - self.aside;
        let at = vec2(left, -FOOTER - EDGE - self.panel.0);
        island(ui, palette, texts::TOOLS, Align2::LEFT_BOTTOM, at, |ui| {
            strip(ui, |ui| {
                let all = slots.map(|(button, does)| (show_one(ui, palette, (button, does), state), does));
                for (response, does) in &all {
                    press(response, palette, *does, state, &mut asks);
                }
                // Un outil que le menu d'un autre couvre : au-dessus des lignes de ce menu, Windows trouverait encore l'outil.
                let menus = all.each_ref().map(|(own, _)| {
                    let id = Popup::default_response_id(own);
                    let place = ui.memory(|memory| memory.area_rect(id));
                    place.filter(|_| Popup::is_id_open(ui.ctx(), id))
                });
                for (own, (response, _)) in all.iter().enumerate() {
                    let mut others = menus.iter().enumerate().filter(|(rank, _)| *rank != own);
                    let middle = response.rect.center();
                    if others.any(|(_, place)| place.is_some_and(|place| place.contains(middle))) {
                        ui.ctx()
                            .accesskit_node_builder(response.id, |node| node.set_hidden());
                    }
                }
            });
        });
        asks
    }
}

/// Pose un outil.
fn show_one(
    ui: &mut Ui,
    palette: &Palette,
    (button, does): (Button<'static>, Does),
    state: &State<'_>,
) -> Response {
    let session = state.session;
    let action = match does {
        Does::Do(action) => Some(action),
        Does::Cables => Some(Action::Connect),
        Does::Areas => Some(Action::Area),
        Does::Texts => Some(Action::Text),
        // Son menu ouvre aussi la liste de toutes, que l'on peut lire.
        Does::Relations => None,
    };
    let button = match (action, does) {
        (Some(action), _) if !session.allows(action) => button.because(ui, READ_ONLY),
        (_, Does::Areas) => button.held(state.traces),
        (_, Does::Texts) => button.held(state.writes),
        (_, Does::Relations) => match relations::is_open(ui.ctx()) {
            true => button.open(true).expands(true).framed(),
            false => button.open(false).expands(false),
        },
        _ => button,
    };
    button.show(ui, palette)
}

/// Fait ce que demande un outil, et pose son menu.
fn press(response: &Response, palette: &Palette, does: Does, state: &State<'_>, asks: &mut Vec<Ask>) {
    let session = state.session;
    match does {
        Does::Do(action) => asks.extend(response.clicked().then_some(Ask::Do(action))),
        Does::Cables => {
            asks.extend(response.clicked().then_some(Ask::Cables));
            asks.extend(cables::menu(response, palette).map(Ask::Cable));
        }
        Does::Relations => {
            let picked = relations::menu(response, palette, session, state.word);
            asks.extend(picked.map(Ask::Relation));
        }
        Does::Areas => asks.extend(areas::menu(response, palette, session, state.pattern).map(Ask::Area)),
        Does::Texts => asks.extend(notes::menu(response, palette, state.note).map(Ask::Note)),
    }
}

/// Les lignes du menu de kyfTopo, quand un schéma se voit. `fold` : ce que l'en-tête n'a pas la place de montrer y est aussi. `points` : ceux que
/// la revue a trouvés, s'ils sont sûrs.
pub fn top_menu(
    ui: &mut Ui,
    palette: &Palette,
    state: &FileState,
    (fold, points): (Fold, Option<usize>),
    asks: &mut Vec<Ask>,
) {
    menu_state(ui, palette, &state.file, MENU);
    if fold >= Fold::Most {
        if Line::new(Role::MenuItem, texts::HOME, MENU)
            .show(ui, palette)
            .clicked()
        {
            asks.push(Ask::Home);
        }
        entry(ui, palette, Action::New, asks);
        menu_rule(ui, palette, MENU);
    }
    files(ui, palette, state, asks);
    if fold >= Fold::Tools {
        menu_rule(ui, palette, MENU);
        let addresses = Line::new(Role::MenuItem, texts::ADDRESSES, MENU);
        if addresses.show(ui, palette).clicked() {
            asks.push(Ask::Addressing);
        }
        if fold >= Fold::Most {
            let points = texts::points(points);
            let review = Line::new(Role::MenuItem, REVIEW, MENU);
            let review = match &points {
                Some(points) => review.note(points),
                None => review,
            };
            if review.show(ui, palette).clicked() {
                asks.push(Ask::Review);
            }
        }
        let export = Line::new(Role::MenuItem, texts::EXPORT_LINE, MENU);
        if export.show(ui, palette).clicked() {
            asks.push(Ask::Export);
        }
        entry(ui, palette, Action::Present, asks);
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

/// Ce qu'on peut faire du fichier (planche 1F).
fn files(ui: &mut Ui, palette: &Palette, state: &FileState, asks: &mut Vec<Ask>) {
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
pub fn entry(ui: &mut Ui, palette: &Palette, action: Action, asks: &mut Vec<Ask>) {
    let name = shortcuts::of(action).map_or("", |line| line.name);
    let line = Line::new(Role::MenuItem, name, MENU);
    if line.key(&key(action)).show(ui, palette).clicked() {
        asks.push(Ask::Do(action));
    }
}

/// D'où part le menu d'un bouton, et de quel côté il va : sous l'en-tête, au-dessus du pied, ou contre l'îlot de ce bouton.
pub fn opening(button: &Response) -> (Rect, Option<RectAlign>) {
    let (own, all) = (button.layer_id.id, button.ctx.content_rect());
    let span = |top: f32, height: f32| Rect::from_x_y_ranges(button.rect.x_range(), top..=top + height);
    if own == Id::unique(texts::FOOTER) {
        let foot = span(all.bottom() - FOOTER, FOOTER);
        (foot, Some(RectAlign::TOP_START))
    } else if own == Id::unique(texts::HEADER) {
        (span(all.top(), HEADER), Some(RectAlign::BOTTOM_START))
    } else {
        (button.rect.expand(ISLAND_PAD), None)
    }
}

/// Le menu d'un bouton, à sa place : voir [`opening`]. Trop large, il est poussé vers la gauche, sans toucher le bord.
pub fn opened(button: &Response, id: Id) -> Popup<'_> {
    let (from, align) = opening(button);
    let popup = Popup::menu(button).id(id).gap(3.0);
    let all = button.ctx.content_rect();
    let size = popup.get_expected_size().unwrap_or_default();
    let (from, align) = match align {
        Some(align) => (from, align),
        // Trop haut pour tenir entre l'en-tête et les outils, il les couvre, mais jamais le pied.
        None if button.layer_id.id == Id::unique(texts::TOOLS) => {
            let is_tall = from.top() - 3.0 - size.y < all.top() + HEADER;
            let top = if is_tall {
                all.bottom() - FOOTER
            } else {
                from.top()
            };
            (from.with_min_y(top).with_max_y(top), RectAlign::TOP_START)
        }
        None => return popup.anchor(from),
    };
    let left = all.right() - MARGIN - size.x;
    let left = from.left().min(left).max(all.left());
    popup
        .anchor(Rect::from_x_y_ranges(left..=left + from.width(), from.y_range()))
        .align(align)
        .align_alternatives(&[])
}

/// Un menu sous son bouton. Fermé d'Échap, il lui rend le clavier s'il est dans l'en-tête ou le pied.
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
    let is_escape = |event: &Event| {
        matches!(
            event,
            Event::Key {
                key: Key::Escape,
                pressed: true,
                ..
            }
        )
    };
    // Lue avant lui : il la prend pour se fermer. Dans un panneau, le clavier reste où il était : il peut avoir mieux à en faire.
    let is_in_bar = opening(button).1.is_some();
    let escapes = is_in_bar && button.ctx.input(|input| input.events.iter().any(is_escape));
    let shown = opened(button, Popup::default_response_id(button))
        .close_behavior(closes)
        .accessible_name(name)
        .frame(menu_frame(palette))
        .show(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            content(ui);
        });
    if escapes && shown.is_some_and(|shown| shown.response.should_close()) {
        button.request_focus();
    }
}

/// Le cadre d'un menu.
pub fn menu_frame(palette: &Palette) -> egui::Frame {
    panel_frame(palette)
        .stroke(Stroke::new(1.0, palette.border))
        .shadow(crate::theme::shadow(palette))
}
