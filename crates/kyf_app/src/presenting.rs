//! « Présenter » (planche 2P) : montrer le schéma à d'autres, page après page, sans que rien n'y change.
//!
//! Ce que l'on montre est à part : des sessions sans historique ni fichier, une par page. Le schéma ouvert garde sa page, sa vue et son
//! choix, et les rend tels quels à la sortie.

use crate::files::Saving;
use crate::plan::Version;
use crate::session::Session;
use crate::session::relations::{Relations, newer};
use kyf_model::{Document, ObjectId, VlanId};
use std::sync::{Arc, OnceLock};

pub mod texts;

/// Pages prêtes que l'on garde, au plus : revenir à l'une d'elles ne demande aucun calcul.
const KEPT: usize = 6;

/// Une page à montrer, et si ses adresses s'y cachent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Want {
    page: usize,
    is_masked: bool,
}

/// Le schéma présenté, avec toutes ses pages.
#[derive(Clone)]
struct Source {
    /// Le schéma ouvert dont il vient, et le dessin de chacune de ses pages.
    saving: Saving,
    /// Le même sans adresses, une fois qu'on l'a demandé. `None` : il n'a pas pu se faire.
    veiled: Arc<OnceLock<Option<Arc<Document>>>>,
}

impl Source {
    fn of(session: &Session) -> Self {
        Self {
            saving: session.saving(),
            veiled: Arc::default(),
        }
    }

    fn whole(&self) -> &Arc<Document> {
        self.saving.document()
    }

    fn document(&self, is_masked: bool) -> Option<&Arc<Document>> {
        if !is_masked {
            return Some(self.whole());
        }
        let veiled = self.veiled.get_or_init(|| {
            crate::exporting::mask::without_addresses(self.whole())
                .ok()
                .map(Arc::new)
        });
        veiled.as_ref()
    }
}

/// Une page prête.
pub struct Sheet {
    want: Want,
    whole: Arc<Document>,
    session: Session,
}

/// Une page à calculer. Elle se suffit à elle-même : un autre fil s'en charge.
pub struct Draft {
    source: Source,
    want: Want,
    vlan: Option<VlanId>,
    /// Ce que l'on voit des relations.
    related: Option<Relations>,
}

impl Draft {
    /// Le calcul, à rendre à [`Deck::receive`]. Rien si les adresses n'ont pas pu s'y cacher.
    pub fn compute(self) -> Option<Sheet> {
        let whole = Arc::clone(self.source.document(self.want.is_masked)?);
        let memory = self.source.saving.drawing(self.want.page);
        let mut session = Session::page_of(
            &whole,
            self.want.page,
            memory,
            (self.vlan, newer(&self.source.saving.kept, &whole)),
        );
        session.show_relations_like(self.related);
        Some(Sheet {
            want: self.want,
            whole,
            session,
        })
    }

    /// Ce que l'on rend à sa place s'il ne finit pas.
    pub fn ticket(&self) -> Ticket {
        Ticket {
            want: self.want,
            version: self.source.saving.version,
        }
    }
}

/// De quoi reconnaître un calcul.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ticket {
    want: Want,
    version: Version,
}

/// Les pages que l'on présente, et celle qui se voit.
pub struct Deck {
    source: Source,
    /// Celle qui se voit. Elle reste tant que la suivante n'est pas prête.
    shown: Sheet,
    /// Faux si celle qui se voit est déjà dépassée : le schéma a changé depuis.
    is_fresh: bool,
    /// Vrai si celui qui vient n'est pas le schéma que l'on voit : enregistrer ou relire le même n'y change rien.
    is_other: bool,
    wanted: Want,
    ready: Vec<Sheet>,
    /// Celles dont le calcul a échoué : le recommencer échouerait encore.
    failed: Vec<Want>,
    vlan: Option<VlanId>,
    /// Ce que l'on voit des relations.
    related: Option<Relations>,
}

impl Deck {
    /// Présente le schéma à partir de la page que l'on regarde, avec le VLAN suivi.
    pub fn new(session: &Session) -> Self {
        let source = Source::of(session);
        let want = Want {
            page: session.page(),
            is_masked: false,
        };
        let shown = Sheet {
            want,
            whole: Arc::clone(source.whole()),
            session: session.onlooker(),
        };
        Self {
            vlan: session.followed(),
            related: session.asked_relations(),
            source,
            shown,
            is_fresh: session.draft().is_none(),
            is_other: session.plan().document() != session.sheet(),
            wanted: want,
            ready: Vec::new(),
            failed: Vec::new(),
        }
    }

    /// Ce qui se voit. Rien n'y passe par l'historique ni par le disque.
    pub fn session(&self) -> &Session {
        &self.shown.session
    }

    /// Le même, pour sa vue et son survol.
    pub fn session_mut(&mut self) -> &mut Session {
        &mut self.shown.session
    }

    /// Combien de pages.
    pub fn count(&self) -> usize {
        self.shown.whole.page_count()
    }

    /// Le rang de la page qui se voit.
    pub fn page(&self) -> usize {
        self.shown.want.page
    }

    /// Son nom : « Page 2 » si elle n'en a pas. Il peut contenir une adresse, qui s'y cache aussi.
    pub fn name(&self) -> String {
        kyf_edit::page_name(&self.shown.whole, self.page())
    }

    /// Vrai si aucune adresse ne se voit plus : non pas demandé, mais fait.
    pub fn is_masked(&self) -> bool {
        self.shown.want.is_masked
    }

    /// Vrai s'il y a une page après celle que l'on a demandée, ou avant.
    pub fn has(&self, step: Step) -> bool {
        self.rank(step).is_some()
    }

    fn rank(&self, step: Step) -> Option<usize> {
        let (now, last) = (self.wanted.page, self.source.whole().page_count() - 1);
        let to = match step {
            Step::Next => (now < last).then_some(now + 1),
            // Pas de tour : avant la première, il n'y a rien.
            Step::Previous => now.checked_sub(1),
            Step::First => Some(0),
            Step::Last => Some(last),
        };
        to.filter(|to| *to != now)
    }

    /// Change de page. Pas de tour : après la dernière, rien.
    pub fn step(&mut self, step: Step) {
        if let Some(page) = self.rank(step) {
            self.go_to(page);
        }
    }

    /// Va à cette page : un renvoi du plan y mène aussi. Une page qui n'existe pas ne change rien.
    pub fn go_to(&mut self, page: usize) {
        if page < self.source.whole().page_count() {
            self.wanted.page = page;
        }
    }

    /// Cache les adresses, ou les rend.
    pub fn mask(&mut self, is_masked: bool) {
        self.wanted.is_masked = is_masked;
    }

    /// Le schéma ouvert a pu changer : relu, ou remplacé par celui d'un autre programme. La page reste celle que l'on regardait, si elle
    /// existe encore.
    pub fn follow(&mut self, session: &Session) {
        if session.version() == self.source.saving.version || session.draft().is_some() {
            return;
        }
        let own = self.source.whole().pages().get(self.wanted.page);
        let own: Option<ObjectId> = own.map(|page| page.id.clone());
        let before = std::mem::replace(&mut self.source, Source::of(session));
        self.is_other |= before.whole() != self.source.whole();
        let pages = self.source.whole().pages();
        let page = own.and_then(|own| pages.iter().position(|page| page.id == own));
        let last = self.source.whole().page_count() - 1;
        self.wanted.page = page.unwrap_or_else(|| self.wanted.page.min(last));
        self.is_fresh = false;
        self.ready.clear();
        self.failed.clear();
    }

    /// La page à calculer : celle que l'on attend, sinon celle d'après, pour qu'elle vienne sans attendre.
    pub fn draft(&self) -> Option<Draft> {
        let next = Want {
            page: self.wanted.page + 1,
            ..self.wanted
        };
        let is_missing = |want: &Want| {
            let is_shown = self.is_fresh && self.shown.want == *want;
            want.page < self.source.whole().page_count()
                && !is_shown
                && !self.failed.contains(want)
                && !self.ready.iter().any(|sheet| sheet.want == *want)
        };
        let want = [self.wanted, next].into_iter().find(is_missing)?;
        Some(Draft {
            source: self.source.clone(),
            want,
            vlan: self.vlan,
            related: self.related,
        })
    }

    /// Prend une page calculée. Périmée, elle est jetée. `None` : le calcul a échoué. Ce que l'on voit reste alors, et l'on n'attend plus
    /// rien ; la réponse dit ce qui n'a pas pu se faire.
    pub fn receive(&mut self, ticket: Ticket, sheet: Option<Sheet>) -> Option<Lost> {
        if ticket.version != self.source.saving.version {
            return None;
        }
        let Some(sheet) = sheet else {
            self.failed.push(ticket.want);
            if ticket.want != self.wanted {
                return None;
            }
            let lost = if self.wanted.is_masked && !self.shown.want.is_masked {
                Lost::Mask
            } else {
                Lost::Page
            };
            self.wanted = self.shown.want;
            return Some(lost);
        };
        self.ready.push(sheet);
        None
    }

    /// Montre la page que l'on attend, si elle est prête, et dit alors ce qu'elle a d'autre.
    pub fn turn(&mut self) -> Option<Turn> {
        if self.is_fresh && self.shown.want == self.wanted {
            return None;
        }
        let rank = self.ready.iter().position(|sheet| sheet.want == self.wanted)?;
        let mut next = self.ready.swap_remove(rank);
        let (size, view) = (self.shown.session.size(), self.shown.session.view());
        next.session.resize(size.x, size.y);
        next.session.set_view(view);
        self.shown.session.hover_at(None);
        let before = std::mem::replace(&mut self.shown, next);
        let (page, own) = (before.want.page, page_id(&before));
        let is_other_schema = std::mem::take(&mut self.is_other);
        // Relu, le schéma a pu changer l'ordre de ses pages, ou en mettre une autre au même rang.
        let is_other_page = match (own, page_id(&self.shown)) {
            (Some(own), Some(now)) if is_other_schema => own != now,
            _ => page != self.shown.want.page,
        };
        if std::mem::replace(&mut self.is_fresh, true) {
            self.ready.push(before);
        }
        let now = self.wanted.page;
        self.ready.sort_by_key(|sheet| sheet.want.page.abs_diff(now));
        self.ready.truncate(KEPT);
        Some(Turn {
            is_other_page,
            is_other_schema,
        })
    }

    /// Vrai si rien n'est attendu.
    pub fn is_settled(&self) -> bool {
        self.draft().is_none() && self.is_fresh && self.shown.want == self.wanted
    }
}

/// L'identifiant de sa page. `None` : son schéma n'en a pas.
fn page_id(sheet: &Sheet) -> Option<ObjectId> {
    let pages = sheet.whole.pages();
    pages.get(sheet.want.page).map(|page| page.id.clone())
}

/// Un pas dans les pages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// La suivante.
    Next,
    /// La précédente.
    Previous,
    /// La première.
    First,
    /// La dernière.
    Last,
}

/// Ce qui vient de changer à l'écran. Ni l'un ni l'autre : la même page, écrite autrement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Turn {
    /// Une autre page. Relue à un autre rang, c'est la même.
    pub is_other_page: bool,
    /// Le schéma n'est plus le même : il a été relu, et rien n'y est peut-être à sa place.
    pub is_other_schema: bool,
}

/// Ce qui n'a pas pu se faire.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lost {
    /// Cacher les adresses : elles se voient encore.
    Mask,
    /// Montrer la page.
    Page,
}

#[cfg(test)]
mod tests;
