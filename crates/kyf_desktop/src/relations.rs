//! Les relations dans la fenêtre (planche 2Q) : leur menu, leurs sortes, et la petite barre de celle qui est choisie.

pub mod small;

use crate::bar::{drop_down, key};
use crate::sheet::Sheet;
use crate::theme::{Palette, TEXT, strong};
use crate::widgets::{Button, Glyph, Line, menu_rule, menu_title, scroll_edge, scroll_style, written};
use eframe::egui::{
    self, Context, Id, PointerButton, Response, ScrollArea, Sense, Ui, UiBuilder, accesskit::Role, pos2, vec2,
};
use kyf_app::model::ObjectId;
use kyf_app::relations::{OTHERS, WORDS, Word, listing};
use kyf_app::session::Session;
use kyf_app::shortcuts::Action;

/// Son nom, dans la barre et sous « ··· ».
pub const NAME: &str = "Relation";
/// Le titre du menu.
const TITLE: &str = "Relier sans câble";
/// Les sortes plus rares.
const MORE: &str = "Autres sortes";
/// Le bouton qui échange les deux bouts.
pub const TURN: &str = "Inverser le sens";
/// Le choix d'une sorte.
pub const KIND: &str = "Sorte de relation";
/// Ce que montre ce choix quand son fichier en dit une que cette version ne connaît pas.
pub const UNKNOWN: &str = "Sorte inconnue";
/// Largeur de la liste des sortes.
const KINDS: f32 = 240.0;
/// La place de la coche devant une sorte.
const TICK: f32 = 24.0;
/// Le titre quand deux équipements sont choisis : sa hauteur, puis le côté de son bouton.
const PAIR: (f32, f32) = (34.0, 28.0);
/// Une ligne de menu, et ce qu'un menu laisse de la fenêtre.
const LINE: f32 = 30.0;
const LEFT: f32 = 96.0;

/// Ce que demande le menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    /// Prendre cette sorte en main, ou la noter entre les deux équipements choisis.
    Take {
        /// La sorte.
        word: &'static Word,
        /// Le second choisi commence la phrase.
        is_turned: bool,
        /// Choisie au clavier : il va au plan.
        by_key: bool,
    },
    /// Ouvrir « Relations du schéma ».
    All,
}

fn sheet() -> Sheet {
    Sheet {
        id: Id::unique("Relation entre deux équipements"),
        name: NAME,
        width: 262.0,
    }
}

/// Vrai si le menu est ouvert.
pub fn is_open(ctx: &Context) -> bool {
    sheet().is_open(ctx)
}

/// Le menu, sur son bouton. `word` : la sorte que reprend la touche.
pub fn menu(button: &Response, palette: &Palette, session: &Session, word: &Word) -> Option<Pick> {
    sheet().on(button, palette, |ui, width| {
        content(ui, palette, session, word, width)
    })?
}

/// Le même, par « ··· » : voir [`Sheet::low`].
pub fn low(
    ui: &Ui,
    button: &Response,
    palette: &Palette,
    (session, word): (&Session, &Word),
    opens: Option<bool>,
) -> Option<Pick> {
    sheet().low(ui, button, palette, opens, |ui, width| {
        content(ui, palette, session, word, width)
    })?
}

/// Où en est le menu, tant qu'il est ouvert.
#[derive(Clone, Default)]
struct Page {
    pass: u64,
    /// Les autres sortes ont pris la place des premières.
    shows_others: bool,
    /// Les deux équipements dont on a inversé le sens.
    turned: Option<[ObjectId; 2]>,
    /// On vient d'en changer au clavier : il va à la première ligne.
    enters: bool,
    height: f32,
}

/// Les deux équipements choisis, dans l'ordre où ils l'ont été.
fn pair(session: &Session) -> Option<[ObjectId; 2]> {
    let [a, b] = session.selection() else { return None };
    let is_device = |id: &ObjectId| session.sheet().rank(id).is_some();
    (is_device(a) && is_device(b)).then(|| [a.clone(), b.clone()])
}

fn content(ui: &mut Ui, palette: &Palette, session: &Session, word: &Word, width: f32) -> Option<Pick> {
    let takes = sheet().takes(ui);
    let pass = ui.ctx().cumulative_pass_nr();
    let id = sheet().id.with("page");
    let known: Option<Page> = ui.data(|data| data.get_temp(id));
    // Une image sans lui : il vient de s'ouvrir, au début.
    let known = known.filter(|known| known.pass + 1 >= pass);
    let mut page = known.unwrap_or_default();
    let before = page.height;
    let enters = (takes || std::mem::take(&mut page.enters)) && !ui.is_sizing_pass();
    let top = ui.cursor().top();
    let pair = pair(session);
    let mut is_turned = pair.is_some() && page.turned == pair;
    let (mut picked, mut goes) = (None, None);
    let own = key(Action::Relate);
    let mut lines = |ui: &mut Ui, words: &'static [Word], enters: bool, is_turned: bool| {
        for (rank, one) in words.iter().enumerate() {
            let mut line = Line::new(Role::MenuItem, one.text, width);
            if one == word {
                line = line.key(&own);
            }
            let response = line.show(ui, palette);
            if enters && rank == 0 {
                response.request_focus();
            }
            if response.clicked() {
                picked = Some(Pick::Take {
                    word: one,
                    is_turned,
                    by_key: !response.clicked_by(PointerButton::Primary),
                });
            }
        }
    };
    let by_key = |line: &Response| !line.clicked_by(PointerButton::Primary);
    if page.shows_others {
        let back = Line::new(Role::MenuItem, MORE, width)
            .with(Glyph::Back)
            .indent(TICK)
            .stays();
        let back = back.show(ui, palette);
        if back.clicked() {
            goes = Some((false, by_key(&back)));
        }
        menu_rule(ui, palette, width);
        lines(ui, OTHERS, enters, is_turned);
    } else {
        match &pair {
            Some(ends) => {
                if turning(ui, palette, session, (ends, is_turned), width) {
                    is_turned = !is_turned;
                    page.turned = is_turned.then(|| ends.clone());
                }
            }
            None => menu_title(ui, palette, TITLE, width),
        }
        lines(ui, WORDS, enters, is_turned);
        menu_rule(ui, palette, width);
        let more = Line::new(Role::MenuItem, MORE, width).leads().stays();
        let more = more.show(ui, palette);
        if more.clicked() {
            goes = Some((true, by_key(&more)));
        }
        menu_rule(ui, palette, width);
        let count = session.document().relations().len();
        let count = kyf_app::texts::count(count);
        let all = Line::new(Role::MenuItem, listing::OPEN_ALL, width).note(&count);
        if all.show(ui, palette).clicked() {
            picked = Some(Pick::All);
        }
    }
    page.height = ui.cursor().top() - top;
    if let Some((shows_others, by_key)) = goes {
        (page.shows_others, page.enters) = (shows_others, by_key);
        ui.ctx().request_repaint();
    } else if before > 0.0 && (page.height - before).abs() > 0.5 {
        // Il se pose au-dessus de la barre d'après sa hauteur.
        ui.ctx().request_discard("le menu « Relation » change de hauteur");
        ui.ctx().request_repaint();
    }
    page.pass = pass;
    ui.data_mut(|data| data.insert_temp(id, page));
    picked
}

/// Deux équipements choisis : « SRV-Web … SRV-Base », et le bouton qui les échange. Vrai s'il vient de l'être.
fn turning(
    ui: &mut Ui,
    palette: &Palette,
    session: &Session,
    (ends, is_turned): (&[ObjectId; 2], bool),
    width: f32,
) -> bool {
    let name = |id: &ObjectId| {
        let own = session.document().device(id);
        kyf_app::texts::named(own.map_or("", |own| &own.name)).to_owned()
    };
    let (a, b) = if is_turned {
        (&ends[1], &ends[0])
    } else {
        (&ends[0], &ends[1])
    };
    let text = format!("{} … {}", name(a), name(b));
    let (rect, label) = ui.allocate_exact_size(vec2(width, PAIR.0), Sense::hover());
    let button = egui::Rect::from_center_size(
        pos2(rect.right() - 6.0 - PAIR.1 / 2.0, rect.center().y),
        vec2(PAIR.1, PAIR.1),
    );
    let room = vec2(button.left() - 8.0 - rect.left() - 10.0, rect.height());
    label.widget_info(|| egui::WidgetInfo::labeled(Role::Label, true, &text));
    written(
        ui,
        &text,
        strong(TEXT),
        palette.ink,
        rect.min + vec2(10.0, 0.0),
        room,
    );
    let whole = ui
        .painter()
        .layout_no_wrap(text.clone(), strong(TEXT), palette.ink);
    if whole.size().x > room.x {
        label.on_hover_text(&text);
    }
    let mut own = ui.new_child(UiBuilder::new().max_rect(button).scope_id(sheet().id.with(TURN)));
    let turn = Button::glyph(TURN, Glyph::Both)
        .framed()
        .width(PAIR.1)
        .height(PAIR.1);
    turn.show(&mut own, palette).clicked()
}

/// La liste des sortes, sous ce bouton. `own` : celle qui est retenue. Rend celle que l'on prend.
pub fn kinds(button: &Response, palette: &Palette, own: Option<&Word>) -> Option<&'static Word> {
    let mut picked = None;
    drop_down(button, palette, KIND, |ui| {
        let count = (WORDS.len() + OTHERS.len()) as f32;
        let most = ui.ctx().content_rect().height() - LEFT;
        // Plus haute que la fenêtre, elle défile à côté de ses lignes.
        let width = if count * LINE > most { KINDS - 12.0 } else { KINDS };
        scroll_style(ui, palette, 6.0);
        let shown = ScrollArea::vertical()
            .max_height(most)
            .min_scrolled_height(most.min(count * LINE))
            .show(ui, |ui| {
                for word in WORDS.iter().chain(OTHERS) {
                    let is_on = own == Some(word);
                    let line = Line::new(Role::MenuItemRadio, word.text, width).indent(TICK);
                    let line = line.on(is_on).show(ui, palette);
                    if is_on {
                        let at = pos2(line.rect.left() + 18.0, line.rect.center().y);
                        Glyph::Check.paint_in(ui.painter(), at, 14.0, palette.on_active);
                    }
                    if line.gained_focus() {
                        line.scroll_to_me(None);
                    }
                    if line.clicked() && !is_on {
                        picked = Some(word);
                    }
                }
            });
        scroll_edge(ui, palette, &shown);
    });
    picked
}
