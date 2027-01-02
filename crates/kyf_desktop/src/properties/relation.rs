//! Une relation dans le tiroir, ou plusieurs (planche 2Q) : ses deux équipements, sa sorte et son sens, ce que cela veut dire, son nom et
//! son état.

use super::cable::{link, section};
use super::panel::{PICTURE, ROWS, Row, See, UNDER_LABEL};
use super::pieces::{Note, Tone, label};
use super::ports::part;
use super::related::rows;
use super::{Ask, Enter, Entry, Properties, entry_id};
use crate::canvas::relations::sample;
use crate::drawings::Drawings;
use crate::relations::{KIND, TURN, UNKNOWN, kinds, small::REMOVE};
use crate::theme::{Palette, TEXT, regular};
use crate::widgets::{Button, Field, Glyph, Look, SMALL_HEIGHT, clip_node};
use eframe::egui::{Id, Pos2, Rect, Ui, pos2, vec2};
use kyf_app::model::{ObjectId, Relation, one_line};
use kyf_app::relations::listing::{self, Held, becomes};
use kyf_app::relations::{self, word_of};
use kyf_app::session::Session;
use kyf_app::shortcuts::Action;
use kyf_app::{Command, RelationSetting};

/// Le titre, et la liste « ··· ».
const NAME: &str = "Relation";
pub(super) const ACTIONS: &str = "Actions sur la relation";
/// Dans le champ vide, puis en lecture seule.
const HINT: &str = "SQL, sauvegarde de nuit";
const NONE: &str = "Aucun";
/// Le côté de l'icône d'un bout, et ce qu'il y a entre deux rangées.
const ICON: f32 = 24.0;
const GAP: f32 = 6.0;

/// Celle, ou celles, que montre le tiroir.
pub(super) enum Shown {
    One {
        own: Box<Relation>,
        says: String,
        is_newer: bool,
    },
    Several {
        all: Vec<Held>,
        under: String,
    },
}

impl Shown {
    /// `None` : elles ne sont plus dans le schéma.
    pub(super) fn of(session: &Session, ids: &[ObjectId]) -> Option<Self> {
        if let [only] = ids {
            let own = session.relation(only)?;
            return Some(Self::One {
                says: listing::title(session, own),
                is_newer: session.has_newer_kind(only),
                own: Box::new(own.clone()),
            });
        }
        let (all, under) = listing::among(session, ids);
        (!all.is_empty()).then_some(Self::Several { all, under })
    }

    pub(super) fn title(&self) -> String {
        match self {
            Self::One { .. } => NAME.to_owned(),
            Self::Several { all, .. } => relations::counted(all.len()),
        }
    }

    pub(super) fn under(&self) -> String {
        match self {
            Self::One { says, .. } => says.clone(),
            Self::Several { under, .. } => under.clone(),
        }
    }

    /// Le trait de l'en-tête.
    pub(super) fn trace(&self, ui: &Ui, palette: &Palette, at: Pos2) {
        let is_mutual = match self {
            Self::One { own, is_newer, .. } => own.kind.is_mutual() || *is_newer,
            Self::Several { .. } => true,
        };
        let left = at.x + (PICTURE - crate::cables::SAMPLE.1) / 2.0;
        sample(ui.painter(), palette, pos2(left, at.y), is_mutual);
    }
}

fn end_id(relation: &ObjectId, rank: usize) -> Id {
    Id::unique(("Aller à un équipement d'une relation", relation, rank))
}

impl Properties {
    /// Plusieurs relations : leur liste.
    pub(super) fn relations_shown(&mut self, ui: &mut Ui, see: &See<'_>, all: &[Held], asks: &mut Vec<Ask>) {
        if self.enters == Some(Enter::First)
            && let Some(first) = all.first()
        {
            self.enters = Some(Enter::At(super::related::row_id("plusieurs", &first.id)));
        }
        let own = (&mut self.related.row, &mut self.own);
        let taken = rows(ui, see.palette, "plusieurs", all, own);
        asks.extend(taken.map(|(relation, by_key)| Ask::Choose { relation, by_key }));
        self.arrive(ui);
    }

    /// Une seule.
    pub(super) fn relation(
        &mut self,
        ui: &mut Ui,
        see: &See<'_>,
        (own, is_newer): (&Relation, bool),
        asks: &mut Vec<Ask>,
    ) {
        let (palette, changes) = (see.palette, see.session.changes());
        let document = see.session.document();
        if self.enters == Some(Enter::First) {
            self.enters = Some(Enter::At(end_id(&own.id, 0)));
        }
        let word = word_of(own.kind, &own.name).filter(|_| !is_newer);
        let has_way = !own.kind.is_mutual() && !is_newer;
        let set = |setting| {
            Ask::Play(Command::SetRelation {
                relation: own.id.clone(),
                setting,
            })
        };
        self.end(ui, see, own, 0, asks);
        ui.add_space(GAP);
        let (_, row) = ui.allocate_space(vec2(ui.available_width(), SMALL_HEIGHT));
        if has_way {
            // Du premier au second : vers le bas, comme ils se lisent.
            let at = pos2(row.left() + ICON / 2.0, row.center().y);
            Glyph::ArrowDown.paint_in(ui.painter(), at, 16.0, palette.second);
        }
        let from = row.left() + ICON + 8.0;
        let turns = has_way && changes;
        let to = row.right() - if turns { SMALL_HEIGHT + 6.0 } else { 0.0 };
        let shown = word.map_or(UNKNOWN, |word| word.text);
        let place = Rect::from_x_y_ranges(from..=to, row.y_range());
        if changes {
            let name = format!("{KIND} : {shown}");
            let button = Button::text(&name, Look::Framed)
                .shows(shown)
                .small()
                .opens_list();
            let button = self.button(ui, palette, (KIND, button.width(place.width())), place);
            if let Some(word) = kinds(&button, palette, word) {
                asks.push(set(becomes(own, word)));
            }
        } else {
            // Comme le nom et l'état : un champ, qui se lit et se copie.
            let id = Id::unique(("Sorte en lecture seule", see.work, &own.id));
            self.own.push(id);
            let response = Field::new(id, KIND).read(ui, palette, place, shown);
            clip_node(ui, &response);
        }
        if turns {
            let turn = Button::glyph(TURN, Glyph::Both)
                .framed()
                .small()
                .width(SMALL_HEIGHT);
            let place = row.with_min_x(row.right() - SMALL_HEIGHT);
            if self.button(ui, palette, (TURN, turn.tip(TURN)), place).clicked() {
                asks.push(set(RelationSetting::Turned));
            }
        }
        ui.add_space(GAP);
        self.end(ui, see, own, 1, asks);
        if let Some((_, drawings)) = &self.related.icons
            && drawings.late()
        {
            ui.ctx().request_repaint();
        }
        if let Some(text) = listing::explained(document, own, is_newer) {
            ui.add_space(ROWS);
            Note::new(Tone::Plain, text).show(ui, palette);
        }

        section(ui, palette);
        let value = one_line(&own.name);
        if changes || !value.is_empty() {
            let row = Row {
                device: &own.id,
                field: Entry::RelationName,
                name: Entry::RelationName.label(),
                value: &value,
                hint: HINT,
                font: regular(TEXT),
            };
            self.entry(ui, see, row, Vec::new(), asks);
        } else {
            label(ui, palette, Entry::RelationName.label());
            ui.add_space(UNDER_LABEL);
            let (_, rect) = ui.allocate_space(vec2(ui.available_width(), SMALL_HEIGHT));
            let id = entry_id(see.work, &own.id, &Entry::RelationName);
            let response = Field::new(id, Entry::RelationName.label()).read(ui, palette, rect, NONE);
            clip_node(ui, &response);
            self.own.push(id);
        }
        ui.add_space(ROWS);
        let status = self.status(ui, see, own.status);
        asks.extend(status.map(|status| set(RelationSetting::Status(status))));
        if changes {
            section(ui, palette);
            let (_, row) = ui.allocate_space(vec2(ui.available_width(), SMALL_HEIGHT));
            let button = Button::text(REMOVE, Look::Framed).with(Glyph::Trash).small();
            let place = row.with_max_x(row.left() + button.needs(ui));
            if self.button(ui, palette, (REMOVE, button), place).clicked() {
                asks.push(Ask::Do(Action::Delete));
            }
        }
        self.arrive(ui);
    }

    /// Un bout : le dessin de l'équipement, et son nom, qui y mène.
    fn end(&mut self, ui: &mut Ui, see: &See<'_>, own: &Relation, rank: usize, asks: &mut Vec<Ask>) {
        let (palette, document) = (see.palette, see.session.document());
        let ids = [&own.a, &own.b];
        let kinds = ids.map(|id| document.device(id).map_or("", |device| &*device.kind));
        let known = self.related.icons.as_ref();
        if known.is_none_or(|(known, _)| *known != kinds) {
            self.related.icons = Some((kinds.map(str::to_owned), Drawings::new(kinds)));
        }
        let (_, row) = ui.allocate_space(vec2(ui.available_width(), SMALL_HEIGHT));
        if let Some((_, drawings)) = &mut self.related.icons {
            if rank == 0 {
                drawings.begin([f64::from(ICON * ui.ctx().pixels_per_point()); 3], false);
            }
            let center = pos2(row.left() + ICON / 2.0, row.center().y);
            drawings.paint(ui.painter(), kinds[rank], center, ICON);
        }
        let name = &listing::ends(document, own)[rank];
        let spoken = format!("Aller à {name}");
        let place = row.with_min_x(row.left() + ICON + 8.0);
        let child = part(ui, place, ("Équipement d'une relation", &own.id, rank));
        let response = link(&child, palette, place, (end_id(&own.id, rank), name, &spoken));
        self.own.push(response.id);
        if response.clicked() {
            asks.push(Ask::Go(ids[rank].clone()));
        }
    }
}
