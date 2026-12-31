//! La ligne « / » : quelques lettres, Entrée, et l'équipement est posé sous le pointeur (planche 2A).

use crate::bar::EDGE;
use crate::drawings::Drawings;
use crate::theme::{Palette, RADIUS_TOUCH, SMALL, TEXT, regular, shadow, strong};
use crate::widgets::{Field, Glyph, HEIGHT, Keyed, announce, bound, enter_field, panel_frame};
use eframe::egui::{
    self, Align, Align2, CornerRadius, Event, Id, Key, Modifiers, Pos2, RichText, Sense, Stroke, Ui,
    WidgetInfo, accesskit::Role, pos2, vec2,
};
use kyf_app::catalog::{self, DeviceKind};
use kyf_app::tools::Here;
use kyf_scene::Point;

/// Largeur de la ligne.
const WIDTH: f32 = 340.0;
/// Résultats, au plus.
const RESULTS: usize = 6;
/// Hauteur d'un résultat, et côté de son dessin.
const ROW: (f32, f32) = (34.0, 28.0);
/// Hauteur de l'aide.
const FOOT: f32 = 26.0;
/// Marge, puis écart avec le pointeur.
const PAD: f32 = 4.0;
const AWAY: egui::Vec2 = vec2(10.0, 22.0);
/// Ce que le champ demande.
const NAME: &str = "Insérer un équipement";
const HINT: &str = "switch, pare-feu, serveur…";
const NOBODY: &str = "Aucun équipement ne correspond.";

struct Open {
    here: Option<Here>,
    text: String,
    chosen: usize,
    is_new: bool,
}

/// La ligne, ouverte ou non.
#[derive(Default)]
pub struct Insert {
    open: Option<Open>,
}

impl Insert {
    /// Vrai si elle est ouverte.
    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    /// L'ouvre. `text` : ce qui est déjà tapé.
    pub fn open(&mut self, here: Option<Here>, text: String) {
        self.open = Some(Open {
            here,
            text,
            chosen: 0,
            is_new: true,
        });
    }

    /// La ferme. Faux si elle ne l'était pas.
    pub fn close(&mut self) -> bool {
        self.open.take().is_some()
    }

    /// Pose la ligne. `corner` : le coin du plan. Rend le type voulu, et où il se pose.
    pub fn show(
        &mut self,
        ui: &Ui,
        palette: &Palette,
        corner: Pos2,
        drawings: &mut Drawings,
    ) -> Option<(&'static DeviceKind, Option<Point>)> {
        let open = self.open.as_mut()?;
        let screen = ui.max_rect().shrink(EDGE);
        // La place d'une liste pleine : la ligne ne bouge pas pendant que l'on tape.
        let full = vec2(WIDTH, HEIGHT + RESULTS as f32 * ROW.0 + FOOT + 4.0 * PAD);
        let at = match open.here {
            Some(here) => corner + vec2(here.screen.x as f32, here.screen.y as f32) + AWAY,
            None => screen.center() - full / 2.0,
        };
        let at = pos2(
            at.x.min(screen.right() - full.x).max(screen.left()),
            at.y.min(screen.bottom() - full.y).max(screen.top()),
        );
        let frame = panel_frame(palette)
            .stroke(Stroke::new(1.0, palette.border))
            .shadow(shadow(palette))
            .inner_margin(PAD);
        let area = egui::Area::new(Id::unique("Insérer"))
            .accessible_name("Insérer")
            .role(Role::Group)
            .order(egui::Order::Foreground)
            .fixed_pos(at)
            .fade_in(false)
            .show(ui.ctx(), |ui| {
                let content = |ui: &mut Ui| {
                    ui.set_width(WIDTH - 2.0 * PAD - 2.0);
                    ui.spacing_mut().item_spacing.y = 0.0;
                    open.content(ui, palette, drawings)
                };
                let inner = frame.show(ui, content).inner;
                bound(ui);
                inner
            });
        let (wanted, has_keyboard) = area.inner;
        let at = open.here.map(|here| here.plan);
        // Un clic ailleurs la ferme, une autre fenêtre aussi ; sur elle, il choisit, ou ne change rien.
        let is_over = area.response.contains_pointer();
        let is_left = !has_keyboard && !is_over;
        let is_behind = ui.input(|input| input.events.contains(&Event::WindowFocused(false)));
        if wanted.is_some() || is_left || is_behind {
            self.open = None;
        } else if !has_keyboard && ui.memory(|memory| memory.focused().is_none()) {
            ui.memory_mut(|memory| memory.request_focus(field()));
            ui.ctx().request_repaint();
        }
        wanted.map(|kind| (kind, at))
    }
}

impl Open {
    /// Rend le type voulu, puis vrai si le champ a le clavier ou va l'avoir.
    fn content(
        &mut self,
        ui: &mut Ui,
        palette: &Palette,
        drawings: &mut Drawings,
    ) -> (Option<&'static DeviceKind>, bool) {
        let id = field();
        let found = |text: &str| catalog::search(text).take(RESULTS).collect::<Vec<_>>();
        let mut accepted = false;
        let arrives = self.is_new && !ui.is_sizing_pass();
        if arrives {
            // Avant le champ : une lettre tapée à cette image est déjà pour lui.
            self.is_new = false;
            enter_field(ui, id, &self.text, false);
        }
        if ui.memory(|memory| memory.has_focus(id)) {
            // Prises avant le champ, qui s'en servirait pour bouger le curseur.
            let (down, up, enter) = ui.input_mut(|input| {
                (
                    input.consume_key(Modifiers::NONE, Key::ArrowDown),
                    input.consume_key(Modifiers::NONE, Key::ArrowUp),
                    input.consume_key(Modifiers::NONE, Key::Enter),
                )
            });
            let count = found(&self.text).len().max(1);
            if down {
                self.chosen = (self.chosen + 1) % count;
            }
            if up {
                self.chosen = (self.chosen + count - 1) % count;
            }
            accepted = enter;
        }
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), HEIGHT), Sense::hover());
        let field = Field::new(id, NAME).hint(HINT).room(24.0, 58.0).keeps_tab();
        let response = field
            .arrives(arrives)
            .show(ui, palette, rect.shrink(2.0), &mut self.text);
        let slash = pos2(rect.left() + 12.0, rect.center().y);
        let painter = ui.painter();
        painter.text(slash, Align2::LEFT_CENTER, "/", strong(TEXT), palette.ink);
        let escape = Keyed::new(painter, " `Échap`", 12.0, f32::INFINITY, Align::Min);
        let place = pos2(
            rect.right() - 12.0 - escape.size().x,
            rect.center().y - escape.size().y / 2.0,
        );
        escape.paint(painter, palette, place, palette.second);
        if response.changed() {
            self.chosen = 0;
        }
        let found = found(&self.text);
        self.chosen = self.chosen.min(found.len().saturating_sub(1));
        let said = match (found.get(self.chosen), found.len()) {
            (None, _) => NOBODY.to_owned(),
            (Some(kind), 1) => format!("1 équipement, {}", kind.name),
            (Some(kind), count) => format!("{count} équipements, {}", kind.name),
        };
        announce(ui, "found", rect.min, &said);
        ui.add_space(PAD);

        let mut wanted = found.get(self.chosen).copied().filter(|_| accepted);
        let list = ui.scope(|ui| {
            for (rank, kind) in found.iter().enumerate() {
                let is_on = rank == self.chosen;
                let row = row(ui, palette, kind, is_on, drawings);
                if is_on {
                    // Le clavier reste dans le champ : c'est lui qui désigne la ligne retenue.
                    ui.ctx().accesskit_node_builder(id, |node| {
                        node.set_active_descendant(row.id.accesskit_id());
                    });
                }
                if row.clicked() {
                    wanted = Some(*kind);
                }
            }
        });
        ui.ctx().accesskit_node_builder(list.response.id, |node| {
            node.set_role(Role::ListBox);
        });
        if found.is_empty() {
            let text = RichText::new(NOBODY).color(palette.second);
            ui.add_sized(vec2(ui.available_width(), ROW.0), egui::Label::new(text));
        }
        let (foot, _) = ui.allocate_exact_size(vec2(ui.available_width(), FOOT), Sense::hover());
        let place = pos2(foot.left() + 10.0, foot.center().y);
        let pose = if self.here.is_some() {
            "Entrée : poser sous le pointeur"
        } else {
            "Entrée : poser au centre du plan"
        };
        let painter = ui.painter();
        for (glyph, x) in [(Glyph::Up, 6.0), (Glyph::ArrowDown, 18.0)] {
            glyph.paint_in(painter, place + vec2(x, 0.0), 13.0, palette.second);
        }
        let write = |x: f32, text: &str| {
            let at = place + vec2(x, 0.0);
            painter.text(at, Align2::LEFT_CENTER, text, regular(12.0), palette.second)
        };
        let end = write(28.0, "choisir").right() - place.x;
        write(end + 16.0, pose);
        ui.ctx().accesskit_node_builder(id, |node| {
            node.set_description(format!("Flèches haut et bas : choisir. {pose}"));
        });
        if self.is_new {
            ui.ctx().request_repaint();
        }
        let has_keyboard = self.is_new || ui.memory(|memory| memory.has_focus(id));
        (wanted, has_keyboard)
    }
}

/// Le nom du champ pour egui.
fn field() -> Id {
    Id::unique("Insérer").with("champ")
}

/// Un résultat : son dessin et son nom entier.
fn row(
    ui: &mut Ui,
    palette: &Palette,
    kind: &DeviceKind,
    is_on: bool,
    drawings: &mut Drawings,
) -> egui::Response {
    let (height, side) = ROW;
    let size = vec2(ui.available_width(), height);
    let (rect, response) = ui.allocate_exact_size(size, Sense::CLICK);
    response.widget_info(|| WidgetInfo::labeled(Role::ListBoxOption, true, kind.name));
    ui.ctx()
        .accesskit_node_builder(response.id, |node| node.set_selected(is_on));
    let is_lit = is_on || response.hovered();
    let painter = ui.painter();
    if is_lit {
        painter.rect_filled(rect, CornerRadius::same(RADIUS_TOUCH), palette.active);
    }
    let ink = if is_lit { palette.on_active } else { palette.ink };
    drawings.paint(painter, kind.key, pos2(rect.left() + 28.0, rect.center().y), side);
    let font = if is_on { strong(TEXT) } else { regular(TEXT) };
    let place = pos2(rect.left() + 52.0, rect.center().y);
    painter.text(place, Align2::LEFT_CENTER, kind.name, font, ink);
    if is_on {
        let place = pos2(rect.right() - 8.0, rect.center().y);
        painter.text(place, Align2::RIGHT_CENTER, "Entrée", regular(SMALL), ink);
    }
    response
}
