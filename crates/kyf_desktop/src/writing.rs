//! Un texte ou une note que l'on écrit, à sa place sur le plan (planche 2L) : Entrée va à la ligne, Ctrl+Entrée ou un clic ailleurs termine,
//! Échap rend l'ancien texte.

use crate::canvas::signs;
use crate::theme::{self, Palette, RADIUS_TOUCH, SMALL, background, regular};
use crate::widgets::{announce, catch_up_in, enter_field_in};
use eframe::egui::text::LayoutJob;
use eframe::egui::{
    self, Align, Align2, Context, CornerRadius, Event, EventFilter, FontId, Frame, Id, Key, Margin, Pos2,
    Rect, Sense, Stroke, StrokeKind, TextBuffer, Ui, UiBuilder, accesskit::Role, pos2,
    text_edit::TextEditState, vec2,
};
use kyf_app::files::Work;
use kyf_app::model::{MAX_NOTE, ObjectId, pasted};
use kyf_app::note_texts::{self, FIELD};
use kyf_app::session::{Pen, Session};
use kyf_scene::note::{MIN_SCALE, NoteFrame, advance};

/// Le cadre de ce que l'on écrit, et ce qui le sépare de la note.
const LINE: f32 = 2.0;
/// Entre la note et le compte des signes.
const UNDER: f32 = 5.0;
/// Ce qui reste entre la note et le bord de la fenêtre.
const EDGE: f32 = 6.0;
/// Le moins de lignes que montre une fenêtre basse.
const LEAST: f32 = 40.0;

/// Ce qui se passe ensuite.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Then {
    /// Le clavier revient à la note.
    Back,
    /// Un clic ailleurs : il n'y revient pas.
    Leave,
}

/// Un texte terminé.
#[derive(Clone, Debug, PartialEq)]
pub struct Written {
    pub pen: Pen,
    pub text: String,
    pub then: Then,
    /// Le schéma et la page où il a commencé.
    pub home: Home,
}

/// Le schéma et la page où l'on écrit.
pub type Home = (Option<Work>, Option<ObjectId>);

struct Editing {
    pen: Pen,
    text: String,
    /// Le texte du schéma.
    value: String,
    home: Home,
    /// Le champ vient de s'ouvrir, et n'a pas encore été montré.
    is_new: bool,
    /// Montré à cette image, ou ouvert depuis.
    is_shown: bool,
    /// Sa place.
    field: Rect,
}

/// Le texte que l'on écrit, s'il y en a un.
#[derive(Default)]
pub struct Writing {
    editing: Option<Editing>,
    /// Un collage trop long, à dire : ce qu'aurait eu la note.
    too_long: Option<usize>,
}

/// Le champ, pour lui rendre le clavier.
pub fn id() -> Id {
    Id::unique("Texte sur le plan")
}

fn signs_of(text: &str) -> usize {
    text.chars().count()
}

impl Writing {
    /// Vrai si l'on écrit.
    pub fn is_open(&self) -> bool {
        self.editing.is_some()
    }

    /// Vrai si le texte a changé.
    pub fn is_typing(&self) -> bool {
        self.editing
            .as_ref()
            .is_some_and(|editing| editing.text != editing.value)
    }

    /// Sa place dans la fenêtre.
    pub fn place(&self) -> Option<Rect> {
        self.editing.as_ref().map(|editing| editing.field)
    }

    /// Ce qu'aurait eu la note, si l'on vient de coller trop. À dire une fois.
    pub fn take_refused(&mut self) -> Option<usize> {
        self.too_long.take()
    }

    /// Ouvre le champ, le curseur à la fin. Ce qui reste à lire de cette image est pour lui.
    pub fn open(&mut self, ctx: &Context, pen: Pen, text: String, home: Home) {
        enter_field_in(ctx, id(), &text, false);
        self.editing = Some(Editing {
            pen,
            value: text.clone(),
            text,
            home,
            is_new: true,
            is_shown: true,
            field: Rect::NOTHING,
        });
        self.absorb(ctx);
    }

    /// Prend ce qui se tape tant que le champ n'est pas à l'écran.
    fn absorb(&mut self, ctx: &Context) {
        self.guard(ctx);
        let events = ctx.input_mut(|input| {
            let is_typed = |event: &Event| {
                matches!(
                    event,
                    Event::Text(_) | Event::Paste(_) | Event::Key { pressed: true, .. }
                )
            };
            let (typed, rest): (Vec<_>, Vec<_>) =
                std::mem::take(&mut input.events).into_iter().partition(is_typed);
            input.events = rest;
            typed
        });
        self.catch_up(ctx, &events);
        if let Some(editing) = &self.editing {
            enter_field_in(ctx, id(), &editing.text, false);
        }
    }

    /// Écrit ce que le champ ne verra pas.
    fn catch_up(&mut self, ctx: &Context, events: &[Event]) {
        if let Some(editing) = &mut self.editing {
            catch_up_in(ctx, (id(), true), &mut editing.text, None, MAX_NOTE, events);
        }
    }

    /// Retire des événements ce qui ne tiendrait pas dans la note : le champ en couperait la fin sans rien dire.
    pub fn guard(&mut self, ctx: &Context) {
        let Some(editing) = &self.editing else {
            return;
        };
        let state = TextEditState::load(ctx, id());
        let chosen = state.and_then(|state| state.cursor.char_range());
        let chosen = chosen.map_or(0, |chosen| {
            let [start, end] = chosen.sorted_cursors();
            end.index.0 - start.index.0
        });
        // Ce qui est choisi sera remplacé.
        let mut count = signs_of(&editing.text).saturating_sub(chosen);
        let mut refused = None;
        ctx.input_mut(|input| {
            input.events.retain_mut(|event| {
                // Ce qui se colle prend tout de suite la forme qui se garde : le compte est le bon, et rien ne change à la fin.
                if let Event::Paste(text) = event {
                    *text = pasted(text, MAX_NOTE.saturating_sub(count));
                }
                let (Event::Paste(text) | Event::Text(text)) = event else {
                    return true;
                };
                if text.contains('\r') {
                    *text = text.replace("\r\n", "\n").replace('\r', "\n");
                }
                let added = signs_of(text);
                // Une lettre de trop, à la limite : le champ la refuse, et le compte sous la note le dit déjà.
                if added > 1 && count + added > MAX_NOTE {
                    refused = Some(count + added);
                    return false;
                }
                count += added;
                true
            });
        });
        if refused.is_some() {
            self.too_long = refused;
            ctx.request_repaint();
        }
    }

    /// Referme le champ sans rien écrire. Rend la note reprise ; `Some(None)` : elle n'était pas encore posée.
    pub fn close(&mut self) -> Option<Option<ObjectId>> {
        self.editing.take().map(|editing| editing.pen.note)
    }

    /// Ferme le champ, avec ce qui est tapé dans les `count` premiers événements de cette image.
    pub fn leave(&mut self, ctx: &Context, count: usize) -> Option<Written> {
        self.guard(ctx);
        let events: Vec<Event> = ctx.input(|input| input.events.iter().take(count).cloned().collect());
        self.catch_up(ctx, &events);
        self.end(Then::Leave)
    }

    fn end(&mut self, then: Then) -> Option<Written> {
        let editing = self.editing.take()?;
        Some(Written {
            pen: editing.pen,
            text: editing.text,
            then,
            home: editing.home,
        })
    }

    /// À donner avant que le plan ne voie le clic : appuyer ailleurs termine.
    pub fn left(&mut self, ui: &Ui) -> Option<Written> {
        let field = self.editing.as_ref()?.field;
        let away = ui.input(|input| {
            input.events.iter().position(|event| {
                let Event::PointerButton { pos, pressed, .. } = event else {
                    return false;
                };
                *pressed && !field.contains(*pos)
            })
        });
        self.leave(ui.ctx(), away?)
    }

    /// À la fin d'une image : un champ qui n'a plus sa place se ferme, et son texte se garde.
    pub fn sweep(&mut self, ctx: &Context) -> Option<Written> {
        let is_shown = std::mem::take(&mut self.editing.as_mut()?.is_shown);
        if is_shown {
            None
        } else {
            self.leave(ctx, usize::MAX)
        }
    }

    /// Ctrl+Entrée et Tab terminent, avec ce qui est tapé juste avant elles.
    fn keys(&mut self, ctx: &Context) -> Option<Written> {
        let is_new = self.editing.as_ref()?.is_new;
        if !is_new && !ctx.memory(|memory| memory.has_focus(id())) {
            return None;
        }
        let ends = |event: &Event| {
            let Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } = event
            else {
                return false;
            };
            *key == Key::Enter && modifiers.command && !modifiers.alt
                || *key == Key::Tab && !modifiers.command && !modifiers.alt
        };
        let events = ctx.input_mut(|input| {
            let rank = input.events.iter().position(ends)?;
            Some(input.events.drain(..=rank).collect::<Vec<_>>())
        })?;
        self.catch_up(ctx, &events[..events.len() - 1]);
        self.end(Then::Back)
    }

    /// Pose le champ sur le plan. `corner` : le coin du plan ; `free` : ce que les barres en laissent. Rend le texte terminé.
    pub fn show(
        &mut self,
        ui: &Ui,
        palette: &Palette,
        session: &Session,
        (corner, free): (Pos2, Rect),
    ) -> Option<Written> {
        self.guard(ui.ctx());
        if let Some(done) = self.keys(ui.ctx()) {
            return Some(done);
        }
        if self.editing.as_ref()?.is_new {
            self.absorb(ui.ctx());
        }
        let editing = self.editing.as_mut()?;
        editing.is_shown = true;
        let view = session.view();
        let screen = free.shrink(EDGE);
        let frame = editing.pen.frame(&editing.text);
        // De loin, la note s'écrit à la plus petite taille qui se lit ; de près, à celle où elle tient dans la fenêtre.
        let widest = f64::from(screen.width()) / frame.rect.width();
        let scale = view.zoom.min(widest).max(MIN_SCALE);
        let sheet = Sheet::new(palette, &frame, scale, screen.width());
        // Le compte se lit sous la note, même quand elle prend toute la hauteur.
        let count = note_texts::room(signs_of(&editing.text)).map_or(0.0, |_| UNDER + 1.5 * SMALL);
        let screen = screen.with_max_y(screen.bottom() - count);
        let most = screen.height().max(LEAST);
        let size = vec2(sheet.width, sheet.height(ui, &editing.text).min(most));
        let at = view.to_screen(editing.pen.at);
        let at = corner + vec2(at.x as f32, at.y as f32);
        let at = pos2(
            at.x.min(screen.right() - size.x).max(screen.left()),
            at.y.min(screen.bottom() - size.y).max(screen.top()),
        );
        let place = Rect::from_min_size(at, size);
        let field = place.expand(LINE);
        editing.field = field;

        egui::Area::new(Id::unique("Écrire sur le plan"))
            .accessible_name(note_texts::WRITE)
            .role(Role::Group)
            .fixed_pos(field.min)
            .constrain(false)
            .fade_in(false)
            .show(ui.ctx(), |ui| {
                ui.allocate_exact_size(field.size(), Sense::hover());
                // La première fois, egui ne fait que mesurer : un champ n'y prend pas le clavier.
                let arrives = editing.is_new && !ui.is_sizing_pass();
                if arrives {
                    editing.is_new = false;
                    enter_field_in(ui.ctx(), id(), &editing.text, false);
                }
                if arrives || editing.is_new {
                    ui.ctx().request_repaint();
                }
                sheet.ground(ui, field, place);
                sheet.write(ui, place, &mut editing.text, arrives);
                let edge = Stroke::new(LINE, theme::color(palette.scene, kyf_scene::Token::Selection));
                let corner = CornerRadius::same(RADIUS_TOUCH);
                ui.painter().rect_stroke(field, corner, edge, StrokeKind::Inside);
                let room = note_texts::room(signs_of(&editing.text));
                if let Some((text, is_full)) = &room {
                    let color = if *is_full { palette.alert } else { palette.second };
                    let galley = ui.painter().layout_no_wrap(text.clone(), regular(SMALL), color);
                    let size = galley.size();
                    let below = field.bottom() + UNDER;
                    let top = if below + size.y <= free.bottom() {
                        below
                    } else {
                        field.top() - UNDER - size.y
                    };
                    let place = Align2::RIGHT_TOP.anchor_size(pos2(field.right(), top), size);
                    let painter = ui.ctx().layer_painter(ui.layer_id());
                    painter.rect_filled(place.expand2(vec2(4.0, 1.0)), 0, background(ui.ctx()));
                    painter.galley(place.min, galley, color);
                }
                // Le compte change à chaque lettre : seul ce qui arrête se dit.
                let full = room.filter(|(_, is_full)| *is_full).map(|(text, _)| text);
                announce(ui, "compte", field.min, full.as_deref().unwrap_or_default());
            });
        None
    }
}

/// La note telle qu'elle s'écrit : à cette taille, les mêmes lignes que sur le plan.
struct Sheet<'a> {
    palette: &'a Palette,
    frame: &'a NoteFrame,
    scale: f64,
    width: f32,
    font: FontId,
    /// D'une ligne à la suivante.
    advance: f32,
    /// Du coin de la note à celui du texte, puis la place de celui-ci en largeur.
    corner: egui::Vec2,
    room: f32,
}

impl<'a> Sheet<'a> {
    /// `most` : la largeur qu'il y a.
    fn new(palette: &'a Palette, frame: &'a NoteFrame, scale: f64, most: f32) -> Self {
        let inside = frame.inside(scale);
        let whole = (frame.rect.width() * scale) as f32;
        let width = whole.min(most);
        Self {
            palette,
            frame,
            scale,
            width,
            font: theme::written(frame.look.face(), inside.size as f32),
            advance: advance(scale) as f32,
            corner: vec2(inside.corner.x as f32, inside.corner.y as f32),
            room: (inside.width as f32 - (whole - width)).max(1.0),
        }
    }

    fn job(&self, text: &str, width: f32) -> LayoutJob {
        let mut job = LayoutJob::simple(text.to_owned(), self.font.clone(), self.palette.ink, width);
        for section in &mut job.sections {
            section.format.line_height = Some(self.advance);
            section.format.valign = Align::Center;
        }
        job
    }

    /// La hauteur de toute la note.
    fn height(&self, ui: &Ui, text: &str) -> f32 {
        let job = self.job(text, self.room);
        let own = ui.ctx().fonts_mut(|fonts| fonts.layout_job(job)).size().y;
        let least = self.frame.rect.height() * self.scale;
        let lines = kyf_scene::note::height(0, self.scale) - advance(self.scale);
        (least as f32).max(own + lines as f32)
    }

    /// Son fond et son signe. Un texte prend la couleur du plan : ce qui est dessous ne gêne pas.
    fn ground(&self, ui: &Ui, field: Rect, place: Rect) {
        let look = self.frame.look;
        let color = look.ground().unwrap_or(kyf_scene::Token::Plan);
        let color = theme::color(self.palette.scene, color);
        ui.painter().rect_filled(field, RADIUS_TOUCH, color);
        let inside = self.frame.inside(self.scale);
        if let Some(sign) = look.sign(inside.center, inside.sign) {
            let scene = self.palette.scene;
            let shapes = signs::shapes(&sign, place.min.to_vec2(), |token| theme::color(scene, token));
            ui.painter().with_clip_rect(field).extend(shapes);
        }
    }

    fn write(&self, ui: &mut Ui, place: Rect, text: &mut String, arrives: bool) {
        let top = place.min + self.corner;
        let inside = Rect::from_min_max(top, pos2(top.x + self.room, place.bottom() - LINE));
        let mut child = ui.new_child(UiBuilder::new().max_rect(inside).id_salt(id()));
        let mut layouter = |ui: &Ui, text: &dyn TextBuffer, width: f32| {
            let job = self.job(text.as_str(), width);
            ui.ctx().fonts_mut(|fonts| fonts.layout_job(job))
        };
        let usual = ui
            .ctx()
            .options(|options| options.input_options.surrender_focus_on);
        if arrives {
            // Le clic qui l'ouvre, en se relâchant hors de lui, ne lui retire pas le clavier.
            ui.ctx().options_mut(|options| {
                options.input_options.surrender_focus_on = egui::SurrenderFocusOn::Never;
            });
        }
        let filter = EventFilter {
            horizontal_arrows: true,
            vertical_arrows: true,
            ..EventFilter::default()
        };
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(&mut child, |ui| {
                let field = egui::TextEdit::multiline(text)
                    .id(id())
                    .font(self.font.clone())
                    .frame(Frame::NONE)
                    .margin(Margin::ZERO)
                    .desired_rows(1)
                    .desired_width(self.room)
                    .char_limit(MAX_NOTE)
                    .event_filter(filter)
                    .layouter(&mut layouter);
                ui.add(field);
            });
        ui.ctx()
            .options_mut(|options| options.input_options.surrender_focus_on = usual);
        ui.ctx()
            .accesskit_node_builder(id(), |node| node.set_label(FIELD.to_owned()));
    }
}
