//! Les pages : en ajouter, les ranger, en retirer, et ce que les autres commandes font sur l'une d'elles.
//!
//! Une commande se donne toujours au schéma entier. Celles qui parlent de places ([`plan_on`]) se calculent sur la page regardée, puis
//! leur résultat est reporté là où le schéma garde les places et les tracés de cette page.

use crate::paste::Taken;
use crate::{
    AreaCommand, Arrange, Clip, Command, Counted, Ids, NoteCommand, Refusal, Report, Transaction, add,
    delete, paste, shift,
};
use kyf_model::{
    Area, Change, Course, Device, Document, Landing, Link, MAX_PAGE_NAME, Note, ObjectId, Page, Patch,
    Position, Presence, Relation, Trace, one_line, shorten,
};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Ce que porte le nom d'une page dupliquée.
const COPY: &str = " (copie)";

/// Ce qui est voulu des pages. Une page se donne par son rang, un seul pas pour chaque commande.
#[derive(Clone, Debug, PartialEq)]
pub enum PageCommand {
    /// Ajoute une page vide, « Page 5 », juste après celle-ci.
    Add {
        /// La page d'avant.
        after: usize,
    },
    /// Change le nom d'une page. Il est mis sur une ligne ; vide, l'ancien reste.
    Rename {
        /// La page.
        page: usize,
        /// Le nom voulu.
        name: String,
    },
    /// Met une page à un autre rang.
    Move {
        /// La page.
        page: usize,
        /// Son rang ensuite. Après la dernière, c'est le dernier.
        to: usize,
    },
    /// Ajoute après cette page une autre qui montre les mêmes équipements, aux mêmes places, sans les copier. Une zone ou une note n'est que
    /// sur une page : la nouvelle a les siennes, pareilles.
    Duplicate {
        /// La page.
        page: usize,
    },
    /// Retire une page, avec ses zones et ses notes. Un équipement qui n'est que là quitte le schéma avec ses câbles et ses relations, même
    /// verrouillé : c'est la page entière qui part.
    Remove {
        /// La page. La dernière qui reste ne se retire pas.
        page: usize,
    },
    /// Montre des équipements sur une autre page, à la même place, ou à la première libre autour. Ceux qui y sont déjà y restent.
    Show {
        /// Les objets choisis. Les câbles ne comptent pas : ils se montrent là où leurs deux bouts sont.
        objects: Vec<ObjectId>,
        /// La page d'où viennent leurs places.
        from: usize,
        /// L'autre page ; `None` : une neuve, après celle-là.
        on: Option<usize>,
    },
    /// Retire du schéma, donc de toutes ses pages : voir [`Command::Delete`].
    Erase {
        /// Les objets choisis.
        objects: Vec<ObjectId>,
    },
}

/// Ce qu'une commande a fait dans un schéma de plusieurs pages.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Paged {
    /// Le nom de la page dont il s'agit.
    pub page: String,
    /// Cette page, si elle vient d'arriver.
    pub new: Option<ObjectId>,
    /// Les noms des équipements qui viennent d'y arriver, ou de la quitter en restant ailleurs.
    pub devices: Vec<String>,
    /// S'il n'y en a qu'un, et qu'il la quitte : les noms des pages où il reste.
    pub rest: Vec<String>,
    /// Combien de ceux qui quittent le schéma avec elle étaient verrouillés.
    pub locked: usize,
    /// Ses zones et ses notes, parties avec elle.
    pub drawn: [usize; 2],
}

/// Le nom d'une page, tel qu'il se montre : « Page 2 » si elle n'en a pas.
pub fn page_name(document: &Document, page: usize) -> String {
    let own = document.pages().get(page).map(|page| one_line(&page.name));
    let own = own.filter(|name| !name.is_empty());
    own.unwrap_or_else(|| format!("Page {}", page + 1))
}

/// Ce que ferait cette commande sur la page regardée, de rang `page`. `sheet` : ce que montre cette page, voir [`Document::on_page`].
/// Avec une seule page, c'est [`plan`](crate::plan).
///
/// Ce qui bouge, arrive ou se range le fait sur cette page. [`Command::Delete`] en retire les équipements : ceux qui sont aussi ailleurs
/// y restent, avec leurs câbles.
///
/// # Errors
/// Une commande impossible, entière.
pub fn plan_on(
    document: &Document,
    sheet: &Document,
    page: usize,
    command: &Command,
    ids: &mut Ids,
) -> Result<Transaction, Refusal> {
    let Some(here) = document.pages().get(page).filter(|_| document.page_count() > 1) else {
        return crate::plan(document, command, ids);
    };
    match command {
        Command::Move { objects, by } => {
            let moved = shift::plan(sheet, &placed(document, sheet, objects)?, *by)?;
            Ok(lifted(document, page, &moved))
        }
        Command::Arrange { objects, how } => {
            let how: Arrange = *how;
            let moved = crate::arrange::plan(sheet, &placed(document, sheet, objects)?, how)?;
            Ok(lifted(document, page, &moved))
        }
        Command::Duplicate { objects } => {
            let own = placed(document, sheet, objects)?;
            let count = own.iter().filter(|id| document.rank(id).is_some()).count();
            add::room(
                document,
                &[(Counted::Devices, count), (Counted::Presences, count)],
            )?;
            let own: Vec<ObjectId> = own.into_iter().cloned().collect();
            let Some(clip) = Clip::copy(sheet, &own)? else {
                return Ok(Transaction::default());
            };
            let by = clip.beside(sheet);
            Ok(arrived(here, paste::plan(document, &clip, by, ids)?))
        }
        Command::Paste { clip, .. } => {
            add::room(document, &[(Counted::Presences, clip.devices().len())])?;
            Ok(arrived(here, crate::plan(document, command, ids)?))
        }
        Command::Add { .. } | Command::Attach { .. } => {
            add::room(document, &[(Counted::Presences, 1)])?;
            Ok(arrived(here, crate::plan(document, command, ids)?))
        }
        Command::Areas(AreaCommand::Add { .. })
        | Command::Notes(NoteCommand::Add { .. })
        | Command::Connect { .. }
        | Command::Relate { .. } => Ok(arrived(here, crate::plan(document, command, ids)?)),
        Command::Delete { objects } => {
            let chosen = crate::chosen(document, objects)?;
            Ok(leave(document, page, &chosen))
        }
        // Ceux-ci changent ce qui est déjà là, où qu'il soit. Écrits un par un : une commande neuve ne compile pas sans dire où elle va.
        Command::Areas(AreaCommand::Place { .. } | AreaCommand::Set { .. } | AreaCommand::Rename { .. })
        | Command::Notes(NoteCommand::Write { .. } | NoteCommand::Place { .. } | NoteCommand::Kind { .. })
        | Command::Rename { .. }
        | Command::SetRelation { .. }
        | Command::Reconnect { .. }
        | Command::ChangePort { .. }
        | Command::SetLink { .. }
        | Command::SetDevice { .. }
        | Command::SetDetail { .. }
        | Command::SetAddress { .. }
        | Command::MoveAddress { .. }
        | Command::RenamePort { .. }
        | Command::SetPorts { .. }
        | Command::AddPort { .. }
        | Command::RemovePort { .. }
        | Command::DeclareVlan { .. }
        | Command::DeclareVlans { .. }
        | Command::SetVlan { .. }
        | Command::RemoveVlan { .. }
        | Command::SetLinkVlans { .. }
        | Command::Bundle { .. }
        | Command::RenameBundle { .. }
        | Command::SetMembers { .. }
        | Command::SetLacp { .. }
        | Command::Unbundle { .. }
        | Command::SetView(_)
        // Celle-ci dit elle-même sa page.
        | Command::Place { .. }
        | Command::SetVoice { .. }
        | Command::SetIgnored(_)
        | Command::Pages(_) => crate::plan(document, command, ids),
    }
}

/// Ce que ferait cette commande.
pub(crate) fn plan(
    document: &Document,
    command: &PageCommand,
    ids: &mut Ids,
) -> Result<Transaction, Refusal> {
    match command {
        PageCommand::Add { after } => {
            known(document, *after)?;
            let mut edit = Edit::new(document);
            let taken = &mut Ids::taken(document);
            let (mut pages, page) = new_page(&mut edit, *after, free_name(document), ids, taken)?;
            pages.push(Change::added(after + 1, page.clone()));
            Ok(Transaction {
                patch: Patch {
                    pages,
                    ..edit.finish()
                },
                report: told(page.name, Some(page.id), Vec::new()),
            })
        }
        PageCommand::Rename { page, name } => rename(document, *page, name, ids),
        PageCommand::Move { page, to } => move_to(document, *page, *to),
        PageCommand::Duplicate { page } => drawn(ids, |ids| duplicate(document, *page, ids)),
        PageCommand::Remove { page } => remove(document, *page),
        PageCommand::Show { objects, from, on } => drawn(ids, |ids| show(document, objects, *from, *on, ids)),
        PageCommand::Erase { objects } => {
            let chosen = crate::chosen(document, objects)?;
            Ok(delete::plan(document, &chosen))
        }
    }
}

/// Un refus ne tire aucun identifiant.
fn drawn(
    ids: &mut Ids,
    plan: impl FnOnce(&mut Ids) -> Result<Transaction, Refusal>,
) -> Result<Transaction, Refusal> {
    let mut draw = ids.clone();
    let done = plan(&mut draw)?;
    *ids = draw;
    Ok(done)
}

fn known(document: &Document, page: usize) -> Result<(), Refusal> {
    if page < document.page_count() {
        Ok(())
    } else {
        Err(Refusal::UnknownPage(page))
    }
}

/// Ce qui est choisi et qui a sa place sur cette page : équipements, zones et notes. Un câble peut en sortir.
fn placed<'a>(
    document: &Document,
    sheet: &Document,
    objects: &'a [ObjectId],
) -> Result<HashSet<&'a ObjectId>, Refusal> {
    let mut chosen = crate::chosen(document, objects)?;
    let areas = sheet.areas().iter().map(|area| &area.id);
    let drawn: HashSet<&ObjectId> = areas.chain(sheet.notes().iter().map(|note| &note.id)).collect();
    chosen.retain(|id| sheet.rank(id).is_some() || drawn.contains(id));
    Ok(chosen)
}

/// Ce qui vient d'arriver est sur cette page.
fn arrived(here: &Page, mut done: Transaction) -> Transaction {
    for (_, device) in new_in(&mut done.patch.devices) {
        device.page = Some(here.id.clone());
    }
    for (_, link) in new_in(&mut done.patch.links) {
        link.page = Some(here.id.clone());
    }
    for (_, area) in new_in(&mut done.patch.areas) {
        area.page = Some(here.id.clone());
    }
    for (_, note) in new_in(&mut done.patch.notes) {
        note.page = Some(here.id.clone());
    }
    for (_, relation) in new_in(&mut done.patch.relations) {
        relation.page = Some(here.id.clone());
    }
    done
}

fn new_in<T>(changes: &mut [Change<T>]) -> impl Iterator<Item = &mut (usize, T)> {
    let new = changes.iter_mut().filter(|change| change.before.is_none());
    new.filter_map(|change| change.after.as_mut())
}

fn told(page: String, new: Option<ObjectId>, devices: Vec<String>) -> Report {
    Report {
        paged: Some(Paged {
            page,
            new,
            devices,
            ..Paged::default()
        }),
        ..Report::default()
    }
}

/// Un objet qui dit sa page.
trait Placed {
    fn page(&mut self) -> &mut Option<ObjectId>;
}

macro_rules! placed {
    ($($kind:ty),*) => {$(
        impl Placed for $kind {
            fn page(&mut self) -> &mut Option<ObjectId> {
                &mut self.page
            }
        }
    )*};
}
placed!(Device, Link, Area, Note, Relation);

/// Des objets qui changent sans partir, chacun à son rang.
struct Edit<'a> {
    document: &'a Document,
    devices: BTreeMap<usize, Device>,
    links: BTreeMap<usize, Link>,
    areas: BTreeMap<usize, Area>,
    notes: BTreeMap<usize, Note>,
    relations: BTreeMap<usize, Relation>,
}

/// Cet objet, prêt à changer.
fn entry<'m, T: Clone>(all: &'m mut BTreeMap<usize, T>, rank: usize, object: &T) -> &'m mut T {
    all.entry(rank).or_insert_with(|| object.clone())
}

impl<'a> Edit<'a> {
    fn new(document: &'a Document) -> Self {
        Self {
            document,
            devices: BTreeMap::new(),
            links: BTreeMap::new(),
            areas: BTreeMap::new(),
            notes: BTreeMap::new(),
            relations: BTreeMap::new(),
        }
    }

    fn device(&mut self, rank: usize, device: &Device) -> &mut Device {
        entry(&mut self.devices, rank, device)
    }

    fn link(&mut self, rank: usize, link: &Link) -> &mut Link {
        entry(&mut self.links, rank, link)
    }

    /// Écrit la première page dans ce qui n'en dit pas. Dès deux pages, chaque objet dit la sienne : la première peut changer de rang.
    fn name_first(&mut self, first: &ObjectId) {
        fn all<T: Clone + Placed>(
            list: &[T],
            says: fn(&T) -> bool,
            first: &ObjectId,
            into: &mut BTreeMap<usize, T>,
        ) {
            for (rank, object) in list.iter().enumerate().filter(|(_, object)| !says(object)) {
                *entry(into, rank, object).page() = Some(first.clone());
            }
        }
        let own = self.document;
        all(own.devices(), |one| one.page.is_some(), first, &mut self.devices);
        all(own.links(), |one| one.page.is_some(), first, &mut self.links);
        all(own.areas(), |one| one.page.is_some(), first, &mut self.areas);
        all(own.notes(), |one| one.page.is_some(), first, &mut self.notes);
        all(
            own.relations(),
            |one| one.page.is_some(),
            first,
            &mut self.relations,
        );
    }

    /// Ne dit plus aucune page : il n'en reste qu'une. `gone` : ce qui part, et ne change donc pas.
    fn forget_pages(&mut self, gone: &Patch) {
        fn all<T: Clone + Placed>(list: &[T], gone: &[Change<T>], into: &mut BTreeMap<usize, T>) {
            let gone: HashSet<usize> = gone.iter().filter_map(rank_before).collect();
            for (rank, object) in list.iter().enumerate().filter(|(rank, _)| !gone.contains(rank)) {
                *entry(into, rank, object).page() = None;
            }
        }
        let own = self.document;
        all(own.devices(), &gone.devices, &mut self.devices);
        all(own.links(), &gone.links, &mut self.links);
        all(own.areas(), &gone.areas, &mut self.areas);
        all(own.notes(), &gone.notes, &mut self.notes);
        all(own.relations(), &gone.relations, &mut self.relations);
    }

    fn finish(self) -> Patch {
        fn all<T: Clone + PartialEq>(before: &[T], after: BTreeMap<usize, T>) -> Vec<Change<T>> {
            let changes = after.into_iter().filter_map(|(rank, after)| {
                let before = before.get(rank)?;
                (*before != after).then(|| Change::replaced(rank, before.clone(), after))
            });
            changes.collect()
        }
        Patch {
            devices: all(self.document.devices(), self.devices),
            links: all(self.document.links(), self.links),
            areas: all(self.document.areas(), self.areas),
            notes: all(self.document.notes(), self.notes),
            relations: all(self.document.relations(), self.relations),
            ..Patch::default()
        }
    }
}

/// Les places et les tracés que `moved` change sur la page projetée, reportés dans le schéma. Rien d'autre n'en vient.
fn lifted(document: &Document, page: usize, moved: &Transaction) -> Transaction {
    let mut edit = Edit::new(document);
    for (_, here) in moved
        .patch
        .devices
        .iter()
        .filter_map(|change| change.after.as_ref())
    {
        let Some((rank, device)) = ranked(document, &here.id) else {
            continue;
        };
        let after = edit.device(rank, device);
        if is_own(document, device.page.as_ref(), page) {
            after.position = here.position;
            continue;
        }
        let id = document.pages().get(page).map(|page| &page.id);
        if let Some(place) = after.elsewhere.iter_mut().find(|place| Some(&place.page) == id) {
            place.position = here.position;
        }
    }
    let links = moved.patch.links.iter();
    let links: HashMap<&ObjectId, &Link> = links
        .filter_map(|change| change.after.as_ref())
        .map(|(_, link)| (&link.id, link))
        .collect();
    if !links.is_empty() {
        for (rank, link) in document.links().iter().enumerate() {
            if let Some(here) = links.get(&link.id) {
                trace_on(document, edit.link(rank, link), page, here);
            }
        }
    }
    let bent = moved.patch.relations.iter();
    let bent: HashMap<&ObjectId, &Relation> = bent
        .filter_map(|change| change.after.as_ref())
        .map(|(_, own)| (&own.id, own))
        .collect();
    for (rank, relation) in document.relations().iter().enumerate() {
        // Sa place d'avant y est déjà : elle ne fait que bouger.
        let Some(here) = bent.get(&relation.id) else {
            continue;
        };
        let after = entry(&mut edit.relations, rank, relation);
        if is_own(document, relation.page.as_ref(), page) {
            after.waypoints.clone_from(&here.waypoints);
            continue;
        }
        let id = document.pages().get(page).map(|page| &page.id);
        if let Some(course) = after.elsewhere.iter_mut().find(|own| Some(&own.page) == id) {
            course.waypoints.clone_from(&here.waypoints);
        }
    }
    // Une zone ou une note n'est que sur une page : sa place ici est la seule qu'elle ait.
    let areas = moved
        .patch
        .areas
        .iter()
        .filter_map(|change| change.after.as_ref());
    let areas: HashMap<&ObjectId, Position> = areas.map(|(_, here)| (&here.id, here.position)).collect();
    for (rank, area) in document.areas().iter().enumerate().filter(|_| !areas.is_empty()) {
        if let Some(position) = areas.get(&area.id) {
            entry(&mut edit.areas, rank, area).position = *position;
        }
    }
    let notes = moved
        .patch
        .notes
        .iter()
        .filter_map(|change| change.after.as_ref());
    let notes: HashMap<&ObjectId, &Note> = notes.map(|(_, here)| (&here.id, here)).collect();
    for (rank, note) in document.notes().iter().enumerate().filter(|_| !notes.is_empty()) {
        if let Some(here) = notes.get(&note.id) {
            let after = entry(&mut edit.notes, rank, note);
            (after.position, after.tip) = (here.position, here.tip);
        }
    }
    Transaction {
        patch: edit.finish(),
        report: moved.report.clone(),
    }
}

fn rank_before<T>(change: &Change<T>) -> Option<usize> {
    Some(change.before.as_ref()?.0)
}

/// Ajoute à ce qui part, rangé, ce qui change sans partir : le rang de chacun baisse d'autant.
fn add_to<T>(gone: &mut Vec<Change<T>>, mut changed: Vec<Change<T>>) {
    let ranks: Vec<usize> = gone.iter().filter_map(rank_before).collect();
    // Ce qui part ne change pas.
    changed.retain(|change| rank_before(change).is_none_or(|rank| ranks.binary_search(&rank).is_err()));
    gone.extend(changed.into_iter().map(|mut change| {
        if let Some((rank, _)) = &mut change.after {
            *rank -= ranks.partition_point(|gone| gone < rank);
        }
        change
    }));
}

fn ranked<'a>(document: &'a Document, id: &ObjectId) -> Option<(usize, &'a Device)> {
    let rank = document.rank(id)?;
    Some((rank, document.devices().get(rank)?))
}

/// Vrai si un objet qui dit cette page a la sienne au rang `page`.
fn is_own(document: &Document, own: Option<&ObjectId>, page: usize) -> bool {
    document.page_rank(own) == Some(page)
}

/// Donne à `link`, sur cette page, le tracé qu'a `here`.
fn trace_on(document: &Document, link: &mut Link, page: usize, here: &Link) {
    if is_own(document, link.page.as_ref(), page) {
        link.waypoints.clone_from(&here.waypoints);
        (link.landing, link.bend) = (here.landing, here.bend);
        return;
    }
    let Some(page) = document.pages().get(page) else {
        return;
    };
    let trace = Trace {
        page: page.id.clone(),
        waypoints: here.waypoints.clone(),
        landing: here.landing,
        bend: here.bend,
    };
    let place = link.elsewhere.iter().position(|own| own.page == page.id);
    match place {
        Some(place) if trace.is_empty() => _ = link.elsewhere.remove(place),
        Some(place) => link.elsewhere[place] = trace,
        None if trace.is_empty() => {}
        None => link.elsewhere.push(trace),
    }
}

/// Le tracé à la main de ce câble sur cette page, s'il en a un.
fn trace_of(
    document: &Document,
    link: &Link,
    page: usize,
) -> Option<(Vec<Position>, Option<Landing>, Option<f64>)> {
    if is_own(document, link.page.as_ref(), page) {
        let is_empty = link.waypoints.is_empty() && link.landing.is_none() && link.bend.is_none();
        return (!is_empty).then(|| (link.waypoints.clone(), link.landing, link.bend));
    }
    let id = &document.pages().get(page)?.id;
    let trace = link.elsewhere.iter().find(|trace| trace.page == *id)?;
    Some((trace.waypoints.clone(), trace.landing, trace.bend))
}

/// Les points à la main de cette relation sur cette page, s'il y en a.
fn course_of(document: &Document, relation: &Relation, page: usize) -> Option<Vec<Position>> {
    if is_own(document, relation.page.as_ref(), page) {
        return (!relation.waypoints.is_empty()).then(|| relation.waypoints.clone());
    }
    let id = &document.pages().get(page)?.id;
    let course = relation.elsewhere.iter().find(|course| course.page == *id)?;
    Some(course.waypoints.clone())
}

/// L'équipement, sans sa place sur cette page. `None` s'il n'était que là.
fn without(document: &Document, device: &Device, page: usize) -> Option<Device> {
    let mut after = device.clone();
    if is_own(document, device.page.as_ref(), page) {
        if after.elsewhere.is_empty() {
            return None;
        }
        let next = after.elsewhere.remove(0);
        (after.page, after.position) = (Some(next.page), next.position);
    } else {
        let id = document.pages().get(page).map(|page| &page.id);
        after.elsewhere.retain(|place| Some(&place.page) != id);
    }
    Some(after)
}

/// Retire de cette page les équipements choisis, et du schéma ceux qui n'étaient que là. Un câble choisi part du schéma. Un tracé fait à
/// la main sur cette page demeure : remettre l'équipement le rend.
fn leave(document: &Document, page: usize, chosen: &HashSet<&ObjectId>) -> Transaction {
    let mut devices = Vec::new();
    let mut locked = Vec::new();
    let mut gone: HashSet<&ObjectId> = HashSet::new();
    let mut left = Vec::new();
    let mut rest = Vec::new();
    for (rank, device) in document.devices().iter().enumerate() {
        if !chosen.contains(&device.id) || document.place_on(device, page).is_none() {
            continue;
        }
        if device.locked {
            locked.push(device.name.clone());
        } else if let Some(after) = without(document, device, page) {
            left.push(device.name.clone());
            rest = document.pages_of(device).filter(|own| *own != page).collect();
            devices.push(Change::replaced(rank, device.clone(), after));
        } else {
            gone.insert(&device.id);
        }
    }
    // Ce qui n'est pas un équipement est un câble, une relation, une zone ou une note.
    gone.extend(chosen.iter().copied().filter(|id| document.rank(id).is_none()));
    let mut done = delete::plan(document, &gone);
    add_to(&mut done.patch.devices, devices);
    locked.append(&mut done.report.locked);
    done.report.locked = locked;
    rest.sort_unstable();
    let is_alone = left.len() == 1;
    let rest = rest.into_iter().filter(|_| is_alone);
    done.report.paged = Some(Paged {
        page: page_name(document, page),
        new: None,
        rest: rest.map(|page| page_name(document, page)).collect(),
        devices: left,
        ..Paged::default()
    });
    done
}

/// Une page neuve, à mettre après celle-ci, et ce qui doit s'écrire avant elle : la première, si le schéma ne l'avait pas dite.
fn new_page(
    edit: &mut Edit<'_>,
    after: usize,
    name: String,
    ids: &mut Ids,
    taken: &mut HashSet<ObjectId>,
) -> Result<(Vec<Change<Page>>, Page), Refusal> {
    let document = edit.document;
    known(document, after)?;
    add::room(document, &[(Counted::Pages, 1)])?;
    let mut first = Vec::new();
    match document.pages().first() {
        Some(page) => edit.name_first(&page.id),
        None => {
            let page = Page {
                id: ids.draw("p", taken),
                name: page_name(document, 0),
            };
            edit.name_first(&page.id);
            first.push(Change::added(0, page));
        }
    }
    let id = ids.draw("p", taken);
    Ok((first, Page { id, name }))
}

/// « Page 5 » pour la cinquième, ou le premier numéro libre ensuite.
fn free_name(document: &Document) -> String {
    let count = document.page_count();
    let names: HashSet<String> = (0..count).map(|page| page_name(document, page)).collect();
    let mut rank = count + 1;
    loop {
        let name = format!("Page {rank}");
        if !names.contains(&name) {
            return name;
        }
        rank += 1;
    }
}

fn rename(document: &Document, page: usize, name: &str, ids: &mut Ids) -> Result<Transaction, Refusal> {
    known(document, page)?;
    let name = one_line(name);
    if name.is_empty() || name == page_name(document, page) {
        return Ok(Transaction::default());
    }
    if name.chars().nth(MAX_PAGE_NAME).is_some() {
        return Err(Refusal::PageNameTooLong);
    }
    let change = match document.pages().get(page) {
        Some(before) => {
            let after = Page {
                name: name.clone(),
                ..before.clone()
            };
            Change::replaced(page, before.clone(), after)
        }
        None => {
            let id = ids.draw("p", &mut Ids::taken(document));
            let name = name.clone();
            Change::added(0, Page { id, name })
        }
    };
    Ok(Transaction {
        patch: Patch {
            pages: vec![change],
            ..Patch::default()
        },
        report: told(name, None, Vec::new()),
    })
}

fn move_to(document: &Document, page: usize, to: usize) -> Result<Transaction, Refusal> {
    known(document, page)?;
    let to = to.min(document.page_count() - 1);
    let Some(moved) = document.pages().get(page).filter(|_| to != page) else {
        return Ok(Transaction::default());
    };
    let mut edit = Edit::new(document);
    if let Some(first) = document.pages().first() {
        edit.name_first(&first.id);
    }
    let change = Change {
        before: Some((page, moved.clone())),
        after: Some((to, moved.clone())),
    };
    Ok(Transaction {
        patch: Patch {
            pages: vec![change],
            ..edit.finish()
        },
        report: told(page_name(document, page), None, Vec::new()),
    })
}

fn duplicate(document: &Document, page: usize, ids: &mut Ids) -> Result<Transaction, Refusal> {
    known(document, page)?;
    let mut edit = Edit::new(document);
    let mut taken = Ids::taken(document);
    let (mut pages, new) = new_page(&mut edit, page, copied_name(document, page), ids, &mut taken)?;
    let mut places = 0;
    for (rank, device) in document.devices().iter().enumerate() {
        if let Some(position) = document.place_on(device, page) {
            places += 1;
            edit.device(rank, device).elsewhere.push(Presence {
                page: new.id.clone(),
                position,
            });
        }
    }
    let (mut traces, mut points) = (0, 0);
    for (rank, link) in document.links().iter().enumerate() {
        let trace = trace_of(document, link, page).filter(|_| document.shows(link, page));
        if let Some((waypoints, landing, bend)) = trace {
            traces += 1;
            points += waypoints.len();
            edit.link(rank, link).elsewhere.push(Trace {
                page: new.id.clone(),
                waypoints,
                landing,
                bend,
            });
        }
    }
    let own = new.id.clone();
    for (rank, relation) in document.relations().iter().enumerate() {
        // Elle se montre où sont ses deux équipements, comme un câble.
        let is_shown = [&relation.a, &relation.b].into_iter().all(|id| {
            let device = document.device(id);
            device.is_some_and(|device| document.place_on(device, page).is_some())
        });
        let course = course_of(document, relation, page).filter(|_| is_shown);
        if let Some(waypoints) = course {
            traces += 1;
            points += waypoints.len();
            let after = entry(&mut edit.relations, rank, relation);
            after.elsewhere.push(Course {
                page: own.clone(),
                waypoints,
            });
        }
    }
    let here = |home: Option<&ObjectId>| is_own(document, home, page);
    let areas = document.areas().iter().filter(|area| here(area.page.as_ref()));
    let areas = areas.map(|area| Area {
        id: ids.draw("z", &mut taken),
        page: Some(own.clone()),
        ..area.clone()
    });
    let areas: Vec<Area> = areas.collect();
    let notes = document.notes().iter().filter(|note| here(note.page.as_ref()));
    let notes = notes.map(|note| Note {
        id: ids.draw("n", &mut taken),
        page: Some(own.clone()),
        ..note.clone()
    });
    let notes: Vec<Note> = notes.collect();
    add::room(
        document,
        &[
            (Counted::Presences, places),
            (Counted::Traces, traces),
            (Counted::Waypoints, points),
            (Counted::Areas, areas.len()),
            (Counted::Notes, notes.len()),
        ],
    )?;
    pages.push(Change::added(page + 1, new.clone()));
    let mut patch = edit.finish();
    patch.areas.extend(add::after(document.areas().len(), areas));
    patch.notes.extend(add::after(document.notes().len(), notes));
    Ok(Transaction {
        patch: Patch { pages, ..patch },
        report: told(new.name, Some(new.id), Vec::new()),
    })
}

/// « Étage 1 (copie) », puis « Étage 1 (copie 2) ». La copie d'une copie prend le numéro suivant.
fn copied_name(document: &Document, page: usize) -> String {
    let count = document.page_count();
    let names: HashSet<String> = (0..count).map(|page| page_name(document, page)).collect();
    let name = page_name(document, page);
    let base = name.rsplit_once(" (copie").filter(|(base, rest)| {
        let rest = rest.strip_suffix(')').map(str::trim_start);
        !base.is_empty() && rest.is_some_and(|rest| rest.chars().all(|digit| digit.is_ascii_digit()))
    });
    // La suite tient toujours, numéro compris.
    let (base, _) = shorten(
        base.map_or(&*name, |(base, _)| base),
        MAX_PAGE_NAME - COPY.len() - 4,
    );
    let mut rank = 1;
    loop {
        let name = match rank {
            1 => format!("{base}{COPY}"),
            rank => format!("{base} (copie {rank})"),
        };
        if !names.contains(&name) {
            return name;
        }
        rank += 1;
    }
}

fn remove(document: &Document, page: usize) -> Result<Transaction, Refusal> {
    known(document, page)?;
    let Some(removed) = document.pages().get(page).filter(|_| document.page_count() > 1) else {
        return Err(Refusal::LastPage);
    };
    let others = document.pages().iter().enumerate();
    let mut others = others.filter(|(rank, _)| *rank != page).map(|(_, page)| page);
    let first = others.next().ok_or(Refusal::LastPage)?;
    let is_last = others.next().is_none();
    let mut edit = Edit::new(document);
    edit.name_first(document.pages().first().map_or(&first.id, |page| &page.id));
    let mut gone: HashSet<&ObjectId> = HashSet::new();
    for (rank, device) in document.devices().iter().enumerate() {
        if document.place_on(device, page).is_none() {
            continue;
        }
        let here = edit.device(rank, device).clone();
        match without(document, &here, page) {
            Some(after) => *edit.device(rank, device) = after,
            None => _ = gone.insert(&device.id),
        }
    }
    for (rank, link) in document.links().iter().enumerate() {
        let is_own = is_own(document, link.page.as_ref(), page);
        if !is_own && !link.elsewhere.iter().any(|trace| trace.page == removed.id) {
            continue;
        }
        let after = edit.link(rank, link);
        if !is_own {
            after.elsewhere.retain(|trace| trace.page != removed.id);
        } else if after.elsewhere.is_empty() {
            // Sans tracé nulle part, peu importe quelle page il dit.
            after.page = Some(first.id.clone());
            after.waypoints = Vec::new();
            (after.landing, after.bend) = (None, None);
        } else {
            let next = after.elsewhere.remove(0);
            after.page = Some(next.page);
            after.waypoints = next.waypoints;
            (after.landing, after.bend) = (next.landing, next.bend);
        }
    }
    for (rank, relation) in document.relations().iter().enumerate() {
        let is_own = is_own(document, relation.page.as_ref(), page);
        if !is_own && !relation.elsewhere.iter().any(|course| course.page == removed.id) {
            continue;
        }
        let after = entry(&mut edit.relations, rank, relation);
        if !is_own {
            after.elsewhere.retain(|course| course.page != removed.id);
        } else if after.elsewhere.is_empty() {
            (after.page, after.waypoints) = (Some(first.id.clone()), Vec::new());
        } else {
            let next = after.elsewhere.remove(0);
            (after.page, after.waypoints) = (Some(next.page), next.waypoints);
        }
    }
    let locked = gone.iter().filter_map(|id| document.device(id));
    let locked = locked.filter(|device| device.locked).count();
    let mut done = delete::erase(document, &gone);
    for (rank, area) in document.areas().iter().enumerate() {
        if is_own(document, area.page.as_ref(), page) {
            done.patch.areas.push(Change::removed(rank, area.clone()));
        }
    }
    for (rank, note) in document.notes().iter().enumerate() {
        if is_own(document, note.page.as_ref(), page) {
            done.patch.notes.push(Change::removed(rank, note.clone()));
        }
    }
    let drawn = [done.patch.areas.len(), done.patch.notes.len()];
    let mut pages = vec![Change::removed(page, removed.clone())];
    if is_last {
        edit.forget_pages(&done.patch);
        // Un schéma d'une page, qui n'a pas d'autre nom, n'en dit rien.
        if first.name == page_name(&Document::default(), 0) {
            pages.push(Change::removed(1 - page.min(1), first.clone()));
            pages.sort_by_key(|change| change.before.as_ref().map(|(rank, _)| *rank));
        }
    }
    let changed = edit.finish();
    add_to(&mut done.patch.devices, changed.devices);
    add_to(&mut done.patch.links, changed.links);
    add_to(&mut done.patch.areas, changed.areas);
    add_to(&mut done.patch.notes, changed.notes);
    add_to(&mut done.patch.relations, changed.relations);
    done.patch.pages = pages;
    done.report.paged = Some(Paged {
        page: page_name(document, page),
        locked,
        drawn,
        ..Paged::default()
    });
    Ok(done)
}

fn show(
    document: &Document,
    objects: &[ObjectId],
    from: usize,
    on: Option<usize>,
    ids: &mut Ids,
) -> Result<Transaction, Refusal> {
    known(document, from)?;
    let chosen = crate::chosen(document, objects)?;
    let mut pages = Vec::new();
    let mut edit = Edit::new(document);
    let new = match on {
        Some(on) => {
            known(document, on)?;
            None
        }
        None => {
            let taken = &mut Ids::taken(document);
            let (first, page) = new_page(&mut edit, from, free_name(document), ids, taken)?;
            pages = first;
            pages.push(Change::added(from + 1, page.clone()));
            Some(page)
        }
    };
    let on_it = |device: &Device| on.and_then(|on| document.place_on(device, on));
    let target = match (&new, on.and_then(|on| document.pages().get(on))) {
        (Some(page), _) | (None, Some(page)) => page.id.clone(),
        // Une seule page, sans nom : tout y est déjà.
        (None, None) => return Ok(Transaction::default()),
    };
    let mut taken = Taken::new(document.devices().iter().filter_map(on_it));
    let mut names = Vec::new();
    for (rank, device) in document.devices().iter().enumerate() {
        let near = document.place_on(device, from);
        let Some(near) = near.filter(|_| chosen.contains(&device.id) && on_it(device).is_none()) else {
            continue;
        };
        let position = add::around(near)
            .find(|place| add::is_inside(*place) && taken.is_free(*place))
            .unwrap_or(near);
        taken.take(position);
        names.push(device.name.clone());
        edit.device(rank, device).elsewhere.push(Presence {
            page: target.clone(),
            position,
        });
    }
    if names.is_empty() {
        return Ok(Transaction::default());
    }
    add::room(document, &[(Counted::Presences, names.len())])?;
    let name = match &new {
        Some(page) => page.name.clone(),
        None => page_name(document, on.unwrap_or_default()),
    };
    Ok(Transaction {
        patch: Patch {
            pages,
            ..edit.finish()
        },
        report: told(name, new.map(|page| page.id), names),
    })
}
