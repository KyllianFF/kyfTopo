//! Du schéma ouvert à son fichier, et retour.
//!
//! - [`open`] et [`Saving`] : d'un schéma aux octets d'un fichier `.kyftopo`, et retour.
//! - [`Keeping`] : quand écrire, et ce qu'on peut en dire. Aucun disque, aucune horloge : l'heure lui est donnée.
//! - [`FileDesk`] et [`RecoveryDesk`] : ce qui se fait sur le disque, une demande à la fois.
//! - [`Disks`] : ces deux-là, chacun sur son fil. La fenêtre leur envoie des demandes et relève des réponses.
//!
//! La fenêtre ne parle qu'à [`crate::tabs::Tabs`] et à [`Disks`].

mod desk;
mod foreign;
mod jobs;
mod keeping;
mod line;
mod note;

pub use desk::{FileDesk, RecoveryDesk};
pub use foreign::Foreign;
pub use jobs::*;
pub(crate) use keeping::{Effect, Said};
pub use keeping::{Keeping, Leaving, State, Trouble};
pub use line::{Disks, Folders};
pub use note::Note;

use crate::plan::Version;
use crate::session::Session;
pub use kyf_format::{Access, FormatError, Newer};
use kyf_format::{Kept, Route, RouteShape, Routes};
use kyf_layout::Hints;
use kyf_model::Document;
use std::sync::Arc;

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
    let opened = kyf_format::read(bytes)?;
    let hints = Hints::from_routes(&opened.document, |id| opened.routes.get(id).map(drawn));
    Ok(Opened {
        session: Session::reopened(opened.document, &hints, opened.kept, opened.access),
        recovery: opened.recovery,
    })
}

/// Un schéma à enregistrer, tel qu'il est maintenant. Ne copie rien, et ne change plus : peut partir vers un autre fil.
#[derive(Clone)]
pub struct Saving {
    pub(crate) version: Version,
    pub(crate) document: Arc<Document>,
    pub(crate) kept: Arc<Kept>,
    pub(crate) memory: Arc<Hints>,
}

impl Saving {
    /// Le schéma.
    pub fn document(&self) -> &Arc<Document> {
        &self.document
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
        if kyf_format::read(&bytes)?.document != *self.document {
            return Err(FormatError::NotWritten);
        }
        Ok(bytes)
    }

    /// L'état du document qui s'enregistre.
    pub fn version(&self) -> Version {
        self.version
    }

    /// Le fichier. Le même `Saving` donne toujours les mêmes octets, sur tous les fils. Deux `Saving` d'une même version peuvent en
    /// donner d'autres : le plan arrivé entre les deux a pu choisir d'autres routes. Une version ne part donc qu'une fois figée, la
    /// même pour son fichier et pour sa copie de reprise.
    ///
    /// `recovery` : la note d'une copie de reprise ; `None` pour un fichier ordinaire.
    ///
    /// # Errors
    /// Un schéma ouvert en lecture seule. Le reste serait un défaut du programme.
    pub fn bytes(&self, recovery: Option<&[u8]>) -> Result<Vec<u8>, FormatError> {
        let routes = self.memory.routes(&self.document);
        let routes: Routes = routes.map(|(id, route)| (id.clone(), written(&route))).collect();
        kyf_format::write(&self.document, &self.kept, &routes, recovery)
    }
}

/// La route du dessin.
fn drawn(route: &Route) -> kyf_layout::Route {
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
fn written(route: &kyf_layout::Route) -> Route {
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
