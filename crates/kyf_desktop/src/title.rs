//! L'en-tête (planche 2U) : le menu de kyfTopo, la liste des schémas, les onglets, l'état du fichier, puis ce qui défait, la recherche,
//! l'adressage, la revue, l'export, Présenter, et les boutons de la fenêtre, sur une seule rangée.
//!
//! La place vide au milieu est à Windows, avec l'état du fichier : il y déplace la fenêtre et y ouvre son menu. [`Zones`] la lui donne ;
//! `native` la transmet. Le fond, le signe et les boutons de la fenêtre sont dans `kyf_ui::title`.

use crate::bar::{self, drop_down};
use crate::guard::Guard;
use crate::review::Points;
use crate::search::{self, Search};
use crate::steady::Steady;
use crate::strip::{self, CLICKS, Drawn, HEIGHT, MARK, Others, Strip, WIDTH, arrange, cell, needed};
use crate::theme::{self, Palette, SMALL, TEXT, regular, strong};
use crate::widgets::{Button, CHEVRON, GLYPH, Glyph, Look, bound, bound_to, focus_ring, tip, written};
use eframe::egui::{
    self, Align2, Color32, Context, Event, Id, Key, Modifiers, Popup, Rect, Response, Sense, Ui, UiBuilder,
    WidgetInfo, accesskit::Role, pos2, vec2,
};
use kyf_app::bar_texts as texts;
use kyf_app::details::READ_ONLY;
use kyf_app::file_texts;
use kyf_app::files::Work;
use kyf_app::review::texts::{self as words, NAME as REVIEW};
use kyf_app::session::Session;
use kyf_app::shortcuts::{self, Action};
use kyf_app::tabs::Tab;
use kyf_app::tidy;
use kyf_ui::title::{CONTROL, Control, controls, drag, ground, sign};
pub use kyf_ui::title::{Hover, Zones, nodes};
use std::ops::Range;

/// Ce qui reste toujours vide, pour prendre la fenêtre.
const EMPTY: f32 = 48.0;
/// Marges du menu de kyfTopo : avec son nom, puis avec son signe seul.
const PAD: (f32, f32) = (14.0, 8.0);
/// Côté du signe.
const SIGN: f32 = 18.0;
/// Entre un dessin et ce qui le suit.
const GAP: f32 = 6.0;
/// Marge de « Mes schémas », et sa largeur sans ses mots.
const HOME: (f32, f32) = (11.0, 38.0);
/// Place du bouton « + ».
const PLUS: f32 = 36.0;
/// Le côté d'un bouton, et ce qui suit le dernier.
const TOOL: f32 = 32.0;
const AFTER: f32 = 4.0;
/// La place du filet entre « Rétablir » et la recherche.
const RULE: f32 = 9.0;
/// Le champ de la recherche : sa largeur entière, la plus petite, sa hauteur, et ce qui le suit.
const FIELD: (f32, f32, f32, f32) = (196.0, 122.0, 28.0, 4.0);
/// Il se serre jusque-là avant que l'état du fichier ne s'en aille.
const TIGHT_FIELD: f32 = 168.0;
/// Autour de l'état du fichier.
const AROUND: f32 = 12.0;

/// Ce que la barre demande.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    /// Aller à la liste des schémas.
    Home,
    /// Ouvrir la recherche, ou la fermer.
    Find,
    /// On vient d'entrer dans le champ de la recherche.
    Search,
    /// Ouvrir les paramètres.
    Settings,
    /// Ce que demandent les onglets.
    Tab(strip::Ask),
    /// Ce que demande un bouton du schéma.
    Bar(bar::Ask),
}

/// Le schéma que l'on regarde.
pub struct Plan<'a> {
    /// Ce qui s'annule, et ce qui se modifie.
    pub session: &'a Session,
    /// La recherche, dont le champ est ici.
    pub search: &'a mut Search,
    /// Où en est son fichier, en toutes lettres.
    pub saved: &'a str,
    /// Une saisie n'est pas encore écrite : « Annuler » la garde, puis la défait.
    pub types: bool,
    /// L'adressage est ouvert.
    pub addresses: bool,
    /// La revue est ouverte.
    pub reviews: bool,
    /// Les points à vérifier. `None` : pas encore su.
    pub points: Option<Points>,
    /// Un aperçu attend sa réponse : rien d'autre que la fenêtre ne répond.
    pub is_still: bool,
}

/// Ce qui pose les lignes du menu de kyfTopo, d'après ce que la barre a plié.
pub type Lines<'m> = &'m mut dyn FnMut(&mut Ui, Fold);

/// Ce que montre la barre.
pub struct See<'a, 'm> {
    /// Les onglets, et ce qui vaut pour toute la barre.
    pub strip: strip::See<'a>,
    /// Le schéma que l'on regarde. `None` : une autre page est là.
    pub plan: Option<Plan<'a>>,
    /// La roue des paramètres est à droite.
    pub has_gear: bool,
    /// Les lignes du menu de kyfTopo, qui reçoivent ce que la barre n'a pas la place de montrer. `None` : pas de menu.
    pub menu: Option<Lines<'m>>,
}

/// Ce que la barre a plié, faute de place. Chacun garde ce que les précédents ont plié.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Fold {
    /// Rien.
    #[default]
    Nothing,
    /// « Mes schémas » n'a que sa maison.
    Home,
    /// L'état du fichier n'est que dans le menu, et dans la bulle de l'onglet.
    Saved,
    /// Adresses, Exporter et Présenter n'ont que leur dessin, et le champ se serre.
    Words,
    /// Le champ est une loupe, « kyfTopo » son signe, et « Revue » un dessin.
    Field,
    /// Adresses, Exporter et Présenter sont dans le menu.
    Tools,
    /// « Mes schémas », « Nouveau schéma » et « Revue » aussi.
    Most,
}

impl Fold {
    const ALL: [Self; 7] = [
        Self::Nothing,
        Self::Home,
        Self::Saved,
        Self::Words,
        Self::Field,
        Self::Tools,
        Self::Most,
    ];
}

/// Le bouton à qui le clavier revient.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Enter {
    /// Le menu de kyfTopo.
    Menu,
    /// « Revue », ou le menu si elle y est.
    Review,
}

/// La barre, d'une image à l'autre.
#[derive(Default)]
pub struct Title {
    /// Les onglets.
    pub strip: Strip,
    /// La barre est aussi celle de la fenêtre : ses trois boutons y sont.
    pub is_ours: bool,
    /// Où en est la souris sur Agrandir.
    pub over: Hover,
    zones: Zones,
    /// Où est la recherche : ses résultats s'ouvrent dessous.
    finder: Option<Finder>,
    /// Alt+Espace demande le menu de la fenêtre.
    wants_menu: bool,
    /// Le clavier va à ce bouton.
    pub enters: Option<Enter>,
    /// Une page couvre la liste des schémas : son bouton y ramène, même s'il est marqué.
    pub is_covered: bool,
    /// Le bouton « Annuler », tel qu'il était à la dernière image.
    undo: Option<Id>,
    /// Le mot d'une alerte n'élargit pas son onglet sous la souris.
    widths: Steady<Shape, Widths>,
    /// Fermer vite des onglets n'en ouvre pas un : « + » arrive sous la souris.
    guard: Guard,
}

/// Ce que l'on ne change qu'en le demandant : les onglets, celui que l'on regarde, et la fenêtre.
#[derive(PartialEq)]
struct Shape {
    tabs: Vec<Work>,
    shown: Option<usize>,
    has_plan: bool,
    /// La largeur de la barre, et la finesse de l'écran.
    size: (f32, f32),
}

/// Ce que les onglets demandent.
struct Widths {
    natural: Vec<f32>,
    /// Celui que l'on regarde porte une alerte, qui fait taire l'état du fichier.
    has_word: bool,
    others: (f32, f32),
}

/// Le champ de la recherche, ou la loupe qui l'ouvre.
#[derive(Clone, Copy, Debug)]
pub struct Finder {
    /// Sa place.
    pub place: Rect,
    /// Le champ est dans la barre.
    pub is_field: bool,
}

/// Ce qui est à droite du vide, de gauche à droite.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tool {
    Undo,
    Redo,
    Rule,
    Field,
    Loupe,
    Addresses,
    Review,
    Export,
    Present,
    Gear,
}

/// Les largeurs des boutons du schéma, avec leurs mots, puis sans.
#[derive(Clone, Copy, Debug)]
struct Sizes {
    addresses: f32,
    review: (f32, f32),
    export: f32,
    present: f32,
}

/// Ce que la disposition a besoin de savoir.
struct Wanted<'a> {
    /// Largeur du menu de kyfTopo, entier puis plié. De même « Mes schémas ».
    brand: (f32, f32),
    home: (f32, f32),
    /// Celle que voudrait chaque onglet, et le rang de celui que l'on regarde.
    natural: &'a [f32],
    shown: usize,
    /// Largeur du bouton de la liste des autres, au plus : entier, puis sans sa flèche.
    others: (f32, f32),
    /// Celle de l'état du fichier, s'il se montre.
    saved: Option<f32>,
    /// Les boutons du schéma que l'on regarde.
    plan: Option<Sizes>,
    has_gear: bool,
    is_ours: bool,
}

impl Wanted<'_> {
    fn brand(&self, fold: Fold) -> f32 {
        if fold >= Fold::Field {
            self.brand.1
        } else {
            self.brand.0
        }
    }

    fn home(&self, fold: Fold) -> Option<f32> {
        match fold {
            Fold::Nothing => Some(self.home.0),
            Fold::Most => None,
            _ => Some(self.home.1),
        }
    }

    fn others(&self, fold: Fold) -> f32 {
        if fold >= Fold::Tools {
            self.others.1
        } else {
            self.others.0
        }
    }

    /// Le champ de la recherche, au moins.
    fn field(fold: Fold) -> f32 {
        match fold {
            Fold::Nothing => FIELD.0,
            Fold::Home | Fold::Saved => TIGHT_FIELD,
            _ => FIELD.1,
        }
    }

    /// Ce qui est à droite, et sa largeur.
    fn tools(&self, fold: Fold, field: f32) -> Vec<(Tool, f32)> {
        let mut all = Vec::new();
        if let Some(own) = self.plan {
            all.extend([(Tool::Undo, TOOL), (Tool::Redo, TOOL), (Tool::Rule, RULE)]);
            if fold >= Fold::Field {
                all.push((Tool::Loupe, TOOL));
            } else {
                all.push((Tool::Field, field + FIELD.3));
            }
            let sized = |tool, whole| (tool, if fold >= Fold::Words { TOOL } else { whole });
            let shows = fold < Fold::Tools;
            all.extend(shows.then(|| sized(Tool::Addresses, own.addresses)));
            let review = if fold >= Fold::Field {
                own.review.1
            } else {
                own.review.0
            };
            all.extend((fold < Fold::Most).then_some((Tool::Review, review)));
            all.extend(shows.then(|| sized(Tool::Export, own.export)));
            all.extend(shows.then(|| sized(Tool::Present, own.present)));
        }
        all.extend(self.has_gear.then_some((Tool::Gear, TOOL)));
        all
    }

    /// Ce qui reste aux onglets, une fois pris le vide et tout le reste.
    fn room(&self, width: f32, fold: Fold, field: f32) -> f32 {
        let window = if self.is_ours { 3.0 * CONTROL } else { 0.0 };
        let tools: f32 = self.tools(fold, field).iter().map(|(_, width)| width).sum();
        let plus = if fold < Fold::Most { PLUS } else { 0.0 };
        let saved = self.saved.filter(|_| fold < Fold::Saved).unwrap_or(0.0);
        let left = self.brand(fold) + self.home(fold).unwrap_or(0.0) + plus + saved;
        width - window - AFTER - tools - EMPTY - left
    }

    /// Ce que l'on plie à cette largeur, et la largeur où les onglets s'arrêtent alors de rétrécir.
    fn fold(&self, width: f32) -> (Fold, f32) {
        // Hors d'un schéma, il reste toujours la place de « Mes schémas ».
        let last = if self.plan.is_some() {
            Fold::Most
        } else {
            Fold::Tools
        };
        let steps = Fold::ALL.into_iter().filter(|fold| *fold <= Fold::Tools);
        let steps = steps.map(|fold| (fold, WIDTH.0)).chain([(Fold::Tools, CLICKS)]);
        for (fold, least) in steps {
            if needed(self.natural, least) <= self.room(width, fold, Self::field(fold)) {
                return (fold, least);
            }
        }
        // Les autres passent dans une liste avant que « Revue » ne s'en aille.
        let listed = self.room(width, Fold::Tools, FIELD.1) - self.others(Fold::Tools);
        if self.natural.len() > 1 && listed >= CLICKS {
            return (Fold::Tools, CLICKS);
        }
        (last, CLICKS)
    }
}

/// La place de chacun, en points depuis le bord gauche.
#[derive(Debug, Default, PartialEq)]
struct Laid {
    fold: Fold,
    brand: Range<f32>,
    home: Option<Range<f32>>,
    /// Les onglets qui se voient, par leur rang.
    tabs: Vec<(usize, Range<f32>)>,
    /// La liste des autres.
    others: Option<Range<f32>>,
    plus: Option<Range<f32>>,
    /// L'état du fichier.
    saved: Option<Range<f32>>,
    empty: Range<f32>,
    tools: Vec<(Tool, Range<f32>)>,
    /// Réduire, Agrandir, Fermer.
    window: Option<[Range<f32>; 3]>,
}

/// Donne sa place à chacun. Les onglets rétrécissent d'abord ; puis la barre se plie, d'après les vraies largeurs ; puis ils rétrécissent
/// encore, et passent dans une liste. Le vide, lui, reste.
fn lay(width: f32, wanted: &Wanted<'_>) -> Laid {
    let (fold, least) = wanted.fold(width);
    // Le champ prend ce que les onglets laissent.
    let tight = Wanted::field(fold);
    let spare = wanted.room(width, fold, tight) - needed(wanted.natural, least);
    let field = (tight + spare.max(0.0)).min(FIELD.0).floor();
    let mut right = width;
    let window = wanted.is_ours.then(|| {
        right -= 3.0 * CONTROL;
        [0.0, 1.0, 2.0].map(|rank| right + rank * CONTROL..right + (rank + 1.0) * CONTROL)
    });
    right -= AFTER;
    let mut tools = wanted.tools(fold, field);
    tools.reverse();
    let mut tools: Vec<_> = tools
        .into_iter()
        .map(|(tool, width)| {
            let place = right - width..right;
            right = place.start;
            (tool, place)
        })
        .collect();
    tools.reverse();
    let mut left = 0.0;
    let mut next = |width: f32| {
        let place = left..left + width;
        left += width;
        place
    };
    let brand = next(wanted.brand(fold));
    let home = wanted.home(fold).map(&mut next);
    let room = wanted.room(width, fold, field);
    let others = wanted.others(fold);
    let tabs = arrange(wanted.natural, wanted.shown, room, others, least);
    let tabs: Vec<_> = tabs
        .into_iter()
        .map(|(rank, width)| (rank, next(width)))
        .collect();
    let others = (tabs.len() < wanted.natural.len()).then(|| next(others));
    let plus = (fold < Fold::Most).then(|| next(PLUS));
    let saved = wanted.saved.filter(|_| fold < Fold::Saved).map(&mut next);
    Laid {
        fold,
        brand,
        home,
        tabs,
        others,
        plus,
        saved,
        empty: left..right,
        tools,
        window,
    }
}

impl Title {
    /// Ce que la barre laisse à Windows. Rien si elle n'est pas celle de la fenêtre.
    pub fn zones(&self) -> &Zones {
        &self.zones
    }

    /// Avant tout le monde : Alt+Espace ouvre le menu de la fenêtre. winit le prend à Windows, puis en fait une espace, qui presserait un
    /// bouton ou s'écrirait dans un champ.
    pub fn listen(&mut self, ctx: &Context) {
        if !self.is_ours {
            return;
        }
        let is_held = |modifiers: &Modifiers| modifiers.alt && !modifiers.command && !modifiers.shift;
        let is_asked = ctx.input_mut(|input| {
            let is_asked = |event: &Event| matches!(event, Event::Key { key: Key::Space, pressed: true, modifiers, .. } if is_held(modifiers));
            let is_there = input.events.iter().any(is_asked);
            if is_there {
                let is_space = |event: &Event| matches!(event, Event::Text(text) if text == " ");
                input.events.retain(|event| !is_asked(event) && !is_space(event));
            }
            is_there
        });
        self.wants_menu |= is_asked;
    }

    /// Elle ne se voit pas à cette image : un clic en haut de la fenêtre ne la déplace plus.
    pub fn hide(&mut self) {
        (self.zones, self.finder) = (Zones::default(), None);
        // Alt+Espace ne s'ouvre pas ici, ni à retardement en sortant.
        self.wants_menu = false;
    }

    /// Vrai une fois si l'on vient de demander le menu de la fenêtre.
    pub fn take_menu(&mut self) -> bool {
        std::mem::take(&mut self.wants_menu)
    }

    /// Vrai si l'on vient d'appuyer sur « Annuler ». Su avant que les panneaux ne se posent, donc avant qu'ils ne gardent ce qui se tape.
    pub fn undoes(&self, ctx: &egui::Context) -> bool {
        let response = self.undo.and_then(|undo| ctx.read_response(undo));
        response.is_some_and(|response| response.clicked())
    }

    /// Où est la recherche, s'il y en a une.
    pub fn finder(&self) -> Option<Finder> {
        self.finder
    }

    /// Pose la barre en haut de la fenêtre. `asks` : une question est posée, et seuls les boutons de la fenêtre répondent.
    pub fn show(&mut self, ui: &Ui, see: See<'_, '_>, asks: bool) -> Vec<Ask> {
        let See {
            strip,
            mut plan,
            has_gear,
            menu,
        } = see;
        let palette = strip.palette;
        // Une autre fenêtre est devant : les textes pâlissent.
        let pale = Palette {
            ink: palette.second,
            ..*palette
        };
        let strip = strip::See {
            palette: if strip.is_active { palette } else { &pale },
            ..strip
        };
        let tabs = strip.tabs;
        let shown = tabs.shown().and_then(|tab| tabs.rank(tab.work()));
        let shape = Shape {
            tabs: tabs.all().iter().map(Tab::work).collect(),
            shown: shown.filter(|_| !self.strip.is_home),
            has_plan: plan.is_some(),
            size: (ui.max_rect().width(), ui.pixels_per_point()),
        };
        let ranked = tabs.all().iter().enumerate();
        let drawn: Vec<Drawn> = ranked
            .map(|(rank, tab)| {
                let is_shown = Some(rank) == shown && !self.strip.is_home;
                Drawn::new(ui, tab, is_shown, strip.now)
            })
            .collect();
        let has_word = shown
            .and_then(|rank| drawn.get(rank))
            .is_some_and(Drawn::has_word);
        let shown = shown.unwrap_or(0);
        let others = |is_tight| {
            let rest = drawn.iter().enumerate().filter(|(rank, _)| *rank != shown);
            Others::new(rest.map(|(_, tab)| tab).collect(), is_tight).width(ui)
        };

        let all = ui.max_rect().with_max_y(ui.max_rect().top() + HEIGHT);
        let fresh = Widths {
            natural: drawn.iter().map(|tab| tab.natural).collect(),
            has_word,
            others: (others(false), others(true)),
        };
        let own = self.widths.keep(ui.ctx(), all, shape, fresh);
        let saved = plan.as_ref().map(|plan| plan.saved).filter(|_| !own.has_word);
        let laid = lay(
            all.width(),
            &Wanted {
                brand: brand_width(ui, menu.is_some() || plan.is_some()),
                home: home_width(ui),
                natural: &own.natural,
                shown,
                others: own.others,
                saved: saved.map(|_| saved_width(ui)),
                plan: plan.as_ref().map(|_| sizes(ui)),
                has_gear,
                is_ours: self.is_ours,
            },
        );
        let place = |own: &Range<f32>| {
            Rect::from_x_y_ranges(all.left() + own.start..=all.left() + own.end, all.y_range())
        };
        let window = laid.window.as_ref().map(|all| all.each_ref().map(place));
        let is_still = plan.as_ref().is_some_and(|plan| plan.is_still);
        self.finder = laid.tools.iter().find_map(|(tool, own)| match tool {
            Tool::Field => Some(Finder {
                place: field_place(place(own)),
                is_field: true,
            }),
            Tool::Loupe => Some(Finder {
                place: place(own),
                is_field: false,
            }),
            _ => None,
        });

        let (mut said, mut pressed) = (Vec::new(), Vec::new());
        let row = all.with_max_x(window.map_or(all.right(), |[first, ..]| first.left()));
        egui::Area::new(Id::unique(texts::HEADER))
            .accessible_name(texts::HEADER)
            .role(Role::Banner)
            .fixed_pos(row.min)
            .fade_in(false)
            .show(ui.ctx(), |ui| {
                ui.allocate_exact_size(row.size(), Sense::CLICK);
                ground(ui.painter(), row, palette);
                let brand = self.brand(
                    ui,
                    &strip,
                    place(&laid.brand),
                    laid.fold,
                    (menu.is_some(), is_still),
                );
                if let Some((brand, menu)) = brand.zip(menu) {
                    drop_down(&brand, palette, texts::MENU, |ui| menu(ui, laid.fold));
                }
                if let Some(own) = &laid.home
                    && self.home(ui, &strip, place(own), (laid.fold == Fold::Nothing, is_still))
                {
                    said.push(Ask::Home);
                }
                let places: Vec<(usize, Rect)> =
                    laid.tabs.iter().map(|(rank, own)| (*rank, place(own))).collect();
                let builder = UiBuilder::new()
                    .max_rect(row)
                    .scope_id(Id::unique("Onglets"))
                    .accessibility_role(Role::TabList)
                    .accessibility_label("Schémas ouverts");
                let mut list = ui.new_child(builder);
                self.strip.show(&mut list, &strip, &drawn, &places, &mut pressed);
                let held = places.iter().map(|(_, place)| *place).reduce(Rect::union);
                bound_to(
                    &list,
                    held.unwrap_or(Rect::from_min_size(row.min, egui::Vec2::ZERO)),
                );
                if let Some(own) = &laid.others {
                    let hidden = drawn.iter().enumerate();
                    let hidden = hidden.filter(|(rank, _)| !laid.tabs.iter().any(|(laid, _)| laid == rank));
                    let hidden = hidden.map(|(_, tab)| tab).collect();
                    let others = Others::new(hidden, laid.fold >= Fold::Tools);
                    others.show(ui, &strip, place(own), &mut pressed);
                }
                if let Some(own) = &laid.plus {
                    let plus = still(ui, bar::tool(Action::New, Glyph::Plus), is_still);
                    if cell(ui, place(own), plus, strip.palette).clicked() && !is_still {
                        pressed.push(strip::Ask::New);
                    }
                }
                if let Some((own, text)) = laid.saved.as_ref().zip(saved) {
                    let place = place(own);
                    let label = ui.interact(place, Id::unique("État du fichier"), Sense::hover());
                    label.widget_info(|| WidgetInfo::labeled(Role::Label, true, text));
                    let room = vec2(place.width() - AROUND, place.height());
                    let at = place.min + vec2(AROUND, 0.0);
                    written(ui, text, regular(SMALL), palette.second, at, room);
                }
                for (tool, own) in &laid.tools {
                    let place = place(own);
                    if let Some(plan) = &mut plan {
                        self.tool(ui, strip.palette, plan, (*tool, place), laid.fold, &mut said);
                    }
                    if *tool == Tool::Gear {
                        let gear = bar::tool(Action::Settings, Glyph::Gear);
                        if put(ui, place, gear, strip.palette).clicked() {
                            said.push(Ask::Settings);
                        }
                    }
                }
                bound(ui);
                // D'une croix à celle de l'onglet d'après, c'est toujours fermer.
                let strip = &self.strip;
                self.guard.stand(ui, |id| strip.holds(id));
            });
        self.strip.show_menu(ui, palette, tabs, &mut pressed);
        if let Some([minimize, maximize, close]) = window {
            let places = [
                (Control::Minimize, minimize),
                (Control::Maximize, maximize),
                (Control::Close, close),
            ];
            controls(ui, strip.palette, &places, self.over, asks);
        }
        let finds = plan.as_ref().is_some_and(|plan| plan.search.is_open());
        let empty = laid.saved.as_ref().map_or(laid.empty.start, |saved| saved.start)..laid.empty.end;
        self.leave(
            ui,
            place(&empty),
            window.map(|[_, maximize, _]| maximize),
            Popup::is_any_open(ui.ctx()) || finds,
        );
        said.extend(pressed.into_iter().map(Ask::Tab));
        said
    }

    /// Un bouton du schéma, à sa place.
    fn tool(
        &mut self,
        ui: &mut Ui,
        palette: &Palette,
        plan: &mut Plan<'_>,
        (tool, place): (Tool, Rect),
        fold: Fold,
        said: &mut Vec<Ask>,
    ) {
        let is_still = plan.is_still;
        let has_word = fold < Fold::Words;
        let mut press = |ui: &mut Ui, button, ask| {
            let response = put(ui, place, still(ui, button, is_still), palette);
            if response.clicked() && !is_still {
                said.push(ask);
            }
            response
        };
        match tool {
            Tool::Undo | Tool::Redo => {
                let (action, glyph, is_on) = if tool == Tool::Undo {
                    let is_on = plan.session.can_undo() || plan.types;
                    (Action::Undo, Glyph::Undo, is_on)
                } else {
                    (Action::Redo, Glyph::Redo, plan.session.can_redo())
                };
                let button = bar::tool(action, glyph).enabled(is_on);
                let button = if plan.session.allows(action) {
                    button
                } else {
                    button.because(ui, READ_ONLY)
                };
                let response = press(ui, button, Ask::Bar(bar::Ask::Do(action)));
                if tool == Tool::Undo {
                    self.undo = Some(response.id);
                }
            }
            Tool::Rule => {
                let line = Rect::from_center_size(place.center(), vec2(1.0, 22.0));
                ui.painter().rect_filled(line, 0, palette.rule);
            }
            Tool::Field => {
                let place = field_place(place);
                if is_still {
                    let button = Button::text(search::NAME, Look::Framed).shows(texts::SEARCH);
                    let button = still(ui, button.with(Glyph::Search).at_start(), true);
                    put(ui, place, button.height(place.height()), palette);
                } else if plan.search.write(ui, palette, place, true) {
                    said.push(Ask::Search);
                }
            }
            Tool::Loupe => {
                let loupe = bar::tool(Action::Find, Glyph::Search).held(plan.search.is_open());
                press(ui, loupe, Ask::Find);
            }
            Tool::Addresses => {
                let button = addresses(has_word).lit(plan.addresses).expands(plan.addresses);
                press(ui, button, Ask::Bar(bar::Ask::Addressing));
            }
            Tool::Review => {
                let sure = plan
                    .points
                    .filter(|points| points.is_sure)
                    .map(|points| points.count);
                let old = plan.points.filter(|points| !points.is_sure);
                let hint = old.map_or_else(|| words::tip(sure), |old| words::old_tip(old.count));
                let (spoken, badge) = (words::button(sure), badge(plan.points));
                let button = review(&spoken, fold < Fold::Field).badge(badge.as_deref());
                let button = button.old_badge(old.is_some());
                let button = button.tip(&hint).lit(plan.reviews).expands(plan.reviews);
                let response = press(ui, button, Ask::Bar(bar::Ask::Review));
                if self.enters.take_if(|own| *own == Enter::Review).is_some() {
                    response.request_focus();
                }
            }
            Tool::Export => _ = press(ui, export(has_word), Ask::Bar(bar::Ask::Export)),
            Tool::Present => {
                let ask = Ask::Bar(bar::Ask::Do(Action::Present));
                press(ui, present(has_word), ask);
            }
            Tool::Gear => {}
        }
    }

    /// Le nom du programme, ou son signe : il ouvre son menu. Sans menu, c'est un simple nom.
    fn brand(
        &mut self,
        ui: &mut Ui,
        see: &strip::See<'_>,
        place: Rect,
        fold: Fold,
        (has_menu, is_still): (bool, bool),
    ) -> Option<Response> {
        let palette = see.palette;
        let id = Id::unique(texts::MENU);
        let sense = match (has_menu, is_still) {
            (true, _) => Sense::click(),
            (false, true) => Sense::focusable_noninteractive(),
            (false, false) => Sense::hover(),
        };
        let response = ui.interact(place, id, sense);
        let has_button = has_menu || is_still;
        let is_open = has_menu && Popup::is_id_open(ui.ctx(), Popup::default_response_id(&response));
        if has_button {
            response.widget_info(|| WidgetInfo::labeled(Role::Button, has_menu, texts::MENU));
            ui.ctx().accesskit_node_builder(response.id, |node| {
                node.set_expanded(is_open);
                if is_still {
                    node.set_description(tidy::BUSY.to_owned());
                }
            });
        } else {
            response.widget_info(|| WidgetInfo::labeled(Role::Label, true, texts::BRAND));
        }
        let low = place.with_max_y(place.bottom() - 1.0);
        let is_lit = has_menu && (is_open || response.hovered());
        let ink = if is_lit {
            ui.painter().rect_filled(low, 0, palette.active);
            palette.on_active
        } else if is_still {
            crate::widgets::faint(palette).0
        } else {
            palette.ink
        };
        if is_open {
            let mark = low.with_min_y(low.bottom() - MARK);
            ui.painter().rect_filled(mark, 0, ink);
        }
        edge(ui, place, palette);
        let is_folded = fold >= Fold::Field;
        let left = place.left() + if is_folded { PAD.1 } else { PAD.0 };
        let middle = place.center().y;
        let end = if is_folded {
            sign(ui.painter(), pos2(left + SIGN / 2.0, middle), SIGN);
            left + SIGN
        } else {
            let at = pos2(left, middle);
            let painter = ui.painter();
            painter
                .text(at, Align2::LEFT_CENTER, texts::BRAND, strong(TEXT), ink)
                .right()
        };
        if has_button {
            let at = pos2(end + GAP + CHEVRON / 2.0, middle);
            Glyph::Down.paint_in(ui.painter(), at, CHEVRON, ink);
        }
        focus_ring(ui, &response, place.shrink(3.0), palette);
        if has_button {
            let is_folded = fold >= Fold::Most;
            let enters = |own: &mut Enter| *own == Enter::Menu || is_folded;
            if self.enters.take_if(enters).is_some() {
                response.request_focus();
            }
        }
        if is_still {
            tip(ui, response, tidy::BUSY);
            return None;
        }
        if has_menu && !is_open {
            tip(ui, response.clone(), texts::MENU);
        }
        has_menu.then_some(response)
    }

    /// La maison, et « Mes schémas » si la place le permet : marquée comme un onglet quand la liste se voit. Vrai si l'on y va.
    fn home(
        &self,
        ui: &mut Ui,
        see: &strip::See<'_>,
        place: Rect,
        (has_word, is_still): (bool, bool),
    ) -> bool {
        let (palette, is_shown) = (see.palette, self.strip.is_home);
        let sense = if is_still {
            Sense::focusable_noninteractive()
        } else {
            Sense::click()
        };
        let response = ui.interact(place, Id::unique(texts::HOME), sense);
        response.widget_info(|| WidgetInfo::selected(Role::Button, !is_still, is_shown, texts::HOME));
        let (fill, ink) = if is_still {
            (Color32::TRANSPARENT, crate::widgets::faint(palette).0)
        } else if is_shown {
            (theme::background(ui.ctx()), palette.ink)
        } else if response.hovered() {
            (palette.active, palette.on_active)
        } else {
            (Color32::TRANSPARENT, palette.second)
        };
        let painter = ui.painter();
        let low = place.bottom() - if is_shown { 0.0 } else { 1.0 };
        painter.rect_filled(place.with_max_y(low), 0, fill);
        let is_marked = is_shown && see.is_active;
        if is_marked {
            painter.rect_filled(place.with_max_y(place.top() + MARK), 0, palette.ink);
        }
        edge(ui, place, palette);
        let middle = place.center().y;
        if has_word {
            let left = place.left() + HOME.0;
            Glyph::House.paint(painter, pos2(left + GLYPH / 2.0, middle), ink);
            let font = if is_marked { strong(TEXT) } else { regular(TEXT) };
            let at = pos2(left + GLYPH + GAP, middle);
            painter.text(at, Align2::LEFT_CENTER, texts::HOME, font, ink);
        } else {
            Glyph::House.paint(painter, place.center() - vec2(0.5, 0.0), ink);
        }
        focus_ring(ui, &response, place.shrink(3.0), palette);
        let leads = !is_shown || self.is_covered;
        let is_clicked = response.clicked() && leads && !is_still;
        if is_still {
            let why = |node: &mut egui::accesskit::Node| node.set_description(tidy::BUSY.to_owned());
            ui.ctx().accesskit_node_builder(response.id, why);
            tip(ui, response, tidy::BUSY);
        } else if leads {
            tip(ui, response, texts::HOME_TIP);
        }
        is_clicked
    }

    /// Ce qui est à Windows à cette image. `has_open` : un menu ou la recherche se ferme d'un clic à côté, donc le vide reste à nous.
    fn leave(&mut self, ui: &Ui, empty: Rect, maximize: Option<Rect>, has_open: bool) {
        self.zones = Zones::default();
        if !self.is_ours {
            return;
        }
        self.zones.maximize = maximize;
        if has_open {
            return;
        }
        self.zones.drag = drag(ui.ctx(), empty);
    }
}

/// Grise ce bouton, si un aperçu attend sa réponse.
fn still<'a>(ui: &Ui, button: Button<'a>, is_still: bool) -> Button<'a> {
    if is_still {
        button.because(ui, tidy::BUSY)
    } else {
        button
    }
}

/// Le filet à droite d'une case.
fn edge(ui: &Ui, place: Rect, palette: &Palette) {
    let edge = Rect::from_min_max(pos2(place.right() - 1.0, place.top()), place.max - vec2(0.0, 1.0));
    ui.painter().rect_filled(edge, 0, palette.outline);
}

/// Avec ses mots, ou non.
fn worded<'a>(name: &'a str, glyph: Glyph, has_word: bool) -> Button<'a> {
    if has_word {
        Button::text(name, Look::Bare).with(glyph)
    } else {
        Button::glyph(name, glyph)
    }
}

fn addresses(has_word: bool) -> Button<'static> {
    worded(texts::ADDRESSES, Glyph::Grid, has_word).tip(texts::ADDRESSES_TIP)
}

/// Le nombre de « Revue », sûr ou non.
fn badge(points: Option<Points>) -> Option<String> {
    points.and_then(|points| words::badge(points.count))
}

fn review(spoken: &str, has_word: bool) -> Button<'_> {
    if has_word {
        Button::text(spoken, Look::Bare).with(Glyph::Shield).shows(REVIEW)
    } else {
        Button::glyph(spoken, Glyph::Shield).tight(true)
    }
}

fn export(has_word: bool) -> Button<'static> {
    worded(texts::EXPORT, Glyph::Out, has_word).tip(texts::EXPORT_LINE)
}

fn present(has_word: bool) -> Button<'static> {
    let line = shortcuts::of(Action::Present);
    let (name, hint) = line.map_or(("", ""), |line| (line.name, line.tip));
    worded(name, Glyph::Play, has_word).tip(hint)
}

/// Les largeurs des boutons du schéma. « Revue » garde la place de son plus grand nombre, même sans aucun : il arrive tout seul, et rien
/// ne bouge.
fn sizes(ui: &Ui) -> Sizes {
    let badge = words::badge(usize::MAX);
    let review = |has_word| review("", has_word).badge(badge.as_deref()).needs(ui).ceil();
    Sizes {
        addresses: addresses(true).needs(ui).ceil(),
        review: (review(true), review(false).max(TOOL)),
        export: export(true).needs(ui).ceil(),
        present: present(true).needs(ui).ceil(),
    }
}

/// La place du champ dans la sienne.
fn field_place(place: Rect) -> Rect {
    let place = place.with_max_x(place.right() - FIELD.3);
    Rect::from_center_size(place.center(), vec2(place.width(), FIELD.2))
}

/// La place de l'état du fichier, la même quel qu'il soit : il change tout seul.
fn saved_width(ui: &Ui) -> f32 {
    let widths = file_texts::SHORT.iter().map(|text| wide(ui, text));
    widths.fold(0.0, f32::max) + 2.0 * AROUND
}

fn wide(ui: &Ui, text: &str) -> f32 {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), regular(SMALL), Color32::PLACEHOLDER);
    galley.size().x.ceil()
}

/// La largeur du menu de kyfTopo : avec son nom, puis avec son signe.
fn brand_width(ui: &Ui, has_button: bool) -> (f32, f32) {
    let painter = ui.painter();
    let name = painter.layout_no_wrap(texts::BRAND.to_owned(), strong(TEXT), Color32::PLACEHOLDER);
    let arrow = if has_button { GAP + CHEVRON } else { 0.0 };
    let name = (2.0 * PAD.0 + name.size().x + arrow).ceil();
    (name, 2.0 * PAD.1 + SIGN + arrow)
}

/// Celle de « Mes schémas » : avec ses mots, puis sans.
fn home_width(ui: &Ui) -> (f32, f32) {
    // Au gras : la barre ne bouge pas quand la liste se montre.
    let painter = ui.painter();
    let name = painter.layout_no_wrap(texts::HOME.to_owned(), strong(TEXT), Color32::PLACEHOLDER);
    ((2.0 * HOME.0 + GLYPH + GAP + name.size().x).ceil(), HOME.1)
}

/// Un bouton de la barre, à sa place.
fn put(ui: &mut Ui, place: Rect, button: Button<'_>, palette: &Palette) -> Response {
    let place = Rect::from_center_size(place.center(), vec2(place.width(), TOOL));
    let mut child = ui.new_child(UiBuilder::new().max_rect(place));
    button.width(place.width()).height(TOOL).show(&mut child, palette)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wanted<'a>(natural: &'a [f32], shown: usize, (has_plan, is_ours): (bool, bool)) -> Wanted<'a> {
        Wanted {
            brand: (103.0, 54.0),
            home: (130.0, 38.0),
            natural,
            shown,
            others: (52.0, 38.0),
            saved: has_plan.then_some(138.0),
            plan: has_plan.then_some(Sizes {
                addresses: 100.0,
                review: (100.0, 58.0),
                export: 98.0,
                present: 102.0,
            }),
            has_gear: !has_plan,
            is_ours,
        }
    }

    /// À toutes les largeurs et pour tout nombre d'onglets : personne n'en couvre un autre, rien ne dépasse, et l'on peut toujours
    /// prendre la fenêtre.
    #[test]
    fn chacun_a_sa_place_et_le_vide_reste() {
        for width in 470..=3440 {
            let width = width as f32;
            for count in 0..=15 {
                for own in [84.0, 150.0, 220.0] {
                    let natural = vec![own; count];
                    for (shown, has_plan, is_ours) in [
                        (0, true, true),
                        (count.saturating_sub(1), true, true),
                        (count / 2, true, false),
                        (0, false, true),
                    ] {
                        let laid = lay(width, &wanted(&natural, shown, (has_plan, is_ours)));
                        let what = format!("{width} px, {count} onglets de {own}, le {shown}e : {laid:?}");
                        let mut all = vec![laid.brand.clone()];
                        all.extend(laid.home.clone());
                        all.extend(laid.tabs.iter().map(|(_, place)| place.clone()));
                        all.extend(laid.others.clone());
                        all.extend(laid.plus.clone());
                        all.extend(laid.saved.clone());
                        all.push(laid.empty.clone());
                        let tools = laid.tools.iter().filter(|(tool, _)| *tool != Tool::Rule);
                        all.extend(tools.map(|(_, place)| place.clone()));
                        all.extend(laid.window.clone().into_iter().flatten());
                        assert!(all.iter().all(|place| place.end - place.start >= 30.0), "{what}");
                        assert!(all.windows(2).all(|pair| pair[0].end <= pair[1].start), "{what}");
                        let last = all.last().unwrap().end;
                        assert!(last <= width && (!is_ours || last == width), "{what}");
                        assert!(laid.empty.end - laid.empty.start >= EMPTY - 0.01, "{what}");
                        assert!(
                            count == 0 || laid.tabs.iter().any(|(rank, _)| *rank == shown),
                            "{what}"
                        );
                        // Un onglet garde de quoi lire et cliquer.
                        let least = own.min(if width < 620.0 { 74.0 } else { CLICKS });
                        let is_wide = |place: &Range<f32>| place.end - place.start >= least - 0.01;
                        assert!(laid.tabs.iter().all(|(_, place)| is_wide(place)), "{what}");
                        assert!(laid.others.is_some() == (laid.tabs.len() < count), "{what}");
                        // « Mes schémas » et « + » ne partent que dans le menu du schéma.
                        let is_most = laid.fold == Fold::Most;
                        assert!(
                            laid.home.is_none() == is_most && laid.plus.is_none() == is_most,
                            "{what}"
                        );
                        assert!(has_plan || !is_most, "{what}");
                    }
                }
            }
        }
    }

    /// La barre ne se plie que dans l'ordre de la planche, et jamais moins dans une fenêtre plus étroite.
    #[test]
    fn la_barre_se_plie_dans_l_ordre() {
        let natural = [145.0];
        let mut before = Fold::Nothing;
        for width in (470..=1600).rev() {
            let laid = lay(width as f32, &wanted(&natural, 0, (true, true)));
            assert!(laid.fold >= before, "{width} : {laid:?}");
            before = laid.fold;
        }
        assert_eq!(before, Fold::Most);
        // Le champ se serre avant de devenir une loupe.
        let field = |width: f32| {
            let laid = lay(width, &wanted(&natural, 0, (true, true)));
            let own = laid.tools.iter().find(|(tool, _)| *tool == Tool::Field);
            own.map(|(_, place)| place.end - place.start - FIELD.3)
        };
        assert_eq!(field(1600.0), Some(FIELD.0));
        let narrowest = (470..=1600).rev().filter_map(|width| field(width as f32));
        let narrowest = narrowest.fold(f32::INFINITY, f32::min);
        assert!((FIELD.1..FIELD.1 + 2.0).contains(&narrowest), "{narrowest}");
    }
}
