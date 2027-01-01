//! Retirer kyfTopo.
//!
//! Seuls partent les fichiers que l'inventaire reconnaît, sous les noms de [`Item::ALL`]. Aucun dossier n'est vidé, aucun schéma cherché.
//! L'entrée de Windows part en dernier : arrêté au milieu, le retrait se relance.

use crate::entries::{Entry, KEYS, LOCATION, Rule, UNINSTALL, entries, is_named};
use crate::install::{path_to, shortcut};
use crate::inventory::{INVENTORY, Inventory};
use crate::journal::absent_is_done;
use crate::place::{Site, same};
use crate::{
    Choices, Drafts, Engine, Failure, Item, Kept, Machine, Object, PersonalData, Places, Progress, Scope,
    Step, Stop, Version,
};
use kyf_storage::{Cause, Disk, Fault, Kind, Step as Act, is_temporary};

/// Le nom des copies du désinstallateur, dans le dossier des programmes de ce compte : `kyfTopo-retrait-a1b2c3.exe`.
pub(crate) const RELAY_NAME: [&str; 2] = ["kyfTopo-retrait-", ".exe"];

pub(crate) fn is_relay(name: &str) -> bool {
    let [start, end] = RELAY_NAME;
    let middle = name.strip_prefix(start).and_then(|rest| rest.strip_suffix(end));
    middle.is_some_and(|middle| middle.len() == 6 && middle.bytes().all(|one| one.is_ascii_alphanumeric()))
}

/// Ce que devient ce que kyfTopo gardait pour son utilisateur.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Fate {
    /// Tout reste. Toujours ainsi sans fenêtre.
    #[default]
    Keep,
    /// Tout s'efface : réglages, versions, copies de reprise.
    Erase {
        /// Les travaux non récupérés que l'utilisateur a vus ([`PersonalData::drafts`]). Un autre, et il faut redemander.
        drafts: Drafts,
    },
}

/// Ce que dit le désinstallateur avant de rien faire.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Farewell {
    /// La version installée. `None` : son inventaire manque.
    pub version: Option<Version>,
    /// Ce qu'il y a à garder ou à effacer.
    pub data: PersonalData,
    /// Le programme que l'on retire est ouvert : il faudra attendre.
    pub is_open: bool,
}

/// Ce qui est fait.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Removed {
    /// Ce qui reste.
    pub kept: Vec<Kept>,
}

impl<D: Disk, M: Machine> Engine<'_, D, M> {
    /// Regarde ce qui sera retiré de ce dossier. Rien ne change.
    ///
    /// # Errors
    /// kyfTopo n'y est pas installé, ou le dossier ne se lit pas.
    pub fn survey_removal(&self, folder: &str) -> Result<Farewell, Stop> {
        let places = self.places()?;
        let site = self.installed(folder, &places)?;
        Ok(Farewell {
            version: site.inventory.as_ref().map(|(inventory, _)| inventory.version),
            data: self.hoard(&places).seen,
            is_open: self.is_held(&site)?,
        })
    }

    /// Retire kyfTopo de ce dossier. Cela ne s'annule pas. `folder` : celui du désinstallateur.
    ///
    /// # Errors
    /// [`Stop::Open`], [`Stop::Drafts`], [`Stop::NotInstalled`] : rien n'a changé. [`Stop::Failed`] : relancer le retrait le finit.
    pub fn remove(&self, folder: &str, fate: Fate, watch: &mut dyn FnMut(Progress)) -> Result<Removed, Stop> {
        let places = self.places()?;
        let _turn = self.turn()?;
        let mut site = self.installed(folder, &places)?;
        let program = site.folder.join(Item::Program.name());
        let failed = |step, object, act| {
            move |fault: Fault| {
                Stop::Failed(Failure {
                    step,
                    object,
                    error: fault.at(act),
                    is_restored: false,
                })
            }
        };
        // Retenu dès maintenant : il ne se rouvrira pas pendant que l'on retire ce qui le lance.
        let held = match site.has(Item::Program.name()) {
            Some(entry) if entry.kind == Kind::File => {
                let held = self.hold(&site.folder);
                let held = held.map_err(failed(Step::Shortcuts, Object::File(Item::Program), Act::Lock))?;
                Some(held.ok_or(Stop::Open)?)
            }
            _ => None,
        };
        // Les verrous restent pris jusqu'à l'effacement : aucune fenêtre ne s'en ressaisit entre-temps.
        let hoard = match fate {
            Fate::Keep => None,
            Fate::Erase { drafts } => {
                let hoard = self.hoard(&places);
                if hoard.seen.is_used {
                    return Err(Stop::Open);
                }
                if hoard.seen.drafts != drafts {
                    return Err(Stop::Drafts(hoard.seen.drafts.count()));
                }
                Some(hoard)
            }
        };
        let mut tell = |step, percent| {
            watch(Progress {
                step,
                percent,
                can_cancel: false,
            });
        };
        let mut kept = Vec::new();
        let inventory = site.inventory.as_ref().map(|(inventory, _)| inventory);

        tell(Step::Shortcuts, 5);
        self.note_removal(&site, inventory);
        for (folder, which) in [
            (&places.start_menu, Kept::StartMenu),
            (&places.desktop, Kept::Desktop),
        ] {
            if let Some(name) = inventory.and_then(|inventory| inventory.temporary.as_ref()) {
                let _ = self.clear(&folder.join(name));
            }
            let path = shortcut(folder);
            // Celui d'un autre programme, ou d'une autre installation, reste.
            if self.disk.look(&path).is_ok() && self.leads_to(&path, &program) && self.clear(&path).is_err() {
                kept.push(which);
            }
        }

        tell(Step::Associations, 25);
        self.unregister(&site, inventory, false).map_err(failed(
            Step::Associations,
            Object::Registry,
            Act::Remove,
        ))?;
        self.machine.announce();

        tell(Step::Erase, 45);
        // Retenu, il ne se laisserait pas non plus effacer.
        drop(held);
        for item in [Item::Program, Item::Notices] {
            self.erase_item(&site, inventory, item, &mut kept)
                .map_err(failed(Step::Erase, Object::File(item), Act::Remove))?;
        }
        for entry in &site.entries {
            if entry.kind == Kind::File && is_temporary(&entry.name) {
                let _ = self.clear(&site.folder.join(&entry.name));
            }
        }
        if let Some(hoard) = hoard {
            tell(Step::Erase, 70);
            if !self.erase_data(hoard) {
                kept.push(Kept::PersonalData);
            }
        }
        tell(Step::Erase, 85);
        self.erase_item(&site, inventory, Item::Uninstaller, &mut kept)
            .map_err(failed(Step::Erase, Object::File(Item::Uninstaller), Act::Remove))?;
        if inventory.is_some() {
            self.clear(&site.folder.join(INVENTORY)).map_err(failed(
                Step::Erase,
                Object::Inventory,
                Act::Remove,
            ))?;
        }
        // Seulement s'il est vide : le reste n'est pas à nous. Tenu, il ne partirait pas.
        site.anchor = None;
        if site.exists() && absent_is_done(self.disk.remove_folder(&site.folder)).is_err() {
            kept.push(Kept::Folder);
        }
        self.unregister(&site, inventory, true).map_err(failed(
            Step::Erase,
            Object::Registry,
            Act::Remove,
        ))?;
        tell(Step::Erase, 100);
        Ok(Removed { kept })
    }

    /// Le dossier d'une installation. Sans inventaire, l'entrée de Windows doit le désigner : le retrait finit alors le ménage, sans
    /// effacer un seul fichier.
    fn installed(&self, folder: &str, places: &Places) -> Result<Site<M::Anchor>, Stop> {
        let site = self.site(folder, places)?;
        match &site.inventory {
            Some((found, _)) if found.scope == Scope::Everyone => Err(Stop::NotYet),
            Some(_) => Ok(site),
            None => {
                let is_known = match self.location() {
                    Some(known) => same(known.as_ref(), &site.folder),
                    // Un retrait arrêté entre la dernière valeur de l'entrée et sa clé.
                    None => self.machine.has_key(UNINSTALL).unwrap_or(false),
                };
                if is_known {
                    Ok(site)
                } else {
                    Err(Stop::NotInstalled)
                }
            }
        }
    }

    /// Note que le retrait a commencé : s'il s'arrête, l'installateur saura qu'il y a tout à remettre. Sur un disque plein, tant pis.
    fn note_removal(&self, site: &Site<M::Anchor>, inventory: Option<&Inventory>) {
        let Some(inventory) = inventory.filter(|inventory| inventory.is_finished) else {
            return;
        };
        let inventory = Inventory {
            is_finished: false,
            ..inventory.clone()
        };
        let draft = site.folder.join(kyf_storage::temporary());
        if let Ok(known) = crate::install::write_new(self, &draft, inventory.write().as_bytes())
            && crate::install::swap(self, &draft, &site.folder.join(INVENTORY)).is_err()
        {
            let _ = self.erase(&draft, known);
        }
    }

    /// Efface un de nos fichiers, si c'est bien celui que nous avons posé.
    fn erase_item(
        &self,
        site: &Site<M::Anchor>,
        inventory: Option<&Inventory>,
        item: Item,
        kept: &mut Vec<Kept>,
    ) -> Result<(), Fault> {
        let Some(entry) = site.has(item.name()) else {
            return Ok(());
        };
        let path = site.folder.join(item.name());
        let erased = self.patiently(|| {
            if entry.kind != Kind::File {
                return Ok(false);
            }
            // Désigné avant d'être lu : un autre, mis à sa place ensuite, ne s'effacerait pas.
            let (identity, look) = (self.disk.identity(&path)?, self.disk.look(&path)?);
            let (bytes, guard) = self.disk.read(&path)?;
            drop(guard);
            if !inventory.is_some_and(|inventory| inventory.knows(item, &bytes)) {
                return Ok(false);
            }
            self.disk.erase(&path, identity, look)
        });
        match erased {
            Ok(true) => Ok(()),
            Ok(false) => {
                kept.push(Kept::File(item));
                Ok(())
            }
            Err(fault) if fault.cause == Cause::Missing => Ok(()),
            Err(fault) => Err(fault),
        }
    }

    /// Retire nos valeurs, puis les clés que nous avons créées, si elles sont vides. `last` : celles de l'entrée de Windows ; sinon, les
    /// autres.
    fn unregister(
        &self,
        site: &Site<M::Anchor>,
        inventory: Option<&Inventory>,
        last: bool,
    ) -> Result<(), Fault> {
        // L'entrée désigne peut-être une autre installation : tout le registre est alors à elle.
        let known = self.location();
        if known.is_some_and(|known| !same(known.as_ref(), &site.folder)) {
            return Ok(());
        }
        let all = Choices {
            own_files: true,
            other_files: true,
            ..Choices::default()
        };
        let all = entries(&site.folder, Version(0, 0, 0), 0, &all);
        let part = || all.iter().filter(|entry| entry.is_uninstall() == last);
        // Ce qui dit où est kyfTopo part après le reste : un retrait relancé en a besoin.
        let (place, others): (Vec<_>, Vec<_>) = part().partition(|entry| entry.name == LOCATION);
        for Entry {
            key,
            name,
            data,
            rule,
        } in others.into_iter().chain(place)
        {
            let is_ours = match rule {
                Rule::Ours => true,
                // Un autre programme a pu la prendre depuis.
                Rule::IfFree => self.machine.value(Scope::Me, key, name)?.as_ref() == Some(data),
            };
            if is_ours {
                self.patiently(|| self.machine.remove_value(key, name))?;
            }
        }
        for key in KEYS.into_iter().rev() {
            let is_here = part().any(|entry| path_to(&entry.key).any(|above| above == key));
            let is_created = inventory.is_some_and(|inventory| inventory.keys.contains(&key));
            if is_here && (is_created || is_named(key)) {
                self.patiently(|| self.machine.remove_empty_key(key))?;
            }
        }
        Ok(())
    }
}
