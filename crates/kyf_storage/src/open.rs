//! Un fichier ouvert : le remplacer sans rien perdre, et savoir s'il a changé ailleurs.

use crate::write::{Patience, Temporary, arrived, verify};
use crate::{
    Cause, Disk, Fault, Fingerprint, Kept, Look, Owner, Reason, Secrecy, Step, StorageError, Versions, names,
    tidy,
};
use std::fmt;
use std::path::{Component, Path, PathBuf, Prefix};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

/// Un travail ouvert, d'un bout à l'autre du programme : le même pour son fichier et pour sa copie de reprise. Sans lui, l'enregistrement
/// d'un schéma ferait retirer la copie d'un autre.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Work(u64);

impl Work {
    /// Un travail de plus, différent de tous les autres. « Enregistrer sous » garde le même.
    pub fn start() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self(NEXT.fetch_add(1, Ordering::Relaxed))
    }
}

/// Un contenu gardé en mémoire. Il ne se montre pas dans un journal.
#[derive(Clone)]
struct Held(Vec<u8>);

impl fmt::Debug for Held {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} octets", self.0.len())
    }
}

/// Un fichier que l'on a lu ou créé, avec l'empreinte de ce qu'il doit contenir. Il n'est jamais verrouillé : un autre programme
/// peut le lire, et une synchronisation l'envoyer.
#[derive(Clone, Debug)]
pub struct OpenFile {
    work: Work,
    /// Le chemin demandé. C'est peut-être un lien : la cible est cherchée à chaque écriture.
    path: PathBuf,
    /// Le vrai fichier, la dernière fois qu'on l'a trouvé.
    target: PathBuf,
    known: Fingerprint,
    /// Faux si `known` n'est pas le contenu de ce travail : le fichier a été choisi, et a autre chose.
    ours: bool,
    /// Le contenu d'un autre, que l'utilisateur accepte de remplacer. Il n'est pas à nous pour autant : tant que rien n'est écrit,
    /// le retrouver est toujours un changement venu d'ailleurs.
    over: Option<Fingerprint>,
    /// Ce qu'un remplacement resté sans réponse a peut-être écrit. Le retrouver n'est pas un changement venu d'ailleurs.
    doubt: Option<Fingerprint>,
    /// L'état d'ouverture, tant qu'il n'est pas dans les versions. Il reste en mémoire : après un conflit, il n'est plus sur le disque.
    opening: Option<Held>,
    /// Ce que contient le fichier vient d'un autre, et doit aller dans les versions avant d'être remplacé.
    theirs: bool,
    opened: Option<Kept>,
    set_aside: Option<Kept>,
    /// Sa taille et sa date, quand il contenait `known`. Elles n'évitent que les relectures de fond.
    seen: Option<Look>,
    /// Chiffré une fois, il compte comme chiffré jusqu'à la fin.
    secrecy: Secrecy,
    /// L'utilisateur accepte que ce fichier-ci ne le soit pas.
    in_clear: bool,
    tidied: bool,
}

/// Un enregistrement réussi : écrit, vidé sur le disque et relu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Saved {
    pub(crate) work: Work,
    pub(crate) revision: u64,
    pub(crate) fingerprint: Fingerprint,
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

/// Refuse un chemin sans racine. Sous Windows, un dossier joint à `z:nom` donne `z:nom` : le dossier choisi disparaît, et le fichier
/// irait dans le dossier courant d'un autre lecteur. Refuse aussi un appareil ou un canal : l'ouvrir peut attendre sans fin, ou parler à
/// un autre programme.
fn rooted(path: &Path) -> Result<(), StorageError> {
    if path.has_root() && !is_device(path) {
        Ok(())
    } else {
        Err(Fault::new(Cause::Name).at(Step::Locate))
    }
}

/// `\\.\…`, `\\?\…` sauf un disque ou un partage, et les canaux d'un poste, que Windows range avec ses partages.
fn is_device(path: &Path) -> bool {
    let Some(Component::Prefix(prefix)) = path.components().next() else {
        return false;
    };
    match prefix.kind() {
        Prefix::Disk(_) | Prefix::VerbatimDisk(_) => false,
        Prefix::UNC(server, share) | Prefix::VerbatimUNC(server, share) => {
            // `//?/` et `//./` : Windows les lit comme `\\?\` et `\\.\`.
            [".", "?"].iter().any(|name| server == *name)
                || ["pipe", "mailslot"]
                    .iter()
                    .any(|name| share.eq_ignore_ascii_case(name))
        }
        Prefix::DeviceNS(_) | Prefix::Verbatim(_) => true,
    }
}

/// Refuse un chemin qui ne mène pas là où il se lit : il n'est pas entier, il désigne un appareil, ou son nom a un deux-points, et Windows y lirait un flux
/// caché du fichier. À demander avant de le montrer au disque. Les autres noms que [`OpenFile::create`] refuse peuvent exister : ceux-là
/// s'ouvrent.
///
/// # Errors
/// [`Cause::Name`].
pub fn openable(path: &Path) -> Result<(), StorageError> {
    rooted(path)?;
    match path.file_name() {
        Some(name) if !name.to_string_lossy().contains(':') => Ok(()),
        _ => Err(Fault::new(Cause::Name).at(Step::Locate)),
    }
}

impl OpenFile {
    /// Ouvre un fichier et rend son contenu. Le chemin doit être entier.
    ///
    /// # Errors
    /// Il est absent, tenu, interdit ou trop grand. [`Cause::Name`] : [`openable`] le refuse.
    pub fn open<D: Disk>(disk: &D, path: &Path, work: Work) -> Result<(Self, Vec<u8>), StorageError> {
        openable(path)?;
        let mut patience = Patience::without_absence();
        let target = patience.insist(disk, Step::Locate, || disk.resolve(path))?;
        // La date d'abord : si le fichier change ensuite, elle ne sera plus la même.
        let seen = patience.insist(disk, Step::Locate, || disk.look(&target))?;
        let (bytes, _guard) = patience.insist(disk, Step::Read, || disk.read(&target))?;
        let file = Self {
            work,
            path: path.to_owned(),
            target,
            known: Fingerprint::of(&bytes),
            ours: true,
            over: None,
            doubt: None,
            opening: Some(Held(bytes.clone())),
            theirs: false,
            opened: None,
            set_aside: None,
            seen: Some(seen),
            secrecy: seen.secrecy,
            in_clear: false,
            tidied: false,
        };
        Ok((file, bytes))
    }

    /// Crée un fichier, seulement si personne ne porte ce nom. `secrecy` : celle de ce qu'il copie. Elle se demande avant le premier octet.
    ///
    /// # Errors
    /// [`Cause::Name`] : Windows écrirait ailleurs que là où on le lui demande ; rien n'est écrit. [`Cause::Exists`] : le fichier trouvé
    /// là est intact. Pour le remplacer, il faut l'ouvrir, donc connaître son contenu. [`Cause::RightsLost`] : ce dossier ne chiffre
    /// pas, et rien n'est écrit. Accepter une copie en clair, c'est recommencer avec [`Secrecy::Ordinary`].
    pub fn create<D: Disk>(
        disk: &D,
        path: &Path,
        bytes: &[u8],
        revision: u64,
        work: Work,
        secrecy: Secrecy,
    ) -> Result<(Self, Saved), StorageError> {
        rooted(path)?;
        let mut patience = Patience::without_absence();
        let (Some(folder), Some(name)) = (path.parent(), path.file_name()) else {
            return Err(Fault::new(Cause::Name).at(Step::Locate));
        };
        if !name.to_str().is_some_and(names::is_kept) {
            return Err(Fault::new(Cause::Name).at(Step::Locate));
        }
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
        let temporary = Temporary::write(disk, &folder, bytes, None, secrecy, &mut patience)?;
        match patience.insist(disk, Step::Replace, || disk.place(&temporary.path, &target)) {
            Ok(()) => temporary.placed(),
            // Au second essai, le nom est pris : par le nôtre, arrivé sans que le disque l'ait dit.
            Err(error) if error.cause == Cause::Exists && arrived(disk, &target, bytes) => {}
            Err(error) => return Err(error),
        }
        // Son vrai chemin, pour toujours : le lien par lequel on est venu peut mener ailleurs plus tard.
        let target = patience.insist(disk, Step::Verify, || disk.resolve(&target))?;
        let seen = disk.look(&target).ok();
        verify(disk, &target, fingerprint, &mut patience)?;
        let file = Self {
            work,
            path: target.clone(),
            target,
            known: fingerprint,
            ours: true,
            over: None,
            doubt: None,
            opening: None,
            theirs: false,
            opened: None,
            set_aside: None,
            seen,
            // Un dossier chiffré chiffre ce qui y naît, sans qu'on le demande.
            secrecy: seen.map_or(secrecy, |look| look.secrecy),
            in_clear: false,
            tidied: false,
        };
        let saved = Saved {
            work,
            revision,
            fingerprint,
        };
        Ok((file, saved))
    }

    /// Le vrai chemin du fichier : le même par un lien, une autre casse ou un lecteur réseau.
    pub fn target(&self) -> &Path {
        &self.target
    }

    /// Vrai si ce chemin mène au même fichier. Deux onglets se comparent ainsi : un partage de ce poste donne un autre vrai chemin que
    /// son lecteur, mais le même fichier. Deux noms d'un seul fichier (des liens physiques) sont pareils aussi, jusqu'à ce que l'un
    /// soit enregistré.
    pub fn is_at<D: Disk>(&self, disk: &D, path: &Path) -> bool {
        let same = |other: PathBuf| {
            let identities = (disk.identity(&self.target), disk.identity(&other));
            other == self.target || matches!(identities, (Ok(ours), Ok(theirs)) if ours == theirs)
        };
        disk.resolve(path).is_ok_and(same)
    }

    /// Si le système chiffre ce fichier, ou l'a chiffré depuis qu'il est ouvert. Ses copies de reprise et ses versions doivent l'être
    /// autant.
    pub fn secrecy(&self) -> Secrecy {
        self.secrecy
    }

    /// Ce que ce travail doit à son fichier : `secrecy`, s'il a été chiffré un jour, même dans un autre fichier ou une copie de
    /// reprise ; `in_clear`, si l'utilisateur accepte que ce fichier-ci ne le soit pas. Ses versions le restent.
    pub fn protect(&mut self, secrecy: Secrecy, in_clear: bool) {
        self.secrecy = self.secrecy.max(secrecy);
        self.in_clear = in_clear;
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
            // Gardées ailleurs, à la demande des onglets.
            Reason::Working | Reason::GoingBack | Reason::Removing => None,
        }
    }

    /// Remplace le fichier, d'un seul coup. Avant la première fois, ce qu'il contient va dans les versions.
    ///
    /// `revision` ne fait que croître à chaque modification, annulations comprises : elle dira quelle copie de reprise retirer.
    /// L'appel peut attendre un peu plus de trois secondes un fichier tenu ou absent.
    ///
    /// # Errors
    /// Le fichier n'est pas remplacé, sauf à l'étape [`Step::Verify`] et, réseau coupé, [`Step::Replace`] : on ne sait pas. Dans
    /// tous les cas, il est entier, et le travail n'est pas enregistré. Recommencer est toujours sans danger. [`Cause::Exposed`] : le
    /// système ne chiffre plus ce fichier. Rien n'est écrit, pas même un temporaire, avant [`OpenFile::protect`].
    pub fn save<D: Disk>(
        &mut self,
        disk: &D,
        versions: &Versions,
        bytes: &[u8],
        revision: u64,
    ) -> Result<Saved, StorageError> {
        let fingerprint = Fingerprint::of(bytes);
        let saved = Saved {
            work: self.work,
            revision,
            fingerprint,
        };
        let mut patience = Patience::new();
        let target = patience.insist(disk, Step::Locate, || disk.resolve(&self.path))?;
        self.target.clone_from(&target);
        let folder = target.parent().unwrap_or(Path::new(""));
        // Certains disques ne savent pas remplacer un fichier ouvert, même par nous.
        let mut knows_open = true;
        'dress: loop {
            let dress = patience.insist(disk, Step::Locate, || disk.dress_of(&target))?;
            if let Some(cause) = disk.obstacle(&dress) {
                return Err(Fault::new(cause).at(Step::Locate));
            }
            let secrecy = disk.secrecy(&dress);
            if secrecy < self.secrecy && !self.in_clear {
                // S'il a changé ailleurs, c'est cela qui se dit d'abord ; s'il a déjà ce contenu, il n'y a rien à écrire.
                let (before, _guard) = self.current(disk, &target, fingerprint, &mut patience)?;
                if before.is_some() {
                    return Err(Fault::new(Cause::Exposed).at(Step::Compare));
                }
                break 'dress;
            }
            self.secrecy = self.secrecy.max(secrecy);
            let temporary = Temporary::write(disk, folder, bytes, Some(&dress), secrecy, &mut patience)?;
            loop {
                // Tant que `guard` vit, personne n'écrit dans le fichier. À chaque tentative, on compare de nouveau : celui qui le
                // tenait a pu le changer.
                let (before, guard) = self.current(disk, &target, fingerprint, &mut patience)?;
                let Some(before) = before else {
                    // Il a déjà ce contenu : rien à remplacer, et le temporaire s'en va.
                    break 'dress;
                };
                if self.opening.is_some() || self.theirs {
                    // Cela prend du temps : le fichier est rendu, puis comparé de nouveau.
                    drop(guard);
                    self.keep(disk, versions, &before)?;
                    continue;
                }
                // Les droits aussi ont pu changer depuis que le temporaire les a pris. Et la garde n'empêche pas un autre de
                // remplacer le fichier entier : le nom doit encore mener à celui qu'on a comparé.
                let same = disk
                    .dress_of(&target)
                    .and_then(|now| Ok((now == dress, disk.is_still(&target, &guard)?)));
                match same {
                    Ok((true, true)) => {}
                    Ok(_) => {
                        drop(guard);
                        let moving = Fault::new(Cause::Held);
                        if !patience.again(disk, moving) {
                            return Err(moving.at(Step::Dress));
                        }
                        // Ses droits, son contenu : tout est à relire.
                        continue 'dress;
                    }
                    Err(fault) => {
                        drop(guard);
                        if !patience.again(disk, fault) {
                            return Err(fault.at(Step::Locate));
                        }
                        continue;
                    }
                }
                self.doubt = Some(fingerprint);
                let done = if knows_open {
                    let done = disk.replace(&temporary.path, &target);
                    drop(guard);
                    done
                } else {
                    drop(guard);
                    disk.replace_closed(&temporary.path, &target)
                };
                match done {
                    Ok(()) => {
                        temporary.placed();
                        break 'dress;
                    }
                    // Le fichier a été rendu : on compare encore avant l'autre façon.
                    Err(fault) if knows_open && fault.is_unknown() => knows_open = false,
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
        }
        let seen = disk.look(&target).ok();
        verify(disk, &target, fingerprint, &mut patience)?;
        self.is_now(fingerprint);
        self.seen = seen;
        if !self.tidied {
            // Une fois par fichier ouvert : lire le dossier à chaque enregistrement pèserait sur un partage.
            self.tidied = true;
            let _ = tidy(disk, folder);
        }
        Ok(saved)
    }

    /// Met dans les versions l'état d'ouverture, puis ce qu'un autre a écrit, s'il le faut encore. Le disque dit pourquoi il refuse ;
    /// ce qui a déjà été gardé ne le sera pas deux fois.
    fn keep<D: Disk>(&mut self, disk: &D, versions: &Versions, before: &[u8]) -> Result<(), StorageError> {
        let (target, secrecy) = (&self.target, self.secrecy);
        let keep = |reason, bytes: &[u8]| {
            let kept = versions.keep(disk, Owner::File(target), reason, bytes, secrecy);
            kept.map_err(|error| StorageError {
                step: Step::Keep,
                ..error
            })
        };
        if let Some(opening) = &self.opening {
            self.opened = Some(keep(Reason::Opened, &opening.0)?);
            self.opening = None;
        }
        if self.theirs {
            self.set_aside = Some(keep(Reason::SetAside, before)?);
            self.theirs = false;
        }
        Ok(())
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
        if self.is_ours(found) {
            self.is_now(found);
        } else if self.over != Some(found) {
            return Err(Fault::new(Cause::Changed(found)).at(Step::Compare));
        }
        Ok((Some(bytes), guard))
    }

    /// Vrai si ce contenu est de nous : lu en ouvrant, écrit, ou peut-être écrit.
    fn is_ours(&self, found: Fingerprint) -> bool {
        (self.ours && found == self.known) || Some(found) == self.doubt
    }

    /// Le fichier a ce contenu, et il est de nous.
    fn is_now(&mut self, found: Fingerprint) {
        self.known = found;
        self.ours = true;
        self.doubt = None;
        self.over = None;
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
            Ok(Some((seen, found))) if self.is_ours(found) => {
                self.is_now(found);
                self.seen = Some(seen);
                Ok(Outside::Same)
            }
            Ok(Some((_, found))) => Ok(Outside::Changed(found)),
            Err(error) if error.cause == Cause::Missing => Ok(Outside::Missing),
            Err(error) => Err(error),
        }
    }

    /// Le travail est revenu à ce que contient le fichier : tout est annulé, il n'y a rien à écrire. Relit le fichier, et rend la
    /// preuve qu'il a toujours ce contenu ; elle vaut un enregistrement pour [`crate::Draft::retire`].
    ///
    /// # Errors
    /// [`Cause::Changed`] s'il a un autre contenu, ou s'il n'a pas pu être lu.
    pub fn confirm<D: Disk>(&mut self, disk: &D, revision: u64) -> Result<Saved, StorageError> {
        // Le relire vraiment : une date ne prouve rien.
        self.seen = None;
        let mut patience = Patience::new();
        if let Some((seen, found)) = self.found(disk, &mut patience)? {
            if !self.ours || found != self.known {
                return Err(Fault::new(Cause::Changed(found)).at(Step::Compare));
            }
            self.seen = Some(seen);
        }
        Ok(Saved {
            work: self.work,
            revision,
            fingerprint: self.known,
        })
    }

    /// Ce qui interdit d'écrire dans ce fichier, à le voir maintenant : [`Cause::ReadOnly`], [`Cause::Refused`] ou
    /// [`Cause::RightsLost`]. Tenu par un autre programme, il n'est pas interdit.
    pub fn obstacle<D: Disk>(&self, disk: &D) -> Option<Cause> {
        match disk.dress_of(&self.target) {
            Ok(dress) => disk.obstacle(&dress),
            Err(fault) if fault.cause == Cause::Refused && !disk.is_held(&self.target) => {
                Some(Cause::Refused)
            }
            Err(_) => None,
        }
    }

    /// La date du fichier, la dernière fois qu'on l'a vu avec le contenu connu : depuis le 1er janvier 1970.
    pub fn modified(&self) -> Option<Duration> {
        self.seen.map(|look| look.modified)
    }

    /// `None` si la taille et la date sont celles que l'on connaît.
    fn found<D: Disk>(
        &mut self,
        disk: &D,
        patience: &mut Patience,
    ) -> Result<Option<(Look, Fingerprint)>, StorageError> {
        let target = patience.insist(disk, Step::Locate, || disk.resolve(&self.path))?;
        let look = patience.insist(disk, Step::Locate, || disk.look(&target))?;
        self.secrecy = self.secrecy.max(look.secrecy);
        if self.seen == Some(look) && self.target == target {
            return Ok(None);
        }
        let (bytes, _guard) = patience.insist(disk, Step::Read, || disk.read(&target))?;
        self.target = target;
        Ok(Some((look, Fingerprint::of(&bytes))))
    }

    /// « Garder la mienne » : accepte de remplacer ce contenu-là, venu d'ailleurs. Il ira d'abord dans les versions, avec
    /// l'état d'ouverture. S'il change encore avant l'écriture, c'est un nouveau conflit. Le fichier n'a rien de nous avant une
    /// écriture réussie.
    pub fn overrule(&mut self, found: Fingerprint) {
        self.over = Some(found);
        self.seen = None;
        self.theirs = true;
    }

    /// Ce que contient le fichier n'est pas ce travail : le rattacher ne suffit pas à le dire enregistré. Le remplacer demande
    /// [`OpenFile::overrule`].
    pub fn disown(&mut self) {
        self.ours = false;
        self.seen = None;
    }

    /// Renonce à garder l'état d'avant. Seulement sur demande de l'utilisateur, quand les versions ne peuvent pas s'écrire
    /// ([`Step::Keep`]) : sans cela, l'enregistrement s'arrête là.
    pub fn skip_version(&mut self) {
        self.opening = None;
        self.theirs = false;
    }
}
