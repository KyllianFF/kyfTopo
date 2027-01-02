//! Un registre, des raccourcis et des droits en mémoire. Chaque geste compte aussi comme une opération du faux disque : une panne ou une
//! coupure tombe donc entre deux, dans l'ordre où tout se fait.

use crate::faux_disque::FakeDisk;
use kyf_install::{Data, Engine, Machine, Others, Places, REGISTRY_KEYS, Scope};
use kyf_storage::{Disk, Fault, Identity, Secrecy};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// Une clé et le nom d'une valeur.
type Name = (String, String);

#[derive(Clone, Default)]
pub struct State {
    pub values: BTreeMap<Name, Data>,
    pub keys: BTreeSet<String>,
    /// Ceux de tout le poste.
    pub common: BTreeMap<Name, Data>,
    /// kyfTopo est ouvert.
    pub is_open: bool,
    /// Ce que d'autres comptes peuvent faire de ces dossiers.
    pub others: BTreeMap<PathBuf, Others>,
    pub free: Option<u64>,
    /// Un autre installateur travaille.
    pub is_busy: bool,
    pub announced: usize,
}

#[derive(Clone)]
pub struct FakeMachine {
    disk: FakeDisk,
    pub state: Rc<RefCell<State>>,
}

/// Un poste entier.
#[derive(Clone)]
pub struct World {
    pub disk: FakeDisk,
    pub machine: FakeMachine,
}

/// Les données locales du compte.
pub fn home() -> PathBuf {
    path(&["Users", "essai", "AppData", "Local"])
}

/// Un chemin du disque C.
pub fn path(parts: &[&str]) -> PathBuf {
    parts
        .iter()
        .fold(PathBuf::from("C:\\"), |path, part| path.join(part))
}

pub fn places() -> Places {
    let profile = path(&["Users", "essai"]);
    Places {
        local_data: home(),
        documents: Some(profile.join("Documents")),
        windows: path(&["Windows"]),
        start_menu: profile.join("Menu"),
        desktop: profile.join("Bureau"),
        profile,
    }
}

/// Un nom que rend `names`, comme le disque le connaît : là, toutes les barres sont des « / ».
pub fn native(name: &Path) -> PathBuf {
    let name = name.to_str().unwrap();
    PathBuf::from(if cfg!(windows) {
        name.replace('/', r"\")
    } else {
        name.replacen("C:/", "C:\\", 1)
    })
}

/// Ce que l'on compare : les fichiers et leur contenu, les dossiers, et le registre.
#[derive(Debug, PartialEq, Eq)]
pub struct Photo {
    files: Vec<(String, Vec<u8>)>,
    values: BTreeMap<Name, Data>,
    keys: BTreeSet<String>,
}

impl World {
    /// Un compte qui a déjà draw.io, Visio et un schéma à côté.
    pub fn new() -> Self {
        let disk = FakeDisk::default();
        let places = places();
        for folder in [
            &places.local_data.join("Programs"),
            &places.local_data.join("kyfTopo").join("reglages"),
            &places.desktop,
            &places.start_menu,
            &places.windows,
            places.documents.as_ref().unwrap(),
        ] {
            disk.make_folder(folder).unwrap();
        }
        let machine = FakeMachine {
            disk: disk.clone(),
            state: Rc::default(),
        };
        let world = Self { disk, machine };
        world.put(
            &places
                .local_data
                .join("kyfTopo")
                .join("reglages")
                .join("reglages.json"),
            b"{}",
        );
        world.put(&places.documents.unwrap().join("schema.kyftopo"), b"un schema");
        for (key, name, data) in [
            (r"Software\Classes\.drawio", "", Data::text("draw.io")),
            (r"Software\Classes\.vsdx", "", Data::text("Visio.Drawing.15")),
            (
                r"Software\Classes\.vsdx\OpenWithProgids",
                "Visio.Drawing.15",
                Data::nothing(),
            ),
            (
                r"Software\Classes\Applications\autre.exe",
                "FriendlyAppName",
                Data::text("Autre"),
            ),
            (
                r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Autre",
                "DisplayName",
                Data::text("Autre"),
            ),
        ] {
            world.machine.make_key(key);
            let mut state = world.machine.state.borrow_mut();
            state.values.insert((key.to_owned(), name.to_owned()), data);
        }
        world.disk.restart();
        world
    }

    pub fn engine(&self) -> Engine<'_, FakeDisk, FakeMachine> {
        Engine::new(&self.disk, &self.machine)
    }

    pub fn put(&self, path: &Path, bytes: &[u8]) {
        self.disk.make_folder(path.parent().unwrap()).unwrap();
        self.disk.put(path.to_str().unwrap(), bytes);
    }

    pub fn content(&self, path: &Path) -> Option<Vec<u8>> {
        self.disk.content(path.to_str().unwrap())
    }

    /// Pareil, par un nom que rend `names`.
    pub fn content_of(&self, name: &Path) -> Option<Vec<u8>> {
        self.content(&native(name))
    }

    pub fn value(&self, key: &str, name: &str) -> Option<String> {
        let data = self
            .machine
            .state
            .borrow()
            .values
            .get(&(key.to_owned(), name.to_owned()))
            .cloned();
        data.map(|data| data.as_text().unwrap_or_default())
    }

    pub fn photo(&self) -> Photo {
        let state = self.machine.state.borrow();
        let files = self.disk.names().into_iter().map(|name| {
            let native = if cfg!(windows) {
                name.replace('/', r"\")
            } else {
                name.clone()
            };
            // Sous Linux, `names` a changé la barre du disque.
            let bytes = self
                .disk
                .content(&native)
                .or_else(|| self.disk.content(&name.replacen("C:/", "C:\\", 1)));
            (name, bytes.unwrap())
        });
        Photo {
            files: files.collect(),
            values: state.values.clone(),
            keys: state.keys.clone(),
        }
    }

    /// Les mêmes disques après une coupure, chacun avec le registre tel qu'il était.
    pub fn after_reboot(&self) -> Vec<Self> {
        let worlds = self.disk.after_reboot().into_iter().map(|disk| {
            let state = self.machine.state.borrow().clone();
            let machine = FakeMachine {
                disk: disk.clone(),
                state: Rc::new(RefCell::new(state)),
            };
            Self { disk, machine }
        });
        worlds.collect()
    }
}

impl FakeMachine {
    /// Une clé, et celles qui la contiennent. Sans compter d'opération.
    pub fn make_key(&self, key: &str) {
        let ends = key.match_indices('\\').map(|(end, _)| end).chain([key.len()]);
        let keys = ends.map(|end| key[..end].to_owned());
        self.state.borrow_mut().keys.extend(keys);
    }

    /// Retire une clé vide, comme le ferait n'importe quel programme. Faux si elle reste. Sans compter d'opération.
    pub fn drop_empty_key(&self, key: &str) -> bool {
        let mut state = self.state.borrow_mut();
        let inside = format!("{key}\\");
        let is_empty = !state.values.keys().any(|(one, _)| one == key)
            && !state.keys.iter().any(|one| one.starts_with(&inside));
        is_empty && state.keys.remove(key)
    }

    /// Une opération de plus, qui échoue si le disque doit tomber en panne ici.
    fn act(&self, name: &str) -> Result<(), Fault> {
        // Ce dossier n'existe pas : en temps normal, le disque répond 3.
        match self.disk.look(&Path::new("/systeme").join(name)) {
            Err(fault) if fault.system != Some(3) => Err(fault),
            _ => Ok(()),
        }
    }
}

/// Ce que le moteur écrit ou retire est dans sa liste fermée, à chaque coupure, annulation et panne de tous ces essais : les clés d'un
/// autre programme, ou d'un paquet de Windows, sont hors de sa portée.
#[track_caller]
fn assert_listed(key: &str) {
    assert!(REGISTRY_KEYS.contains(&key), "hors de la liste : {key}");
}

impl Machine for FakeMachine {
    type Hold = ();
    type Anchor = ();
    type Turn = ();

    fn places(&self) -> Option<Places> {
        Some(places())
    }

    fn free_space(&self, _folder: &Path) -> Result<u64, Fault> {
        self.act("free_space")?;
        Ok(self.state.borrow().free.unwrap_or(u64::MAX))
    }

    fn others(&self, folder: &Path) -> Result<Others, Fault> {
        self.act("others")?;
        Ok(self
            .state
            .borrow()
            .others
            .get(folder)
            .copied()
            .unwrap_or_default())
    }

    fn make_private_folder(&self, folder: &Path) -> Result<(), Fault> {
        self.disk.make_folder(folder)
    }

    fn keep_folder(&self, _folder: &Path) -> Result<(), Fault> {
        self.act("keep_folder")
    }

    fn unlock(&self, path: &Path, _known: Identity) -> Result<(), Fault> {
        self.act("unlock")?;
        let path = path.to_str().unwrap();
        let mut dress = self.disk.dress(path);
        dress.read_only = false;
        self.disk.set_dress(path, dress);
        Ok(())
    }

    fn hold(&self, program: &Path) -> Result<Option<()>, Fault> {
        self.act("hold")?;
        self.disk.look(program)?;
        if self.disk.dress(program.to_str().unwrap()).read_only {
            return Err(Fault::windows(5));
        }
        Ok((!self.state.borrow().is_open).then_some(()))
    }

    fn take_turn(&self) -> Result<Option<()>, Fault> {
        self.act("take_turn")?;
        Ok((!self.state.borrow().is_busy).then_some(()))
    }

    fn value(&self, scope: Scope, key: &str, name: &str) -> Result<Option<Data>, Fault> {
        self.act("value")?;
        let state = self.state.borrow();
        let values = match scope {
            Scope::Me => &state.values,
            Scope::Everyone => &state.common,
        };
        Ok(values.get(&(key.to_owned(), name.to_owned())).cloned())
    }

    fn set_value(&self, key: &str, name: &str, data: &Data) -> Result<(), Fault> {
        assert_listed(key);
        // Windows crée d'abord la clé, puis la valeur : une coupure tombe aussi entre les deux.
        self.act("create_key")?;
        self.make_key(key);
        self.act("set_value")?;
        self.state
            .borrow_mut()
            .values
            .insert((key.to_owned(), name.to_owned()), data.clone());
        Ok(())
    }

    fn remove_value(&self, key: &str, name: &str) -> Result<(), Fault> {
        assert_listed(key);
        self.act("remove_value")?;
        self.state
            .borrow_mut()
            .values
            .remove(&(key.to_owned(), name.to_owned()));
        Ok(())
    }

    fn has_key(&self, key: &str) -> Result<bool, Fault> {
        self.act("has_key")?;
        Ok(self.state.borrow().keys.contains(key))
    }

    fn remove_empty_key(&self, key: &str) -> Result<bool, Fault> {
        assert_listed(key);
        self.act("remove_empty_key")?;
        let mut state = self.state.borrow_mut();
        let inside = format!("{key}\\");
        let is_empty = !state.values.keys().any(|(one, _)| one == key)
            && !state.keys.iter().any(|one| one.starts_with(&inside));
        if is_empty {
            state.keys.remove(key);
        }
        Ok(is_empty)
    }

    /// Ici, un raccourci est un fichier qui contient le chemin du programme.
    fn shortcut_target(&self, shortcut: &Path) -> Option<PathBuf> {
        let (bytes, _guard) = self.disk.read(shortcut).ok()?;
        let text = String::from_utf8(bytes).ok()?;
        Some(text.strip_prefix("vers ")?.into())
    }

    fn write_shortcut(&self, shortcut: &Path, program: &Path) -> Result<(), Fault> {
        let mut file = self.disk.create(shortcut, Secrecy::Ordinary)?;
        self.disk
            .write(&mut file, format!("vers {}", program.display()).as_bytes())?;
        self.disk.flush(&mut file)
    }

    fn announce(&self) {
        self.state.borrow_mut().announced += 1;
    }
}
