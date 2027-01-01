//! Chaque bloc d'une page.

use super::{tidy, tint};
use crate::sheet::{Block, Check, State, Tone, Word};
use eframe::egui::{
    Align, Color32, CornerRadius, FontId, Frame, Label, Margin, Rect, Response, RichText, Sense, Stroke,
    StrokeKind, TextFormat, Ui, Vec2, WidgetInfo,
    accesskit::{Role, Toggled},
    pos2,
    text::LayoutJob,
    vec2,
};
use kyf_scene::{font::Face, theme::Theme as Scene};
use kyf_ui::theme::{Palette, RADIUS_PANEL, RADIUS_TOUCH, SMALL, regular, strong, written};
use kyf_ui::widgets::{Glyph, clip_node, focus_ring};

const BODY: f32 = 14.0;
const LINE: f32 = 20.0;
/// La colonne des noms, et son écart.
const LABEL: f32 = 98.0;
const BOX: f32 = 16.0;

/// Pose un bloc. Rend ce que l'on vient d'y presser.
pub fn show<A: Copy>(ui: &mut Ui, palette: &Palette, block: &Block<A>) -> Option<A> {
    match block {
        Block::Text(text) => words(ui, palette, text, palette.ink),
        Block::Soft(text) => words(ui, palette, text, palette.second),
        Block::Head(text, aside) => head(ui, palette, text, aside.as_ref()),
        Block::Rows(rows) => table(ui, palette, rows),
        Block::Rule => {
            rule(ui, palette);
            None
        }
        Block::Folder(folder, wrong) => {
            path(ui, palette, folder, wrong.as_deref());
            None
        }
        Block::Checks(checks) => {
            ui.spacing_mut().item_spacing.y = 8.0;
            let mut pressed = None;
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(24.0, 8.0);
                for check in checks {
                    if tick(ui, palette, check).clicked() {
                        pressed = Some(check.act);
                    }
                }
            });
            pressed
        }
        Block::Steps(steps) => {
            ui.spacing_mut().item_spacing.y = 9.0;
            for (name, state) in steps {
                step(ui, palette, name, *state);
            }
            None
        }
        Block::Strip(glyph, tone, text) => strip(ui, palette, *glyph, *tone, text),
        Block::Long(text) => {
            let text = RichText::new(unfolded(text))
                .font(regular(SMALL))
                .color(palette.ink);
            ui.label(text.line_height(Some(18.0)));
            None
        }
    }
}

/// Le texte de la licence est coupé à 80 signes : chaque paragraphe reprend sa ligne.
fn unfolded(text: &str) -> String {
    let paragraphs = text.trim().split("\n\n");
    let paragraphs = paragraphs.map(|part| part.split_whitespace().collect::<Vec<_>>().join(" "));
    paragraphs.collect::<Vec<_>>().join("\n\n")
}

fn rule(ui: &mut Ui, palette: &Palette) {
    let (place, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(place, 0, line_color(palette));
}

fn line_color(palette: &Palette) -> Color32 {
    if palette.scene == Scene::Contrast {
        palette.border
    } else {
        palette.outline
    }
}

/// Une phrase, avec ses gras, ses chemins et ses liens.
fn words<A: Copy>(ui: &mut Ui, palette: &Palette, text: &[Word<A>], ink: Color32) -> Option<A> {
    let mut pressed = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        ui.spacing_mut().interact_size.y = 0.0;
        let mut job = LayoutJob::default();
        let add = |job: &mut LayoutJob, text: &str, font: FontId| {
            let mut format = TextFormat::simple(font, ink);
            format.line_height = Some(LINE);
            format.valign = Align::Center;
            job.append(text, 0.0, format);
        };
        for word in text {
            match word {
                Word::Plain(text) => add(&mut job, &tidy(text), regular(BODY)),
                Word::Strong(text) => add(&mut job, &tidy(text), strong(BODY)),
                Word::Mono(text) => add(&mut job, text, written(Face::Mono, 12.5)),
                Word::Link(name, act) => {
                    if !job.is_empty() {
                        ui.label(std::mem::take(&mut job));
                    }
                    if link(ui, palette, name).clicked() {
                        pressed = Some(*act);
                    }
                }
            }
        }
        if !job.is_empty() {
            ui.label(job);
        }
    });
    pressed
}

/// Un lien souligné. Le clavier s'y arrête.
fn link(ui: &mut Ui, palette: &Palette, name: &str) -> Response {
    let text = RichText::new(name)
        .font(regular(BODY))
        .color(palette.ink)
        .line_height(Some(LINE))
        .underline();
    let response = ui.add(Label::new(text).sense(Sense::click()).extend());
    response.widget_info(|| WidgetInfo::labeled(Role::Link, true, name));
    clip_node(ui, &response);
    focus_ring(ui, &response, response.rect.expand2(vec2(2.0, 0.0)), palette);
    follow(ui, &response);
    response.on_hover_cursor(eframe::egui::CursorIcon::PointingHand)
}

/// Ce que le clavier atteint se voit : la page défile jusqu'à lui.
fn follow(ui: &Ui, response: &Response) {
    if response.gained_focus() && !ui.clip_rect().contains_rect(response.rect) {
        response.scroll_to_me(None);
    }
}

fn head<A: Copy>(ui: &mut Ui, palette: &Palette, text: &str, aside: Option<&(String, A)>) -> Option<A> {
    let name = |ui: &mut Ui| {
        let text = RichText::new(tidy(text)).font(strong(BODY)).color(palette.ink);
        let title = ui.label(text.line_height(Some(LINE)));
        ui.ctx()
            .accesskit_node_builder(title.id, |node| node.set_role(Role::Heading));
    };
    let Some((link_name, act)) = aside else {
        // Seul, il passe à la ligne.
        name(ui);
        return None;
    };
    let mut pressed = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().interact_size.y = 0.0;
        name(ui);
        ui.with_layout(eframe::egui::Layout::right_to_left(Align::Center), |ui| {
            if link(ui, palette, link_name).clicked() {
                pressed = Some(*act);
            }
        });
    });
    pressed
}

fn table<A: Copy>(ui: &mut Ui, palette: &Palette, rows: &[(String, Vec<Word<A>>)]) -> Option<A> {
    let mut pressed = None;
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        rule(ui, palette);
        for (rank, (name, value)) in rows.iter().enumerate() {
            ui.push_id(rank, |ui| {
                let place = ui.available_rect_before_wrap();
                let label = RichText::new(name).font(regular(BODY)).color(palette.second);
                let label = label.line_height(Some(LINE));
                let builder = eframe::egui::UiBuilder::new();
                let (left, right) = place.split_left_right_at_x(place.left() + LABEL);
                ui.scope_builder(builder.clone().max_rect(left), |ui| {
                    ui.add(Label::new(label).extend());
                });
                // À côté du nom, pas dessous.
                let value = ui.scope_builder(builder.max_rect(right), |ui| {
                    words(ui, palette, value, palette.ink)
                });
                pressed = value.inner.or(pressed);
            });
            rule(ui, palette);
        }
    });
    pressed
}

/// Un chemin dans son cadre. Trop long, il passe à la ligne : on le lit en entier.
fn path(ui: &mut Ui, palette: &Palette, folder: &str, wrong: Option<&str>) {
    ui.spacing_mut().item_spacing.y = 6.0;
    let edge = if wrong.is_some() {
        palette.alert
    } else {
        palette.border
    };
    let shown = Frame::new()
        .fill(palette.field)
        .stroke(Stroke::new(1.0, edge))
        .corner_radius(CornerRadius::same(RADIUS_TOUCH))
        .inner_margin(Margin::symmetric(9, 7))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let mut job = LayoutJob::single_section(
                folder.to_owned(),
                TextFormat::simple(written(Face::Mono, 12.5), palette.ink),
            );
            job.wrap.break_anywhere = true;
            job.wrap.max_width = ui.available_width();
            let galley = ui.painter().layout_job(job);
            let (place, response) = ui.allocate_exact_size(galley.size(), Sense::hover());
            ui.painter().galley(place.min, galley, palette.ink);
            response.widget_info(|| WidgetInfo::labeled(Role::Label, true, folder));
        });
    clip_node(ui, &shown.response);
    if let Some(wrong) = wrong {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 7.0;
            let (place, _) = ui.allocate_exact_size(vec2(16.0, LINE), Sense::hover());
            Glyph::Alert.paint(ui.painter(), place.center(), palette.alert);
            let text = RichText::new(tidy(wrong))
                .font(regular(BODY))
                .color(palette.alert);
            ui.add(Label::new(text.line_height(Some(LINE))).wrap());
        });
    }
}

/// Une case, son texte, et ce qu'elle fait. Le tout se presse.
fn tick<A>(ui: &mut Ui, palette: &Palette, check: &Check<A>) -> Response {
    let room = (ui.max_rect().width() - BOX - 9.0).max(80.0);
    let lay = |text: &str, font: FontId, line: f32, ink: Color32| {
        let mut format = TextFormat::simple(font, ink);
        format.line_height = Some(line);
        let mut job = LayoutJob::single_section(tidy(text), format);
        job.wrap.max_width = room;
        ui.painter().layout_job(job)
    };
    let font = if check.is_strong {
        strong(BODY)
    } else {
        regular(BODY)
    };
    let name = lay(&check.name, font, LINE, palette.ink);
    let note = check
        .note
        .as_ref()
        .map(|note| lay(note, regular(SMALL), 17.0, palette.second));
    let below = note.as_ref().map_or(Vec2::ZERO, |note| note.size());
    let size = vec2(BOX + 9.0 + name.size().x.max(below.x), name.size().y + below.y);
    let (place, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, check.is_on, &check.name));
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_toggled(if check.is_on {
            Toggled::True
        } else {
            Toggled::False
        });
        if let Some(note) = &check.note {
            node.set_description(note.clone());
        }
    });
    clip_node(ui, &response);

    let corner = pos2(place.left(), place.top() + (LINE - BOX) / 2.0);
    let square = Rect::from_min_size(corner, Vec2::splat(BOX));
    let fill = if check.is_on { palette.ink } else { palette.field };
    let edge = if check.is_on { palette.ink } else { palette.border };
    let width = if response.hovered() { 2.0 } else { 1.0 };
    let painter = ui.painter();
    painter.rect(
        square,
        RADIUS_TOUCH,
        fill,
        Stroke::new(width, edge),
        StrokeKind::Inside,
    );
    if check.is_on {
        Glyph::Check.paint_in(painter, square.center(), BOX - 2.0, palette.on_ink);
    }
    let text = pos2(square.right() + 9.0, place.top());
    let under = text + vec2(0.0, name.size().y);
    painter.galley(text, name, palette.ink);
    if let Some(note) = note {
        painter.galley(under, note, palette.second);
    }
    focus_ring(ui, &response, place.expand2(vec2(3.0, 1.0)), palette);
    follow(ui, &response);
    response
}

fn step(ui: &mut Ui, palette: &Palette, name: &str, state: State) {
    let (font, ink) = match state {
        State::Done => (regular(BODY), palette.ink),
        State::Now => (strong(BODY), palette.ink),
        State::Next => (regular(BODY), palette.second),
    };
    let galley = ui
        .painter()
        .layout(name.to_owned(), font, ink, ui.available_width() - 25.0);
    let size = vec2(ui.available_width(), galley.size().y.max(LINE));
    let (place, response) = ui.allocate_exact_size(size, Sense::hover());
    let said = match state {
        State::Done => "fait",
        State::Now => "en cours",
        State::Next => "à faire",
    };
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, format!("{name}, {said}")));
    let center = pos2(place.left() + 8.0, place.top() + LINE / 2.0);
    let square = Rect::from_center_size(center, Vec2::splat(10.0));
    match state {
        State::Done => Glyph::Check.paint(ui.painter(), center, ink),
        State::Now => {
            ui.painter().rect_filled(square, 0, ink);
        }
        State::Next => {
            ui.painter()
                .rect_stroke(square, 0, Stroke::new(1.0, ink), StrokeKind::Inside);
        }
    }
    let top = place.top() + (size.y - galley.size().y) / 2.0;
    ui.painter().galley(pos2(place.left() + 25.0, top), galley, ink);
}

fn strip<A: Copy>(ui: &mut Ui, palette: &Palette, glyph: Glyph, tone: Tone, text: &[Word<A>]) -> Option<A> {
    let color = tint(palette, tone);
    let (fill, edge) = match tone {
        Tone::Plain => (palette.field, palette.border),
        // En contraste élevé, le fond reste noir : le tour suffit.
        _ if palette.scene == Scene::Contrast => (palette.surface, color),
        _ => (palette.surface.lerp_to_gamma(color, 0.12), color),
    };
    let mut pressed = None;
    Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0, edge))
        .corner_radius(CornerRadius::same(RADIUS_PANEL))
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 9.0;
                let (place, _) = ui.allocate_exact_size(vec2(16.0, LINE), Sense::hover());
                glyph.paint(ui.painter(), place.center(), color);
                ui.vertical(|ui| pressed = words(ui, palette, text, palette.ink));
            });
        });
    pressed
}
