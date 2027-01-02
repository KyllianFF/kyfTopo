//! L'en-tête d'un seul équipement (planche 2T) : son image dans un cadre qui dit son statut, son nom, qui s'écrit sur place, son type,
//! son adresse, et de quoi la copier. Il ne défile pas.

use super::panel::{Row, See};
use super::pieces::Note;
use super::{Ask, Enter, Entry, Properties};
use crate::also;
use crate::bar::drop_down_until;
use crate::canvas::signs;
use crate::catalog::is_repeated;
use crate::drawings::Drawings;
use crate::theme::{Palette, SMALL, regular, strong, written};
use crate::widgets::{Button, Glyph, Line, announce, focus_ring, menu_rule, tip};
use eframe::egui::{
    self, Color32, CursorIcon, FontId, Galley, Id, Rect, Response, Sense, Stroke, TextFormat, Ui, UiBuilder,
    Vec2, WidgetInfo, accesskit::Role, pos2, text::LayoutJob, vec2,
};
use kyf_app::details::{self, DeviceDetails};
use kyf_app::model::ObjectId;
use kyf_app::page_texts;
use kyf_app::shortcuts::{self, Action};
use kyf_scene::font::Face;
use std::sync::Arc;

/// Ce qu'il laisse à gauche, en haut, puis en bas, filet compris ; le côté du cadre, puis entre lui et le nom, entre le type et l'adresse, et au-dessus de
/// ses boutons.
struct Sizes {
    left: f32,
    above: f32,
    below: f32,
    square: f32,
    between: f32,
    apart: f32,
    buttons: f32,
}

const ASIDE: Sizes = Sizes {
    left: 16.0,
    above: 11.0,
    below: 11.0,
    square: 36.0,
    between: 10.0,
    apart: 9.0,
    buttons: 6.0,
};
/// En bas de la fenêtre, il se serre.
const BELOW: Sizes = Sizes {
    left: 12.0,
    above: 7.0,
    below: 8.0,
    square: 30.0,
    between: 8.0,
    apart: 6.0,
    buttons: 8.0,
};
/// Côté de l'image.
const PICTURE: f32 = 27.0;
/// Le nom : sa taille, la hauteur d'une ligne, puis celle du type et de l'adresse.
const NAME: f32 = 14.5;
const LINES: (f32, f32) = (19.0, 18.0);
/// Ce que le champ du nom ajoute au-dessus du texte, qui ne bouge pas, et sa hauteur ; puis ce qui sépare ce champ de l'image, cadre du
/// clavier compris.
const FIELD: (f32, f32) = (3.0, 22.0);
const BESIDE_PICTURE: f32 = 4.0;
/// Côté d'un bouton, ce qui reste à leur droite, et entre le nom et eux.
const BUTTON: f32 = 28.0;
const RIGHT: f32 = 8.0;
const CLEAR: f32 = 6.0;
/// Après l'adresse : la place gardée pour « Copié », où commence le bouton, sa taille, et celle de son dessin.
const KEPT: f32 = 61.0;
const COPY: (f32, Vec2, f32) = (3.0, vec2(20.0, 18.0), 13.0);
/// Combien de secondes se lit « Copié ».
const LASTS: f64 = 1.5;
const COPIED: &str = "Copié";
/// Ce que disent ses boutons.
const RENAME: &str = "Changer le nom";
const MORE: &str = "Actions sur l'équipement";
const CENTER: &str = "Centrer sur la vue";
const LOCKED: &str = "Verrouillé";
const MENU: f32 = 230.0;

/// Ce que l'en-tête garde d'une image à l'autre.
#[derive(Default)]
pub(super) struct Heading {
    /// Le nom s'écrit sur place.
    pub(super) is_open: bool,
    /// L'adresse que l'on vient de copier, et jusqu'à quand cela se lit.
    copied: Option<(String, f64)>,
}

/// Le nom, que l'on clique pour le changer. Un seul : il garde le clavier d'un équipement à l'autre.
pub(super) fn name_id() -> Id {
    Id::unique("Nom de l'en-tête")
}

/// Un texte qui passe à la ligne.
fn lay(ui: &Ui, text: &str, (font, tall): (FontId, f32), color: Color32, width: f32) -> Arc<Galley> {
    let mut job = LayoutJob::default();
    job.wrap.max_width = width.max(1.0);
    let format = TextFormat {
        line_height: Some(tall),
        ..TextFormat::simple(font, color)
    };
    job.append(text, 0.0, format);
    ui.painter().layout_job(job)
}

impl Properties {
    /// Ce que le champ du nom ajoute à gauche de son texte.
    pub(super) fn beside_name(&self) -> f32 {
        let is_below = self.room.is_some_and(|room| room.is_below);
        if is_below { BELOW } else { ASIDE }.between - BESIDE_PICTURE
    }

    /// Fait dire « Copié » une seule fois, et l'oublie quand son temps est passé.
    pub(super) fn say_copied(&mut self, ui: &Ui) {
        let now = ui.input(|input| input.time);
        self.heading.copied.take_if(|(_, until)| now >= *until);
        let copied = self.heading.copied.as_ref();
        if let Some((_, until)) = copied {
            ui.ctx().request_repaint_after_secs((until - now) as f32);
        }
        let said = copied.map_or("", |_| COPIED);
        announce(ui, "adresse copiée", ui.max_rect().min, said);
    }

    /// Le pose en haut de cette place. Rend où il finit, filet compris : un nom long le rend plus haut.
    pub(super) fn heads(
        &mut self,
        ui: &mut Ui,
        see: &See<'_>,
        rect: Rect,
        (device, own): (&ObjectId, &DeviceDetails<'_>),
        asks: &mut Vec<Ask>,
    ) -> f32 {
        let palette = see.palette;
        let Some(known) = see.session.document().device(device) else {
            return rect.top();
        };
        let is_below = self.room.is_some_and(|room| room.is_below);
        let sizes = if is_below { BELOW } else { ASIDE };
        let x = rect.left() + sizes.left + sizes.square + sizes.between;
        let button = |rank: f32| {
            let left = rect.right() - RIGHT - (rank + 1.0) * BUTTON;
            Rect::from_min_size(pos2(left, rect.top() + sizes.buttons), Vec2::splat(BUTTON))
        };
        let (close, more, lock) = (button(0.0), button(1.0), button(2.0));
        let end = if own.locked { lock } else { more }.left() - CLEAR;
        // De côté, le second rang passe sous les boutons.
        let wide = if is_below { end } else { rect.right() - RIGHT } - x;

        let name = lay(ui, &own.title, (strong(NAME), LINES.0), palette.ink, end - x);
        let small = |font| (font, LINES.1);
        let kind = lay(ui, own.kind, small(regular(SMALL)), palette.second, wide);
        let address = own.main.as_ref().map(|main| {
            let (font, kept) = match main.bare {
                Some(_) => (written(Face::Mono, SMALL), KEPT),
                None => (regular(SMALL), 0.0),
            };
            (
                main,
                lay(ui, &main.text, small(font), palette.ink, wide - kept),
                kept,
            )
        });
        // Sans la place des deux et de « Copié », l'adresse descend d'un rang.
        let beside = address.as_ref().map(|(_, text, kept)| {
            let needs = kind.size().x + sizes.apart + text.size().x + kept;
            kind.rows.len() == 1 && text.rows.len() == 1 && needs <= wide
        });
        let under = kind.size().y
            + match (&address, beside) {
                (Some((_, text, _)), Some(false)) => text.size().y,
                _ => 0.0,
            };
        let tall = name.size().y + under;
        let inside = tall.max(sizes.square);
        let top = rect.top() + sizes.above;
        // En bas, le cadre et les textes sont au milieu l'un de l'autre.
        let middle = |own: f32| if is_below { (inside - own) / 2.0 } else { 0.0 };
        let at = pos2(x, (top + middle(tall)).round());
        let corner = pos2(rect.left() + sizes.left, (top + middle(sizes.square)).round());

        let square = Rect::from_min_size(corner, Vec2::splat(sizes.square));
        let status = details::status_of(known);
        signs::frame(ui.painter(), palette, square, status);
        self.picture(ui, &known.kind, square.center());
        // La pastille se pose sur l'image.
        signs::badge(ui.painter(), palette, square, status);
        let word = details::status_name(status);
        let node = ui.interact(square, ui.scope_id().with("statut"), Sense::hover());
        node.widget_info(|| WidgetInfo::labeled(Role::Image, true, word));
        node.on_hover_text(word);

        let titled = Rect::from_min_size(at, vec2(end - x, tall));
        let node = ui.interact(titled, ui.scope_id().with("titre"), Sense::hover());
        let mut spoken = format!("{}, {}", own.title, own.kind);
        if let Some(main) = &own.main {
            spoken = format!("{spoken}, {}", main.text);
        }
        if own.locked {
            spoken += ", verrouillé";
        }
        node.widget_info(|| WidgetInfo::labeled(Role::Heading, true, &spoken));

        let bottom = at.y + name.size().y;
        let notes = self.named(ui, see, (device, &known.name), (at, end, name), asks);

        ui.painter()
            .galley(pos2(x, bottom), Arc::clone(&kind), palette.second);
        if let Some((main, text, _)) = address {
            let from = if beside == Some(true) {
                pos2(x + kind.size().x + sizes.apart, bottom)
            } else {
                pos2(x, bottom + kind.size().y)
            };
            let place = Rect::from_min_size(from, text.size());
            let last = text.rows.last().map_or(0.0, |row| row.rect().width());
            ui.painter().galley(from, text, palette.ink);
            if let Some(bare) = &main.bare {
                self.copies(ui, palette, bare, (place, last));
            }
        }

        if own.locked {
            Glyph::Lock.paint_in(ui.painter(), lock.center(), 14.0, palette.second);
            let node = ui.interact(lock, ui.scope_id().with("cadenas"), Sense::hover());
            node.on_hover_text(LOCKED);
        }
        self.more(ui, see, more, (MORE, Some((device, own.locked))), asks);
        self.closes(ui, palette, close, asks);

        let mut low = top + inside + sizes.below;
        if !notes.is_empty() {
            let place = Rect::from_min_max(
                pos2(x, at.y + tall + CLEAR),
                rect.right_bottom() - vec2(RIGHT, 0.0),
            );
            let mut child = ui.new_child(UiBuilder::new().max_rect(place));
            for note in &notes {
                note.show(&mut child, palette);
            }
            low = low.max(child.min_rect().bottom() + sizes.below);
        }
        let line = Stroke::new(1.0, palette.outline);
        ui.painter().hline(rect.x_range(), low - 0.5, line);
        low
    }

    /// Le nom : un clic, Entrée ou F2 le change sur place, avec les règles du champ « Nom ». Rend ce qu'il faut en dire dessous.
    fn named(
        &mut self,
        ui: &mut Ui,
        see: &See<'_>,
        (device, value): (&ObjectId, &str),
        (at, end, name): (egui::Pos2, f32, Arc<Galley>),
        asks: &mut Vec<Ask>,
    ) -> Vec<Note> {
        let (palette, changes) = (see.palette, see.session.changes());
        let comes = self.enters == Some(Enter::Own(Entry::Title));
        // Si le clavier arrive au premier champ du corps, le nom se referme.
        let stays = self.heading.is_open && self.enters != Some(Enter::First);
        self.heading.is_open = changes && (stays || comes);
        if self.heading.is_open {
            let (aside, (above, tall)) = (self.beside_name(), FIELD);
            let corner = at - vec2(aside, above);
            let place = Rect::from_min_max(corner, pos2(end, corner.y + tall));
            let row = Row {
                device,
                field: Entry::Title,
                name: Entry::Title.label(),
                value,
                hint: "",
                font: strong(NAME),
            };
            let (response, notes) = self.plain_input(ui, see, &row, place, Vec::new(), asks);
            if !notes.is_empty() {
                let text: Vec<String> = notes.iter().map(Note::text).collect();
                ui.ctx()
                    .accesskit_node_builder(response.id, |node| node.set_description(text.join(" ")));
                // Il est déjà sous les yeux : rien n'a à défiler.
                self.explains = false;
            }
            if !response.has_focus() && !ui.is_sizing_pass() && self.active.is_none() {
                // Quitté : ce qui était tapé est déjà demandé.
                self.heading.is_open = false;
                ui.ctx().request_repaint();
            }
            return notes;
        }
        let place = Rect::from_min_size(at, name.size()).expand2(vec2(FIELD.0, 2.0));
        if changes {
            let id = name_id();
            let response = ui.interact(place, id, Sense::click());
            self.own.push(id);
            response.widget_info(|| WidgetInfo::labeled(Role::Button, true, RENAME));
            if self.enters == Some(Enter::At(id)) && !ui.is_sizing_pass() {
                self.enters = None;
                response.request_focus();
            }
            if response.hovered() {
                palette.hover(ui.painter(), place);
            }
            focus_ring(ui, &response, place.shrink(1.0), palette);
            let response = tip(ui, response, "Changer le nom (F2)").on_hover_cursor(CursorIcon::Text);
            if response.clicked() && !is_repeated(ui) {
                self.enters = Some(Enter::Own(Entry::Title));
                ui.ctx().request_repaint();
            }
        }
        ui.painter().galley(at, name, palette.ink);
        Vec::new()
    }

    /// « Copier », après l'adresse : il se montre au survol et au clavier. Puis « Copié », à la même place. `last` : où finit son dernier
    /// rang.
    fn copies(&mut self, ui: &mut Ui, palette: &Palette, bare: &str, (address, last): (Rect, f32)) {
        let (after, size, side) = COPY;
        let corner = pos2(address.left() + last + after, address.bottom() - LINES.1);
        let place = Rect::from_min_size(corner, size);
        // Une cible assez grande pour le doigt, sans passer sur le nom.
        let target = Rect::from_min_size(corner - vec2(2.0, 0.0), vec2(24.0, 24.0));
        let spoken = format!("Copier {bare}");
        let response = ui.interact(target, ui.scope_id().with("copier"), Sense::click());
        self.own.push(response.id);
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &spoken));
        let is_over = ui.rect_contains_pointer(address.union(target));
        let center = pos2(corner.x + size.x / 2.0, place.center().y);
        let is_done = self.heading.copied.as_ref().is_some_and(|(own, _)| own == bare);
        let mut ring = place;
        if is_done {
            let word = ui
                .painter()
                .layout_no_wrap(COPIED.to_owned(), regular(SMALL), palette.ink);
            let left = corner.x + 3.0 + side + 4.0;
            ring.max.x = left + word.size().x + 3.0;
            let sign = pos2(corner.x + 3.0 + side / 2.0, center.y);
            Glyph::Check.paint_in(ui.painter(), sign, side, palette.ink);
            let at = pos2(left, center.y - word.size().y / 2.0);
            ui.painter().galley(at, word, palette.ink);
        } else if is_over || response.has_focus() {
            let ink = if response.hovered() {
                palette.hover(ui.painter(), place);
                palette.ink
            } else {
                palette.second
            };
            Glyph::Copy.paint_in(ui.painter(), center, side, ink);
        }
        focus_ring(ui, &response, ring, palette);
        let response = tip(ui, response, &spoken);
        if response.clicked() && !is_repeated(ui) {
            ui.ctx().copy_text(bare.to_owned());
            let until = ui.input(|input| input.time) + LASTS;
            self.heading.copied = Some((bare.to_owned(), until));
            ui.ctx().request_repaint();
        }
    }

    /// La croix.
    pub(super) fn closes(&mut self, ui: &mut Ui, palette: &Palette, place: Rect, asks: &mut Vec<Ask>) {
        let mut child = ui.new_child(UiBuilder::new().max_rect(place));
        let button = Button::glyph(super::panel::CLOSE, Glyph::Close).tip("Fermer (Échap)");
        let button = button.height(place.height()).width(place.width());
        let button = button.show(&mut child, palette);
        self.own.push(button.id);
        if button.clicked() {
            let by_key = !ui.input(|input| input.pointer.any_released());
            asks.push(Ask::Close { by_key });
        }
    }

    /// « ··· ». `single` : l'équipement, et s'il est verrouillé ; sinon, c'est un câble ou une relation.
    pub(super) fn more(
        &mut self,
        ui: &mut Ui,
        see: &See<'_>,
        place: Rect,
        (name, single): (&str, Option<(&ObjectId, bool)>),
        asks: &mut Vec<Ask>,
    ) -> Response {
        let palette = see.palette;
        let mut child = ui.new_child(UiBuilder::new().max_rect(place));
        let button = Button::glyph(name, Glyph::More)
            .height(place.height())
            .width(place.width());
        let button = button.show(&mut child, palette);
        self.own.push(button.id);
        let target = see.session.selection();
        drop_down_until(&button, palette, name, also::closes(ui), |ui| {
            let is_ready = see.session.changes();
            if single.is_some()
                && let Some(page) = also::inside(ui, palette, see.session, target, MENU)
            {
                asks.extend(page.map(Ask::Also));
                return;
            }
            if let Some((device, locked)) = single {
                // Il ne change que la vue : il reste en lecture seule.
                let line = Line::new(Role::MenuItem, CENTER, MENU);
                if line.show(ui, palette).clicked() {
                    asks.push(Ask::Center(device.clone()));
                }
                let text = if locked {
                    "Déverrouiller sa place"
                } else {
                    "Verrouiller sa place"
                };
                let line = Line::new(Role::MenuItem, text, MENU).enabled(is_ready);
                if line.show(ui, palette).clicked() {
                    asks.push(Ask::Lock(!locked));
                }
                menu_rule(ui, palette, MENU);
                if is_ready {
                    let page = also::line(ui, palette, see.session, target, MENU);
                    asks.extend(page.map(Ask::Also));
                    menu_rule(ui, palette, MENU);
                }
            }
            // Un câble seul ne se copie pas.
            let copies: &[Action] = if single.is_some() {
                &[Action::Copy, Action::Duplicate]
            } else {
                &[]
            };
            for &action in copies {
                let (name, key) =
                    shortcuts::of(action).map_or(("", String::new()), |line| (line.name, line.key()));
                let line = Line::new(Role::MenuItem, name, MENU).key(&key);
                let line = line.enabled(is_ready || action == Action::Copy);
                if line.show(ui, palette).clicked() {
                    asks.push(Ask::Do(action));
                }
            }
            if single.is_some() {
                menu_rule(ui, palette, MENU);
            }
            let key = crate::bar::key(Action::Delete);
            let is_elsewhere = also::is_elsewhere(see.session, target);
            let name = if is_elsewhere {
                page_texts::LEAVE
            } else {
                "Retirer"
            };
            let line = Line::new(Role::MenuItem, name, MENU).key(&key).alert();
            if line.enabled(is_ready).show(ui, palette).clicked() {
                asks.push(Ask::Do(Action::Delete));
            }
            if is_elsewhere {
                let line = Line::new(Role::MenuItem, page_texts::ERASE, MENU).alert();
                if line.enabled(is_ready).show(ui, palette).clicked() {
                    asks.push(Ask::Erase);
                }
            }
        });
        button
    }

    /// L'image de l'équipement, au milieu de son cadre.
    fn picture(&mut self, ui: &Ui, kind: &str, center: egui::Pos2) {
        if self.picture.as_ref().is_none_or(|(own, _)| own != kind) {
            self.picture = Some((kind.to_owned(), Drawings::new([kind])));
        }
        let Some((_, drawings)) = &mut self.picture else {
            return;
        };
        let side = f64::from(PICTURE * ui.ctx().pixels_per_point());
        drawings.begin([side; 3], false);
        drawings.paint(ui.painter(), kind, center, PICTURE);
        if drawings.late() {
            ui.ctx().request_repaint();
        }
    }
}
