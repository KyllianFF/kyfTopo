//! Les réglages gardés sur ce poste (planche 4A).
//!
//! Un seul fichier, `reglages.json`, que plusieurs fenêtres partagent. Il se lit comme s'il venait d'ailleurs : sa taille est bornée, et
//! un mot inconnu vaut la valeur de départ. Deux réglages font exception, parce qu'un mauvais choix coûterait : ce qui se masque à
//! l'export, et combien de versions se gardent. Écrits mais illisibles, ils sont perdus : tout se masque, le plus de versions reste, et
//! [`Settings::is_hidden_lost`] le dit. Il ne porte ni schéma, ni adresse ; un seul chemin, celui du dossier par défaut s'il a été choisi.

pub mod page;

use crate::display::Level;
use crate::exporting::mask::Hidden;
use crate::files::Folders;
use kyf_model::{CableShape, LabelSettings};
use kyf_storage::{Cause, Disk, Drawer, SystemDisk};
use serde_json::{Map, Value};
use std::fmt;
use std::path::{Path, PathBuf};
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
const TEXT_KEY: &str = "textSize";
const MOTION_KEY: &str = "animations";
const GRID_KEY: &str = "showGrid";
const SNAP_KEY: &str = "snap";
const SHAPE_KEY: &str = "cables";
const LEVEL_KEY: &str = "labels";
const FOLDER_KEY: &str = "folder";
const KEPT_KEY: &str = "keptVersions";
const NAMES_KEY: &str = "hideNames";
const ADDRESSES_KEY: &str = "hideAddresses";
/// Ce qu'un fichier abîmé faisait perdre : écrits sans valeur, ils restent perdus au lancement suivant.
const DEAR: [&str; 3] = [KEPT_KEY, NAMES_KEY, ADDRESSES_KEY];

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

/// Ce qui bouge. Windows passe avant : s'il les coupe, rien ne bouge.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Motion {
    /// Tout.
    #[default]
    All,
    /// Ce qui dit d'où vient un panneau ou un message, et non le relief des équipements.
    Essential,
    /// Rien.
    Still,
}

impl Motion {
    const ALL: [Self; 3] = [Self::All, Self::Essential, Self::Still];

    fn word(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Essential => "essential",
            Self::Still => "none",
        }
    }
}

/// Les tailles du texte, en centièmes.
pub const TEXT_SIZES: [u16; 5] = [90, 100, 115, 130, 150];
/// La taille de départ.
pub const TEXT_SIZE: u16 = 100;
/// Combien de versions d'un schéma se gardent, au choix. Jamais moins qu'avant ce réglage.
pub const KEPT_VERSIONS: [usize; 3] = [kyf_storage::LAST_VERSIONS, 100, 200];

const SHAPES: [(CableShape, &str); 3] = [
    (CableShape::Straight, "straight"),
    (CableShape::Angled, "angled"),
    (CableShape::Curved, "curved"),
];
const LEVELS: [(Level, &str); 3] = [
    (Level::Names, "names"),
    (Level::Addresses, "addresses"),
    (Level::All, "all"),
];

/// Ce que montre un schéma neuf.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NewLook {
    /// La forme de ses câbles.
    pub shape: CableShape,
    /// Ce qui s'y écrit.
    pub level: Level,
}

/// Ce qu'un schéma neuf montrait avant ces réglages.
impl Default for NewLook {
    fn default() -> Self {
        Self {
            shape: CableShape::default(),
            level: Level::of(LabelSettings::default()).unwrap_or(Level::All),
        }
    }
}

/// Tous les réglages, chacun avec une valeur permise.
#[derive(Clone, PartialEq, Eq)]
pub struct Settings {
    /// Le thème.
    pub theme: Theme,
    /// La taille du texte de toute l'interface : l'une de [`TEXT_SIZES`]. Le plan a son propre zoom.
    pub text_size: u16,
    /// Les animations.
    pub motion: Motion,
    /// Vrai si le quadrillage se voit.
    pub has_grid: bool,
    /// Vrai si les équipements s'alignent seuls. Faux : au pixel près, comme avec Alt.
    pub snaps: bool,
    /// Ce que montre un schéma neuf.
    pub look: NewLook,
    /// Le dossier où les fenêtres de fichiers s'ouvrent. `None` : celui de toujours.
    pub folder: Option<PathBuf>,
    /// Combien de versions de chaque schéma se gardent : l'une de [`KEPT_VERSIONS`].
    pub kept_versions: usize,
    /// Ce qui se masque d'office à l'export.
    pub hidden: Hidden,
    /// Vrai si ce choix n'a pas pu se relire. Tout se masque alors, et il faut le dire.
    pub is_hidden_lost: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: Theme::default(),
            text_size: TEXT_SIZE,
            motion: Motion::default(),
            has_grid: true,
            snaps: true,
            look: NewLook::default(),
            folder: None,
            kept_versions: KEPT_VERSIONS[0],
            hidden: Hidden::default(),
            is_hidden_lost: false,
        }
    }
}

/// Sans le dossier : il porte le nom de l'utilisateur.
impl fmt::Debug for Settings {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Settings")
            .field("theme", &self.theme)
            .field("text_size", &self.text_size)
            .field("motion", &self.motion)
            .field("has_grid", &self.has_grid)
            .field("snaps", &self.snaps)
            .field("look", &self.look)
            .field("has_folder", &self.folder.is_some())
            .field("kept_versions", &self.kept_versions)
            .field("hidden", &self.hidden)
            .field("is_hidden_lost", &self.is_hidden_lost)
            .finish()
    }
}

/// Celui que dit ce mot.
fn named<T: Copy>(all: &[(T, &str)], value: Option<&Value>) -> Option<T> {
    let word = value?.as_str()?;
    all.iter().find(|(_, own)| *own == word).map(|(one, _)| *one)
}

impl Settings {
    /// Chaque réglage se lit seul : l'un d'eux, illisible, ne perd pas les autres.
    fn of(page: &Map<String, Value>) -> Self {
        let start = Self::default();
        let truth = |key: &str, start: bool| page.get(key).and_then(Value::as_bool).unwrap_or(start);
        let number = |key: &str| page.get(key).and_then(Value::as_u64);
        let size = |own: &u16| Some(u64::from(*own)) == number(TEXT_KEY);
        // Absent, il n'a jamais été choisi. Là sans être compris, il est perdu.
        let hides = |key: &str| match page.get(key) {
            None => Some(false),
            Some(value) => value.as_bool(),
        };
        // L'un des deux perdu : tout se masque, jusqu'à ce que l'utilisateur choisisse.
        let hidden = match (hides(NAMES_KEY), hides(ADDRESSES_KEY)) {
            (Some(names), Some(addresses)) => Some(Hidden { names, addresses }),
            _ => None,
        };
        let kept = |own: &usize| Some(*own as u64) == number(KEPT_KEY);
        let folder = page.get(FOLDER_KEY).and_then(Value::as_str).map(PathBuf::from);
        Self {
            theme: named(&Theme::ALL.map(|one| (one, one.word())), page.get(THEME_KEY)).unwrap_or_default(),
            text_size: TEXT_SIZES.into_iter().find(size).unwrap_or(start.text_size),
            motion: named(&Motion::ALL.map(|one| (one, one.word())), page.get(MOTION_KEY))
                .unwrap_or_default(),
            has_grid: truth(GRID_KEY, start.has_grid),
            snaps: truth(SNAP_KEY, start.snaps),
            look: NewLook {
                shape: named(&SHAPES, page.get(SHAPE_KEY)).unwrap_or(start.look.shape),
                level: named(&LEVELS, page.get(LEVEL_KEY)).unwrap_or(start.look.level),
            },
            folder: folder.filter(|folder| folder.is_absolute()),
            kept_versions: match page.get(KEPT_KEY) {
                None => start.kept_versions,
                Some(_) => KEPT_VERSIONS.into_iter().find(kept).unwrap_or(MOST_KEPT),
            },
            hidden: hidden.unwrap_or(Hidden {
                names: true,
                addresses: true,
            }),
            is_hidden_lost: hidden.is_none(),
        }
    }

    /// Ceux d'un fichier qui ne se lit pas : ce qui se masquait, et combien de versions se gardaient, ne se savent plus.
    fn lost() -> Self {
        let mut page = Map::new();
        lose(&mut page);
        Self::of(&page)
    }

    /// Fait ce changement.
    pub fn apply(&mut self, change: &Change) {
        match change {
            Change::Theme(theme) => self.theme = *theme,
            Change::TextSize(size) => self.text_size = *size,
            Change::Motion(motion) => self.motion = *motion,
            Change::Grid(has_grid) => self.has_grid = *has_grid,
            Change::Snap(snaps) => self.snaps = *snaps,
            Change::Shape(shape) => self.look.shape = *shape,
            Change::Level(level) => self.look.level = *level,
            Change::Folder(folder) => self.folder.clone_from(folder),
            Change::KeptVersions(count) => self.kept_versions = *count,
            Change::Hidden(hidden) => (self.hidden, self.is_hidden_lost) = (*hidden, false),
        }
    }
}

/// Le plus de versions que l'on puisse garder.
const MOST_KEPT: usize = KEPT_VERSIONS[KEPT_VERSIONS.len() - 1];

/// Marque comme perdu ce qui coûterait à se tromper.
fn lose(page: &mut Map<String, Value>) {
    for key in DEAR {
        page.insert(key.to_owned(), Value::Null);
    }
}

/// Un réglage que l'on change. Les autres restent ce qu'ils sont dans le fichier : une autre fenêtre a pu les changer.
#[derive(Clone, PartialEq, Eq)]
pub enum Change {
    /// Le thème.
    Theme(Theme),
    /// La taille du texte, l'une de [`TEXT_SIZES`].
    TextSize(u16),
    /// Les animations.
    Motion(Motion),
    /// Montrer le quadrillage.
    Grid(bool),
    /// Aligner seul les équipements.
    Snap(bool),
    /// La forme des câbles d'un schéma neuf.
    Shape(CableShape),
    /// Ce qui s'écrit sur un schéma neuf.
    Level(Level),
    /// Le dossier par défaut. `None` : celui de toujours.
    Folder(Option<PathBuf>),
    /// Combien de versions de chaque schéma se gardent, l'un de [`KEPT_VERSIONS`].
    KeptVersions(usize),
    /// Ce qui se masque d'office à l'export. Répond aussi à un choix perdu.
    Hidden(Hidden),
}

/// Sans le dossier : il porte le nom de l'utilisateur.
impl fmt::Debug for Change {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut page = Map::new();
        self.put(&mut page);
        page.remove(FOLDER_KEY);
        write!(f, "Change({})", Value::Object(page))
    }
}

impl Change {
    fn put(&self, page: &mut Map<String, Value>) {
        let word = |value: &'static str| Value::from(value);
        let (key, value) = match self {
            Self::Theme(theme) => (THEME_KEY, word(theme.word())),
            Self::TextSize(size) => (TEXT_KEY, (*size).into()),
            Self::Motion(motion) => (MOTION_KEY, word(motion.word())),
            Self::Grid(has_grid) => (GRID_KEY, (*has_grid).into()),
            Self::Snap(snaps) => (SNAP_KEY, (*snaps).into()),
            Self::Shape(shape) => (SHAPE_KEY, word(word_of(&SHAPES, *shape))),
            Self::Level(level) => (LEVEL_KEY, word(word_of(&LEVELS, *level))),
            Self::Folder(folder) => match folder.as_deref().and_then(Path::to_str) {
                Some(folder) => (FOLDER_KEY, folder.into()),
                // Un nom que l'on ne sait pas écrire ne vaut que pour cette fenêtre.
                None => {
                    page.remove(FOLDER_KEY);
                    return;
                }
            },
            Self::KeptVersions(count) => (KEPT_KEY, (*count).into()),
            Self::Hidden(hidden) => {
                page.insert(NAMES_KEY.to_owned(), hidden.names.into());
                (ADDRESSES_KEY, hidden.addresses.into())
            }
        };
        page.insert(key.to_owned(), value);
    }
}

/// Le mot de celui-là.
fn word_of<T: PartialEq>(all: &[(T, &'static str)], one: T) -> &'static str {
    all.iter()
        .find(|(own, _)| *own == one)
        .map_or("", |(_, word)| word)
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

    /// Les réglages. Absent, le fichier laisse les valeurs de départ. Illisible ou abîmé, de même, sauf pour ce qui est alors perdu. Rien
    /// n'y change.
    pub fn read<D: Disk>(&self, disk: &D) -> Settings {
        let page = match self.0.read_at_most(disk, NAME, MOST) {
            Ok(None) => return Settings::default(),
            Ok(Some(bytes)) => parse(&bytes),
            Err(_) => None,
        };
        page.map_or_else(Settings::lost, |page| Settings::of(&page))
    }

    /// Change un réglage, et laisse le reste du fichier comme il est. Un fichier abîmé est d'abord gardé de côté ; trop
    /// gros, il s'en va. Faux si ce n'est pas certain : le fichier est alors l'ancien ou le nouveau, entier, ou le trop gros est parti.
    pub fn keep<D: Disk>(&self, disk: &D, change: &Change) -> bool {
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
        let mut page = page.unwrap_or_else(|| {
            let mut page = Map::new();
            lose(&mut page);
            page
        });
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
                file.keep(&SystemDisk, &change);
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
