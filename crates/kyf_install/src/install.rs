//! Installer, et mettre à jour.
//!
//! L'ordre compte : l'inventaire, le désinstallateur, l'entrée de Windows, le programme, puis les raccourcis et les associations. Arrêté
//! n'importe où, l'installateur relancé répare, et le désinstallateur nettoie.

use crate::entries::{DISPLAY_VERSION, Entry, KEYS, LOCATION, Rule, UNINSTALL, entries, is_named};
use crate::inventory::{INVENTORY, Inventory, aside, aside_object, is_ours};
use crate::journal::{Before, Known, Undo, Undone};
use crate::place::{Site, same};
use crate::{
    Choices, Data, Engine, Failure, Flow, Item, Kept, Machine, NAME, Object, Package, Places, Progress,
    Refusal, Scope, Step, Stop, Version,
};
use kyf_storage::{
    Cause, Disk, Fault, Fingerprint, Kind, Secrecy, Step as Act, StorageError, is_temporary, temporary,
};
use std::path::{Path, PathBuf};

/// Ce qu'il faut de plus que les fichiers : l'inventaire, les raccourcis, le registre.
const MARGIN: u64 = 1024 * 1024;

/// Ce que l'utilisateur demande. Une mise à jour garde le dossier et les choix d'avant, et n'en lit rien.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Order {
    /// Pour qui.
    pub scope: Scope,
    /// Le dossier, comme il est écrit dans la fenêtre. `None` : celui que Windows prévoit.
    pub folder: Option<String>,
    /// Le reste.
    pub choices: Choices,
}

impl Default for Order {
    fn default() -> Self {
        Self {
            scope: Scope::Me,
            folder: None,
            choices: Choices::default(),
        }
    }
}

/// Ce qu'il y a déjà.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Situation {
    /// Rien, et Windows n'en dit rien : une première installation.
    Fresh,
    /// Une version plus ancienne.
    Update(Version),
    /// La même. L'installer répare.
    Same,
    /// Windows dit que kyfTopo est installé dans un autre dossier ([`crate::Engine::location`], à lire avant d'installer), et il n'y est
    /// plus : effacé à la main, ou sur un disque dont la lettre sert maintenant à un autre. L'installer ici prend la place de cette entrée.
    Gone,
    /// Une installation ou un retrait s'est arrêté au milieu. Installer répare.
    Interrupted,
}

/// Ce que dit l'installateur avant de rien faire.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Survey {
    /// Ce qu'il y a déjà.
    pub situation: Situation,
    /// Le vrai dossier d'installation.
    pub folder: PathBuf,
    /// Les choix : ceux de la demande, ou ceux d'avant.
    pub choices: Choices,
    /// La place qu'il faut le temps d'installer, en octets. L'ancienne version reste à côté jusqu'au bout.
    pub needed: u64,
    /// La place libre.
    pub free: u64,
    /// kyfTopo est ouvert : il faudra attendre.
    pub is_open: bool,
    /// Le programme est là, lu, et c'est bien celui que l'inventaire reconnaît. Après une coupure, l'ancien ou le nouveau.
    pub has_program: bool,
}

/// Ce qui a été fait.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Installed {
    /// Le programme, pour « Ouvrir ».
    pub program: PathBuf,
    /// La version d'avant.
    pub before: Situation,
    /// Ce qui a été laissé comme il était.
    pub kept: Vec<Kept>,
    /// Regardé à la fin : le raccourci du menu Démarrer est là, et mène à ce programme. Une mise à jour ne remet pas celui que
    /// l'utilisateur a retiré.
    pub is_in_start_menu: bool,
}

/// Une installation qui s'arrête.
enum Halt {
    Cancelled,
    Open,
    Failed(Object, StorageError),
}

fn failed(object: Object, act: Act) -> impl FnOnce(Fault) -> Halt {
    move |fault| Halt::Failed(object, fault.at(act))
}

impl<D: Disk, M: Machine> Engine<'_, D, M> {
    /// Regarde ce qu'il y a déjà, et si l'installation peut se faire. Rien ne change.
    ///
    /// # Errors
    /// Tout ce qui empêcherait d'installer, sauf le manque de place et kyfTopo ouvert, qui sont dans la réponse.
    pub fn survey(&self, package: &Package<'_>, order: &Order) -> Result<Survey, Stop> {
        let places = self.places()?;
        let (site, situation) = self.locate(package, order, &places)?;
        let inventory = site.inventory.as_ref();
        Ok(Survey {
            situation,
            choices: inventory.map_or(order.choices, |(inventory, _)| inventory.choices),
            needed: needed(package, &site),
            free: self.free(&site)?,
            is_open: self.is_held(&site)?,
            has_program: self.has_program(&site),
            folder: site.folder,
        })
    }

    /// Vrai si le programme de ce dossier tourne, dans n'importe quelle séance. Ne retient rien et ne ferme personne.
    pub fn is_open(&self, folder: &Path) -> bool {
        let program = folder.join(Item::Program.name());
        self.machine.hold(&program).is_ok_and(|held| held.is_none())
    }

    /// Installe, met à jour ou répare. `watch` reçoit chaque avancée, et peut annuler.
    ///
    /// # Errors
    /// Voir [`Stop`]. Tout est alors comme avant, sauf si [`Failure::is_restored`] est faux.
    pub fn install(
        &self,
        package: &Package<'_>,
        order: &Order,
        watch: &mut dyn FnMut(Progress) -> Flow,
    ) -> Result<Installed, Stop> {
        let places = self.places()?;
        let _turn = self.turn()?;
        // Tout est relu ici : ce que la fenêtre a montré a pu changer.
        let (mut site, situation) = self.locate(package, order, &places)?;
        if self.is_held(&site)? {
            return Err(Stop::Open);
        }
        let (needed, free) = (needed(package, &site), self.free(&site)?);
        if free < needed {
            return Err(Stop::NoRoom { needed, free });
        }
        // Avant d'écrire la nôtre.
        let noted = self.location().map(PathBuf::from);
        let mut job = Job {
            noted,
            engine: self,
            package,
            places: &places,
            site: &site,
            anchor: None,
            watch,
            journal: Vec::new(),
            kept: Vec::new(),
            aside: Vec::new(),
            step: Step::Room,
            percent: 0,
            can_cancel: true,
        };
        let done = job.run(order.choices);
        let Job {
            anchor,
            journal,
            mut kept,
            aside,
            step,
            ..
        } = job;
        match done {
            Ok(copies) => {
                // Tout est en place. Ce qui résiste ici sera repris la prochaine fois.
                for (copy, known) in copies {
                    let _ = self.erase(&copy, known);
                }
                self.sweep_relays(&places.programs());
                // Quelqu'un a pu en effacer un depuis. Une seule fois chacun, même s'il y en a plusieurs.
                for (_, object) in aside.iter().filter(|(path, _)| !self.is_missing(path)) {
                    keep(&mut kept, Kept::Aside(*object));
                }
                self.machine.announce();
                let program = site.folder.join(Item::Program.name());
                Ok(Installed {
                    is_in_start_menu: self.leads_to(&shortcut(&places.start_menu), &program),
                    program,
                    before: situation,
                    kept,
                })
            }
            Err(halt) => {
                // Le dossier est tenu jusque-là : tout ce qui se défait est bien au même endroit.
                let Undone { is_restored, aside } = self.undo(&journal);
                drop(anchor);
                site.anchor = None;
                let is_restored = self.undo_folders(&journal, is_restored) && is_restored;
                self.machine.announce();
                let lost = move |object, error| Failure {
                    step,
                    object,
                    error,
                    is_restored,
                    aside,
                };
                Err(match halt {
                    Halt::Failed(object, error) => Stop::Failed(lost(object, error)),
                    Halt::Cancelled if is_restored => Stop::Cancelled,
                    Halt::Open if is_restored => Stop::Open,
                    _ => Stop::Failed(lost(Object::Folder, Fault::new(Cause::Other).at(Act::Remove))),
                })
            }
        }
    }

    pub(crate) fn turn(&self) -> Result<M::Turn, Stop> {
        let turn = self.machine.take_turn().map_err(|fault| {
            Stop::Failed(Failure {
                step: Step::Room,
                object: Object::Folder,
                error: fault.at(Act::Lock),
                is_restored: true,
                aside: Vec::new(),
            })
        })?;
        turn.ok_or(Stop::Busy)
    }

    /// Le dossier, et ce qu'il contient déjà. Une installation se retrouve par son entrée de Windows, sinon par le dossier demandé.
    fn locate(
        &self,
        package: &Package<'_>,
        order: &Order,
        places: &Places,
    ) -> Result<(Site<M::Anchor>, Situation), Stop> {
        if order.scope == Scope::Everyone {
            return Err(Stop::NotYet);
        }
        // Ne jamais installer ce qui ne se retirerait pas.
        self.relay_site(places)?;
        let known = match self.location().map(|folder| self.site(&folder, places)) {
            None => None,
            Some(Ok(site)) => Some(site),
            // Ce n'est pas un dossier que nous aurions écrit là.
            Some(Err(Stop::Refused(Refusal::Path | Refusal::Root))) => None,
            Some(Err(Stop::Refused(_))) => return Err(Stop::Away),
            Some(Err(stop)) => return Err(stop),
        };
        if let Some(site) = &known
            && site.inventory.is_none()
            && site.entries.iter().any(|entry| is_ours(&entry.name))
        {
            return Err(Stop::Damaged);
        }
        // À peine commencée : elle reprend au même endroit.
        let is_begun = |site: &Site<_>| site.is_installed() || (site.exists() && site.is_bare());
        let was_at = known.as_ref().map(|site| site.folder.clone());
        let site = match known.filter(is_begun) {
            // Relu par la porte commune : ses droits comptent autant.
            Some(site) => {
                let again = self.settle(&site.folder.to_string_lossy(), places);
                again.map_err(|stop| match stop {
                    Stop::Refused(refusal) => Stop::Unfit(refusal),
                    stop => stop,
                })?
            }
            None => {
                let usual = || places.programs().join(NAME).to_string_lossy().into_owned();
                self.settle(&order.folder.clone().unwrap_or_else(usual), places)?
            }
        };
        let situation = match &site.inventory {
            None => {
                let version = self.text(Scope::Everyone, DISPLAY_VERSION);
                if let Some(version) = version {
                    return Err(Stop::ForEveryone(version.parse().ok()));
                }
                // Au même endroit, rien ne reste derrière.
                match was_at {
                    Some(folder) if !same(&folder, &site.folder) => Situation::Gone,
                    _ => Situation::Fresh,
                }
            }
            Some((found, _)) if found.scope != Scope::Me => return Err(Stop::Refused(Refusal::Occupied)),
            // Une installation coupée avant le programme n'en a pas encore posé.
            Some((found, _))
                if found.version > package.version
                    && (found.is_finished || site.placed.contains(&Item::Program)) =>
            {
                return Err(Stop::Newer(found.version));
            }
            Some((found, _)) if !found.is_finished => Situation::Interrupted,
            Some((found, _)) if found.version == package.version => Situation::Same,
            Some((found, _)) => Situation::Update(found.version),
        };
        // Un de nos noms, mais pas un fichier : rien ne s'écrit à travers un lien.
        let names = Item::ALL.into_iter().map(Item::name).chain([INVENTORY]);
        let mut found = names.filter_map(|name| site.has(name));
        if found.any(|entry| entry.kind != Kind::File) {
            return Err(Stop::Refused(Refusal::Occupied));
        }
        Ok((site, situation))
    }

    /// Le dossier où Windows dit que kyfTopo est installé, pour ce compte. C'est celui à retirer après [`Stop::Damaged`], [`Stop::Away`] ou
    /// [`Stop::Unfit`].
    pub fn location(&self) -> Option<String> {
        self.text(Scope::Me, LOCATION)
    }

    fn text(&self, scope: Scope, name: &str) -> Option<String> {
        self.machine.value(scope, UNINSTALL, name).ok()??.as_text()
    }

    fn free(&self, site: &Site<M::Anchor>) -> Result<u64, Stop> {
        self.machine.free_space(&site.ground).map_err(|fault| {
            Stop::Failed(Failure {
                step: Step::Room,
                object: Object::Folder,
                error: fault.at(Act::Locate),
                is_restored: true,
                aside: Vec::new(),
            })
        })
    }

    /// Vrai si le programme se lit, et si l'inventaire le reconnaît.
    fn has_program(&self, site: &Site<M::Anchor>) -> bool {
        let Some((inventory, _)) = &site.inventory else {
            return false;
        };
        let is_file = |entry: &kyf_storage::Entry| entry.kind == Kind::File;
        site.has(Item::Program.name()).is_some_and(is_file)
            && self
                .patiently(|| self.disk.read(&site.folder.join(Item::Program.name())))
                .is_ok_and(|(bytes, _guard)| inventory.knows(Item::Program, &bytes))
    }

    /// Vrai si le programme tourne. Un antivirus le tient parfois un instant : plusieurs regards.
    pub(crate) fn is_held(&self, site: &Site<M::Anchor>) -> Result<bool, Stop> {
        if site.has(Item::Program.name()).is_none() {
            return Ok(false);
        }
        let held = self.hold(&site.folder).map_err(|fault| {
            Stop::Failed(Failure {
                step: Step::Room,
                object: Object::File(Item::Program),
                error: fault.at(Act::Lock),
                is_restored: true,
                aside: Vec::new(),
            })
        })?;
        Ok(held.is_none())
    }

    pub(crate) fn hold(&self, folder: &Path) -> Result<Option<M::Hold>, Fault> {
        let program = folder.join(Item::Program.name());
        let held = self.patiently(|| {
            let held = self.machine.hold(&program)?;
            held.ok_or(Fault::new(Cause::Held))
        });
        match held {
            Ok(held) => Ok(Some(held)),
            Err(fault) if fault.cause == Cause::Held => Ok(None),
            Err(fault) => {
                // « Accès refusé » ne dirait pas quoi faire.
                let dress = self.disk.dress_of(&program);
                let is_locked = dress.is_ok_and(|dress| self.disk.obstacle(&dress) == Some(Cause::ReadOnly));
                Err(if is_locked {
                    Fault::new(Cause::ReadOnly)
                } else {
                    fault
                })
            }
        }
    }
}

/// Les fichiers neufs, et une copie des anciens le temps de réussir.
fn needed<A>(package: &Package<'_>, site: &Site<A>) -> u64 {
    let old = Item::ALL.into_iter().filter_map(|item| site.has(item.name()));
    package.size() + old.map(|entry| entry.look.size).sum::<u64>() + MARGIN
}

/// Écrit un fichier neuf, à un nom tiré au sort. En cas d'échec, il n'en reste rien.
pub(crate) fn write_new<D: Disk, M: Machine>(
    engine: &Engine<'_, D, M>,
    path: &Path,
    bytes: &[u8],
) -> Result<Known, Fault> {
    let file = engine.patiently(|| engine.disk.create(path, Secrecy::Ordinary))?;
    let done = fill(engine, file, path, bytes);
    if done.is_err() {
        let _ = engine.clear(path);
    }
    done
}

/// Écrit dans un fichier que l'on vient de créer, le vide sur le disque, et le relit : c'est son empreinte qui compte.
fn fill<D: Disk, M: Machine>(
    engine: &Engine<'_, D, M>,
    mut file: D::File,
    path: &Path,
    bytes: &[u8],
) -> Result<Known, Fault> {
    let disk = engine.disk;
    disk.write(&mut file, bytes)?;
    disk.flush(&mut file)?;
    drop(file);
    let known = engine.known(path)?;
    let (found, _guard) = engine.patiently(|| disk.read(path))?;
    let found = Fingerprint::of(&found);
    if found == Fingerprint::of(bytes) {
        Ok(known)
    } else {
        Err(Fault::new(Cause::Changed(found)))
    }
}

/// Met un fichier à la place d'un autre, d'un seul coup.
pub(crate) fn swap<D: Disk, M: Machine>(
    engine: &Engine<'_, D, M>,
    from: &Path,
    to: &Path,
) -> Result<(), Fault> {
    engine.patiently(|| match engine.disk.replace(from, to) {
        Err(fault) if fault.is_unknown() => engine.disk.replace_closed(from, to),
        done => done,
    })
}

/// Le seul endroit qui écrit dans le registre : rien hors de la liste.
pub(crate) fn put<D: Disk, M: Machine>(
    engine: &Engine<'_, D, M>,
    key: &str,
    name: &str,
    data: &Data,
) -> Result<(), Fault> {
    if !KEYS.contains(&key) {
        return Err(Fault::new(Cause::Refused));
    }
    engine.machine.set_value(key, name, data)
}

/// Les clés de la liste par où passe celle-ci, elle comprise.
pub(crate) fn path_to(key: &str) -> impl Iterator<Item = &'static str> {
    KEYS.into_iter().filter(move |above| {
        let rest = key.strip_prefix(above);
        rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('\\'))
    })
}

/// Une installation en cours.
struct Job<'a, D: Disk, M: Machine> {
    engine: &'a Engine<'a, D, M>,
    package: &'a Package<'a>,
    places: &'a Places,
    /// Où Windows disait que kyfTopo était installé, avant.
    noted: Option<PathBuf>,
    site: &'a Site<M::Anchor>,
    /// Le dossier d'installation, s'il n'existait pas.
    anchor: Option<M::Anchor>,
    watch: &'a mut dyn FnMut(Progress) -> Flow,
    journal: Vec<Undo>,
    kept: Vec<Kept>,
    /// Les fichiers gardés à côté, cette fois ou avant.
    aside: Vec<(PathBuf, Object)>,
    step: Step,
    percent: u8,
    can_cancel: bool,
}

/// Un fichier neuf, écrit à côté de sa place, et la copie de l'ancien.
struct Staged {
    item: Item,
    new: PathBuf,
    ours: Known,
    old: Option<Old>,
}

/// L'ancien fichier.
enum Old {
    /// Nous l'avions posé. Sa copie, et ce qu'elle est, ne sert que le temps de réussir.
    Ours { was: Known, copy: PathBuf, known: Known },
    /// Il n'est pas à nous : il ira à côté.
    Other(Known),
}

impl<D: Disk, M: Machine> Job<'_, D, M> {
    /// Dit où l'on en est. C'est aussi là que l'on annule.
    fn tell(&mut self, step: Step, percent: u8) -> Result<(), Halt> {
        (self.step, self.percent) = (step, self.percent.max(percent));
        let flow = (self.watch)(Progress {
            step,
            percent: self.percent,
            can_cancel: self.can_cancel,
        });
        if flow == Flow::Cancel && self.can_cancel {
            return Err(Halt::Cancelled);
        }
        Ok(())
    }

    /// Rend les copies des anciens fichiers, à retirer.
    fn run(&mut self, asked: Choices) -> Result<Vec<(PathBuf, Known)>, Halt> {
        let site = self.site;
        let old = site.inventory.as_ref().map(|(inventory, _)| inventory);
        let choices = old.map_or(asked, |old| old.choices);
        let entries = entries(&site.folder, self.package.version, self.package.size(), &choices);
        self.tell(Step::Room, 2)?;
        // Ceux d'avant aussi : coupée, une installation n'a pas pu le dire.
        self.aside = site
            .entries
            .iter()
            .filter_map(|entry| Some((site.folder.join(&entry.name), aside_object(&entry.name)?)))
            .collect();
        let mut inventory = self.new_inventory(old, choices, &entries)?;
        self.make_folder()?;
        self.sweep(old);
        let before = self.old_inventory()?;
        self.write_inventory(&inventory, before)?;
        self.drop_dead_links();
        // Aussitôt après, et avant les fichiers : coupée, une installation se retrouve où qu'elle soit. Sans nom, Windows ne
        // montre pas encore cette entrée.
        self.register(
            entries
                .iter()
                .filter(|entry| entry.is_uninstall() && entry.name == LOCATION),
            &mut inventory,
        )?;

        self.tell(Step::Files, 5)?;
        let mut staged = Vec::new();
        for (item, percent) in Item::ALL.into_iter().zip([20, 25, 60]) {
            staged.push(self.stage(item)?);
            self.tell(Step::Files, percent)?;
        }
        let copies = staged.iter().filter_map(|staged| match &staged.old {
            Some(Old::Ours { copy, known, .. }) => Some((copy.clone(), *known)),
            _ => None,
        });
        let copies = copies.collect();
        for one in &staged {
            match one.item {
                Item::Program => {
                    self.register(
                        entries.iter().filter(|entry| entry.is_uninstall()),
                        &mut inventory,
                    )?;
                    self.tell(Step::Files, 70)?;
                    self.place_program(one)?;
                }
                Item::Uninstaller | Item::Notices => self.place(one)?,
            }
        }
        // Le nouveau programme est là : « Annuler » n'a plus de sens.
        self.can_cancel = false;

        self.tell(Step::Links, 75)?;
        // Une mise à jour ne remet pas un raccourci que l'utilisateur a retiré depuis. Réparer, si : c'est ce que l'on demande.
        let is_new = old.is_none_or(|old| !old.is_finished || old.version == self.package.version);
        let name = inventory.temporary.clone().unwrap_or_else(temporary);
        for (folder, chosen, kept) in [
            (&self.places.start_menu, choices.start_menu, Kept::StartMenu),
            (&self.places.desktop, choices.desktop, Kept::Desktop),
        ] {
            if chosen && !self.link(folder, &name, is_new) {
                keep(&mut self.kept, kept);
            }
        }
        self.register(
            entries.iter().filter(|entry| !entry.is_uninstall()),
            &mut inventory,
        )?;

        self.tell(Step::Check, 90)?;
        self.check(&entries)?;
        inventory.is_finished = true;
        inventory.temporary = None;
        let print = |item: Item| (item, Fingerprint::of(self.package.content(item)).to_string());
        inventory.files = Item::ALL.into_iter().map(print).collect();
        self.write_inventory(&inventory, Before::Nothing)?;
        self.percent = 100;
        // Plus rien ne peut s'arrêter ici : la réponse ne compte plus.
        (self.watch)(Progress {
            step: Step::Check,
            percent: 100,
            can_cancel: false,
        });
        Ok(copies)
    }

    /// Crée ce qui manque, un dossier à la fois, fermé aux autres comptes.
    fn make_folder(&mut self) -> Result<(), Halt> {
        let (folder, ground) = (&self.site.folder, &self.site.ground);
        let missing: Vec<&Path> = folder.ancestors().take_while(|above| above != ground).collect();
        for folder in missing.into_iter().rev() {
            self.engine
                .machine
                .make_private_folder(folder)
                .map_err(failed(Object::Folder, Act::Create))?;
            self.journal.push(Undo::Folder(folder.to_owned()));
        }
        if !self.site.exists() {
            self.anchor = Some(
                self.engine
                    .keep(folder)
                    .map_err(failed(Object::Folder, Act::Lock))?,
            );
        }
        Ok(())
    }

    /// Retire les temporaires d'une installation arrêtée au milieu.
    fn sweep(&self, old: Option<&Inventory>) {
        let engine = self.engine;
        for entry in &self.site.entries {
            if entry.kind == Kind::File && is_temporary(&entry.name) {
                let _ = engine.clear(&self.site.folder.join(&entry.name));
            }
        }
        // Dans le menu Démarrer et sur le Bureau, seulement celui que l'inventaire nomme.
        if let Some(name) = old.and_then(|old| old.temporary.as_ref()) {
            for folder in [&self.places.start_menu, &self.places.desktop] {
                let _ = engine.clear(&folder.join(name));
            }
        }
    }

    /// L'inventaire pendant l'installation : il reconnaît l'ancien et le nouveau.
    fn new_inventory(
        &self,
        old: Option<&Inventory>,
        choices: Choices,
        entries: &[Entry],
    ) -> Result<Inventory, Halt> {
        let mut files: Vec<(Item, String)> = old.map(|old| old.files.clone()).unwrap_or_default();
        for item in Item::ALL {
            let new = (item, Fingerprint::of(self.package.content(item)).to_string());
            if !files.contains(&new) {
                files.push(new);
            }
        }
        // Installé déjà, mais l'inventaire d'alors est perdu : ces clés sont de nous. Le retrait n'enlève que celles qu'il trouve vides.
        let is_there = |key| {
            let found = self.engine.machine.has_key(key);
            found.map_err(failed(Object::Registry, Act::Read))
        };
        let mut keys = match (old, &self.noted) {
            (Some(old), _) => old.keys.clone(),
            (None, Some(_)) => KEYS.to_vec(),
            // Coupée dans un autre dossier, entre notre clé et sa première valeur : ce qui la contient est peut-être de nous aussi.
            (None, None) if is_there(UNINSTALL)? => path_to(UNINSTALL).collect(),
            (None, None) => Vec::new(),
        };
        for key in entries.iter().flat_map(|entry| path_to(&entry.key)) {
            if !keys.contains(&key) && (is_named(key) || !is_there(key)?) {
                keys.push(key);
            }
        }
        Ok(Inventory {
            scope: Scope::Me,
            version: self.package.version,
            is_finished: false,
            choices,
            temporary: Some(temporary()),
            files,
            keys,
        })
    }

    /// Écrit un fichier neuf à côté de sa place, et le note.
    fn draft(&mut self, bytes: &[u8], object: Object, act: Act) -> Result<(PathBuf, Known), Halt> {
        let engine = self.engine;
        let path = self.site.folder.join(temporary());
        let file = engine.patiently(|| engine.disk.create(&path, Secrecy::Ordinary));
        let file = file.map_err(failed(object, act))?;
        self.journal.push(Undo::Draft {
            path: path.clone(),
            ours: None,
        });
        let known = fill(engine, file, &path, bytes).map_err(failed(object, act))?;
        if let Some(Undo::Draft { ours, .. }) = self.journal.last_mut() {
            *ours = Some(known);
        }
        Ok((path, known))
    }

    /// Donne un autre nom à un fichier qui n'est pas à nous : le sien va servir. Il n'est ni copié ni relu : une coupure ne peut ni le
    /// perdre ni le doubler, et il garde tout ce que Windows y a noté.
    fn set_aside(&mut self, name: &str, was: Known, object: Object) -> Result<(), Halt> {
        let engine = self.engine;
        let (path, aside) = (self.site.folder.join(name), self.site.folder.join(aside(name)));
        let failed = || failed(object, Act::Keep);
        if engine.known(&path).map_err(failed())? != was {
            return Err(failed()(Fault::new(Cause::Exists)));
        }
        self.journal.push(Undo::Aside {
            path: path.clone(),
            aside: aside.clone(),
            was,
            object,
        });
        engine
            .patiently(|| engine.disk.place(&path, &aside))
            .map_err(failed())?;
        self.aside.push((aside, object));
        Ok(())
    }

    /// Retire les raccourcis qui mènent au dossier que Windows notait et qui n'est plus là : ce sont les nôtres, et ils ne lancent plus
    /// rien. Avant d'oublier ce dossier : coupée après, l'installation ne saurait plus les reconnaître.
    fn drop_dead_links(&mut self) {
        let (engine, places) = (self.engine, self.places);
        let Some(noted) = self
            .noted
            .as_ref()
            .filter(|noted| !same(noted, &self.site.folder))
        else {
            return;
        };
        let program = noted.join(Item::Program.name());
        if !engine.is_missing(&program) {
            return;
        }
        for (folder, which) in [
            (&places.start_menu, Kept::StartMenu),
            (&places.desktop, Kept::Desktop),
        ] {
            let path = shortcut(folder);
            // Désigné avant d'être lu.
            let Ok(was) = engine.known(&path) else { continue };
            if !engine.leads_to(&path, &program) {
                continue;
            }
            let done = engine
                .patiently(|| engine.disk.read(&path))
                .and_then(|(bytes, _)| {
                    self.journal.push(Undo::Placed {
                        path: path.clone(),
                        before: Before::Content { was, bytes },
                        ours: Vec::new(),
                    });
                    engine.erase(&path, was)
                });
            if done.is_err() {
                keep(&mut self.kept, which);
            }
        }
    }

    /// Met un fichier neuf à sa place. Rien n'y est remplacé que ce que l'on y a vu, ou mis.
    fn settle(&mut self, draft: &Path, ours: Known, path: PathBuf, before: Before) -> Result<(), Fault> {
        let engine = self.engine;
        let is_path = |undo: &&mut Undo| matches!(undo, Undo::Placed { path: known, .. } if *known == path);
        let expected = if let Some(Undo::Placed { ours: all, .. }) = self.journal.iter_mut().find(is_path) {
            let last = all.last().copied();
            all.push(ours);
            last
        } else {
            let was = match &before {
                Before::Nothing => None,
                Before::Copy { was, .. } | Before::Content { was, .. } => Some(*was),
            };
            self.journal.push(Undo::Placed {
                path: path.clone(),
                before,
                ours: vec![ours],
            });
            was
        };
        let Some(expected) = expected else {
            return engine.patiently(|| engine.disk.place(draft, &path));
        };
        if engine.known(&path)? != expected {
            return Err(Fault::new(Cause::Exists));
        }
        swap(engine, draft, &path)
    }

    /// Ce qui porte le nom de l'inventaire avant que l'on y écrive.
    fn old_inventory(&mut self) -> Result<Before, Halt> {
        let (engine, site) = (self.engine, self.site);
        if let (Some((_, bytes)), Some(was)) = (&site.inventory, site.known) {
            let bytes = bytes.clone();
            return Ok(Before::Content { was, bytes });
        }
        if site.has(INVENTORY).is_none() {
            return Ok(Before::Nothing);
        }
        let path = site.folder.join(INVENTORY);
        let was = engine
            .known(&path)
            .map_err(failed(Object::Inventory, Act::Read))?;
        self.set_aside(INVENTORY, was, Object::Inventory)?;
        Ok(Before::Nothing)
    }

    /// `before` ne compte que la première fois.
    fn write_inventory(&mut self, inventory: &Inventory, before: Before) -> Result<(), Halt> {
        let engine = self.engine;
        let path = self.site.folder.join(INVENTORY);
        let (draft, ours) = self.draft(inventory.write().as_bytes(), Object::Inventory, Act::Write)?;
        // Vide, le dossier pouvait encore devenir un lien. Il ne l'est plus : c'est le dernier regard qu'il faut.
        let place = engine.is_in_place(&self.site.folder);
        place.map_err(failed(Object::Folder, Act::Locate))?;
        self.settle(&draft, ours, path, before)
            .map_err(failed(Object::Inventory, Act::Replace))
    }

    /// Écrit le fichier neuf à côté de sa place, et garde une copie de l'ancien. Aucun fichier de l'ancienne version n'a encore bougé.
    fn stage(&mut self, item: Item) -> Result<Staged, Halt> {
        let (engine, object) = (self.engine, Object::File(item));
        let (new, ours) = self.draft(self.package.content(item), object, Act::Write)?;
        let mut old = None;
        if self.site.has(item.name()).is_some() {
            let path = self.site.folder.join(item.name());
            let was = engine.known(&path).map_err(failed(object, Act::Read))?;
            let (bytes, _guard) = engine
                .patiently(|| engine.disk.read(&path))
                .map_err(failed(object, Act::Read))?;
            // Comparé à l'inventaire : un autre a pu prendre ce nom. Sans inventaire, seul le même contenu est à nous.
            let inventory = self.site.inventory.as_ref();
            let is_ours = bytes == self.package.content(item)
                || inventory.is_some_and(|(inventory, _)| inventory.knows(item, &bytes));
            old = Some(if is_ours {
                let (copy, known) = self.draft(&bytes, object, Act::Keep)?;
                Old::Ours { was, copy, known }
            } else {
                Old::Other(was)
            });
        }
        Ok(Staged { item, new, ours, old })
    }

    fn place(&mut self, staged: &Staged) -> Result<(), Halt> {
        let path = self.site.folder.join(staged.item.name());
        let before = match &staged.old {
            Some(Old::Ours { was, copy, .. }) => Before::Copy {
                was: *was,
                copy: copy.clone(),
            },
            Some(Old::Other(was)) => {
                self.set_aside(staged.item.name(), *was, Object::File(staged.item))?;
                Before::Nothing
            }
            None => Before::Nothing,
        };
        self.settle(&staged.new, staged.ours, path, before)
            .map_err(failed(Object::File(staged.item), Act::Replace))
    }

    /// Le programme, retenu fermé jusqu'à son remplacement : il a pu être ouvert depuis le premier regard.
    fn place_program(&mut self, staged: &Staged) -> Result<(), Halt> {
        let _held = match &staged.old {
            Some(_) => {
                let held = self.engine.hold(&self.site.folder);
                let held = held.map_err(failed(Object::File(Item::Program), Act::Lock))?;
                Some(held.ok_or(Halt::Open)?)
            }
            None => None,
        };
        self.place(staged)
    }

    /// Celles de ces clés qui manquent. Avant d'en créer une, l'inventaire la connaît : un autre programme a pu la retirer depuis le premier
    /// regard. Le dernier regard est juste avant de la créer.
    fn missing_keys(&mut self, key: &str, inventory: &mut Inventory) -> Result<Vec<&'static str>, Halt> {
        loop {
            let mut missing = Vec::new();
            for key in path_to(key) {
                let is_there = self.engine.machine.has_key(key);
                if !is_there.map_err(failed(Object::Registry, Act::Read))? {
                    missing.push(key);
                }
            }
            let known = inventory.keys.len();
            for key in &missing {
                if !inventory.keys.contains(key) {
                    inventory.keys.push(key);
                }
            }
            // Chaque tour en note une de plus, d'une liste fermée.
            if inventory.keys.len() == known {
                return Ok(missing);
            }
            self.write_inventory(inventory, Before::Nothing)?;
        }
    }

    /// Écrit ces valeurs.
    fn register<'e>(
        &mut self,
        entries: impl Iterator<Item = &'e Entry>,
        inventory: &mut Inventory,
    ) -> Result<(), Halt> {
        let machine = self.engine.machine;
        for Entry {
            key,
            name,
            data,
            rule,
        } in entries
        {
            let before = machine.value(Scope::Me, key, name);
            let before = before.map_err(failed(Object::Registry, Act::Read))?;
            if before.as_ref() == Some(data) {
                continue;
            }
            let is_empty = |data: &Data| data.as_text().is_some_and(|text| text.is_empty());
            if *rule == Rule::IfFree && !before.as_ref().is_none_or(is_empty) {
                self.kept.push(Kept::OwnFiles);
                continue;
            }
            let missing = self.missing_keys(key, inventory)?;
            self.journal.extend(missing.into_iter().map(Undo::Key));
            self.journal.push(Undo::Value {
                key: key.clone(),
                name,
                before,
            });
            put(self.engine, key, name, data).map_err(failed(Object::Registry, Act::Write))?;
        }
        Ok(())
    }

    /// Pose un raccourci. Faux s'il n'y est pas : un autre programme a ce nom, ou Windows protège ce dossier. kyfTopo marche sans lui.
    fn link(&mut self, folder: &Path, temporary: &str, is_new: bool) -> bool {
        let engine = self.engine;
        let (path, program) = (shortcut(folder), self.site.folder.join(Item::Program.name()));
        match engine.disk.look(&path) {
            Ok(_) => return engine.leads_to(&path, &program),
            Err(fault) if fault.cause != Cause::Missing => return false,
            Err(_) if !is_new => return true,
            Err(_) => {}
        }
        let draft = folder.join(temporary);
        self.journal.push(Undo::Draft {
            path: draft.clone(),
            ours: None,
        });
        let done = engine.machine.write_shortcut(&draft, &program);
        let done = done.and_then(|()| engine.known(&draft));
        let done = done.and_then(|ours| self.settle(&draft, ours, path, Before::Nothing));
        if done.is_err() {
            let _ = engine.clear(&draft);
        }
        done.is_ok()
    }

    /// Relit tout ce qui vient d'être posé.
    fn check(&mut self, entries: &[Entry]) -> Result<(), Halt> {
        let engine = self.engine;
        for item in Item::ALL {
            let path = self.site.folder.join(item.name());
            let found = engine.patiently(|| engine.disk.read(&path));
            let (found, _guard) = found.map_err(failed(Object::File(item), Act::Verify))?;
            let found = Fingerprint::of(&found);
            if found != Fingerprint::of(self.package.content(item)) {
                return Err(failed(Object::File(item), Act::Verify)(Fault::new(
                    Cause::Changed(found),
                )));
            }
        }
        for Entry { key, name, data, .. } in entries.iter().filter(|entry| entry.rule == Rule::Ours) {
            let found = engine.machine.value(Scope::Me, key, name);
            if found.map_err(failed(Object::Registry, Act::Verify))?.as_ref() != Some(data) {
                return Err(failed(Object::Registry, Act::Verify)(Fault::new(Cause::Missing)));
            }
        }
        Ok(())
    }
}

/// Le dit une fois.
fn keep(all: &mut Vec<Kept>, kept: Kept) {
    if !all.contains(&kept) {
        all.push(kept);
    }
}

/// Le raccourci de kyfTopo dans ce dossier.
pub(crate) fn shortcut(folder: &Path) -> PathBuf {
    folder.join(format!("{NAME}.lnk"))
}

impl<D: Disk, M: Machine> Engine<'_, D, M> {
    /// Vrai si ce raccourci mène à ce programme.
    pub(crate) fn leads_to(&self, shortcut: &Path, program: &Path) -> bool {
        let target = self.machine.shortcut_target(shortcut);
        target.is_some_and(|target| same(&target, program))
    }
}
