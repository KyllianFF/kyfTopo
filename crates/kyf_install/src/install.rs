//! Installer, et mettre à jour.
//!
//! L'ordre compte : l'inventaire, le désinstallateur, l'entrée de Windows, le programme, puis les raccourcis et les associations. Arrêté
//! n'importe où, l'installateur relancé répare, et le désinstallateur nettoie.

use crate::entries::{DISPLAY_VERSION, Entry, KEYS, LOCATION, Rule, UNINSTALL, entries};
use crate::inventory::{INVENTORY, Inventory};
use crate::journal::Undo;
use crate::place::{Site, same};
use crate::remove::is_relay;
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
    /// Rien : une première installation.
    Fresh,
    /// Une version plus ancienne.
    Update(Version),
    /// La même. L'installer répare.
    Same,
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
        let (site, situation) = self.locate(package, order, &places)?;
        if self.is_held(&site)? {
            return Err(Stop::Open);
        }
        let (needed, free) = (needed(package, &site), self.free(&site)?);
        if free < needed {
            return Err(Stop::NoRoom { needed, free });
        }
        let mut job = Job {
            engine: self,
            package,
            places: &places,
            site: &site,
            watch,
            journal: Vec::new(),
            kept: Vec::new(),
            step: Step::Room,
            percent: 0,
            can_cancel: true,
        };
        let done = job.run(order.choices);
        let Job {
            journal, kept, step, ..
        } = job;
        match done {
            Ok(copies) => {
                // Tout est en place. Ce qui résiste ici sera repris la prochaine fois.
                for copy in copies {
                    let _ = self.clear(&copy);
                }
                self.sweep_relays(&places);
                self.machine.announce();
                Ok(Installed {
                    program: site.folder.join(Item::Program.name()),
                    before: situation,
                    kept,
                })
            }
            Err(halt) => {
                let is_restored = self.undo(journal);
                self.machine.announce();
                let lost = |object, error| Failure {
                    step,
                    object,
                    error,
                    is_restored,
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
    ) -> Result<(Site, Situation), Stop> {
        if order.scope == Scope::Everyone {
            return Err(Stop::NotYet);
        }
        let known = self.location().and_then(|folder| self.site(&folder, places).ok());
        let site = match known.filter(|site| site.inventory.is_some()) {
            // Relu par la porte commune : ses droits comptent autant.
            Some(site) => self.settle(&site.folder.to_string_lossy(), places)?,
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
                Situation::Fresh
            }
            Some((found, _)) if found.scope != Scope::Me => return Err(Stop::Refused(Refusal::Occupied)),
            Some((found, _)) if found.version > package.version => return Err(Stop::Newer(found.version)),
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

    /// Le dossier que dit l'entrée de Windows de ce compte.
    pub(crate) fn location(&self) -> Option<String> {
        self.text(Scope::Me, LOCATION)
    }

    fn text(&self, scope: Scope, name: &str) -> Option<String> {
        self.machine.value(scope, UNINSTALL, name).ok()??.as_text()
    }

    fn free(&self, site: &Site) -> Result<u64, Stop> {
        self.machine.free_space(&site.ground).map_err(|fault| {
            Stop::Failed(Failure {
                step: Step::Room,
                object: Object::Folder,
                error: fault.at(Act::Locate),
                is_restored: true,
            })
        })
    }

    /// Vrai si le programme tourne. Un antivirus le tient parfois un instant : plusieurs regards.
    pub(crate) fn is_held(&self, site: &Site) -> Result<bool, Stop> {
        if site.has(Item::Program.name()).is_none() {
            return Ok(false);
        }
        let held = self.hold(&site.folder).map_err(|fault| {
            Stop::Failed(Failure {
                step: Step::Room,
                object: Object::File(Item::Program),
                error: fault.at(Act::Lock),
                is_restored: true,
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
            Err(fault) => Err(fault),
        }
    }

    /// Retire ce qu'un désinstallateur n'a pas pu effacer de lui-même.
    fn sweep_relays(&self, places: &Places) {
        let programs = places.programs();
        for entry in self.disk.list(&programs).unwrap_or_default() {
            if entry.kind == Kind::File && is_relay(&entry.name) {
                // S'il tourne encore, il s'en chargera.
                let _ = self.disk.remove(&programs.join(entry.name));
            }
        }
    }
}

/// Les fichiers neufs, et une copie des anciens le temps de réussir.
fn needed(package: &Package<'_>, site: &Site) -> u64 {
    let old = Item::ALL.into_iter().filter_map(|item| site.has(item.name()));
    package.size() + old.map(|entry| entry.look.size).sum::<u64>() + MARGIN
}

/// Écrit un fichier neuf, le vide sur le disque, et le relit : c'est son empreinte qui compte.
pub(crate) fn write_new<D: Disk, M: Machine>(
    engine: &Engine<'_, D, M>,
    path: &Path,
    bytes: &[u8],
) -> Result<(), Fault> {
    let disk = engine.disk;
    let mut file = engine.patiently(|| disk.create(path, Secrecy::Ordinary))?;
    disk.write(&mut file, bytes)?;
    disk.flush(&mut file)?;
    drop(file);
    let (found, _guard) = engine.patiently(|| disk.read(path))?;
    let found = Fingerprint::of(&found);
    if found == Fingerprint::of(bytes) {
        Ok(())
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
    site: &'a Site,
    watch: &'a mut dyn FnMut(Progress) -> Flow,
    journal: Vec<Undo>,
    kept: Vec<Kept>,
    step: Step,
    percent: u8,
    can_cancel: bool,
}

/// Un fichier neuf, écrit à côté de sa place, et la copie de l'ancien.
struct Staged {
    item: Item,
    new: PathBuf,
    old: Option<PathBuf>,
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
    fn run(&mut self, asked: Choices) -> Result<Vec<PathBuf>, Halt> {
        let site = self.site;
        let old = site.inventory.as_ref().map(|(inventory, _)| inventory);
        let choices = old.map_or(asked, |old| old.choices);
        let entries = entries(&site.folder, self.package.version, self.package.size(), &choices);
        self.tell(Step::Room, 2)?;
        self.make_folder()?;
        self.sweep(old);

        self.tell(Step::Files, 5)?;
        let mut inventory = self.new_inventory(old, choices, &entries)?;
        self.write_inventory(&inventory)?;
        let mut staged = Vec::new();
        for (item, percent) in Item::ALL.into_iter().zip([20, 25, 60]) {
            staged.push(self.stage(item)?);
            self.tell(Step::Files, percent)?;
        }
        let copies = staged.iter().filter_map(|staged| staged.old.clone()).collect();
        for one in &staged {
            match one.item {
                Item::Program => {
                    self.register(entries.iter().filter(|entry| entry.is_uninstall()))?;
                    self.tell(Step::Files, 70)?;
                    self.place_program(one)?;
                }
                Item::Uninstaller | Item::Notices => self.place(one)?,
            }
        }
        // Le nouveau programme est là : « Annuler » n'a plus de sens.
        self.can_cancel = false;

        self.tell(Step::Links, 75)?;
        // Une mise à jour ne remet pas un raccourci que l'utilisateur a retiré depuis.
        let is_new = old.is_none_or(|old| !old.is_finished);
        let name = inventory.temporary.clone().unwrap_or_else(temporary);
        for (folder, chosen, kept) in [
            (&self.places.start_menu, choices.start_menu, Kept::StartMenu),
            (&self.places.desktop, choices.desktop, Kept::Desktop),
        ] {
            if chosen && !self.link(folder, &name, is_new) {
                self.kept.push(kept);
            }
        }
        self.register(entries.iter().filter(|entry| !entry.is_uninstall()))?;

        self.tell(Step::Check, 90)?;
        self.check(&entries)?;
        inventory.is_finished = true;
        inventory.temporary = None;
        let print = |item: Item| (item, Fingerprint::of(self.package.content(item)).to_string());
        inventory.files = Item::ALL.into_iter().map(print).collect();
        self.write_inventory(&inventory)?;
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
        let mut keys = old.map(|old| old.keys.clone()).unwrap_or_default();
        for key in entries.iter().flat_map(|entry| path_to(&entry.key)) {
            let is_there = || self.engine.machine.has_key(key);
            if !keys.contains(&key) && !is_there().map_err(failed(Object::Registry, Act::Read))? {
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

    fn write_inventory(&mut self, inventory: &Inventory) -> Result<(), Halt> {
        let path = self.site.folder.join(INVENTORY);
        let draft = self.site.folder.join(temporary());
        self.journal.push(Undo::File(draft.clone()));
        write_new(self.engine, &draft, inventory.write().as_bytes())
            .map_err(failed(Object::Inventory, Act::Write))?;
        let is_first = !self.journal.iter().any(|undo| match undo {
            Undo::Content { path: known, .. } => *known == path,
            Undo::File(known) => *known == path,
            _ => false,
        });
        if is_first {
            self.journal.push(match &self.site.inventory {
                Some((_, bytes)) => Undo::Content {
                    path: path.clone(),
                    bytes: bytes.clone(),
                },
                None => Undo::File(path.clone()),
            });
        }
        swap(self.engine, &draft, &path).map_err(failed(Object::Inventory, Act::Replace))
    }

    /// Écrit le fichier neuf à côté de sa place, et garde une copie de l'ancien. Aucun fichier de l'ancienne version n'a encore bougé.
    fn stage(&mut self, item: Item) -> Result<Staged, Halt> {
        let (engine, folder, object) = (self.engine, &self.site.folder, Object::File(item));
        let new = folder.join(temporary());
        self.journal.push(Undo::File(new.clone()));
        write_new(engine, &new, self.package.content(item)).map_err(failed(object, Act::Write))?;
        let mut old = None;
        if self.site.has(item.name()).is_some() {
            let path = folder.join(item.name());
            let (bytes, _guard) = engine
                .patiently(|| engine.disk.read(&path))
                .map_err(failed(object, Act::Read))?;
            let copy = folder.join(temporary());
            self.journal.push(Undo::File(copy.clone()));
            write_new(engine, &copy, &bytes).map_err(failed(object, Act::Keep))?;
            old = Some(copy);
        }
        Ok(Staged { item, new, old })
    }

    fn place(&mut self, staged: &Staged) -> Result<(), Halt> {
        let path = self.site.folder.join(staged.item.name());
        self.journal.push(match &staged.old {
            Some(copy) => Undo::Copy {
                copy: copy.clone(),
                path: path.clone(),
            },
            None => Undo::File(path.clone()),
        });
        swap(self.engine, &staged.new, &path).map_err(failed(Object::File(staged.item), Act::Replace))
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

    /// Écrit ces valeurs.
    fn register<'e>(&mut self, entries: impl Iterator<Item = &'e Entry>) -> Result<(), Halt> {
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
            for key in path_to(key) {
                let is_there = machine
                    .has_key(key)
                    .map_err(failed(Object::Registry, Act::Read))?;
                if !is_there {
                    self.journal.push(Undo::Key(key));
                }
            }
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
        self.journal.push(Undo::File(draft.clone()));
        let done = engine.machine.write_shortcut(&draft, &program).and_then(|()| {
            self.journal.push(Undo::File(path.clone()));
            engine.disk.place(&draft, &path)
        });
        if let Err(fault) = done {
            // Quelqu'un vient de prendre ce nom : son fichier n'est pas à défaire.
            if fault.cause == Cause::Exists {
                self.journal.pop();
            }
            let _ = engine.clear(&draft);
            return false;
        }
        true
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
