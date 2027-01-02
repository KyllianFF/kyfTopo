//! Le schéma en feuilles à imprimer : une par page, puis celles de la légende si elle ne tient pas à côté du cartouche.
//!
//! Chaque feuille part de la copie masquée, comme une image. Le cartouche ne dit que ce qui est demandé : ni le compte de l'utilisateur, ni
//! le fichier, ni l'heure.

use super::mask::Mask;
use super::picture::{Told, failed};
use super::{Shot, Sight, Subject, Unmade, Wish, going, redrawn, texts};
use crate::details;
use crate::files::Saving;
use crate::following::Passing;
use crate::legend::{self, Carried, Legend};
use crate::session::Session;
use kyf_exchange::to_drawio::Place;
use kyf_layout::{medium_stroke, sign};
use kyf_model::{Document, Medium, Status, VlanId};
pub use kyf_render::Paper;
use kyf_render::{About, Blank, Block, Entry, Ground, Ink, Mark, Picture, Sheet};
use kyf_scene::Shape;
use kyf_scene::theme::Theme;
use std::collections::{BTreeMap, BTreeSet};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Mutex, PoisonError};

/// Longueur d'un champ du cartouche, au plus.
pub const MAX_FIELD: usize = 200;
/// Plus petit que ces points, un nom imprimé ne se lit plus.
const READABLE: f64 = 6.0;
/// Pixels de l'aperçu d'une feuille, au plus : 32 Mo.
const MOST: f64 = 8_000_000.0;

/// Comment le schéma s'imprime.
#[derive(Clone, PartialEq, Eq)]
pub struct Sheets {
    /// Le papier.
    pub paper: Paper,
    /// Vrai si chaque feuille a son cartouche.
    pub has_block: bool,
    /// Vrai si chaque feuille a sa légende.
    pub has_legend: bool,
    /// Les rangs des pages que l'on n'imprime pas.
    pub apart: BTreeSet<usize>,
    /// Le titre du cartouche.
    pub title: String,
    /// Qui a fait le schéma. Jamais deviné.
    pub author: String,
    /// Le jour, tel qu'il s'écrit.
    pub date: String,
}

impl Default for Sheets {
    fn default() -> Self {
        Self {
            paper: Paper::A4,
            has_block: true,
            has_legend: true,
            apart: BTreeSet::new(),
            title: String::new(),
            author: String::new(),
            date: String::new(),
        }
    }
}

impl Sheets {
    /// Ce qui se retient d'une fois sur l'autre : ni les pages, ni le titre, ni la date.
    #[must_use]
    pub fn kept(&self) -> Self {
        Self {
            paper: self.paper,
            has_block: self.has_block,
            has_legend: self.has_legend,
            author: self.author.clone(),
            ..Self::default()
        }
    }
}

/// Sans les textes : ils nomment une personne, ou un client.
impl std::fmt::Debug for Sheets {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Sheets")
            .field("paper", &self.paper)
            .field("has_block", &self.has_block)
            .field("has_legend", &self.has_legend)
            .field("apart", &self.apart)
            .finish_non_exhaustive()
    }
}

/// Ce que l'on peut faire d'un avis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Remedy {
    /// Imprimer en A3.
    Larger,
    /// Ne pas imprimer la page de ce rang.
    Leave(usize),
}

/// Ce qu'il faut savoir avant d'imprimer. Un seul à la fois, le plus gênant.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    /// La phrase.
    pub text: String,
    /// Vrai s'il faut s'y arrêter.
    pub warns: bool,
    /// Ce que l'on peut y faire.
    pub remedy: Option<Remedy>,
    /// La feuille dont il parle, à partir de 0.
    pub sheet: usize,
}

/// Les feuilles prêtes, telles qu'elles sortiront. Par défaut, aucune.
#[derive(Default)]
pub struct Album {
    sheets: Vec<Sheet>,
    /// Le dernier dessin lu : tourner la fenêtre ou changer de place ne le relit pas.
    last: Mutex<Option<(usize, Arc<Ink>)>>,
    /// Ce qu'il faut en savoir.
    pub notice: Option<Notice>,
}

impl Album {
    /// Combien de feuilles.
    pub fn count(&self) -> usize {
        self.sheets.len()
    }

    /// Cette feuille, à la taille de l'aperçu. La dernière si elle n'existe plus.
    ///
    /// # Errors
    /// Voir [`Unmade`].
    pub fn shot(&self, rank: usize, sight: Sight, stops: &dyn Fn() -> bool) -> Result<Shot, Unmade> {
        let rank = rank.min(self.sheets.len().saturating_sub(1));
        let sheet = self.sheets.get(rank).ok_or(Unmade::Empty)?;
        let known = self.last.lock().unwrap_or_else(PoisonError::into_inner).clone();
        let ink = match known.filter(|(own, _)| *own == rank) {
            Some((_, ink)) => ink,
            None => {
                let ink = Arc::new(sheet.ink(stops).map_err(failed)?);
                *self.last.lock().unwrap_or_else(PoisonError::into_inner) = Some((rank, Arc::clone(&ink)));
                ink
            }
        };
        going(stops)?;
        let (width, height) = sheet.size();
        let fit = (sight.room.0 / width).min(sight.room.1 / height).min(1.0);
        let caps = [
            f64::from(sight.side) / width.max(height),
            (MOST / (width * height)).sqrt(),
        ];
        let shown = caps.into_iter().fold(fit * sight.density, f64::min);
        Ok(Shot {
            pixels: ink.pixels(shown, stops).map_err(failed)?,
            plan: (width.round() as u32, height.round() as u32),
            ground: Some(Theme::Light),
        })
    }
}

/// Une page du schéma : son nom, et combien d'équipements elle montre.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageLine {
    /// Son nom.
    pub name: String,
    /// Ses équipements.
    pub devices: usize,
}

/// Les pages du schéma, pour choisir celles que l'on imprime.
pub fn pages(subject: &Subject) -> Vec<PageLine> {
    let whole = subject.saving.document();
    let mut devices = vec![0; whole.page_count()];
    for device in whole.devices() {
        for page in whole.pages_of(device) {
            if let Some(own) = devices.get_mut(page) {
                *own += 1;
            }
        }
    }
    let lines = devices.into_iter().enumerate();
    lines
        .map(|(page, devices)| PageLine {
            name: kyf_edit::page_name(whole, page),
            devices,
        })
        .collect()
}

/// Les feuilles écrites, et ce que l'on en dit.
pub(super) struct Printed {
    pub bytes: Vec<u8>,
    pub album: Album,
    pub told: Told,
    /// Ce que le cartouche et la légende laissent lire, avec le reste.
    pub stays: String,
}

/// Un plan prêt à poser sur sa feuille.
struct Plan {
    page: usize,
    session: Session,
    legend: Legend,
    /// Pour chaque élément de sa scène, s'il pâlit : le VLAN suivi n'y passe pas.
    pale: Vec<bool>,
}

impl Plan {
    /// Le VLAN suivi, si un câble où il ne passe pas est pâle.
    fn elsewhere(&self) -> Option<VlanId> {
        let items = self.session.scene().items.iter().zip(&self.pale);
        let is_cable = |shape: &Shape| matches!(shape, Shape::Path { .. });
        self.session.followed().filter(|_| {
            items
                .clone()
                .any(|(item, is_pale)| *is_pale && is_cable(&item.shape))
        })
    }
}

/// Imprime. `document` : le schéma entier, déjà masqué ; `whole`, le même avant le masque, ne sert qu'à dire ce qui reste lisible. Ni
/// l'un ni l'autre n'a plus ce qui n'est que sur une page laissée.
pub(super) fn print(
    saving: &Saving,
    (whole, document): (&Arc<Document>, &Arc<Document>),
    wish: &Wish,
    (mask, probe): (&mut Mask, &mut Mask),
    stops: &dyn Fn() -> bool,
) -> Result<Printed, Unmade> {
    let asked = &wish.sheets;
    let chosen = (0..whole.page_count()).filter(|page| !asked.apart.contains(page));
    let mut told = Told::without(asked.apart.clone());
    // Ce que le cartouche et la légende écrivent, tel que c'était.
    let mut written = BTreeSet::new();
    let mut plans = Vec::new();
    for page in chosen {
        going(stops)?;
        let (own, before) = (document.on_page(page), whole.on_page(page));
        // Chaque page garde le dessin qu'elle a à l'écran, ou celui de son fichier.
        let memory = saving.drawing(page);
        let legend = Legend::of(&own);
        let session = redrawn((&own, document), &memory, wish.following, saving);
        let legend = legend.relating(&session);
        let legend = match session.following() {
            Some(own) => legend.following(own),
            None => legend,
        };
        told.add(((whole, &before), &session, &memory), wish, (mask, probe), stops)?;
        if asked.has_block {
            written.insert(kyf_edit::page_name(whole, page));
        }
        if asked.has_legend {
            let vlans = Legend::of(&before).vlans.into_iter();
            // Seul le VLAN suivi y est écrit.
            let passing = session
                .followed()
                .and_then(|vlan| Passing::of(whole, &before, vlan));
            match passing {
                Some(own) => written.extend(own.vlan.name.filter(|_| !legend.vlans.is_empty())),
                None => written.extend(vlans.filter_map(|vlan| vlan.name)),
            }
        }
        let pale = session.plan().pale();
        plans.push(Plan {
            page,
            session,
            legend,
            pale,
        });
    }
    let is_bare = |plan: &Plan| plan.session.scene().items.is_empty();
    // Une seule page, et rien dessus : ce n'est pas une feuille, c'est un oubli.
    if plans.is_empty() || whole.page_count() == 1 && plans.iter().all(is_bare) {
        return Err(Unmade::Empty);
    }

    let has_block = asked.has_block;
    if has_block {
        written.extend([&asked.title, &asked.author, &asked.date].map(|text| text.trim().to_owned()));
    }
    for text in &written {
        mask.text(text);
        told.others += usize::from(probe.has_address(text));
    }
    // Déjà relevés : les remplacer ne les compte pas deux fois.
    let mut quiet = Mask::new(whole, wish.hidden);
    let block = has_block.then(|| Block {
        title: quiet.text(asked.title.trim()),
        author: quiet.text(asked.author.trim()),
        date: quiet.text(asked.date.trim()),
        ..Block::default()
    });
    // Ce qui déborde se dessine d'abord : sa place se sait, et « 1 / 5 » compte toutes les feuilles.
    let scenes: Vec<_> = plans.iter().map(|plan| plan.session.pictured()).collect();
    let pictures: Vec<Option<Picture<'_>>> = plans
        .iter()
        .zip(&scenes)
        .map(|(plan, scene)| {
            let picture = Picture::new(scene, Theme::Light, Ground::Nothing)?;
            Some(picture.paling(&plan.pale))
        })
        .collect();
    let blanks: Vec<Blank> = pictures
        .iter()
        .map(|picture| Blank::of(asked.paper, picture.as_ref()))
        .collect();
    let legends: Vec<Vec<Vec<Entry>>> = plans
        .iter()
        .map(|plan| entries(&plan.legend, plan.elsewhere()))
        .collect();
    let (mut long, mut elsewhere) = (Union::default(), None);
    if asked.has_legend {
        for ((plan, blank), legend) in plans.iter().zip(&blanks).zip(&legends) {
            if !blank.holds(legend, has_block) {
                long.add(&plan.legend);
                elsewhere = elsewhere.or(plan.elsewhere());
            }
        }
    }
    let long = entries(&long.legend(), elsewhere);
    let lines = long.iter().map(Vec::len).sum::<usize>();
    let last = Sheet::legends(asked.paper, &long, has_block);
    let count = plans.len() + last.len();
    let filled = |rank: usize, page: String| {
        block.clone().map(|block| Block {
            rank: format!("{} / {count}", rank + 1),
            page,
            ..block
        })
    };

    let mut sheets = Vec::with_capacity(count);
    for (rank, ((plan, picture), (blank, legend))) in plans
        .iter()
        .zip(&pictures)
        .zip(blanks.iter().zip(&legends))
        .enumerate()
    {
        going(stops)?;
        let block = filled(rank, quiet.text(&kyf_edit::page_name(whole, plan.page)));
        let legend = asked.has_legend.then_some(&**legend);
        sheets.push(Sheet::plan(*blank, picture.as_ref(), block.as_ref(), legend));
    }
    for (rank, own) in last.iter().enumerate() {
        let block = filled(plans.len() + rank, legend::NAME.to_owned());
        sheets.push(Sheet::legend(asked.paper, own, block.as_ref()));
    }

    let about = block.as_ref().map_or_else(About::default, |block| About {
        title: &block.title,
        author: &block.author,
    });
    let bytes = kyf_render::pdf(&sheets, about, stops).map_err(failed)?;
    if asked.has_legend {
        let mut vlans = plans.iter().flat_map(|plan| &plan.legend.vlans).peekable();
        told.has_numbers |= vlans.peek().is_some();
        if vlans.any(|vlan| vlan.name.is_some()) {
            told.places.insert(Place::VlanName);
        }
    }
    let name = |plan: &Plan| kyf_edit::page_name(whole, plan.page);
    let tiny: Vec<usize> = (0..plans.len())
        .filter(|rank| sheets[*rank].name_size().is_some_and(|size| size < READABLE))
        .filter(|rank| !plans[*rank].session.document().devices().is_empty())
        .collect();
    let is_alone = whole.page_count() == 1;
    let notice = if let Some(first) = tiny.first() {
        let page = (tiny.len() == 1 && !is_alone).then(|| name(&plans[*first]));
        let is_small = asked.paper == Paper::A4;
        Some(Notice {
            text: texts::tiny(page.as_deref(), if is_alone { 1 } else { tiny.len() }, is_small),
            warns: true,
            remedy: is_small.then_some(Remedy::Larger),
            sheet: *first,
        })
    } else if let Some(rank) = plans.iter().position(is_bare) {
        Some(Notice {
            text: texts::bare(&name(&plans[rank])),
            warns: true,
            remedy: (plans.len() > 1).then_some(Remedy::Leave(plans[rank].page)),
            sheet: rank,
        })
    } else {
        (!last.is_empty()).then(|| Notice {
            text: texts::long_legend(lines, last.len()),
            warns: false,
            remedy: None,
            sheet: plans.len(),
        })
    };
    let has_pages = whole.pages().iter().any(|page| !page.name.trim().is_empty());
    let said = block.as_ref().map_or([false; 3], |block| {
        [has_pages, !block.title.is_empty(), !block.author.is_empty()]
    });
    let stays = texts::stays_printed(said, &told);
    Ok(Printed {
        bytes,
        album: Album {
            sheets,
            last: Mutex::new(None),
            notice,
        },
        told,
        stays,
    })
}

/// Les lignes d'une légende : les supports, les VLAN, les lettres de leurs étiquettes, les statuts, puis les relations.
/// `elsewhere` : le VLAN suivi, si des câbles où il ne passe pas sont pâles.
fn entries(legend: &Legend, elsewhere: Option<VlanId>) -> Vec<Vec<Entry>> {
    let pale = elsewhere.map(|vlan| Entry {
        mark: Mark::Pale(medium_stroke(legend.media.first().copied())),
        text: legend::elsewhere(vlan),
    });
    let media = legend.media.iter().map(|medium| Entry {
        mark: Mark::Cable(medium_stroke(Some(*medium))),
        text: legend::medium(*medium),
    });
    let vlans = legend.vlans.iter().map(|vlan| Entry {
        mark: Mark::Label(vlan.sign(), vlan.tint),
        text: vlan.line(),
    });
    let letters = legend::LETTERS.iter().zip(legend.letters);
    let letters = letters.filter(|(_, has)| *has).map(|((letter, text), _)| Entry {
        mark: Mark::Letter((*letter).to_owned()),
        text: (*text).to_owned(),
    });
    let statuses = legend.statuses.iter().filter_map(|status| {
        sign(*status).map(|sign| Entry {
            mark: Mark::Status(sign),
            text: details::status_name(*status).to_owned(),
        })
    });
    let relations = [false, true]
        .into_iter()
        .zip(legend::RELATIONS)
        .zip(legend.relations);
    let relations = relations
        .filter(|(_, has)| *has)
        .map(|((is_mutual, text), _)| Entry {
            mark: Mark::Relation(is_mutual),
            text: text.to_owned(),
        });
    let all = [
        media.chain(pale).collect::<Vec<_>>(),
        vlans.collect(),
        letters.collect(),
        statuses.collect(),
        relations.collect(),
    ];
    all.into_iter().filter(|sort| !sort.is_empty()).collect()
}

/// Les légendes de plusieurs feuilles, réunies : une ligne n'y est qu'une fois.
#[derive(Default)]
struct Union {
    media: Vec<Medium>,
    vlans: BTreeMap<u16, Carried>,
    letters: [bool; 2],
    statuses: Vec<Status>,
    relations: [bool; 2],
}

impl Union {
    fn add(&mut self, legend: &Legend) {
        for medium in &legend.media {
            if !self.media.contains(medium) {
                self.media.push(*medium);
            }
        }
        for vlan in &legend.vlans {
            let own = self
                .vlans
                .entry(vlan.number.number())
                .or_insert_with(|| vlan.clone());
            own.is_untagged |= vlan.is_untagged;
            own.tint = own.tint.or(vlan.tint);
        }
        for status in &legend.statuses {
            if !self.statuses.contains(status) {
                self.statuses.push(*status);
            }
        }
        for (own, has) in self.relations.iter_mut().zip(legend.relations) {
            *own |= has;
        }
        for (own, has) in self.letters.iter_mut().zip(legend.letters) {
            *own |= has;
        }
    }

    fn legend(self) -> Legend {
        // Dans l'ordre du choix, quelle que soit la page où chacun se voit d'abord.
        let all = details::STATUSES.iter().map(|(status, _)| *status);
        let statuses = all.filter(|status| self.statuses.contains(status)).collect();
        Legend {
            media: self.media,
            vlans: self.vlans.into_values().collect(),
            letters: self.letters,
            statuses,
            relations: self.relations,
        }
    }
}

/// Une feuille qui se dessine pour l'aperçu, sur son fil. L'abandonner l'arrête.
pub struct Turning {
    /// Son rang.
    pub rank: usize,
    stops: Arc<AtomicBool>,
    answer: Receiver<Result<Shot, Unmade>>,
}

impl Turning {
    /// Commence. `wake` est appelé à la fin.
    pub fn start(album: Arc<Album>, rank: usize, sight: Sight, wake: impl Fn() + Send + 'static) -> Self {
        Self::run(rank, wake, move |stops| album.shot(rank, sight, stops))
    }

    /// Dessine sur son fil. S'il tombe, la réponse le dit, et la fenêtre se réveille quand même.
    fn run(
        rank: usize,
        wake: impl Fn() + Send + 'static,
        draw: impl FnOnce(&dyn Fn() -> bool) -> Result<Shot, Unmade> + Send + 'static,
    ) -> Self {
        let (sender, answer) = channel();
        let stops = Arc::new(AtomicBool::new(false));
        let own = Arc::clone(&stops);
        // Sans fil, la réponse est abandonnée avec lui.
        let _ = std::thread::Builder::new()
            .name("feuilleter".to_owned())
            .spawn(move || {
                let stops = || own.load(Ordering::Relaxed);
                let shot = catch_unwind(AssertUnwindSafe(|| draw(&stops)));
                let _ = sender.send(shot.unwrap_or(Err(Unmade::Crash)));
                wake();
            });
        Self { rank, stops, answer }
    }

    /// Ce qu'il a donné, une fois fini.
    pub fn answer(&self) -> Option<Result<Shot, Unmade>> {
        match self.answer.try_recv() {
            Ok(answer) => Some(answer),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err(Unmade::Crash)),
        }
    }
}

impl Drop for Turning {
    fn drop(&mut self) {
        self.stops.store(true, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests;
