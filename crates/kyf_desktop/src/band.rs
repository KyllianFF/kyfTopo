//! Le bandeau du VLAN que l'on suit (planche 2P) : son nom, par où il passe, et de quoi aller au suivant ou en sortir.
//!
//! Il se pose au milieu, entre les deux îlots du haut, ou dessous à gauche. Le plan ne bouge pas pour lui.

use crate::bar::{Ask, BETWEEN, Bars, EDGE};
use crate::ports::is_low;
use crate::strip::HEIGHT as TABS;
use crate::theme::{self, Palette, TEXT, regular, strong};
use crate::views;
use crate::widgets::{Button, Glyph, announce, bound, panel_frame, written};
use eframe::egui::{
    self, Color32, CornerRadius, Margin, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, WidgetInfo,
    accesskit::Role, pos2, vec2,
};
use kyf_app::following::{Known, Passing, beside, texts};
use kyf_app::session::Session;
use kyf_scene::{Token, label};

/// Sa hauteur, cadre compris.
pub const HEIGHT: f32 = 40.0;
/// Le haut du bandeau au milieu des îlots, sous les onglets.
const TOP: f32 = 14.0;
/// Ce qu'il laisse de chaque côté, au moins, quand il est au milieu.
const CLEAR: f32 = 24.0;
/// Avant la pastille, et après le dernier bouton, cadre compris.
const PAD: (f32, f32) = (10.0, 6.0);
/// Entre deux parties.
const GAP: f32 = 8.0;
/// Le côté d'un bouton, et la place du filet.
const TOUCH: f32 = 30.0;
/// La place d'un nom, au plus : au-delà il se coupe.
const NAME: f32 = 220.0;
/// La pastille d'un VLAN : sa largeur au moins, sa hauteur, et ses marges.
const PILL: (f32, f32, f32) = (36.0, 20.0, 5.0);

/// Où il se pose, et sa largeur.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    corner: Pos2,
    width: f32,
    /// Sous les îlots : la légende et ce que l'on cadre lui laissent la place.
    pub is_under: bool,
}

impl Spot {
    /// Sa place pour ce VLAN, avec ces barres.
    pub fn of(ui: &Ui, own: &Passing, bars: &Bars) -> Self {
        let all = ui.max_rect();
        let whole = all.width() - 2.0 * EDGE;
        let under = pos2(all.left() + EDGE, all.top() + bars.under_all());
        if is_low(all.width()) {
            return Self {
                corner: under,
                width: whole,
                is_under: true,
            };
        }
        let name = laid(ui, own.vlan.shown_name(), true).min(NAME);
        let said = laid(ui, &own.summary(false), false);
        let pill = pill_width(ui, &own.vlan);
        let width = (PAD.0 + pill + name + said + 4.0 * GAP + 1.0 + 3.0 * TOUCH + PAD.1).ceil();
        let left = ((all.width() - width) / 2.0).round();
        let fits = bars
            .between(ui)
            .is_some_and(|(from, to)| left - from >= CLEAR && to - left - width >= CLEAR);
        if fits {
            return Self {
                corner: pos2(all.left() + left, all.top() + TABS + TOP),
                width,
                is_under: false,
            };
        }
        Self {
            corner: under,
            width: width.min(whole - bars.right()),
            is_under: true,
        }
    }
}

fn laid(ui: &Ui, text: &str, is_strong: bool) -> f32 {
    let font = if is_strong { strong(TEXT) } else { regular(TEXT) };
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font, Color32::PLACEHOLDER);
    galley.size().x.ceil()
}

/// Pose le bandeau à cette place. Rend ce qui est demandé.
pub fn show(ui: &Ui, palette: &Palette, session: &Session, spot: Spot) -> Option<Ask> {
    let own = session.following()?;
    egui::Area::new(egui::Id::unique(texts::BAND))
        .accessible_name(texts::BAND)
        .role(Role::Group)
        .fixed_pos(spot.corner)
        .constrain(false)
        .fade_in(false)
        .show(ui.ctx(), |ui| {
            let asked = panel_frame(palette)
                .inner_margin(Margin::ZERO)
                .show(ui, |ui| {
                    content(ui, palette, session, own, vec2(spot.width - 2.0, HEIGHT - 2.0))
                })
                .inner;
            bound(ui);
            asked
        })
        .inner
}

/// Dit le VLAN suivi au lecteur d'écran quand il change, et que l'on n'en suit plus. À appeler à chaque image.
pub fn say(ui: &Ui, session: &Session) {
    let text = session.following().map(Passing::line).unwrap_or_default();
    announce(ui, "VLAN suivi", ui.max_rect().min, &text);
}

fn content(
    ui: &mut Ui,
    palette: &Palette,
    session: &Session,
    own: &Passing,
    size: egui::Vec2,
) -> Option<Ask> {
    let (place, text) = ui.allocate_exact_size(size, Sense::hover());
    text.widget_info(|| WidgetInfo::labeled(Role::Label, true, own.line()));
    let middle = place.center().y;
    // Le filet et les trois boutons, à droite.
    let buttons = Rect::from_min_max(
        pos2(place.right() - (PAD.1 - 1.0) - 3.0 * TOUCH, middle - TOUCH / 2.0),
        pos2(place.right() - (PAD.1 - 1.0), middle + TOUCH / 2.0),
    );
    let rule = pos2(buttons.left() - GAP, middle);
    let line = Rect::from_center_size(rule, vec2(1.0, 22.0));
    ui.painter().rect_filled(line, 0, palette.rule);
    let left = place.left() + PAD.0 - 1.0;
    let after = pill(ui, palette, pos2(left, middle), &own.vlan).right() + GAP;
    let end = rule.x - GAP;
    let said = own.summary(is_low(ui.ctx().content_rect().width()));
    // Le compte se lit toujours : c'est le nom qui cède.
    let said_width = laid(ui, &said, false).min(end - after);
    let name = own.vlan.shown_name();
    let room = (laid(ui, name, true) + 1.0)
        .min(end - after - said_width - GAP)
        .max(0.0);
    let (top, tall) = (place.top(), place.height());
    written(
        ui,
        name,
        strong(TEXT),
        palette.ink,
        pos2(after, top),
        vec2(room, tall),
    );
    let at = pos2(after + room + GAP, top);
    written(
        ui,
        &said,
        regular(TEXT),
        palette.second,
        at,
        vec2((end - at.x).max(0.0) + 1.0, tall),
    );
    let mut asked = None;
    let mut row = ui.new_child(egui::UiBuilder::new().max_rect(buttons));
    row.spacing_mut().item_spacing.x = 0.0;
    row.horizontal(|ui| {
        let known = views::known(ui.ctx(), session);
        let steps = [
            (texts::PREVIOUS, Glyph::Back, true),
            (texts::NEXT, Glyph::Next, false),
        ];
        for (name, glyph, is_back) in steps {
            let other = beside(&known, own.vlan.number, is_back);
            let button = touch(name, glyph);
            let button = if other.is_some() {
                button.tip(name)
            } else {
                button.because(ui, texts::ALONE)
            };
            if button.show(ui, palette).clicked() && other.is_some() {
                asked = Some(Ask::Follow(other));
            }
        }
        if touch(texts::LEAVE, Glyph::Close)
            .tip(texts::LEAVE)
            .show(ui, palette)
            .clicked()
        {
            asked = Some(Ask::Follow(None));
        }
    });
    asked
}

fn touch(name: &str, glyph: Glyph) -> Button<'_> {
    Button::glyph(name, glyph).width(TOUCH).height(TOUCH)
}

pub fn pill_width(ui: &Ui, vlan: &Known) -> f32 {
    let galley = ui.painter().layout_no_wrap(
        vlan.number.to_string(),
        strong(label::TEXT_SIZE as f32),
        Color32::PLACEHOLDER,
    );
    (galley.size().x + 2.0 * PILL.2).ceil().max(PILL.0)
}

/// Le numéro d'un VLAN dans sa couleur, comme sur le plan. `at` : le milieu de son bord gauche. Rend sa place.
pub fn pill(ui: &Ui, palette: &Palette, at: Pos2, vlan: &Known) -> Rect {
    let size = vec2(pill_width(ui, vlan), PILL.1);
    let place = Rect::from_min_size(pos2(at.x, (at.y - size.y / 2.0).round()), size);
    let fill = match vlan.tint {
        Some(tint) => theme::tint(palette.scene, tint),
        None => theme::color(palette.scene, Token::Plan),
    };
    let edge = theme::color(palette.scene, vlan.tint.unwrap_or(Token::Second));
    ui.painter().rect(
        place,
        CornerRadius::same(label::FRAME_CORNER as u8),
        fill,
        Stroke::new(label::FRAME_LINE as f32, edge),
        StrokeKind::Inside,
    );
    ui.painter().text(
        place.center(),
        egui::Align2::CENTER_CENTER,
        vlan.number.to_string(),
        strong(label::TEXT_SIZE as f32),
        theme::color(palette.scene, Token::Text),
    );
    place
}

/// Ce que prend le bandeau posé sous les îlots : de combien la légende descend, et ce que l'on cadre.
pub const UNDER: f32 = HEIGHT + BETWEEN;
