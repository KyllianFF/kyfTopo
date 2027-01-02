//! Les réglages gardés sur ce poste (planche 4A).
//!
//! Un seul fichier, `reglages.json`, que plusieurs fenêtres partagent. Il se lit comme s'il venait d'ailleurs : sa taille est bornée, et
//! un mot inconnu vaut la valeur de départ. Deux réglages font exception, parce qu'un mauvais choix coûterait : ce qui se masque à
//! l'export, et combien de versions se gardent. Écrits mais illisibles, ils sont perdus : tout se masque, toutes les versions restent, et
//! [`Settings::is_hidden_lost`] le dit. Il ne porte ni schéma, ni adresse ; un seul chemin, celui du dossier par défaut s'il a été choisi.

pub mod page;

use crate::display::Level;
use crate::exporting::mask::Hidden;
use crate::exporting::sheets::{MAX_FIELD, Paper, Sheets};
use crate::files::Folders;
use kyf_model::{CableShape, LabelSettings, one_line, shorten};
use kyf_storage::{Cause, Disk, Drawer, SystemDisk};
use serde_json::{Map, Value};
use std::fmt;
use std::mem::discriminant;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SendError, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

const NAME: &str = "reglages.json";
/// Un fichier abîmé, gardé de côté : ce nom, puis l'heure.
const BROKEN: &str = "reglages-abime-";
/// Autant de ces copies, au plus.
const MAX_BROKEN: usize = 3;
/// Taille du fichier, au plus, en octets.
const MOST: usize = 64 * 1024;
/// Combien de fois lire un fichier qu'un autre programme tient, comme un antivirus. Chaque lecture attend déjà une seconde.
const READS: usize = 4;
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
const PAPER_KEY: &str = "sheetPaper";
const BLOCK_KEY: &str = "sheetBlock";
const LEGEND_KEY: &str = "sheetLegend";
const AUTHOR_KEY: &str = "sheetAuthor";
/// Les mots du papier.
const PAPERS: [(Paper, &str); 2] = [(Paper::A4, "a4"), (Paper::A3, "a3")];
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
    /// Combien de versions de chaque schéma se gardent : l'une de [`KEPT_VERSIONS`], le nombre d'une version plus récente de kyfTopo, ou
    /// [`ALL_KEPT`].
    pub kept_versions: usize,
    /// Ce qui se masque d'office à l'export.
    pub hidden: Hidden,
    /// Comment un PDF s'imprime d'office : le papier, le cartouche, la légende et le dernier auteur écrit sur ce poste.
    pub sheets: Sheets,
    /// Vrai si ce choix n'a pas pu se relire. Tout se masque alors, et il faut le dire.
    pub is_hidden_lost: bool,
    /// Vrai si rien n'a pu se relire : tous les autres valent ceux de départ.
    pub is_all_lost: bool,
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
            sheets: Sheets::default(),
            is_hidden_lost: false,
            is_all_lost: false,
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
            .field("sheets", &self.sheets)
            .field("is_hidden_lost", &self.is_hidden_lost)
            .field("is_all_lost", &self.is_all_lost)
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
        // Un nombre que nous ne proposons pas vaut aussi : nous effacerions ce qu'une version plus récente garde.
        let kept = number(KEPT_KEY).and_then(|count| usize::try_from(count).ok());
        let kept = kept.filter(|count| *count >= kyf_storage::LAST_VERSIONS);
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
                Some(_) => kept.unwrap_or(ALL_KEPT),
            },
            hidden: hidden.unwrap_or(Hidden {
                names: true,
                addresses: true,
            }),
            sheets: Sheets {
                paper: named(&PAPERS, page.get(PAPER_KEY)).unwrap_or(start.sheets.paper),
                has_block: truth(BLOCK_KEY, start.sheets.has_block),
                has_legend: truth(LEGEND_KEY, start.sheets.has_legend),
                author: page
                    .get(AUTHOR_KEY)
                    .and_then(Value::as_str)
                    .map_or_else(String::new, |author| shorten(&one_line(author), MAX_FIELD).0),
                ..start.sheets
            },
            is_hidden_lost: hidden.is_none(),
            is_all_lost: false,
        }
    }

    /// Ceux d'un fichier qui ne se lit pas : ce qui se masquait, et combien de versions se gardaient, ne se savent plus.
    fn lost() -> Self {
        let mut page = Map::new();
        lose(&mut page);
        Self {
            is_all_lost: true,
            ..Self::of(&page)
        }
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
            Change::Hidden(hidden) => {
                self.hidden = *hidden;
                (self.is_hidden_lost, self.is_all_lost) = (false, false);
            }
            Change::Names(hides) => self.hidden.names = *hides,
            Change::Sheets(sheets) => self.sheets = sheets.kept(),
            Change::Addresses(hides) => self.hidden.addresses = *hides,
        }
    }
}

/// Ce nombre est perdu : toutes les versions se gardent, même au-delà de la place prévue, tant que l'utilisateur n'a pas choisi.
pub const ALL_KEPT: usize = usize::MAX;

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
    /// Tout ce qui se masque d'office à l'export : répond à un choix perdu.
    Hidden(Hidden),
    /// Masquer d'office les noms, ou non. Les adresses ne sont pas récrites : une autre fenêtre a pu les changer.
    Names(bool),
    /// Masquer d'office les adresses, ou non. Pareil.
    Addresses(bool),
    /// Comment un PDF s'imprime d'office. Le titre, la date et les pages n'en font pas partie.
    Sheets(Sheets),
}

/// Sans le dossier ni l'auteur : ils portent le nom de l'utilisateur.
impl fmt::Debug for Change {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut page = Map::new();
        self.put(&mut page);
        page.remove(FOLDER_KEY);
        page.remove(AUTHOR_KEY);
        write!(f, "Change({})", Value::Object(page))
    }
}

impl Change {
    /// Vrai si celui-là rend l'autre, plus ancien, inutile.
    fn replaces(&self, older: &Self) -> bool {
        discriminant(self) == discriminant(older)
            || matches!(
                (self, older),
                (Self::Hidden(_), Self::Names(_) | Self::Addresses(_))
            )
    }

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
            Self::Names(hides) => (NAMES_KEY, (*hides).into()),
            Self::Addresses(hides) => (ADDRESSES_KEY, (*hides).into()),
            Self::Hidden(hidden) => {
                page.insert(NAMES_KEY.to_owned(), hidden.names.into());
                (ADDRESSES_KEY, hidden.addresses.into())
            }
            Self::Sheets(sheets) => {
                page.insert(PAPER_KEY.to_owned(), word(word_of(&PAPERS, sheets.paper)));
                page.insert(BLOCK_KEY.to_owned(), sheets.has_block.into());
                page.insert(LEGEND_KEY.to_owned(), sheets.has_legend.into());
                (AUTHOR_KEY, sheets.author.as_str().into())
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
        let mut page = None;
        for _ in 0..READS {
            match self.0.read_at_most(disk, NAME, MOST) {
                Ok(None) => return Settings::default(),
                // Il est bon, et sera rendu dans un instant.
                Err(error) if error.cause == Cause::Held => continue,
                Ok(Some(bytes)) => page = parse(&bytes),
                Err(_) => {}
            }
            break;
        }
        page.map_or_else(Settings::lost, |page| Settings::of(&page))
    }

    /// Change un réglage, et laisse le reste du fichier comme il est. Un fichier abîmé est d'abord copié de côté ; trop gros, il est
    /// remplacé sans copie. Faux si ce n'est pas certain : le fichier est alors l'ancien ou le nouveau, entier. Il ne manque jamais : ce
    /// serait un premier lancement, et ce qui est perdu ne se dirait plus.
    pub fn keep<D: Disk>(&self, disk: &D, change: &Change) -> bool {
        self.keep_all(disk, std::slice::from_ref(change))
    }

    /// Pareil pour plusieurs, dans cet ordre et d'une seule écriture.
    fn keep_all<D: Disk>(&self, disk: &D, changes: &[Change]) -> bool {
        let _lock = self.0.hold(disk);
        let read = self.0.read_at_most(disk, NAME, MOST);
        let mut broken = Vec::new();
        let page = match read {
            Ok(None) => Some(Map::new()),
            Ok(Some(bytes)) => {
                let page = parse(&bytes);
                if page.is_none() {
                    broken = bytes;
                }
                page
            }
            // Ce n'est pas de nous, et il n'a jamais rien réglé : le garder remplirait le disque.
            Err(error) if error.cause == Cause::TooLarge => None,
            // Il est peut-être bon : ne pas écrire par-dessus.
            Err(_) => return false,
        };
        let mut page = page.unwrap_or_else(|| {
            let mut page = Map::new();
            lose(&mut page);
            page
        });
        for change in changes {
            change.put(&mut page);
        }
        page.entry(VERSION_KEY).or_insert(FORM.into());
        let bytes = Value::Object(page).to_string();
        // Plus gros, il ne se relirait pas.
        if bytes.len() > MOST {
            return false;
        }
        // Vide, il a été coupé net : il n'y a rien à garder de côté.
        (broken.is_empty() || self.copy_aside(disk, &broken))
            && self.0.write(disk, NAME, bytes.as_bytes()).is_ok()
    }

    /// Garde de côté ce que dit le fichier abîmé, qui reste à sa place, et retire les plus anciennes copies. Faux si ce n'est pas fait.
    fn copy_aside<D: Disk>(&self, disk: &D, broken: &[u8]) -> bool {
        // Leur nom porte l'heure : dans l'ordre, les plus anciennes d'abord.
        let copies = || {
            let mut copies = self.0.names(disk);
            copies.retain(|name| name.starts_with(BROKEN));
            copies.sort_by_key(|name| (name.len(), name.clone()));
            copies
        };
        let says = |name: &String| self.0.read_at_most(disk, name, MOST).ok().flatten();
        // Un essai précédent l'a déjà copié, et n'a pas pu écrire la suite : une copie de plus chasserait les autres.
        if copies().iter().any(|name| says(name).as_deref() == Some(broken)) {
            return true;
        }
        let aside = format!("{BROKEN}{}.json", disk.now().as_millis());
        // Deux fichiers abîmés au même instant : le prochain essai aura un autre nom.
        if !matches!(self.0.read_at_most(disk, &aside, MOST), Ok(None))
            || self.0.write(disk, &aside, broken).is_err()
        {
            return false;
        }
        let copies = copies();
        let excess = copies.len().saturating_sub(MAX_BROKEN);
        for name in &copies[..excess] {
            self.0.remove(disk, name);
        }
        true
    }
}

/// Ce que dit le fichier. `None` : il est abîmé, ou vide.
fn parse(bytes: &[u8]) -> Option<Map<String, Value>> {
    serde_json::from_slice(bytes).ok()
}

/// Ajoute ce choix à ceux qui attendent, à la place de celui qu'il remplace.
fn add(waiting: &mut Vec<Change>, change: Change) {
    waiting.retain(|older| !change.replaces(older));
    waiting.push(change);
}

/// Le travail du fil : écrit ce qui arrive, et réessaie ce que le disque refuse, jusqu'à la fermeture.
fn write_all(file: &SettingsFile, asked: &Receiver<Change>, unsaved: &Mutex<Vec<Change>>, wake: &dyn Fn()) {
    // Ce qu'un fil qui n'a pas pu démarrer a laissé.
    let mut waiting = unsaved.lock().unwrap_or_else(PoisonError::into_inner).clone();
    let (mut delay, mut tries) = (RETRIES.0, 0);
    loop {
        let got = if waiting.is_empty() {
            asked.recv().map_err(|_| RecvTimeoutError::Disconnected)
        } else {
            asked.recv_timeout(delay)
        };
        let is_closing = got == Err(RecvTimeoutError::Disconnected);
        if let Ok(change) = got {
            delay = RETRIES.0;
            // Tous ceux qui attendent, d'une seule écriture : à la fermeture, le temps est compté.
            for change in std::iter::once(change).chain(asked.try_iter()) {
                add(&mut waiting, change);
            }
        } else {
            delay = (delay * 2).min(RETRIES.1);
        }
        if !waiting.is_empty() && file.keep_all(&SystemDisk, &waiting) {
            waiting.clear();
        }
        let mut told = unsaved.lock().unwrap_or_else(PoisonError::into_inner);
        let changes = *told != waiting;
        told.clone_from(&waiting);
        drop(told);
        if changes {
            wake();
        }
        if is_closing {
            tries += 1;
            if waiting.is_empty() || tries > LAST_TRIES.0 {
                return;
            }
            thread::sleep(LAST_TRIES.1);
        }
    }
}

/// Le premier délai avant de réessayer d'écrire. Il double à chaque échec, jusqu'au second.
const RETRIES: (Duration, Duration) = (Duration::from_secs(1), Duration::from_secs(30));
/// À la fermeture : combien d'essais de plus, et le temps entre deux. De quoi tenir jusqu'à [`LAST_WAIT`].
const LAST_TRIES: (usize, Duration) = (100, Duration::from_millis(100));
/// Le temps laissé au dernier choix, une fois la fenêtre partie. Écrire, c'est une dizaine de petits accès, et un antivirus peut en
/// retenir plusieurs, une seconde ou deux chacun. Au-delà, le disque ne répond plus, et un programme sans fenêtre n'a pas à rester.
pub const LAST_WAIT: Duration = Duration::from_secs(10);

/// Ce qui n'a pas pu s'écrire, et attend. Le fil l'écrit, la fenêtre le lit.
type Unsaved = Arc<Mutex<Vec<Change>>>;
type Wake = Arc<dyn Fn() + Send + Sync>;

/// Garde les réglages, sur un fil à part : la fenêtre n'attend jamais le disque. Ce qui ne s'écrit pas se réessaie, et se dit.
pub struct Keeper {
    file: SettingsFile,
    line: Option<Sender<Change>>,
    ending: Ending,
    unsaved: Unsaved,
    wake: Wake,
}

impl fmt::Debug for Keeper {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Keeper")
    }
}

/// De quoi attendre le fil d'un [`Keeper`] qui n'est plus là : la fenêtre part d'abord, l'écriture finit sans elle.
///
/// Dedans, ce qui se ferme quand le fil a fini, et ne reçoit rien.
#[derive(Clone, Debug, Default)]
pub struct Ending(Arc<Mutex<Option<Receiver<()>>>>);

impl Ending {
    /// Attend que tout soit écrit, `limit` au plus, ou jusqu'à ce que `gives_up` dise vrai. Revient tout de suite si rien n'attend. Faux
    /// si l'écriture n'a pas fini. À appeler après [`Keeper::leave`] : sans lui, le fil attend d'autres choix.
    pub fn wait(&self, limit: Duration, gives_up: &dyn Fn() -> bool) -> bool {
        let Some(end) = self.0.lock().unwrap_or_else(PoisonError::into_inner).take() else {
            return true;
        };
        let start = Instant::now();
        loop {
            let left = limit.saturating_sub(start.elapsed());
            if end.recv_timeout(left.min(LAST_TRIES.1)) != Err(RecvTimeoutError::Timeout) {
                return true;
            }
            if left.is_zero() || gives_up() {
                return false;
            }
        }
    }
}

impl Keeper {
    /// Pour ces dossiers. Ne lit et ne crée rien.
    pub fn new(folders: &Folders) -> Self {
        Self {
            file: SettingsFile::new(folders.settings.clone()),
            line: None,
            ending: Ending::default(),
            unsaved: Unsaved::default(),
            wake: Arc::new(|| {}),
        }
    }

    /// Appelle ceci, depuis un autre fil, quand [`Self::unsaved`] change. Avant le premier choix.
    #[must_use]
    pub fn waking(self, wake: impl Fn() + Send + Sync + 'static) -> Self {
        Self {
            wake: Arc::new(wake),
            ..self
        }
    }

    /// Les choix que le disque a refusés, et que le fil réessaie. Ils seront perdus si kyfTopo se ferme avant.
    pub fn unsaved(&self) -> Vec<Change> {
        let unsaved = self.unsaved.lock().unwrap_or_else(PoisonError::into_inner);
        unsaved.clone()
    }

    /// Les réglages de ce poste. Attend le disque : à appeler au lancement, avant que la fenêtre se montre.
    pub fn read(&self) -> Settings {
        self.file.read(&SystemDisk)
    }

    /// Garde ce choix, après les précédents. Tant qu'il ne peut pas s'écrire, il est dans [`Self::unsaved`].
    pub fn keep(&mut self, change: Change) {
        if self.line.is_none() {
            self.line = self.start();
        }
        let refused = match &self.line {
            Some(line) => line.send(change).err().map(|SendError(change)| change),
            None => Some(change),
        };
        if let Some(change) = refused {
            // Pas de fil : le prochain choix en redemande un, qui reprend celui-ci.
            self.line = None;
            let mut unsaved = self.unsaved.lock().unwrap_or_else(PoisonError::into_inner);
            add(&mut unsaved, change);
        }
    }

    /// `None` : le système ne donne pas de fil.
    fn start(&self) -> Option<Sender<Change>> {
        let (changes, asked) = channel();
        let (done, end) = channel();
        let (file, unsaved, wake) = (
            self.file.clone(),
            Arc::clone(&self.unsaved),
            Arc::clone(&self.wake),
        );
        let work = move || {
            let _done: Sender<()> = done;
            write_all(&file, &asked, &unsaved, &*wake);
        };
        thread::Builder::new()
            .name("reglages".to_owned())
            .spawn(work)
            .ok()?;
        let mut ending = self.ending.0.lock().unwrap_or_else(PoisonError::into_inner);
        *ending = Some(end);
        Some(changes)
    }

    /// De quoi attendre la fin du fil, une fois la fenêtre partie.
    pub fn ending(&self) -> Ending {
        self.ending.clone()
    }

    /// La fenêtre se ferme, et n'attend pas : plus rien ne se demande, et le fil finit ce qui l'est déjà. [`Self::ending`] l'attend.
    pub fn leave(&mut self) {
        self.line = None;
    }

    /// Les deux d'un coup : ferme, et attend, `limit` au plus.
    pub fn finish(&mut self, limit: Duration) {
        self.leave();
        self.ending.wait(limit, &|| false);
    }
}
