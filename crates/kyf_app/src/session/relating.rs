//! Une relation que l'on vise, que l'on choisit, et où va le clavier : ce qu'un câble a de même.

use super::{GRAB, MIN_TARGET, Session};
use crate::focus::Target;
use crate::relations as said;
use kyf_model::{ObjectId, Relation};
use kyf_scene::{Point, Rect, View};

/// Un arc court reste à portée du clavier et du doigt : sa place a au moins ce côté, en pixels d'écran.
const LEAST: f64 = MIN_TARGET;

/// À quelle distance de ce point passe un arc, en pixels d'écran.
fn away(view: &View, arc: &kyf_scene::relation::Relation, point: Point) -> Option<f64> {
    let placed = view.relation(arc)?;
    let near = placed.bounds().expand(GRAB);
    if !near.contains(point) {
        return None;
    }
    let mut from = None;
    let gaps = placed.line().filter_map(|to| {
        let from = from.replace(to)?;
        Some(gap((from, to), point))
    });
    gaps.min_by(f64::total_cmp)
}

/// L'écart entre un point et un segment.
fn gap((a, b): (Point, Point), point: Point) -> f64 {
    let (x, y) = (b.x - a.x, b.y - a.y);
    let square = x * x + y * y;
    let share = if square > 0.0 {
        (((point.x - a.x) * x + (point.y - a.y) * y) / square).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (a.x + x * share - point.x).hypot(a.y + y * share - point.y)
}

impl Session {
    /// Une relation du document.
    pub fn relation(&self, id: &ObjectId) -> Option<&Relation> {
        self.document.relations().iter().find(|own| own.id == *id)
    }

    /// Choisit cette relation sur la page que l'on regarde, et amène à l'écran ce qu'elle y lie. Le zoom ne change que si tout n'y tient pas.
    pub fn arrive_at_relation(&mut self, id: &ObjectId, insets: super::Insets) {
        let Some(own) = self.relation(id) else { return };
        let ends = [own.a.clone(), own.b.clone()];
        self.uncover([id]);
        self.select_only([id.clone()]);
        self.move_keyboard(id);
        let view = self.view_of(&ends, insets);
        self.set_view(view);
    }

    /// Choisit ce câble sur la page que l'on regarde, et amène ses deux bouts à l'écran, comme pour une relation.
    pub fn arrive_at_cable(&mut self, id: &ObjectId, insets: super::Insets) {
        let Some(own) = self.link(id) else { return };
        let ends = [own.a.device.clone(), own.b.device.clone()];
        self.uncover([id]);
        self.select_only([id.clone()]);
        self.move_keyboard(id);
        let view = self.view_of(&ends, insets);
        self.set_view(view);
    }

    /// Les relations choisies, s'il n'y a rien d'autre, dans l'ordre où elles l'ont été. Vide sinon.
    pub fn only_relations(&self) -> Vec<ObjectId> {
        // Un équipement parmi des milliers d'objets choisis arrête tout de suite.
        if self.selection.iter().any(|id| self.document.rank(id).is_some()) {
            return Vec::new();
        }
        let chosen: std::collections::HashSet<&ObjectId> = self.selection.iter().collect();
        let all = self.document.relations().iter().map(|own| &own.id);
        if all.filter(|id| chosen.contains(id)).count() == chosen.len() {
            self.selection.clone()
        } else {
            Vec::new()
        }
    }

    /// Vrai si ces relations sont toutes celles d'un même arc.
    pub fn share_an_arc(&self, ids: &[ObjectId]) -> bool {
        let arc = ids.first().and_then(|id| self.plan.target(id.as_str()));
        let Some(Target::Relation(first)) = arc else {
            return false;
        };
        let arc: std::collections::HashSet<ObjectId> = self.arc_ids(first).into_iter().collect();
        arc.len() == ids.len() && ids.iter().all(|id| arc.contains(id))
    }

    /// Le rang dans le plan de celui de ses deux équipements qui est sur cette page, si la relation choisie, seule, va à une autre.
    pub(super) fn near_end(&self) -> Option<usize> {
        let own = self.relation(self.alone()?)?;
        let here = |id: &ObjectId| self.sheet.rank(id).and(self.plan.document().rank(id));
        match (here(&own.a), here(&own.b)) {
            (Some(rank), None) | (None, Some(rank)) => Some(rank),
            _ => None,
        }
    }

    /// Les relations que réunit l'arc dont c'est la première.
    pub(super) fn arc_ids(&self, first: usize) -> Vec<ObjectId> {
        let shown = self.plan.document().relations();
        let arc = self.plan.ties.arc(first);
        let arc = arc.and_then(|(place, _)| self.scene().relations.get(place));
        let ranks = arc.into_iter().flat_map(|arc| arc.relations.iter());
        ranks
            .filter_map(|rank| shown.get(*rank).map(|own| own.id.clone()))
            .collect()
    }

    /// La relation dont le mot est sous ce point de l'écran.
    pub(super) fn word_at(&self, point: Point) -> Option<Target> {
        let seen = self.seen_relations();
        let holds = |own: &&super::relations::Seen<'_>| {
            let word = own.relation.word.as_ref();
            let word = word.and_then(|word| self.view.label(word));
            word.is_some_and(|word| word.place.contains(point))
        };
        let own = seen.iter().rev().find(holds)?;
        own.relation.relations.first().copied().map(Target::Relation)
    }

    /// La relation la plus proche de ce point de l'écran, à six pixels au plus de son arc.
    pub(super) fn arc_at(&self, point: Point) -> Option<Target> {
        let seen = self.seen_relations();
        let near = seen.iter().rev().filter_map(|own| {
            let away = away(&self.view, &own.relation, point).filter(|away| *away <= GRAB)?;
            Some((away, *own.relation.relations.first()?))
        });
        let near = near.min_by(|(a, _), (b, _)| a.total_cmp(b));
        near.map(|(_, first)| Target::Relation(first))
    }

    /// Vrai si le clavier s'arrête sur cet arc : on l'y voit, ou on l'y verrait en y allant.
    pub(super) fn reaches(&self, first: usize) -> bool {
        use super::relations::Relations;
        let arc = self.plan.ties.arc(first);
        let Some(arc) = arc.and_then(|(place, _)| self.scene().relations.get(place)) else {
            return false;
        };
        let is_seen = match self.relations() {
            Relations::All => true,
            Relations::Chosen => self.is_strong(arc),
            Relations::Hidden => false,
        };
        self.plan.following().is_none() && self.shows_arc(arc) && (is_seen || self.is_picked(arc))
    }

    /// La place d'un arc à l'écran, avec son mot : là où il se voit, déplacement compris.
    pub(super) fn place_of_arc(&self, first: usize) -> Option<Rect> {
        let (place, _) = self.plan.ties.arc(first)?;
        let arc = self.scene().relations.get(place)?;
        let arc = self.arc_now(arc);
        let placed = self.view.relation(&arc);
        let bounds = placed.map_or_else(|| self.view.rect_to_screen(&arc.bounds()), |own| own.bounds());
        let least = Rect::square(bounds.center(), LEAST);
        Some(bounds.union(&least))
    }

    /// L'arc de cette relation à l'écran, segment par segment ; ou le bas de son renvoi, si elle va à une autre page.
    pub(super) fn line_of_relation(&self, id: &ObjectId) -> Option<Vec<(Point, Point)>> {
        self.relation(id)?;
        let arc = match self.plan.target(id.as_str()) {
            Some(Target::Relation(first)) => self.plan.ties.arc(first),
            _ => None,
        };
        let arc = arc.and_then(|(place, _)| self.scene().relations.get(place));
        let Some(arc) = arc else {
            let frame = self.place_of_lead(id)?;
            return Some(vec![(Point::new(frame.min.x, frame.max.y), frame.max)]);
        };
        let placed = self.view.relation(&self.arc_now(arc))?;
        let points: Vec<Point> = placed.line().collect();
        Some(points.windows(2).map(|ends| (ends[0], ends[1])).collect())
    }

    /// Les mots que l'on lit en ce moment sur les relations, à l'écran.
    pub(super) fn words_of_relations(&self) -> Vec<(Target, Rect)> {
        let seen = self.seen_relations();
        let words = seen.iter().filter_map(|own| {
            let first = own.relation.relations.first()?;
            let place = self.view.label(own.relation.word.as_ref()?)?.place;
            Some((Target::Relation(*first), place))
        });
        words.collect()
    }

    /// La place à l'écran du renvoi de cette relation, s'il se montre : elle va à une autre page.
    pub(super) fn place_of_lead(&self, id: &ObjectId) -> Option<Rect> {
        let own = self.relation(id)?;
        let mut all = self.leading_relations().iter();
        let leading = all.find(|leading| {
            let mut others = leading.others.iter();
            others.any(|(other, _)| *other == own.a || *other == own.b)
        })?;
        self.view.exit(&leading.exit, true).frame
    }

    /// Ce que dit le lecteur d'écran : « Relation : SRV-Web utilise SRV-Base, SQL. En service. », et si elle est choisie. Un arc qui en
    /// réunit plusieurs dit leur nombre, sauf si l'une d'elles est choisie seule.
    pub(super) fn spoken_relation(&self, id: &ObjectId, chosen: bool) -> Option<String> {
        let all = match self.plan.target(id.as_str()) {
            Some(Target::Relation(first)) if self.alone() != Some(id) => self.arc_ids(first).len(),
            _ => 1,
        };
        let own = if all > 1 {
            said::between(&self.document, self.relation(id)?, all)
        } else {
            said::spoken(self, id)?
        };
        Some(if chosen { format!("{own} Choisie.") } else { own })
    }
}
