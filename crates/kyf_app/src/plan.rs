//! Le plan : tout ce qui se calcule d'un document avant de le montrer.
//!
//! Il ne change jamais. Après une action, un autre se calcule, sur un autre fil si l'on veut, et le remplace d'un coup.
//! Tous les rangs d'un plan sont ceux de son propre document : d'un plan à l'autre, on passe par [`Plan::since`].

use crate::focus::{Target, Ties};
use crate::following::{Passing, Shown};
use crate::index::SpatialIndex;
use kyf_layout::tiers::{self, Fault, Flaws, Written};
use kyf_layout::{Hints, Labels, Layout, Shortcuts, Texts};
use kyf_model::{DeviceSize, Document, ObjectId, fold};
use kyf_scene::{Item, Scene, Shape};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// Le numéro d'un état d'un document. Deux états n'ont jamais le même, même dans deux sessions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Version(u64);

impl Version {
    /// Un numéro encore jamais donné.
    pub(crate) fn next() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        Self(NEXT.fetch_add(1, Ordering::Relaxed))
    }

    /// Ce numéro ne fait que croître, annulations comprises.
    pub(crate) fn number(self) -> u64 {
        self.0
    }
}

/// Un document prêt à se montrer et à se parcourir.
pub struct Plan {
    version: Version,
    document: Arc<Document>,
    scene: Scene,
    shortcuts: Shortcuts,
    pub(crate) index: SpatialIndex,
    pub(crate) ties: Ties,
    /// Ce que désigne l'identifiant de chaque câble.
    links: HashMap<ObjectId, Target>,
    /// L'arc de chaque relation dessinée, par sa première.
    relations: HashMap<ObjectId, usize>,
    /// Le rang de chaque zone.
    pub(crate) areas: HashMap<ObjectId, usize>,
    /// Celui de chaque texte et de chaque note.
    pub(crate) notes: HashMap<ObjectId, usize>,
    /// L'élément de la scène qui dessine chacun. Certains ne se dessinent pas.
    note_items: HashMap<usize, usize>,
    /// Toutes les étiquettes, avec celles qui attendent. En révéler ne change rien pour la fois d'après, mais demande de
    /// quoi écrire : d'où le verrou.
    labels: Mutex<Labels>,
    /// Noms sans casse ni accents, dans l'ordre des équipements.
    pub(crate) names: Vec<String>,
    /// Tout ce qui se choisit, dans l'ordre où on le lit : les équipements rangée par rangée, puis les câbles et les relations dessinés.
    pub(crate) order: Vec<Target>,
    /// Ce que ce dessin laisse au suivant.
    pub(crate) memory: Arc<Hints>,
    /// Par où passe le VLAN qu'il suit. `None` : il montre tout de la même façon.
    following: Option<Shown>,
    /// Les étiquettes où l'on s'arrête, parmi les éléments de la scène : celle qui s'écrit de plus loin, pour chaque câble.
    halts: Vec<usize>,
}

impl Plan {
    /// Le plan d'un document. `memory` : ce qu'a laissé le dessin d'avant ; ce que rien n'a touché reste en place.
    pub(crate) fn new(
        version: Version,
        document: Arc<Document>,
        texts: &Texts,
        memory: Option<&Hints>,
    ) -> Self {
        let layout = match memory {
            Some(memory) => kyf_layout::layout_after(&document, memory),
            None => kyf_layout::layout(&document),
        };
        Self::drawn(version, document, texts, layout)
    }

    /// Le plan de ce tracé.
    fn drawn(version: Version, document: Arc<Document>, texts: &Texts, layout: Layout) -> Self {
        let memory = Hints::new(&document, &layout);
        let bundles = Ties::bundles(&document, &layout);
        let drawing = layout.write(&document, texts);
        let ties = Ties::new(&document, &drawing, bundles);
        let links = document.links().iter().enumerate();
        let links =
            links.filter_map(|(rank, link)| Some((link.id.clone(), Target::Cable(ties.bundle(rank)?))));
        let mut links: HashMap<ObjectId, Target> = links.collect();
        if let Some(beyond) = document.beyond() {
            for (rank, lead) in beyond.leads.iter().enumerate() {
                let own = lead
                    .links
                    .iter()
                    .filter_map(|link| beyond.document.links().get(*link));
                links.extend(own.map(|link| (link.id.clone(), Target::Exit(rank))));
            }
        }
        let related = document.relations();
        let relations = drawing.scene.relations.iter().flat_map(|arc| {
            let first = arc.relations.first().copied();
            let all = arc.relations.iter();
            all.filter_map(move |rank| Some((related.get(*rank)?.id.clone(), first?)))
        });
        let relations = relations.collect();
        let areas = document.areas().iter().enumerate();
        let areas = areas.map(|(rank, area)| (area.id.clone(), rank)).collect();
        let notes = document.notes().iter().enumerate();
        let notes = notes.map(|(rank, note)| (note.id.clone(), rank)).collect();
        let index = SpatialIndex::new(&drawing.scene);
        let items = (0..drawing.scene.items.len()).filter_map(|item| match ties.owner(item)? {
            Target::Note(rank) => Some((rank, item)),
            _ => None,
        });
        let note_items = items.collect();
        let names = document
            .devices()
            .iter()
            .map(|device| fold(&device.name))
            .collect();
        let order = reading_order(&document, &ties);
        Self {
            version,
            document,
            scene: drawing.scene,
            shortcuts: drawing.shortcuts,
            index,
            ties,
            links,
            relations,
            areas,
            notes,
            note_items,
            labels: Mutex::new(drawing.labels),
            names,
            order,
            memory: Arc::new(memory),
            following: None,
            halts: Vec::new(),
        }
    }

    /// Un plan vide, en attendant le premier d'une grande page.
    pub(crate) fn empty() -> Self {
        let document = Arc::new(Document::default());
        Self::new(Version::next(), document, &Texts::default(), None)
    }

    /// Par où passe le VLAN qu'il suit.
    pub fn following(&self) -> Option<&Arc<Passing>> {
        self.following.as_ref().map(Shown::passing)
    }

    /// Vrai si le VLAN qu'il suit passe par là, ou s'il n'en suit aucun.
    pub fn carries(&self, target: Target) -> bool {
        let own = self.following.as_ref();
        own.is_none_or(|own| own.has(target, &self.ties))
    }

    /// Les étiquettes où l'on s'arrête. De trop loin pour les écrire, leur triangle se montre seul.
    pub fn halts(&self) -> impl Iterator<Item = &Item> {
        self.halts.iter().filter_map(|rank| self.scene.items.get(*rank))
    }

    /// Pour chaque élément de la scène, s'il pâlit : le VLAN suivi n'y passe pas. Vide si ce plan n'en suit aucun.
    pub fn pale(&self) -> Vec<bool> {
        if self.following.is_none() {
            return Vec::new();
        }
        let items = 0..self.scene.items.len();
        items
            .map(|item| self.ties.owner(item).is_some_and(|target| !self.carries(target)))
            .collect()
    }

    /// L'état du document qu'il montre.
    pub fn version(&self) -> Version {
        self.version
    }

    /// Le document qu'il montre : celui de tous ses rangs.
    pub fn document(&self) -> &Arc<Document> {
        &self.document
    }

    /// Sa scène.
    pub fn scene(&self) -> &Scene {
        &self.scene
    }

    /// Ce que le tracé a dû simplifier.
    pub fn shortcuts(&self) -> Shortcuts {
        self.shortcuts
    }

    /// Ce que désigne un identifiant dans ce plan. Un câble d'un agrégat y désigne tout l'agrégat ; un câble qui quitte la page, son
    /// renvoi ; une relation que d'autres accompagnent, leur arc.
    pub fn target(&self, object: &str) -> Option<Target> {
        let rank = self.document.rank(&ObjectId::new(object));
        rank.map(Target::Device)
            .or_else(|| self.links.get(object).copied())
            .or_else(|| self.relations.get(object).copied().map(Target::Relation))
            .or_else(|| self.areas.get(object).copied().map(Target::Area))
            .or_else(|| self.notes.get(object).copied().map(Target::Note))
    }

    /// Le dessin d'une note, par le rang de celle-ci.
    pub(crate) fn note_item(&self, rank: usize) -> Option<&Item> {
        self.scene.items.get(*self.note_items.get(&rank)?)
    }

    pub(crate) fn labels(&self) -> MutexGuard<'_, Labels> {
        self.labels.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Où est, dans ce plan, ce que désignait un autre : les identifiants font le lien. `None` pour ce qui n'y est plus.
    pub fn since<'a>(&'a self, before: &'a Self) -> impl Fn(Target) -> Option<Target> + use<'a> {
        let links = self.document.links().iter().enumerate();
        let links: HashMap<&ObjectId, usize> = links.map(|(rank, link)| (&link.id, rank)).collect();
        let link = move |rank: usize| links.get(&before.document.links().get(rank)?.id).copied();
        move |target| match target {
            Target::Device(rank) => {
                let device = before.document.devices().get(rank)?;
                self.document.rank(&device.id).map(Target::Device)
            }
            Target::Cable(rank) => self.ties.bundle(link(rank)?).map(Target::Cable),
            Target::Cables(set) => {
                let cables = before.ties.set(set).iter().map(|rank| link(*rank));
                let cables: Vec<usize> = cables.collect::<Option<_>>()?;
                self.ties.set_of(&cables).map(Target::Cables)
            }
            Target::Area(rank) => {
                let area = before.document.areas().get(rank)?;
                self.areas.get(&area.id).copied().map(Target::Area)
            }
            Target::Note(rank) => {
                let note = before.document.notes().get(rank)?;
                self.notes.get(&note.id).copied().map(Target::Note)
            }
            Target::Exit(rank) => {
                let beyond = before.document.beyond()?;
                let first = beyond.leads.get(rank)?.links.first()?;
                self.target(beyond.document.links().get(*first)?.id.as_str())
                    .filter(|target| matches!(target, Target::Exit(_)))
            }
            Target::Relation(rank) => {
                let own = before.document.relations().get(rank)?;
                self.relations.get(&own.id).copied().map(Target::Relation)
            }
        }
    }
}

/// Les équipements de haut en bas, rangée par rangée, et de gauche à droite dans chacune. Une rangée va jusqu'à la moitié d'un
/// dessin sous son premier équipement : un petit écart à la main n'en fait pas deux. Chacun est suivi de ses renvois. Les câbles
/// suivent, dans l'ordre de leurs bouts, puis les relations, de même. Les zones sont avant tout le reste, de haut en bas : elles disent où
/// l'on est. Les textes et les notes les suivent, de haut en bas aussi.
fn reading_order(document: &Document, ties: &Ties) -> Vec<Target> {
    let devices = document.devices();
    let height = kyf_layout::side(DeviceSize::Normal) / 2.0;
    let mut order: Vec<usize> = (0..devices.len()).collect();
    order.sort_by(|a, b| devices[*a].position.y.total_cmp(&devices[*b].position.y));
    let mut start = 0;
    while let Some(first) = order.get(start) {
        let bottom = devices[*first].position.y + height;
        let row = &mut order[start..];
        let end = row.partition_point(|rank| devices[*rank].position.y <= bottom);
        row[..end].sort_by(|a, b| {
            let place = |rank: &usize| devices[*rank].position.x;
            place(a).total_cmp(&place(b)).then(a.cmp(b))
        });
        start += end;
    }
    let mut places = vec![0; devices.len()];
    for (place, rank) in order.iter().enumerate() {
        places[*rank] = place;
    }
    let mut cables: Vec<((usize, usize), usize)> = ties
        .drawn_cables()
        .into_iter()
        .filter_map(|cable| {
            let (a, b) = ties.ends(cable)?;
            let (a, b) = (places[a], places[b]);
            Some(((a.min(b), a.max(b)), cable))
        })
        .collect();
    cables.sort_unstable();
    let relations = ties.drawn_relations().filter_map(|(first, [a, b])| {
        let (a, b) = (*places.get(a)?, *places.get(b)?);
        Some(((a.min(b), a.max(b)), first))
    });
    let mut relations: Vec<((usize, usize), usize)> = relations.collect();
    relations.sort_unstable();
    let devices = order.into_iter().flat_map(|rank| {
        let exits = ties.exits_of(rank).iter().copied().map(Target::Exit);
        [Target::Device(rank)].into_iter().chain(exits)
    });
    let areas = document.areas().iter().map(|area| {
        let (place, size) = (area.position, area.size);
        (place.y - size.height / 2.0, place.x - size.width / 2.0)
    });
    let notes = document.notes().iter();
    let notes = notes.map(|note| (note.position.y, note.position.x)).collect();
    let areas = downward(areas.collect()).into_iter().map(Target::Area);
    // Une forme ou une flèche ne se dessine pas encore : on ne s'y arrête pas.
    let drawn = |rank: &usize| kyf_layout::note_look(document.notes()[*rank].kind).is_some();
    let notes = downward(notes).into_iter().filter(drawn).map(Target::Note);
    areas
        .chain(notes)
        .chain(devices)
        .chain(cables.into_iter().map(|(_, cable)| Target::Cable(cable)))
        .chain(relations.into_iter().map(|(_, first)| Target::Relation(first)))
        .collect()
}

/// Les rangs de ces coins, hauteur d'abord : de haut en bas, puis de gauche à droite.
fn downward(corners: Vec<(f64, f64)>) -> Vec<usize> {
    let mut ranks: Vec<usize> = (0..corners.len()).collect();
    ranks.sort_by(|a, b| {
        let (one, other) = (corners[*a], corners[*b]);
        one.0.total_cmp(&other.0).then(one.1.total_cmp(&other.1))
    });
    ranks
}

/// La mémoire que laisserait le plan de ce document, sans le reste du plan : les mêmes routes.
pub(crate) fn routes_after(document: &Document, memory: &Hints) -> Hints {
    Hints::new(document, &kyf_layout::layout_after(document, memory))
}

/// Un plan à calculer. Il se suffit à lui-même : un autre fil peut s'en charger, et le document changer pendant ce temps.
pub struct Draft {
    pub(crate) version: Version,
    pub(crate) document: Arc<Document>,
    pub(crate) memory: Arc<Hints>,
    /// Le VLAN à suivre.
    pub(crate) following: Option<Arc<Passing>>,
    /// Les relations d'une sorte inconnue : voir [`Texts::newer`].
    pub(crate) newer: Arc<HashSet<ObjectId>>,
}

impl Draft {
    /// L'état du document à montrer.
    pub fn version(&self) -> Version {
        self.version
    }

    /// Le calcul : quelques dizaines de millisecondes pour 2 000 équipements. Le résultat se rend à la session.
    pub fn compute(self) -> Plan {
        let layout = kyf_layout::layout_after(&self.document, &self.memory);
        self.drawn(layout)
    }

    /// Le calcul, et ce qui gêne la lecture de ce plan à 100 %.
    pub(crate) fn measure(self) -> (Plan, Flaws, Vec<Fault>) {
        let layout = kyf_layout::layout_after(&self.document, &self.memory);
        let document = Arc::clone(&self.document);
        let plan = self.drawn(layout.clone());
        let labels = plan.labels();
        let written = Written::new(&labels, &plan.scene);
        let (mut flaws, faults) = tiers::examine(&document, &layout, written, 1.0);
        if !document.areas().is_empty() {
            let occupied = tiers::occupied(&document, &labels, &plan.scene);
            flaws.spilled = tiers::spills(&document, &occupied);
        }
        drop(labels);
        (plan, flaws, faults)
    }

    fn drawn(self, layout: Layout) -> Plan {
        let texts = Texts {
            signs: self.following.as_ref().map(|own| Arc::clone(own.signs())),
            newer: Arc::clone(&self.newer),
            ..Texts::of(&self.document)
        };
        let mut plan = Plan::drawn(self.version, self.document, &texts, layout);
        plan.following = self.following.map(|own| Shown::new(own, &plan.ties));
        plan.halts = halts(&plan.scene);
        plan
    }
}

/// Voir [`Plan::halts`].
fn halts(scene: &Scene) -> Vec<usize> {
    let mut farthest: HashMap<&str, (f64, usize)> = HashMap::new();
    for (rank, item) in scene.items.iter().enumerate() {
        if let Shape::Label(label) = &item.shape
            && label.frame.is_some_and(|frame| frame.alert)
        {
            let own = farthest.entry(&item.object).or_insert((label.from, rank));
            if label.from < own.0 {
                *own = (label.from, rank);
            }
        }
    }
    let mut halts: Vec<usize> = farthest.into_values().map(|(_, rank)| rank).collect();
    halts.sort_unstable();
    halts
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::samples;

    /// Un autre fil peut calculer un plan, et le lire en même temps que la fenêtre.
    #[test]
    fn un_plan_passe_d_un_fil_a_l_autre() {
        fn shared<T: Send + Sync>() {}
        shared::<Plan>();
        shared::<Draft>();
    }

    /// Avec la mémoire du dessin d'avant et sans changement, le plan est le même.
    #[test]
    fn sans_changement_le_plan_est_le_meme() {
        let templates = samples::Template::ALL.map(|template| samples::template(template).unwrap());
        let others = [
            samples::siege().unwrap(),
            samples::bundles().unwrap(),
            samples::generated(500).unwrap(),
        ];
        for document in templates.into_iter().chain(others) {
            let texts = Texts::of(&document);
            let document = Arc::new(document);
            let plan = |memory| Plan::new(Version::next(), Arc::clone(&document), &texts, memory);
            let first = plan(None);
            let second = plan(Some(&*first.memory));
            assert!(first.scene == second.scene, "{}", document.title());
            assert_ne!(first.version, second.version);
            assert!(first.memory.lost_in(&second.memory).is_empty());
            // Chaque cible s'y retrouve telle quelle.
            let since = second.since(&first);
            for target in (0..first.scene.items.len()).filter_map(|item| first.ties.owner(item)) {
                assert_eq!(since(target), Some(target));
            }
        }
    }
}
