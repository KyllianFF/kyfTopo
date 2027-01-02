//! « Relations », à la fin de l'onglet Général d'un équipement : ce dont il a besoin, ce qui vient à lui, et de quoi en ajouter une.

use super::panel::{ROWS, See, UNDER_LABEL, is_step};
use super::pieces::{Note, Tone, cut_label, label};
use super::ports::{arrows, option};
use super::{Ask, Enter, Properties};
use crate::catalog::is_repeated;
use crate::drawings::Drawings;
use crate::relations::{KIND, TURN, kinds};
use crate::theme::{Palette, RADIUS_TOUCH, SMALL, TEXT, regular, strong};
use crate::widgets::{
    Button, Field, Glyph, Line, Look, MOST_SEARCHED, SMALL_HEIGHT, announce, bound_to, clip_node,
    enter_field, focus_ring, written,
};
use eframe::egui::{
    self, Color32, Context, Id, Key, Modifiers, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui,
    UiBuilder, WidgetInfo, accesskit::Role, pos2, vec2,
};
use kyf_app::files::Work;
use kyf_app::model::{MAX_RELATION_NAME, ObjectId};
use kyf_app::plan::Version;
use kyf_app::relations::listing::{self, Held, Side};
use kyf_app::relations::{WORDS, Word};
use kyf_app::session::Session;
use kyf_app::{Command, page_name};
use std::sync::Arc;

/// Le titre de la rubrique, et son bouton.
const NAME: &str = "Relations";
const ADD: &str = "Ajouter";
/// Ce que le bouton dit au lecteur d'écran.
const ADD_ONE: &str = "Ajouter une relation";
/// Ce qui se lit quand il n'y en a pas.
const NONE: &str = "Aucune relation.";
/// Les champs du formulaire.
const TO: &str = "Équipement";
const CALLED: &str = "Nom";
const CALLED_HINT: &str = "Facultatif. Exemple : LDAP";
const CANCEL: &str = "Annuler";
/// Ce qui manque au formulaire.
const NO_END: &str = "Choisissez d'abord l'autre équipement.";
/// Rien ne se trouve.
const NOBODY: &str = "Aucun équipement de ce nom.";
/// Une ligne de la liste.
pub const ROW: f32 = 32.0;
/// À partir de cette largeur, le nom de l'autre page s'écrit ; en dessous, « autre page ».
const WIDE: f32 = 360.0;
/// La place de la flèche, et celle du chevron.
const ARROW: f32 = 22.0;
const CHEVRON: f32 = 16.0;
const BETWEEN: f32 = 8.0;
/// Combien d'équipements se proposent à la fois.
const FOUND: usize = 5;
/// Ce que le cadre du formulaire laisse autour de ses champs.
const PAD: f32 = 9.0;

/// Une relation que l'on ajoute depuis le tiroir.
pub(super) struct Form {
    work: Work,
    device: ObjectId,
    word: &'static Word,
    /// La phrase commence par l'autre équipement.
    is_turned: bool,
    /// Ce qui se cherche, et l'équipement retenu.
    text: String,
    to: Option<ObjectId>,
    /// La ligne que prendrait Entrée.
    at: usize,
    name: String,
}

impl Form {
    fn id(&self, field: &str) -> Id {
        Id::unique(("Relation à ajouter", self.work, &self.device, field))
    }

    fn is_empty(&self) -> bool {
        self.text.trim().is_empty() && self.name.is_empty()
    }

    fn ends<'a>(&'a self, to: &'a ObjectId) -> [&'a ObjectId; 2] {
        if self.is_turned {
            [to, &self.device]
        } else {
            [&self.device, to]
        }
    }

    /// Ce qui empêche encore de la noter, et si cela se dit en toutes lettres sous les champs.
    fn lacks(&self, session: &Session) -> Option<(String, bool)> {
        let Some(to) = &self.to else {
            return Some((NO_END.to_owned(), false));
        };
        let refused = listing::refused(session.document(), self.ends(to), self.word, &self.name);
        refused.map(|why| (why, true))
    }

    fn command(&self) -> Option<Command> {
        let [a, b] = self.ends(self.to.as_ref()?);
        Some(Command::Relate {
            a: a.clone(),
            b: b.clone(),
            kind: self.word.kind,
            name: self.name.clone(),
        })
    }
}

/// Ce que le tiroir garde des relations, d'une image à l'autre.
#[derive(Default)]
pub(super) struct Related {
    pub(super) form: Option<Form>,
    /// Où s'arrête le clavier dans la liste.
    pub(super) row: usize,
    /// Les lignes de l'équipement, puis celles de plusieurs relations choisies.
    device: Rows,
    pub(super) several: Rows,
    /// Les dessins des deux équipements d'une relation.
    pub(super) icons: Option<([String; 2], Drawings)>,
}

impl Related {
    /// Vrai si quelque chose est tapé dans le formulaire.
    pub(super) fn is_typing(&self) -> bool {
        self.form.as_ref().is_some_and(|form| !form.is_empty())
    }

    /// Vrai si le clavier est dans un de ses champs et que rien n'y est tapé : Ctrl+Z est alors pour le schéma.
    pub(super) fn rests(&self, ctx: &Context) -> bool {
        let form = self.form.as_ref().filter(|form| form.is_empty());
        let has = |id| ctx.memory(|memory| memory.has_focus(id));
        form.is_some_and(|form| [TO, CALLED].into_iter().any(|field| has(form.id(field))))
    }
}

/// Une liste de relations, relue quand le schéma, la page ou ce qu'elle montre change : un seul arc peut en réunir des milliers.
#[derive(Default)]
pub struct Rows {
    seen: Option<(Version, usize, Vec<ObjectId>)>,
    list: Arc<Listed>,
}

/// Ses lignes, et ce qu'elles ont en commun.
pub type Listed = (Vec<Held>, String);

impl Rows {
    /// Les lignes de `ids`, que lit `read`.
    fn of(&mut self, session: &Session, ids: &[ObjectId], read: impl FnOnce() -> Listed) -> Arc<Listed> {
        let now = (session.version(), session.page());
        let is_same = |(version, page, own): &(Version, usize, Vec<ObjectId>)| {
            (*version, *page) == now && **own == *ids
        };
        if !self.seen.as_ref().is_some_and(is_same) {
            self.list = Arc::new(read());
            self.seen = Some((now.0, now.1, ids.to_vec()));
        }
        Arc::clone(&self.list)
    }

    /// Celles d'un équipement.
    fn of_device(&mut self, session: &Session, device: &ObjectId) -> Arc<Listed> {
        self.of(session, std::slice::from_ref(device), || {
            (listing::of_device(session, device), String::new())
        })
    }

    /// Celles-ci.
    pub fn among(&mut self, session: &Session, ids: &[ObjectId]) -> Arc<Listed> {
        self.of(session, ids, || listing::among(session, ids))
    }
}

/// Ce que l'on prend dans une liste de relations.
pub enum Picked {
    /// Une relation, et vrai si c'est au clavier.
    Relation(ObjectId, bool),
    /// L'équipement d'en face, par son nom.
    Device(ObjectId),
}

impl Picked {
    pub(super) fn ask(self) -> Ask {
        match self {
            Self::Relation(relation, by_key) => Ask::Choose { relation, by_key },
            Self::Device(device) => Ask::Go(device),
        }
    }
}

pub(super) fn row_id(salt: &str, id: &ObjectId) -> Id {
    Id::unique(("Relation", salt, id))
}

/// Des relations l'une sous l'autre : un seul arrêt du clavier, et les flèches vont de l'une à l'autre. Seules celles que l'on voit se
/// dessinent. Là où le nom mène à l'équipement, il est un second arrêt, sur la ligne où est le clavier.
pub fn rows(
    ui: &mut Ui,
    palette: &Palette,
    salt: &str,
    all: &[Held],
    (stop, own): (&mut usize, &mut Vec<Id>),
) -> Option<Picked> {
    *stop = (*stop).min(all.len().saturating_sub(1));
    let builder = UiBuilder::new()
        .scope_id(Id::unique(("Liste de relations", salt)))
        .accessibility_role(Role::List)
        .accessibility_label(NAME);
    let (mut picked, mut goes) = (None, None);
    ui.scope_builder(builder, |ui| {
        let top = ui.cursor().top();
        let at = *stop;
        for (rank, rect) in super::vlans::panel::seen_rows(ui, 0..all.len(), Some(at)) {
            let Some(one) = all.get(rank) else { continue };
            let id = row_id(salt, &one.id);
            if let Some(step) = arrows(ui, id) {
                goes = Some(step.from(rank, all.len()));
            }
            let response = option(ui, rect, id, rank == at);
            own.push(id);
            response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &one.spoken));
            clip_node(ui, &response);
            let name = line(ui, palette, rect, one, response.hovered());
            if rank + 1 < all.len() {
                let edge = Stroke::new(1.0, palette.rule);
                ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, edge);
            }
            focus_ring(ui, &response, rect.shrink(2.0), palette);
            if response.clicked() {
                *stop = rank;
                let by_key = !response.clicked_by(egui::PointerButton::Primary);
                picked = Some(Picked::Relation(one.id.clone(), by_key));
            }
            if let Some(to) = &one.to {
                let id = id.with("nom");
                let response = name_link(ui, palette, name, (id, &one.other), rank == at);
                own.push(id);
                if response.clicked() {
                    picked = Some(Picked::Device(to.clone()));
                }
            }
        }
        if let Some((rank, one)) = goes.and_then(|rank| Some((rank, all.get(rank)?))) {
            *stop = rank;
            ui.memory_mut(|memory| memory.request_focus(row_id(salt, &one.id)));
            let head = top + rank as f32 * ROW;
            let place = Rect::from_x_y_ranges(ui.max_rect().x_range(), head..=head + ROW);
            ui.scroll_to_rect(place.expand2(vec2(0.0, 4.0)), None);
        }
        bound_to(ui, ui.min_rect().intersect(ui.clip_rect()));
    });
    picked
}

/// Le nom d'un équipement dans sa ligne, souligné à cette place : il y mène. `is_stop` : le clavier s'y arrête.
pub(super) fn name_link(
    ui: &Ui,
    palette: &Palette,
    place: Rect,
    (id, name): (Id, &str),
    is_stop: bool,
) -> Response {
    let response = option(ui, place, id, is_stop);
    let spoken = format!("Aller à {name}");
    response.widget_info(|| WidgetInfo::labeled(Role::Link, true, &spoken));
    clip_node(ui, &response);
    let under = place.center().y + 8.0;
    ui.painter()
        .hline(place.x_range(), under, Stroke::new(1.0, palette.ink));
    focus_ring(ui, &response, place.expand2(vec2(3.0, -4.0)), palette);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Une rubrique vide, au milieu de sa place.
pub(super) fn nothing(ui: &mut Ui, palette: &Palette, text: &str) {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, text));
    clip_node(ui, &response);
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), regular(SMALL), palette.second);
    let at = rect.center() - galley.size() / 2.0;
    ui.painter().galley(at, galley, palette.second);
}

/// Une ligne : le sens, l'autre équipement, ce qui les lie, et sa page s'il est ailleurs. Rend la place du nom.
fn line(ui: &Ui, palette: &Palette, rect: Rect, own: &Held, is_lit: bool) -> Rect {
    if is_lit {
        palette.hover(ui.painter(), rect);
    }
    let (ink, second) = (palette.ink, palette.second);
    let middle = rect.center().y;
    let glyph = match own.side {
        Side::Out => Glyph::Right,
        Side::Both => Glyph::Both,
        Side::In => Glyph::Left,
    };
    glyph.paint_in(ui.painter(), pos2(rect.left() + 10.0, middle), 14.0, second);
    let chevron = pos2(rect.right() - CHEVRON / 2.0 - 2.0, middle);
    Glyph::Next.paint_in(ui.painter(), chevron, 14.0, second);
    let lay = |text: &str, font| {
        ui.painter()
            .layout_no_wrap(text.to_owned(), font, Color32::PLACEHOLDER)
    };
    let (from, mut end) = (rect.left() + ARROW, rect.right() - CHEVRON - BETWEEN);
    if let Some(page) = &own.page {
        let text = if rect.width() >= WIDE {
            &**page
        } else {
            "autre page"
        };
        let galley = lay(text, regular(SMALL));
        let wide = galley.size().x.min((end - from) * 0.45);
        end -= wide;
        let at = pos2(end, rect.top());
        written(
            ui,
            text,
            regular(SMALL),
            second,
            at,
            vec2(wide + 1.0, rect.height()),
        );
        end -= BETWEEN;
    }
    let (name, what) = (lay(&own.other, strong(TEXT)), lay(&own.what, regular(SMALL)));
    let room = end - from;
    // Le nom passe avant ; ce qui les lie garde au moins de quoi se reconnaître.
    let least = what.size().x.min(room * 0.4);
    let wide = name.size().x.min(room - least - BETWEEN).max(0.0);
    let height = rect.height();
    written(
        ui,
        &own.other,
        strong(TEXT),
        ink,
        pos2(from, rect.top()),
        vec2(wide + 1.0, height),
    );
    let at = from + wide + BETWEEN;
    let room = vec2((end - at).max(0.0), height);
    written(ui, &own.what, regular(SMALL), second, pos2(at, rect.top()), room);
    Rect::from_x_y_ranges(from..=from + wide, rect.y_range())
}

impl Properties {
    /// Vrai si une relation s'ajoute, et que quelque chose y est tapé. L'abandonne alors.
    pub fn give_up_relation(&mut self) -> bool {
        self.related.form.take_if(|form| !form.is_empty()).is_some()
    }

    /// Échap : le formulaire se referme, et le clavier revient au bouton. Faux s'il ne se voyait pas.
    pub(super) fn fold_relation(&mut self) -> bool {
        let had = self.related.form.take().is_some();
        if had {
            self.enters = Some(Enter::Press(ADD_ONE));
        }
        had
    }

    /// La relation du formulaire vient d'être notée : il se referme.
    pub fn related(&mut self) {
        self.fold_relation();
    }

    /// La rubrique, sous les câbles.
    pub(super) fn relations(&mut self, ui: &mut Ui, see: &See<'_>, device: &ObjectId, asks: &mut Vec<Ask>) {
        let (palette, changes) = (see.palette, see.session.changes());
        let list = self.related.device.of_device(see.session, device);
        let all = &list.0;
        let is_other = |form: &mut Form| form.work != see.work || form.device != *device || !changes;
        self.related.form.take_if(is_other);
        super::cable::section(ui, palette);
        let button = Button::text(ADD_ONE, Look::Framed).expands(self.related.form.is_some());
        let add = changes.then_some((ADD_ONE, button));
        if self.counted(ui, palette, (NAME, all.len()), add) {
            self.turn_form(see, device);
        }
        if let Some(form) = self.related.form.take() {
            ui.add_space(4.0);
            self.adds(ui, see, form, asks);
            ui.add_space(ROWS);
        }
        if all.is_empty() {
            return nothing(ui, palette, NONE);
        }
        let taken = rows(ui, palette, "tiroir", all, (&mut self.related.row, &mut self.own));
        asks.extend(taken.map(Picked::ask));
    }

    /// Le titre d'une rubrique, combien elle a d'objets, et son bouton « Ajouter » au bout. Vrai s'il vient d'être pressé.
    pub(super) fn counted(
        &mut self,
        ui: &mut Ui,
        palette: &Palette,
        (title, count): (&str, usize),
        add: Option<(&'static str, Button<'_>)>,
    ) -> bool {
        let (_, rect) = ui.allocate_space(vec2(ui.available_width(), SMALL_HEIGHT));
        let (mut right, mut is_pressed) = (rect.right(), false);
        if let Some((name, button)) = add {
            let button = button.shows(ADD).with(Glyph::Plus).small();
            let place = rect.with_min_x(rect.right() - button.needs(ui));
            right = place.left() - BETWEEN;
            is_pressed = self.button(ui, palette, (name, button), place).clicked() && !is_repeated(ui);
        }
        let number = (count > 0).then(|| count.to_string());
        let lay = |text: &str, font, ink| ui.painter().layout_no_wrap(text.to_owned(), font, ink);
        let name = lay(title, strong(TEXT), palette.ink);
        let at = pos2(rect.left(), rect.center().y - name.size().y / 2.0);
        let wide = name.size().x;
        ui.painter().galley(at, name, palette.ink);
        if let Some(number) = &number {
            let number = lay(number, regular(TEXT), palette.second);
            let at = pos2(rect.left() + wide + 6.0, rect.center().y - number.size().y / 2.0);
            ui.painter().galley(at, number, palette.second);
        }
        let node = ui.interact(rect.with_max_x(right), ui.scope_id().with(title), Sense::hover());
        let spoken = number.map_or(title.to_owned(), |number| format!("{title} {number}"));
        node.widget_info(|| WidgetInfo::labeled(Role::Heading, true, &spoken));
        clip_node(ui, &node);
        ui.add_space(4.0);
        is_pressed
    }

    fn turn_form(&mut self, see: &See<'_>, device: &ObjectId) {
        if self.related.form.take_if(|form| form.is_empty()).is_some() {
            return;
        }
        let form = self.related.form.get_or_insert_with(|| Form {
            work: see.work,
            device: device.clone(),
            word: &WORDS[0],
            is_turned: false,
            text: String::new(),
            to: None,
            at: 0,
            name: String::new(),
        });
        self.enters = Some(Enter::At(form.id(TO)));
    }

    /// Le formulaire : la sorte, l'autre équipement, cherché dans toutes les pages, et le nom.
    fn adds(&mut self, ui: &mut Ui, see: &See<'_>, mut form: Form, asks: &mut Vec<Ask>) {
        let (palette, session) = (see.palette, see.session);
        let under = ui.painter().add(Shape::Noop);
        let whole = ui.available_rect_before_wrap();
        let builder = UiBuilder::new()
            .max_rect(whole.shrink(PAD))
            .scope_id(Id::unique("Ajouter une relation à un équipement"))
            .accessibility_role(Role::Group)
            .accessibility_label(ADD_ONE);
        let mut child = ui.new_child(builder);
        let inner = &mut child;
        let own = session.document().device(&form.device);
        let own = kyf_app::texts::named(own.map_or("", |own| &own.name));
        let start = if form.is_turned {
            format!("… {own}")
        } else {
            format!("{own}…")
        };
        cut_label(inner, palette, &start);
        inner.add_space(UNDER_LABEL);
        let (_, rect) = inner.allocate_space(vec2(inner.available_width(), SMALL_HEIGHT));
        let has_way = !form.word.kind.is_mutual();
        let right = if has_way { SMALL_HEIGHT + 6.0 } else { 0.0 };
        let name = format!("{KIND} : {}", form.word.text);
        let wide = rect.width() - right;
        let button = Button::text(&name, Look::Framed)
            .shows(form.word.text)
            .opens_list();
        let place = rect.with_max_x(rect.left() + wide);
        let button = self.button(inner, palette, (KIND, button.small().width(wide)), place);
        if let Some(word) = kinds(&button, palette, Some(form.word)) {
            form.word = word;
            inner.ctx().request_repaint();
        }
        if has_way {
            let turn = Button::glyph(TURN, Glyph::Both)
                .framed()
                .small()
                .width(SMALL_HEIGHT);
            let place = rect.with_min_x(rect.right() - SMALL_HEIGHT);
            if self.button(inner, palette, (TURN, turn), place).clicked() {
                form.is_turned = !form.is_turned;
                inner.ctx().request_repaint();
            }
        }
        inner.add_space(ROWS);
        label(inner, palette, TO);
        inner.add_space(UNDER_LABEL);
        self.seeks(inner, see, &mut form);
        inner.add_space(ROWS);
        label(inner, palette, CALLED);
        inner.add_space(UNDER_LABEL);
        let mut name = std::mem::take(&mut form.name);
        let field = Field::new(form.id(CALLED), CALLED)
            .hint(CALLED_HINT)
            .most(MAX_RELATION_NAME);
        let goes = self.types(inner, palette, field, form.id(CALLED), &mut name);
        form.name = name;
        let lacks = form.lacks(session);
        let said = lacks
            .as_ref()
            .filter(|(_, is_said)| *is_said)
            .map(|(why, _)| why.clone());
        if let Some(why) = &said {
            inner.add_space(5.0);
            let note = Note::new(Tone::Warning, why.clone()).show(inner, palette);
            let id = form.id(CALLED);
            inner
                .ctx()
                .accesskit_node_builder(id, |node| node.set_description(why.clone()));
            _ = note;
        }
        announce(
            inner,
            "relation à ajouter",
            whole.min,
            said.as_deref().unwrap_or_default(),
        );
        inner.add_space(ROWS);
        let (_, line) = inner.allocate_space(vec2(inner.available_width(), SMALL_HEIGHT));
        let add = Button::text("Ajouter cette relation", Look::Primary)
            .shows(ADD)
            .small();
        let place = line.with_min_x(line.right() - add.needs(inner));
        let why = lacks.as_ref().map(|(why, _)| why.clone()).unwrap_or_default();
        let add = if lacks.is_some() {
            add.because(inner, &why)
        } else {
            add
        };
        let cancel = Button::text(CANCEL, Look::Framed).small();
        let before = place.left() - BETWEEN;
        let left = Rect::from_x_y_ranges(before - cancel.needs(inner)..=before, line.y_range());
        let is_left = self.button(inner, palette, (CANCEL, cancel), left).clicked();
        let add = self.button(inner, palette, ("Ajouter cette relation", add), place);
        let goes = goes || add.clicked() && !is_repeated(inner);
        let end = child.min_rect().bottom() + PAD;
        let all = Rect::from_min_max(whole.min, pos2(whole.right(), end));
        let edge = Stroke::new(1.0, palette.border);
        ui.painter().set(
            under,
            Shape::rect_stroke(all, RADIUS_TOUCH, edge, StrokeKind::Inside),
        );
        bound_to(&child, all.intersect(ui.clip_rect()));
        ui.advance_cursor_after_rect(all);
        if is_left {
            self.fold_relation();
            self.enters = Some(Enter::Press(ADD_ONE));
            return;
        }
        if goes && lacks.is_none() {
            asks.extend(form.command().map(Ask::Relate));
        }
        self.related.form = Some(form);
    }

    /// Un champ du formulaire. Vrai si Entrée vient d'y être appuyée.
    pub(super) fn types(
        &mut self,
        ui: &mut Ui,
        palette: &Palette,
        field: Field<'_>,
        id: Id,
        text: &mut String,
    ) -> bool {
        let (_, rect) = ui.allocate_space(vec2(ui.available_width(), SMALL_HEIGHT));
        self.own.push(id);
        let enters = self.enters == Some(Enter::At(id)) && !ui.is_sizing_pass();
        if enters {
            self.enters = None;
            enter_field(ui, id, text, true);
        }
        let has = ui.memory(|memory| memory.has_focus(id));
        if has && text.is_empty() {
            ui.input_mut(|input| input.events.retain(|event| !is_step(event)));
        }
        let pressed = has && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Enter));
        let response = field.arrives(enters).show(ui, palette, rect, text);
        clip_node(ui, &response);
        if enters {
            // Ouvert en bas du tiroir, le formulaire vient sous les yeux.
            let whole = rect.expand2(vec2(0.0, 3.0 * SMALL_HEIGHT));
            ui.scroll_to_rect(whole.translate(vec2(0.0, SMALL_HEIGHT)), None);
        }
        pressed && !enters && !is_repeated(ui)
    }

    /// Le champ qui cherche l'autre équipement, et ce qu'il trouve.
    fn seeks(&mut self, ui: &mut Ui, see: &See<'_>, form: &mut Form) {
        let (palette, session) = (see.palette, see.session);
        let id = form.id(TO);
        let has = ui.memory(|memory| memory.has_focus(id));
        let found = || {
            let found = session.search(&form.text, FOUND + 1).into_iter();
            let found = found.map(|one| {
                let page = one.page.unwrap_or(session.page());
                let page = page_name(session.document(), page).to_string();
                (one.device.id.clone(), one.device.name.clone(), page)
            });
            found
                .filter(|(id, ..)| *id != form.device)
                .take(FOUND)
                .collect::<Vec<_>>()
        };
        let all = if form.to.is_none() { found() } else { Vec::new() };
        if has && !all.is_empty() {
            let pressed = |key| ui.input_mut(|input| input.count_and_consume_key(Modifiers::NONE, key));
            let (down, up) = (pressed(Key::ArrowDown), pressed(Key::ArrowUp));
            form.at = (form.at + down).saturating_sub(up);
        }
        form.at = form.at.min(all.len().saturating_sub(1));
        let mut text = std::mem::take(&mut form.text);
        let before = text.clone();
        let field = Field::new(id, TO)
            .hint(listing::SEEK)
            .room(30.0, 8.0)
            .most(MOST_SEARCHED);
        let top = ui.cursor().top();
        let goes = self.types(ui, palette, field, id, &mut text);
        let loupe = pos2(ui.max_rect().left() + 16.0, top + SMALL_HEIGHT / 2.0);
        Glyph::Search.paint_in(ui.painter(), loupe, 14.0, palette.second);
        if text != before {
            (form.to, form.at) = (None, 0);
            ui.ctx().request_repaint();
        }
        form.text = text;
        let mut taken = all.get(form.at).filter(|_| goes).cloned();
        if form.to.is_none() && !form.text.trim().is_empty() {
            let width = ui.available_width();
            let builder = UiBuilder::new()
                .scope_id(Id::unique("Équipements à relier"))
                .accessibility_role(Role::ListBox)
                .accessibility_label("Équipements trouvés");
            ui.scope_builder(builder, |ui| {
                if all.is_empty() {
                    ui.add_space(5.0);
                    Note::new(Tone::Plain, NOBODY.to_owned()).show(ui, palette);
                }
                for (rank, one) in all.iter().enumerate() {
                    let on = rank == form.at;
                    let mut line = Line::new(Role::ListBoxOption, &one.1, width).on(on);
                    if session.document().page_count() > 1 {
                        line = line.note(&one.2);
                    }
                    let line = line.show(ui, palette);
                    self.own.push(line.id);
                    if on {
                        // Le clavier reste dans le champ : c'est lui qui désigne la ligne retenue.
                        ui.ctx().accesskit_node_builder(id, |node| {
                            node.set_active_descendant(line.id.accesskit_id());
                        });
                    }
                    if line.clicked() {
                        taken = Some(one.clone());
                    }
                }
                bound_to(ui, ui.min_rect().intersect(ui.clip_rect()));
            });
        }
        if let Some((device, name, _)) = taken {
            (form.to, form.text) = (Some(device), name);
            self.enters = Some(Enter::At(form.id(CALLED)));
            ui.ctx().request_repaint();
        }
    }
}
