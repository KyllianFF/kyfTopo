//! La petite barre de la relation choisie, près de son arc ; et la liste de celles que réunit un arc quand elles sont trois ou plus.

use super::{KIND, TURN, UNKNOWN, kinds};
use crate::cables::walk;
use crate::properties::related::{Picked, ROW, Rows, rows};
use crate::theme::{Palette, TEXT, regular, shadow, strong};
use crate::widgets::{
    Button, Field, GAP, Glyph, HEIGHT, ISLAND_PAD, Look, bound, enter_field, panel_frame, scroll_edge,
    scroll_style, strip, written,
};
use eframe::egui::{
    self, Color32, Context, Event, Id, Key, Modifiers, Pos2, Rect, Response, ScrollArea, Sense, Ui, Vec2,
    accesskit::Role, vec2,
};
use kyf_app::RelationSetting;
use kyf_app::details::Field as Entry;
use kyf_app::files::Work;
use kyf_app::model::{ObjectId, Relation, one_line};
use kyf_app::relations::listing;
use kyf_app::relations::{self, word_of};
use kyf_app::session::{Beside, Session};

/// Ce qui retire la relation.
pub const REMOVE: &str = "Retirer la relation";
/// Le nom de la petite barre, pour le lecteur d'écran.
const CHOSEN: &str = "Relation choisie";
/// La largeur d'un nom d'équipement, au plus : d'habitude, puis s'il n'y a pas la place ; et ce qui l'entoure.
const NAMES: [f32; 3] = [150.0, 90.0, 48.0];
const NAME_PAD: f32 = 7.0;
/// Le champ du nom : d'habitude, puis serré.
const NAME: [f32; 2] = [120.0, 84.0];
/// La liste de celles d'un même arc : sa largeur, puis combien de lignes se voient.
const LIST: f32 = 300.0;
const SEEN: usize = 6;
const TITLE: f32 = 30.0;

/// Ce que demande la petite barre.
pub enum Change {
    /// Régler la relation.
    Set(ObjectId, RelationSetting),
    /// Écrire ce nom là où il a commencé.
    Name {
        /// Le schéma où il s'est tapé.
        work: Work,
        /// Sa relation.
        relation: ObjectId,
        /// Ce qui est tapé.
        text: String,
    },
    /// Ne choisir que celle-là. Vrai : au clavier.
    Only(ObjectId, bool),
    /// Retirer celle qui est choisie.
    Remove,
}

/// Le nom qui s'écrit.
struct Draft {
    work: Work,
    relation: ObjectId,
    text: String,
    /// La valeur du schéma.
    value: String,
    had_keyboard: bool,
}

impl Draft {
    fn id(&self) -> Id {
        Id::unique(("Nom d'une relation, petite barre", self.work, &self.relation))
    }

    /// Ce qu'il y a à écrire.
    fn change(self) -> Option<Change> {
        (one_line(&self.text) != one_line(&self.value)).then_some(Change::Name {
            work: self.work,
            relation: self.relation,
            text: self.text,
        })
    }
}

/// La petite barre, d'une image à l'autre.
#[derive(Default)]
pub struct RelationBar {
    near: Beside,
    draft: Option<Draft>,
    /// Les lignes de la liste.
    list: Rows,
    /// Où s'arrête le clavier dans la liste.
    row: usize,
    /// Ce qui s'y touche, à la dernière image.
    own: Vec<Id>,
}

/// Ce que la petite barre laisse du plan, et où elle est.
struct Around<'a> {
    palette: &'a Palette,
    session: &'a Session,
    work: Work,
    corner: Pos2,
    inside: kyf_scene::Rect,
}

fn point(at: Vec2) -> kyf_scene::Point {
    kyf_scene::Point::new(f64::from(at.x), f64::from(at.y))
}

impl RelationBar {
    /// Vrai si cet objet d'egui est à elle.
    pub fn holds(&self, id: Id) -> bool {
        self.own.contains(&id)
    }

    /// Vrai si un nom n'est pas encore écrit.
    pub fn is_typing(&self) -> bool {
        self.draft.as_ref().is_some_and(|own| own.text != own.value)
    }

    /// Vrai si le clavier est dans le nom et que rien n'y est tapé : Ctrl+Z est alors pour le schéma.
    pub fn is_intact(&self, ctx: &Context) -> bool {
        let own = self.draft.as_ref().filter(|own| own.text == own.value);
        own.is_some_and(|own| ctx.memory(|memory| memory.has_focus(own.id())))
    }

    /// Abandonne ce qui est tapé. Faux s'il n'y a rien.
    pub fn give_up(&mut self) -> bool {
        self.draft.take_if(|own| own.text != own.value).is_some()
    }

    /// Quitte le nom qui s'écrit. Rend ce qu'il faut en faire.
    pub fn leave(&mut self) -> Option<Change> {
        self.draft.take()?.change()
    }

    /// Elle ne se voit pas à cette image.
    pub fn hide(&mut self) -> Option<Change> {
        self.own.clear();
        self.leave()
    }

    /// La pose près de la relation choisie, ou la liste de celles que réunit son arc. `free` : ce que les barres laissent du plan.
    pub fn show(
        &mut self,
        ui: &Ui,
        palette: &Palette,
        (work, session): (Work, &Session),
        (corner, free): (Pos2, Rect),
    ) -> Vec<Change> {
        self.own.clear();
        let free = free.translate(-corner.to_vec2());
        let around = Around {
            palette,
            session,
            work,
            corner,
            inside: kyf_scene::Rect::from_points(point(free.min.to_vec2()), point(free.max.to_vec2())),
        };
        let all = session.only_relations();
        let one = match &*all {
            [only] if session.changes() => session.relation(only),
            _ => None,
        };
        let mut changes = Vec::new();
        if self
            .draft
            .as_ref()
            .is_some_and(|own| own.work != work || one.is_none_or(|one| one.id != own.relation))
        {
            changes.extend(self.leave());
        }
        if let Some(one) = one {
            self.single(ui, &around, one, &mut changes);
        } else if all.len() > 1 && session.share_an_arc(&all) {
            self.list(ui, &around, &all, &mut changes);
        }
        changes
    }

    fn single(&mut self, ui: &Ui, around: &Around<'_>, own: &Relation, changes: &mut Vec<Change>) {
        let Around {
            palette,
            session,
            work,
            ..
        } = *around;
        let is_newer = session.has_newer_kind(&own.id);
        let word = word_of(own.kind).filter(|_| !is_newer);
        let shown = word.map_or(UNKNOWN, |word| word.text);
        let name = format!("{KIND} : {shown}");
        let kind = || {
            Button::text(&name, Look::Framed)
                .shows(shown)
                .opens_list()
                .tip(KIND)
        };
        let turn = || Button::glyph(TURN, Glyph::Both).tip(TURN);
        let remove = || Button::glyph(REMOVE, Glyph::Trash).tip("Retirer la relation (Suppr)");
        let has_way = !own.kind.is_mutual() && !is_newer;
        let ends = listing::ends(session.document(), own);
        let wide = |text: &String| {
            let text = ui
                .painter()
                .layout_no_wrap(text.clone(), regular(TEXT), Color32::PLACEHOLDER);
            text.size().x.ceil() + 1.0
        };
        let wide = [wide(&ends[0]), wide(&ends[1])];
        let fixed = kind().needs(ui)
            + remove().needs(ui)
            + if has_way { turn().needs(ui) + GAP } else { 0.0 }
            + 4.0 * NAME_PAD
            + 4.0 * GAP
            + 2.0 * ISLAND_PAD;
        let ways = [(NAMES[0], NAME[0]), (NAMES[1], NAME[0]), (NAMES[2], NAME[1])];
        let ways = ways.map(|(most, field)| (wide.map(|wide| wide.min(most)), field));
        let height = HEIGHT + 2.0 * ISLAND_PAD;
        let size = |(names, field): &([f32; 2], f32)| vec2(fixed + names[0] + names[1] + field, height);
        let sizes: Vec<_> = ways.iter().map(|way| point(size(way))).collect();
        let Some((at, rank)) = self.near.find(session, &[&own.id], &sizes, &around.inside) else {
            changes.extend(self.leave());
            return;
        };
        let Some((names, field)) = ways.get(rank).copied() else {
            return;
        };
        let at = around.corner + vec2(at.x as f32, at.y as f32);
        let end = |ui: &mut Ui, rank: usize| {
            let size = vec2(names[rank] + 2.0 * NAME_PAD, HEIGHT);
            let (place, label) = ui.allocate_exact_size(size, Sense::hover());
            let room = vec2(names[rank], HEIGHT);
            let from = place.min + vec2(NAME_PAD, 0.0);
            written(ui, &ends[rank], regular(TEXT), palette.second, from, room);
            if wide[rank] > names[rank] {
                label.on_hover_text(&ends[rank]);
            }
        };
        let area = egui::Area::new(Id::unique(CHOSEN))
            .accessible_name(CHOSEN)
            .role(Role::Group);
        area.fixed_pos(at).fade_in(false).show(ui.ctx(), |ui| {
            let mut stops: Vec<Response> = Vec::new();
            let set = |setting| Change::Set(own.id.clone(), setting);
            panel_frame(palette).shadow(shadow(palette)).show(ui, |ui| {
                strip(ui, |ui| {
                    end(ui, 0);
                    let button = kind().show(ui, palette);
                    let picked = kinds(&button, palette, word);
                    changes.extend(picked.map(|word| set(RelationSetting::Kind(word.kind))));
                    stops.push(button);
                    end(ui, 1);
                    if has_way {
                        let button = turn().show(ui, palette);
                        if button.clicked() {
                            changes.push(set(RelationSetting::Turned));
                        }
                        stops.push(button);
                    }
                    let (place, _) = ui.allocate_exact_size(vec2(field, HEIGHT), Sense::hover());
                    changes.extend(self.name(ui, palette, (work, own), place));
                    let button = remove().show(ui, palette);
                    if button.clicked() {
                        changes.push(Change::Remove);
                    }
                    stops.push(button);
                });
            });
            bound(ui);
            walk(ui, &stops, 1);
            self.own.extend(stops.iter().map(|stop| stop.id));
        });
    }

    /// Le nom, qui s'écrit par Entrée ou en quittant son champ.
    fn name(
        &mut self,
        ui: &mut Ui,
        palette: &Palette,
        (work, own): (Work, &Relation),
        rect: Rect,
    ) -> Option<Change> {
        let now = one_line(&own.name);
        let mut draft = self.draft.take().unwrap_or_else(|| Draft {
            work,
            relation: own.id.clone(),
            text: now.clone(),
            value: now.clone(),
            had_keyboard: false,
        });
        if draft.value != now {
            // Annulé, ou changé dans le tiroir : ce qui n'était pas touché suit le schéma.
            if draft.text == draft.value {
                draft.text.clone_from(&now);
            }
            draft.value = now;
        }
        let id = draft.id();
        self.own.push(id);
        let has = ui.memory(|memory| memory.has_focus(id));
        if has && draft.text == draft.value {
            // Rien n'est tapé : Ctrl+Z est pour le schéma.
            let is_step = crate::properties::panel::is_step;
            ui.input_mut(|input| input.events.retain(|event| !is_step(event)));
        }
        ui.input_mut(|input| {
            for event in input.events.iter_mut().filter(|_| has) {
                if let Event::Paste(text) = event {
                    *text = one_line(text);
                }
            }
        });
        let goes = has && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Enter));
        let field = Field::new(id, "Nom de la relation")
            .hint("Nom")
            .most(Entry::RelationName.most());
        let response = field.show(ui, palette, rect, &mut draft.text);
        let has = response.has_focus();
        if has && !draft.had_keyboard {
            enter_field(ui, id, &draft.text, true);
        }
        let is_left = draft.had_keyboard && !has;
        draft.had_keyboard = has;
        if (goes || is_left) && draft.text != draft.value {
            let change = Change::Name {
                work,
                relation: own.id.clone(),
                text: draft.text.clone(),
            };
            draft.value.clone_from(&draft.text);
            self.draft = goes.then_some(draft);
            return Some(change);
        }
        self.draft = Some(draft);
        None
    }

    fn list(&mut self, ui: &Ui, around: &Around<'_>, all: &[ObjectId], changes: &mut Vec<Change>) {
        let (palette, session) = (around.palette, around.session);
        let Some(first) = all.first().and_then(|id| session.relation(id)) else {
            return;
        };
        let list = self.list.among(session, all);
        let held = &list.0;
        let title = relations::between(session.document(), first, held.len());
        let seen = held.len().min(SEEN) as f32 * ROW;
        let size = vec2(LIST, TITLE + seen) + Vec2::splat(2.0 * ISLAND_PAD);
        let found = self
            .near
            .find(session, &[&first.id], &[point(size)], &around.inside);
        let Some((at, _)) = found else { return };
        let at = around.corner + vec2(at.x as f32, at.y as f32);
        self.row = self.row.min(held.len().saturating_sub(1));
        let area = egui::Area::new(Id::unique("Relations d'un arc")).accessible_name(&*title);
        area.role(Role::Group)
            .fixed_pos(at)
            .fade_in(false)
            .show(ui.ctx(), |ui| {
                panel_frame(palette).shadow(shadow(palette)).show(ui, |ui| {
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    let (rect, label) = ui.allocate_exact_size(vec2(LIST, TITLE), Sense::hover());
                    label.widget_info(|| egui::WidgetInfo::labeled(Role::Heading, true, &title));
                    let from = rect.min + vec2(8.0, 0.0);
                    written(
                        ui,
                        &title,
                        strong(TEXT),
                        palette.ink,
                        from,
                        rect.size() - vec2(16.0, 0.0),
                    );
                    scroll_style(ui, palette, 6.0);
                    let scroll = ScrollArea::vertical().max_height(seen).min_scrolled_height(seen);
                    let shown = scroll.show(ui, |ui| {
                        ui.set_width(if held.len() > SEEN { LIST - 10.0 } else { LIST });
                        rows(ui, palette, "petite liste", held, (&mut self.row, &mut self.own))
                    });
                    scroll_edge(ui, palette, &shown);
                    if let Some(Picked::Relation(id, by_key)) = shown.inner {
                        changes.push(Change::Only(id, by_key));
                    }
                });
                bound(ui);
            });
    }
}
