//! Modifier le schéma ouvert : jouer une commande, annuler, rétablir, déplacer.
//!
//! Chaque action change le document tout de suite. Le plan suit : [`Session::draft`] donne le calcul à faire,
//! [`Session::receive`] en prend le résultat. Entre les deux, une autre action rend ce résultat périmé.

use super::Session;
use super::pages::{Memories, Sheet, Turn, weight};
use crate::focus::Target;
use crate::plan::{Draft, Plan, Version};
use crate::shortcuts::Action;
use kyf_edit::{Clip, Command, Extra, PageCommand, Refusal, RelationSetting, Report, Transaction};
use kyf_format::{Access, Forgotten, Kept, Kinds};
use kyf_layout::{Gesture, Hints, Lost};
use kyf_model::{Change, Device, Document, Landing, ModelError, ObjectId, Patch, Position};
use kyf_scene::{Point, Scene};
use std::borrow::Cow;
use std::collections::HashSet;
use std::fmt;
use std::sync::Arc;

/// Mémoire d'une route retenue, en octets : elle, ses deux équipements et sa place dans la table.
const ROUTE_WEIGHT: usize = 200;

/// Pourquoi une action est refusée. Rien n'a changé.
#[derive(Clone, Debug, PartialEq)]
pub enum Refused {
    /// La commande est impossible.
    Command(Refusal),
    /// Le document n'en veut pas : il ne tiendrait plus dans un fichier. Tout autre refus est un défaut du programme.
    Document(ModelError),
    /// Le schéma s'est ouvert en lecture seule : voir [`Session::access`].
    ReadOnly,
}

impl Refused {
    /// Code stable, à traduire par l'interface.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Command(refusal) => refusal.code(),
            Self::Document(error) => error.code(),
            Self::ReadOnly => "APP-001",
        }
    }
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Command(refusal) => refusal.fmt(f),
            Self::Document(error) => error.fmt(f),
            Self::ReadOnly => write!(f, "{} : ce schéma est ouvert en lecture seule", self.code()),
        }
    }
}

impl std::error::Error for Refused {}

impl From<Refusal> for Refused {
    fn from(refusal: Refusal) -> Self {
        Self::Command(refusal)
    }
}

impl From<ModelError> for Refused {
    fn from(error: ModelError) -> Self {
        Self::Document(error)
    }
}

/// Ce qu'un pas de l'historique a changé hors du document.
///
/// Les routes : avec elles, annuler rend aussi le même dessin, page par page.
#[derive(Default)]
pub(super) struct Aside {
    routes: Vec<(Sheet, Drawn)>,
    /// La page que l'on regardait en le faisant, puis celle que l'on a regardée ensuite : annuler ramène à la première.
    pages: Option<(Sheet, Sheet)>,
    /// La seule page du document qui n'en écrit aucune, avant ou après.
    lone: Option<Sheet>,
    /// Les dessins de toutes les pages, avant et après : un retour à une version les change tous.
    memories: Option<(Memories, Memories)>,
    /// Les mots inconnus du fichier que ce pas a remplacés.
    words: Forgotten,
    /// Tout ce que le fichier dit et qui ne se connaît pas, avant et après : un retour à une version le change en entier.
    kept: Option<(Arc<Kept>, Arc<Kept>)>,
    /// L'équipement à qui ce pas en a relié un neuf : annuler le choisit de nouveau.
    from: Option<ObjectId>,
}

/// Ce qu'un pas a changé du dessin d'une page : `back` mène de la mémoire d'après le pas à celle d'avant, et `forth` l'inverse.
#[derive(Default)]
struct Drawn {
    back: Lost,
    forth: Lost,
}

impl Aside {
    fn set_routes(&mut self, page: Sheet, before: &Hints, after: &Hints) {
        let drawn = Drawn {
            back: before.lost_in(after),
            forth: after.lost_in(before),
        };
        match self.routes.iter_mut().find(|(own, _)| *own == page) {
            Some((_, own)) => *own = drawn,
            None => self.routes.push((page, drawn)),
        }
    }

    /// Ce qu'il a changé de cette page.
    fn of(&self, page: Sheet) -> Option<&Drawn> {
        self.routes
            .iter()
            .find_map(|(own, drawn)| (*own == page).then_some(drawn))
    }
}

impl Extra for Aside {
    fn weight(&self) -> usize {
        let kept = self.kept.as_ref();
        let kept = kept.map_or(0, |(before, after)| before.weight() + after.weight());
        let routes = self.routes.iter();
        let routes = routes.map(|(_, drawn)| drawn.back.len() + drawn.forth.len());
        let memories = self.memories.as_ref();
        let memories = memories.map_or(0, |(before, after)| weight(before) + weight(after));
        (routes.sum::<usize>() + memories) * ROUTE_WEIGHT + self.words.weight() + kept
    }
}

/// Ce qui se dessine pendant un déplacement, puis jusqu'au plan qui le montre : tout le schéma, sans étiquette.
pub struct Live {
    still: Scene,
    moving: Scene,
    by: Point,
    touched: HashSet<ObjectId>,
    stamp: Version,
}

impl Live {
    /// Ce qui ne bouge pas. Ne change pas pendant le geste.
    pub fn still(&self) -> &Scene {
        &self.still
    }

    /// Un numéro qui change avec [`Live::still`] : la fenêtre peut garder son dessin tant qu'il reste le même.
    pub fn stamp(&self) -> Version {
        self.stamp
    }

    /// Par-dessus : les équipements déplacés et tous leurs câbles.
    pub fn moving(&self) -> &Scene {
        &self.moving
    }

    /// Le décalage depuis le départ, dans l'unité du plan. Il s'arrête au bord de celui-ci.
    pub fn by(&self) -> Point {
        self.by
    }

    /// Ce qui bouge, câbles compris.
    pub(super) fn moved(&self) -> impl Iterator<Item = &ObjectId> {
        self.touched.iter()
    }

    /// Vrai pour un équipement ou une zone que l'on déplace, ou un câble qui en touche un : ses étiquettes ne sont plus à leur place dans
    /// le plan.
    pub fn touches(&self, id: &ObjectId) -> bool {
        self.touched.contains(id)
    }
}

/// Un déplacement en cours.
pub(super) struct Drag {
    objects: Vec<ObjectId>,
    gesture: Gesture,
    live: Live,
}

impl Session {
    /// Joue une commande : un pas à annuler. Rend ce qui est parti ou arrivé ; `None` si rien n'a changé. Ce qui arrive est choisi, et
    /// seul choisi. Pendant un déplacement, elle est ignorée.
    ///
    /// # Errors
    /// Une commande impossible, ou un schéma en lecture seule : rien ne change.
    pub fn play(&mut self, command: &Command) -> Result<Option<Report>, Refused> {
        let (changed, report) = self.run(command)?;
        Ok(changed.then_some(report))
    }

    /// Colle cette copie, décalée d'autant, comme [`Session::play`]. `kinds` : les sortes de ses relations que cette version ne connaît pas ;
    /// elles le restent.
    ///
    /// # Errors
    /// Comme [`Session::play`].
    pub(crate) fn paste(
        &mut self,
        clip: &Arc<Clip>,
        by: Position,
        kinds: &Kinds,
    ) -> Result<Option<Report>, Refused> {
        let before = self.document.relations().len();
        let clip = Arc::clone(clip);
        let paste = Command::Paste {
            clip: Arc::clone(&clip),
            by,
        };
        let done = self.play(&paste)?;
        if done.is_some() && !kinds.is_empty() {
            let new = self.document.relations().iter().skip(before);
            let words = kinds.given(clip.relations().zip(new.map(|own| &own.id)));
            Arc::make_mut(&mut self.kept).forget(&words);
            self.history.revise(|done, _| {
                if let Some(step) = done {
                    step.words = words;
                }
            });
        }
        Ok(done)
    }

    /// Joue une commande qui complète la précédente : si rien n'a changé depuis l'état `since`, les deux s'annulent ensemble. Seul un
    /// réglage du schéma se joint ainsi ; le reste, ou ce qui vient trop tard, est un pas à part. Rend la même chose que
    /// [`Session::play`].
    ///
    /// # Errors
    /// Comme [`Session::play`].
    pub fn play_with(&mut self, command: &Command, since: Version) -> Result<Option<Report>, Refused> {
        if self.version != since || self.drag.is_some() {
            return self.play(command);
        }
        self.can_change()?;
        let Transaction { patch, report } = kyf_edit::plan(&self.document, command, &mut self.ids)?;
        if patch.is_empty() {
            return Ok(None);
        }
        let next = self.document.apply(&patch)?;
        if !self.kept.replaced_by(&patch).is_empty() || self.history.join(patch).is_err() {
            return self.play(command);
        }
        self.keep_near(&report);
        self.change(next, Turn::default());
        Ok(Some(report))
    }

    /// Supprime ce qui est choisi : un pas à annuler. Rend ce qui est parti, et ce qui reste parce qu'il est verrouillé. Un équipement
    /// qui est aussi sur une autre page ne quitte que celle-ci.
    ///
    /// # Errors
    /// Un schéma en lecture seule : rien ne change.
    pub fn delete_selection(&mut self) -> Result<Report, Refused> {
        let objects = self.selection.clone();
        Ok(self.run(&Command::Delete { objects })?.1)
    }

    /// Supprime ce qui est choisi de toutes les pages. Rend la même chose que [`Session::delete_selection`].
    ///
    /// # Errors
    /// Un schéma en lecture seule : rien ne change.
    pub fn erase_selection(&mut self) -> Result<Report, Refused> {
        let objects = self.selection.clone();
        Ok(self.run(&Command::Pages(PageCommand::Erase { objects }))?.1)
    }

    /// Vrai s'il se modifie. Sinon, on le regarde seulement.
    pub fn changes(&self) -> bool {
        self.can_change().is_ok()
    }

    /// Vrai si cette action se fait ici. Ce qui modifie se grise et se refuse quand le schéma se regarde seulement, annuler et rétablir
    /// compris.
    pub fn allows(&self, action: Action) -> bool {
        self.changes() || !(action.edits() || matches!(action, Action::Undo | Action::Redo))
    }

    /// Refuse si le schéma se regarde seulement.
    pub(crate) fn can_change(&self) -> Result<(), Refused> {
        match self.access {
            Access::Write if !self.frozen => Ok(()),
            _ => Err(Refused::ReadOnly),
        }
    }

    /// Vrai si quelque chose a changé.
    fn run(&mut self, command: &Command) -> Result<(bool, Report), Refused> {
        if self.drag.is_some() {
            return Ok((false, Report::default()));
        }
        self.can_change()?;
        let page = self.page();
        let Transaction { mut patch, report } =
            kyf_edit::plan_on(&self.document, &self.sheet, page, command, &mut self.ids)?;
        if let Command::Pages(PageCommand::Remove { page }) = command
            && let Some(last) = self.document.pages().get(1 - page.min(&1))
            && self.kept.knows(&last.id)
        {
            // Revenu à une seule page, le schéma n'écrit plus la sienne si elle n'a rien à dire. Son fichier, lui, en dit quelque chose.
            let is_last = |change: &Change<kyf_model::Page>| {
                change.after.is_none() && matches!(&change.before, Some((_, page)) if page.id == last.id)
            };
            patch.pages.retain(|change| !is_last(change));
        }
        if patch.is_empty() {
            return Ok((self.replace_word(command), report));
        }
        let next = self.document.apply(&patch)?;
        // La seule page du document qui n'en écrit aucune, avant ou après.
        let lone = match command {
            _ if self.document.pages().is_empty() => next.pages().first(),
            Command::Pages(PageCommand::Remove { page }) => self.document.pages().get(1 - page.min(&1)),
            _ => None,
        };
        let words = unsettled(&patch, [&self.document, &next], lone.map(|page| &page.id));
        let words = self.kept.replaced_by(&words);
        if !words.is_empty() {
            Arc::make_mut(&mut self.kept).forget(&words);
        }
        // Un nouveau pas commence sans routes perdues : le document d'après a la même mémoire que celui d'avant.
        self.history.push(patch);
        let from = match command {
            Command::Attach { from, .. } => Some(from.clone()),
            _ => None,
        };
        let turn = self.turn_for(command, &report, &next);
        let (before, lone) = (self.pages.here(), turn.lone);
        self.history.revise(|done, _| {
            if let Some(step) = done {
                step.words = words;
                step.from.clone_from(&from);
            }
        });
        if let Some(memory) = self.memory.unseen() {
            // Ce qui n'a été vu que pendant un geste est à revoir : cette action l'a peut-être couvert.
            self.remember(Arc::new(memory));
        }
        self.keep_near(&report);
        self.change(next, turn);
        let after = self.pages.here();
        self.history.revise(|done, _| {
            if let Some(step) = done {
                (step.pages, step.lone) = (Some((before, after)), lone);
            }
        });
        let arrived = report.added.iter().map(|added| &added.id).chain(&report.drawn);
        let arrived: Vec<ObjectId> = arrived.cloned().collect();
        if let Some(first) = arrived.first() {
            self.move_keyboard(first);
            self.select_only(arrived.iter().cloned());
            self.chained = from.map(|from| (first.clone(), from));
        } else if let Some(linked) = &report.linked {
            self.move_keyboard(&linked.id);
            self.select_only([linked.id.clone()]);
        } else if let (Command::Relate { b, .. }, Some(own)) = (command, &report.related) {
            self.move_keyboard(b);
            self.select_only([own.id.clone()]);
        }
        Ok((true, report))
    }

    /// Où l'on va après cette commande, et ce qu'il faut en retenir.
    fn turn_for(&self, command: &Command, report: &Report, next: &Document) -> Turn {
        let Command::Pages(command) = command else {
            return Turn::default();
        };
        // Montrer un équipement ailleurs ne fait pas quitter la page.
        let new = report.paged.as_ref().and_then(|paged| paged.new.clone());
        let new = new.filter(|_| !matches!(command, PageCommand::Show { .. }));
        let lone = match command {
            _ if self.document.pages().is_empty() => Some(self.pages.here()),
            PageCommand::Remove { page } if next.pages().is_empty() => Some(self.sheet_at(1 - page.min(&1))),
            _ => None,
        };
        let like = match command {
            PageCommand::Duplicate { page } => Some(self.sheet_at(*page)),
            _ => None,
        };
        Turn {
            to: None,
            new,
            like,
            lone,
        }
    }

    /// Une commande qui ne change pas le document remplace pourtant un mot que cette version ne connaît pas : l'écran ne montrait aucun choix
    /// de retenu, et « Non précisé », ou une dépendance, est un choix comme un autre. Un pas à annuler. Vrai si c'est fait.
    fn replace_word(&mut self, command: &Command) -> bool {
        let words = match command {
            Command::SetLacp { bundle, .. } => self.kept.unknown_negotiation(bundle),
            Command::SetRelation {
                relation,
                setting: RelationSetting::Kind(_),
            } => self.kept.unknown_relation(relation),
            _ => return false,
        };
        if words.is_empty() {
            return false;
        }
        Arc::make_mut(&mut self.kept).forget(&words);
        let here = self.pages.here();
        let aside = Aside {
            words,
            pages: Some((here, here)),
            ..Aside::default()
        };
        self.history.push_with(Patch::default(), aside);
        self.change((*self.document).clone(), Turn::default());
        true
    }

    /// Vrai si ce schéma peut devenir celui-là, une de ses versions : il se modifie, et nous savons la réécrire.
    pub(crate) fn can_go_back_to(&self, past: &Self) -> bool {
        self.can_change().is_ok() && past.access == Access::Write && !past.kept.is_locked()
    }

    /// Devient une de ses versions, avec son dessin et ce que son fichier disait d'inconnu : un seul pas à annuler, qui rend tout. Faux
    /// si rien n'a changé.
    ///
    /// # Errors
    /// Un schéma, ou une version, que l'on ne peut que regarder : rien ne change.
    pub(crate) fn go_back_to(&mut self, past: &Self) -> Result<bool, Refused> {
        if !self.can_go_back_to(past) {
            return Err(Refused::ReadOnly);
        }
        self.cancel_drag();
        self.leave_near();
        let mut aside = Aside::default();
        if *self.kept != *past.kept {
            aside.kept = Some((Arc::clone(&self.kept), Arc::clone(&past.kept)));
        }
        let patch = self.document.changes_to(&past.document);
        if self.document.page_count().max(past.document.page_count()) > 1 {
            return self.turn_back_to(past, patch, aside);
        }
        let here = self.pages.here();
        aside.set_routes(here, &self.memory, &past.memory);
        let is_drawn_same = |drawn: &Drawn| drawn.back.is_empty() && drawn.forth.is_empty();
        if patch.is_empty() && aside.kept.is_none() && aside.of(here).is_none_or(is_drawn_same) {
            return Ok(false);
        }
        let next = self.document.apply(&patch)?;
        self.history.push_with(patch, aside);
        self.kept = Arc::clone(&past.kept);
        self.memory = Arc::clone(&past.memory);
        self.change(next, Turn::default());
        // Son plan est déjà fait : il se montre tout de suite.
        if past.plan.version() == past.seen {
            (self.version, self.seen) = (past.version, past.seen);
            self.take_plan(Arc::clone(&past.plan));
        }
        Ok(true)
    }

    /// La même chose, avec les dessins de toutes les pages.
    fn turn_back_to(&mut self, past: &Self, patch: Patch, mut aside: Aside) -> Result<bool, Refused> {
        if patch.is_empty() && aside.kept.is_none() {
            return Ok(false);
        }
        let next = self.document.apply(&patch)?;
        let before = self.pages.here();
        // La page du seul des deux documents qui n'en écrit aucune.
        aside.lone = (self.document.pages().is_empty() || next.pages().is_empty()).then_some(before);
        self.kept = Arc::clone(&past.kept);
        aside.memories = Some(self.draw_like(past, Arc::new(next)));
        aside.pages = Some((before, self.pages.here()));
        self.history.push_with(patch, aside);
        Ok(true)
    }

    /// Vrai s'il y a un pas à annuler.
    pub fn can_undo(&self) -> bool {
        self.history.can_undo()
    }

    /// Vrai s'il y a un pas à rétablir.
    pub fn can_redo(&self) -> bool {
        self.history.can_redo()
    }

    /// La mémoire que prennent ses annulations, à peu près, en octets.
    pub fn history_weight(&self) -> usize {
        self.history.weight()
    }

    /// Oublie ses annulations les plus anciennes pour rendre cette mémoire, si possible. Rend ce qui est libéré : le dernier pas reste.
    pub fn shed_history(&mut self, wanted: usize) -> usize {
        self.history.shed(wanted)
    }

    /// Annule le dernier pas, en revenant à la page où il s'est fait. Le choix courant demeure, moins ce qui n'existe plus. S'il n'en reste rien et que ce pas avait posé un
    /// équipement déjà relié, celui d'où partait son câble redevient choisi. Faux s'il n'y en a pas, ou pendant un déplacement.
    ///
    /// # Errors
    /// Un défaut du programme : rien ne change.
    pub fn undo(&mut self) -> Result<bool, Refused> {
        if self.drag.is_some() {
            return Ok(false);
        }
        let Some(restored) = self.history.undo(&self.document)? else {
            return Ok(false);
        };
        let mut from = None;
        if let (_, Some(step)) = self.history.around() {
            if !step.words.is_empty() {
                Arc::make_mut(&mut self.kept).give_back(&step.words);
            }
            if let Some((before, _)) = &step.kept {
                self.kept = Arc::clone(before);
            }
            from.clone_from(&step.from);
        }
        self.restore(restored.document, true);
        if let Some(from) = from.filter(|_| self.selection.is_empty()) {
            self.move_keyboard(&from);
            self.select_only([from]);
        }
        Ok(true)
    }

    /// Refait le premier pas annulé, en allant à la page qu'il montrait ensuite. Le choix suit la même règle. Faux s'il n'y en a pas, ou pendant un déplacement.
    ///
    /// # Errors
    /// Un défaut du programme : rien ne change.
    pub fn redo(&mut self) -> Result<bool, Refused> {
        if self.drag.is_some() {
            return Ok(false);
        }
        let Some(restored) = self.history.redo(&self.document)? else {
            return Ok(false);
        };
        if let (Some(step), _) = self.history.around() {
            if !step.words.is_empty() {
                Arc::make_mut(&mut self.kept).forget(&step.words);
            }
            if let Some((_, after)) = &step.kept {
                self.kept = Arc::clone(after);
            }
        }
        self.restore(restored.document, false);
        Ok(true)
    }

    /// Le document d'avant le pas qui vient de s'annuler, ou d'après celui qui vient de se refaire, avec les dessins de ses pages.
    fn restore(&mut self, document: Document, is_undone: bool) {
        let step = match self.history.around() {
            (_, Some(step)) if is_undone => step,
            (Some(step), _) if !is_undone => step,
            _ => return self.change(document, Turn::default()),
        };
        let turn = Turn {
            to: step
                .pages
                .map(|(before, after)| if is_undone { before } else { after }),
            lone: step.lone,
            ..Turn::default()
        };
        if let Some((before, after)) = &step.memories {
            let memories = if is_undone { before.clone() } else { after.clone() };
            return self.redraw(document, &memories, &turn);
        }
        for (page, drawn) in &step.routes {
            let lost = if is_undone { &drawn.back } else { &drawn.forth };
            if *page == self.pages.here() {
                self.memory = Arc::new((*self.memory).clone().with(lost));
            } else if !lost.is_empty() {
                self.pages.revise(*page, |hints| hints.clone().with(lost));
            }
        }
        self.change(document, turn);
    }

    /// Le document a changé. Le plan est encore l'ancien, sauf sur une autre page.
    fn change(&mut self, document: Document, turn: Turn) {
        let was_lone = self.document.pages().is_empty();
        let before = Arc::clone(&self.sheet);
        self.document = Arc::new(document);
        self.version = Version::next();
        if self.turn(turn, was_lone) {
            return;
        }
        self.follow_again();
        self.stay_near(&before);
        self.selection = self.existing(self.selection.iter().cloned());
        self.keep_current();
        self.trim_dropped();
        self.look_again();
    }

    /// Le document a changé après un lâcher : la dernière image ne montre plus ce qui est parti. Si tout est revenu comme au plan,
    /// c'est lui qui se montre.
    fn trim_dropped(&mut self) {
        let Some(live) = &mut self.dropped else { return };
        if self.sheet == *self.plan.document() {
            self.dropped = None;
            return;
        }
        let devices = self.sheet.devices().iter().map(|device| &device.id);
        let links = self.sheet.links().iter().map(|link| &link.id);
        let own: HashSet<&str> = devices.chain(links).map(ObjectId::as_str).collect();
        for scene in [&mut live.still, &mut live.moving] {
            scene.items.retain(|item| own.contains(&*item.object));
        }
        live.stamp = Version::next();
    }

    /// Remet d'accord le survol et le relief avec le plan et le document.
    pub(super) fn look_again(&mut self) {
        self.find_beyond();
        self.redraw_areas();
        self.aside = Arc::new(self.set_aside().into_iter().chain(self.beyond()).collect());
        self.hovered = self.hovered.filter(|target| !self.aside.contains(target));
        self.refocus();
    }

    /// Ce que le plan montre encore, et qui n'est plus là.
    fn set_aside(&self) -> HashSet<Target> {
        let live = self.live();
        let plan = &self.plan;
        // Dans un agrégat, les autres câbles restent à leur place, et lui avec eux.
        let apart = self.apart.as_ref().and_then(|id| plan.target(id.as_str()));
        let apart = apart.filter(|target| self.objects(*target).len() == 1);
        let areas = self.late.aside();
        if live.is_none() && self.seen == plan.version() {
            return apart.into_iter().chain(areas).collect();
        }
        let own: HashSet<&ObjectId> = self.sheet.links().iter().map(|link| &link.id).collect();
        let is_touched = |id: &ObjectId| live.is_some_and(|live| live.touches(id));
        let devices = plan.document().devices().iter().enumerate();
        let devices = devices
            .filter(|(_, device)| self.sheet.rank(&device.id).is_none() || is_touched(&device.id))
            .map(|(rank, _)| Target::Device(rank));
        let links = plan.document().links();
        let is_gone = |rank: usize| {
            let link = links.get(rank);
            link.is_none_or(|link| !own.contains(&link.id) || is_touched(&link.id))
        };
        let cables = (0..links.len()).filter(|rank| is_gone(*rank)).map(Target::Cable);
        // L'étiquette de plusieurs câbles vaut tant qu'il en reste un.
        let sets = plan.ties.sets().iter().enumerate();
        let sets = sets
            .filter(|(_, cables)| cables.iter().all(|rank| is_gone(*rank)))
            .map(|(set, _)| Target::Cables(set));
        let exits = self.exits_aside(is_touched).map(Target::Exit);
        devices
            .chain(cables)
            .chain(sets)
            .chain(apart)
            .chain(exits)
            .chain(areas)
            .collect()
    }

    /// Le plan à calculer, si celui à l'écran n'est plus celui de la page. Un seul calcul à la fois suffit : la session n'en
    /// lance aucun et ne sait pas s'il y en a un en route.
    pub fn draft(&self) -> Option<Draft> {
        let is_shown = self.seen == self.plan.version() && self.follows_as(&self.plan);
        (!is_shown).then(|| self.drafted())
    }

    /// De quoi calculer le plan de la page regardée, même s'il est déjà là.
    pub(crate) fn drafted(&self) -> Draft {
        Draft {
            version: self.seen,
            document: Arc::clone(&self.sheet),
            memory: Arc::clone(&self.memory),
            following: self.following.clone(),
            newer: self.newer_kinds(),
        }
    }

    /// Montre tout de suite ce plan, déjà calculé ailleurs, s'il est celui de la page regardée.
    pub(crate) fn show_at_once(&mut self, plan: &Arc<Plan>) {
        if self.sheet == *plan.document() {
            self.seen = plan.version();
            // Avec une seule page, le schéma et sa page ont le même numéro : voir [`Session::seen`].
            if self.document.page_count() < 2 {
                self.version = self.seen;
            }
            self.take_plan(Arc::clone(plan));
        }
    }

    /// Vrai si ce plan suit le même VLAN.
    pub(super) fn follows_as(&self, plan: &Plan) -> bool {
        plan.following().map(|own| own.vlan.number) == self.followed()
    }

    /// Prend un plan calculé, qui remplace l'ancien d'un coup. Faux s'il est périmé, ou déjà là : il est jeté, et
    /// [`Session::draft`] dit s'il en faut un autre.
    pub fn receive(&mut self, plan: Plan) -> bool {
        let is_wanted = plan.version() == self.seen && self.follows_as(&plan);
        if !is_wanted || self.draft().is_none() {
            return false;
        }
        self.take_plan(Arc::new(plan));
        true
    }

    fn take_plan(&mut self, plan: Arc<Plan>) {
        let before = std::mem::replace(&mut self.plan, plan);
        // Le même document, écrit autrement : ses routes sont déjà connues.
        if before.version() != self.plan.version() {
            self.remember(Arc::clone(&self.plan.memory));
        }
        self.dropped = None;
        // Les rangs du nouveau plan sont ceux d'un autre document.
        self.hovered = self.hovered.and_then(|target| self.plan.since(&before)(target));
        self.look_again();
        self.first_look();
    }

    /// Le dessin de ce document est mieux connu : les deux pas voisins, qui en partent, sont refaits pour lui.
    pub(super) fn remember(&mut self, memory: Arc<Hints>) {
        let before = std::mem::replace(&mut self.memory, memory);
        let memory = &*self.memory;
        if before.lost_in(memory).is_empty() && memory.lost_in(&before).is_empty() {
            return;
        }
        let here = self.pages.here();
        // Un retour à une version garde les dessins entiers : il n'a rien à revoir.
        let is_own = |step: &&mut Aside| step.memories.is_none();
        let with = |lost: Option<&Lost>| match lost {
            Some(lost) => (*before).clone().with(lost),
            None => (*before).clone(),
        };
        self.history.revise(|done, undone| {
            if let Some(step) = done.filter(is_own) {
                let past = with(step.of(here).map(|own| &own.back));
                step.set_routes(here, &past, memory);
            }
            if let Some(step) = undone.filter(is_own) {
                let next = with(step.of(here).map(|own| &own.forth));
                step.set_routes(here, memory, &next);
            }
        });
    }

    /// Commence à déplacer des équipements, des zones et des notes. Une sélection se donne telle quelle, câbles et objets verrouillés
    /// compris : ils restent. Une zone n'emporte pas d'elle-même ce qu'elle contient : voir [`Session::with_inside`]. Faux s'il n'y a rien
    /// à déplacer, ou si un déplacement est déjà en cours.
    ///
    /// # Errors
    /// Un objet inconnu, ou un schéma en lecture seule : rien ne commence.
    pub fn start_drag(&mut self, objects: Vec<ObjectId>) -> Result<bool, Refused> {
        self.can_change()?;
        kyf_edit::reach(&self.document, &objects, Position::default())?;
        let areas = self.sheet.areas().iter().filter(|area| !area.locked);
        let drawn: HashSet<&ObjectId> = areas
            .map(|area| &area.id)
            .chain(self.sheet.notes().iter().map(|note| &note.id))
            .collect();
        let can_move = |id: &ObjectId| match self.sheet.device(id) {
            Some(device) => !device.locked,
            None => drawn.contains(id),
        };
        let objects: Vec<ObjectId> = objects.into_iter().filter(can_move).collect();
        let mut touched: HashSet<ObjectId> = objects.iter().cloned().collect();
        if touched.is_empty() || self.drag.is_some() {
            return Ok(false);
        }
        let links = self.sheet.links().iter();
        let links = links.filter(|link| touched.contains(&link.a.device) || touched.contains(&link.b.device));
        let links: Vec<ObjectId> = links.map(|link| link.id.clone()).collect();
        touched.extend(links);
        let (mut gesture, still) = Gesture::new(&self.sheet, &self.memory, &objects);
        let by = Point::default();
        let frame = gesture.frame(by);
        let live = Live {
            still,
            moving: gesture.scene(frame, by),
            by,
            touched,
            stamp: Version::next(),
        };
        self.drag = Some(Drag {
            objects,
            gesture,
            live,
        });
        self.look_again();
        Ok(true)
    }

    /// Poursuit le déplacement : `by` part toujours de la place de départ, dans l'unité du plan. Faux si l'image reste la même.
    ///
    /// # Errors
    /// Un décalage qui n'est pas un nombre : l'image reste la même.
    pub fn drag_to(&mut self, by: Point) -> Result<bool, Refused> {
        let Some(drag) = &mut self.drag else {
            return Ok(false);
        };
        let by = kyf_edit::reach(&self.sheet, &drag.objects, Position { x: by.x, y: by.y })?;
        let by = Point::new(by.x, by.y);
        if by == drag.live.by {
            return Ok(false);
        }
        let frame = drag.gesture.frame(by);
        drag.live.moving = drag.gesture.scene(frame, by);
        drag.live.by = by;
        self.redraw_areas();
        Ok(true)
    }

    /// Finit le déplacement : un pas à annuler. Faux si tout est revenu à sa place, sans pas. La dernière image reste à montrer
    /// jusqu'au nouveau plan, qui la reprend. Au-delà de 1 000 câbles touchés, elle ne cherchait pas leur route : le plan leur
    /// en choisit une, et beaucoup changent alors.
    ///
    /// # Errors
    /// Un défaut du programme : tout revient à sa place.
    pub fn end_drag(&mut self) -> Result<bool, Refused> {
        let Some(drag) = self.drag.take() else {
            return Ok(false);
        };
        let Drag {
            objects,
            gesture,
            live,
        } = drag;
        let by = Position {
            x: live.by.x,
            y: live.by.y,
        };
        let played = self.run(&Command::Move { objects, by });
        let moved = matches!(played, Ok((true, _)));
        if moved {
            // Les câbles touchés garderont la route de la dernière image, sauf s'ils étaient trop nombreux pour en chercher une.
            self.remember(Arc::new(gesture.finish(&self.memory)));
            self.dropped = Some(live);
        }
        self.look_again();
        played.map(|_| moved)
    }

    /// Abandonne le déplacement : tout revient à sa place, sans pas. Faux s'il n'y en avait pas.
    pub fn cancel_drag(&mut self) -> bool {
        let found = self.drag.take().is_some();
        if found {
            self.look_again();
        }
        found
    }

    /// Ce qui n'est plus là où le plan le montre : parti, dessiné par [`Session::live`], ou caché par un voisinage. La même valeur partagée tant que rien
    /// ne change.
    pub fn aside(&self) -> &Arc<HashSet<Target>> {
        &self.aside
    }

    /// Les équipements que le plan ne montre pas encore : arrivés, ou revenus. Vide une fois le plan à jour.
    pub fn arriving(&self) -> impl Iterator<Item = &Device> {
        let is_late = self.seen != self.plan.version();
        let devices = self.sheet.devices().iter().filter(move |_| is_late);
        let devices = devices.filter(|device| !self.hides(device.id.as_str()));
        devices.filter(|device| self.plan.document().rank(&device.id).is_none())
    }

    /// Le décalage du déplacement en cours. `None` s'il n'y en a pas : [`Session::live`] montre aussi le dernier.
    pub fn dragged(&self) -> Option<Point> {
        self.drag.as_ref().map(|drag| drag.live.by)
    }

    /// Ce qui se dessine à la place du plan : le déplacement en cours, ou le dernier tant que le plan ne le montre pas.
    pub fn live(&self) -> Option<&Live> {
        let drag = self.drag.as_ref().map(|drag| &drag.live);
        drag.or(self.dropped.as_ref())
    }
}

/// La même différence, pour les mots inconnus du fichier : un câble qui dit une autre page y laisse son palier, même celui que nous ne
/// connaissons pas. Il valait pour cette page-là, et pour aucune autre.
///
/// `lone` : la seule page de celui des deux documents qui n'en écrit aucune.
fn unsettled<'a>(
    patch: &'a Patch,
    [before, after]: [&Document; 2],
    lone: Option<&ObjectId>,
) -> Cow<'a, Patch> {
    fn home<'a>(
        document: &'a Document,
        page: Option<&ObjectId>,
        lone: Option<&'a ObjectId>,
    ) -> Option<&'a ObjectId> {
        let page = document.pages().get(document.page_rank(page)?);
        page.map(|page| &page.id).or(lone)
    }
    let moves = |change: &Change<kyf_model::Link>| {
        let (Some((_, from)), Some((_, to))) = (&change.before, &change.after) else {
            return false;
        };
        home(before, from.page.as_ref(), lone) != home(after, to.page.as_ref(), lone)
    };
    if patch.pages.is_empty() || !patch.links.iter().any(moves) {
        return Cow::Borrowed(patch);
    }
    let mut patch = patch.clone();
    for change in patch.links.iter_mut().filter(|change| moves(change)) {
        if let (Some((_, from)), Some((_, to))) = (&mut change.before, &mut change.after) {
            // Seule compte leur différence.
            from.landing = to.landing.is_none().then_some(Landing::Horizontal(0.0));
            // Le palier qui l'attend se cherche par sa page, même si le schéma n'en écrit plus aucune.
            to.page = home(after, to.page.as_ref(), lone).cloned();
        }
    }
    Cow::Owned(patch)
}
