//! La recherche d'un équipement, par son nom ou son adresse.

use crate::theme::Palette;
use crate::widgets::{Button, Field, Glyph, HEIGHT, Line, announce, bound, panel_frame};
use eframe::egui::{self, Key, Modifiers, Rect, RichText, Sense, Stroke, Ui, accesskit::Role, pos2, vec2};
use kyf_app::model::ObjectId;
use kyf_app::session::Session;

/// Résultats montrés.
const RESULTS: usize = 8;
/// Quand rien ne correspond.
const NOBODY: &str = "Aucun équipement trouvé";
/// Ce que le champ demande.
pub const NAME: &str = "Chercher un équipement";

/// Ce qui est cherché.
#[derive(Default)]
pub struct Search {
    text: String,
    chosen: usize,
}

impl Search {
    /// Le texte cherché.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Vide la recherche. Faux si elle l'était déjà.
    pub fn close(&mut self) -> bool {
        !std::mem::take(self).text.is_empty()
    }

    /// Pose le champ, et ses résultats dessous. Rend l'équipement voulu.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        palette: &Palette,
        width: f32,
        session: &Session,
    ) -> Option<ObjectId> {
        let (rect, _) = ui.allocate_exact_size(vec2(width, HEIGHT), Sense::hover());
        // Un enfant à part : ce qu’on y pose ne décale pas le bouton suivant.
        let ui = &mut ui.new_child(egui::UiBuilder::new().max_rect(rect));
        let id = ui.scope_id().with("search");
        let open = !self.text.trim().is_empty();
        let mut accepted = false;
        if open && ui.memory(|memory| memory.has_focus(id)) {
            // Prises avant le champ, qui s'en servirait pour bouger le curseur.
            let (down, up, enter) = ui.input_mut(|input| {
                (
                    input.consume_key(Modifiers::NONE, Key::ArrowDown),
                    input.consume_key(Modifiers::NONE, Key::ArrowUp),
                    input.consume_key(Modifiers::NONE, Key::Enter),
                )
            });
            if down {
                self.chosen += 1;
            }
            if up {
                self.chosen = self.chosen.saturating_sub(1);
            }
            accepted = enter;
        }

        let field = Field::new(id, NAME)
            .hint(NAME)
            .room(32.0, if open { HEIGHT } else { 8.0 });
        let response = field.show(ui, palette, rect, &mut self.text);
        let place = pos2(rect.left() + 18.0, rect.center().y);
        Glyph::Search.paint(ui.painter(), place, palette.second);
        ui.ctx().accesskit_node_builder(id, |node| {
            node.set_description("Par son nom ou son adresse".to_owned());
        });
        if response.changed() {
            self.chosen = 0;
        }
        let found = session.search(&self.text, usize::MAX);
        let total = found.len();
        let found: Vec<(ObjectId, String)> = found
            .into_iter()
            .take(RESULTS)
            .map(|found| {
                let name = &found.device.name;
                // Trouvé par son adresse : elle dit pourquoi il est là.
                let text = found
                    .address
                    .map_or_else(|| name.clone(), |address| format!("{name} · {address}"));
                (found.device.id.clone(), text)
            })
            .collect();
        let text = if open { said(&found, total) } else { String::new() };
        announce(ui, "found", rect.min, &text);
        if !open {
            return None;
        }

        let clear = Rect::from_min_size(pos2(rect.right() - HEIGHT, rect.top()), vec2(HEIGHT, HEIGHT));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(clear));
        let clear = Button::glyph("Effacer la recherche", Glyph::Close).show(&mut child, palette);
        if clear.clicked() {
            self.close();
            return None;
        }

        self.chosen = self.chosen.min(found.len().saturating_sub(1));
        let mut wanted = found
            .get(self.chosen)
            .filter(|_| accepted)
            .map(|(id, _)| id.clone());
        egui::Area::new(ui.scope_id().with("results"))
            .accessible_name("Équipements trouvés")
            .role(Role::ListBox)
            .order(egui::Order::Foreground)
            .fixed_pos(pos2(rect.left(), rect.bottom() + 9.0))
            .fade_in(false)
            .show(ui.ctx(), |ui| {
                panel_frame(palette)
                    .stroke(Stroke::new(1.0, palette.border))
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        if found.is_empty() {
                            ui.add_sized(
                                vec2(width - 10.0, 30.0),
                                egui::Label::new(RichText::new(NOBODY).color(palette.second)),
                            );
                        }
                        for (rank, (device, name)) in found.iter().enumerate() {
                            let on = rank == self.chosen;
                            let line = Line::new(Role::ListBoxOption, name, width - 10.0).on(on);
                            let row = line.show(ui, palette);
                            if on {
                                // Le focus reste dans le champ : c'est lui qui désigne la ligne retenue.
                                ui.ctx().accesskit_node_builder(id, |node| {
                                    node.set_active_descendant(row.id.accesskit_id());
                                });
                            }
                            if row.clicked() {
                                wanted = Some(device.clone());
                            }
                        }
                    });
                bound(ui);
            });
        wanted
    }
}

/// Ce que la recherche a trouvé, en une phrase : le nombre, puis la première ligne.
fn said(found: &[(ObjectId, String)], total: usize) -> String {
    match found {
        [] => NOBODY.to_owned(),
        [(_, name)] => format!("1 équipement, {name}"),
        [(_, name), ..] if total > found.len() => {
            format!("{} équipements sur {total}, {name}", found.len())
        }
        [(_, name), ..] => format!("{total} équipements, {name}"),
    }
}
