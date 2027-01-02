//! Les relations à l'écran : lesquelles se montrent, lesquelles ressortent, et où mènent celles qui vont à une autre page.
//!
//! Le plan les trace toutes ; ici se choisit ce que l'on en voit. Ce choix vaut pour l'onglet et ne s'enregistre pas.

use super::{Insets, Session, Way};
use crate::plan::Version;
use kyf_layout::{Away, relations};
use kyf_model::ObjectId;
use kyf_scene::exit::Exit;
use kyf_scene::relation::Relation;
use kyf_scene::{Point, Rect, Scene, Shape, View};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// À partir de ce nombre sur une page, seules celles de ce qui est choisi se montrent, tant que l'utilisateur n'a rien demandé.
pub const MANY: usize = 21;
/// Autour de l'écran, ce qui se dessine encore : un mot peut dépasser de son arc.
const AROUND: f64 = 200.0;

/// Les relations que l'on voit : menu « Affichage », « Relations ».
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Relations {
    /// Toutes.
    All,
    /// Celles des équipements choisis.
    Chosen,
    /// Aucune.
    Hidden,
}

impl Relations {
    /// Ce que l'on voit d'une page qui en a autant.
    pub(crate) fn of(wanted: Option<Self>, number: usize) -> Self {
        wanted.unwrap_or(if number < MANY { Self::All } else { Self::Chosen })
    }
}

/// Comment une relation se dessine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Strength {
    /// Comme d'ordinaire.
    Plain,
    /// Elle tient à un équipement choisi.
    Strong,
    /// Un équipement est choisi, et ce n'est pas le sien.
    Pale,
    /// Elle est choisie elle-même, ou l'une de celles que l'arc réunit.
    Chosen,
}

/// Une relation à dessiner.
#[derive(Clone, Debug, PartialEq)]
pub struct Seen<'a> {
    /// Son arc, et son mot s'il s'écrit.
    pub relation: Cow<'a, Relation>,
    /// Comment.
    pub strength: Strength,
}

/// Un renvoi vers une autre page : ce que l'équipement choisi y a comme relations.
#[derive(Clone, Debug, PartialEq)]
pub struct Leading {
    /// Son dessin. Son trait est celui d'une relation.
    pub exit: Exit,
    /// Les équipements où il mène, et leur page.
    pub others: Vec<(ObjectId, usize)>,
}

impl Leading {
    /// Où il mène : la page du premier, et ceux qui y sont.
    pub fn way(&self) -> Option<Way> {
        let (_, page) = *self.others.first()?;
        let there = self.others.iter().filter(|(_, other)| *other == page);
        Some(Way {
            page,
            objects: there.map(|(id, _)| id.clone()).collect(),
        })
    }
}

/// Ce qu'il y a à en montrer en ce moment.
#[derive(Default)]
pub(super) struct Shown {
    /// Ce que l'utilisateur a choisi de voir. `None` : rien, leur nombre décide.
    wanted: Option<Relations>,
    /// Celles de ce qui est choisi, leur mot plus gras.
    strong: Vec<Relation>,
    /// Celles dont le mot est sous une étiquette révélée, par leur première relation.
    covered: HashSet<usize>,
    /// Celles que le plan montre encore et que le document n'a plus.
    gone: HashSet<usize>,
    /// Les renvois, tels qu'ils se voient.
    leading: Vec<Leading>,
    /// Les mêmes là où le plan les pose d'abord, puis tous au-dessus, puis tous au-dessous.
    natural: Vec<Leading>,
    sides: Option<[Vec<Leading>; 2]>,
    /// Ce que les barres prennent de la fenêtre, et la vue pour laquelle les renvois y tiennent.
    bars: Insets,
    framed: Option<(View, Insets, Point)>,
    /// Si l'on en voit à sens unique, puis de réciproques.
    kinds: [bool; 2],
    /// Celles dont la sorte est inconnue, pour une copie qui n'a plus son fichier.
    newer: Option<Arc<HashSet<ObjectId>>>,
    /// Pour qui et pour quel état les renvois ont été placés.
    led: Option<(ObjectId, Version, Version)>,
}

impl Session {
    /// Ce que l'on voit des relations de cette page.
    pub fn relations(&self) -> Relations {
        Relations::of(self.related.wanted, self.sheet.relations().len())
    }

    /// Choisit celles que l'on voit, sur toutes les pages de cet onglet. Rien ne change dans le schéma.
    pub fn show_relations(&mut self, wanted: Relations) {
        self.show_relations_like(Some(wanted));
    }

    /// Ce que l'utilisateur a demandé. `None` : rien encore.
    pub fn asked_relations(&self) -> Option<Relations> {
        self.related.wanted
    }

    pub(crate) fn show_relations_like(&mut self, wanted: Option<Relations>) {
        if self.related.wanted != wanted {
            self.related.wanted = wanted;
            self.reveal_labels();
        }
    }

    /// Combien de relations de cette page ne se montrent pas en ce moment, équipement choisi ou non.
    pub fn hidden_relations(&self) -> usize {
        let all = self.sheet.relations().iter();
        // Une relation d'un équipement avec lui-même ne se dessine jamais.
        let all = all.filter(|own| own.a != own.b).count();
        if self.shows_every() { 0 } else { all }
    }

    /// Si l'on voit en ce moment des relations à sens unique, puis des réciproques : les lignes de la légende.
    pub fn relation_kinds(&self) -> [bool; 2] {
        self.related.kinds
    }

    /// Celles que voit l'onglet d'où vient cette copie, et leurs sortes inconnues.
    pub(crate) fn relate_like(&mut self, saving: &crate::files::Saving) {
        self.related.newer = Some(newer(&saving.kept, &self.sheet));
        self.related.wanted = saving.relations;
        self.reveal_labels();
    }

    /// La scène d'une image : ses relations n'y sont que si l'écran les montre toutes.
    pub(crate) fn pictured(&self) -> Cow<'_, Scene> {
        let scene = self.scene();
        if scene.relations.is_empty() || self.shows_every() {
            return Cow::Borrowed(scene);
        }
        Cow::Owned(Scene {
            relations: Vec::new(),
            ..scene.clone()
        })
    }

    /// Vrai si toutes celles de la page se montrent.
    fn shows_every(&self) -> bool {
        self.followed().is_none() && self.relations() == Relations::All
    }

    /// Vrai si cet arc tient à un équipement choisi.
    pub(super) fn is_strong(&self, own: &Relation) -> bool {
        let is_near = own.ends.iter().any(|end| self.chosen.devices.contains(end));
        is_near && self.relations() != Relations::Hidden
    }

    /// Vrai si cet arc est choisi. Il se voit alors toujours : on l'a demandé lui-même.
    pub(super) fn is_picked(&self, own: &Relation) -> bool {
        let first = own.relations.first();
        first.is_some_and(|first| self.chosen.relations.contains(first))
    }

    /// Les relations à dessiner, dans leur ordre : celles que l'écran peut toucher.
    pub fn seen_relations(&self) -> Vec<Seen<'_>> {
        let all = &self.plan.scene().relations;
        let mode = self.relations();
        if all.is_empty() || self.plan.following().is_some() {
            return Vec::new();
        }
        let screen = Rect::from_points(Point::default(), self.size).expand(AROUND);
        let has_choice = !self.chosen.devices.is_empty();
        let shifts = self.shifts();
        let seen = |own, strength| self.seen_as(own, strength, &shifts, &screen);
        let plain = if mode == Relations::All { &**all } else { &[] };
        let rest = plain.iter();
        let rest = rest.filter(|own| !self.is_picked(own) && (!has_choice || !self.is_strong(own)));
        let strength = if has_choice {
            Strength::Pale
        } else {
            Strength::Plain
        };
        let rest = rest.filter_map(|own| {
            let is_covered = own
                .relations
                .first()
                .is_some_and(|first| self.related.covered.contains(first));
            let own = if is_covered {
                Cow::Owned(Relation {
                    word: None,
                    ..own.clone()
                })
            } else {
                Cow::Borrowed(own)
            };
            seen(own, strength)
        });
        let strong = self.related.strong.iter();
        let strong = strong.filter_map(|own| {
            let strength = if self.is_picked(own) {
                Strength::Chosen
            } else {
                Strength::Strong
            };
            seen(Cow::Borrowed(own), strength)
        });
        // Celles du choix par-dessus les autres.
        rest.chain(strong).collect()
    }

    /// Un arc là où il est maintenant. `None` s'il n'est plus là, ou si l'écran ne peut pas le toucher.
    fn seen_as<'a>(
        &self,
        own: Cow<'a, Relation>,
        strength: Strength,
        shifts: &HashMap<usize, Point>,
        screen: &Rect,
    ) -> Option<Seen<'a>> {
        if self.related.gone.contains(own.relations.first()?) {
            return None;
        }
        let relation = shifted(own, shifts);
        let place = self.view.rect_to_screen(&relation.bounds());
        place.intersects(screen).then_some(Seen { relation, strength })
    }

    /// Cet arc du plan, là où il est maintenant.
    pub(super) fn arc_now<'a>(&self, own: &'a Relation) -> Cow<'a, Relation> {
        shifted(Cow::Borrowed(own), &self.shifts())
    }

    /// Les renvois des relations de l'équipement choisi vers d'autres pages. Rien tant que rien n'est choisi, ni pendant qu'il bouge.
    pub fn leading_relations(&self) -> &[Leading] {
        let is_still = self.live().is_none() && self.seen == self.plan.version();
        if is_still { &self.related.leading } else { &[] }
    }

    /// Le renvoi d'une relation dont le cadre est sous ce point : les équipements où il mène, et leur page.
    pub fn leading_at(&self, point: Point) -> Option<&Leading> {
        let holds = |own: &&Leading| {
            let frame = self.view.exit(&own.exit, true).frame;
            frame.is_some_and(|frame| frame.contains(point))
        };
        self.leading_relations().iter().find(holds)
    }

    /// À l'écran, ce que les relations de ce qui est choisi écrivent : leurs mots, et leurs renvois.
    pub(super) fn related_places(&self) -> Vec<Rect> {
        let words = self.related.strong.iter().filter_map(|own| own.word.as_ref());
        let words = words.filter_map(|word| Some(self.view.label(word)?.place));
        let frames = self.leading_relations().iter();
        let frames = frames.filter_map(|own| self.view.exit(&own.exit, true).frame);
        words.chain(frames).collect()
    }

    /// Une relation d'un équipement avec lui-même se garde, et ne se dessine pas.
    pub fn is_drawn(&self, relation: &ObjectId) -> bool {
        let mut all = self.sheet.relations().iter();
        all.any(|own| own.id == *relation && own.a != own.b)
    }

    /// De combien chaque équipement du plan a bougé, pendant un geste et jusqu'au plan qui le montre.
    fn shifts(&self) -> HashMap<usize, Point> {
        let Some(live) = self.live() else {
            return HashMap::new();
        };
        let by = self.dragged().unwrap_or_default();
        let devices = self.plan.document().devices().iter().enumerate();
        let moved = devices.filter(|(_, from)| live.touches(&from.id));
        let moved = moved.filter_map(|(rank, from)| {
            let (from, to) = (from.position, self.sheet.device(&from.id)?.position);
            Some((rank, Point::new(to.x + by.x - from.x, to.y + by.y - from.y)))
        });
        moved.collect()
    }

    /// Revoit tout cela : le plan, le document, le choix, le survol ou le zoom vient de changer.
    pub(super) fn relate(&mut self) {
        let mut own = std::mem::take(&mut self.related);
        own.strong.clear();
        own.covered.clear();
        own.gone.clear();
        own.kinds = [false; 2];
        let plan = Arc::clone(&self.plan);
        let all = &plan.scene().relations;
        self.related = own;
        self.lead();
        if all.is_empty() || plan.following().is_some() {
            return;
        }
        if self.seen != plan.version() || self.near.is_some() {
            self.related.gone = self.gone(all);
        }
        self.related.kinds = self.kinds(all);
        // Ce qu'un voisinage cache ne prend la place d'aucun mot.
        let all: Vec<&Relation> = all.iter().filter(|own| self.shows_arc(own)).collect();
        let zoom = self.view.zoom;
        let labels = self.revealed.items.iter();
        let mut taken: Vec<Rect> = labels
            .filter_map(|(item, _)| match &item.shape {
                Shape::Label(label) if label.shows(zoom) => Some(label.area(zoom)),
                _ => None,
            })
            .collect();
        let is_all = self.relations() == Relations::All;
        let words = |own: &&Relation| own.word.as_ref().is_some_and(|word| word.shows(zoom));
        let zone = |own: &Relation| own.word.as_ref().map(|word| word.area(zoom));
        if is_all && !taken.is_empty() {
            let covered = all.iter().copied().filter(words).filter(|own| {
                let zone = zone(own);
                zone.is_some_and(|zone| taken.iter().any(|taken| taken.intersects(&zone)))
            });
            self.related.covered = covered.filter_map(|own| own.relations.first().copied()).collect();
        }
        if self.chosen.devices.is_empty() && self.chosen.relations.is_empty() {
            return;
        }
        let strong = all.iter().copied();
        let strong = strong.filter(|own| self.is_strong(own) || self.is_picked(own));
        let mut strong: Vec<Relation> = strong.cloned().collect();
        let around = strong
            .iter()
            .map(Relation::bounds)
            .reduce(|all, one| all.union(&one));
        let Some(around) = around else { return };
        if is_all {
            let others = all.iter().copied().filter(words);
            let others = others.filter(|own| !self.is_strong(own) && !self.is_picked(own));
            let others = others.filter_map(zone);
            taken.extend(others.filter(|zone| zone.intersects(&around)));
        }
        for leading in self.leading_relations() {
            let frame = self.view.exit(&leading.exit, true).frame;
            let frame = frame
                .map(|frame| Rect::from_points(self.view.to_plan(frame.min), self.view.to_plan(frame.max)));
            taken.extend(frame);
        }
        // Ni une note, ni le titre d'une zone.
        let drawn = plan.scene().items.iter().filter_map(|item| match &item.shape {
            Shape::Title(title) => Some(title.reach()),
            Shape::Note(note) => Some(note.rect),
            _ => None,
        });
        taken.extend(drawn.filter(|zone| zone.intersects(&around)));
        let newer = self.newer_kinds();
        let mut labels = plan.labels();
        relations::strengthen(plan.document(), &newer, &mut labels, &mut strong, taken, zoom);
        drop(labels);
        self.related.strong = strong;
    }

    /// Les relations de la page dont le fichier dit une sorte que cette version ne connaît pas.
    pub(crate) fn newer_kinds(&self) -> Arc<HashSet<ObjectId>> {
        let known = self.related.newer.as_ref();
        known.map_or_else(|| newer(&self.kept, &self.sheet), Arc::clone)
    }

    /// Voir [`Self::relation_kinds`].
    fn kinds(&self, all: &[Relation]) -> [bool; 2] {
        let is_all = self.relations() == Relations::All;
        let newer = self.newer_kinds();
        let document = self.plan.document().relations();
        let seen = all
            .iter()
            .filter(|own| is_all || self.is_strong(own) || self.is_picked(own));
        let seen = seen.filter(|own| {
            own.relations
                .first()
                .is_none_or(|first| !self.related.gone.contains(first))
        });
        let seen = seen.flat_map(|own| own.relations.iter().filter_map(|rank| document.get(*rank)));
        let mut kinds = [false; 2];
        // Une sorte inconnue n'a pas de flèche, et son mot la dit.
        for own in seen.filter(|own| !newer.contains(&own.id)) {
            kinds[usize::from(own.kind.is_mutual())] = true;
        }
        kinds
    }

    /// Les arcs du plan dont une relation n'est plus là, et ceux qu'un voisinage cache, par leur première.
    fn gone(&self, all: &[Relation]) -> HashSet<usize> {
        let own: HashSet<&ObjectId> = self.sheet.relations().iter().map(|own| &own.id).collect();
        let shown = self.plan.document().relations();
        let is_gone = |rank: &usize| shown.get(*rank).is_none_or(|was| !own.contains(&was.id));
        let is_old = self.seen != self.plan.version();
        let gone = all.iter().filter(|own| {
            let is_gone = is_old && own.relations.iter().any(is_gone);
            is_gone || !self.shows_arc(own)
        });
        gone.filter_map(|own| own.relations.first().copied()).collect()
    }

    /// Place les renvois de l'équipement choisi, s'il est seul.
    fn lead(&mut self) {
        let is_hidden = self.followed().is_some() || self.relations() == Relations::Hidden;
        let chosen = self
            .chosen
            .device()
            .or_else(|| self.near_end())
            .filter(|_| !is_hidden && self.document.page_count() > 1)
            .filter(|rank| {
                // D'un voisinage, seul l'équipement du centre montre ce qui mène ailleurs.
                let device = self.plan.document().devices().get(*rank);
                let centre = self.neighbours().map(|near| &near.centre);
                centre.is_none_or(|centre| device.is_some_and(|device| device.id == *centre))
            });
        let device =
            chosen.and_then(|rank| Some((rank, self.plan.document().devices().get(rank)?.id.clone())));
        let Some((rank, id)) = device else {
            self.related.led = None;
            self.related.leading.clear();
            self.related.natural.clear();
            self.related.sides = None;
            return;
        };
        let key = (id, self.version, self.plan.version());
        if self.related.led.as_ref() != Some(&key) {
            self.related.natural = self.led(rank, &key.0, None);
            self.related.sides = None;
            self.related.led = Some(key);
        }
        self.frame_leads();
    }

    /// Les renvois de cet équipement, `only` du même côté.
    fn led(&self, rank: usize, id: &ObjectId, only: Option<bool>) -> Vec<Leading> {
        let mut known = HashSet::new();
        let others = self.document.relations().iter().filter_map(|own| {
            let other = match (own.a == *id, own.b == *id) {
                (true, false) => &own.b,
                (false, true) => &own.a,
                _ => return None,
            };
            let is_away = self.sheet.rank(other).is_none() && known.insert(other);
            is_away.then_some(other)
        });
        let others: Vec<(ObjectId, usize)> = others
            .filter_map(|other| Some((other.clone(), self.page_with(other)?)))
            .collect();
        let away = others.iter().filter_map(|(id, page)| {
            let other = self.document.device(id)?;
            Some(Away {
                name: &other.name,
                kind: &other.kind,
                page: &self.document.pages().get(*page)?.name,
            })
        });
        let away: Vec<Away<'_>> = away.collect();
        let leading = if away.len() == others.len() {
            kyf_layout::related(self.plan.document(), self.plan.scene(), rank, &away, only)
        } else {
            Vec::new()
        };
        let leading = leading.into_iter().map(|(exit, ranks)| Leading {
            exit,
            others: ranks
                .into_iter()
                .filter_map(|rank| others.get(rank).cloned())
                .collect(),
        });
        leading.collect()
    }

    /// Ce que les barres laissent du plan a changé, ou la vue : les renvois y restent. À appeler avant de dessiner.
    pub fn keep_leads(&mut self, bars: Insets) {
        self.related.bars = bars;
        if self.related.natural.is_empty() || self.related.framed == Some((self.view, bars, self.size)) {
            return;
        }
        let before = std::mem::take(&mut self.related.leading);
        self.frame_leads();
        if self.related.leading != before {
            // Les mots leur laissent la place.
            self.relate();
        }
    }

    /// Choisit de quel côté ils tiennent entre les barres, puis les décale s'ils dépassent à gauche ou à droite.
    fn frame_leads(&mut self) {
        let bars = self.related.bars;
        self.related.framed = Some((self.view, bars, self.size));
        let natural = self.related.natural.clone();
        let Some((id, ..)) = self.related.led.clone() else {
            return;
        };
        let free = self.between(bars);
        let is_seen = self.place(&id).is_some_and(|place| free.contains(place.center()));
        if !is_seen {
            self.related.leading = natural;
            return;
        }
        let over = |all: &[Leading]| {
            let frames = all.iter().filter_map(|own| self.view.exit(&own.exit, true).frame);
            frames
                .filter(|frame| frame.min.y < free.min.y || frame.max.y > free.max.y)
                .count()
        };
        let mut best = (over(&natural), natural);
        if best.0 > 0 {
            let sides = self.related.sides.take().unwrap_or_else(|| {
                let rank = self.plan.document().rank(&id);
                [true, false].map(|up| rank.map_or_else(Vec::new, |rank| self.led(rank, &id, Some(up))))
            });
            for side in &sides {
                let out = over(side);
                if out < best.0 && side.len() == best.1.len() {
                    best = (out, side.clone());
                }
            }
            self.related.sides = Some(sides);
        }
        let mut leading = best.1;
        for up in [true, false] {
            // Ceux d'un même côté se décalent ensemble : ils ne se recouvrent pas.
            let frames = leading.iter().filter(|own| own.exit.up == up);
            let frames = frames.filter_map(|own| self.view.exit(&own.exit, true).frame);
            let Some(all) = frames.reduce(|all, one| all.union(&one)) else {
                continue;
            };
            let by = (free.max.x - all.max.x).min(0.0);
            let by = by + (free.min.x - all.min.x - by).max(0.0);
            if by == 0.0 {
                continue;
            }
            for own in leading.iter_mut().filter(|own| own.exit.up == up) {
                own.exit.aside = own.exit.aside.map(|at| at + by);
            }
        }
        self.related.leading = leading;
    }
}

/// Cet arc, ses équipements décalés d'autant.
fn shifted<'a>(own: Cow<'a, Relation>, shifts: &HashMap<usize, Point>) -> Cow<'a, Relation> {
    match own.ends.map(|end| shifts.get(&end).copied()) {
        [None, None] => own,
        by => Cow::Owned(own.moved(by.map(Option::unwrap_or_default))),
    }
}

/// Voir [`Session::newer_kinds`].
pub(crate) fn newer(kept: &kyf_format::Kept, document: &kyf_model::Document) -> Arc<HashSet<ObjectId>> {
    if !kept.has_unknown() {
        return Arc::default();
    }
    let all = document.relations().iter().map(|own| &own.id);
    let newer = all.filter(|id| !kept.unknown_relation(id).is_empty());
    Arc::new(newer.cloned().collect())
}
