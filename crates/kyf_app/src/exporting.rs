//! Exporter le schéma : le masquer, l'écrire dans un autre format hors du fil de la fenêtre, puis le poser sur le disque.
//!
//! Rien ici ne touche le schéma ouvert, son fichier ni l'historique : tout part d'une copie. Les valeurs masquées sont remplacées avant
//! d'écrire, voir [`mask`]. Les phrases sont dans [`texts`].

pub mod mask;
pub mod texts;

use crate::files::{self, Folders, Saving, Version};
use crate::session::Session;
use kyf_exchange::to_drawio::{self, Options, WriteError};
use kyf_exchange::to_visio;
use kyf_format::{Access, FormatError, Kept};
use kyf_model::ModelError;
use kyf_storage::{Cause, Disk, OpenFile, SystemDisk, Versions, Work, safe_stem};
pub use kyf_storage::{Secrecy, StorageError};
use mask::{Hidden, Left, Mask, Renamed};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

/// Dans quoi l'on exporte.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Format {
    /// Le nôtre.
    Kyftopo,
    /// draw.io.
    DrawIo,
    /// Visio, encore à l'essai.
    Visio,
}

impl Format {
    /// Tous, dans l'ordre de la fenêtre.
    pub const ALL: [Self; 3] = [Self::Kyftopo, Self::DrawIo, Self::Visio];

    /// La fin du nom, sans son point.
    pub fn extension(self) -> &'static str {
        match self {
            Self::Kyftopo => files::EXTENSION,
            Self::DrawIo => "drawio",
            Self::Visio => "vsdx",
        }
    }

    /// Ce chemin, avec l'extension de ce format. Vrai si elle manquait : Windows a donc parlé d'un autre fichier.
    pub fn complete(self, path: &Path) -> (PathBuf, bool) {
        let end = path.extension();
        if end.is_some_and(|end| end.eq_ignore_ascii_case(self.extension())) {
            return (path.to_owned(), false);
        }
        let mut name = path.as_os_str().to_owned();
        name.push(".");
        name.push(self.extension());
        (name.into(), true)
    }
}

/// Ce que l'on demande.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wish {
    /// Le format.
    pub format: Format,
    /// Ce qui ne doit pas sortir.
    pub hidden: Hidden,
}

/// Ce que l'on exporte, tel qu'il est maintenant.
#[derive(Clone)]
pub struct Subject {
    /// Le schéma.
    pub saving: Saving,
    /// Le nom de son onglet.
    pub name: String,
}

/// Pourquoi un schéma ne s'exporte pas.
#[derive(Clone, Debug)]
pub enum Unmade {
    /// Dans un dessin.
    Write(WriteError),
    /// Dans notre format.
    Format(Arc<FormatError>),
    /// Une fois masqué.
    Model(ModelError),
    /// Le programme a échoué, sans gêner le schéma.
    Crash,
}

/// Un export prêt, que l'on peut encore changer.
pub struct Made {
    /// Ce qui était demandé.
    pub wish: Wish,
    /// Le schéma tel qu'il sortira.
    pub session: Session,
    /// Le fichier.
    pub bytes: Arc<[u8]>,
    /// Le nom à proposer, valeurs masquées remplacées, sans extension.
    pub name: String,
    /// Combien d'adresses le fichier montre, ou montrerait sans masque.
    pub addresses: usize,
    /// Combien de noms d'équipement.
    pub names: usize,
    /// Ce qui change dans ce format, en phrases.
    pub changes: Vec<String>,
    /// Les noms masqués qui se lisent encore.
    pub left: Vec<Left>,
}

/// Un export en préparation, sur son fil.
pub struct Making {
    wish: Wish,
    answer: Receiver<Result<Made, Unmade>>,
}

impl Making {
    /// Commence. `wake` est appelé à la fin.
    pub fn start(subject: Subject, wish: Wish, wake: impl Fn() + Send + 'static) -> Self {
        let (sender, answer) = channel();
        // Sans fil, la réponse est abandonnée avec lui : voir [`Self::answer`].
        let _ = std::thread::Builder::new()
            .name("exporter".to_owned())
            .spawn(move || {
                let made = catch_unwind(AssertUnwindSafe(|| make(&subject, wish)));
                // Personne n'écoute plus si l'on a changé d'avis.
                let _ = sender.send(made.unwrap_or(Err(Unmade::Crash)));
                wake();
            });
        Self { wish, answer }
    }

    /// Ce qui est demandé.
    pub fn wish(&self) -> Wish {
        self.wish
    }

    /// Ce qu'il a donné, une fois fini.
    pub fn answer(&self) -> Option<Result<Made, Unmade>> {
        match self.answer.try_recv() {
            Ok(answer) => Some(answer),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err(Unmade::Crash)),
        }
    }
}

/// Prépare un export. Prend du temps : à appeler hors du fil de la fenêtre.
///
/// # Errors
/// Voir [`Unmade`].
pub fn make(subject: &Subject, wish: Wish) -> Result<Made, Unmade> {
    let saving = &subject.saving;
    let original = saving.document();
    let mut mask = Mask::new(original, wish.hidden);
    let document = mask.document(original).map_err(Unmade::Model)?;
    let mut left = mask.left();
    let name = safe_stem(&mask.text(&subject.name));
    let ports = original.devices().iter().flat_map(|device| &device.interfaces);
    let own = |address: &Option<String>| address.as_deref().is_some_and(|text| !text.trim().is_empty());
    let mut names = original.devices().len();
    let mut addresses = original
        .devices()
        .iter()
        .filter(|device| own(&device.address))
        .count();
    let (bytes, changes) = match wish.format {
        Format::Kyftopo => {
            addresses +=
                ports.filter(|port| own(&port.address)).count() + mask::loose_addresses(original, true);
            let bytes = if wish.hidden.any() {
                masked(saving, &document)?
            } else {
                saving.copied().map_err(unmade)?
            };
            let has_more = *saving.kept != Kept::default();
            (bytes, texts::kept(wish.hidden.any(), has_more))
        }
        Format::DrawIo | Format::Visio => {
            let layout = kyf_layout::layout_after(&document, &saving.memory);
            // Tout est déjà masqué : ce qui écrit n'a plus rien à cacher, et rien à laisser passer.
            let options = Options::default();
            let (bytes, report) = if wish.format == Format::DrawIo {
                let export = to_drawio::write(&document, &layout, &options).map_err(Unmade::Write)?;
                (export.text.into_bytes(), export.report)
            } else {
                let export = to_visio::write(&document, &layout, &options).map_err(Unmade::Write)?;
                (export.bytes, export.report)
            };
            addresses = report.shown.addresses + mask::loose_addresses(original, false);
            names = report.shown.devices;
            (bytes, texts::changes(&report))
        }
    };
    left.sort_by_key(|one| std::cmp::Reverse(one.count));
    let session = Session::reopened(document, &saving.memory, Kept::default(), Access::Write);
    Ok(Made {
        wish,
        session,
        bytes: bytes.into(),
        name,
        addresses,
        names,
        changes,
        left,
    })
}

fn unmade(error: FormatError) -> Unmade {
    Unmade::Format(Arc::new(error))
}

/// Un fichier de kyfTopo sans les valeurs masquées. Il part du schéma masqué seul : ni les octets du fichier d'avant, ni ce que cette
/// version n'y connaît pas, n'y entrent.
fn masked(saving: &Saving, document: &kyf_model::Document) -> Result<Vec<u8>, Unmade> {
    let renamed = Renamed::new(document).map_err(Unmade::Model)?;
    let document = &renamed.document;
    let routes = saving.drawn_routes().into_iter();
    let routes = routes
        .filter_map(|(id, route)| Some((renamed.links.get(&id)?.clone(), route)))
        .collect();
    let bytes = kyf_format::write(document, &Kept::default(), &routes, None).map_err(unmade)?;
    if kyf_format::read(&bytes).map_err(unmade)?.document != *document {
        return Err(unmade(FormatError::NotWritten));
    }
    Ok(bytes)
}

/// Un fichier à poser.
#[derive(Clone)]
pub struct Order {
    /// Où, extension comprise.
    pub path: PathBuf,
    /// Son contenu.
    pub bytes: Arc<[u8]>,
    /// Le schéma qu'il raconte.
    pub version: Version,
    /// Les fichiers des schémas ouverts.
    pub open: Vec<PathBuf>,
    /// Les dessins d'où viennent des schémas.
    pub imported: Vec<PathBuf>,
    /// L'utilisateur accepte de remplacer ce qui porte ce nom.
    pub replaces: bool,
    /// Si le système chiffre le schéma.
    pub secrecy: Secrecy,
    /// L'utilisateur accepte que le fichier ne soit pas chiffré.
    pub in_clear: bool,
}

/// Pourquoi rien n'est écrit.
#[derive(Clone, Debug)]
pub enum Unwritten {
    /// C'est le fichier d'un schéma ouvert.
    Open,
    /// C'est le dessin d'où vient un schéma.
    Imported,
    /// Un fichier porte ce nom, et personne n'a dit de le remplacer.
    Exists,
    /// Le schéma est chiffré, et ce fichier ne le serait pas.
    Unprotected,
    /// Le disque refuse.
    Storage(StorageError),
    /// Le programme a échoué.
    Crash,
}

impl From<StorageError> for Unwritten {
    fn from(error: StorageError) -> Self {
        match error.cause {
            Cause::Exists => Self::Exists,
            Cause::Exposed => Self::Unprotected,
            _ => Self::Storage(error),
        }
    }
}

/// Ce qui pose un fichier. Appelé hors du fil de la fenêtre.
pub type Writer = Arc<dyn Fn(&Order) -> Result<(), Unwritten> + Send + Sync>;

/// Le disque de ce poste. Un fichier remplacé va d'abord dans les versions de `folders` ; sans elles, rien ne se remplace.
pub fn writer(folders: Option<Folders>) -> Writer {
    let versions = folders.map(|folders| Versions::new(folders.versions));
    Arc::new(move |order| write(&SystemDisk, versions.as_ref(), order))
}

/// Pose un fichier par le même chemin que les nôtres : écrit à côté, relu, puis mis à sa place.
fn write<D: Disk>(disk: &D, versions: Option<&Versions>, order: &Order) -> Result<(), Unwritten> {
    let path = &order.path;
    if order.open.iter().any(|own| is_same(disk, own, path)) {
        return Err(Unwritten::Open);
    }
    if order.imported.iter().any(|own| is_same(disk, own, path)) {
        return Err(Unwritten::Imported);
    }
    let secrecy = if order.in_clear {
        Secrecy::Ordinary
    } else {
        order.secrecy
    };
    let (work, revision) = (Work::start(), order.version.number());
    let there = match OpenFile::open(disk, path, work) {
        Ok((file, _)) => Some(file),
        Err(error) if matches!(error.cause, Cause::Missing | Cause::Unreachable) => None,
        Err(error) => return Err(Unwritten::Storage(error)),
    };
    let Some(mut file) = there else {
        let made = OpenFile::create(disk, path, &order.bytes, revision, work, secrecy);
        return match made {
            Ok(_) => Ok(()),
            Err(error) if error.cause == Cause::RightsLost && secrecy == Secrecy::Encrypted => {
                Err(Unwritten::Unprotected)
            }
            Err(error) => Err(error.into()),
        };
    };
    let Some(versions) = versions.filter(|_| order.replaces) else {
        return Err(Unwritten::Exists);
    };
    // Un schéma chiffré ne part pas en clair : l'écriture s'y refuse d'elle-même.
    file.protect(order.secrecy, order.in_clear);
    file.save(disk, versions, &order.bytes, revision)?;
    Ok(())
}

/// Vrai si ces deux chemins mènent au même fichier, même par un lien ou un autre nom.
fn is_same<D: Disk>(disk: &D, one: &Path, other: &Path) -> bool {
    let lower = |path: &Path| files::shown_path(path).to_string_lossy().to_lowercase();
    if lower(one) == lower(other) {
        return true;
    }
    // Un nom libre n'est le fichier de personne.
    let Ok(identity) = disk.identity(other) else {
        return false;
    };
    disk.identity(one).is_ok_and(|own| own == identity)
        || disk
            .resolve(one)
            .is_ok_and(|own| disk.resolve(other).is_ok_and(|other| own == other))
}

/// Une écriture en cours, sur son fil. L'abandonner ne l'arrête pas : un fichier ne reste pas à moitié écrit.
pub struct Writing {
    order: Order,
    answer: Receiver<Result<(), Unwritten>>,
}

impl Writing {
    /// Commence. `wake` est appelé à la fin.
    pub fn start(order: Order, writer: Writer, wake: impl Fn() + Send + 'static) -> Self {
        let (sender, answer) = channel();
        let own = order.clone();
        let _ = std::thread::Builder::new()
            .name("écrire".to_owned())
            .spawn(move || {
                let done = catch_unwind(AssertUnwindSafe(|| writer(&own)));
                let _ = sender.send(done.unwrap_or(Err(Unwritten::Crash)));
                wake();
            });
        Self { order, answer }
    }

    /// Ce qui s'écrit.
    pub fn order(&self) -> &Order {
        &self.order
    }

    /// Ce que cela a donné, une fois fini.
    pub fn answer(&self) -> Option<Result<(), Unwritten>> {
        match self.answer.try_recv() {
            Ok(answer) => Some(answer),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err(Unwritten::Crash)),
        }
    }
}

#[cfg(test)]
mod tests;
