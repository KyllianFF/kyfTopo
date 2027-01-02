//! Les pages d'un schéma ouvert : celle que l'on regarde, et ce que gardent les autres.
//!
//! Le document est toujours entier. Le plan, lui, ne montre qu'une page : [`Session::sheet`]. Toutes les places, tout ce qui se vise et
//! se choisit viennent d'elle ; tout ce qui s'enregistre ou se compte vient du document.

use super::{Frame, Session};
use crate::plan::{Plan, Version, routes_after};
use crate::texts;
use kyf_format::Routes;
use kyf_layout::Hints;
use kyf_model::{Device, Document, Link, ObjectId};
use kyf_scene::{Point, View};
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

/// Jusqu'à tant d'équipements, le plan d'une page se calcule dès qu'on y va. Au-delà, il arrive un peu après, comme tout autre.
const AT_ONCE: usize = 1_000;
/// Les plans gardés des autres pages, au plus : y revenir est alors immédiat.
const KEPT_PLANS: usize = 8;

/// Une page, où que soit son rang et même partie : « Annuler » la rend telle qu'on l'avait laissée. Un identifiant n'y suffit pas : la
/// seule page d'un schéma n'en a pas toujours.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(super) struct Sheet(u32);

/// Un fichier, tel qu'il a été lu.
pub(crate) struct Read {
    document: Arc<Document>,
    routes: Routes,
}

/// Le dernier dessin d'une page.
#[derive(Clone)]
pub(crate) enum Memory {
    /// Celui de son fichier : personne ne l'a encore regardée.
    Read(Arc<Read>, usize),
    /// Celui de ce qu'elle montrait alors. `None` : il vient d'un autre état, et reste à revoir pour celui-ci.
    Drawn(Option<Arc<Document>>, Arc<Hints>),
}

impl Memory {
    /// Son dessin seul : de quoi la redessiner pareille.
    pub(crate) fn hints(&self) -> Arc<Hints> {
        self.drawn().1
    }

    /// Ce qu'elle montrait, et son dessin.
    fn drawn(&self) -> (Option<Arc<Document>>, Arc<Hints>) {
        match self {
            Self::Read(read, page) => {
                let sheet = read.document.on_page(*page);
                let hints =
                    Hints::from_routes(&sheet, |id| read.routes.get(*page, id).map(crate::files::drawn));
                (Some(sheet), Arc::new(hints))
            }
            Self::Drawn(sheet, hints) => (sheet.clone(), Arc::clone(hints)),
        }
    }

    /// Écrit dans `routes` celles de cette page, telle que la montre `document` : ce que redonnerait son plan. Rien ne se calcule si
    /// elle n'a pas changé. À appeler hors du fil de la fenêtre.
    pub(crate) fn write(&self, document: &Arc<Document>, page: usize, routes: &mut Routes) {
        let sheet = document.on_page(page);
        if let Self::Read(read, own) = self
            && *read.document.on_page(*own) == *sheet
        {
            for (_, id, route) in read.routes.iter().filter(|(page, ..)| page == own) {
                routes.set(page, id.clone(), *route);
            }
            return;
        }
        let (before, mut hints) = self.drawn();
        if before.is_none_or(|before| *before != *sheet) {
            // S'il échoue, le dessin d'avant : le schéma compte plus que lui.
            let after = catch_unwind(AssertUnwindSafe(|| routes_after(&sheet, &hints)));
            hints = after.map_or(hints, Arc::new);
        }
        for (id, route) in hints.routes(&sheet) {
            routes.set(page, id.clone(), crate::files::written(&route));
        }
    }

    /// Ce qu'il coûte à retenir, en routes.
    fn len(&self) -> usize {
        match self {
            Self::Read(..) => 0,
            Self::Drawn(_, hints) => hints.len(),
        }
    }
}

/// D'où l'on regardait une page.
#[derive(Clone, Copy)]
struct Look {
    view: View,
    size: Point,
    frame: Option<Frame>,
    /// On y a déjà vu un équipement ou une zone : cette vue a été choisie pour ce qu'elle montre.
    is_filled: bool,
}

impl Look {
    /// Vrai si cette vue, laissée sur une page encore vide, ne dit rien de ce que la page montre maintenant.
    fn is_stale(&self, sheet: &Document) -> bool {
        !self.is_filled && is_filled(sheet)
    }
}

/// Vrai si cette page montre quelque chose.
fn is_filled(sheet: &Document) -> bool {
    !(sheet.devices().is_empty() && sheet.areas().is_empty() && sheet.notes().is_empty())
}

/// Ce que garde une page que l'on ne regarde pas.
#[derive(Clone)]
struct Left {
    memory: Memory,
    plan: Option<Arc<Plan>>,
    look: Option<Look>,
    /// Plus il est grand, plus on l'a quittée tard.
    stamp: u64,
}

/// Les dessins de toutes les pages.
pub(super) type Memories = HashMap<Sheet, Memory>;

/// Ce que pèsent ces dessins, en routes.
pub(super) fn weight(memories: &Memories) -> usize {
    memories.values().map(Memory::len).sum()
}

/// Où l'on va quand le document change.
#[derive(Clone, Debug, Default)]
pub(super) struct Turn {
    /// La page où aller, si elle existe. Sinon, on reste.
    pub to: Option<Sheet>,
    /// Ou celle-ci, qui vient d'arriver.
    pub new: Option<ObjectId>,
    /// La page dont elle est la copie.
    pub like: Option<Sheet>,
    /// La seule page du document qui n'en écrit aucune, avant ou après.
    pub lone: Option<Sheet>,
}

/// Les pages d'un schéma ouvert.
#[derive(Default)]
pub(super) struct Pages {
    /// Celle que l'on regarde, et son rang.
    here: Sheet,
    rank: usize,
    /// On y a déjà vu un équipement, même s'il n'y en a plus.
    was_filled: bool,
    /// La seule page d'un document qui n'en écrit aucune.
    lone: Sheet,
    known: HashMap<ObjectId, Sheet>,
    left: HashMap<Sheet, Left>,
    /// Combien de pages ont reçu leur numéro ; combien ont été quittées.
    count: u32,
    stamp: u64,
}

impl Pages {
    /// Les pages de ce document. La première se regarde ; les autres gardent le dessin du fichier.
    pub fn new(document: &Arc<Document>, routes: Option<&Routes>) -> Self {
        let mut all = Self::default();
        all.number(document, true);
        if document.page_count() < 2 {
            return all;
        }
        all.here = all.at(document, 0);
        let read = Arc::new(Read {
            document: Arc::clone(document),
            routes: routes.cloned().unwrap_or_default(),
        });
        for page in 1..document.page_count() {
            let left = Left {
                memory: Memory::Read(Arc::clone(&read), page),
                plan: None,
                look: None,
                stamp: 0,
            };
            all.left.insert(all.at(document, page), left);
        }
        all
    }

    /// Les pages de ce document pour qui ne regarde que celle-ci : les autres ne gardent rien.
    pub fn only(document: &Document, page: usize) -> Self {
        let mut all = Self {
            rank: page,
            ..Self::default()
        };
        all.number(document, true);
        all.here = all.at(document, page);
        all
    }

    /// Donne un numéro à chaque page qui n'en a pas. `was_lone` : le document n'en écrivait aucune ; la sienne est alors la première.
    fn number(&mut self, document: &Document, was_lone: bool) {
        for (rank, page) in document.pages().iter().enumerate() {
            if self.known.contains_key(&page.id) {
                continue;
            }
            let sheet = if rank == 0 && was_lone {
                self.lone
            } else {
                self.count += 1;
                Sheet(self.count)
            };
            self.known.insert(page.id.clone(), sheet);
        }
    }

    /// La page de ce rang.
    fn at(&self, document: &Document, rank: usize) -> Sheet {
        let page = document.pages().get(rank);
        page.and_then(|page| self.known.get(&page.id))
            .copied()
            .unwrap_or(self.lone)
    }

    /// Le rang d'une page dans ce document. `None` si elle n'y est pas.
    fn rank_of(&self, document: &Document, sheet: Sheet) -> Option<usize> {
        (0..document.page_count()).find(|rank| self.at(document, *rank) == sheet)
    }

    /// Celle que l'on regarde.
    pub fn here(&self) -> Sheet {
        self.here
    }

    /// Oublie les plans des pages quittées il y a le plus longtemps.
    fn shed(&mut self) {
        let plans = self.left.values().filter(|left| left.plan.is_some());
        let mut stamps: Vec<u64> = plans.map(|left| left.stamp).collect();
        if stamps.len() <= KEPT_PLANS {
            return;
        }
        stamps.sort_unstable();
        let oldest = stamps[stamps.len() - KEPT_PLANS];
        for left in self.left.values_mut().filter(|left| left.stamp < oldest) {
            left.plan = None;
        }
    }

    /// Le dessin de chaque page quittée.
    fn memories(&self) -> Memories {
        let left = self.left.iter();
        left.map(|(sheet, left)| (*sheet, left.memory.clone())).collect()
    }

    /// Change le dessin d'une page que l'on ne regarde pas.
    pub fn revise(&mut self, sheet: Sheet, change: impl FnOnce(&Hints) -> Hints) {
        if let Some(left) = self.left.get_mut(&sheet) {
            let (_, hints) = left.memory.drawn();
            left.memory = Memory::Drawn(None, Arc::new(change(&hints)));
        }
    }
}

impl Session {
    /// Ce que montre la page que l'on regarde : un document d'une seule page. Le document lui-même s'il n'en a qu'une.
    ///
    /// Tout ce qui parle de places en vient. Les commandes, elles, se donnent au document entier : voir [`Session::play`].
    pub fn sheet(&self) -> &Arc<Document> {
        &self.sheet
    }

    /// Le rang de la page que l'on regarde.
    pub fn page(&self) -> usize {
        self.pages.rank
    }

    /// Ce qui distingue la page que l'on regarde de toutes les autres, même si son rang ou son nom changent.
    pub fn page_mark(&self) -> u32 {
        self.pages.here.0
    }

    /// Le numéro de ce que montre cette page : un autre quand elle change, ou que l'on va à une autre. Celui du plan une fois qu'il la
    /// montre. Avec une seule page, c'est [`Session::version`].
    pub fn seen(&self) -> Version {
        self.seen
    }

    /// Regarde une autre page, là où on l'avait laissée ; la première fois, tout entière. Rien n'y est choisi. Ce n'est pas un pas.
    /// Faux si elle n'existe pas, ou si c'est déjà elle.
    pub fn go_to_page(&mut self, page: usize) -> bool {
        if page == self.pages.rank || page >= self.document.page_count() {
            return false;
        }
        self.cancel_drag();
        self.leave();
        self.enter(page);
        true
    }

    /// La page voisine, ou `None` au bout.
    pub fn next_page(&self, forward: bool) -> Option<usize> {
        if forward {
            Some(self.pages.rank + 1).filter(|page| *page < self.document.page_count())
        } else {
            self.pages.rank.checked_sub(1)
        }
    }

    /// Ce que dit un lecteur d'écran en arrivant sur cette page.
    pub fn spoken_page(&self) -> String {
        texts::spoken_page(&self.document, self.pages.rank)
    }

    /// Vrai si l'on a déjà regardé cette page : y revenir rend la vue que l'on avait laissée. Quittée vide puis remplie d'ailleurs, elle
    /// est à découvrir.
    pub fn has_seen(&self, page: usize) -> bool {
        let left = self.pages.left.get(&self.pages.at(&self.document, page));
        let look = left.and_then(|left| left.look);
        let keeps = |look: Look| look.is_filled || !look.is_stale(&self.document.on_page(page));
        page == self.pages.rank || look.is_some_and(keeps)
    }

    /// Une page où cet objet se voit : celle que l'on regarde d'abord, puis la première. Un câble dont les deux bouts ne sont jamais
    /// ensemble se voit sur la page de son premier bout.
    pub fn page_with(&self, id: &ObjectId) -> Option<usize> {
        let document = &self.document;
        let pages = || [self.pages.rank].into_iter().chain(0..document.page_count());
        if let Some(device) = document.device(id) {
            return pages().find(|page| document.place_on(device, *page).is_some());
        }
        if let Some(own) = self.relation(id) {
            let ends = [&own.a, &own.b].map(|end| document.device(end));
            let has = |page: &usize| {
                let mut ends = ends.iter().flatten();
                ends.all(|end| document.place_on(end, *page).is_some())
            };
            return pages().find(has).or_else(|| self.page_with(&own.a));
        }
        let link = document.links().iter().find(|link| link.id == *id)?;
        let shown = pages().find(|page| document.shows(link, *page));
        shown.or_else(|| self.page_with(&link.a.device))
    }

    /// Va à la page qui montre le plus de ces objets : voir [`Session::best_page`]. Vrai si c'en est une autre.
    pub fn turn_to(&mut self, ids: &[ObjectId]) -> bool {
        self.best_page(ids).is_some_and(|page| self.go_to_page(page))
    }

    /// La page qui montre le plus de ces objets. `None` si aucune n'en montre plus que celle que l'on regarde.
    pub fn best_page(&self, ids: &[ObjectId]) -> Option<usize> {
        let document = &self.document;
        if document.page_count() < 2 {
            return None;
        }
        let links = document.links().iter().filter(|link| ids.contains(&link.id));
        let links: Vec<&Link> = links.collect();
        let devices: Vec<&Device> = ids.iter().filter_map(|id| document.device(id)).collect();
        let count = |page: usize| {
            let links = links.iter().filter(|link| document.shows(link, page)).count();
            let devices = devices
                .iter()
                .filter(|device| document.place_on(device, page).is_some());
            links + devices.count()
        };
        let pages = (0..document.page_count()).filter(|page| *page != self.pages.rank);
        let pages = pages.map(|page| (count(page), page));
        // La première, à égalité.
        let best = pages.max_by_key(|(count, page)| (*count, Reverse(*page)));
        let best = best.filter(|(most, _)| *most > count(self.pages.rank));
        best.map(|(_, page)| page)
    }

    /// Ce qui est choisi et se voit sur cette page : sans les câbles qui mènent à une autre.
    pub fn selected_here(&self) -> Vec<ObjectId> {
        if self.document.page_count() < 2 {
            return self.selection.clone();
        }
        let links: HashSet<&ObjectId> = self.sheet.links().iter().map(|link| &link.id).collect();
        let areas = self.sheet.areas().iter().map(|area| &area.id);
        let notes = self.sheet.notes().iter().map(|note| &note.id);
        let drawn: HashSet<&ObjectId> = areas.chain(notes).collect();
        let is_here =
            |id: &&ObjectId| self.sheet.rank(id).is_some() || links.contains(*id) || drawn.contains(*id);
        self.selection.iter().filter(is_here).cloned().collect()
    }

    /// Les dessins des autres pages, chacun avec son rang : de quoi les enregistrer.
    pub(super) fn others(&self) -> Vec<(usize, Memory)> {
        let ranks = (0..self.document.page_count()).filter(|rank| *rank != self.pages.rank);
        let others = ranks.map(|rank| {
            let left = self.pages.left.get(&self.pages.at(&self.document, rank));
            // Une page neuve que personne n'a encore regardée se dessine pour son fichier.
            let new = || Memory::Drawn(None, Arc::default());
            (rank, left.map_or_else(new, |left| left.memory.clone()))
        });
        others.collect()
    }

    /// Ce que cette page garderait si on la quittait.
    fn looked(&self) -> Left {
        // Annuler, ou un geste qui vient de finir, en laisse un que le plan ne montre pas encore.
        let is_drawn = Arc::ptr_eq(&self.memory, &self.plan.memory);
        let drawn = is_drawn.then(|| Arc::clone(self.plan.document()));
        Left {
            memory: Memory::Drawn(drawn, Arc::clone(&self.memory)),
            plan: Some(Arc::clone(&self.plan)),
            look: Some(Look {
                view: self.view,
                size: self.size,
                frame: self.frame,
                is_filled: self.pages.was_filled || is_filled(&self.sheet),
            }),
            stamp: self.pages.stamp,
        }
    }

    fn leave(&mut self) {
        // Un voisinage ne vaut que pour sa page, qui se retrouvera telle qu'avant lui.
        self.leave_near();
        self.pages.stamp += 1;
        let left = self.looked();
        // Une page encore jamais dessinée n'a rien à retenir de plus que ce qu'elle avait.
        if !self.is_undrawn {
            self.pages.left.insert(self.pages.here, left);
            self.pages.shed();
        }
    }

    /// Regarde cette page. Celle d'avant est déjà quittée.
    fn enter(&mut self, page: usize) {
        self.pages.rank = page;
        self.pages.here = self.pages.at(&self.document, page);
        self.sheet = self.document.on_page(page);
        self.seen = Version::next();
        self.follow_again();
        let left = self.pages.left.get(&self.pages.here).cloned();
        let (plan, look) = match left {
            Some(left) => {
                (_, self.memory) = left.memory.drawn();
                match left.look {
                    Some(look) if look.is_stale(&self.sheet) => (None, None),
                    look => (left.plan, look),
                }
            }
            None => {
                self.memory = Arc::default();
                (None, None)
            }
        };
        self.pages.was_filled = look.is_some_and(|look| look.is_filled);
        let is_small = self.sheet.devices().len() <= AT_ONCE;
        let is_ready = plan
            .as_ref()
            .is_some_and(|plan| **plan.document() == *self.sheet && (!is_small || self.follows_as(plan)));
        self.is_undrawn = false;
        let plan = match plan {
            Some(plan) if is_ready => {
                // Il suit peut-être encore le VLAN d'avant : [`Session::draft`] le dit.
                self.seen = plan.version();
                plan
            }
            plan if is_small => {
                drop(plan);
                Arc::new(self.drafted().compute())
            }
            Some(plan) => plan,
            None => {
                self.is_undrawn = true;
                Arc::new(Plan::empty())
            }
        };
        self.plan = plan;
        if self.plan.version() == self.seen {
            self.remember(Arc::clone(&self.plan.memory));
        }
        (self.dropped, self.hovered, self.chained) = (None, None, None);
        (self.current, self.apart, self.plugged) = (None, None, None);
        self.selection.clear();
        self.revealed = super::Revealed::default();
        self.look_from(look);
        self.look_again();
    }

    /// Reprend une page là où on l'avait laissée, à la taille de maintenant.
    fn look_from(&mut self, look: Option<Look>) {
        let Some(look) = look else {
            self.frame = None;
            if !self.is_undrawn {
                self.fit(self.room);
            }
            return;
        };
        self.look_back(look.view, look.size, look.frame);
    }

    /// Reprend une vue prise quand la zone de dessin avait cette taille.
    pub(super) fn look_back(&mut self, view: View, size: Point, frame: Option<Frame>) {
        let (now, room) = (self.size, self.room);
        (self.size, self.frame) = (size, frame);
        self.set_view(view);
        self.reframe(now.x, now.y, room, false);
        self.size = now;
    }

    /// Le premier plan d'une page trop grande pour l'attendre : il se montre en entier.
    pub(super) fn first_look(&mut self) {
        if std::mem::take(&mut self.is_undrawn) {
            self.fit(self.room);
        }
    }

    /// Le document vient de changer : retrouve la page regardée, ou va là où le dit `turn`. Partie, la suivante prend sa place, sinon la
    /// dernière. `was_lone` : le document d'avant n'écrivait aucune page. Vrai si l'on regarde maintenant une autre page.
    pub(super) fn turn(&mut self, turn: Turn, was_lone: bool) -> bool {
        if let Some(lone) = turn.lone.filter(|_| self.document.pages().is_empty()) {
            self.pages.lone = lone;
        }
        self.pages.number(&self.document, was_lone);
        let new = turn
            .new
            .as_ref()
            .and_then(|new| self.pages.known.get(new).copied());
        if let (Some(new), Some(source)) = (new, turn.like) {
            // Elle montre la même chose, dessinée pareil et vue du même endroit.
            let left = if source == self.pages.here {
                self.leave_near();
                Some(self.looked())
            } else {
                self.pages.left.get(&source).cloned()
            };
            self.pages.left.extend(left.map(|left| (new, left)));
        }
        let rank = |sheet| self.pages.rank_of(&self.document, sheet);
        let page = new.or(turn.to).and_then(rank).or_else(|| rank(self.pages.here));
        let page = page.unwrap_or_else(|| self.pages.rank.min(self.document.page_count() - 1));
        if self.pages.at(&self.document, page) != self.pages.here {
            self.leave();
            self.enter(page);
            return true;
        }
        self.pages.rank = page;
        let sheet = self.document.on_page(page);
        // Ailleurs que sur cette page, rien n'est à redessiner ici.
        if self.document.page_count() < 2 || *sheet != *self.sheet {
            self.seen = self.version;
            self.pages.was_filled |= is_filled(&self.sheet);
            self.sheet = sheet;
        } else if self.plan.version() == self.seen {
            self.remember(Arc::clone(&self.plan.memory));
        }
        false
    }

    /// La page de ce rang, pour un pas à annuler.
    pub(super) fn sheet_at(&self, page: usize) -> Sheet {
        self.pages.at(&self.document, page)
    }

    /// Reprend le document, et les dessins de toutes les pages, d'un autre : une version du même schéma. Rend les dessins d'avant, puis
    /// ceux d'après.
    pub(super) fn draw_like(&mut self, past: &Self, document: Arc<Document>) -> (Memories, Memories) {
        self.leave();
        let before = self.pages.memories();
        let was_lone = self.document.pages().is_empty();
        (self.document, self.version) = (document, Version::next());
        if self.document.pages().is_empty() {
            self.pages.lone = self.pages.here;
        }
        self.pages.number(&self.document, was_lone);
        for page in 0..self.document.page_count() {
            let (sheet, own) = (
                self.pages.at(&self.document, page),
                past.pages.at(&past.document, page),
            );
            let left = if own == past.pages.here {
                Some(past.looked())
            } else {
                past.pages.left.get(&own).cloned()
            };
            let look = self.pages.left.get(&sheet).and_then(|left| left.look);
            if let Some(left) = left {
                self.pages.left.insert(sheet, Left { look, ..left });
            }
        }
        let after = self.pages.memories();
        self.come_back(None);
        (before, after)
    }

    /// Annule ou refait un pas qui avait changé les dessins de toutes les pages : les voici.
    pub(super) fn redraw(&mut self, document: Document, memories: &Memories, turn: &Turn) {
        self.leave();
        for (sheet, memory) in memories {
            if let Some(left) = self.pages.left.get_mut(sheet) {
                left.memory = memory.clone();
            }
        }
        (self.document, self.version) = (Arc::new(document), Version::next());
        if let Some(lone) = turn.lone.filter(|_| self.document.pages().is_empty()) {
            self.pages.lone = lone;
        }
        self.come_back(turn.to);
    }

    /// Retrouve la page que l'on vient de quitter, ou va à `to`. Ce qui était choisi le reste.
    fn come_back(&mut self, to: Option<Sheet>) {
        let rank = |sheet| self.pages.rank_of(&self.document, sheet);
        let page = to.and_then(rank).or_else(|| rank(self.pages.here));
        let page = page.unwrap_or_else(|| self.pages.rank.min(self.document.page_count() - 1));
        let (selection, current) = (self.selection.clone(), self.current.clone());
        let is_same = self.pages.at(&self.document, page) == self.pages.here;
        self.enter(page);
        if is_same {
            self.current = current.filter(|id| self.sheet.device(id).is_some());
            self.select_only(selection);
        }
    }

    /// Reprend les pages d'un autre, le même schéma relu : celle qu'il regardait, et la vue de chacune.
    pub(super) fn turn_like(&mut self, other: &Self) {
        let here = other.document.pages().get(other.pages.rank);
        let page = here.and_then(|page| self.document.page_rank(Some(&page.id)));
        if let Some(page) = page {
            self.go_to_page(page);
        }
        for page in 0..self.document.page_count() {
            let Some(id) = self.document.pages().get(page).map(|page| &page.id) else {
                continue;
            };
            let theirs = other.pages.known.get(id);
            let look = theirs.and_then(|own| other.pages.left.get(own)?.look);
            let own = self.pages.at(&self.document, page);
            if let Some(left) = self.pages.left.get_mut(&own) {
                left.look = look.map(|look| Look { frame: None, ..look });
            }
        }
    }
}

#[cfg(test)]
mod tests;
