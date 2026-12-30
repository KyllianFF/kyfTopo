//! Un fichier ouvert : le remplacer sans rien perdre, et savoir s'il a changé ailleurs.

use crate::write::{Patience, Temporary, arrived, verify};
use crate::{Cause, Disk, Fault, Fingerprint, Kept, Look, Reason, Step, StorageError, Versions, tidy};
use std::path::{Path, PathBuf};

/// Un fichier que l'on a lu ou créé, avec l'empreinte de ce qu'il doit contenir. Il n'est jamais verrouillé : un autre programme
/// peut le lire, et une synchronisation l'envoyer.
#[derive(Clone, Debug)]
pub struct OpenFile {
    /// Le chemin demandé. C'est peut-être un lien : la cible est cherchée à chaque écriture.
    path: PathBuf,
    /// Le vrai fichier, la dernière fois qu'on l'a trouvé.
    target: PathBuf,
    known: Fingerprint,
    /// Ce qu'un remplacement resté sans réponse a peut-être écrit. Le retrouver n'est pas un changement venu d'ailleurs.
    doubt: Option<Fingerprint>,
    /// Pourquoi garder ce que contient le fichier avant de le remplacer.
    due: Option<Reason>,
    opened: Option<Kept>,
    set_aside: Option<Kept>,
    /// Sa taille et sa date, quand il contenait `known`. Elles n'évitent que les relectures de fond.
    seen: Option<Look>,
    tidied: bool,
}

/// Un enregistrement réussi : écrit, vidé sur le disque et relu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Saved {
    pub(crate) revision: u64,
    fingerprint: Fingerprint,
}

impl Saved {
    /// Le numéro donné à l'écriture.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// L'empreinte du fichier.
    pub fn fingerprint(&self) -> Fingerprint {
        self.fingerprint
    }
}

/// Ce qu'est devenu le fichier depuis la dernière fois.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outside {
    /// Le même contenu, même réécrit.
    Same,
    /// Un autre contenu, avec son empreinte.
    Changed(Fingerprint),
    /// Il n'est plus là.
    Missing,
}

impl OpenFile {
    /// Ouvre un fichier et rend son contenu. Le chemin doit être entier.
    ///
    /// # Errors
    /// Il est absent, tenu, interdit ou trop grand.
    pub fn open<D: Disk>(disk: &D, path: &Path) -> Result<(Self, Vec<u8>), StorageError> {
        let mut patience = Patience::without_absence();
        let target = patience.insist(disk, Step::Locate, || disk.resolve(path))?;
        // La date d'abord : si le fichier change ensuite, elle ne sera plus la même.
        let seen = disk.look(&target).ok();
        let (bytes, _guard) = patience.insist(disk, Step::Read, || disk.read(&target))?;
        let file = Self {
            path: path.to_owned(),
            target,
            known: Fingerprint::of(&bytes),
            doubt: None,
            due: Some(Reason::Opened),
            opened: None,
            set_aside: None,
            seen,
            tidied: false,
        };
        Ok((file, bytes))
    }

    /// Crée un fichier, seulement si personne ne porte ce nom.
    ///
    /// # Errors
    /// [`Cause::Exists`] : le fichier trouvé là est intact. Pour le remplacer, il faut l'ouvrir, donc connaître son contenu.
    pub fn create<D: Disk>(
        disk: &D,
        path: &Path,
        bytes: &[u8],
        revision: u64,
    ) -> Result<(Self, Saved), StorageError> {
        let mut patience = Patience::without_absence();
        let (Some(folder), Some(name)) = (path.parent(), path.file_name()) else {
            return Err(Fault::new(Cause::Refused).at(Step::Locate));
        };
        let folder = patience
            .insist(disk, Step::Locate, || disk.resolve(folder))
            .map_err(|mut error| {
                // C'est le dossier qui manque.
                if error.cause == Cause::Missing {
                    error.cause = Cause::Unreachable;
                }
                error
            })?;
        let target = folder.join(name);
        let fingerprint = Fingerprint::of(bytes);
        let temporary = Temporary::write(disk, &folder, bytes, None, &mut patience)?;
        match patience.insist(disk, Step::Replace, || disk.place(&temporary.path, &target)) {
            Ok(()) => temporary.placed(),
            // Au second essai, le nom est pris : par le nôtre, arrivé sans que le disque l'ait dit.
            Err(error) if error.cause == Cause::Exists && arrived(disk, &target, bytes) => {}
            Err(error) => return Err(error),
        }
        let seen = disk.look(&target).ok();
        verify(disk, &target, fingerprint, &mut patience)?;
        let file = Self {
            path: path.to_owned(),
            target,
            known: fingerprint,
            doubt: None,
            due: None,
            opened: None,
            set_aside: None,
            seen,
            tidied: false,
        };
        let saved = Saved {
            revision,
            fingerprint,
        };
        Ok((file, saved))
    }

    /// Le vrai chemin du fichier : le même par un lien, une autre casse ou un lecteur réseau. Deux onglets se comparent dessus.
    pub fn target(&self) -> &Path {
        &self.target
    }

    /// L'empreinte du dernier contenu connu.
    pub fn fingerprint(&self) -> Fingerprint {
        self.known
    }

    /// Le dernier état que ce fichier a mis dans les versions pour cette raison. L'état d'ouverture n'y est qu'une fois le fichier
    /// remplacé : avant, c'est le fichier lui-même.
    pub fn version(&self, reason: Reason) -> Option<&Kept> {
        match reason {
            Reason::Opened => self.opened.as_ref(),
            Reason::SetAside => self.set_aside.as_ref(),
        }
    }

    /// Remplace le fichier, d'un seul coup. Avant la première fois, ce qu'il contient va dans les versions.
    ///
    /// `revision` ne fait que croître à chaque modification, annulations comprises : elle dira quelle copie de reprise retirer.
    /// L'appel peut attendre un peu plus de trois secondes un fichier tenu ou absent.
    ///
    /// # Errors
    /// Le fichier n'est pas remplacé, sauf à l'étape [`Step::Verify`] et, réseau coupé, [`Step::Replace`] : on ne sait pas. Dans
    /// tous les cas, il est entier, et le travail n'est pas enregistré. Recommencer est toujours sans danger.
    pub fn save<D: Disk>(
        &mut self,
        disk: &D,
        versions: &Versions,
        bytes: &[u8],
        revision: u64,
    ) -> Result<Saved, StorageError> {
        let fingerprint = Fingerprint::of(bytes);
        let saved = Saved {
            revision,
            fingerprint,
        };
        let mut patience = Patience::new();
        let target = patience.insist(disk, Step::Locate, || disk.resolve(&self.path))?;
        self.target.clone_from(&target);
        let dress = patience.insist(disk, Step::Locate, || disk.dress_of(&target))?;
        if disk.is_read_only(&dress) {
            return Err(Fault::new(Cause::ReadOnly).at(Step::Locate));
        }
        let folder = target.parent().unwrap_or(Path::new(""));
        let temporary = Temporary::write(disk, folder, bytes, Some(&dress), &mut patience)?;
        loop {
            // Tant que `guard` vit, personne n'écrit dans le fichier. À chaque tentative, on compare de nouveau : celui qui le
            // tenait a pu le changer.
            let (before, guard) = self.current(disk, &target, fingerprint, &mut patience)?;
            let Some(before) = before else {
                // Il a déjà ce contenu : rien à remplacer, et le temporaire s'en va.
                break;
            };
            if let Some(reason) = self.due {
                // Cela prend du temps : le fichier est rendu, puis comparé de nouveau.
                drop(guard);
                let kept = versions.keep(disk, Some(&target), reason, &before);
                let kept = kept.map_err(|error| StorageError {
                    step: Step::Keep,
                    ..error
                })?;
                match reason {
                    Reason::Opened => self.opened = Some(kept),
                    Reason::SetAside => self.set_aside = Some(kept),
                }
                self.due = None;
                continue;
            }
            self.doubt = Some(fingerprint);
            let mut done = disk.replace(&temporary.path, &target);
            drop(guard);
            if done.is_err_and(Fault::may_pass) {
                // Certains disques refusent un fichier ouvert, même par nous.
                done = disk.replace(&temporary.path, &target);
            }
            match done {
                Ok(()) => {
                    temporary.placed();
                    break;
                }
                Err(fault) if patience.again(disk, fault) => {}
                Err(mut fault) => {
                    let held = |path: &Path| disk.is_held(path);
                    if fault.cause == Cause::Refused && (held(&target) || held(&temporary.path)) {
                        fault.cause = Cause::Held;
                    }
                    return Err(fault.at(Step::Replace));
                }
            }
        }
        let seen = disk.look(&target).ok();
        verify(disk, &target, fingerprint, &mut patience)?;
        self.known = fingerprint;
        self.doubt = None;
        self.seen = seen;
        if !self.tidied {
            // Une fois par fichier ouvert : lire le dossier à chaque enregistrement pèserait sur un partage.
            self.tidied = true;
            let _ = tidy(disk, folder);
        }
        Ok(saved)
    }

    /// Relit le fichier et le compare à ce que l'on connaît. Rend son contenu, ou rien s'il est déjà celui à écrire.
    fn current<D: Disk>(
        &mut self,
        disk: &D,
        target: &Path,
        new: Fingerprint,
        patience: &mut Patience,
    ) -> Result<(Option<Vec<u8>>, D::Guard), StorageError> {
        let (bytes, guard) = patience.insist(disk, Step::Compare, || disk.read(target))?;
        let found = Fingerprint::of(&bytes);
        if found == new {
            return Ok((None, guard));
        }
        if found != self.known && Some(found) != self.doubt {
            return Err(Fault::new(Cause::Changed(found)).at(Step::Compare));
        }
        self.known = found;
        self.doubt = None;
        Ok((Some(bytes), guard))
    }

    /// Regarde si le fichier a changé ailleurs. Il n'est relu que si sa taille ou sa date ont bougé ; [`OpenFile::save`], lui,
    /// relit toujours.
    ///
    /// # Errors
    /// Il n'a pas pu être lu.
    pub fn check<D: Disk>(&mut self, disk: &D) -> Result<Outside, StorageError> {
        let mut patience = Patience::new();
        let read = self.found(disk, &mut patience);
        match read {
            Ok(None) => Ok(Outside::Same),
            Ok(Some((seen, found))) if found == self.known || Some(found) == self.doubt => {
                self.known = found;
                self.doubt = None;
                self.seen = Some(seen);
                Ok(Outside::Same)
            }
            Ok(Some((_, found))) => Ok(Outside::Changed(found)),
            Err(error) if error.cause == Cause::Missing => Ok(Outside::Missing),
            Err(error) => Err(error),
        }
    }

    /// `None` si la taille et la date sont celles que l'on connaît.
    fn found<D: Disk>(
        &mut self,
        disk: &D,
        patience: &mut Patience,
    ) -> Result<Option<(Look, Fingerprint)>, StorageError> {
        let target = patience.insist(disk, Step::Locate, || disk.resolve(&self.path))?;
        let look = patience.insist(disk, Step::Locate, || disk.look(&target))?;
        if self.seen == Some(look) && self.target == target {
            return Ok(None);
        }
        let (bytes, _guard) = patience.insist(disk, Step::Read, || disk.read(&target))?;
        self.target = target;
        Ok(Some((look, Fingerprint::of(&bytes))))
    }

    /// « Garder la mienne » : accepte de remplacer ce contenu-là, venu d'ailleurs. Il ira d'abord dans les versions. S'il change
    /// encore avant l'écriture, c'est un nouveau conflit.
    pub fn overrule(&mut self, found: Fingerprint) {
        self.known = found;
        self.doubt = None;
        self.seen = None;
        self.due = Some(Reason::SetAside);
    }

    /// Renonce à garder l'état d'avant. Seulement sur demande de l'utilisateur, quand les versions ne peuvent pas s'écrire
    /// ([`Step::Keep`]) : sans cela, l'enregistrement s'arrête là.
    pub fn skip_version(&mut self) {
        self.due = None;
    }
}
