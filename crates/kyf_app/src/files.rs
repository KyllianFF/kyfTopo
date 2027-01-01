//! Du schéma ouvert à son fichier, et retour.
//!
//! - [`open`] et [`Saving`] : d'un schéma aux octets d'un fichier `.kyftopo`, et retour.
//! - [`Keeping`] : quand écrire, et ce qu'on peut en dire. Aucun disque, aucune horloge : l'heure lui est donnée.
//! - [`FileDesk`], [`RecoveryDesk`] et [`ShelfDesk`] : ce qui se fait sur le disque, une demande à la fois.
//! - [`Disks`] : ces guichets, chacun sur son fil, un par emplacement. La fenêtre leur envoie des demandes et relève des réponses.
//!
//! La fenêtre ne parle qu'à [`crate::tabs::Tabs`] et à [`Disks`].

mod desk;
mod foreign;
mod jobs;
mod keeping;
mod line;
mod note;
mod recents;
mod registry;
mod removal;
mod shelf;
mod unfinished;

pub use desk::{FileDesk, RecoveryDesk};
pub use foreign::Foreign;
pub use jobs::*;
pub(crate) use keeping::{Effect, Said};
pub use keeping::{Keeping, Leaving, State, Trouble};
pub use line::{Disks, Folders};
pub use note::Note;
pub use registry::Registry;
pub use removal::*;
pub use shelf::*;
pub(crate) use unfinished::Unfinished;

pub use crate::plan::Version;
use crate::plan::routes_after;
use crate::session::{Memory, Session};
pub use kyf_format::{Access, FormatError, Newer, NotYet};
use kyf_format::{Kept, Route, RouteShape, Routes};
use kyf_layout::Hints;
use kyf_model::Document;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, OnceLock};

/// Ce que donne un fichier.
pub struct Opened {
    /// Le schéma, tel qu'on l'avait laissé.
    pub session: Session,
    /// La note de reprise, telle quelle, dans une copie de reprise. Un fichier ordinaire peut en porter une, écrite par n'importe
    /// qui : ne pas suivre ce qu'elle dit.
    pub recovery: Option<Vec<u8>>,
}

/// Ouvre un schéma. Son premier plan se calcule ici : à appeler hors du fil de la fenêtre.
///
/// # Errors
/// Un fichier abîmé, protégé, trop gros ou trop récent.
pub fn open(bytes: &[u8]) -> Result<Opened, FormatError> {
    Ok(shown(bytes, kyf_format::read(bytes)?))
}

/// Ce que montre ce fichier, une fois lu.
pub(crate) fn shown(bytes: &[u8], opened: kyf_format::Opened) -> Opened {
    let opened = crate::relations::only_shown(opened);
    let mut session = Session::from_file(opened.document, opened.routes, opened.kept, opened.access);
    if session.saving().is_locked() {
        session.keep_original(bytes);
    }
    Opened {
        session,
        recovery: opened.recovery,
    }
}

/// Un schéma à enregistrer, tel qu'il est maintenant. Ne copie rien, et ne change plus : peut partir vers un autre fil.
#[derive(Clone)]
pub struct Saving {
    pub(crate) version: Version,
    pub(crate) document: Arc<Document>,
    /// Ce que montre la page que l'on regarde, et son rang.
    pub(crate) sheet: Arc<Document>,
    pub(crate) page: usize,
    pub(crate) kept: Arc<Kept>,
    /// Ce que le dessin d'avant a laissé, sur cette page.
    pub(crate) memory: Arc<Hints>,
    /// Les dessins des autres pages.
    pub(crate) others: Arc<Others>,
    /// Les routes de cette version, sur cette page. Vide tant que son plan n'est pas arrivé : elles se calculent alors en écrivant, les mêmes que les
    /// siennes. Partagées : la copie de reprise et le fichier ne les calculent qu'une fois à eux deux.
    pub(crate) routes: Arc<OnceLock<Arc<Hints>>>,
    /// Les octets de son fichier, si nous ne savons pas les réécrire.
    pub(crate) original: Option<Arc<[u8]>>,
    /// GARDE : ce qu'il a, et que cette version ne modifie pas encore.
    pub(crate) not_yet: Option<NotYet>,
}

/// Les routes des pages que l'on ne regarde pas. Elles se calculent en écrivant, et une fois seulement, comme celles de l'autre.
pub(crate) struct Others {
    pages: Vec<(usize, Memory)>,
    routes: OnceLock<Routes>,
}

impl Others {
    pub fn new(pages: Vec<(usize, Memory)>) -> Self {
        Self {
            pages,
            routes: OnceLock::new(),
        }
    }

    fn routes(&self, document: &Arc<Document>) -> &Routes {
        self.routes.get_or_init(|| {
            let mut routes = Routes::new();
            for (page, memory) in &self.pages {
                memory.write(document, *page, &mut routes);
            }
            routes
        })
    }
}

impl Saving {
    /// Le dessin de cette page : celui de l'écran, ou celui qu'elle avait quand on l'a quittée. Une page encore jamais vue a celui de
    /// son fichier. À appeler hors du fil de la fenêtre.
    pub(crate) fn drawing(&self, page: usize) -> Arc<Hints> {
        if page == self.page {
            return Arc::clone(&self.memory);
        }
        let own = self.others.pages.iter().find(|(rank, _)| *rank == page);
        own.map_or_else(Arc::default, |(_, memory)| memory.hints())
    }

    /// Le schéma.
    pub fn document(&self) -> &Arc<Document> {
        &self.document
    }

    /// Le rang de la page que l'on regardait.
    pub fn page(&self) -> usize {
        self.page
    }

    /// Ce que dit son fichier : le schéma, et ce que cette version n'y connaît pas.
    pub(crate) fn content(&self) -> (Arc<Document>, Arc<Kept>) {
        (Arc::clone(&self.document), Arc::clone(&self.kept))
    }

    /// Vrai si le réécrire perdrait ce que son fichier a de plus récent : il ne peut que se copier à l'octet.
    pub fn is_locked(&self) -> bool {
        self.kept.is_locked()
    }

    /// Le fichier, relu avant d'être rendu : ce qui part sur le disque redonne bien ce schéma.
    ///
    /// # Errors
    /// Comme [`Saving::bytes`].
    pub(crate) fn checked(&self) -> Result<Vec<u8>, FormatError> {
        let bytes = self.bytes(None)?;
        if kyf_format::read(&bytes)?.document != *self.document.explicit() {
            return Err(FormatError::NotWritten);
        }
        Ok(bytes)
    }

    /// Les octets d'une copie. Un schéma que nous ne savons pas réécrire se copie tel qu'il a été lu, sans retourner à son fichier :
    /// l'emplacement d'où il vient ne répond peut-être plus.
    pub(crate) fn copied(&self) -> Result<Vec<u8>, FormatError> {
        match &self.original {
            Some(original) if self.is_locked() => Ok(original.to_vec()),
            _ => self.checked(),
        }
    }

    /// De quoi le dessiner plus tard : une copie, sans la relire.
    pub(crate) fn picture(&self) -> Result<Vec<u8>, FormatError> {
        match &self.original {
            Some(original) if self.is_locked() => Ok(original.to_vec()),
            _ => self.bytes(None),
        }
    }

    /// L'état du document qui s'enregistre.
    pub fn version(&self) -> Version {
        self.version
    }

    /// Le fichier. Une version donne toujours les mêmes octets, sur tous les fils, que son plan soit arrivé ou non : ses routes ne
    /// dépendent que de son document et du dessin d'avant. À appeler hors du fil de la fenêtre.
    ///
    /// `recovery` : la note d'une copie de reprise ; `None` pour un fichier ordinaire.
    ///
    /// # Errors
    /// Un schéma ouvert en lecture seule. Le reste serait un défaut du programme.
    pub fn bytes(&self, recovery: Option<&[u8]>) -> Result<Vec<u8>, FormatError> {
        kyf_format::write(&self.document, &self.kept, &self.drawn_routes(), recovery)
    }

    /// Les routes de cette version, telles qu'elles s'écrivent.
    pub(crate) fn drawn_routes(&self) -> Routes {
        let drawn = self.routes.get_or_init(|| self.draw());
        let mut routes = self.others.routes(&self.document).clone();
        for (id, route) in drawn.routes(&self.sheet) {
            routes.set(self.page, id.clone(), written(&route));
        }
        routes
    }

    /// Les routes que montrera le plan de cette version. S'il échoue, celles d'avant : le schéma compte plus que son dessin.
    fn draw(&self) -> Arc<Hints> {
        let drawn = catch_unwind(AssertUnwindSafe(|| routes_after(&self.sheet, &self.memory)));
        drawn.map_or_else(|_| Arc::clone(&self.memory), Arc::new)
    }
}

/// La route du dessin.
pub(crate) fn drawn(route: &Route) -> kyf_layout::Route {
    use kyf_layout::RouteShape as Shape;
    kyf_layout::Route {
        shape: match route.shape {
            RouteShape::VerticalZ => Shape::VerticalZ,
            RouteShape::HorizontalZ => Shape::HorizontalZ,
            RouteShape::VerticalL => Shape::VerticalL,
            RouteShape::HorizontalL => Shape::HorizontalL,
        },
        start: route.start,
        end: route.end,
        middle: route.middle,
        landing: route.landing,
    }
}

/// La route du fichier.
pub(crate) fn written(route: &kyf_layout::Route) -> Route {
    use kyf_layout::RouteShape as Shape;
    Route {
        shape: match route.shape {
            Shape::VerticalZ => RouteShape::VerticalZ,
            Shape::HorizontalZ => RouteShape::HorizontalZ,
            Shape::VerticalL => RouteShape::VerticalL,
            Shape::HorizontalL => RouteShape::HorizontalL,
        },
        start: route.start,
        end: route.end,
        middle: route.middle,
        landing: route.landing,
    }
}
