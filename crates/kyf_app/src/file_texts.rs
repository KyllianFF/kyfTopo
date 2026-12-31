//! Les phrases sur les fichiers : le mot d'un onglet, les bandeaux, les questions, les refus. Celles des planches 1F, 1G, 3F et 3G.

use crate::files::{Failure, Foreign, FormatError, Lock, NotOpened, State, Trouble, Unopened, shown_name};
use crate::tabs::{Notice, Tab};
use crate::texts::count;
use kyf_model::{Counted, ModelError};
use kyf_storage::Cause;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Une heure du calendrier de l'utilisateur.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Moment {
    /// L'année.
    pub year: u16,
    /// Le mois, de 1 à 12.
    pub month: u8,
    /// Le jour, de 1 à 31.
    pub day: u8,
    /// L'heure.
    pub hour: u8,
    /// Les minutes.
    pub minute: u8,
}

/// Ce qu'il faut pour écrire une date : l'heure qu'il est, et le calendrier de l'utilisateur.
#[derive(Clone, Copy)]
pub struct Clock<'a> {
    /// Maintenant.
    pub now: Moment,
    /// L'heure locale d'un temps écoulé depuis le 1er janvier 1970.
    pub local: &'a dyn Fn(Duration) -> Moment,
}

const MONTHS: [&str; 12] = [
    "janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.", "déc.",
];

impl Moment {
    /// L'heure de Greenwich d'un temps écoulé depuis le 1er janvier 1970 : pour un système dont on ne sait pas demander l'heure locale.
    pub fn utc(time: Duration) -> Self {
        let minutes = time.as_secs() / 60;
        // Des cycles de 400 ans, qui commencent un 1er mars : le 29 février est alors le dernier jour d'une année.
        let days = minutes / 1_440 + 719_468;
        let day = days % 146_097;
        let year = (day - day / 1_460 + day / 36_524 - day / 146_096) / 365;
        let rest = day - (365 * year + year / 4 - year / 100);
        let month = (5 * rest + 2) / 153;
        let (first, month_number) = (
            (153 * month + 2) / 5,
            if month < 10 { month + 3 } else { month - 9 },
        );
        let whole = days / 146_097 * 400 + year + u64::from(month_number <= 2);
        Self {
            year: u16::try_from(whole).unwrap_or(u16::MAX),
            month: month_number as u8,
            day: (rest - first + 1) as u8,
            hour: (minutes / 60 % 24) as u8,
            minute: (minutes % 60) as u8,
        }
    }

    /// Le nombre de jours, pour savoir si deux dates se suivent.
    fn days(self) -> i64 {
        // L'année commence en mars : le 29 février est alors son dernier jour.
        let (year, month) = (i64::from(self.year), i64::from(self.month));
        let (year, month) = if month <= 2 {
            (year - 1, month + 9)
        } else {
            (year, month - 3)
        };
        year * 365 + year / 4 - year / 100 + year / 400 + (month * 153 + 2) / 5 + i64::from(self.day)
    }

    fn time(self) -> String {
        format!("{}\u{a0}h\u{a0}{:02}", self.hour, self.minute)
    }
}

impl Clock<'_> {
    /// « 14 h 28 », « hier à 17 h 05 », « le 18 déc. à 9 h 40 ».
    pub fn when(&self, time: Duration) -> String {
        let then = (self.local)(time);
        match self.now.days() - then.days() {
            0 => then.time(),
            1 => format!("hier à {}", then.time()),
            _ => {
                let month = MONTHS.get(usize::from(then.month).wrapping_sub(1)).unwrap_or(&"");
                let year = if then.year == self.now.year {
                    String::new()
                } else {
                    format!(" {}", then.year)
                };
                let day = if then.day == 1 {
                    "1er".to_owned()
                } else {
                    then.day.to_string()
                };
                format!("le {day}\u{a0}{month}{year} à {}", then.time())
            }
        }
    }

    /// « à 14 h 28 », « hier à 17 h 05 ».
    fn at(&self, time: Duration) -> String {
        let when = self.when(time);
        if when.starts_with(|first: char| first.is_ascii_digit()) {
            format!("à {when}")
        } else {
            when
        }
    }
}

/// La force d'un mot ou d'un bandeau.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    /// Rien à faire.
    Quiet,
    /// En ambre : le travail est gardé, mais pas dans le fichier.
    Warning,
    /// En rouge : une écriture a échoué.
    Alert,
}

/// Le mot de l'onglet, et sa force. `None` : tout va bien, un point suffit.
pub fn word(state: State) -> Option<(&'static str, Tone)> {
    use Tone::{Alert, Quiet, Warning};
    Some(match state {
        State::Saved | State::Modified | State::Writing | State::NoFile => return None,
        State::ReadOnly(_) => ("lecture seule", Quiet),
        State::Trouble(Trouble::Held(_)) => ("occupé", Warning),
        State::Trouble(Trouble::Unreachable) => ("injoignable", Warning),
        State::Trouble(Trouble::Missing) => ("introuvable", Warning),
        State::Trouble(Trouble::Changed(_)) => ("changé ailleurs", Warning),
        State::Trouble(Trouble::Full) => ("disque plein", Alert),
        State::Trouble(Trouble::Refused) => ("non enregistré", Alert),
        State::Unkept => ("non gardé", Alert),
    })
}

/// L'état, pour le lecteur d'écran et la liste des autres fichiers. « enregistré » seulement s'il l'est.
pub fn state(state: State) -> &'static str {
    match state {
        State::Saved => "enregistré",
        State::Modified | State::Writing => "pas encore écrit",
        State::NoFile => "sans fichier",
        other => word(other).map_or("", |(word, _)| word),
    }
}

/// Ce que dit le lecteur d'écran : « Réseau du siège, onglet 1 sur 3, enregistré ». `rank` commence à 0.
pub fn spoken(tab: &Tab, rank: usize, tabs: usize, now: Duration) -> String {
    let state = state(tab.state(now));
    format!("{}, onglet {} sur {tabs}, {state}", tab.name(), rank + 1)
}

/// L'état en toutes lettres, en tête du menu « ⋯ » et dans la bulle de l'onglet.
pub fn line(tab: &Tab, now: Duration, clock: Clock<'_>) -> String {
    let copy = tab.keeping().has_copy();
    let whole = match tab.state(now) {
        State::Saved => match tab.keeping().place().and_then(|place| place.modified) {
            Some(time) => return format!("Enregistré {}", clock.at(time)),
            None => "Enregistré",
        },
        State::NoFile if copy => "Pas encore de fichier, brouillon gardé",
        State::NoFile => "Pas encore de fichier",
        State::Modified | State::Writing => "Pas encore écrit",
        State::ReadOnly(_) => "Lecture seule",
        State::Trouble(Trouble::Held(_)) => "Occupé par un autre programme",
        State::Trouble(Trouble::Unreachable) => "Dossier injoignable",
        State::Trouble(Trouble::Missing) => "Fichier introuvable",
        State::Trouble(Trouble::Changed(_)) => "Changé ailleurs",
        State::Trouble(Trouble::Full) => "Non enregistré : disque plein",
        State::Trouble(Trouble::Refused) => "Non enregistré",
        State::Unkept => "Non gardé",
    };
    whole.to_owned()
}

/// Ce qu'un bouton fait.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    /// « Enregistrer sous… », sous ce nom ou un autre.
    SaveAs(&'static str),
    /// [`crate::tabs::Tabs::retry`].
    Retry,
    /// [`crate::tabs::Choice::Again`].
    Choose,
    /// Choisir un fichier, puis [`crate::tabs::Tabs::find`].
    Find,
    /// [`crate::tabs::Tabs::reopen`].
    Reopen,
    /// Choisir un fichier à ouvrir.
    Open,
}

const ELSEWHERE: Button = Button::SaveAs("Enregistrer ailleurs…");
const COPY: Button = Button::SaveAs("Enregistrer une copie…");
const SAVE: Button = Button::SaveAs("Enregistrer…");

impl Button {
    /// Son texte.
    pub fn text(self) -> &'static str {
        match self {
            Self::SaveAs(text) => text,
            Self::Retry => "Réessayer",
            Self::Choose => "Choisir…",
            Self::Find => "Chercher le fichier…",
            Self::Reopen => "Rouvrir",
            Self::Open => "Choisir un autre fichier…",
        }
    }
}

/// Un bandeau, au-dessus du plan.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Banner {
    /// Le début, en gras.
    pub title: String,
    /// La suite.
    pub text: String,
    /// Sa force.
    pub tone: Tone,
    /// Ses boutons, dans l'ordre.
    pub buttons: Vec<Button>,
}

/// Le bandeau d'un schéma, s'il lui en faut un. Il ne parle d'un brouillon que si le brouillon est écrit.
pub fn banner(tab: &Tab, now: Duration, clock: Clock<'_>) -> Option<Banner> {
    let keeping = tab.keeping();
    let is_kept = keeping.has_copy();
    let kept = |text: &str| {
        if is_kept {
            format!("{text} Votre travail est dans un brouillon.")
        } else {
            text.to_owned()
        }
    };
    let failed = || {
        let time = keeping.place().and_then(|place| place.modified);
        let time = time.filter(|_| keeping.is_intact());
        match (is_kept, time) {
            (true, Some(time)) => format!(
                "Votre travail continue dans un brouillon ; le fichier {} est intact.",
                of(&clock.when(time))
            ),
            (true, None) => "Votre travail continue dans un brouillon.".to_owned(),
            (false, Some(time)) => format!("Le fichier {} est intact.", of(&clock.when(time))),
            (false, None) => String::new(),
        }
    };
    let (tone, title, text, buttons): (_, &str, _, &[Button]) = match tab.state(now) {
        State::Saved | State::Modified | State::Writing | State::NoFile => return None,
        State::Trouble(Trouble::Held(false)) => return None,
        State::Trouble(Trouble::Held(true)) => (
            Tone::Warning,
            "Un autre programme tient ce fichier.",
            kept("kyfTopo réessaie toutes les 2 secondes."),
            &[ELSEWHERE],
        ),
        State::Trouble(Trouble::Unreachable) => (
            Tone::Warning,
            "Le dossier de ce fichier ne répond pas.",
            kept("Rebranchez le disque ou le partage : kyfTopo réessaie."),
            &[ELSEWHERE],
        ),
        State::Trouble(Trouble::Missing) => (
            Tone::Warning,
            "Le fichier n'est plus à sa place.",
            "Votre schéma est toujours là, entier.".to_owned(),
            &[Button::Find, Button::SaveAs("Enregistrer sous…")],
        ),
        State::Trouble(Trouble::Changed(_)) => {
            let text = if is_kept {
                "L'enregistrement attend votre choix ; votre travail est dans un brouillon."
            } else {
                "L'enregistrement attend votre choix."
            };
            (
                Tone::Warning,
                "Ce fichier a changé ailleurs.",
                text.to_owned(),
                &[Button::Choose],
            )
        }
        State::Trouble(Trouble::Full) => (
            Tone::Alert,
            "Non enregistré : disque plein.",
            failed(),
            &[ELSEWHERE],
        ),
        State::Trouble(Trouble::Refused) => {
            let title = match keeping.failure().and_then(Failure::cause) {
                Some(Cause::Refused) => "Non enregistré : Windows refuse l'écriture.".to_owned(),
                Some(Cause::ReadOnly) => {
                    "Non enregistré : ce fichier est maintenant en lecture seule.".to_owned()
                }
                Some(Cause::RightsLost) => {
                    "Non enregistré : les droits de ce fichier ne se recopient pas.".to_owned()
                }
                _ => {
                    let code = keeping.failure().map_or("", Failure::code);
                    format!("Non enregistré ({code}).")
                }
            };
            return Some(Banner {
                title: spaced(&title),
                text: spaced(&failed()),
                tone: Tone::Alert,
                buttons: vec![Button::Retry, ELSEWHERE],
            });
        }
        State::ReadOnly(lock) => (Tone::Quiet, "Lecture seule.", locked(lock).to_owned(), &[COPY]),
        State::Unkept => {
            let is_full = |failure: Option<&Failure>| failure.and_then(Failure::cause) == Some(Cause::Full);
            let text = if is_full(keeping.copy_failure()) || is_full(keeping.failure()) {
                "Le disque est plein. Libérez de la place, ou enregistrez ailleurs avant de fermer."
            } else {
                "Enregistrez ailleurs avant de fermer."
            };
            (
                Tone::Alert,
                "Votre travail n'est gardé nulle part.",
                text.to_owned(),
                &[ELSEWHERE],
            )
        }
    };
    Some(Banner {
        title: spaced(title),
        text: spaced(&text),
        tone,
        buttons: buttons.to_vec(),
    })
}

fn locked(lock: Lock) -> &'static str {
    match lock {
        Lock::Attribute => "Ce fichier est protégé contre les modifications.",
        Lock::Right => "Windows ne vous laisse pas écrire dans ce fichier.",
        Lock::Newer => {
            "Ce fichier vient d'une version plus récente de kyfTopo. L'ouvrir ici ne le change pas."
        }
    }
}

/// « de 14 h 10 », « d'hier à 17 h 05 », « du 18 déc. à 9 h 40 ».
fn of(when: &str) -> String {
    match when.strip_prefix("le ") {
        Some(day) => format!("du {day}"),
        None if when.starts_with('h') => format!("d'{when}"),
        None => format!("de {when}"),
    }
}

/// Une phrase, avec son nom en gras et son bouton.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Phrase {
    /// Le début, en gras.
    pub name: Option<String>,
    /// La suite, telle quelle.
    pub text: String,
    /// Son bouton.
    pub button: Option<Button>,
}

/// Essayer de modifier un schéma que l'on regarde seulement.
pub fn read_only() -> Phrase {
    phrase(
        None,
        "Lecture seule : enregistrez une copie pour la modifier.",
        Some(COPY),
    )
}

/// Un message bref.
pub fn notice(notice: &Notice) -> Phrase {
    let bold = |name: &str, text: &str, button| phrase(Some(name), text, button);
    match notice {
        Notice::Saved(name) => bold(name, " est enregistré.", None),
        Notice::Reloaded(name) => phrase(
            None,
            &format!("« {name} » a changé ailleurs. Voici la nouvelle version."),
            None,
        ),
        Notice::AlreadyOpen(name) => bold(name, " était déjà ouvert. Voici son onglet.", None),
        Notice::TakenBy(name) => phrase(
            None,
            &format!("« {name} » est ouvert dans un autre onglet. Choisissez un autre nom."),
            None,
        ),
        Notice::ClosedWithoutFile(name) => {
            bold(name, " fermé. Son brouillon est gardé.", Some(Button::Reopen))
        }
        Notice::Back(name) => bold(
            name,
            " n'avait pas de fichier. Le voici, comme vous l'aviez laissé.",
            Some(SAVE),
        ),
        Notice::Failed(name, failure) => phrase(
            None,
            &format!("« {name} » n'est pas enregistré. {}", why(failure)),
            None,
        ),
        Notice::InClear(name) => phrase(
            None,
            &format!("« {name} » n'est plus chiffré par Windows : cet emplacement ne le permet pas."),
            None,
        ),
        Notice::NotSetAside(name, failure) => phrase(
            None,
            &format!(
                "« {name} » n'a pas pu être écarté : il est toujours là. {}",
                why(failure)
            ),
            None,
        ),
    }
}

fn phrase(name: Option<&str>, text: &str, button: Option<Button>) -> Phrase {
    Phrase {
        name: name.map(|name| format!("«\u{a0}{name}\u{a0}»")),
        text: spaced(text),
        button,
    }
}

/// Pourquoi une demande a échoué, en une phrase.
pub fn why(failure: &Failure) -> String {
    let text = match failure.cause() {
        Some(Cause::Full) => "Le disque est plein.",
        Some(Cause::Held) => "Un autre programme tient ce fichier.",
        Some(Cause::Refused) => "Windows ne vous laisse pas écrire à cet endroit.",
        Some(Cause::Missing) => "Le fichier n'est plus à sa place.",
        Some(Cause::Unreachable) => "Ce dossier ne répond pas.",
        Some(Cause::Changed(_)) => "Le fichier a changé ailleurs.",
        Some(Cause::Exists) => "Ce nom est déjà pris.",
        Some(Cause::ReadOnly) => "Ce fichier est en lecture seule.",
        Some(Cause::RightsLost) => "Les droits de ce fichier ne se recopient pas.",
        Some(Cause::Name) => "Windows n'accepte pas ce nom. Choisissez-en un autre.",
        Some(Cause::TooLarge) => "Il est trop gros.",
        Some(Cause::Other) | None => return format!("Cette action a échoué ({}).", failure.code()),
    };
    text.to_owned()
}

/// Une question : son titre, et son texte.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asked {
    /// Le titre.
    pub title: String,
    /// Le texte.
    pub text: String,
}

fn asked(title: &str, text: &str) -> Asked {
    Asked {
        title: spaced(title),
        text: spaced(text),
    }
}

/// Fermer perdrait du travail. Les boutons : « Fermer sans garder », « Enregistrer ailleurs… », « Rester », qui a le clavier.
pub fn leave(name: &str) -> Asked {
    asked(
        &format!("« {name} » n'est pas enregistré"),
        "Ni le fichier ni le brouillon n'ont pu s'écrire. Si vous fermez, vos derniers changements seront perdus.",
    )
}

/// Le fichier a changé ailleurs. Les boutons : « Enregistrer la mienne à côté », « Garder la mienne », « Prendre celle du disque ».
/// Dessous : « Celle que vous ne gardez pas va dans les versions précédentes. »
pub fn conflict(tab: &Tab, clock: Clock<'_>) -> Asked {
    let time = tab.keeping().theirs_at();
    let time = time.map_or_else(String::new, |time| format!(" {}", clock.at(time)));
    asked(
        "Ce fichier a changé ailleurs",
        &format!(
            "« {} » a été modifié{time}, hors de cette fenêtre. L'enregistrement attend votre choix.",
            tab.name()
        ),
    )
}

/// Un fichier porte déjà ce nom.
pub fn replace(path: &Path) -> Asked {
    let name = path.file_name().unwrap_or(path.as_os_str()).to_string_lossy();
    asked(
        &format!("Remplacer « {name} » ?"),
        "Un fichier porte déjà ce nom. Son contenu ira dans les versions précédentes.",
    )
}

/// Un fichier qui ne s'ouvre pas.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal {
    /// Le titre.
    pub title: String,
    /// Pourquoi, et ce qu'on peut faire.
    pub text: String,
    /// La version gardée sur ce poste : son titre, puis sa date et sa taille. [`crate::tabs::Tabs::open_spare`] l'ouvre.
    pub spare: Option<[String; 2]>,
    /// Le bouton, avec « Fermer ». Aucun avec une version gardée : c'est « Ouvrir cette version ».
    pub button: Option<Button>,
}

/// Le refus d'un fichier. Il n'a pas été changé.
pub fn refusal(path: &Path, refused: &NotOpened, clock: Clock<'_>) -> Refusal {
    let name = shown_name(path);
    let mut title = format!("« {name} » ne s'ouvre pas");
    let mut button = Some(Button::Open);
    let mut spare = None;
    let text = match &refused.why {
        Unopened::Foreign(Foreign::KyfRev) => {
            title = format!("« {name} » vient de kyfRev");
            button = None;
            "kyfTopo ne le lit pas encore en entier : ses zones, ses notes et ses autres pages manqueraient. Il s'ouvrira quand \
             rien ne se perdra. D'ici là, continuez-le dans kyfRev : le fichier n'a pas été changé."
                .to_owned()
        }
        Unopened::Foreign(foreign) => format!("{} Le fichier n'a pas été changé.", drawing(*foreign)),
        Unopened::Format(FormatError::NotKyftopo) if refused.spare.is_none() => {
            "Ce n'est pas un schéma de kyfTopo.".to_owned()
        }
        Unopened::Format(FormatError::Newer(_)) => {
            button = None;
            "Il vient d'une version plus récente de kyfTopo. Mettez kyfTopo à jour pour l'ouvrir.".to_owned()
        }
        Unopened::Format(FormatError::Protected | FormatError::Encrypted) => {
            button = None;
            "Ce fichier est protégé par un mot de passe : il faut une version plus récente de kyfTopo."
                .to_owned()
        }
        Unopened::Format(error) if limit(error).is_some() => limit(error).unwrap_or_default(),
        Unopened::Storage(error) => match error.cause {
            Cause::Unreachable => {
                button = Some(Button::Retry);
                "Le dossier de ce fichier ne répond pas. Rebranchez le disque ou le partage, puis réessayez."
                    .to_owned()
            }
            Cause::Refused => "Windows ne vous laisse pas lire ce fichier.".to_owned(),
            Cause::Missing => "Le fichier n'est plus à sa place.".to_owned(),
            Cause::Held => {
                button = Some(Button::Retry);
                "Un autre programme tient ce fichier. Fermez-le, puis réessayez.".to_owned()
            }
            Cause::TooLarge => TOO_LARGE.to_owned(),
            _ => format!("Windows n'a pas pu le lire ({}).", error.code()),
        },
        Unopened::Format(_) | Unopened::Crash => {
            let damaged = "Le fichier est abîmé ou incomplet. Il n'a pas été changé.";
            if let Some(kept) = &refused.spare {
                button = None;
                let devices = kept.session.document().devices().len();
                let word = if devices == 1 {
                    "équipement"
                } else {
                    "équipements"
                };
                let when = capital(&clock.at(kept.taken));
                spare = Some([
                    "Une version est gardée sur ce poste".to_owned(),
                    format!("{when} · {} {word}", count(devices)),
                ]);
                format!("{damaged} Elle s'ouvre à côté, sans fichier. L'original reste où il est.")
            } else {
                format!(
                    "{damaged} Ce poste n'en garde aucune version. Cherchez une copie : dans la Corbeille, une sauvegarde, ou \
                     l'historique de votre dossier synchronisé."
                )
            }
        }
    };
    Refusal {
        title: spaced(&title),
        text: spaced(&text),
        spare,
        button,
    }
}

const TOO_LARGE: &str = "Il dépasse ce que kyfTopo accepte : 136 Mo au plus.";

fn drawing(foreign: Foreign) -> &'static str {
    match foreign {
        Foreign::KyfRev => "Un schéma de kyfRev : kyfTopo ne le lit pas encore en entier.",
        Foreign::DrawIo => "Un dessin de draw.io : kyfTopo ne le lit pas encore.",
        Foreign::Visio => "Un dessin Visio : kyfTopo ne le lit pas encore.",
    }
}

/// Un schéma plus grand que permis : dit la limite.
fn limit(error: &FormatError) -> Option<String> {
    let most = |counted: Counted| {
        let what = match counted {
            Counted::Devices => "équipements",
            Counted::Links => "câbles",
            Counted::Aggregates => "agrégats",
            Counted::Interfaces => "interfaces",
            Counted::Waypoints => "points de passage",
        };
        format!(
            "Il dépasse ce que kyfTopo accepte : {} {what} au plus.",
            count(counted.most())
        )
    };
    match error {
        FormatError::Model(ModelError::TooMany(counted)) => Some(most(*counted)),
        FormatError::TooMany { field, .. } => Some(match *field {
            "devices" => most(Counted::Devices),
            "links" => most(Counted::Links),
            "aggregates" => most(Counted::Aggregates),
            _ => "Il dépasse ce que kyfTopo accepte.".to_owned(),
        }),
        FormatError::TooLarge(_) | FormatError::Model(ModelError::TooLarge) => Some(TOO_LARGE.to_owned()),
        _ => None,
    }
}

/// Plusieurs fichiers demandés, dont ceux-ci ne s'ouvrent pas.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusals {
    /// Le titre.
    pub title: String,
    /// Ce que sont devenus les autres.
    pub text: String,
    /// Chaque fichier, et pourquoi.
    pub lines: Vec<(String, String)>,
}

/// Le refus de plusieurs fichiers, sur `asked` demandés. Pour un seul demandé : [`refusal`].
pub fn refusals(all: &[(PathBuf, NotOpened)], asked: usize, clock: Clock<'_>) -> Refusals {
    let title = match all.len() {
        1 => format!("1 fichier sur {asked} ne s'ouvre pas"),
        refused => format!("{} fichiers sur {asked} ne s'ouvrent pas", count(refused)),
    };
    let text = match asked.saturating_sub(all.len()) {
        0 => String::new(),
        1 => "L'autre est dans son onglet.".to_owned(),
        others => format!("Les {} autres sont dans leurs onglets.", count(others)),
    };
    let line = |(path, refused): &(PathBuf, NotOpened)| {
        let text = match (&refused.why, &refused.spare) {
            (Unopened::Foreign(foreign), _) => drawing(*foreign).to_owned(),
            (_, Some(spare)) => {
                format!(
                    "Abîmé ou incomplet. Version gardée : {}.",
                    clock.when(spare.taken)
                )
            }
            (Unopened::Crash, None) => "Abîmé ou incomplet.".to_owned(),
            (Unopened::Format(error), None) => match error {
                FormatError::NotKyftopo
                | FormatError::Newer(_)
                | FormatError::Protected
                | FormatError::Encrypted => refusal(path, refused, clock).text,
                error => limit(error).unwrap_or_else(|| "Abîmé ou incomplet.".to_owned()),
            },
            (Unopened::Storage(_), None) => refusal(path, refused, clock).text,
        };
        (shown_name(path), spaced(&text))
    };
    Refusals {
        title: spaced(&title),
        text: spaced(&text),
        lines: all.iter().map(line).collect(),
    }
}

fn capital(text: &str) -> String {
    let mut letters = text.chars();
    let first = letters.next().into_iter().flat_map(char::to_uppercase);
    first.chain(letters.clone()).collect()
}

/// Les espaces qui ne se coupent pas : dans les guillemets, et devant une ponctuation double.
fn spaced(text: &str) -> String {
    let mut text = text.replace("« ", "«\u{a0}").replace(" »", "\u{a0}»");
    for mark in [":", ";", "?", "!"] {
        text = text.replace(&format!(" {mark}"), &format!("\u{a0}{mark}"));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: Duration = Duration::from_secs(86_400);

    /// Le 31 décembre 2026 à 14 h 28 ; un jour de moins par jour écoulé en moins.
    fn local(time: Duration) -> Moment {
        let days = time.as_secs() / 86_400;
        let (year, month, day) = match days {
            100 => (2026, 12, 31),
            99 => (2026, 12, 30),
            87 => (2026, 12, 18),
            70 => (2026, 12, 1),
            _ => (2025, 3, 2),
        };
        Moment {
            year,
            month,
            day,
            hour: 14,
            minute: 5,
        }
    }

    fn clock() -> Clock<'static> {
        Clock {
            now: local(DAY * 100),
            local: &local,
        }
    }

    #[test]
    fn les_dates_se_disent_comme_sur_les_planches() {
        for (days, said, of_it) in [
            (100, "14\u{a0}h\u{a0}05", "de 14\u{a0}h\u{a0}05"),
            (99, "hier à 14\u{a0}h\u{a0}05", "d'hier à 14\u{a0}h\u{a0}05"),
            (
                87,
                "le 18\u{a0}déc. à 14\u{a0}h\u{a0}05",
                "du 18\u{a0}déc. à 14\u{a0}h\u{a0}05",
            ),
            (
                70,
                "le 1er\u{a0}déc. à 14\u{a0}h\u{a0}05",
                "du 1er\u{a0}déc. à 14\u{a0}h\u{a0}05",
            ),
            (
                3,
                "le 2\u{a0}mars 2025 à 14\u{a0}h\u{a0}05",
                "du 2\u{a0}mars 2025 à 14\u{a0}h\u{a0}05",
            ),
        ] {
            assert_eq!(clock().when(DAY * days), said);
            assert_eq!(of(said), of_it);
        }
        // La veille du 1er mars, et celle du 1er janvier.
        let at = |year, month, day| {
            Moment {
                year,
                month,
                day,
                ..Moment::default()
            }
            .days()
        };
        assert_eq!(at(2028, 3, 1) - at(2028, 2, 29), 1);
        assert_eq!(at(2027, 3, 1) - at(2027, 2, 28), 1);
        assert_eq!(at(2027, 1, 1) - at(2026, 12, 31), 1);
        assert_eq!(at(2027, 1, 1) - at(2026, 1, 1), 365);
    }

    #[test]
    fn enregistre_ne_se_dit_que_d_un_schema_enregistre() {
        let troubles = [
            Trouble::Held(false),
            Trouble::Held(true),
            Trouble::Unreachable,
            Trouble::Missing,
            Trouble::Changed(false),
            Trouble::Full,
            Trouble::Refused,
        ];
        let others = [State::NoFile, State::Modified, State::Writing, State::Unkept];
        let locks = [Lock::Attribute, Lock::Right, Lock::Newer].map(State::ReadOnly);
        assert_eq!(state(State::Saved), "enregistré");
        for one in troubles
            .map(State::Trouble)
            .into_iter()
            .chain(others)
            .chain(locks)
        {
            assert_ne!(state(one), "enregistré");
            assert_ne!(state(one), "");
        }
    }

    #[test]
    fn l_heure_de_greenwich_se_calcule() {
        for (time, date) in [
            (0, [1970, 1, 1, 0, 0]),
            (951_782_399, [2000, 2, 28, 23, 59]),
            (951_782_400, [2000, 2, 29, 0, 0]),
            (1_798_727_280, [2026, 12, 31, 14, 28]),
            (1_798_761_600, [2027, 1, 1, 0, 0]),
        ] {
            let found = Moment::utc(Duration::from_secs(time));
            let parts = [found.month, found.day, found.hour, found.minute].map(u16::from);
            assert_eq!([&[found.year], &parts[..]].concat(), date);
        }
    }

    fn refused(why: Unopened) -> NotOpened {
        NotOpened { why, spare: None }
    }

    #[test]
    fn un_refus_dit_pourquoi_et_quoi_faire() {
        let path = Path::new("/schemas/Réseau.kyftopo");
        let said = |why| refusal(path, &refused(why), clock());
        let limit = said(Unopened::Format(FormatError::Model(ModelError::TooMany(
            Counted::Devices,
        ))));
        assert_eq!(limit.title, "«\u{a0}Réseau\u{a0}» ne s'ouvre pas");
        assert_eq!(
            limit.text,
            format!(
                "Il dépasse ce que kyfTopo accepte\u{a0}: {} équipements au plus.",
                count(20_000)
            )
        );
        let damaged = said(Unopened::Format(FormatError::Damaged));
        assert!(
            damaged
                .text
                .starts_with("Le fichier est abîmé ou incomplet. Il n'a pas été changé.")
        );
        assert_eq!(damaged.button, Some(Button::Open));
        let foreign = refusal(
            Path::new("/schemas/Agence nord.json"),
            &refused(Unopened::Foreign(Foreign::KyfRev)),
            clock(),
        );
        assert_eq!(foreign.title, "«\u{a0}Agence nord.json\u{a0}» vient de kyfRev");
    }

    #[test]
    fn plusieurs_refus_se_disent_ensemble() {
        let visio = (
            PathBuf::from("/s/Baie.vsdx"),
            refused(Unopened::Foreign(Foreign::Visio)),
        );
        let mut lab = (PathBuf::from("/s/Lab.kyftopo"), refused(Unopened::Crash));
        lab.1.spare = Some(crate::files::Spare {
            session: crate::session::Session::new(crate::samples::siege().unwrap()),
            taken: DAY * 99,
        });
        let said = refusals(&[visio, lab], 5, clock());
        assert_eq!(said.title, "2 fichiers sur 5 ne s'ouvrent pas");
        assert_eq!(said.text, "Les 3 autres sont dans leurs onglets.");
        assert_eq!(
            said.lines[0].1,
            "Un dessin Visio\u{a0}: kyfTopo ne le lit pas encore."
        );
        assert_eq!(
            said.lines[1].1,
            "Abîmé ou incomplet. Version gardée\u{a0}: hier à 14\u{a0}h\u{a0}05."
        );
    }
}
