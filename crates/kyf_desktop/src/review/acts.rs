//! Ce que l'on peut faire d'un point : l'ignorer, aller régler ses agrégats, le reprendre (planches 2J et 2S).
//!
//! Le groupe « Ignorés » est au-dessus du pied, replié : il ne prend qu'une ligne à la liste.

use super::panel::{REASON, wrapped};
use super::{Ask, Review};
use crate::theme::{Palette, SMALL, TEXT, regular, strong};
use crate::widgets::{
    Button, Look, SMALL_HEIGHT, bound_to, clip_node, focus_ring, scroll_edge, scroll_style,
};
use eframe::egui::{
    Color32, Id, Rect, ScrollArea, Sense, Shape, Stroke, Ui, UiBuilder, Vec2, WidgetInfo, accesskit::Role,
    pos2, vec2,
};
use kyf_app::details;
use kyf_app::model::Document;
use kyf_app::review::{self as engine, Finding, ignored, texts};

/// Au-dessus des boutons d'un point, puis entre deux boutons, et entre deux rangées.
const ABOVE: f32 = 9.0;
const BETWEEN: f32 = 6.0;
/// Le libellé devant les agrégats.
const AGGREGATE: &str = "Agrégat :";
/// Le titre du groupe : sa hauteur, ses marges, puis la flèche.
const TITLE: f32 = 34.0;
const SIDE: f32 = 12.0;
const ARROW: f32 = 16.0;
/// Un point ignoré : au-dessus et au-dessous de ses textes, puis sous le titre.
const ROW: f32 = 8.0;
const UNDER: f32 = 2.0;
/// La part de la place que prend le groupe ouvert, à côté du plan.
const SHARE: f32 = 0.5;
/// Le plus long nom d'équipement sur un bouton.
const MOST_NAME: f32 = 170.0;

/// Le nom du titre du groupe pour egui.
pub(super) fn group_id() -> Id {
    Id::unique("Points ignorés de la revue")
}

/// Un bouton d'un point.
struct Act {
    ask: Ask,
    name: String,
    spoken: String,
    /// Ce qui se lit devant lui.
    before: Option<&'static str>,
}

/// Où sont les boutons d'un point, à partir du coin haut gauche de ses textes.
struct Placed {
    acts: Vec<(Act, Rect, Option<Rect>)>,
    height: f32,
}

fn button<'a>(act: &'a Act, width: Option<f32>) -> Button<'a> {
    let button = Button::text(&act.spoken, Look::Framed).shows(&act.name).small();
    match width {
        Some(width) => button.width(width),
        None => button,
    }
}

/// « Ignorer », puis un bouton par agrégat en désaccord.
fn acts(document: &Document, rank: usize, finding: &Finding) -> Vec<Act> {
    let ignore = Act {
        ask: Ask::Ignore(rank),
        name: ignored::IGNORE.to_owned(),
        spoken: ignored::spoken(ignored::IGNORE, finding),
        before: None,
    };
    let bundles = finding.bundles.iter().enumerate().filter_map(|(which, own)| {
        let (name, spoken) = texts::bundle(document, own)?;
        Some(Act {
            ask: Ask::Bundle(rank, which),
            spoken,
            name,
            before: (which == 0).then_some(AGGREGATE),
        })
    });
    bundles.chain([ignore]).collect()
}

fn place(ui: &Ui, acts: Vec<Act>, width: f32) -> Placed {
    let (mut x, mut y) = (0.0, ABOVE);
    let mut placed = Vec::new();
    for act in acts {
        let word = act.before.map(|text| {
            let galley = ui
                .painter()
                .layout_no_wrap(text.to_owned(), regular(REASON), Color32::PLACEHOLDER);
            galley.size().x.ceil()
        });
        let before = word.map_or(0.0, |word| word + BETWEEN);
        let needs = button(&act, None).needs(ui).min(MOST_NAME).min(width - before);
        if x > 0.0 && x + before + needs > width {
            (x, y) = (0.0, y + SMALL_HEIGHT + BETWEEN);
        }
        if x > 0.0 && matches!(act.ask, Ask::Ignore(_)) {
            // À l'écart des agrégats : ce n'est pas l'un d'eux.
            x = width - needs;
        }
        let label = word.map(|word| Rect::from_min_size(pos2(x, y), vec2(word, SMALL_HEIGHT)));
        let rect = Rect::from_min_size(pos2(x + before, y), vec2(needs, SMALL_HEIGHT));
        x = rect.right() + BETWEEN;
        placed.push((act, rect, label));
    }
    Placed {
        acts: placed,
        height: y + SMALL_HEIGHT,
    }
}

/// Ce que les boutons de ce point ajoutent à sa hauteur. `width` : celle de ses textes.
pub(super) fn height(ui: &Ui, document: &Document, (rank, finding): (usize, &Finding), width: f32) -> f32 {
    place(ui, acts(document, rank, finding), width).height
}

impl Review {
    /// Les boutons d'un point, sous ses textes. `ink` : l'encre de ce qui s'écrit sur son fond. Rend celui que l'on presse.
    pub(super) fn acts(
        &mut self,
        ui: &mut Ui,
        (palette, ink): (&Palette, Color32),
        (document, changes): (&Document, bool),
        (at, width): (eframe::egui::Pos2, f32),
        (rank, finding): (usize, &Finding),
    ) -> Option<Ask> {
        let mut ask = None;
        for (act, rect, label) in place(ui, acts(document, rank, finding), width).acts {
            if let Some((text, label)) = act.before.zip(label) {
                let galley = ui.painter().layout_no_wrap(text.to_owned(), regular(REASON), ink);
                let label = label.translate(at.to_vec2());
                let top = label.center().y - galley.size().y / 2.0;
                ui.painter().galley(pos2(label.left(), top), galley, ink);
            }
            let rect = rect.translate(at.to_vec2());
            let mut shown = button(&act, Some(rect.width()));
            if matches!(act.ask, Ask::Ignore(_)) && !changes {
                shown = shown.because(ui, details::READ_ONLY).width(rect.width());
            }
            let id = Id::unique(("Bouton d'un point", &act.spoken));
            let response = self.act(ui, palette, rect, id, shown);
            if response.clicked() {
                ask = Some(act.ask);
            }
        }
        ask
    }

    fn act(
        &mut self,
        ui: &mut Ui,
        palette: &Palette,
        rect: Rect,
        id: Id,
        button: Button<'_>,
    ) -> eframe::egui::Response {
        let mut child = ui.new_child(UiBuilder::new().max_rect(rect).scope_id(id));
        let response = button.show(&mut child, palette);
        clip_node(ui, &response);
        self.own.push(response.id);
        if response.gained_focus() {
            // Tab y mène : il se montre, et son cadre aussi.
            ui.scroll_to_rect(rect.expand(6.0), None);
        }
        response
    }

    /// Le groupe « Ignorés (2) », au bas de cette place. Rend où il commence, et ce que l'on y demande. `is_below` : fenêtre étroite, il
    /// s'ouvre sur toute la place.
    pub(super) fn group(
        &mut self,
        ui: &mut Ui,
        palette: &Palette,
        rect: Rect,
        review: &engine::Review,
        (changes, is_below): (bool, bool),
    ) -> (f32, Option<Ask>) {
        let all = &review.ignored;
        if all.is_empty() {
            self.unfolds = false;
            return (rect.bottom(), None);
        }
        let width = rect.width() - 2.0;
        let rows: Vec<Row> = if self.unfolds {
            all.iter().map(|one| Row::new(ui, one, width)).collect()
        } else {
            Vec::new()
        };
        let content: f32 = rows.iter().map(|row| row.height).sum();
        let whole = match self.unfolds {
            // À la place du point : il ne resterait de lui qu'une bande.
            true if is_below => rect.height(),
            _ => (TITLE + content).min((rect.height() * SHARE).round().max(TITLE)),
        };
        let top = (rect.bottom() - whole).round();
        let line = Stroke::new(1.0, palette.outline);
        ui.painter().hline(rect.x_range(), top + 0.5, line);

        let title = Rect::from_min_max(
            pos2(rect.left() + 1.0, top + 1.0),
            pos2(rect.right() - 1.0, top + TITLE),
        );
        let response = ui.interact(title, group_id(), Sense::click());
        self.own.push(response.id);
        let name = ignored::title(all.len());
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &name));
        let is_open = self.unfolds;
        ui.ctx()
            .accesskit_node_builder(response.id, |node| node.set_expanded(is_open));
        clip_node(ui, &response);
        if response.clicked() {
            self.unfolds = !is_open;
            ui.ctx().request_repaint();
        }
        if response.hovered() {
            palette.hover(ui.painter(), title);
        }
        let galley = ui.painter().layout_no_wrap(name, strong(SMALL), palette.ink);
        let at = pos2(rect.left() + SIDE, title.center().y - galley.size().y / 2.0);
        ui.painter().galley(at, galley, palette.ink);
        chevron(
            ui,
            palette,
            pos2(rect.right() - SIDE - ARROW / 2.0, title.center().y),
            is_open,
        );
        focus_ring(ui, &response, title.shrink(3.0), palette);
        if !is_open {
            return (top, None);
        }

        let room = Rect::from_min_max(
            pos2(rect.left() + 1.0, title.bottom()),
            pos2(rect.right() - 1.0, rect.bottom()),
        );
        let builder = UiBuilder::new()
            .max_rect(room)
            .scope_id(Id::unique("Liste des points ignorés"))
            .accessibility_role(Role::List)
            .accessibility_label(ignored::title(all.len()));
        let mut child = ui.new_child(builder);
        bound_to(&child, room);
        child.set_clip_rect(room.intersect(ui.clip_rect()));
        scroll_style(&mut child, palette, 6.0);
        child.spacing_mut().item_spacing = Vec2::ZERO;
        let mut ask = None;
        let scroll = ScrollArea::vertical().auto_shrink([false, false]);
        let out = scroll.show(&mut child, |ui| {
            for (rank, (row, finding)) in rows.into_iter().zip(all).enumerate() {
                let (_, place) = ui.allocate_space(vec2(ui.available_width(), row.height));
                if row.show(self, ui, palette, place, (finding, changes)) {
                    ask = Some(Ask::Resume(rank));
                }
            }
        });
        scroll_edge(&child, palette, &out);
        (top, ask)
    }
}

/// Un point ignoré mis en page : ses textes, et la place de « Rétablir ».
struct Row {
    title: std::sync::Arc<eframe::egui::Galley>,
    between: Option<std::sync::Arc<eframe::egui::Galley>>,
    button: f32,
    height: f32,
}

impl Row {
    fn new(ui: &Ui, finding: &Finding, width: f32) -> Self {
        let button = Button::text(ignored::RESUME, Look::Framed).small().needs(ui);
        // La barre de défilement se glisse à droite du bouton.
        let room = width - 2.0 * SIDE - button - SIDE;
        let lay = |text: &str, font, line| wrapped(ui, &[(text, font, Color32::PLACEHOLDER)], line, room);
        let title = lay(&finding.title, regular(TEXT), 18.0);
        let between = Some(&finding.between).filter(|text| !text.is_empty());
        let between = between.map(|text| lay(text, regular(REASON), 18.0));
        let texts = title.size().y + between.as_ref().map_or(0.0, |text| UNDER + text.size().y);
        Self {
            title,
            between,
            button,
            height: (texts.max(SMALL_HEIGHT) + 2.0 * ROW + 1.0).round(),
        }
    }

    /// Vrai si l'on presse « Rétablir ».
    fn show(
        self,
        review: &mut Review,
        ui: &mut Ui,
        palette: &Palette,
        place: Rect,
        (finding, changes): (&Finding, bool),
    ) -> bool {
        let mut at = place.min + vec2(SIDE - 1.0, ROW);
        let texts = Rect::from_min_size(at, self.title.size());
        let node = ui.interact(texts, Id::unique(("Point ignoré", &finding.id)), Sense::hover());
        let mut spoken = finding.title.clone();
        for more in [&finding.between].into_iter().filter(|text| !text.is_empty()) {
            spoken = format!("{spoken}. {more}");
        }
        node.widget_info(|| WidgetInfo::labeled(Role::Label, true, &spoken));
        clip_node(ui, &node);
        at.y += self.title.size().y + UNDER;
        ui.painter().galley(texts.min, self.title, palette.ink);
        if let Some(between) = self.between {
            ui.painter().galley(at, between, palette.second);
        }
        let right = place.right() - SIDE;
        let corner = pos2(right - self.button, place.top() + ROW);
        let rect = Rect::from_min_size(corner, vec2(self.button, SMALL_HEIGHT));
        let spoken = ignored::spoken(ignored::RESUME, finding);
        let mut button = Button::text(&spoken, Look::Framed).shows(ignored::RESUME).small();
        if !changes {
            button = button.because(ui, details::READ_ONLY);
        }
        let id = Id::unique(("Reprendre un point", &finding.id));
        let line = Stroke::new(1.0, palette.outline);
        ui.painter().hline(place.x_range(), place.bottom() - 0.5, line);
        review
            .act(ui, palette, rect, id, button.width(self.button))
            .clicked()
    }
}

fn chevron(ui: &Ui, palette: &Palette, middle: eframe::egui::Pos2, is_open: bool) {
    let (long, wide) = (4.0, 2.0);
    let points = if is_open {
        [vec2(-long, -wide), vec2(0.0, wide), vec2(long, -wide)]
    } else {
        [vec2(-wide, -long), vec2(wide, 0.0), vec2(-wide, long)]
    };
    let points = points.map(|by| middle + by).to_vec();
    ui.painter()
        .add(Shape::line(points, Stroke::new(1.5, palette.second)));
}
