//! L'invite d'un schéma vide, sous sa consigne : les modèles, ouvrir ou importer un fichier (planche 1C). Et les modèles eux-mêmes, que
//! l'accueil montre aussi.

use crate::app::Sample;
use crate::bar::EDGE;
use crate::canvas::miniature::Miniatures;
use crate::theme::{self, Palette, RADIUS_TOUCH, SMALL, TEXT, strong};
use crate::widgets::{Button, Glyph, Look, clip_node, focus_ring, scroll_style};
use eframe::egui::{
    self, Rect, Response, ScrollArea, Sense, Stroke, StrokeKind, Ui, WidgetInfo, accesskit::Role, pos2,
    scroll_area::ScrollSource, vec2,
};
use kyf_app::home_texts;
use kyf_app::session::Session;

/// Ce qui viendra : décrire un réseau.
const DESCRIBE: &str = "Décrire le réseau en une phrase…";
/// Au-dessus des modèles.
const TITLE: &str = "Ou partez d'un modèle";
/// Choisir un fichier à ouvrir.
const OPEN: &str = "Ouvrir…";
/// Largeur d'un modèle, au moins et au plus.
const CARD: (f32, f32) = (122.0, 176.0);
/// Entre deux modèles.
const GAP: f32 = 8.0;
/// Hauteur du nom d'un modèle.
pub const NAME: f32 = 27.0;
/// Entre deux parties.
const BETWEEN: f32 = 12.0;

/// Ce que l'invite demande.
pub enum Ask {
    /// Partir de ce modèle.
    Model(Sample),
    /// Choisir un fichier à ouvrir.
    Open,
    /// Importer un dessin d'un autre programme.
    Import,
}

/// Les modèles, calculés la première fois qu'ils se voient.
#[derive(Default)]
pub struct Models {
    all: Vec<Session>,
    pictures: Miniatures,
}

impl Models {
    /// À appeler avant les vignettes de chaque image de la fenêtre. Un modèle par image : la fenêtre s'ouvre sans les attendre.
    pub fn begin(&mut self, ctx: &egui::Context) {
        if let Some(next) = Sample::MODELS.get(self.all.len()) {
            self.all.push(Session::new(next.document()));
            ctx.request_repaint();
        }
        self.pictures.begin(ctx);
    }

    /// Le dessin du premier modèle, pour montrer à quoi ressemble un schéma.
    pub fn first(&self) -> Option<&Session> {
        self.all.first()
    }

    /// La vignette du modèle de ce rang, puis son nom.
    pub fn card(&mut self, ui: &Ui, palette: &Palette, rank: usize, rect: Rect) -> Response {
        let sample = Sample::MODELS.get(rank).copied().unwrap_or(Sample::Empty);
        let id = ui.scope_id().with(sample.name());
        let response = ui.interact(rect, id, Sense::click());
        let spoken = format!("Partir du modèle « {} »", sample.name());
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &spoken));
        ui.ctx().accesskit_node_builder(response.id, |node| {
            node.set_description(sample.detail().to_owned());
        });
        clip_node(ui, &response);
        let (fill, ink) = if response.hovered() {
            (palette.active, palette.on_active)
        } else {
            (palette.surface, palette.ink)
        };
        let painter = ui.painter().clone();
        painter.rect_filled(rect, RADIUS_TOUCH, fill);
        let image = rect.with_max_y(rect.bottom() - NAME);
        if let Some(session) = self.all.get(rank) {
            self.pictures.paint(&painter, image.shrink(1.0), session);
        }
        painter.hline(image.x_range(), image.bottom(), Stroke::new(1.0, palette.rule));
        let line = Stroke::new(1.0, palette.border);
        painter.rect_stroke(rect, RADIUS_TOUCH, line, StrokeKind::Inside);
        let galley = painter.layout_no_wrap(sample.name().to_owned(), strong(SMALL), ink);
        let middle = rect.bottom() - NAME / 2.0;
        let at = pos2(rect.left() + 9.0, middle - galley.size().y / 2.0);
        painter.galley(at, galley, ink);
        focus_ring(ui, &response, rect.shrink(3.0), palette);
        response.on_hover_text(sample.detail())
    }
}

/// L'invite.
#[derive(Default)]
pub struct Start {
    /// Ses modèles.
    pub models: Models,
    /// Ce qui se touche, à la dernière image où l'invite se voyait.
    pub places: Vec<Rect>,
}

impl Start {
    /// Pose l'invite au milieu de `all`, entre `top` et `bottom`, comptés depuis le haut et le bas de la fenêtre.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        palette: &Palette,
        all: Rect,
        (top, bottom): (f32, f32),
    ) -> Option<Ask> {
        self.places.clear();
        let room = all.width() - 2.0 * EDGE;
        let fits = |columns: f32| room >= columns * CARD.0 + (columns - 1.0) * GAP;
        // Deux, quand la revue laisse peu de place à côté d'elle.
        let columns = match (fits(6.0), fits(3.0)) {
            (true, _) => 6,
            (_, true) => 3,
            _ => 2,
        };
        let gaps = (columns - 1) as f32 * GAP;
        let card = ((room - gaps) / columns as f32).min(CARD.1).floor();
        let width = card * columns as f32 + gaps;
        let height = all.height() - top - bottom;
        let is_small = columns < 6;
        let corner = pos2((all.center().x - width / 2.0).round(), all.top() + top);
        // La barre de défilement passe à côté des modèles.
        let place = Rect::from_min_size(corner, vec2(width + EDGE - 2.0, height));
        // Sur le plan lui-même : entre deux éléments, c'est toujours lui que l'on touche.
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(place));
        scroll_style(&mut child, palette, 6.0);
        ScrollArea::vertical()
            .max_height(height)
            .auto_shrink([false, true])
            .scroll_source(ScrollSource::MOUSE_WHEEL | ScrollSource::SCROLL_BAR)
            .show(&mut child, |ui| {
                ui.set_max_width(width);
                ui.spacing_mut().item_spacing = vec2(GAP, 0.0);
                self.content(ui, palette, (columns, card, is_small))
            })
            .inner
    }

    fn content(
        &mut self,
        ui: &mut Ui,
        palette: &Palette,
        (columns, card, is_small): (usize, f32, bool),
    ) -> Option<Ask> {
        let mut asked = None;
        if !is_small {
            let describe = Button::text(DESCRIBE, Look::Framed).soon();
            row(ui, palette, vec![describe], &mut self.places);
            ui.add_space(BETWEEN + 6.0);
        }
        title(ui, palette, TITLE);
        ui.add_space(8.0);
        self.models.begin(ui.ctx());
        let picture = (card * if is_small { 0.36 } else { 0.62 }).round();
        for (rank, line) in Sample::MODELS.chunks(columns).enumerate() {
            if rank > 0 {
                ui.add_space(GAP);
            }
            let size = vec2(ui.available_width(), picture + NAME);
            let (whole, _) = ui.allocate_exact_size(size, Sense::empty());
            for (place, sample) in line.iter().enumerate() {
                let left = whole.left() + place as f32 * (card + GAP);
                let rect = Rect::from_min_size(pos2(left, whole.top()), vec2(card, picture + NAME));
                let card = self.models.card(ui, palette, rank * columns + place, rect);
                seen(ui, &card, &mut self.places);
                if card.clicked() {
                    asked = Some(Ask::Model(*sample));
                }
            }
        }
        ui.add_space(if is_small { GAP } else { BETWEEN });
        let open = Button::text(OPEN, Look::Framed).with(Glyph::Folder);
        let import = Button::text(home_texts::IMPORT, Look::Framed).with(Glyph::Take);
        match row(ui, palette, vec![open, import], &mut self.places) {
            Some(0) => asked = Some(Ask::Open),
            Some(_) => asked = Some(Ask::Import),
            None => {}
        }
        asked
    }
}

/// Un titre au milieu, sur la couleur du plan : le quadrillage ne le gêne pas.
fn title(ui: &mut Ui, palette: &Palette, text: &str) {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), strong(TEXT), palette.ink);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), galley.size().y), Sense::empty());
    let at = pos2(rect.center().x - galley.size().x / 2.0, rect.top());
    let place = Rect::from_min_size(at, galley.size());
    let label = ui.interact(place, ui.scope_id().with(text), Sense::hover());
    label.widget_info(|| WidgetInfo::labeled(Role::Heading, true, text));
    clip_node(ui, &label);
    ui.painter()
        .rect_filled(place.expand2(vec2(8.0, 2.0)), 0, theme::background(ui.ctx()));
    ui.painter().galley(at, galley, palette.ink);
}

/// Des boutons au milieu. Rend le rang de celui que l'on presse.
fn row(ui: &mut Ui, palette: &Palette, buttons: Vec<Button<'_>>, places: &mut Vec<Rect>) -> Option<usize> {
    let widths: Vec<f32> = buttons.iter().map(|button| button.needs(ui)).collect();
    let needs = widths.iter().sum::<f32>() + GAP * (widths.len().max(1) - 1) as f32;
    if needs > ui.available_width() && widths.len() > 1 {
        // Trop étroit : l'un sous l'autre.
        let mut pressed = None;
        for (rank, button) in buttons.into_iter().enumerate() {
            if rank > 0 {
                ui.add_space(GAP);
            }
            pressed = pressed.or(row(ui, palette, vec![button], places).map(|_| rank));
        }
        return pressed;
    }
    let size = vec2(ui.available_width(), crate::widgets::HEIGHT);
    let (rect, _) = ui.allocate_exact_size(size, Sense::empty());
    let mut left = rect.center().x - needs / 2.0;
    let mut pressed = None;
    for (rank, (button, width)) in buttons.into_iter().zip(widths).enumerate() {
        let place = Rect::from_min_size(pos2(left.round(), rect.top()), vec2(width, rect.height()));
        left += width + GAP;
        // Un bouton encore inactif se pose sur un fond, pas sur le quadrillage.
        ui.painter()
            .rect_filled(place, RADIUS_TOUCH, theme::background(ui.ctx()));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(place));
        let response = button.show(&mut child, palette);
        seen(ui, &response, places);
        if response.clicked() {
            pressed = Some(rank);
        }
    }
    pressed
}

/// Un élément qui se touche. Au clavier, ce qui a défilé revient à l'écran.
fn seen(ui: &Ui, response: &egui::Response, places: &mut Vec<Rect>) {
    if response.gained_focus() {
        response.scroll_to_me(None);
    }
    places.push(response.rect.intersect(ui.clip_rect()));
}
