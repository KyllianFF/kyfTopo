//! La barre de titre (planche 1H) : l'accueil, les onglets, la loupe, « ··· », et les boutons de la fenêtre, sur une seule rangée.
//!
//! La place vide au milieu est à Windows : il y déplace la fenêtre et y ouvre son menu. [`Zones`] la lui donne ; `native` la transmet. Le fond,
//! le signe et les boutons de la fenêtre sont dans `kyf_ui::title`.

use crate::bar::drop_down;
use crate::strip::{self, Drawn, HEIGHT, MARK, Others, Strip, arrange, cell};
use crate::theme::{self, Palette, TEXT, regular, strong};
use crate::widgets::{Button, Glyph, bound, focus_ring, tip};
use eframe::egui::{
    self, Align2, Color32, Context, Event, Id, Key, Modifiers, Popup, Rect, Response, Sense, Ui, UiBuilder,
    WidgetInfo, accesskit::Role, pos2, vec2,
};
use kyf_app::home_texts;
use kyf_app::shortcuts::{self, Action};
use kyf_ui::title::{CONTROL, Control, controls, drag, ground, sign};
pub use kyf_ui::title::{Hover, Zones, nodes};
use std::ops::Range;

/// En dessous de cette largeur, l'accueil n'a que son signe, et l'onglet que l'on regarde reste seul.
const ALONE: f32 = 620.0;
/// Ce qui reste toujours vide, pour prendre la fenêtre.
const EMPTY: f32 = 48.0;
/// Marges de l'accueil, côté de son signe, et l'écart avec son nom.
const PAD: (f32, f32) = (11.0, 12.0);
const SIGN: f32 = 18.0;
const GAP: f32 = 8.0;
/// Place du bouton « + ».
const PLUS: f32 = 36.0;
/// La loupe et « ··· », l'écart entre les deux, et celui qui suit.
const TOOL: (f32, f32) = (32.0, 30.0);
const BETWEEN: f32 = 1.0;
const AFTER: f32 = 4.0;
/// Le nom de l'accueil, puis de « ··· ».
const HOME: &str = "Accueil";
const MORE: &str = "Autres commandes";

/// Ce que la barre demande.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ask {
    /// Aller à l'accueil.
    Home,
    /// Ouvrir la recherche, ou la fermer.
    Find,
    /// Ouvrir les paramètres.
    Settings,
    /// Ce que demandent les onglets.
    Tab(strip::Ask),
}

/// Ce que montre la barre.
pub struct See<'a, 'm> {
    /// Les onglets, et ce qui vaut pour toute la barre.
    pub strip: strip::See<'a>,
    /// La recherche est ouverte. `None` : pas de loupe ici.
    pub finds: Option<bool>,
    /// La roue des paramètres prend la place de la loupe.
    pub has_gear: bool,
    /// Les lignes de « ··· ». `None` : pas ce bouton.
    pub menu: Option<&'m mut dyn FnMut(&mut Ui)>,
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
    /// Où est la loupe : la recherche s'ouvre dessous.
    loupe: Option<Rect>,
    /// Le bouton « ··· » : un menu qui n'a pas la place du sien en part.
    more: Option<Id>,
    /// Alt+Espace demande le menu de la fenêtre.
    wants_menu: bool,
    /// Le clavier va à « ··· ».
    pub enters_more: bool,
    /// Une page couvre l'accueil : son bouton y ramène, même s'il est marqué.
    pub is_covered: bool,
}

/// Ce que la disposition a besoin de savoir.
struct Wanted<'a> {
    /// Largeur de l'accueil.
    home: f32,
    /// Celle que voudrait chaque onglet, et le rang de celui que l'on regarde.
    natural: &'a [f32],
    shown: usize,
    /// Largeur du bouton de la liste des autres, au plus.
    others: f32,
    has_loupe: bool,
    has_more: bool,
    is_ours: bool,
}

/// La place de chacun, en points depuis le bord gauche.
#[derive(Debug, Default, PartialEq)]
struct Laid {
    home: Range<f32>,
    /// Les onglets qui se voient, par leur rang.
    tabs: Vec<(usize, Range<f32>)>,
    /// La liste des autres.
    others: Option<Range<f32>>,
    plus: Option<Range<f32>>,
    empty: Range<f32>,
    loupe: Option<Range<f32>>,
    more: Option<Range<f32>>,
    /// Réduire, Agrandir, Fermer.
    window: Option<[Range<f32>; 3]>,
}

/// Donne sa place à chacun. Les boutons et le vide ne cèdent rien : ce sont les onglets qui rétrécissent, puis passent dans la liste.
fn lay(width: f32, wanted: &Wanted<'_>) -> Laid {
    let is_narrow = width < ALONE;
    let mut right = width;
    let window = wanted.is_ours.then(|| {
        right -= 3.0 * CONTROL;
        [0.0, 1.0, 2.0].map(|rank| right + rank * CONTROL..right + (rank + 1.0) * CONTROL)
    });
    right -= AFTER;
    let mut tool = |is_there: bool| {
        is_there.then(|| {
            let place = right - TOOL.0..right;
            right = place.start - BETWEEN;
            place
        })
    };
    let more = tool(wanted.has_more);
    let loupe = tool(wanted.has_loupe);
    // En étroit, « Nouveau schéma » est dans la liste des autres.
    let has_plus = !is_narrow || wanted.natural.len() < 2;
    let mut left = wanted.home;
    let room = right - EMPTY - left - if has_plus { PLUS } else { 0.0 };
    let mut next = |width: f32| {
        let place = left..left + width;
        left += width;
        place
    };
    let tabs = arrange(wanted.natural, wanted.shown, room, wanted.others, is_narrow);
    let tabs: Vec<_> = tabs
        .into_iter()
        .map(|(rank, width)| (rank, next(width)))
        .collect();
    let others = (tabs.len() < wanted.natural.len()).then(|| next(wanted.others));
    let plus = has_plus.then(|| next(PLUS));
    Laid {
        home: 0.0..wanted.home,
        tabs,
        others,
        plus,
        empty: left..right,
        loupe,
        more,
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
        (self.zones, self.loupe, self.more) = (Zones::default(), None, None);
        // Alt+Espace ne s'ouvre pas ici, ni à retardement en sortant.
        self.wants_menu = false;
    }

    /// Vrai une fois si l'on vient de demander le menu de la fenêtre.
    pub fn take_menu(&mut self) -> bool {
        std::mem::take(&mut self.wants_menu)
    }

    /// Où est la loupe, s'il y en a une.
    pub fn loupe(&self) -> Option<Rect> {
        self.loupe
    }

    /// Le bouton « ··· », s'il se voit.
    pub fn more(&self, ctx: &Context) -> Option<Response> {
        ctx.read_response(self.more?)
    }

    /// Pose la barre en haut de la fenêtre. `asks` : une question est posée, et seuls les boutons de la fenêtre répondent.
    pub fn show(&mut self, ui: &Ui, see: See<'_, '_>, asks: bool) -> Vec<Ask> {
        let See {
            strip,
            finds,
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
        let ranked = tabs.all().iter().enumerate();
        let drawn: Vec<Drawn> = ranked
            .map(|(rank, tab)| {
                let is_shown = Some(rank) == shown && !self.strip.is_home;
                Drawn::new(ui, tab, is_shown, strip.now)
            })
            .collect();
        let shown = shown.unwrap_or(0);
        let natural: Vec<f32> = drawn.iter().map(|tab| tab.natural).collect();
        let rest = drawn.iter().enumerate().filter(|(rank, _)| *rank != shown);
        let others = Others::new(rest.map(|(_, tab)| tab).collect(), false).width(ui);

        let all = ui.max_rect().with_max_y(ui.max_rect().top() + HEIGHT);
        let is_narrow = all.width() < ALONE;
        let laid = lay(
            all.width(),
            &Wanted {
                home: home_width(ui, is_narrow),
                natural: &natural,
                shown,
                others,
                has_loupe: finds.is_some() || has_gear,
                has_more: menu.is_some(),
                is_ours: self.is_ours,
            },
        );
        let place = |own: &Range<f32>| {
            Rect::from_x_y_ranges(all.left() + own.start..=all.left() + own.end, all.y_range())
        };
        let window = laid.window.as_ref().map(|all| all.each_ref().map(place));
        let gear = laid.loupe.as_ref().filter(|_| finds.is_none()).map(place);
        self.loupe = laid.loupe.as_ref().filter(|_| finds.is_some()).map(place);

        let (mut said, mut pressed) = (Vec::new(), Vec::new());
        let row = all.with_max_x(window.map_or(all.right(), |[first, ..]| first.left()));
        egui::Area::new(Id::unique("Barre de titre"))
            .accessible_name("Barre de titre")
            .role(Role::Group)
            .fixed_pos(row.min)
            .fade_in(false)
            .show(ui.ctx(), |ui| {
                ui.allocate_exact_size(row.size(), Sense::CLICK);
                ground(ui.painter(), row, palette);
                if self.home(ui, &strip, place(&laid.home), is_narrow) {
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
                bound(&list);
                if let Some(own) = &laid.others {
                    let hidden = drawn.iter().enumerate();
                    let hidden = hidden.filter(|(rank, _)| !laid.tabs.iter().any(|(laid, _)| laid == rank));
                    let hidden = hidden.map(|(_, tab)| tab).collect();
                    Others::new(hidden, laid.plus.is_none()).show(ui, &strip, place(own), &mut pressed);
                }
                if let Some(own) = &laid.plus {
                    let line = shortcuts::of(Action::New);
                    let (name, tip) = line.map_or(("", ""), |line| (line.name, line.tip));
                    let plus = Button::glyph(name, Glyph::Plus).tip(tip);
                    if cell(ui, place(own), plus, strip.palette).clicked() {
                        pressed.push(strip::Ask::New);
                    }
                }
                if let Some((place, is_open)) = self.loupe.zip(finds) {
                    let line = shortcuts::of(Action::Find);
                    let (name, tip) = line.map_or(("", ""), |line| (line.name, line.tip));
                    let loupe = Button::glyph(name, Glyph::Search).tip(tip).held(is_open);
                    if tool(ui, place, loupe, strip.palette).clicked() {
                        said.push(Ask::Find);
                    }
                }
                if let Some(place) = gear {
                    let line = shortcuts::of(Action::Settings);
                    let (name, tip) = line.map_or(("", ""), |line| (line.name, line.tip));
                    let gear = Button::glyph(name, Glyph::Gear).tip(tip);
                    if tool(ui, place, gear, strip.palette).clicked() {
                        said.push(Ask::Settings);
                    }
                }
                if let Some((own, menu)) = laid.more.as_ref().zip(menu) {
                    let more = tool(ui, place(own), Button::glyph(MORE, Glyph::More), strip.palette);
                    self.more = Some(more.id);
                    if std::mem::take(&mut self.enters_more) {
                        more.request_focus();
                    }
                    drop_down(&more, palette, MORE, menu);
                }
                bound(ui);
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
        let has_open = Popup::is_any_open(ui.ctx()) || finds == Some(true);
        self.leave(
            ui,
            place(&laid.empty),
            window.map(|[_, maximize, _]| maximize),
            has_open,
        );
        said.extend(pressed.into_iter().map(Ask::Tab));
        said
    }

    /// Le signe de l'application, et son nom si la place le permet : marqué comme un onglet quand l'accueil se voit. Vrai si l'on y va.
    fn home(&self, ui: &mut Ui, see: &strip::See<'_>, place: Rect, is_narrow: bool) -> bool {
        let (palette, is_shown) = (see.palette, self.strip.is_home);
        let response = ui.interact(place, Id::unique(HOME), Sense::click());
        response.widget_info(|| WidgetInfo::selected(Role::Button, true, is_shown, HOME));
        let (fill, ink) = if is_shown {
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
        let edge = Rect::from_min_max(pos2(place.right() - 1.0, place.top()), place.max - vec2(0.0, 1.0));
        painter.rect_filled(edge, 0, palette.outline);
        let left = place.left() + PAD.0;
        sign(painter, pos2(left + SIGN / 2.0, place.center().y), SIGN);
        if !is_narrow {
            let font = if is_marked { strong(TEXT) } else { regular(TEXT) };
            let at = pos2(left + SIGN + GAP, place.center().y);
            painter.text(at, Align2::LEFT_CENTER, HOME, font, ink);
        }
        focus_ring(ui, &response, place.shrink(3.0), palette);
        let leads = !is_shown || self.is_covered;
        let is_clicked = response.clicked() && leads;
        if leads {
            tip(ui, response, home_texts::BACK);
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

fn home_width(ui: &Ui, is_narrow: bool) -> f32 {
    let sign = PAD.0 + SIGN + PAD.1;
    if is_narrow {
        return sign;
    }
    // Au gras : la barre ne bouge pas quand l'accueil se montre.
    let painter = ui.painter();
    let name = painter.layout_no_wrap(HOME.to_owned(), strong(TEXT), Color32::PLACEHOLDER);
    (sign + GAP + name.size().x).ceil()
}

/// La loupe ou « ··· », à sa place.
fn tool(ui: &mut Ui, place: Rect, button: Button<'_>, palette: &Palette) -> Response {
    let place = Rect::from_center_size(place.center(), vec2(TOOL.0, TOOL.1));
    let mut child = ui.new_child(UiBuilder::new().max_rect(place));
    button.width(TOOL.0).height(TOOL.1).show(&mut child, palette)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wanted<'a>(natural: &'a [f32], shown: usize, (home, is_ours): (f32, bool)) -> Wanted<'a> {
        Wanted {
            home,
            natural,
            shown,
            others: 58.0,
            has_loupe: true,
            has_more: true,
            is_ours,
        }
    }

    /// À toutes les largeurs et pour tout nombre d'onglets : personne n'en couvre un autre, rien ne dépasse, et l'on peut toujours
    /// prendre la fenêtre.
    #[test]
    fn chacun_a_sa_place_et_le_vide_reste() {
        for width in 470..=3440 {
            let width = width as f32;
            let home = if width < ALONE { 41.0 } else { 98.0 };
            for count in 0..=15 {
                for own in [84.0, 150.0, 220.0] {
                    let natural = vec![own; count];
                    for (shown, is_ours) in [(0, true), (count.saturating_sub(1), true), (count / 2, false)] {
                        let laid = lay(width, &wanted(&natural, shown, (home, is_ours)));
                        let what = format!("{width} px, {count} onglets de {own}, le {shown}e : {laid:?}");
                        let mut all = vec![laid.home.clone()];
                        all.extend(laid.tabs.iter().map(|(_, place)| place.clone()));
                        all.extend(laid.others.clone());
                        all.extend(laid.plus.clone());
                        all.push(laid.empty.clone());
                        all.extend(laid.loupe.clone());
                        all.extend(laid.more.clone());
                        all.extend(laid.window.clone().into_iter().flatten());
                        assert!(all.iter().all(|place| place.end - place.start >= 30.0), "{what}");
                        assert!(all.windows(2).all(|pair| pair[0].end <= pair[1].start), "{what}");
                        let last = all.last().unwrap().end;
                        assert!(last <= width && (!is_ours || last == width), "{what}");
                        assert!(laid.empty.end - laid.empty.start >= EMPTY, "{what}");
                        assert!(
                            count == 0 || laid.tabs.iter().any(|(rank, _)| *rank == shown),
                            "{what}"
                        );
                        // Un schéma de plus se demande toujours : au bouton, ou dans la liste.
                        assert!(laid.plus.is_some() || laid.others.is_some(), "{what}");
                        assert!(laid.others.is_some() == (laid.tabs.len() < count), "{what}");
                    }
                }
            }
        }
    }
}
