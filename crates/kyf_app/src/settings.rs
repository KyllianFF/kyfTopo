//! Les réglages gardés sur ce poste (planche 4A) : pour l'instant, le thème.
//!
//! Un seul fichier, `reglages.json`, que plusieurs fenêtres partagent. Il se lit comme s'il venait d'ailleurs : sa taille est bornée, et
//! un mot inconnu vaut la valeur de départ. Il ne porte ni schéma, ni adresse, ni chemin.

use crate::files::Folders;
use kyf_storage::{Cause, Disk, Drawer, SystemDisk};
use serde_json::{Map, Value};
use std::fmt;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::Duration;

const NAME: &str = "reglages.json";
/// Un fichier abîmé, gardé de côté : ce nom, puis l'heure.
const BROKEN: &str = "reglages-abime-";
/// Autant de ces copies, au plus.
const MAX_BROKEN: usize = 3;
/// Taille du fichier, au plus, en octets.
const MOST: usize = 64 * 1024;
/// La forme du fichier. Une version plus récente peut en dire plus : ce que l'on n'y comprend pas reste, et son numéro aussi.
const FORM: u64 = 1;

const VERSION_KEY: &str = "version";
const THEME_KEY: &str = "theme";

/// Le thème de la fenêtre. Le contraste élevé de Windows passe avant lui.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Theme {
    /// Comme Windows, même s'il change en cours de route.
    #[default]
    System,
    /// Clair.
    Light,
    /// Foncé.
    Dark,
}

impl Theme {
    const ALL: [Self; 3] = [Self::System, Self::Light, Self::Dark];

    /// Son mot dans le fichier. Il ne change jamais.
    fn word(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }
}

/// Tous les réglages, chacun avec une valeur permise.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Settings {
    /// Le thème.
    pub theme: Theme,
}

impl Settings {
    /// Chaque réglage se lit seul : l'un d'eux, illisible, ne perd pas les autres.
    fn of(page: &Map<String, Value>) -> Self {
        let word = page.get(THEME_KEY).and_then(Value::as_str);
        let theme = Theme::ALL.into_iter().find(|theme| Some(theme.word()) == word);
        Self {
            theme: theme.unwrap_or_default(),
        }
    }
}

/// Un réglage que l'on change. Les autres restent ce qu'ils sont dans le fichier : une autre fenêtre a pu les changer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// Le thème.
    Theme(Theme),
}

impl Change {
    fn put(self, page: &mut Map<String, Value>) {
        let (key, value) = match self {
            Self::Theme(theme) => (THEME_KEY, theme.word()),
        };
        page.insert(key.to_owned(), value.into());
    }
}

/// Le fichier des réglages, dans son dossier.
#[derive(Clone)]
pub struct SettingsFile(Drawer);

/// Sans chemin : il porte le nom de l'utilisateur.
impl fmt::Debug for SettingsFile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SettingsFile")
    }
}

impl SettingsFile {
    /// Dans ce dossier-là. Rien n'est créé avant la première écriture.
    pub fn new(folder: PathBuf) -> Self {
        Self(Drawer::new(folder))
    }

    /// Les réglages. Absent, illisible ou abîmé, le fichier laisse les valeurs de départ, et rien n'y change.
    pub fn read<D: Disk>(&self, disk: &D) -> Settings {
        let bytes = self.0.read_at_most(disk, NAME, MOST).ok().flatten();
        let page = bytes.and_then(|bytes| parse(&bytes));
        page.map(|page| Settings::of(&page)).unwrap_or_default()
    }

    /// Change un réglage, et laisse le reste du fichier comme il est. Un fichier abîmé est d'abord gardé de côté ; trop
    /// gros, il s'en va. Faux si ce n'est pas certain : le fichier est alors l'ancien ou le nouveau, entier, ou le trop gros est parti.
    pub fn keep<D: Disk>(&self, disk: &D, change: Change) -> bool {
        let _lock = self.0.hold(disk);
        let read = self.0.read_at_most(disk, NAME, MOST);
        let is_large = matches!(&read, Err(error) if error.cause == Cause::TooLarge);
        let page = match read {
            Ok(None) => Some(Map::new()),
            Ok(Some(bytes)) => parse(&bytes),
            Err(_) if is_large => None,
            // Il est peut-être bon : ne pas écrire par-dessus.
            Err(_) => return false,
        };
        let is_broken = page.is_none();
        let mut page = page.unwrap_or_default();
        change.put(&mut page);
        page.entry(VERSION_KEY).or_insert(FORM.into());
        let bytes = Value::Object(page).to_string();
        // Plus gros, il ne se relirait pas.
        if bytes.len() > MOST {
            return false;
        }
        let is_free = match (is_broken, is_large) {
            (false, _) => true,
            (true, false) => self.put_aside(disk),
            // Ce n'est pas de nous, et il n'a jamais rien réglé : le garder remplirait le disque.
            (true, true) => self.0.remove(disk, NAME),
        };
        is_free && self.0.write(disk, NAME, bytes.as_bytes()).is_ok()
    }

    /// Garde de côté le fichier abîmé, et retire les plus anciennes copies. Faux s'il est resté à sa place.
    fn put_aside<D: Disk>(&self, disk: &D) -> bool {
        let aside = format!("{BROKEN}{}.json", disk.now().as_millis());
        if self.0.set_aside(disk, NAME, &aside).is_err() {
            return false;
        }
        // Leur nom porte l'heure : dans l'ordre, les plus anciennes d'abord.
        let mut copies = self.0.names(disk);
        copies.retain(|name| name.starts_with(BROKEN));
        copies.sort_by_key(|name| (name.len(), name.clone()));
        let excess = copies.len().saturating_sub(MAX_BROKEN);
        for name in &copies[..excess] {
            self.0.remove(disk, name);
        }
        true
    }
}

/// Ce que dit le fichier. `None` : il est abîmé. Vide, il ne dit rien.
fn parse(bytes: &[u8]) -> Option<Map<String, Value>> {
    if bytes.is_empty() {
        return Some(Map::new());
    }
    serde_json::from_slice(bytes).ok()
}

/// Garde les réglages, sur un fil à part : la fenêtre n'attend jamais le disque.
#[derive(Debug)]
pub struct Keeper {
    file: SettingsFile,
    line: Option<Line>,
}

#[derive(Debug)]
struct Line {
    changes: Sender<Change>,
    /// Ne reçoit rien : il se ferme quand le fil a fini.
    end: Receiver<()>,
}

impl Keeper {
    /// Pour ces dossiers. Ne lit et ne crée rien.
    pub fn new(folders: &Folders) -> Self {
        Self {
            file: SettingsFile::new(folders.settings.clone()),
            line: None,
        }
    }

    /// Les réglages de ce poste. Attend le disque : à appeler au lancement, avant que la fenêtre se montre.
    pub fn read(&self) -> Settings {
        self.file.read(&SystemDisk)
    }

    /// Garde ce choix, après les précédents. S'il ne peut pas s'écrire, il vaut pour cette fenêtre seulement.
    pub fn keep(&mut self, change: Change) {
        if self.line.is_none() {
            self.line = self.start();
        }
        if let Some(line) = &self.line {
            let _ = line.changes.send(change);
        }
    }

    /// `None` : le système ne donne pas de fil.
    fn start(&self) -> Option<Line> {
        let (changes, asked) = channel();
        let (done, end) = channel();
        let file = self.file.clone();
        let work = move || {
            let _done: Sender<()> = done;
            for change in asked {
                file.keep(&SystemDisk, change);
            }
        };
        thread::Builder::new()
            .name("reglages".to_owned())
            .spawn(work)
            .ok()?;
        Some(Line { changes, end })
    }

    /// kyfTopo se ferme : laisse finir ce qui est demandé, `limit` au plus.
    pub fn finish(&mut self, limit: Duration) {
        if let Some(Line { changes, end }) = self.line.take() {
            drop(changes);
            let _ = end.recv_timeout(limit);
        }
    }
}
