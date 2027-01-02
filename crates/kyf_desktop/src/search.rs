//! La recherche d'un équipement, par son nom ou son adresse. Elle s'ouvre sous la loupe de la barre de titre.

use crate::bar::{EDGE, menu_frame};
use crate::strip;
use crate::theme::Palette;
use crate::widgets::{Button, Field, Glyph, HEIGHT, Line, MOST_SEARCHED, announce, bound, enter_field};
use eframe::egui::{
    self, Id, Key, Modifiers, Rect, RichText, Sense, Ui, UiBuilder, accesskit::Role, pos2, vec2,
};
use kyf_app::model::ObjectId;
use kyf_app::plan::Version;
use kyf_app::session::Session;
use kyf_app::{area_texts, note_texts};

/// Résultats montrés.
const RESULTS: usize = 8;
/// Les zones montrées au moins, s'il y en a autant.
const AREAS: usize = 3;
/// Quand rien ne correspond.
const NOBODY: &str = "Aucun équipement trouvé";
/// Ce que le champ demande.
pub const NAME: &str = "Chercher un équipement";
/// Largeur du champ et des résultats, au plus.
const WIDTH: f32 = 290.0;
/// Marges et tour du panneau, des deux côtés.
const AROUND: f32 = 10.0;
/// Entre la barre de titre et le panneau.
const UNDER: f32 = 6.0;

/// Ce qui est cherché.
#[derive(Default)]
pub struct Search {
    is_open: bool,
    /// Le champ prend le clavier à la prochaine image. Vrai : son texte est choisi, et ce que l'on tape le remplace.
    arrives: Option<bool>,
    text: String,
    chosen: usize,
    /// Où est le panneau.
    place: Option<Rect>,
    /// Ce qui y prend le clavier.
    ids: Vec<Id>,
    /// Les notes trouvées, pour ce schéma et ce texte : une note est longue, et ne se relit pas à chaque image.
    notes: Option<(Version, String, Vec<Found>)>,
}

impl Search {
    fn notes(&mut self, session: &Session) -> Vec<Found> {
        let version = session.version();
        let known = self.notes.take();
        let known = known.filter(|(own, text, _)| *own == version && *text == self.text);
        let (_, _, all) = self.notes.insert(known.unwrap_or_else(|| {
            let found = session.search_notes(&self.text, usize::MAX).into_iter();
            let found = found.map(|found| {
                let kind = note_texts::kind_of(found.note.kind);
                (found.note.id.clone(), found.line, kind)
            });
            (version, self.text.clone(), found.collect())
        }));
        all.clone()
    }

    /// Le texte cherché.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Vrai si le champ se voit.
    pub fn is_open(&self) -> bool {
        self.is_open
    }

    /// Vrai si cet objet d'egui est dans son panneau.
    pub fn holds(&self, id: Id) -> bool {
        self.is_open && self.ids.contains(&id)
    }

    /// Ouvre le champ. Déjà ouvert, il reprend le clavier, et ce qui y est écrit est choisi. `typed` : ce qui a été tapé à la même image.
    pub fn open(&mut self, typed: &str) {
        if !typed.is_empty() {
            (self.text, self.chosen) = (typed.to_owned(), 0);
        }
        (self.is_open, self.arrives) = (true, Some(typed.is_empty()));
    }

    /// Ferme et vide la recherche. Faux si elle l'était déjà.
    pub fn close(&mut self) -> bool {
        std::mem::take(self).is_open
    }

    /// Pose le champ sous la loupe, et ses résultats dessous. Un clic ailleurs la ferme. Rend l'équipement voulu.
    pub fn show(
        &mut self,
        ui: &Ui,
        palette: &Palette,
        loupe: Option<Rect>,
        session: &Session,
    ) -> Option<ObjectId> {
        // La loupe elle-même ouvre et ferme : elle n'est pas « ailleurs ».
        let press = ui.input(|input| {
            let is_new = input.pointer.any_pressed();
            input.pointer.interact_pos().filter(|_| is_new)
        });
        let is_beside = |at| {
            ![self.place, loupe]
                .into_iter()
                .flatten()
                .any(|place| place.contains(at))
        };
        if press.is_some_and(is_beside) {
            self.close();
        }
        if !self.is_open {
            return None;
        }
        let all = ui.max_rect();
        let width = WIDTH.min(all.width() - 2.0 * EDGE - AROUND).max(0.0);
        let whole = width + AROUND;
        let right = loupe.map_or(all.right(), |loupe| loupe.right());
        let left = (right - whole).clamp(
            all.left() + EDGE,
            (all.right() - EDGE - whole).max(all.left() + EDGE),
        );
        let mut wanted = None;
        let area = egui::Area::new(Id::unique("Recherche"))
            .accessible_name("Recherche")
            .role(Role::Search)
            .order(egui::Order::Foreground)
            .fixed_pos(pos2(left, all.top() + strip::HEIGHT + UNDER))
            .fade_in(false)
            .show(ui.ctx(), |ui| {
                menu_frame(palette).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    wanted = self.content(ui, palette, width, session);
                });
                bound(ui);
            });
        if self.is_open {
            self.place = Some(area.response.rect);
        }
        wanted
    }

    fn content(&mut self, ui: &mut Ui, palette: &Palette, width: f32, session: &Session) -> Option<ObjectId> {
        let id = Id::unique("Champ de la recherche");
        self.ids = vec![id];
        // À la première image, egui mesure sans rien montrer : un champ n'y garde pas le clavier.
        let arrives = self.arrives.take_if(|_| !ui.is_sizing_pass());
        if let Some(all) = arrives {
            enter_field(ui, id, &self.text, all);
        }
        let (rect, _) = ui.allocate_exact_size(vec2(width, HEIGHT), Sense::hover());
        let has_text = !self.text.trim().is_empty();
        let mut accepted = false;
        if has_text && ui.memory(|memory| memory.has_focus(id)) {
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
            .most(MOST_SEARCHED)
            .room(32.0, if has_text { HEIGHT } else { 8.0 })
            .arrives(arrives.is_some());
        let response = field.show(ui, palette, rect.shrink(1.0), &mut self.text);
        let place = pos2(rect.left() + 18.0, rect.center().y);
        Glyph::Search.paint(ui.painter(), place, palette.second);
        ui.ctx().accesskit_node_builder(id, |node| {
            node.set_description(
                "Par son nom ou son adresse. Une zone : par son nom. Une note : par son texte".to_owned(),
            );
        });
        if response.changed() {
            self.chosen = 0;
        }
        let found = session.search(&self.text, usize::MAX);
        let areas = session.search_areas(&self.text, usize::MAX);
        let notes = self.notes(session);
        let counts = [found.len(), areas.len(), notes.len()];
        let others = counts[1] + counts[2];
        // Les zones et les notes gardent leur place au bas d'une longue liste.
        let kept = others.min(RESULTS.saturating_sub(counts[0]).max(AREAS));
        let areas = areas.into_iter().map(|found| {
            let kind = area_texts::kind(found.area.kind).to_owned();
            let name = area_texts::name(found.area).to_owned();
            (found.area.id.clone(), name, kind)
        });

        let areas = areas.chain(notes).take(kept);
        // Le nom, puis l'adresse trouvée, ou sinon la sienne.
        let found: Vec<(ObjectId, String, String)> = found
            .into_iter()
            .take(RESULTS - kept)
            .map(|found| {
                let device = found.device;
                let address = found.address.or(device.shown_address()).unwrap_or_default();
                (device.id.clone(), device.name.clone(), address.to_owned())
            })
            .chain(areas)
            .collect();
        let text = if has_text {
            said(&found, counts)
        } else {
            String::new()
        };
        announce(ui, "found", rect.min, &text);
        if !has_text {
            return None;
        }

        let clear = Rect::from_min_size(pos2(rect.right() - HEIGHT, rect.top()), vec2(HEIGHT, HEIGHT));
        let mut child = ui.new_child(UiBuilder::new().max_rect(clear.shrink(3.0)));
        let clear = Button::glyph("Effacer la recherche", Glyph::Close).small();
        let clear = clear.show(&mut child, palette);
        self.ids.push(clear.id);
        if clear.clicked() {
            self.text.clear();
            self.open("");
            ui.ctx().request_repaint();
            return None;
        }

        self.chosen = self.chosen.min(found.len().saturating_sub(1));
        let mut wanted = found
            .get(self.chosen)
            .filter(|_| accepted)
            .map(|(id, ..)| id.clone());
        ui.add_space(4.0);
        let list = UiBuilder::new()
            .scope_id(Id::unique("Équipements trouvés"))
            .accessibility_role(Role::ListBox)
            .accessibility_label("Équipements trouvés");
        ui.scope_builder(list, |ui| {
            if found.is_empty() {
                ui.add_sized(
                    vec2(width, 30.0),
                    egui::Label::new(RichText::new(NOBODY).color(palette.second)),
                );
            }
            for (rank, (device, name, address)) in found.iter().enumerate() {
                let on = rank == self.chosen;
                let mut line = Line::new(Role::ListBoxOption, name, width).on(on);
                if !address.is_empty() {
                    line = line.note(address);
                }
                let row = line.show(ui, palette);
                self.ids.push(row.id);
                if on {
                    // Le clavier reste dans le champ : c'est lui qui désigne la ligne retenue.
                    ui.ctx().accesskit_node_builder(id, |node| {
                        node.set_active_descendant(row.id.accesskit_id());
                    });
                }
                if row.clicked() {
                    wanted = Some(device.clone());
                }
            }
        });
        wanted
    }
}

/// Un résultat : ce qu'il désigne, son nom, et ce qui le distingue.
type Found = (ObjectId, String, String);

/// Ce que la recherche a trouvé, en une phrase : le nombre, puis la première ligne.
fn said(found: &[(ObjectId, String, String)], counts: [usize; 3]) -> String {
    let total: usize = counts.iter().sum();
    let Some((_, name, address)) = found.first() else {
        return NOBODY.to_owned();
    };
    let first = if address.is_empty() {
        name.clone()
    } else {
        format!("{name}, {address}")
    };
    let (one, many) = match counts {
        [_, 0, 0] => ("équipement", "équipements"),
        [0, _, 0] => ("zone", "zones"),
        [0, 0, _] => ("note", "notes"),
        _ => ("résultat", "résultats"),
    };
    match found.len() {
        1 => format!("1 {one}, {first}"),
        shown if total > shown => format!("{shown} {many} sur {total}, {first}"),
        _ => format!("{total} {many}, {first}"),
    }
}
