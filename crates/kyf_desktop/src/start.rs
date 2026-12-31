//! L'invite d'un schéma vide, sous sa consigne : les modèles, ouvrir un fichier, et ce qui est resté sans fichier (planches 1C et 1F).

use crate::app::Sample;
use crate::bar::EDGE;
use crate::canvas::miniature::Miniatures;
use crate::theme::{self, Palette, RADIUS_TOUCH, SMALL, TEXT, regular, strong};
use crate::widgets::{Button, Glyph, Look, clip_node, focus_ring, scroll_style};
use eframe::egui::{
    self, Rect, ScrollArea, Sense, Stroke, StrokeKind, Ui, WidgetInfo, accesskit::Role, pos2,
    scroll_area::ScrollSource, vec2,
};
use kyf_app::file_texts::{self, Clock};
use kyf_app::files::{Leftover, LeftoverId};
use kyf_app::samples::Template;
use kyf_app::session::Session;
use kyf_app::tabs::Tabs;

/// Ce qui viendra : décrire un réseau.
const DESCRIBE: &str = "Décrire le réseau en une phrase…";
/// Au-dessus des modèles.
const TITLE: &str = "Ou partez d'un modèle";
/// Choisir un fichier à ouvrir.
const OPEN: &str = "Ouvrir…";
/// Lire un fichier d'un autre programme.
pub const IMPORT: &str = "Importer draw.io ou Visio…";
/// Les modèles, dans l'ordre des planches.
const MODELS: [Sample; 6] = [
    Sample::Template(Template::SmallOffice),
    Sample::Template(Template::Floor),
    Sample::Template(Template::RemoteSite),
    Sample::Template(Template::Lab),
    Sample::Template(Template::DataCenter),
    Sample::Siege,
];
/// Largeur d'un modèle, au moins et au plus.
const CARD: (f32, f32) = (122.0, 176.0);
/// Entre deux modèles.
const GAP: f32 = 8.0;
/// Hauteur du nom d'un modèle.
const NAME: f32 = 27.0;
/// Hauteur d'un schéma resté sans fichier, et largeur de leur liste.
const LINE: (f32, f32) = (44.0, 520.0);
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
    /// Reprendre ce travail.
    Take(LeftoverId),
    /// L'écarter : il va dans les versions précédentes.
    SetAside(LeftoverId),
}

/// Les modèles, calculés la première fois qu'ils se voient.
#[derive(Default)]
pub struct Start {
    models: Vec<(Sample, Session)>,
    pictures: Miniatures,
    /// Ce qui se touche, à la dernière image où l'invite se voyait.
    pub places: Vec<Rect>,
}

impl Start {
    /// Pose l'invite entre `top` et `bottom`, comptés depuis le haut et le bas de la fenêtre.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        palette: &Palette,
        tabs: &Tabs,
        (top, bottom): (f32, f32),
        clock: Clock<'_>,
    ) -> Option<Ask> {
        self.places.clear();
        // Un modèle par image : la fenêtre s'ouvre sans les attendre.
        if let Some(next) = MODELS.get(self.models.len()) {
            self.models.push((*next, Session::new(next.document())));
            ui.ctx().request_repaint();
        }
        let all = ui.max_rect();
        let room = all.width() - 2.0 * EDGE;
        let columns = if room >= 6.0 * CARD.0 + 5.0 * GAP { 6 } else { 3 };
        let gaps = (columns - 1) as f32 * GAP;
        let card = ((room - gaps) / columns as f32).min(CARD.1).floor();
        let width = card * columns as f32 + gaps;
        let height = all.height() - top - bottom;
        let is_small = columns == 3;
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
                self.content(ui, palette, tabs, (columns, card, is_small), clock)
            })
            .inner
    }

    fn content(
        &mut self,
        ui: &mut Ui,
        palette: &Palette,
        tabs: &Tabs,
        (columns, card, is_small): (usize, f32, bool),
        clock: Clock<'_>,
    ) -> Option<Ask> {
        let mut asked = None;
        if !is_small {
            let describe = Button::text(DESCRIBE, Look::Framed).soon();
            row(ui, palette, vec![describe], &mut self.places);
            ui.add_space(BETWEEN + 6.0);
        }
        title(ui, palette, TITLE);
        ui.add_space(8.0);
        self.pictures.begin(ui.ctx());
        let picture = (card * if is_small { 0.36 } else { 0.62 }).round();
        for (rank, line) in MODELS.chunks(columns).enumerate() {
            if rank > 0 {
                ui.add_space(GAP);
            }
            let size = vec2(ui.available_width(), picture + NAME);
            let (whole, _) = ui.allocate_exact_size(size, Sense::empty());
            for (place, sample) in line.iter().enumerate() {
                let left = whole.left() + place as f32 * (card + GAP);
                let rect = Rect::from_min_size(pos2(left, whole.top()), vec2(card, picture + NAME));
                let (pictures, places) = (&mut self.pictures, &mut self.places);
                let session = self
                    .models
                    .get(rank * columns + place)
                    .map(|(_, session)| session);
                if model(ui, palette, *sample, (rect, places), |painter, rect| {
                    if let Some(session) = session {
                        pictures.paint(painter, rect, session);
                    }
                }) {
                    asked = Some(Ask::Model(*sample));
                }
            }
        }
        ui.add_space(if is_small { GAP } else { BETWEEN });
        let open = Button::text(OPEN, Look::Framed).with(Glyph::Folder);
        let import = Button::text(IMPORT, Look::Framed).with(Glyph::Take);
        match row(ui, palette, vec![open, import], &mut self.places) {
            Some(0) => asked = Some(Ask::Open),
            Some(_) => asked = Some(Ask::Import),
            None => {}
        }
        let left = tabs.leftovers().iter().filter(|left| left.note.closed);
        let left: Vec<&Leftover> = left.collect();
        if !left.is_empty() {
            ui.add_space(BETWEEN + 4.0);
            title(ui, palette, file_texts::WITHOUT_FILE);
            ui.add_space(8.0);
            for (rank, left) in left.into_iter().enumerate() {
                asked = waiting(ui, palette, left, (rank, &mut self.places), clock).or(asked);
            }
            ui.add_space(4.0);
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

/// Un modèle : son image, puis son nom. Vrai si on le prend.
fn model(
    ui: &mut Ui,
    palette: &Palette,
    sample: Sample,
    (rect, places): (Rect, &mut Vec<Rect>),
    picture: impl FnOnce(&egui::Painter, Rect),
) -> bool {
    let id = ui.scope_id().with(sample.name());
    let response = ui.interact(rect, id, Sense::click());
    let spoken = format!("Partir du modèle « {} »", sample.name());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &spoken));
    clip_node(ui, &response);
    seen(ui, &response, places);
    let (fill, ink) = if response.hovered() {
        (palette.active, palette.on_active)
    } else {
        (palette.surface, palette.ink)
    };
    let painter = ui.painter().clone();
    painter.rect_filled(rect, RADIUS_TOUCH, fill);
    let image = rect.with_max_y(rect.bottom() - NAME);
    picture(&painter, image.shrink(1.0));
    painter.hline(image.x_range(), image.bottom(), Stroke::new(1.0, palette.rule));
    let line = Stroke::new(1.0, palette.border);
    painter.rect_stroke(rect, RADIUS_TOUCH, line, StrokeKind::Inside);
    let galley = painter.layout_no_wrap(sample.name().to_owned(), strong(SMALL), ink);
    let middle = rect.bottom() - NAME / 2.0;
    painter.galley(
        pos2(rect.left() + 9.0, middle - galley.size().y / 2.0),
        galley,
        ink,
    );
    focus_ring(ui, &response, rect.shrink(3.0), palette);
    response.clicked()
}

/// Un schéma resté sans fichier.
fn waiting(
    ui: &mut Ui,
    palette: &Palette,
    left: &Leftover,
    (rank, places): (usize, &mut Vec<Rect>),
    clock: Clock<'_>,
) -> Option<Ask> {
    let whole = ui.available_width();
    let (row, _) = ui.allocate_exact_size(vec2(whole, LINE.0), Sense::empty());
    let rect = Rect::from_center_size(row.center(), vec2(whole.min(LINE.1), LINE.0));
    let frame = if rank == 0 {
        rect
    } else {
        rect.with_min_y(rect.top() - 1.0)
    };
    let line = Stroke::new(1.0, palette.border);
    ui.painter()
        .rect(frame, 0, palette.surface, line, StrokeKind::Inside);
    let icon = pos2(rect.left() + 20.0, rect.center().y);
    Glyph::File.paint(ui.painter(), icon, palette.ink);
    let name = &left.note.name;
    let again = format!("Rouvrir « {name} »");
    let button = Button::text(&again, Look::Framed).shows(file_texts::Button::Reopen.text());
    let button = button.small();
    let needs = button.needs(ui);
    let trash = format!("Écarter « {name} » : il va dans les versions précédentes");
    let drop = Button::glyph(&trash, Glyph::Trash).small();
    let side = drop.needs(ui);
    let edge = rect.right() - 8.0;
    let place = |left: f32, width| {
        let height = crate::widgets::SMALL_HEIGHT;
        Rect::from_min_size(pos2(left, rect.center().y - height / 2.0), vec2(width, height))
    };
    let room = edge - side - GAP - needs - GAP - (rect.left() + 38.0);
    let more = file_texts::waiting(left, clock);
    let label = ui.interact(rect, ui.scope_id().with(("reste", rank)), Sense::hover());
    label.widget_info(|| WidgetInfo::labeled(Role::Label, true, format!("{name}. {more}")));
    clip_node(ui, &label);
    let lay = |text: &str, font, tint| {
        let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, tint);
        job.wrap = egui::text::TextWrapping::truncate_at_width(room);
        ui.painter().layout_job(job)
    };
    let title = lay(name, strong(TEXT), palette.ink);
    let text = lay(&more, regular(SMALL), palette.second);
    let written = title.size().y + 1.0 + text.size().y;
    let at = pos2(rect.left() + 38.0, rect.center().y - written / 2.0);
    let below = title.size().y + 1.0;
    ui.painter().galley(at, title, palette.ink);
    ui.painter().galley(at + vec2(0.0, below), text, palette.second);
    let mut asked = None;
    let left_of = edge - side - GAP - needs;
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(place(left_of, needs)));
    let response = button.show(&mut child, palette);
    seen(ui, &response, places);
    if response.clicked() {
        asked = Some(Ask::Take(left.id));
    }
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(place(edge - side, side)));
    let response = drop.show(&mut child, palette);
    seen(ui, &response, places);
    if response.clicked() {
        asked = Some(Ask::SetAside(left.id));
    }
    asked
}
