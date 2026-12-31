//! Après un arrêt brutal : « Reprendre votre travail ? », pour un schéma (planche 3E) ou plusieurs (planche 3G).
//!
//! Un travail sans fichier revient seul, et n'est pas ici. Rien n'est décidé sans un geste : Échap laisse tout en place, et la question
//! revient au lancement suivant.

use crate::asking;
use crate::banner::color;
use crate::canvas::miniature::Miniatures;
use crate::theme::{Palette, RADIUS_TOUCH, SMALL, TEXT, regular, strong};
use crate::widgets::{Glyph, SMALL_HEIGHT, clip_node, focus_ring, scroll_style};

use eframe::egui::{
    self, Rect, ScrollArea, Sense, Stroke, StrokeKind, Ui, WidgetInfo, accesskit::Role, pos2, vec2,
};
use kyf_app::file_texts::{self, Button, Clock, Origin, Resumed, Tone};
use kyf_app::files::{Leftover, LeftoverId};
use kyf_app::tabs::Tabs;
use std::collections::{HashMap, HashSet};

/// Largeur de la question, pour un schéma puis pour plusieurs.
const WIDTH: (f32, f32) = (520.0, 664.0);
/// Sous cette largeur, sans images, et le choix sous le texte.
const NARROW: f32 = 560.0;
/// Une petite image.
const PICTURE: egui::Vec2 = vec2(104.0, 64.0);
/// Marge d'une ligne, en largeur puis en hauteur.
const PAD: egui::Vec2 = vec2(12.0, 10.0);
/// Ce que la question garde pour son titre et ses boutons, quand la liste défile.
const AROUND: f32 = 230.0;

/// Les travaux à reprendre, et ce qui est choisi pour chacun.
#[derive(Default)]
pub struct Recovery {
    /// La question est à l'écran.
    is_open: bool,
    /// Ceux dont on a décidé, ou qui attendent le lancement suivant.
    settled: HashSet<LeftoverId>,
    /// Un autre choix que le premier.
    picked: HashMap<LeftoverId, Button>,
    pictures: Miniatures,
}

impl Recovery {
    fn waiting<'a>(&self, tabs: &'a Tabs) -> Vec<(&'a Leftover, Origin)> {
        let is_open = |left: &Leftover| {
            let mut all = tabs.all().iter();
            all.any(|tab| tab.keeping().path() == left.note.path.as_deref())
        };
        let left = tabs.leftovers().iter();
        // Sans fichier et fermé : dans l'invite d'un schéma vide. Fermé exprès, un travail se tait tant que son fichier ne s'ouvre pas ;
        // mais sans un mot, l'ancienne version passerait alors pour la bonne.
        left.filter(|left| left.note.path.is_some() && (!left.note.closed || is_open(left)))
            .filter(|left| !self.settled.contains(&left.id))
            .map(|left| {
                (
                    left,
                    if is_open(left) {
                        Origin::Open
                    } else {
                        Origin::Unknown
                    },
                )
            })
            .collect()
    }

    /// `is_free` : l'utilisateur n'est au milieu de rien. La question attend ce moment-là ; une fois posée, elle reste. Vrai si
    /// elle vient d'arriver.
    pub fn turn(&mut self, tabs: &Tabs, is_free: bool) -> bool {
        let was_open = self.is_open;
        self.is_open = self.waits(tabs) && (was_open || is_free);
        self.is_open && !was_open
    }

    /// Vrai s'il y a un travail à reprendre.
    pub fn waits(&self, tabs: &Tabs) -> bool {
        !self.waiting(tabs).is_empty()
    }

    /// Vrai si la question est posée.
    pub fn is_open(&self) -> bool {
        self.is_open
    }

    /// Montre la question. Rend ce qui est décidé pour chaque travail : rien pour aucun, si l'on y a renoncé.
    pub fn show(
        &mut self,
        ui: &Ui,
        palette: &Palette,
        tabs: &Tabs,
        clock: Clock<'_>,
        is_new: bool,
    ) -> Option<Vec<(LeftoverId, Button)>> {
        let all = self.waiting(tabs);
        let texts = file_texts::resume(&all, clock);
        let is_alone = all.len() == 1;
        let is_narrow = ui.ctx().content_rect().width() < NARROW;
        self.pictures.begin(ui.ctx());
        let width = if is_alone { WIDTH.0 } else { WIDTH.1 };
        let title = &texts.asked.title;
        let (pressed, escaped) = asking::window(ui, palette, title, width, |ui| {
            asking::heading(ui, palette, title, None);
            asking::write(ui, &texts.asked.text, palette.second);
            let room = (ui.ctx().content_rect().height() - AROUND).max(110.0);
            ui.scope(|ui| {
                scroll_style(ui, palette, 6.0);
                ScrollArea::vertical().max_height(room).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    for (rank, ((left, _), line)) in all.iter().zip(&texts.lines).enumerate() {
                        let picture = (!is_narrow).then_some(*left);
                        let chosen = self.picked.get(&left.id).copied();
                        let chosen = chosen.filter(|chosen| line.choices.contains(chosen));
                        let chosen = chosen.or(line.choices.first().copied());
                        let place = Place { rank, is_narrow };
                        if let Some(button) = row(ui, palette, line, chosen, place, |painter, rect| {
                            if let Some(left) = picture {
                                self.pictures.paint(painter, rect, &left.session);
                            }
                        }) {
                            self.picked.insert(left.id, button);
                        }
                    }
                });
            });
            ui.add_space(2.0);
            asking::answers(ui, palette, &texts.asked, is_new)
        });
        let decided = match pressed {
            None if escaped => Vec::new(),
            None => return None,
            Some(Button::Continue) => {
                let one = |((left, _), line): (&(&Leftover, Origin), &Resumed)| {
                    let own = self.picked.get(&left.id).copied();
                    let own = own.filter(|own| line.choices.contains(own));
                    Some((left.id, own.or(line.choices.first().copied())?))
                };
                all.iter().zip(&texts.lines).filter_map(one).collect()
            }
            Some(button) => all.iter().map(|(left, _)| (left.id, button)).collect(),
        };
        self.settled.extend(all.iter().map(|(left, _)| left.id));
        self.is_open = false;
        Some(decided)
    }
}

#[derive(Clone, Copy)]
struct Place {
    rank: usize,
    is_narrow: bool,
}

/// Un travail : son image, ce que l'on en sait, et son choix. Rend celui que l'on vient de prendre.
fn row(
    ui: &mut Ui,
    palette: &Palette,
    line: &Resumed,
    chosen: Option<Button>,
    place: Place,
    picture: impl FnOnce(&egui::Painter, Rect),
) -> Option<Button> {
    let whole = ui.available_width();
    let widths: Vec<f32> = line.choices.iter().map(|choice| segment(ui, *choice)).collect();
    let choices: f32 = widths.iter().sum();
    let before = if place.is_narrow { 0.0 } else { PICTURE.x + PAD.x };
    let beside = if place.is_narrow || line.choices.is_empty() {
        0.0
    } else {
        choices + PAD.x
    };
    let room = (whole - 2.0 * PAD.x - before - beside).max(60.0);
    let icon = 14.0 + 6.0;
    let is_warning = |file: &(String, Tone)| file.1 != Tone::Quiet;
    let mut texts = vec![
        (line.name.clone(), strong(TEXT), palette.ink, 0.0),
        (line.yours.clone(), regular(SMALL), palette.ink, 0.0),
    ];
    if let Some(file) = &line.file {
        let (tint, indent) = if is_warning(file) {
            (color(palette, file.1), icon)
        } else {
            (palette.second, 0.0)
        };
        texts.push((file.0.clone(), regular(SMALL), tint, indent));
    }
    let laid: Vec<_> = texts
        .into_iter()
        .map(|(text, font, tint, indent)| {
            (ui.painter().layout(text, font, tint, room - indent), tint, indent)
        })
        .collect();
    let written = laid.iter().map(|(galley, ..)| galley.size().y + 2.0).sum::<f32>() - 2.0;
    let below = place.is_narrow && !line.choices.is_empty();
    let inside = if below {
        written + 8.0 + SMALL_HEIGHT
    } else if place.is_narrow {
        written
    } else {
        written.max(PICTURE.y)
    };
    let (rect, label) = ui.allocate_exact_size(vec2(whole, inside + 2.0 * PAD.y), Sense::hover());
    let mut spoken = format!("{}. {}", line.name, line.yours);
    if let Some((file, _)) = &line.file {
        spoken = format!("{spoken}. {file}");
    }
    label.widget_info(|| WidgetInfo::labeled(Role::Label, true, &spoken));
    clip_node(ui, &label);
    let painter = ui.painter().clone();
    // Une seule bordure entre deux lignes.
    let frame = if place.rank == 0 {
        rect
    } else {
        rect.with_min_y(rect.top() - 1.0)
    };
    painter.rect(
        frame,
        if place.rank == 0 { RADIUS_TOUCH } else { 0 },
        palette.field,
        Stroke::new(1.0, palette.border),
        StrokeKind::Inside,
    );
    if !place.is_narrow {
        let top = rect.center().y - PICTURE.y / 2.0;
        let at = Rect::from_min_size(pos2(rect.left() + PAD.x, top), PICTURE);
        picture(&painter, at);
        painter.rect_stroke(at, 0, Stroke::new(1.0, palette.rule), StrokeKind::Outside);
    }
    let left = rect.left() + PAD.x + before;
    let mut top = if place.is_narrow {
        rect.top() + PAD.y
    } else {
        rect.center().y - written / 2.0
    };
    for (galley, tint, indent) in laid {
        if indent > 0.0 {
            let at = pos2(left + 7.0, top + galley.rows[0].height() / 2.0);
            Glyph::Warning.paint_in(&painter, at, 14.0, tint);
        }
        let height = galley.size().y;
        painter.galley(pos2(left + indent, top), galley, tint);
        top += height + 2.0;
    }
    let corner = if below {
        pos2(left, rect.bottom() - PAD.y - SMALL_HEIGHT)
    } else {
        pos2(
            rect.right() - PAD.x - choices,
            rect.center().y - SMALL_HEIGHT / 2.0,
        )
    };
    let id = ui.scope_id().with(place.rank);
    segments(ui, palette, (corner, id), &widths, line, chosen)
}

/// La largeur d'un choix.
fn segment(ui: &Ui, choice: Button) -> f32 {
    let text = choice.text().to_owned();
    let galley = ui
        .painter()
        .layout_no_wrap(text, strong(SMALL), egui::Color32::PLACEHOLDER);
    galley.size().x.ceil() + 24.0
}

/// Les choix d'une ligne, côte à côte, celui qui est pris souligné.
fn segments(
    ui: &mut Ui,
    palette: &Palette,
    (corner, own): (egui::Pos2, egui::Id),
    widths: &[f32],
    line: &Resumed,
    chosen: Option<Button>,
) -> Option<Button> {
    let mut picked = None;
    let mut left = corner.x;
    let mut rings = Vec::new();
    for (choice, width) in line.choices.iter().zip(widths) {
        let rect = Rect::from_min_size(pos2(left, corner.y), vec2(*width, SMALL_HEIGHT));
        left += width;
        let is_chosen = Some(*choice) == chosen;
        let response = ui.interact(rect, own.with(choice.text()), Sense::click());
        let name = format!("{}, {}", choice.text(), line.name);
        response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, is_chosen, &name));
        clip_node(ui, &response);
        if response.gained_focus() {
            response.scroll_to_me(None);
        }
        if response.clicked() {
            picked = Some(*choice);
        }
        let is_lit = is_chosen || response.hovered();
        let (fill, ink) = if is_lit {
            (palette.active, palette.on_active)
        } else {
            (palette.field, palette.ink)
        };
        let painter = ui.painter();
        painter.rect_filled(rect, 0, fill);
        if is_chosen {
            let mark = rect.with_min_y(rect.bottom() - 2.0);
            painter.rect_filled(mark, 0, palette.ink);
        }
        let font = if is_chosen { strong(SMALL) } else { regular(SMALL) };
        let galley = painter.layout_no_wrap(choice.text().to_owned(), font, ink);
        painter.galley(rect.center() - galley.size() / 2.0, galley, ink);
        rings.push((response, rect));
    }
    let painter = ui.painter();
    if let Some((_, first)) = rings.first() {
        let all = Rect::from_min_max(first.min, pos2(left, first.bottom()));
        let line = Stroke::new(1.0, palette.border);
        painter.rect_stroke(all, RADIUS_TOUCH, line, StrokeKind::Inside);
        for (_, rect) in &rings[1..] {
            painter.vline(rect.left(), rect.y_range(), line);
        }
    }
    for (response, rect) in &rings {
        focus_ring(ui, response, *rect, palette);
    }
    picked
}
