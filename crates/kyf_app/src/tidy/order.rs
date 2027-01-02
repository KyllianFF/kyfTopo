//! Le calcul d'un rangement : chercher des places, les dessiner, et ne rien proposer de pire que ce que l'on a.

use super::{Fixed, Move, Preview, Still, Tidy, aimed};
use crate::following::Passing;
use crate::plan::{Draft, Plan, Version};
use crate::session::{Refused, Session};
use kyf_edit::{Command, Ids, Transaction};
use kyf_layout::tiers::{self, Along, Fault, Flaws, Held, Look, Places};
use kyf_layout::{Hints, Texts, area_frame};
use kyf_model::{Area, CableShape, Cabling, Device, Document, Extent, ObjectId, Position};
use kyf_scene::{Point, Rect};
use std::collections::{HashMap, HashSet};
use std::panic::resume_unwind;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

/// Essais pour que les zones ne couvrent personne de plus. D'ordinaire, un ou deux suffisent ; au-delà, rien ne bouge.
const TRIES: usize = 22;
/// Les derniers d'entre eux ne rangent plus rien : ils ne font que tenir les noms dans leurs zones.
const LAST: usize = 6;
/// Essais pour redresser sans ceux que cela mettrait sous un câble, avant d'y renoncer.
const MENDS: usize = 6;
/// Combien de fois reprendre le résultat, pour que la même demande n'y trouve plus rien à faire.
const AGAIN: usize = 8;

/// Dessins essayés pour que les noms tiennent dans leurs zones : un nom change parfois de côté quand la place change.
const DRAWINGS: usize = 6;

/// Ce qui a été demandé, sans le schéma : de quoi le redemander si celui-ci change.
#[derive(Clone, Debug)]
pub struct Wish {
    pub(super) how: Tidy,
    /// Les seuls qui bougent ; vide : tous ceux de la page.
    chosen: Vec<ObjectId>,
    /// La page dont il s'agit : voir [`Session::page_mark`].
    pub(super) page: u32,
}

impl Wish {
    /// Vrai si l'on regarde encore la page dont il s'agit.
    pub fn is_here(&self, session: &Session) -> bool {
        self.page == session.page_mark()
    }
}

/// Un calcul à faire. Il se suffit à lui-même : un autre fil s'en charge, et le schéma peut changer pendant ce temps.
pub struct Order {
    wish: Wish,
    version: Version,
    /// Le schéma entier, et le rang de la page à ranger : rien ne bouge sur les autres.
    document: Arc<Document>,
    rank: usize,
    /// Le numéro de ce que montre cette page : celui de son plan, une fois qu'il est là.
    seen: Version,
    memory: Arc<Hints>,
    /// Le VLAN que l'on suit se suit aussi dans l'aperçu : déplacer ne change pas par où il passe.
    following: Option<Arc<Passing>>,
    /// Les relations d'une sorte inconnue.
    newer: Arc<HashSet<ObjectId>>,
    plan: Arc<Plan>,
}

impl Order {
    /// Remettre en ordre ce qui est choisi, ou toute la page que l'on regarde.
    ///
    /// # Errors
    /// Un schéma que l'on ne peut que regarder.
    pub fn new(session: &Session, how: Tidy) -> Result<Self, Refused> {
        let chosen = aimed(session).unwrap_or_default();
        let page = session.page_mark();
        Self::of(session, Wish { how, chosen, page })
    }

    /// La même demande, sur le schéma tel qu'il est devenu. `None` : rien de ce qu'elle concernait n'y est encore, ou l'on regarde une
    /// autre page.
    ///
    /// # Errors
    /// Un schéma que l'on ne peut que regarder.
    pub fn again(session: &Session, wish: &Wish) -> Result<Option<Self>, Refused> {
        let sheet = session.sheet();
        let chosen = wish.chosen.iter().filter(|id| sheet.rank(id).is_some());
        let chosen: Vec<ObjectId> = chosen.cloned().collect();
        let is_gone = sheet.devices().is_empty() || (chosen.is_empty() && !wish.chosen.is_empty());
        if is_gone || !wish.is_here(session) {
            return Ok(None);
        }
        Self::of(
            session,
            Wish {
                chosen,
                ..wish.clone()
            },
        )
        .map(Some)
    }

    fn of(session: &Session, wish: Wish) -> Result<Self, Refused> {
        session.can_change()?;
        let draft = session.drafted();
        Ok(Self {
            wish,
            version: session.version(),
            document: Arc::clone(session.shared()),
            rank: session.page(),
            seen: draft.version,
            memory: draft.memory,
            following: draft.following,
            newer: draft.newer,
            plan: Arc::clone(session.plan()),
        })
    }

    /// L'état du schéma dont il part.
    pub fn version(&self) -> Version {
        self.version
    }

    /// Ce qui a été demandé.
    pub fn wish(&self) -> &Wish {
        &self.wish
    }

    /// Le calcul. `None` : `stop` l'a arrêté.
    ///
    /// # Errors
    /// Un schéma qui ne tiendrait plus dans un fichier. Tout autre refus est un défaut du programme.
    pub fn compute(self, stop: &AtomicBool) -> Result<Option<Preview>, Refused> {
        let sheet = Sheet::new(&self, None);
        let Some(first) = sheet.lay(Along::Both, &HashSet::new(), stop)? else {
            return Ok(None);
        };
        if first.is_idle() {
            let still = if first.is_held {
                Still::Areas
            } else if sheet.is_locked() {
                Still::Locked
            } else {
                Still::Ordered
            };
            return Ok(Some(self.still(&sheet, still)));
        }
        if self.wish.how == Tidy::Straighten && !first.is_resized {
            let Some(is_ranged) = sheet.is_ranged(stop)? else {
                return Ok(None);
            };
            if is_ranged {
                return Ok(Some(self.still(&sheet, Still::Ordered)));
            }
        }
        let (before, first, bent) = thread::scope(|scope| {
            let before = scope.spawn(|| {
                let draft = Draft {
                    version: self.seen,
                    document: Arc::clone(&sheet.page),
                    memory: Arc::clone(&self.memory),
                    following: self.following.clone(),
                    newer: Arc::clone(&self.newer),
                };
                draft.measure()
            });
            // Presque toujours utile avec des câbles droits ou courbes : autant le faire en même temps.
            // La forme des câbles est celle de tout le schéma : s'il a d'autres pages, elles changeraient aussi.
            let bent = (self.is_bendable() && self.document.page_count() < 2)
                .then(|| scope.spawn(|| self.bent(stop)));
            let first = sheet.draw(first, stop);
            // Un fil qui plante fait planter celui-ci : la fenêtre dit alors que le rangement n'a pas abouti.
            let before = before.join().unwrap_or_else(|panic| resume_unwind(panic));
            let bent = bent.map(|bent| bent.join().unwrap_or_else(|panic| resume_unwind(panic)));
            (before, first, bent)
        });
        let bent = bent.transpose()?.flatten();
        let Some(first) = first else {
            return Ok(None);
        };
        let (plan, flaws, faults) = before;
        // Le même dessin, mais déjà à l'écran.
        let before = if self.plan.version() == self.seen {
            Arc::clone(&self.plan)
        } else {
            Arc::new(plan)
        };
        let best = match self.best(&sheet, first, (&flaws, faults), stop)? {
            Some(best) => Some(self.settled(&sheet, best, stop)?).filter(|best| !best.laid.is_idle()),
            None => None,
        };
        let bent = bent.filter(|bent| match &best {
            // À côté d'un aperçu qui garde ces câbles, l'angle ne se propose que s'il évite toutes les icônes.
            Some(best) => best.flaws.covered > 0 && bent.flaws.covered == 0,
            // Redresser garde la forme du schéma, celle de ses câbles comprise.
            None => self.wish.how == Tidy::ByRole,
        });
        let angled = match bent {
            Some(bent) => self.angled(bent, &flaws, &before, stop)?,
            None => None,
        };
        if stop.load(Ordering::Relaxed) {
            return Ok(None);
        }
        let made = match (best, angled) {
            (Some(best), angled) => Preview {
                angled: angled.map(Box::new),
                ..self.preview(&sheet, best, &before, stop)?
            },
            (None, Some(angled)) => angled,
            // Redresser n'essaie jamais l'angle : rien à en dire.
            (None, None)
                if self.wish.how == Tidy::ByRole && self.is_bendable() && self.document.page_count() > 1 =>
            {
                self.still(&sheet, Still::Kept)
            }
            (None, None) => self.still(&sheet, Still::Unfound),
        };
        Ok((!stop.load(Ordering::Relaxed)).then_some(made))
    }

    /// Vrai si les câbles ne sont pas déjà à angle.
    fn is_bendable(&self) -> bool {
        self.document.cabling().shape != CableShape::Angled
    }

    /// Le même rangement avec des câbles à angle. `None` : `stop` est passé à vrai.
    fn bent(&self, stop: &AtomicBool) -> Result<Option<Drawn>, Refused> {
        let sheet = Sheet::new(self, Some(CableShape::Angled));
        let laid = sheet.lay(Along::Both, &HashSet::new(), stop)?;
        Ok(laid.and_then(|laid| sheet.draw(laid, stop)))
    }

    /// Son aperçu. `None` : on n'y gagne rien.
    fn angled(
        &self,
        bent: Drawn,
        before: &Flaws,
        plan: &Arc<Plan>,
        stop: &AtomicBool,
    ) -> Result<Option<Preview>, Refused> {
        // Tous les câbles changent d'allure : il faut y gagner.
        let is_better = bent.flaws.gains_on(before) && self.is_worth(&bent.flaws, before);
        if bent.laid.is_idle() || !is_better {
            return Ok(None);
        }
        let sheet = Sheet::new(self, Some(CableShape::Angled));
        let bent = self.settled(&sheet, bent, stop)?;
        self.preview(&sheet, bent, plan, stop).map(Some)
    }

    /// Vrai si ce plan se propose à la place de l'autre. Redresser retouche un plan qui convient : il ne l'abîme en rien, sauf pour
    /// faire tenir un nom dans sa zone : voir [`Self::best`]. Ranger le refait :
    /// l'aperçu compte ce qu'il en coûte, et c'est à l'utilisateur d'en juger.
    fn is_worth(&self, after: &Flaws, before: &Flaws) -> bool {
        match self.wish.how {
            Tidy::Straighten => !after.is_worse_than(before),
            Tidy::ByRole => after.is_worth(before),
        }
    }

    /// Le premier essai s'il vaut mieux que ce que l'on a. Sinon, pour redresser, le même sans ceux que cela mettrait sous un câble, puis
    /// les rangées seules, puis les colonnes seules. `None` : rien ne vaut mieux, ou `stop` est passé à vrai.
    fn best(
        &self,
        sheet: &Sheet,
        first: Drawn,
        (before, known): (&Flaws, Vec<Fault>),
        stop: &AtomicBool,
    ) -> Result<Option<Drawn>, Refused> {
        if self.is_worth(&first.flaws, before) {
            return Ok(Some(first));
        }
        if self.wish.how == Tidy::ByRole {
            return Ok(None);
        }
        let known: HashSet<Fault> = known.into_iter().collect();
        let mut held: HashSet<ObjectId> = HashSet::new();
        let mut faults = first.faults.clone();
        let mut moves = first.laid.moves.clone();
        let ways = std::iter::repeat_n(None, MENDS);
        let mut ways: Vec<Option<Along>> = ways.chain([Some(Along::Rows), Some(Along::Columns)]).collect();
        if !sheet.page.areas().is_empty() {
            // Enfin sans rien aligner : au moins, les noms tiennent dans leurs zones.
            ways.push(Some(Along::Both));
        }
        // Un câble de plus sur un nom se rachète par un nom de moins qui déborde, mais seulement faute de mieux.
        let clears = |flaws: &Flaws| flaws.spilled < before.spilled && flaws.gains_on(before);
        let mut fallback: Option<Drawn> = None;
        let mut keep = |drawn: Drawn| {
            let least = fallback.as_ref().map_or(before.spilled, |own| own.flaws.spilled);
            if clears(&drawn.flaws) && drawn.flaws.spilled < least {
                fallback = Some(drawn);
            }
        };
        keep(first);
        for way in ways {
            if way == Some(Along::Both) {
                held = sheet.page.devices().iter().map(|own| own.id.clone()).collect();
            } else if way.is_some() {
                held.clear();
            } else {
                let guilty = guilty(&sheet.page, &faults, &known, &moves);
                if guilty.is_empty() {
                    continue;
                }
                held.extend(guilty);
            }
            let Some(laid) = sheet.lay(way.unwrap_or(Along::Both), &held, stop)? else {
                return Ok(None);
            };
            if laid.is_idle() {
                faults.clear();
                continue;
            }
            let Some(drawn) = sheet.draw(laid, stop) else {
                return Ok(None);
            };
            if self.is_worth(&drawn.flaws, before) {
                return Ok(Some(drawn));
            }
            (faults, moves) = (drawn.faults.clone(), drawn.laid.moves.clone());
            keep(drawn);
        }
        Ok(fallback)
    }

    /// Le même, repris jusqu'à ce que la demande, refaite sur lui, n'y change plus rien : un seul passage suffit.
    fn settled(&self, sheet: &Sheet, mut best: Drawn, stop: &AtomicBool) -> Result<Drawn, Refused> {
        // Sans zone laissée en place, le rangement par rôle ne bouge déjà plus.
        if self.wish.how == Tidy::ByRole && !best.laid.is_held {
            return Ok(best);
        }
        for _ in 0..AGAIN {
            let order = Self {
                wish: self.wish.clone(),
                version: self.version,
                document: Arc::clone(&best.laid.whole),
                rank: self.rank,
                seen: self.seen,
                memory: Arc::clone(&best.plan.memory),
                following: self.following.clone(),
                newer: Arc::clone(&self.newer),
                plan: Arc::clone(&self.plan),
            };
            let next = Sheet::new(&order, None);
            let Some(laid) = next.lay(Along::Both, &HashSet::new(), stop)? else {
                break;
            };
            if laid.is_idle() {
                break;
            }
            let Some(drawn) = next.draw(laid, stop) else {
                break;
            };
            let Some(drawn) = order.best(&next, drawn, (&best.flaws, best.faults.clone()), stop)? else {
                break;
            };
            // Les deux pas en un seul. S'ils ne se valent pas, pour un câble plié à la main par exemple, on en reste au premier.
            let places = moved(&sheet.page, &drawn.laid.after);
            let (one, other) = (&best.laid, &drawn.laid);
            let held = (one.areas.max(other.areas), one.is_held || other.is_held);
            let areas = resized(&sheet.page, &drawn.laid.after);
            let laid = sheet.place(places, areas, &[], held)?;
            if laid.after != drawn.laid.after {
                break;
            }
            best = Drawn { laid, ..drawn };
        }
        Ok(best)
    }

    /// Un aperçu où rien ne bouge.
    fn still(&self, sheet: &Sheet, why: Still) -> Preview {
        let command = Command::Place {
            page: None,
            places: Vec::new(),
            areas: Vec::new(),
            notes: Vec::new(),
            shape: None,
        };
        Preview {
            wish: self.wish.clone(),
            of: self.version,
            command,
            moves: Vec::new(),
            notes: Vec::new(),
            follow: 0,
            apart: 0,
            sides: HashMap::new(),
            locked: sheet.locked(),
            areas: 0,
            fixed: 0,
            retraced: [0; 2],
            covering: 0,
            shape: None,
            still: Some(why),
            angled: None,
            page: self.rank,
            wholes: [&self.document; 2].map(Arc::clone),
            before: Arc::clone(&self.plan),
            after: Arc::clone(&self.plan),
        }
    }

    /// Le même, avec ses notes à leur place. Elles viennent en dernier : rien d'autre ne dépend d'elles.
    fn noted(
        &self,
        sheet: &Sheet,
        best: Drawn,
        before: &Plan,
        stop: &AtomicBool,
    ) -> Result<(Drawn, [usize; 2]), Refused> {
        let (page, laid) = (&sheet.page, &best.laid);
        if page.notes().is_empty() {
            return Ok((best, [0; 2]));
        }
        let middles: Vec<Position> = page.notes().iter().map(kyf_edit::middle).collect();
        let plans = [(page, before), (&laid.after, &best.plan)];
        let rooms = plans.map(|(page, plan)| tiers::occupied(page, &plan.labels(), plan.scene()));
        let [old, new] = [0, 1].map(|rank| Look {
            page: plans[rank].0,
            rooms: &rooms[rank],
            scene: plans[rank].1.scene(),
        });
        let keeps = self.wish.how == Tidy::Straighten;
        let Some(found) = tiers::notes([old, new], &middles, keeps, stop) else {
            return Ok((best, [0; 2]));
        };
        let counts = [found.follow, found.apart];
        if found.shifts.is_empty() {
            return Ok((best, counts));
        }
        let mut areas = resized(page, &laid.after);
        let grown = found.areas.iter();
        let grown: Vec<_> = grown
            .map(|(rank, frame)| framed(&page.areas()[*rank], frame))
            .collect();
        areas.retain(|(area, ..)| grown.iter().all(|(other, ..)| other != area));
        areas.extend(grown);
        let places = moved(page, &laid.after);
        let laid = sheet.place(places, areas, &found.shifts, (laid.areas, laid.is_held))?;
        let draft = Draft {
            version: Version::next(),
            document: Arc::clone(&laid.after),
            memory: Arc::clone(&best.plan.memory),
            following: self.following.clone(),
            newer: Arc::clone(&self.newer),
        };
        let (plan, flaws, faults) = draft.measure();
        let drawn = Drawn {
            laid,
            plan,
            flaws,
            faults,
        };
        Ok((drawn, counts))
    }

    fn preview(
        &self,
        sheet: &Sheet,
        drawn: Drawn,
        before: &Arc<Plan>,
        stop: &AtomicBool,
    ) -> Result<Preview, Refused> {
        let (drawn, [follow, apart]) = self.noted(sheet, drawn, before, stop)?;
        let Drawn {
            laid, plan, flaws, ..
        } = drawn;
        let sides = laid.moves.iter().enumerate();
        let held = |area: &&Area| {
            let mut moves = laid.moves.iter();
            area.locked && moves.any(|own| area.holds(own.from))
        };
        let fixed = sheet.page.areas().iter().filter(held).count();
        let notes = sheet.page.notes().iter().zip(laid.after.notes());
        let notes = notes.filter(|(from, to)| from != to);
        let notes = notes.map(|(from, to)| (from.id.clone(), shift(from.position, to.position)));
        Ok(Preview {
            fixed,
            notes: notes.collect(),
            follow,
            apart,
            wish: self.wish.clone(),
            of: self.version,
            command: laid.command,
            sides: sides.map(|(rank, own)| (own.id.clone(), rank)).collect(),
            moves: laid.moves,
            locked: sheet.locked(),
            areas: laid.areas,
            retraced: [laid.done.report.retraced, laid.done.report.retraced_relations],
            covering: flaws.covering,
            shape: sheet.shape,
            still: None,
            angled: None,
            page: self.rank,
            wholes: [Arc::clone(&self.document), laid.whole],
            before: Arc::clone(before),
            after: Arc::new(plan),
        })
    }
}

/// De nouvelles places, sans leur dessin.
struct Laid {
    command: Command,
    moves: Vec<Move>,
    done: Transaction,
    /// La page, puis le schéma entier.
    after: Arc<Document>,
    whole: Arc<Document>,
    /// Les zones laissées en place, avec ce qu'elles contiennent. Une zone vide ne se compte pas.
    areas: usize,
    /// Vrai s'il y en a, même vides.
    is_held: bool,
    /// Vrai si le cadre d'une zone change.
    is_resized: bool,
    /// Son dessin, s'il a fallu le faire pour trouver ces places.
    drawn: Option<(Plan, Flaws, Vec<Fault>)>,
}

impl Laid {
    /// Vrai si rien n'y change.
    fn is_idle(&self) -> bool {
        self.moves.is_empty() && !self.is_resized
    }
}

/// Les mêmes, dessinées.
struct Drawn {
    laid: Laid,
    plan: Plan,
    flaws: Flaws,
    faults: Vec<Fault>,
}

/// La page que l'on range, peut-être avec une autre forme de câbles.
struct Sheet<'a> {
    order: &'a Order,
    shape: Option<CableShape>,
    page: Arc<Document>,
    texts: Texts,
}

impl<'a> Sheet<'a> {
    fn new(order: &'a Order, shape: Option<CableShape>) -> Self {
        let mut page = order.document.on_page(order.rank);
        if let Some(shape) = shape {
            let cabling = Cabling {
                shape,
                ..page.cabling()
            };
            page = Arc::new(Document::clone(&page).with_cabling(cabling));
        }
        let texts = Texts::of(&page);
        Self {
            order,
            shape,
            page,
            texts,
        }
    }

    /// Ceux que l'on demandait de ranger.
    fn aimed(&self) -> impl Iterator<Item = &Device> {
        let chosen: HashSet<&ObjectId> = self.order.wish.chosen.iter().collect();
        let all = self.page.devices().iter();
        all.filter(move |device| chosen.is_empty() || chosen.contains(&device.id))
    }

    /// Vrai si tous ceux-là sont verrouillés. Une page vidée pendant le calcul n'a rien de verrouillé.
    fn is_locked(&self) -> bool {
        let mut aimed = self.aimed().peekable();
        aimed.peek().is_some() && aimed.all(|device| device.locked)
    }

    /// Ceux d'entre eux qui sont verrouillés.
    fn locked(&self) -> Vec<Fixed> {
        let locked = self.aimed().filter(|device| device.locked);
        let locked = locked.map(|device| Fixed {
            at: device.position,
            side: kyf_layout::side(device.size),
            mark: kyf_layout::mark(device),
        });
        locked.collect()
    }

    /// Vrai si « Ranger par rôle » laisserait tout le schéma comme il est. `None` : `stop` est passé à vrai.
    fn is_ranged(&self, stop: &AtomicBool) -> Result<Option<bool>, Refused> {
        if self.page.areas().is_empty() {
            let places = tiers::by_role(&self.page, &self.texts, &[], &Held::default(), stop);
            return Ok(places.map(|places| places.devices.is_empty()));
        }
        let laid = self.lay_as((Tidy::ByRole, &[], Along::Both), &HashSet::new(), stop)?;
        Ok(laid.map(|laid| laid.moves.is_empty() && !laid.is_held))
    }

    /// Cherche des places. `still` : d'autres équipements qui restent. `None` : `stop` est passé à vrai.
    fn lay(
        &self,
        along: Along,
        still: &HashSet<ObjectId>,
        stop: &AtomicBool,
    ) -> Result<Option<Laid>, Refused> {
        let Wish { how, chosen, .. } = &self.order.wish;
        self.lay_as((*how, chosen, along), still, stop)
    }

    /// Les mêmes, pour cette demande. Avec des zones, les noms se mesurent tels que dessinés, et l'on recommence si l'un d'eux déborde.
    fn lay_as(
        &self,
        ask: (Tidy, &[ObjectId], Along),
        still: &HashSet<ObjectId>,
        stop: &AtomicBool,
    ) -> Result<Option<Laid>, Refused> {
        if self.page.areas().is_empty() {
            return self.seek(ask, still, &[], stop);
        }
        let mut rooms: Vec<Rect> = Vec::new();
        let mut best: Option<(usize, Laid)> = None;
        for turn in 0..DRAWINGS {
            let Some(laid) = self.seek(ask, still, &rooms, stop)? else {
                return Ok(None);
            };
            let Some(drawn) = self.draw(laid, stop) else {
                return Ok(None);
            };
            let Drawn {
                laid,
                plan,
                flaws,
                faults,
            } = drawn;
            let mut seen = tiers::occupied(&laid.after, &plan.labels(), plan.scene());
            let spilled = flaws.spilled;
            if best.as_ref().is_none_or(|(least, _)| spilled < *least) {
                let drawn = Some((plan, flaws, faults));
                best = Some((spilled, Laid { drawn, ..laid }));
            }
            if spilled == 0 {
                break;
            }
            // Un nom qui va d'un côté à l'autre finit par garder la place des deux.
            if turn > 1 {
                let wider = seen.iter().zip(&rooms).map(|(one, other)| one.union(other));
                seen = wider.collect();
            }
            if seen == rooms {
                break;
            }
            rooms = seen;
        }
        Ok(best.map(|(_, laid)| laid))
    }

    /// Une zone suit ses équipements ; si elle ne le peut pas, elle reste en place avec les siens, et l'on recommence sans eux.
    /// `rooms` : ce qu'occupe chaque équipement, s'il est déjà mesuré.
    fn seek(
        &self,
        (how, chosen, along): (Tidy, &[ObjectId], Along),
        still: &HashSet<ObjectId>,
        rooms: &[Rect],
        stop: &AtomicBool,
    ) -> Result<Option<Laid>, Refused> {
        let (page, areas) = (&self.page, self.page.areas());
        let mut held = Held {
            areas: Vec::new(),
            devices: still.iter().collect(),
            frozen: Vec::new(),
            rooms,
        };
        let mut kept: HashSet<usize> = HashSet::new();
        let mut frozen: HashSet<usize> = HashSet::new();
        if how == Tidy::ByRole {
            // Ce qui est dans une zone verrouillée n'en sort pas. Celles qui ont des équipements en commun avec elle restent donc aussi.
            let stuck = page.devices().iter().filter(|own| {
                let mut areas = areas.iter();
                areas.any(|area| area.locked && area.holds(own.position))
            });
            let stuck: Vec<Position> = stuck.map(|own| own.position).collect();
            let all = areas.iter().enumerate();
            for (rank, area) in all.filter(|(_, area)| stuck.iter().any(|at| area.holds(*at))) {
                kept.insert(rank);
                held.areas.push(area);
            }
        }
        // Une zone vide est en place de toute façon : elle ne se compte pas.
        let is_full = |area: &usize| page.devices().iter().any(|own| areas[*area].holds(own.position));
        let (mut turn, mut is_last) = (0, false);
        while turn <= TRIES {
            let places = if turn == TRIES {
                Some(Places::default())
            } else if is_last {
                // Faute de mieux, sans rien ranger : ce qui s'écrit tient dans sa zone.
                held.devices = page.devices().iter().map(|own| &own.id).collect();
                tiers::straighten(page, chosen, &held, along, stop)
            } else if how == Tidy::Straighten {
                tiers::straighten(page, chosen, &held, along, stop)
            } else {
                tiers::by_role(page, &self.texts, chosen, &held, stop)
            };
            let Some(places) = places else {
                return Ok(None);
            };

            let frames = places.areas.iter();
            let frames = frames.map(|(rank, frame)| framed(&areas[*rank], frame));
            let mut laid = self.place(places.devices, frames.collect(), &[], (0, !kept.is_empty()))?;
            let is_still = |area: &&usize| {
                let mut moves = laid.moves.iter();
                is_full(area) && !moves.any(|own| areas[**area].holds(own.from))
            };
            laid.areas = kept.iter().filter(is_still).count();
            let astray = astray(page, &laid);
            if astray.is_empty() {
                return Ok(Some(laid));
            }
            let mut is_new = false;
            for (area, device) in astray {
                // Redresser ne contourne pas une zone : c'est alors celui qui y entrerait qui reste aussi.
                let device = device.map(|device| &page.devices()[device].id);
                if kept.insert(area) {
                    held.areas.push(&areas[area]);
                } else if device.is_some_and(|device| held.devices.insert(device)) {
                    // Il reste, et sa zone aussi.
                } else if frozen.insert(area) {
                    held.frozen.push(&areas[area]);
                } else {
                    continue;
                }
                is_new = true;
            }
            // Sans rien de plus à laisser, le même essai donnerait la même chose.
            turn = if is_new || !is_last { turn + 1 } else { TRIES };
            is_last |= !is_new || turn + LAST >= TRIES;
        }
        Ok(None)
    }

    /// Ce que deviendrait le schéma.
    fn place(
        &self,
        places: Vec<(ObjectId, Position)>,
        frames: Vec<(ObjectId, Position, Extent)>,
        notes: &[(usize, Position)],
        (areas, is_held): (usize, bool),
    ) -> Result<Laid, Refused> {
        let document = &self.order.document;
        let on_page = self.page.notes();
        let moves = places.iter().filter_map(|(id, to)| {
            Some(Move {
                id: id.clone(),
                from: self.page.device(id)?.position,
                to: *to,
            })
        });
        let moves = moves.collect();
        let command = Command::Place {
            page: document.pages().get(self.order.rank).map(|page| page.id.clone()),
            places,
            areas: frames,
            notes: notes
                .iter()
                .map(|(rank, by)| (on_page[*rank].id.clone(), *by))
                .collect(),
            shape: self.shape,
        };
        // Aucun identifiant ne se tire pour déplacer.
        let done = kyf_edit::plan(document, &command, &mut Ids::seeded(0))?;
        let whole = Arc::new(document.apply(&done.patch)?);
        let after = whole.on_page(self.order.rank);
        Ok(Laid {
            command,
            moves,
            done,
            is_resized: after.areas() != self.page.areas(),
            after,
            whole,
            areas,
            is_held,
            drawn: None,
        })
    }

    /// Dessine ces places : les câbles à angle prennent les couloirs qu'elles leur laissent. `None` : `stop` est passé à vrai.
    fn draw(&self, mut laid: Laid, stop: &AtomicBool) -> Option<Drawn> {
        if let Some((plan, flaws, faults)) = laid.drawn.take() {
            return Some(Drawn {
                laid,
                plan,
                flaws,
                faults,
            });
        }
        let (page, memory) = (&laid.after, &self.order.memory);
        let moved = laid.moves.iter().map(|own| &own.id).collect();
        let kept: HashMap<&ObjectId, _> = memory.routes(page).collect();
        let before = |id: &ObjectId| kept.get(id).copied();
        let routes = tiers::routes(page, &Texts::of(page), &moved, before, stop)?;
        let draft = Draft {
            version: Version::next(),
            memory: Arc::new(Hints::from_routes(page, |id| routes.get(id).copied())),
            document: Arc::clone(page),
            following: self.order.following.clone(),
            newer: Arc::clone(&self.order.newer),
        };
        let (plan, flaws, faults) = draft.measure();
        (!stop.load(Ordering::Relaxed)).then_some(Drawn {
            laid,
            plan,
            flaws,
            faults,
        })
    }
}

/// Ceux qui ont bougé et que cela met sous un câble ; à défaut, ceux dont le câble en couvre un autre.
fn guilty(page: &Document, faults: &[Fault], known: &HashSet<Fault>, moves: &[Move]) -> Vec<ObjectId> {
    let moved: HashSet<&ObjectId> = moves.iter().map(|own| &own.id).collect();
    let (devices, links) = (page.devices(), page.links());
    let new = || faults.iter().filter(|fault| !known.contains(fault));
    let under = new().map(|(device, _)| &devices[*device].id);
    let under: Vec<ObjectId> = under.filter(|id| moved.contains(id)).cloned().collect();
    if !under.is_empty() {
        return under;
    }
    let ends = new().flat_map(|(_, link)| [&links[*link].a.device, &links[*link].b.device]);
    ends.filter(|id| moved.contains(id)).cloned().collect()
}

/// Le chemin d'une place à l'autre.
fn shift(from: Position, to: Position) -> Position {
    Position {
        x: to.x - from.x,
        y: to.y - from.y,
    }
}

/// Cette zone, avec le milieu et les côtés de ce cadre.
fn framed(area: &Area, frame: &Rect) -> (ObjectId, Position, Extent) {
    let size = Extent {
        width: frame.width(),
        height: frame.height(),
    };
    let middle = frame.center();
    let at = Position {
        x: middle.x,
        y: middle.y,
    };
    (area.id.clone(), at, size)
}

/// Les places qui ont changé d'un état de la page à l'autre.
fn moved(before: &Document, after: &Document) -> Vec<(ObjectId, Position)> {
    let pairs = before.devices().iter().zip(after.devices());
    let moved = pairs.filter(|(old, new)| old.position != new.position);
    moved.map(|(_, new)| (new.id.clone(), new.position)).collect()
}

/// Les zones dont le cadre a changé d'un état de la page à l'autre.
fn resized(before: &Document, after: &Document) -> Vec<(ObjectId, Position, Extent)> {
    let pairs = before.areas().iter().zip(after.areas());
    let changed = pairs.filter(|(old, new)| old != new);
    changed
        .map(|(_, new)| (new.id.clone(), new.position, new.size))
        .collect()
}

/// Les zones qui ne peuvent pas suivre : le rang de chacune, et celui de l'équipement en cause, s'il y en a un.
///
/// Un équipement y entrerait, même du bord de son dessin ; un des siens en sortirait, parce qu'elle est verrouillée ; elle en couvrirait
/// une autre, ou ne tiendrait plus dans celle qui l'entoure.
fn astray(page: &Document, laid: &Laid) -> Vec<(usize, Option<usize>)> {
    let after = &laid.after;
    let moved: HashSet<&ObjectId> = laid.moves.iter().map(|own| &own.id).collect();
    let areas = page.areas().iter().zip(after.areas());
    let frames = areas
        .clone()
        .map(|(old, new)| [old, new].map(|area| area_frame(area).rect));
    let frames: Vec<[Rect; 2]> = frames.collect();
    let body = |device: &Device| {
        let center = Point::new(device.position.x, device.position.y);
        Rect::square(center, kyf_layout::side(device.size))
    };
    let mut found = Vec::new();
    for (rank, (old, new)) in areas.enumerate() {
        let [was, is] = &frames[rank];
        let devices = page.devices().iter().zip(after.devices()).enumerate();
        // Sans que l'un ou l'autre bouge, rien n'y change.
        let devices = devices.filter(|(_, (device, _))| old != new || moved.contains(&device.id));
        for (device, (from, to)) in devices {
            let (held, holds) = (old.holds(from.position), new.holds(to.position));
            if held && !holds {
                found.push((rank, None));
            } else if !held && (holds || is.intersects(&body(to)) && !was.intersects(&body(from))) {
                found.push((rank, Some(device)));
            }
        }
        if old == new {
            continue;
        }
        let meets = frames.iter().enumerate().any(|(other, [from, to])| {
            let leaves = contains(from, was) && !contains(to, is) || contains(was, from) && !contains(is, to);
            other != rank && (leaves || is.intersects(to) && !was.intersects(from))
        });
        found.extend(meets.then_some((rank, None)));
    }
    found
}

/// Vrai si le premier cadre contient l'autre, à un arrondi près.
fn contains(outer: &Rect, inner: &Rect) -> bool {
    let outer = outer.expand(1e-3);
    outer.contains(inner.min) && outer.contains(inner.max)
}

#[cfg(test)]
mod tests;
