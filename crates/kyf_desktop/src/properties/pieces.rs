//! Les pièces du tiroir : un libellé, un choix court, une phrase sous un champ.

use crate::theme::{Palette, RADIUS_TOUCH, SMALL, TEXT, regular, strong, written as letters};
use crate::widgets::{Glyph, SMALL_HEIGHT, bound_to, clip_node, focus_ring, written};
use eframe::egui::{
    self, Color32, CornerRadius, EventFilter, Id, Key, Modifiers, Pos2, Rect, Response, Sense, Stroke,
    StrokeKind, TextFormat, Ui, UiBuilder, WidgetInfo, accesskit::Role, pos2, text::LayoutJob, vec2,
};
use kyf_app::model::ObjectId;
use kyf_scene::font::Face;

/// Le dessin devant une phrase, et ce qu'il prend avant elle.
const SIGN: (f32, f32) = (14.0, 20.0);

/// Ce qu'une part d'un choix laisse de chaque côté de son texte, au moins.
const ASIDE: f32 = 4.0;

/// De quoi parle une phrase sous un champ.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    /// La valeur est refusée.
    Alert,
    /// Elle est écrite, mais étonne.
    Warning,
    /// Bon à savoir.
    Plain,
    /// La même chose, avec son milieu en chasse fixe. Elle suit ce qui se tape.
    Digits,
    /// Rien ne se change.
    Locked,
    /// Cela va.
    Agreed,
}

/// Une phrase sous un champ.
#[derive(Clone)]
pub struct Note {
    pub tone: Tone,
    /// Le début, ce qui mène ailleurs, puis la fin.
    pub parts: [String; 3],
    /// Où mène le milieu. `None` : il est seulement en gras.
    pub to: Option<ObjectId>,
}

impl Note {
    pub fn new(tone: Tone, text: String) -> Self {
        Self {
            tone,
            parts: [text, String::new(), String::new()],
            to: None,
        }
    }

    pub fn text(&self) -> String {
        self.parts.concat()
    }

    /// La pose sur toute la largeur. Un clic sur toute la ligne mène où dit son milieu.
    pub fn show(&self, ui: &mut Ui, palette: &Palette) -> Response {
        let (color, sign) = match self.tone {
            Tone::Alert => (palette.alert, Some(Glyph::Warning)),
            Tone::Warning => (palette.warning, Some(Glyph::Warning)),
            Tone::Plain | Tone::Digits => (palette.second, None),
            Tone::Agreed => (palette.second, Some(Glyph::Check)),
            Tone::Locked => (palette.ink, Some(Glyph::Lock)),
        };
        let indent = sign.map_or(0.0, |_| SIGN.1);
        let mut job = LayoutJob::default();
        job.wrap.max_width = ui.available_width() - indent;
        let [before, link, after] = &self.parts;
        let plain = TextFormat::simple(regular(SMALL), color);
        job.append(before, 0.0, plain.clone());
        // Sans rien où mener, le milieu est seulement en gras.
        let line = if self.to.is_some() { 1.0 } else { 0.0 };
        let font = if self.tone == Tone::Digits {
            letters(Face::Mono, SMALL)
        } else {
            strong(SMALL)
        };
        let underlined = TextFormat {
            underline: Stroke::new(line, color),
            ..TextFormat::simple(font, color)
        };
        job.append(link, 0.0, underlined);
        job.append(after, 0.0, plain);
        let galley = ui.painter().layout_job(job);
        let size = vec2(indent + galley.size().x, galley.size().y.max(16.0));
        let sense = if self.to.is_some() {
            Sense::click()
        } else {
            Sense::hover()
        };
        let (rect, response) = ui.allocate_exact_size(size, sense);
        let role = if self.to.is_some() {
            Role::Link
        } else {
            Role::Label
        };
        let text = self.text();
        response.widget_info(|| WidgetInfo::labeled(role, true, &text));
        clip_node(ui, &response);
        if let Some(sign) = sign {
            let first = galley.rows.first().map_or(16.0, |row| row.rect().height());
            let center = pos2(rect.left() + SIGN.0 / 2.0, rect.top() + first / 2.0);
            sign.paint_in(ui.painter(), center, SIGN.0, color);
        }
        ui.painter()
            .galley(rect.min + vec2(indent, 0.0), galley, Color32::PLACEHOLDER);
        focus_ring(ui, &response, rect, palette);
        if self.to.is_some() {
            response.on_hover_cursor(egui::CursorIcon::PointingHand)
        } else {
            response
        }
    }
}

/// Le libellé d'un champ.
pub fn label(ui: &mut Ui, palette: &Palette, text: &str) {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), regular(SMALL), palette.second);
    // Le champ porte déjà ce nom pour le lecteur d'écran.
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), galley.size().y), Sense::hover());
    ui.painter().galley(rect.min, galley, palette.second);
}

/// Le même, coupé s'il n'a pas la place : il cite un nom d'équipement.
pub fn cut_label(ui: &mut Ui, palette: &Palette, text: &str) {
    let size = vec2(ui.available_width(), SMALL + 4.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    let whole = ui
        .painter()
        .layout_no_wrap(text.to_owned(), regular(SMALL), palette.second);
    written(ui, text, regular(SMALL), palette.second, rect.min, rect.size());
    if whole.size().x > size.x {
        response.on_hover_text(text);
    }
}

/// Les touches Gauche et Droite, prises à l'objet qui a le clavier : vrai pour la droite.
pub fn steps(ui: &Ui, response: &Response) -> Option<bool> {
    if !response.has_focus() {
        return None;
    }
    let filter = EventFilter {
        horizontal_arrows: true,
        ..EventFilter::default()
    };
    ui.memory_mut(|memory| memory.set_focus_lock_filter(response.id, filter));
    ui.input_mut(|input| {
        let mut pressed = |key| input.consume_key(Modifiers::NONE, key);
        match (pressed(Key::ArrowLeft), pressed(Key::ArrowRight)) {
            (true, false) => Some(false),
            (false, true) => Some(true),
            _ => None,
        }
    })
}

/// La largeur de chaque part d'un choix : la même, sauf si un texte y toucherait le bord. Chacune a alors celle du sien, en gras comme
/// quand elle est retenue, et ce qui reste se partage.
fn shares(ui: &Ui, width: f32, parts: &[&str]) -> Vec<f32> {
    let count = parts.len() as f32;
    let needs = parts.iter().map(|part| {
        let text = (*part).to_owned();
        let galley = ui
            .painter()
            .layout_no_wrap(text, strong(TEXT), Color32::PLACEHOLDER);
        galley.size().x
    });
    let needs: Vec<f32> = needs.collect();
    if needs.iter().all(|need| need + 2.0 * ASIDE <= width / count) {
        return vec![width / count; parts.len()];
    }
    let spare = (width - needs.iter().sum::<f32>()) / count;
    needs.iter().map(|need| need + spare).collect()
}

/// Un choix court : des parts égales si leurs textes y tiennent, une retenue. Un seul arrêt du clavier, sur celle-ci. Rend le rang choisi. `own` reçoit ce qui se
/// touche.
pub fn choice(
    ui: &mut Ui,
    palette: &Palette,
    (name, id): (&str, Id),
    parts: &[&str],
    chosen: Option<usize>,
    is_ready: bool,
    own: &mut Vec<Id>,
) -> Option<usize> {
    let (_, whole) = ui.allocate_space(vec2(ui.available_width(), SMALL_HEIGHT));
    let builder = UiBuilder::new()
        .max_rect(whole)
        .scope_id(id)
        .accessibility_role(Role::RadioGroup)
        .accessibility_label(name);
    let ui = &mut ui.new_child(builder);
    bound_to(ui, whole.intersect(ui.clip_rect()));
    let corner = CornerRadius::same(RADIUS_TOUCH);
    let (fill, edge) = if is_ready {
        (palette.field, palette.border)
    } else {
        (palette.surface, palette.rule)
    };
    ui.painter().rect_filled(whole, corner, fill);
    let mut left = whole.left();
    let mut asked = None;
    let mut rings = None;
    for (rank, (part, width)) in parts.iter().zip(shares(ui, whole.width(), parts)).enumerate() {
        let edges = left.round()..=(left + width).round();
        let rect = Rect::from_x_y_ranges(edges, whole.y_range());
        left += width;
        let is_on = chosen == Some(rank);
        // Rien de retenu : le clavier s'arrête sur la première part.
        let is_stop = is_on || chosen.is_none() && rank == 0;
        // Celle où les flèches viennent d'aller a déjà le clavier : elle n'est retenue qu'à l'image suivante.
        let is_stop = is_stop || ui.memory(|memory| memory.has_focus(id.with(rank)));
        let sense = match (is_ready, is_stop) {
            (true, true) => Sense::click(),
            (true, false) => Sense::CLICK,
            (false, true) => Sense::focusable_noninteractive(),
            (false, false) => Sense::hover(),
        };
        let response = ui.interact(rect, id.with(rank), sense);
        own.push(response.id);
        response.widget_info(|| WidgetInfo::selected(Role::RadioButton, is_ready, is_on, *part));
        clip_node(ui, &response);
        if response.clicked() {
            asked = Some(rank);
        }
        if let Some(forward) = steps(ui, &response).filter(|_| is_ready) {
            let next = if forward {
                Some(rank + 1).filter(|next| *next < parts.len())
            } else {
                rank.checked_sub(1)
            };
            if let Some(next) = next {
                asked = Some(next);
                ui.memory_mut(|memory| memory.request_focus(id.with(next)));
            }
        }
        let is_lit = is_on || is_ready && response.hovered();
        let ink = match (is_lit, is_ready) {
            (true, _) => palette.on_active,
            (false, true) => palette.ink,
            (false, false) => palette.second,
        };
        if is_lit {
            ui.painter().rect_filled(rect, corner, palette.active);
        }
        if rank > 0 {
            let line = Stroke::new(1.0, palette.rule);
            ui.painter().vline(rect.left(), rect.y_range(), line);
        }
        if is_on {
            let mark = rect.with_min_y(rect.bottom() - 2.0);
            ui.painter().rect_filled(mark, 0, palette.ink);
        }
        let font = if is_on { strong(TEXT) } else { regular(TEXT) };
        centered(ui, part, font, ink, rect.center());
        if response.has_focus() {
            rings = Some((response, rect));
        }
    }
    let line = Stroke::new(1.0, edge);
    ui.painter().rect_stroke(whole, corner, line, StrokeKind::Inside);
    if let Some((response, rect)) = rings {
        focus_ring(ui, &response, rect, palette);
    }
    asked.filter(|asked| chosen != Some(*asked))
}

fn centered(ui: &Ui, text: &str, font: egui::FontId, color: Color32, at: Pos2) {
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font, color);
    ui.painter().galley(at - galley.size() / 2.0, galley, color);
}
