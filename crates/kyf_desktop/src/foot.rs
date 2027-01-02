//! Le pied de page (planche 2U) : les pages, puis la façon de regarder celle que l'on voit. À gauche, les pages en onglets, « + » et une
//! phrase ; à droite, Réorganiser, la vue, Voisinage, la légende, l'affichage et le zoom.

use crate::arrange;
use crate::band::{pill, pill_width};
use crate::bar::{Ask, FOOTER, drop_down, entry, tool};
use crate::display;
use crate::pages::{Pages, Tab};
use crate::steady::Steady;
use crate::theme::{Palette, SMALL, regular};
use crate::views;
use crate::widgets::{Button, GLYPH, Glyph, Look, bound, bound_to, written};
use eframe::egui::{
    self, Color32, Id, Rect, Response, Sense, Ui, UiBuilder, Vec2, WidgetInfo, accesskit::Role, pos2, vec2,
};
use kyf_app::arrange::NAME as ARRANGE;
use kyf_app::bar_texts as texts;
use kyf_app::details::READ_ONLY;
use kyf_app::display::NAME as DISPLAY;
use kyf_app::following::{self, Passing, beside, texts as view_texts};
use kyf_app::legend::NAME as LEGEND;
use kyf_app::model::MAX_PAGES;
use kyf_app::page_texts;
use kyf_app::session::Session;
use kyf_app::shortcuts::{self, Action};
use kyf_app::tidy;
use std::ops::Range;

/// Hauteur d'un bouton, sa largeur sans mot, et la taille de son texte.
const TOUCH: (f32, f32) = (26.0, 28.0);
const TEXT: f32 = 13.0;
/// Aux deux bouts.
const SIDE: f32 = 4.0;
/// La place d'un filet.
const RULE: f32 = 9.0;
/// Entre deux onglets, et autour de la phrase.
const GAP: f32 = 2.0;
const AROUND: f32 = 12.0;
/// La place du pourcentage : la sienne ne change pas quand il change.
const PERCENT: f32 = 50.0;
/// Le nom d'un VLAN suivi, au plus. En dessous du second, seule sa pastille reste.
const NAME: (f32, f32) = (130.0, 24.0);
/// Entre la pastille et le nom.
const AFTER: f32 = 6.0;

/// « Voisinage » : ce qu'il faut en savoir ici.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Near {
    /// Il est enfoncé.
    pub is_on: bool,
    /// Pourquoi il ne sert pas. Jamais s'il est enfoncé.
    pub why: Option<String>,
    /// Ce qu'il dit dans le pied : « SW-Etage2 et 3 voisins, sur 13 ». Il passe devant le VLAN suivi.
    pub said: Option<String>,
}

/// Ce que montre le pied.
pub struct See<'a> {
    /// Le schéma ouvert.
    pub session: &'a Session,
    /// Le grossissement du plan.
    pub zoom: f64,
    /// La légende se montre.
    pub legend: bool,
    /// « Voisinage ».
    pub near: &'a Near,
    /// Un aperçu attend sa réponse : seul le zoom répond.
    pub is_still: bool,
}

/// Ce que le pied a plié, faute de place. Chacun garde ce que les précédents ont plié.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
enum Fold {
    /// Rien.
    #[default]
    Nothing,
    /// Réorganiser et Affichage n'ont que leur dessin.
    Words,
    /// La phrase n'est pas là, Voisinage et Légende n'ont que leur dessin, et la page que l'on regarde est seule.
    Said,
    /// Légende, « Nouvelle page » et les flèches du VLAN sont dans les menus. Le pourcentage ouvre le sien.
    Most,
}

/// Une part du pied.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    /// Un onglet, par son rang parmi ceux qui se montrent.
    Page(usize),
    New,
    Said,
    Arrange,
    Rule,
    View,
    Previous,
    Next,
    Leave,
    Near,
    Legend,
    Display,
    Out,
    Percent,
    In,
    Fit,
}

/// Ses largeurs, tenues tant que la souris est dessus : un nom de page, un VLAN ou un nombre de câbles qui change n'y déplace rien.
#[derive(Default)]
pub struct Widths(Steady<Shape, Wanted>);

/// Ce qui leur fait place à neuf.
#[derive(PartialEq)]
struct Shape {
    pages: usize,
    adds: bool,
    follows: bool,
    /// La largeur du pied, et la finesse de l'écran.
    size: (f32, f32),
}

/// Les largeurs de chacun : avec ses mots, puis sans.
#[derive(Clone)]
struct Wanted {
    /// La page que l'on regarde : son onglet a une flèche.
    page: usize,
    /// Les onglets, tous.
    pages: Vec<f32>,
    /// Celui que l'on regarde, seul : sa largeur, et la plus petite.
    alone: (f32, f32),
    /// Une page de plus se demande.
    adds: bool,
    said: Option<f32>,
    arrange: (f32, f32),
    /// Celle du bouton de la vue, et la plus petite.
    view: (f32, f32),
    follows: bool,
    near: f32,
    legend: f32,
    display: (f32, f32),
}

/// Le pied, rangé.
#[derive(Debug, Default)]
struct Laid {
    fold: Fold,
    /// Toutes les pages se voient.
    has_all: bool,
    parts: Vec<(Part, Range<f32>)>,
}

impl Wanted {
    /// Les parts de gauche et de droite, et leur largeur.
    fn parts(&self, fold: Fold, has_all: bool) -> [Vec<(Part, f32)>; 2] {
        let mut left = Vec::new();
        if has_all {
            let pages = self.pages.iter().enumerate();
            left.extend(pages.map(|(rank, width)| (Part::Page(rank), width + GAP)));
        } else {
            left.push((Part::Page(0), self.alone.0 + GAP));
        }
        left.extend((self.adds && fold < Fold::Most).then_some((Part::New, TOUCH.1)));
        let said = self.said.filter(|_| fold < Fold::Said);
        left.extend(said.map(|said| (Part::Said, said + 2.0 * AROUND)));
        let word = |(whole, short): (f32, f32), until| if fold < until { whole } else { short };
        let mut right = vec![
            (Part::Arrange, word(self.arrange, Fold::Words)),
            (Part::Rule, RULE),
            (Part::View, self.view.0),
        ];
        if self.follows {
            if fold < Fold::Most {
                right.extend([(Part::Previous, TOUCH.1), (Part::Next, TOUCH.1)]);
            }
            right.push((Part::Leave, TOUCH.1));
        }
        right.push((Part::Near, word((self.near, TOUCH.1), Fold::Said)));
        if fold < Fold::Most {
            right.push((Part::Legend, word((self.legend, TOUCH.1), Fold::Said)));
        }
        right.extend([
            (Part::Display, word(self.display, Fold::Words)),
            (Part::Rule, RULE),
        ]);
        if fold < Fold::Most {
            right.extend([
                (Part::Out, TOUCH.1),
                (Part::Percent, PERCENT),
                (Part::In, TOUCH.1),
            ]);
        } else {
            right.push((Part::Percent, PERCENT));
        }
        right.push((Part::Fit, TOUCH.1));
        [left, right]
    }
}

/// Donne sa place à chacun, d'après les vraies largeurs. Trop de pages ne font pas perdre leurs mots aux autres : elles passent d'abord dans
/// leur liste.
///
/// `near_said` : la largeur de la phrase de « Voisinage », qui passe devant. Elle ne plie rien : allumer ne déplace pas son bouton, et un
/// second clic l'éteint.
fn lay(width: f32, wanted: &Wanted, near_said: Option<f32>) -> Laid {
    let room = width - 2.0 * SIDE;
    let sum = |parts: &[Vec<(Part, f32)>; 2]| -> f32 { parts.iter().flatten().map(|(_, width)| width).sum() };
    let steps = [
        (Fold::Nothing, true),
        (Fold::Words, true),
        (Fold::Nothing, false),
        (Fold::Said, false),
        (Fold::Most, false),
    ];
    let mut steps = steps
        .into_iter()
        .filter(|(fold, _)| *fold != Fold::Said || width >= crate::bar::MEDIUM);
    let found = steps.find(|(fold, has_all)| sum(&wanted.parts(*fold, *has_all)) <= room);
    let (fold, has_all) = found.unwrap_or((Fold::Most, false));
    let mut parts = wanted.parts(fold, has_all);
    // Le nom de la page cède d'abord, puis celui du VLAN.
    let mut over = (sum(&parts) - room).max(0.0);
    for (part, (whole, least)) in [(Part::Page(0), wanted.alone), (Part::View, wanted.view)] {
        let own = parts.iter_mut().flatten().find(|(own, _)| *own == part);
        if let Some((_, width)) = own.filter(|_| over > 0.0) {
            let cut = over.min(whole - least);
            *width -= cut;
            over -= cut;
        }
    }
    // Trop court pour se lire, le nom du VLAN laisse sa place à celui de la page.
    let mut all_parts = parts.iter_mut().flatten();
    let page = all_parts.find(|(part, _)| *part == Part::Page(0));
    let view = all_parts.find(|(part, _)| *part == Part::View);
    if let Some(((_, page), (_, view))) = page.zip(view) {
        let left = *view - wanted.view.1;
        if wanted.follows && left < NAME.1 && *view < wanted.view.0 {
            *view = wanted.view.1;
            *page += left.min(wanted.alone.0 - *page).max(0.0);
        }
    }
    let [mut left, right] = parts;
    if let Some(said) = near_said {
        left.retain(|(part, _)| *part != Part::Said);
        let said = said + 2.0 * AROUND;
        let free = room - left.iter().chain(&right).map(|(_, width)| width).sum::<f32>();
        left.extend((said <= free).then_some((Part::Said, said)));
    }
    let mut all = Vec::new();
    let mut at = SIDE;
    for (part, width) in left {
        let gap = if matches!(part, Part::Page(_)) { GAP } else { 0.0 };
        all.push((part, at..at + width - gap));
        at += width;
    }
    at = width - SIDE - right.iter().map(|(_, width)| width).sum::<f32>();
    for (part, width) in right {
        all.push((part, at..at + width));
        at += width;
    }
    Laid {
        fold,
        has_all,
        parts: all,
    }
}

/// Pose le pied en bas de la fenêtre. Rend ce qu'il demande.
pub fn show(ui: &Ui, palette: &Palette, pages: &mut Pages, widths: &mut Widths, see: &See<'_>) -> Vec<Ask> {
    let session = see.session;
    let passing = session.following();
    // Sa largeur, même si « Voisinage » passe devant : rien ne bouge quand il s'allume.
    let followed = passing.map(|own| {
        let sign = if own.is_uneven() { GLYPH + AFTER } else { 0.0 };
        (sentence(own), sign)
    });
    let breadth = |(said, sign): &(String, f32)| sign + wide(ui, said, SMALL);
    let near_said = see.near.said.clone().map(|said| (said, 0.0));
    let count = session.document().page_count();
    let all: Vec<Tab> = (0..count)
        .map(|page| Tab::new(ui, session, page, false))
        .collect();
    let alone = Tab::new(ui, session, session.page(), count > 1);
    let view = View::new(ui, passing);
    let legend = button(LEGEND);
    let [whole, short] = [true, false].map(|has_word| {
        let [arrange, display] = [(ARRANGE, Glyph::Arrange), (DISPLAY, Glyph::Eye)];
        (
            menu(arrange, has_word).needs(ui),
            menu(display, has_word).needs(ui),
        )
    });
    let wanted = Wanted {
        page: session.page(),
        pages: all.iter().map(|tab| tab.widths().0).collect(),
        alone: alone.widths(),
        adds: session.changes(),
        said: followed.as_ref().map(breadth),
        arrange: (whole.0, short.0),
        view: view.widths(),
        follows: passing.is_some(),
        near: near(true).needs(ui),
        legend: legend.needs(ui),
        display: (whole.1, short.1),
    };
    let row = ui.max_rect().with_min_y(ui.max_rect().bottom() - FOOTER);
    let shape = Shape {
        pages: count,
        adds: wanted.adds,
        follows: wanted.follows,
        size: (row.width(), ui.pixels_per_point()),
    };
    let own = widths.0.keep(ui.ctx(), row, shape, wanted.clone());
    if own.page != wanted.page {
        // Aller à une autre page ne change que les onglets.
        (own.page, own.pages, own.alone) = (wanted.page, wanted.pages, wanted.alone);
    }
    let laid = lay(row.width(), own, near_said.as_ref().map(breadth));
    pages.adds = laid.fold == Fold::Most;
    let said = near_said.or(followed);
    let place = |own: &Range<f32>| {
        let center = row.top() + 0.5 + FOOTER / 2.0;
        let y = center - TOUCH.0 / 2.0..=center + TOUCH.0 / 2.0;
        Rect::from_x_y_ranges(row.left() + own.start..=row.left() + own.end, y)
    };
    let mut asks = Vec::new();
    egui::Area::new(Id::unique(texts::FOOTER))
        .accessible_name(texts::FOOTER)
        .role(Role::ContentInfo)
        .fixed_pos(row.min)
        .fade_in(false)
        .show(ui.ctx(), |ui| {
            ui.allocate_exact_size(row.size(), Sense::CLICK);
            ui.painter().rect_filled(row, 0, palette.surface);
            let line = row.with_max_y(row.top() + 1.0);
            ui.painter().rect_filled(line, 0, palette.outline);
            let shown = if laid.has_all { all } else { vec![alone] };
            let places = laid.parts.iter().filter_map(|(part, own)| match part {
                Part::Page(_) => Some(place(own)),
                _ => None,
            });
            let tabs: Vec<(Tab, Rect)> = shown.into_iter().zip(places).collect();
            let builder = UiBuilder::new()
                .max_rect(row)
                .scope_id(Id::unique("Onglets des pages"))
                .accessibility_role(Role::TabList)
                .accessibility_label(page_texts::NAME);
            let mut list = ui.new_child(builder);
            asks.extend(pages.show_tabs(&mut list, palette, session, &tabs, see.is_still));
            let held = tabs.iter().map(|(_, place)| *place).reduce(Rect::union);
            bound_to(&list, held.unwrap_or(Rect::from_min_size(row.min, Vec2::ZERO)));
            let mut foot = Foot {
                palette,
                see,
                passing,
                fold: laid.fold,
                is_told: laid.parts.iter().any(|(part, _)| *part == Part::Said),
                asks: &mut asks,
            };
            for (part, own) in &laid.parts {
                match part {
                    Part::Page(_) => {}
                    Part::Said => {
                        let Some((text, sign)) = &said else { continue };
                        let place = place(own);
                        let label = ui.interact(place, Id::unique("Phrase du pied"), Sense::hover());
                        label.widget_info(|| WidgetInfo::labeled(Role::Label, true, text));
                        let mut at = place.min + vec2(AROUND, 0.0);
                        if *sign > 0.0 {
                            let middle = pos2(at.x + GLYPH / 2.0, place.center().y);
                            Glyph::Warning.paint_in(ui.painter(), middle, 14.0, palette.ink);
                            at.x += *sign;
                        }
                        // Plus longue que sa place tenue, elle prend le vide qui la suit.
                        let after = laid.parts.iter().find(|(part, _)| *part == Part::Arrange);
                        let end = after.map_or(place.right(), |(_, own)| row.left() + own.start);
                        let room = vec2(end - at.x, place.height());
                        written(ui, text, regular(SMALL), palette.second, at, room);
                    }
                    Part::Rule => {
                        let line = Rect::from_center_size(place(own).center(), vec2(1.0, 18.0));
                        ui.painter().rect_filled(line, 0, palette.rule);
                    }
                    Part::View => foot.view(ui, &view, place(own)),
                    _ => foot.part(ui, *part, place(own)),
                }
            }
            bound(ui);
        });
    asks
}

/// « 4 câbles », ou « 4 câbles, 1 d'un seul côté ».
fn sentence(own: &Passing) -> String {
    if own.is_uneven() || own.vlan.cables == 0 {
        own.summary(false)
    } else {
        following::cables(own.vlan.cables)
    }
}

/// Le pied, pendant qu'il se pose.
struct Foot<'a, 'b> {
    palette: &'a Palette,
    see: &'a See<'a>,
    passing: Option<&'a Passing>,
    fold: Fold,
    /// La phrase se montre.
    is_told: bool,
    asks: &'b mut Vec<Ask>,
}

impl Foot<'_, '_> {
    /// Un bouton à sa place, grisé si un aperçu attend sa réponse.
    fn put(&self, ui: &mut Ui, place: Rect, button: Button<'_>) -> Response {
        let button = if self.see.is_still {
            button.because(ui, tidy::BUSY)
        } else {
            button
        };
        put(ui, place, button, self.palette)
    }

    fn part(&mut self, ui: &mut Ui, part: Part, place: Rect) {
        let (palette, session) = (self.palette, self.see.session);
        let has_word = |until| self.fold < until;
        match part {
            Part::New => {
                let is_full = session.document().page_count() >= MAX_PAGES;
                let button = Button::glyph(page_texts::NEW, Glyph::Plus);
                let button = if is_full {
                    button.because(ui, page_texts::FULL)
                } else {
                    button
                };
                if self.put(ui, place, button).clicked() && !is_full {
                    self.asks.push(Ask::NewPage);
                }
            }
            Part::Arrange => {
                let button = menu((ARRANGE, Glyph::Arrange), has_word(Fold::Words));
                let is_open = arrange::is_open(ui.ctx());
                let button = button.lit(is_open).expands(is_open);
                if !session.changes() {
                    self.put(ui, place, button.because(ui, READ_ONLY));
                    return;
                }
                let response = self.put(ui, place, button);
                self.asks.extend(arrange::menu(&response, palette, session));
            }
            Part::Previous | Part::Next => {
                let Some(own) = self.passing else { return };
                let is_back = part == Part::Previous;
                let (name, glyph) = if is_back {
                    (view_texts::PREVIOUS, Glyph::Back)
                } else {
                    (view_texts::NEXT, Glyph::Next)
                };
                let known = views::known(ui.ctx(), session);
                let other = beside(&known, own.vlan.number, is_back);
                let button = Button::glyph(name, glyph);
                let button = if other.is_some() {
                    button
                } else {
                    button.because(ui, view_texts::ALONE)
                };
                if self.put(ui, place, button).clicked() && other.is_some() {
                    self.asks.push(Ask::Follow(other));
                }
            }
            Part::Leave => {
                let button = Button::glyph(view_texts::LEAVE, Glyph::Close);
                if self.put(ui, place, button).clicked() {
                    self.asks.push(Ask::Follow(None));
                }
            }
            Part::Near => {
                let own = self.see.near;
                let button = near(has_word(Fold::Said)).held(own.is_on);
                // Sans la place de la phrase, sa bulle la dit.
                let said = own.said.as_deref().filter(|_| !self.is_told);
                let button = match said {
                    Some(said) => button.tip(said),
                    None => button,
                };
                let why = own.why.as_deref().filter(|_| !own.is_on);
                let button = match why {
                    Some(why) => button.because(ui, why),
                    None => button,
                };
                if self.put(ui, place, button).clicked() && why.is_none() {
                    self.asks.push(Ask::Near);
                }
            }
            Part::Legend => {
                let hint = shortcuts::of(Action::Legend).map_or("", |line| line.tip);
                let button = if has_word(Fold::Said) {
                    button(LEGEND)
                } else {
                    Button::glyph(LEGEND, Glyph::List)
                };
                let button = button.tip(hint).held(self.see.legend);
                if self.put(ui, place, button).clicked() {
                    self.asks.push(Ask::Legend(!self.see.legend));
                }
            }
            Part::Display => {
                let button = menu((DISPLAY, Glyph::Eye), has_word(Fold::Words));
                let is_open = display::is_open(ui.ctx());
                let response = self.put(ui, place, button.lit(is_open).expands(is_open));
                let legend = (self.fold == Fold::Most).then_some(self.see.legend);
                if !self.see.is_still {
                    self.asks
                        .extend(display::menu(&response, palette, session, legend));
                }
            }
            Part::Out => self.zoom(ui, place, Action::ZoomOut, Glyph::Minus),
            Part::In => self.zoom(ui, place, Action::ZoomIn, Glyph::Plus),
            Part::Fit => self.zoom(ui, place, Action::Fit, Glyph::Fit),
            Part::Percent => {
                let opens = self.fold == Fold::Most;
                let percent = format!("{:.0}\u{a0}%", self.see.zoom * 100.0);
                let spoken = texts::spoken_zoom(&percent, opens);
                let hint = if opens {
                    texts::ZOOM
                } else {
                    shortcuts::of(Action::ZoomReset).map_or("", |line| line.tip)
                };
                let button = button(&spoken).shows(&percent).tight(true).tip(hint);
                let response = put(ui, place, button, palette);
                if opens {
                    drop_down(&response, palette, texts::ZOOM, |ui| {
                        for action in [Action::ZoomIn, Action::ZoomOut, Action::ZoomReset] {
                            entry(ui, palette, action, self.asks);
                        }
                    });
                } else if response.clicked() {
                    self.asks.push(Ask::Do(Action::ZoomReset));
                }
            }
            Part::Page(_) | Part::Said | Part::Rule | Part::View => {}
        }
    }

    /// Le zoom répond toujours, même pendant un aperçu.
    fn zoom(&mut self, ui: &mut Ui, place: Rect, action: Action, glyph: Glyph) {
        if put(ui, place, tool(action, glyph), self.palette).clicked() {
            self.asks.push(Ask::Do(action));
        }
    }

    /// « Physique », ou la pastille et le nom du VLAN suivi.
    fn view(&mut self, ui: &mut Ui, view: &View, place: Rect) {
        let is_open = views::is_open(ui.ctx());
        let room = place.width() - view.around;
        let (shown, most) = if self.passing.is_some() && room < NAME.1 {
            ("", 0.0)
        } else {
            (&*view.name, room.max(0.0))
        };
        let button = button(&view.spoken)
            .shows(shown)
            .most(most)
            .indent(view.pill)
            .opens_list()
            .lit(is_open || self.passing.is_some())
            .expands(is_open)
            .tip(&view.tip);
        let response = self.put(ui, place, button);
        if let Some(own) = self.passing {
            pill(
                ui,
                self.palette,
                pos2(place.left() + PAD, place.center().y),
                &own.vlan,
            );
        }
        if !self.see.is_still {
            let steps = self.fold == Fold::Most;
            self.asks
                .extend(views::menu(&response, self.palette, self.see.session, steps));
        }
    }
}

/// Le bouton de la vue, mis en page.
struct View {
    name: String,
    spoken: String,
    tip: String,
    /// La place de la pastille, avec ce qui la suit.
    pill: f32,
    /// Ce que le bouton prend en plus de son nom.
    around: f32,
    text: f32,
}

/// La marge d'un bouton serré : voir [`Button::tight`].
const PAD: f32 = 10.0;

impl View {
    fn new(ui: &Ui, passing: Option<&Passing>) -> Self {
        let name = passing.map_or(view_texts::PHYSICAL, |own| own.vlan.shown_name());
        let pill = passing.map_or(0.0, |own| pill_width(ui, &own.vlan) + AFTER);
        Self {
            spoken: view_texts::spoken(passing),
            tip: passing.map_or_else(|| view_texts::VIEW.to_owned(), Passing::tip),
            // Son contenu : la pastille, le nom, et la flèche.
            around: 2.0 * PAD + pill + AFTER + crate::widgets::CHEVRON,
            pill,
            text: wide(ui, name, TEXT),
            name: name.to_owned(),
        }
    }

    fn widths(&self) -> (f32, f32) {
        let whole = self.around + self.text.min(NAME.0);
        let least = if self.pill > 0.0 { self.around } else { whole };
        (whole, least)
    }
}

fn wide(ui: &Ui, text: &str, size: f32) -> f32 {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), regular(size), Color32::PLACEHOLDER);
    galley.size().x.ceil() + 1.0
}

/// Un bouton du pied, avec ses mots.
fn button(name: &str) -> Button<'_> {
    Button::text(name, Look::Bare).size(TEXT).height(TOUCH.0)
}

/// Un bouton qui ouvre un menu : son dessin, et son mot si la place le permet.
fn menu((name, glyph): (&'static str, Glyph), has_word: bool) -> Button<'static> {
    let own = if has_word {
        button(name).with(glyph)
    } else {
        Button::glyph(name, glyph).tight(true).height(TOUCH.0)
    };
    own.opens_list()
}

/// « Voisinage ».
fn near(has_word: bool) -> Button<'static> {
    let line = shortcuts::of(Action::Neighbours);
    let (name, hint) = line.map_or(("", ""), |line| (line.name, line.tip));
    let own = if has_word {
        button(name)
    } else {
        Button::glyph(name, Glyph::Network).height(TOUCH.0)
    };
    own.tip(hint)
}

/// Un bouton du pied, à sa place.
fn put(ui: &mut Ui, place: Rect, button: Button<'_>, palette: &Palette) -> Response {
    let mut child = ui.new_child(UiBuilder::new().max_rect(place));
    button
        .width(place.width())
        .height(TOUCH.0)
        .show(&mut child, palette)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wanted(pages: usize, follows: bool) -> Wanted {
        Wanted {
            page: 0,
            pages: vec![110.0; pages],
            alone: (150.0, 105.0),
            adds: true,
            said: follows.then_some(70.0),
            arrange: (132.0, 48.0),
            view: if follows { (210.0, 82.0) } else { (94.0, 94.0) },
            follows,
            near: 86.0,
            legend: 76.0,
            display: (122.0, 48.0),
        }
    }

    /// À toutes les largeurs : personne n'en couvre un autre, rien ne dépasse, « Tout voir » est au coin, et chaque action a sa place.
    #[test]
    fn chacun_a_sa_place_a_toutes_les_largeurs() {
        for width in 470..=3440 {
            for pages in [1, 2, 4, 30] {
                for (follows, is_near) in [(false, false), (false, true), (true, false), (true, true)] {
                    let laid = lay(width as f32, &wanted(pages, follows), is_near.then_some(190.0));
                    let what = format!("{width} px, {pages} pages, VLAN {follows} : {laid:?}");
                    let all = &laid.parts;
                    assert!(all.iter().all(|(_, own)| own.end - own.start >= RULE), "{what}");
                    assert!(
                        all.windows(2).all(|pair| pair[0].1.end <= pair[1].1.start + 0.01),
                        "{what}"
                    );
                    // « Voisinage » ne bouge pas quand il s'allume.
                    let near = |is_near: bool| {
                        let laid = lay(width as f32, &wanted(pages, follows), is_near.then_some(190.0));
                        laid.parts.into_iter().find(|(part, _)| *part == Part::Near)
                    };
                    assert_eq!(near(false), near(true), "{what}");
                    let (last, place) = all.last().unwrap();
                    assert_eq!((*last, place.end), (Part::Fit, width as f32 - SIDE), "{what}");
                    let has = |part| all.iter().any(|(own, _)| *own == part);
                    for part in [
                        Part::Arrange,
                        Part::View,
                        Part::Near,
                        Part::Display,
                        Part::Percent,
                    ] {
                        assert!(has(part), "{part:?}, {what}");
                    }
                    assert_eq!(has(Part::Leave), follows, "{what}");
                    let is_most = laid.fold == Fold::Most;
                    for part in [Part::New, Part::Legend, Part::Out, Part::In] {
                        assert_eq!(has(part), !is_most, "{part:?}, {what}");
                    }
                    assert_eq!(has(Part::Next), follows && !is_most, "{what}");
                    assert!(is_most || width >= 620, "{what}");
                    let shown = all.iter().filter(|(part, _)| matches!(part, Part::Page(_)));
                    assert_eq!(shown.count(), if laid.has_all { pages } else { 1 }, "{what}");
                }
            }
        }
    }
}
